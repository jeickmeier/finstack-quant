"""Regenerate ``credit_levels.json`` with NumPy.

Run from the repository root::

    uv run --no-sync python goldens/data/models/generate_credit_levels.py

The input is a synthetic panel of 24 issuers over 37 months: two ratings, two regions in
each and two sectors in each region, with three issuers in every sector. Spreads are
decimals rounded to a hundredth of a basis point, from ``numpy.random.default_rng`` with a
fixed seed. ``three_levels_mixed`` uses all months. In each sector two issuers have fitted
betas and one has unit betas. ``rank_deficient`` uses the first four months and unit betas
for every issuer, so 15 factors have three observations and a covariance of rank two.

All results are in basis points. The method works on monthly changes:

1. A fitted issuer's generic beta is the least-squares slope of its changes on the index
   changes, with an intercept. Its residual is the change less beta times the index change.
2. For rating, then region, then sector, a bucket's factor is the mean residual of its
   members. A fitted issuer's beta is the slope of its residual on the mean residual of the
   other members, with an intercept. Every issuer's residual then loses its beta times the
   factor of its whole bucket.
3. Each fit reports the root mean square of the new residual, and one less its sum of
   squares over the centered sum of squares of the old one.
4. The issuer volatility is the sample deviation of the last residual, times the square root
   of 12.
5. The same betas applied to the last spreads, in place of changes, give the anchor levels.

The sample covariance of the factors divides by one less than the number of changes. The
Ledoit-Wolf (2004) estimate shrinks the covariance that divides by their number, n, to its
mean variance times the identity. The intensity is the mean squared Frobenius distance of
single outer products from that covariance, over n, divided by the squared distance of the
covariance from the target, capped at one. Both are times 12 for a year.

The diagnostics count the issuers with fitted and with unit betas, and the generic
R squared of the fitted ones in five bins of 0.2, closed on the left.
"""

from __future__ import annotations

import datetime as dt
from itertools import pairwise
import json
from pathlib import Path
import platform
from typing import Any

import numpy as np

OUT = Path(__file__).resolve().parent / "credit_levels.json"
ISSUERS, MONTHS, SEED = 24, 37, 20261230
DIMENSIONS = ("rating", "region", "sector")
LABELS = (("IG", "HY"), ("NA", "EU"), ("FIN", "UTIL"))
GENERIC = "credit::generic"


