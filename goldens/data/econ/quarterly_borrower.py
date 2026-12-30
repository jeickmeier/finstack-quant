# /// script
# requires-python = "==3.14.9"
# dependencies = ["numpy==2.5.5"]
# ///
"""Bridge, VAR and downside path of the Juniper study at the September 2025 cutoff.

Run from the repository root with the command in the fixture's metadata. The
script reads the study's releases and never imports the engine.

Each bridge regresses a first release on an intercept, its previous quarter and
the first two months of its indicator. Every earlier quarter is forecast from the
quarters before it, and the 49 joint errors give the bridge covariance. The
VAR(1) uses all 62 quarters and the maximum likelihood covariance divisor. The
downside path conditions the joint Gaussian path on four exact restrictions with
one dense solve.
"""

import hashlib
import json
from pathlib import Path
import platform

import numpy as np

STUDY = Path("finstack-quant/econ/examples/quarterly_borrower.json")
CURRENT = 8102
END = 8103


def require(condition: bool, message: str) -> None:
    """Stop when the study no longer has the shape this reference assumes."""
    if not condition:
        raise ValueError(message)


def fit(design: np.ndarray, outcome: np.ndarray) -> np.ndarray:
    """Solve one least squares problem and require full column rank."""
    beta, _, rank, _ = np.linalg.lstsq(design, outcome, rcond=None)
    require(rank == design.shape[1], "rank-deficient design")
    return beta


def first_releases(releases: list[dict], names: list[str], cutoff: int) -> tuple[list[int], np.ndarray]:
    """Return the quarters and driver rows known at the cutoff, at their first release."""
    first: dict[tuple[int, str], float] = {}
    for r in sorted(releases, key=lambda r: r["available"]):
        if r["available"] <= cutoff:
            first.setdefault((r["period"], r["name"]), r["value"])
    periods = sorted({p for p, _ in first})
    require(periods == list(range(periods[0], CURRENT)), "gapped history")
    return periods, np.array([[first[p, n] for n in names] for p in periods])


def bridge(rule: dict, y: np.ndarray, months: dict, minimum: int) -> tuple[float, list[float]]:
    """Return the pending quarter's estimate and the expanding forecast errors."""
    # Two months of the pending quarter are available, so every quarter uses two.
    weights = np.array(rule.get("weights") or [1.0, 1.0, 1.0])[:2]
    if rule["aggregation"] == "average":
        weights = weights / weights.sum()
    quarters = range(CURRENT - len(y), CURRENT + 1)
    level = np.array([[months[p, rule["indicator"], m] for m in (1, 2)] for p in quarters]) @ weights
    indicator = level[1:] / level[:-1] - 1 if rule["growth"] else level[1:]
    design = np.column_stack((np.ones(len(y)), y, indicator))
    mean = design[-1] @ fit(design[:-1], y[1:])
    errors = [design[t] @ fit(design[:t], y[1 : t + 1]) - y[t + 1] for t in range(minimum, len(y) - 1)]
    return mean, errors


def lagged(history: np.ndarray, order: int, start: int) -> tuple[np.ndarray, np.ndarray]:
    """Return the VAR design, with an intercept and lag one first, and its outcomes."""
    rows = [history[start - lag : len(history) - lag] for lag in range(1, order + 1)]
    return np.column_stack((np.ones(len(history) - start), *rows)), history[start:]


def bic(history: np.ndarray, order: int, limit: int) -> float:
    """Schwarz criterion of one order on the rows that every order shares."""
    x, y = lagged(history, order, limit)
    residual = y - x @ fit(x, y)
    n = len(y)
    return np.linalg.slogdet(residual.T @ residual / n)[1] + y.shape[1] * x.shape[1] * np.log(n) / n


def paths(
    prior: tuple[np.ndarray, np.ndarray], beta: np.ndarray, sigma: np.ndarray, targets: list[tuple[int, int, float]]
) -> tuple[np.ndarray, np.ndarray]:
    """Return the stacked base mean and the mean given exact (step, driver, shift) targets."""
    mean, covariance = prior
    k = len(mean)
    steps = max(step for step, _, _ in targets)
    d = k * (steps + 1)
    system, noise, rhs = np.eye(d), np.zeros((d, d)), np.zeros(d)
    rhs[:k], noise[:k, :k] = mean, covariance
    for step in range(1, steps + 1):
        now = slice(step * k, (step + 1) * k)
        system[now, (step - 1) * k : step * k] = -beta[1:].T
        rhs[now], noise[now, now] = beta[0], sigma
    propagation = np.linalg.inv(system)
    base = propagation @ rhs
    joint = propagation @ noise @ propagation.T
    axes = [step * k + driver for step, driver, _ in targets]
    shift = np.array([value for _, _, value in targets])
    return base, base + joint[:, axes] @ np.linalg.solve(joint[np.ix_(axes, axes)], shift)


