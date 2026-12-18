"""Reference worksheet for the five FX regression goldens (four Garman-Kohlhagen options, one FX swap).

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_fx``.
The script imports no engine code. It reads the INPUTS of every fixture
matching ``fx_*/*.json`` under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens`` and
reads each fixture's ``expected`` and ``tolerances`` only to print the final
comparison table; it writes no file.

Reproduces the ``expected`` block of (29 fields):

- ``fx_option/gk_eurusd_25d_call.json``: delta, gamma, npv, theta, vega.
- ``fx_option/gk_eurusd_atm_3m.json``: delta, delta_forward,
  delta_premium_adjusted_forward, delta_premium_adjusted_spot, foreign_rho,
  npv, rho, vega.
- ``fx_option/gk_eurusd_otm_call_6m.json``: delta, delta_forward,
  delta_premium_adjusted_forward, delta_premium_adjusted_spot, npv, vega.
- ``fx_option/gk_usdjpy_atm_1y.json``: delta, foreign_rho, gamma, npv, rho,
  theta, vega.
- ``fx_swap/eurusd_fx_swap_3m.json``: npv, dv01_domestic, dv01_foreign.

Method

- Time is ACT/365 from the valuation date. Discount factors come from the
  fixture's declared curves, log-linear between knots, evaluated in 48-digit
  decimal arithmetic. The script raises unless each curve declares
  ``act_365f`` and ``log_linear``.
- Options. The vol is read from the declared surface, linear in strike within
  each expiry row and then linear in expiry (double precision). The forward
  is ``spot * DF_foreign / DF_domestic``. ``QuantLib.BlackCalculator`` gives
  the value, vega (per vol point), domestic rho and foreign rho (per basis
  point), theta (per calendar day, QuantLib's ``thetaPerDay``) and gamma;
  ``QuantLib.BlackDeltaCalculator`` gives the spot, forward and
  premium-adjusted deltas. All results are scaled by the base-currency
  notional. The script handles calls with cash settlement at expiry and a
  premium in the base currency, and raises on anything else.
- Swap. The near and far exchanges are signed cashflows in each currency, the
  foreign ones converted at spot, each discounted on its own curve. The two
  DV01s are the closed-form central difference of a +/-1bp continuously
  compounded zero-rate shift, ``-PV * sinh(t * 1bp)`` per cashflow, summed in
  48-digit decimal arithmetic and converted to double precision at the end.

Hard-coded values: none of the trade terms; they are all read from the
fixtures. The conventions above (ACT/365 time, the interpolation order of the
vol surface, the scaling of vega, rho and theta) are choices of this file.

Comparison. A field passes when ``|computed - expected| <= tolerance.abs`` or
``|computed - expected| / max(|expected|, 1e-12) <= tolerance.rel``, the rule of
``finstack-quant/valuations/tests/golden/tolerance.rs``. Every field carries
``abs = 1e-9`` and ``rel = 5e-9``. Five fields differ from the fixture by more
than 1e-9 and pass on the relative tolerance only; the script lists them:
gamma, npv and theta of ``gk_eurusd_25d_call``, npv of ``gk_usdjpy_atm_1y`` and
npv of ``eurusd_fx_swap_3m``. The largest, the 25-delta call's npv, is 2.8e-5
away in absolute terms and 2.4e-9 in relative terms, about half the relative
tolerance.

Numbers produced with QuantLib 1.43 and NumPy 2.5.1 on Python 3.14.
"""

from datetime import date
from decimal import Decimal, getcontext
from itertools import pairwise
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
GOLDENS = ROOT / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens"
DECIMAL_PRECISION = 48
REL_DENOM_MIN = 1e-12
EXPECTED_CASES = 5
EXPECTED_FIELDS = 29


def require(condition: bool, message: str) -> None:
    """Raise unless a fixture matches a convention this worksheet assumes.

    Args:
        condition: The convention check.
        message: What the worksheet assumes.

    Raises:
        ValueError: If the condition is false.
    """
    if not condition:
        raise ValueError(f"reference assumes {message}")


def year_fraction(base: str, end: str) -> Decimal:
    """ACT/365 time between two ISO dates."""
    return Decimal((date.fromisoformat(end) - date.fromisoformat(base)).days) / 365


def discount_factor(curve: dict, time: Decimal) -> Decimal:
    """Log-linear discount factor from a declared curve.

    Args:
        curve: Declared discount curve with decimal ``knot_points``.
        time: ACT/365 time from the curve's base date.

    Returns:
        The discount factor at ``time``.

    Raises:
        ValueError: If the curve's conventions differ or ``time`` lies outside its knots.
    """
    require(curve["day_count"] == "act_365f" and curve["interp_style"] == "log_linear", "act_365f log_linear curves")
    for (left, left_factor), (right, right_factor) in pairwise(curve["knot_points"]):
        if left <= time <= right:
            weight = (time - left) / (right - left)
            return ((1 - weight) * left_factor.ln() + weight * right_factor.ln()).exp()
    raise ValueError("out of curve")


