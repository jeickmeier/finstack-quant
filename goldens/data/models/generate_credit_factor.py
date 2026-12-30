"""Regenerate the expected values of ``credit_factor.json`` with NumPy.

Run from the repository root::

    uv run --no-sync python goldens/data/models/generate_credit_factor.py

The issuer panel in the file is its input. With unit betas the generic factor is the
index change, and a rating factor is the mean of its issuers' changes less the index.
Covariances are diagonal sample variances of monthly basis point changes, times 12 for
a year and times the horizon after that. The canonical quarter is a quarter of the
annual variances listed below, which are the inputs of
``finstack-quant/factor/tests/data/canonical/credit_factor_model.json``.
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
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