def reference() -> dict:
    """Read the study and return its inputs with the independent results."""
    study = json.loads(STUDY.read_text(encoding="utf-8"))
    decision = next(d for d in study["decisions"] if d["id"] == "2025-09-30")
    require(decision["origin"] == CURRENT, "unexpected decision quarter")
    cutoff, setup, limit = decision["cutoff"], study["nowcast"], study["max_lags"]
    names = [d["name"] for d in study["drivers"]]
    releases = [r for r in study["releases"] if r["entity"] == "macro" and r["period"] <= CURRENT]
    monthly = [m for m in setup["monthly"] if m["period"] <= CURRENT]
    periods, history = first_releases(releases, names, cutoff)

    months = {(m["period"], m["name"], m["month"]): m["value"] for m in monthly if m["available"] <= cutoff}
    require(sorted({k[2] for k in months if k[0] == CURRENT}) == [1, 2], "expected two pending months")
    rules = {r["target"]: r for r in setup["rules"]}
    bridges = [bridge(rules[n], history[:, i], months, setup["min_history"]) for i, n in enumerate(names)]
    mean = np.array([m for m, _ in bridges])
    covariance = np.cov(np.array([e for _, e in bridges]), ddof=1)

    scores = [bic(history, order, limit) for order in range(1, limit + 1)]
    require(int(np.argmin(scores)) == 0, "BIC no longer selects one lag")
    x, y = lagged(history, 1, 1)
    beta = fit(x, y)
    innovations = y - x @ beta

    restrictions = study["scenarios"][0]["restrictions"]
    require(all(r["relative"] and r["variance"] == 0 for r in restrictions), "expected exact relative guidance")
    # One restriction falls after the reported end, so the joint path runs past it.
    targets = [(r["horizon"], names.index(r["driver"]), r["value"]) for r in restrictions]
    base, down = paths((mean, covariance), beta, innovations.T @ innovations / len(y), targets)
    reported = len(names) * (END - CURRENT + 1)
    return {
        "nowcast": {
            "entity": "macro",
            "targets": names,
            "releases": releases,
            "monthly": monthly,
            "rules": setup["rules"],
            "calendar": [c for c in study["calendar"] if c["period"] <= END],
            "first": CURRENT,
            "last": CURRENT,
            "period_end": decision["period_end"],
            "cutoff": cutoff,
            "min_history": setup["min_history"],
            "min_errors": setup["min_errors"],
        },
        "conditional_var": {
            "names": names,
            "history": [[p, row.tolist()] for p, row in zip(periods, history, strict=True)],
            "current": CURRENT,
            "end": END,
            "max_lags": limit,
            "scenarios": study["scenarios"],
        },
        "expected": {
            "errors": len(bridges[0][1]),
            "bridge_mean": mean.tolist(),
            "bridge_covariance": covariance.ravel().tolist(),
            "lags": 1,
            "innovations": innovations.ravel().tolist(),
            "base_mean": base[:reported].tolist(),
            "downside_mean": down[:reported].tolist(),
        },
    }


if __name__ == "__main__":
    path = Path(__file__)
    meta = {
        "suite_id": "econ_quarterly_borrower",
        "description": "Juniper bridge moments, quarterly VAR and downside path at the September 2025 cutoff",
        "reference_source": {"name": "NumPy", "version": np.__version__},
        "generated": {
            "at": "2026-12-30",
            "by": path.name,
            "command": "uv run --no-project --script goldens/data/econ/quarterly_borrower.py",
        },
        "status": "provisional",
        "schema_version": 1,
        "extra": {
            "python": platform.python_version(),
            "generator_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "study": STUDY.as_posix(),
            "study_sha256": hashlib.sha256(STUDY.read_bytes()).hexdigest(),
            "method": "Least squares by SVD, 49 expanding forecast errors, dense Gaussian conditioning",
            "axes": "quarter then driver. Output and cost growth and the rate are decimals",
            "abs_tolerance": 1e-12,
            "covariance_abs_tolerance": 1e-14,
        },
    }
    text = json.dumps({"meta": meta, "cases": [reference()]}, indent=1, allow_nan=False)
    path.with_suffix(".json").write_text(text + "\n", encoding="utf-8")