def option_values(spec: dict, market: dict, spot: Decimal, base: str) -> dict[str, float]:
    """Garman-Kohlhagen value and Greeks of an FX call, scaled by the base-currency notional.

    Args:
        spec: Option spec.
        market: Declared curves and surfaces by id.
        spot: Spot rate, quote currency per unit of base currency.
        base: ISO valuation date.

    Returns:
        npv (quote currency), vega per vol point, rho and foreign_rho per
        basis point, theta per calendar day, the four deltas and gamma.
    """
    require(
        spec["spot_basis"]["type"] == "cash" and spec["delivery"]["type"] == "cash_at_expiry",
        "cash spot basis and cash delivery at expiry",
    )
    require(spec["delta_convention"]["premium_currency"] == spec["base_currency"], "the premium in the base currency")
    tenor = year_fraction(base, spec["expiry"])
    domestic = float(discount_factor(market[spec["domestic_discount_curve_id"]], tenor))
    foreign = float(discount_factor(market[spec["foreign_discount_curve_id"]], tenor))
    strike = float(spec["strike"])
    surface = market[spec["vol_surface_id"]]
    require(surface["interpolation_mode"] == "vol" and surface["secondary_axis"] == "strike", "a vol surface in strike")
    strikes = np.asarray(surface["secondary_values"], float)
    vols = np.asarray(surface["vols_row_major"], float).reshape((-1, len(strikes)))
    expiry_vols = [np.interp(strike, strikes, smile) for smile in vols]
    time = float(tenor)
    sigma = float(np.interp(time, np.asarray(surface["expiries"], float), expiry_vols))
    require(spec["option_type"] == "call", "a call")
    spot_rate = float(spot)
    forward = spot_rate * foreign / domestic
    deviation = sigma * math.sqrt(time)
    calculator = ql.BlackCalculator(ql.PlainVanillaPayoff(ql.Option.Call, strike), forward, deviation, domestic)

    def delta(convention: int) -> float:
        return ql.BlackDeltaCalculator(
            ql.Option.Call, convention, spot_rate, domestic, foreign, deviation
        ).deltaFromStrike(strike)

    unit_values = {
        "npv": calculator.value(),
        "vega": calculator.vega(time) / 100,
        "rho": calculator.rho(time) / 10000,
        "foreign_rho": calculator.dividendRho(time) / 10000,
        "theta": calculator.thetaPerDay(spot_rate, time),
        "delta": delta(ql.DeltaVolQuote.Spot),
        "delta_forward": delta(ql.DeltaVolQuote.Fwd),
        "delta_premium_adjusted_spot": delta(ql.DeltaVolQuote.PaSpot),
        "delta_premium_adjusted_forward": delta(ql.DeltaVolQuote.PaFwd),
        "gamma": calculator.gamma(spot_rate),
    }
    print(f"  inputs: time [ACT/365 years] = {time!r}, spot = {spot_rate!r}, forward = {forward!r}, vol = {sigma!r}")
    return {metric: value * float(spec["notional"]["amount"]) for metric, value in unit_values.items()}


def swap_values(spec: dict, market: dict, spot: Decimal, base: str) -> dict[str, float]:
    """NPV and per-currency DV01 of an FX swap, in the quote currency.

    Args:
        spec: Swap spec with near and far dates and rates.
        market: Declared curves by id.
        spot: Spot rate, quote currency per unit of base currency.
        base: ISO valuation date.

    Returns:
        npv, dv01_domestic and dv01_foreign (per basis point).
    """
    notional = Decimal(spec["notional"]["amount"])
    result = {"npv": Decimal(0), "dv01_domestic": Decimal(0), "dv01_foreign": Decimal(0)}
    for leg, sign in [("near", 1), ("far", -1)]:
        tenor = year_fraction(base, spec[leg + "_date"])
        shift = tenor / Decimal(10000)
        sinh = (shift.exp() - (-shift).exp()) / 2
        for side, cash in [("foreign", sign * notional * spot), ("domestic", -sign * notional * spec[leg + "_rate"])]:
            present_value = cash * discount_factor(market[spec[side + "_discount_curve_id"]], tenor)
            result["npv"] += present_value
            result["dv01_" + side] -= present_value * sinh
    return {metric: float(value) for metric, value in result.items()}


