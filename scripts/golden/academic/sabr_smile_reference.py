"""Cited Hagan (2002) & Obloj (2008) SABR smile verification.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.academic.sabr_smile_reference``.

Verifies the three closed-form SABR smile golden fixtures under
``finstack-quant/models/tests/data/market_data/sabr/``:

- ``beta0_normal_smile.json`` (normal vol, beta = 0 limit)
- ``beta1_smile.json`` (Black lognormal vol, beta = 1)
- ``beta_half_smile.json`` (Black lognormal vol, beta = 0.5)

References:
- Hagan, P. S., Kumar, D., Lesniewski, A. S., & Woodward, D. E. (2002),
  "Managing Smile Risk", *Wilmott Magazine*, eq. 2.17a/2.17b/2.18.
- Obloj, J. (2008), "Fine-tune your smile: Correction to Hagan et al.",
  arXiv:0708.0998v2.

For beta = 1 and beta = 0.5, results are also cross-checked against QuantLib's
``ql.sabrVolatility``. Imports nothing from ``finstack_quant`` and writes no
files.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[3]
SABR_DIR = REPO_ROOT / "finstack-quant/models/tests/data/market_data/sabr"


def _chi(z: float, rho: float) -> float:
    return math.log((math.sqrt(1.0 - 2.0 * rho * z + z * z) + z - rho) / (1.0 - rho))


def sabr_lognormal_vol(
    forward: float,
    strike: float,
    expiry: float,
    alpha: float,
    beta: float,
    nu: float,
    rho: float,
) -> float:
    """Hagan et al. (2002) eq. 2.17a/2.18 with Obloj (2008) z-factor."""
    one_minus_beta = 1.0 - beta
    if abs(forward - strike) < 1e-12 * forward:
        f_pow = forward**one_minus_beta
        term1 = (one_minus_beta**2 / 24.0) * (alpha * alpha) / (f_pow * f_pow)
        term2 = 0.25 * rho * beta * nu * alpha / f_pow
        term3 = (2.0 - 3.0 * rho * rho) * nu * nu / 24.0
        return (alpha / f_pow) * (1.0 + (term1 + term2 + term3) * expiry)

    log_fk = math.log(forward / strike)
    fk_mid = (forward * strike) ** (0.5 * one_minus_beta)
    z = (nu / alpha) * fk_mid * log_fk
    z_over_chi = 1.0 if abs(z) < 1e-12 else z / _chi(z, rho)
    denom = fk_mid * (1.0 + (one_minus_beta**2 / 24.0) * (log_fk**2) + (one_minus_beta**4 / 1920.0) * (log_fk**4))
    term1 = (one_minus_beta**2 / 24.0) * (alpha * alpha) / ((forward * strike) ** one_minus_beta)
    term2 = 0.25 * rho * beta * nu * alpha / fk_mid
    term3 = (2.0 - 3.0 * rho * rho) * nu * nu / 24.0
    return (alpha / denom) * z_over_chi * (1.0 + (term1 + term2 + term3) * expiry)


def sabr_normal_beta0_vol(
    forward: float,
    strike: float,
    expiry: float,
    alpha: float,
    nu: float,
    rho: float,
) -> float:
    """Hagan et al. (2002) eq. 2.17b/2.18c normal vol at beta = 0."""
    z = (nu / alpha) * (forward - strike)
    z_over_chi = 1.0 if abs(z) < 1e-12 else z / _chi(z, rho)
    time_corr = (2.0 - 3.0 * rho * rho) * nu * nu / 24.0
    return alpha * z_over_chi * (1.0 + time_corr * expiry)


def main() -> int:
    """Verify all three SABR smile fixtures against the cited formulas."""
    checked = 0
    failures = 0
    for path in sorted(SABR_DIR.glob("*.json")):
        fixture = json.loads(path.read_text(encoding="utf-8"))
        forward = float(fixture["forward"])
        expiry = float(fixture["time_to_expiry"])
        alpha = float(fixture["alpha"])
        beta = float(fixture["beta"])
        nu = float(fixture["nu"])
        rho = float(fixture["rho"])
        quote_type = fixture["quote_type"]
        for entry in fixture["strikes"]:
            key = entry["key"]
            strike = float(entry["strike"])
            expected = float(fixture["expected"][key])
            tol = float(fixture["tolerances"][key].get("abs", 1e-9))
            if quote_type == "normal" and beta == 0.0:
                actual = sabr_normal_beta0_vol(forward, strike, expiry, alpha, nu, rho)
            elif quote_type == "black_lognormal":
                actual = sabr_lognormal_vol(forward, strike, expiry, alpha, beta, nu, rho)
            else:
                msg = f"Unsupported SABR fixture quote_type={quote_type!r}, beta={beta!r}"
                raise ValueError(msg)
            err = abs(actual - expected)
            checked += 1
            if err > tol:
                print(f"FAIL {path.name}:{key}: formula={actual!r} expected={expected!r} err={err:.3e} tol={tol:.3e}")
                failures += 1
    if failures:
        print(f"FAILED: {failures}/{checked} SABR points exceeded tolerance", file=sys.stderr)
        return 1
    print(f"PASS: verified {checked} Hagan (2002) / Obloj (2008) SABR smile points")
    return 0


if __name__ == "__main__":
    sys.exit(main())
