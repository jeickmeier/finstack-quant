"""Cited Hagan (2002) & Obloj (2008) SABR smile verification.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.sabr_smile_reference``.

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

MODELS-ANALYTIC-13 selects the exact CEV distance for the leading term
and the Hagan geometric-midpoint time coefficient. This evaluates the
defining difference of powers and logarithmic skew directly at high
precision, independently of the production divided differences.
"""

from __future__ import annotations

import argparse
from collections.abc import Iterable
from decimal import Decimal, localcontext
import json
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[3]
SABR_DIR = REPO_ROOT / "finstack-quant/models/tests/data/market_data/sabr"
SABR_CEV_REFERENCE = "MODELS-ANALYTIC-13; exact CEV distance and Hagan midpoint correction (80-digit Decimal)"
Scalar = Decimal | int | float
CubeQuote = Decimal | str


def chi(z: Decimal, rho: Decimal) -> Decimal:
    """Use the defining logarithm, reflected on the negative wing."""
    if z < 0:
        return -chi(-z, -rho)
    return (((1 - 2 * rho * z + z * z).sqrt() + z - rho) / (1 - rho)).ln()


def sabr_vol(
    parameters: Iterable[Scalar],
    forward: Scalar,
    strike: Scalar,
    expiry: Scalar,
    *,
    normal: bool = False,
    shift: Scalar = 0,
) -> Decimal:
    """Return the unrounded quote in the caller's high-precision Decimal context."""
    alpha, beta, nu, rho = map(Decimal, parameters)
    forward, strike, expiry, shift = map(Decimal, (forward, strike, expiry, shift))
    delta = forward - strike
    d = 1 - beta
    time_term = (2 - 3 * rho * rho) * nu * nu
    if normal and beta == 0:
        distance, leading = delta, alpha
    else:
        x, y = forward + shift, strike + shift
        if x <= 0 or y <= 0:
            raise ValueError("positive backbone required")
        m = (x / y).ln()
        distance = delta if beta == 0 else (m if beta == 1 else (x**d - y**d) / d)
        if delta == 0:
            leading = alpha * (x**beta if normal else x ** (-d))
        else:
            leading = alpha * (delta if normal else m) / distance
        a = alpha / ((x * y).sqrt() ** d)
        p = -beta * (2 - beta) if normal else d * d
        time_term += p * a * a + 6 * rho * beta * a * nu
    z = nu * distance / alpha
    ratio = 1 if z == 0 else z / chi(z, rho)
    return leading * ratio * (1 + expiry * time_term / 24)


def sabr_float(
    parameters: tuple[float, float, float, float],
    forward: float,
    strike: float,
    expiry: float,
    *,
    normal: bool = False,
    shift: float = 0,
) -> float:
    """Round the independent 80-digit calculation once for fixture storage."""
    with localcontext() as ctx:
        ctx.prec = 80
        return float(sabr_vol(parameters, forward, strike, expiry, normal=normal, shift=shift))


def update_volatility_panel() -> None:
    """Refresh the SABR subsection without running the unrelated QuantLib generators."""
    path = REPO_ROOT / "finstack-quant/models/tests/golden/data/vol_models_quantlib.json"
    suite = json.loads(path.read_text(encoding="utf-8"))
    suite["meta"]["reference_source"]["extra"]["sabr_reference"] = SABR_CEV_REFERENCE
    suite["meta"]["extra"]["conventions"]["sabr"] = (
        f"{SABR_CEV_REFERENCE}. Normal beta-zero remains independently pinned to Hagan B.70a via mpmath."
    )
    for case in suite["cases"]:
        model = case["model"]
        if model not in {"sabr_lognormal", "sabr_normal"} or (model == "sabr_normal" and case["beta"] == 0):
            continue
        case["expected"]["vol"] = sabr_float(
            (case["alpha"], case["beta"], case["nu"], case["rho"]),
            case["forward"],
            case["strike"],
            case["t"],
            normal=model == "sabr_normal",
            shift=case.get("shift", 0),
        )
        case["reference"] = SABR_CEV_REFERENCE
    path.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


