"""Regenerate the expected values of ``credit_factor.json`` with NumPy.

Run from the repository root::

    uv run --no-sync python goldens/data/models/generate_credit_factor.py

The issuer panel in the file is its input. With unit betas the generic factor is the
index change, and a rating factor is the mean of its issuers' changes less the index.
Covariances are diagonal sample variances of monthly basis point changes, times 12 for
a year and times the horizon after that. The historical canonical quarter scales
the annual entries copied from the artifact. The separate replay reference fits
from raw decimal spreads alone, without loading that artifact or its estimates.
"""

from __future__ import annotations

import json
import math
from pathlib import Path

import numpy as np

OUT = Path(__file__).resolve().parent / "credit_factor.json"
HORIZONS = (0.0, 10 / 252, 0.25, 1.0, 2.0)
IDIOSYNCRATIC_VOL = 10.0  # Basis points a year, from an override of 0.001.
CANONICAL_VARIANCES = (
    1.4711232643226606,
    0.007811707672811584,
    0.007695893506801246,
    0.012245355673670195,
    0.013984966636977857,
    0.001229077196643911,
    0.012093831118144768,
    0.014730735793074217,
    0.001115503799755554,
)


def diagonal(values: list[float]) -> list[float]:
    """Row-major diagonal matrix."""
    return np.diag(values).flatten().tolist()


def canonical_replay() -> dict[str, object]:
    """FACTOR-011 to 019, calibrated_v1. Offline NumPy fit from the raw seven series."""
    raw = OUT.parents[3] / "finstack-quant/factor/tests/data/monthly_credit.json"
    panel = np.asarray(json.loads(raw.read_text(encoding="utf-8"))) * 10_000
    generic, issuer = panel[0], panel[1:]
    changes = np.diff(generic)

    # Solve with an intercept for centered slopes, discard the intercept on application.
    pc = np.linalg.lstsq(np.column_stack([changes, np.ones_like(changes)]), np.diff(issuer).T, rcond=None)[0][0]
    residual = np.diff(issuer) - np.outer(pc, changes)
    levels = issuer[:, -1] - pc * generic[-1]
    rating = np.empty(6)
    factors = [changes]
    anchors = [generic[-1]]
    # ISSUER-A,B,C are IG and D,E,F are HY. All durations are five years,
    # so they cancel from the normalized opening and anchor DTS weights.
    for group in ([3, 4, 5], [0, 1, 2]):
        for i in group:
            peers = [j for j in group if j != i]
            loo = np.average(residual[peers], weights=issuer[peers, :-1], axis=0)
            rating[i] = np.linalg.lstsq(np.column_stack([loo, np.ones_like(loo)]), residual[i], rcond=None)[0][0]
        inclusive = np.average(residual[group], weights=issuer[group, :-1], axis=0)
        anchor = np.average(levels[group], weights=issuer[group, -1])
        factors.append(inclusive)
        anchors.append(anchor)
        residual[group] -= np.outer(rating[group], inclusive)
        levels[group] -= rating[group] * anchor
    # Each rating-region bucket has one issuer. Its factor is the entire
    # remaining series, with an explicitly permitted unit proxy.
    order = [5, 3, 4, 2, 0, 1]
    factors.extend(residual[order])
    anchors.extend(levels[order])
    return {
        "reference": f"NumPy {np.__version__} least squares on monthly_credit.json, 23 monthly bp changes ending 2024-03-31. See models/README.md.",
        "issuer_ids": ["ISSUER-A", "ISSUER-B", "ISSUER-C", "ISSUER-D", "ISSUER-E", "ISSUER-F"],
        "factor_ids": [
            "credit::generic",
            "credit::level0::Rating::HY",
            "credit::level0::Rating::IG",
            *[
                f"credit::level1::Rating.Region::{key}"
                for key in ("HY.APAC", "HY.EU", "HY.NA", "IG.APAC", "IG.EU", "IG.NA")
            ],
        ],
        "betas": np.column_stack([pc, rating, np.ones(6)]).tolist(),
        "anchors_bp": anchors,
        "quarter_bp2": diagonal((3 * np.var(factors, axis=1, ddof=1)).tolist()),
        "beta_abs": 1e-12,
        "anchor_abs_bp": 1e-10,
        "covariance_abs_bp2": 1e-12,
    }


def main() -> None:
    """Write the fixture."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    inputs = fixture["inputs"]
    generic = np.diff(np.array(inputs["generic_factor"]["values"])) * 1e4
    changes = {
        issuer: np.diff(np.array(spreads)) * 1e4 for issuer, spreads in inputs["history_panel"]["spreads"].items()
    }
    ratings = {issuer: tags["rating"] for issuer, tags in inputs["issuer_tags"]["tags"].items()}
    factors = [
        generic,
        *(
            np.mean([changes[name] - generic for name in changes if ratings[name] == rating], axis=0)
            for rating in sorted(set(ratings.values()))
        ),
    ]
    annual = [float(np.var(factor, ddof=1) * 12) for factor in factors]
    fixture["source"] = (
        "goldens/data/models/generate_credit_factor.py. Monthly six-issuer synthetic spreads from April 2022 to March "
        "2024, two credit buckets by rating. Unit beta and equal weights. NumPy sample variances on monthly basis "
        "point changes annualized at 12, diagonal covariance. Canonical quarterly forecast from supplied annual "
        "marginal variances and identity correlation."
    )
    fixture["forecasts"] = [
        {
            "years": years,
            "covariance": diagonal([variance * years for variance in annual]),
            "idiosyncratic_vol": IDIOSYNCRATIC_VOL * math.sqrt(years),
        }
        for years in HORIZONS
    ]
    fixture["canonical_quarter"] = diagonal([variance * 0.25 for variance in CANONICAL_VARIANCES])
    fixture["replay"] = canonical_replay()
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