def reference_values(fixture: dict) -> dict[str, float]:
    """Reference values of a fixture's trade from its declared market.

    Args:
        fixture: Golden fixture parsed with decimal floats.

    Returns:
        The option's or the swap's values keyed by metric.
    """
    trade = fixture["instrument"]["instrument"]
    spec = trade["spec"]
    envelope = fixture["market"]["envelope"]
    require(envelope["plan"]["steps"] == [], "no calibration steps")
    market = {item["id"]: item for item in envelope["prior_market"]}
    base = fixture["metadata"]["valuation_date"]
    require(
        all(item["base"] == base for item in market.values() if item["kind"] == "discount_curve"),
        "curves based on the valuation date",
    )
    (spot,) = [
        item["rate"]
        for item in envelope["market_data"]
        if (item["from"], item["to"]) == (spec["base_currency"], spec["quote_currency"])
    ]
    return {"fx_option": option_values, "fx_swap": swap_values}[trade["type"]](spec, market, spot, base)


def compare(fixture: dict, computed: dict[str, float]) -> list[tuple]:
    """One row per expected field, judged by the golden runner's tolerance rule.

    Args:
        fixture: Parsed golden fixture; its ``expected`` and ``tolerances``
            are read here and nowhere else.
        computed: Reference values keyed by metric.

    Returns:
        Rows of fixture name, metric, expected, computed, absolute difference,
        pass flag and whether the pass rests on the relative tolerance alone.

    Raises:
        ValueError: If a tolerance entry has neither ``abs`` nor ``rel``.
    """
    name = fixture["metadata"]["name"]
    rows = []
    for metric, raw_expected in fixture["expected"].items():
        expected = float(raw_expected)
        value = float(computed[metric])
        tolerance = fixture["tolerances"][metric]
        if "abs" not in tolerance and "rel" not in tolerance:
            raise ValueError(f"{name}.{metric}: tolerance has neither abs nor rel")
        abs_diff = abs(value - expected)
        rel_diff = abs_diff / max(abs(expected), REL_DENOM_MIN)
        abs_pass = "abs" in tolerance and abs_diff <= float(tolerance["abs"])
        rel_pass = "rel" in tolerance and rel_diff <= float(tolerance["rel"])
        rows.append((name, metric, expected, value, abs_diff, abs_pass or rel_pass, rel_pass and not abs_pass))
    return rows


def relative_difference(row: tuple) -> float:
    """Relative difference of a comparison row, with the runner's floor on the denominator."""
    return row[4] / max(abs(row[2]), REL_DENOM_MIN)


def report(rows: list[tuple], cases: int) -> None:
    """Print the comparison table and exit non-zero unless every expected field passes.

    Args:
        rows: Rows from :func:`compare`.
        cases: Number of fixtures compared.

    Raises:
        SystemExit: With status 1 if a field fails or the case or field count
            differs from the count this worksheet covers.
    """
    print()
    print("Comparison with fixture `expected` (pass: abs diff <= tolerance.abs or rel diff <= tolerance.rel)")
    print(f"{'fixture':<28} {'metric':<32} {'expected':>24} {'computed':>24} {'abs diff':>10} result")
    for name, metric, expected, value, abs_diff, passed, _ in rows:
        print(
            f"{name:<28} {metric:<32} {expected!r:>24} {value!r:>24} {abs_diff:>10.3e} {'PASS' if passed else 'FAIL'}"
        )
    rel_only = [f"{name}.{metric}" for name, metric, _, _, _, _, by_rel in rows if by_rel]
    print(f"passed on the relative tolerance only ({len(rel_only)}): {', '.join(rel_only) or 'none'}")
    worst = max(rows, key=lambda row: row[4])
    print(f"largest absolute difference: {worst[0]}.{worst[1]} {worst[4]!r}")
    worst = max(rows, key=relative_difference)
    print(f"largest relative difference: {worst[0]}.{worst[1]} {relative_difference(worst)!r}")
    passed_count = sum(1 for row in rows if row[5])
    print(f"{cases} cases, {len(rows)} fields, {passed_count} PASS, {len(rows) - passed_count} FAIL")
    if passed_count != len(rows) or cases != EXPECTED_CASES or len(rows) != EXPECTED_FIELDS:
        print(f"FAILED: expected {EXPECTED_CASES} cases and {EXPECTED_FIELDS} fields, all passing")
        raise SystemExit(1)


def main() -> None:
    """Print the reference values of every FX fixture, then the comparison table."""
    getcontext().prec = DECIMAL_PRECISION
    print("QuantLib", ql.__version__, "NumPy", np.__version__)
    rows = []
    cases = 0
    for path in sorted(GOLDENS.glob("fx_*/*.json")):
        fixture = json.loads(path.read_text(), parse_float=Decimal)
        print(f"{fixture['metadata']['name']} reference values (quote currency; Greeks as in the module docstring)")
        values = reference_values(fixture)
        for metric, value in values.items():
            print(f"  {metric} = {value!r}")
        rows.extend(compare(fixture, values))
        cases += 1
    report(rows, cases)


if __name__ == "__main__":
    main()