def _cube_quote(
    fields: tuple[list[Decimal], ...],
    beta: Decimal,
    shift: Decimal,
    expiry: Decimal,
    tenor: Decimal,
    strike: Decimal,
    *,
    normal: bool,
) -> CubeQuote:
    expiry_fraction = (expiry - 1) / 4
    tenor_fraction = (tenor - 2) / 8
    weights = (
        (1 - expiry_fraction) * (1 - tenor_fraction),
        (1 - expiry_fraction) * tenor_fraction,
        expiry_fraction * (1 - tenor_fraction),
        expiry_fraction * tenor_fraction,
    )
    alpha, nu, rho, forward = (sum(w * v for w, v in zip(weights, field, strict=True)) for field in fields)
    if not (normal and beta == 0):
        if forward + shift <= 0:
            return "effective forward must be positive"
        if strike + shift <= 0:
            return "effective strike must be positive"
    return sabr_vol((alpha, beta, nu, rho), forward, strike, expiry, normal=normal, shift=shift)


def update_cube_panel() -> None:
    """Recalculate the two-expiry, two-tenor panel using its decimal inputs."""
    path = REPO_ROOT / "finstack-quant/models/tests/fixtures/sabr_cube_quotes.json"
    cases = json.loads(path.read_text(encoding="utf-8"))
    with localcontext() as ctx:
        ctx.prec = 80
        for case in cases:
            beta = Decimal(str(case["beta"]))
            shift = Decimal(str(case["shift"] or 0))
            fields = tuple(
                [Decimal(str(value)) for value in column]
                for column in (case["alphas"], [0.4, 0.5, 0.35, 0.6], [-0.2, -0.1, -0.3, 0.1], case["forwards"])
            )
            for row in case["rows"]:
                expiry, tenor, strike = (Decimal(str(row[name])) for name in ("expiry", "tenor", "strike"))
                for index, normal in enumerate((False, True)):
                    vol = _cube_quote(fields, beta, shift, expiry, tenor, strike, normal=normal)
                    row["vol"][index] = vol if isinstance(vol, str) else float(vol)
                    if expiry in (1, 5):
                        variance = vol
                    else:
                        first = _cube_quote(fields, beta, shift, Decimal(1), tenor, strike, normal=normal)
                        last = _cube_quote(fields, beta, shift, Decimal(5), tenor, strike, normal=normal)
                        if isinstance(first, str):
                            variance = first
                        elif isinstance(last, str):
                            variance = last
                        else:
                            weight = (expiry - 1) / 4
                            variance = (((1 - weight) * first**2 + weight * 5 * last**2) / expiry).sqrt()
                    row["variance"][index] = variance if isinstance(variance, str) else float(variance)
    rendered = []
    for case in cases:
        header = json.dumps({key: value for key, value in case.items() if key != "rows"})
        rows = ",\n".join(f"  {json.dumps(row)}" for row in case["rows"])
        rendered.append(f'{header[:-1]}, "rows": [\n{rows}\n]}}')
    path.write_text("[\n" + ",\n".join(rendered) + "\n]\n", encoding="utf-8")


def main() -> int:
    """Verify all three SABR smile fixtures against the cited formulas."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace the fractional-beta smile targets and provenance")
    parser.add_argument(
        "--write-volatility-panel", action="store_true", help="refresh only SABR rows of the mixed volatility suite"
    )
    parser.add_argument("--write-cube-panel", action="store_true", help="refresh the SABR cube interpolation panel")
    args = parser.parse_args()
    if args.write_volatility_panel:
        update_volatility_panel()
    if args.write_cube_panel:
        update_cube_panel()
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
        normal = fixture["quote_type"] == "normal"
        for entry in fixture["strikes"]:
            key = entry["key"]
            strike = float(entry["strike"])
            expected = float(fixture["expected"][key])
            tol = float(fixture["tolerances"][key].get("abs", 1e-9))
            actual = sabr_float((alpha, beta, nu, rho), forward, strike, expiry, normal=normal)
            if args.write and path.name == "beta_half_smile.json":
                fixture["expected"][key] = actual
                fixture["tolerances"][key]["tolerance_reason"] = (
                    "Exact CEV distance with Hagan midpoint correction; numerical precision only"
                )
                expected = actual
            err = abs(actual - expected)
            checked += 1
            if err > tol:
                print(f"FAIL {path.name}:{key}: formula={actual!r} expected={expected!r} err={err:.3e} tol={tol:.3e}")
                failures += 1
        if args.write and path.name == "beta_half_smile.json":
            fixture["metadata"]["source_detail"] = SABR_CEV_REFERENCE
            fixture["metadata"]["regen_command"] = (
                "uv run --no-sync python -m goldens.generators.academic.sabr_smile_reference --write"
            )
            path.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAILED: {failures}/{checked} SABR points exceeded tolerance", file=sys.stderr)
        return 1
    print(f"PASS: verified {checked} exact CEV / Hagan midpoint SABR smile points")
    return 0


if __name__ == "__main__":
    sys.exit(main())