def month_end(index: int) -> str:
    """Last day of the month ``index`` months after January 2023."""
    month = index + 1
    return (dt.date(2023 + month // 12, month % 12 + 1, 1) - dt.timedelta(1)).isoformat()


def path_of(issuer: int, depth: int) -> str:
    """Bucket of an issuer at a level, such as ``IG.NA``."""
    return ".".join(LABELS[level][issuer >> level & 1] for level in range(depth + 1))


def panel() -> tuple[np.ndarray, np.ndarray]:
    """Index and issuer spreads as decimals, one row per month."""
    rng = np.random.default_rng(SEED)
    index = 80.0 + np.cumsum(np.r_[0.0, rng.normal(0.0, 6.0, MONTHS - 1)])
    moves = np.outer(np.diff(index), rng.uniform(0.6, 1.6, ISSUERS))
    for depth in range(3):
        paths = {path_of(issuer, depth) for issuer in range(ISSUERS)}
        bucket = {path: rng.normal(0.0, 4.0, MONTHS - 1) for path in sorted(paths)}
        for issuer in range(ISSUERS):
            moves[:, issuer] += rng.uniform(0.6, 1.4) * bucket[path_of(issuer, depth)]
    moves += rng.normal(0.0, 3.0, moves.shape)
    base = np.array([400.0 if issuer & 1 else 150.0 for issuer in range(ISSUERS)]) + rng.uniform(-20.0, 20.0, ISSUERS)
    spreads = base + np.vstack([np.zeros(ISSUERS), np.cumsum(moves, axis=0)])
    return np.round(index * 1e-4, 6), np.round(spreads * 1e-4, 6)


def slope(y: np.ndarray, x: np.ndarray) -> float:
    """Least-squares slope with an intercept."""
    design = np.column_stack([np.ones_like(x), x])
    return float(np.linalg.lstsq(design, y, rcond=None)[0][1])


def shrunk(changes: np.ndarray) -> tuple[np.ndarray, float]:
    """Ledoit-Wolf covariance with an identity target, and its intensity."""
    centered = changes - changes.mean(axis=0)
    count, size = centered.shape
    sample = centered.T @ centered / count
    target = np.trace(sample) / size * np.eye(size)
    spread = sum(np.sum((np.outer(row, row) - sample) ** 2) for row in centered) / count**2
    intensity = min(1.0, float(spread / np.sum((sample - target) ** 2)))
    return intensity * target + (1.0 - intensity) * sample, intensity


def histogram(quality: list[list[dict[str, float]]]) -> dict[str, int]:
    """Fitted issuers by the R squared of their first, generic fit."""
    values = [fits[0]["r_squared"] for fits in quality if fits]
    assert all(0.0 <= value <= 1.0 for value in values)
    edges = ("0.0", "0.2", "0.4", "0.6", "0.8", "1.0")
    bins = {}
    for low, high in pairwise(edges):
        last = high == "1.0"
        held = [value for value in values if float(low) <= value and (last or value < float(high))]
        bins[f"[{low},{high}{']' if last else ')'}"] = len(held)
    return bins


def solve(identity: str, index: np.ndarray, spreads: np.ndarray, fitted: list[bool]) -> dict[str, Any]:
    """One case: the request and every expected result."""
    months = len(index)
    names = [f"ISSUER-{issuer:02d}" for issuer in range(ISSUERS)]
    generic = np.diff(index * 1e4)
    changes = np.diff(spreads * 1e4, axis=0)
    levels = spreads[-1] * 1e4

    betas = np.ones((ISSUERS, 4))
    quality: list[list[dict[str, float]]] = [[] for _ in names]
    history = {GENERIC: generic}
    anchor = {GENERIC: float(index[-1] * 1e4)}

    def apply(step: int, factor: dict[int, np.ndarray], anchors: dict[int, float]) -> None:
        nonlocal changes, levels
        new = np.column_stack([changes[:, i] - betas[i, step] * factor[i] for i in range(ISSUERS)])
        for i in range(ISSUERS):
            if fitted[i]:
                centered = changes[:, i] - changes[:, i].mean()
                quality[i].append({
                    "r_squared": float(1.0 - np.sum(new[:, i] ** 2) / np.sum(centered**2)),
                    "residual_std": float(np.sqrt(np.mean(new[:, i] ** 2))),
                })
        levels = np.array([levels[i] - betas[i, step] * anchors[i] for i in range(ISSUERS)])
        changes = new

    for i in range(ISSUERS):
        if fitted[i]:
            betas[i, 0] = slope(changes[:, i], generic)
    apply(0, dict.fromkeys(range(ISSUERS), generic), dict.fromkeys(range(ISSUERS), anchor[GENERIC]))

    for depth in range(3):
        members: dict[str, list[int]] = {}
        for i in range(ISSUERS):
            members.setdefault(path_of(i, depth), []).append(i)
        for group in members.values():
            for i in group:
                if fitted[i]:
                    peers = [other for other in group if other != i]
                    betas[i, depth + 1] = slope(changes[:, i], changes[:, peers].mean(axis=1))
        factor, anchors = {}, {}
        dimensions = ".".join(name.capitalize() for name in DIMENSIONS[: depth + 1])
        for path, group in sorted(members.items()):
            name = f"credit::level{depth}::{dimensions}::{path}"
            history[name] = changes[:, group].mean(axis=1)
            anchor[name] = float(levels[group].mean())
            factor.update(dict.fromkeys(group, history[name]))
            anchors.update(dict.fromkeys(group, anchor[name]))
        apply(depth + 1, factor, anchors)

    order = sorted(history)
    matrix = np.column_stack([history[name] for name in order])
    blended, intensity = shrunk(matrix)
    unit = {name: "force_bucket_only" for name, fit in zip(names, fitted, strict=True) if not fit}
    return {
        "id": identity,
        "config": {
            "policy": {"dynamic": {"min_history": 24, "overrides": unit}} if any(fitted) else "globally_off",
            "hierarchy": {"levels": list(DIMENSIONS)},
            "min_bucket_size_per_level": {"per_level": [2, 2, 2]},
            "vol_model": "sample",
            "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
            "covariance_strategy": "full_sample_repaired",
            "beta_shrinkage": "none",
            "use_returns_or_levels": "returns",
            "panel_frequency": "monthly",
            "bucket_weighting": "equal",
        },
        "inputs": {
            "history_panel": {
                "observation_cut": "close",
                "dates": [month_end(month) for month in range(months)],
                "spreads": {name: spreads[:, i].tolist() for i, name in enumerate(names)},
            },
            "issuer_tags": {
                "tags": {
                    name: {label: path_of(i, 2).split(".")[level] for level, label in enumerate(DIMENSIONS)}
                    for i, name in enumerate(names)
                }
            },
            "generic_factor": {
                "observation_cut": "close",
                "spec": {"name": "CDX IG 5Y", "series_id": "cdx.ig.5y"},
                "values": index.tolist(),
            },
            "as_of": month_end(months - 1),
            "as_of_spreads": {name: float(spreads[-1, i]) for i, name in enumerate(names)},
            "idiosyncratic_overrides": {},
        },
        "issuers": [
            {
                "id": name,
                "betas": betas[i].tolist(),
                "quality": quality[i],
                "adder": float(levels[i]),
                "volatility": float(np.std(changes[:, i], ddof=1) * np.sqrt(12.0)),
            }
            for i, name in enumerate(names)
        ],
        "factors": [{"id": name, "anchor": anchor[name], "history": history[name].tolist()} for name in order],
        "covariance": {
            "full_sample_repaired": (np.cov(matrix, rowvar=False) * 12.0).flatten().tolist(),
            "ledoit_wolf": (blended * 12.0).flatten().tolist(),
        },
        "shrinkage_intensity": intensity,
        "diagnostics": {
            "mode_counts": {"bucket_only": len(unit), "issuer_beta": sum(fitted)},
            "r_squared_histogram": histogram(quality) if any(fitted) else None,
        },
    }


def main() -> None:
    """Write the fixture."""
    index, spreads = panel()
    cases = [
        solve("three_levels_mixed", index, spreads, [issuer < 16 for issuer in range(ISSUERS)]),
        solve("rank_deficient", index[:4], spreads[:4], [False] * ISSUERS),
    ]
    suite = {
        "meta": {
            "suite_id": "credit_levels",
            "description": "Three-level credit factor models of 24 issuers: fitted and unit betas over 36 changes, and unit betas over three",
            "reference_source": {
                "name": "NumPy least squares and sample covariance",
                "version": f"Python {platform.python_version()}, NumPy {np.__version__}",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/models/generate_credit_levels.py",
                "command": "uv run --no-sync python goldens/data/models/generate_credit_levels.py",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"absolute": 1e-10}},
        },
        "cases": cases,
    }
    OUT.write_text(json.dumps(suite, separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
