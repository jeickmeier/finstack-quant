"""Regenerate ``data/barrier_boundary_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/valuations/exotics/tests/barrier_option/generate_barrier_boundary_quantlib.py

Record CORE-CONVENTIONS-020 boundary rows at the equity barrier consumers. One
Black-Scholes market (flat continuous Actual/365F rate and dividend yield,
constant volatility, one-year expiry) values a continuously monitored option
whose spot sits on, beyond, or one binary64 step short of the barrier:

* ``adjacent``: spot is ``nextafter(H)`` on the unhit side, so no hit has
  occurred; QuantLib ``AnalyticBarrierEngine`` prices the live option. It pays a
  knock-out rebate at the hit and a knock-in rebate at expiry on no hit.
* ``equal`` / ``beyond``: spot is ``H`` or past it, an inclusive hit at the
  valuation-date observation. A knock-in is then the vanilla option
  (QuantLib ``AnalyticEuropeanEngine``); a knock-out pays only its rebate, the
  full amount when paid at the hit and the rebate times QuantLib's expiry
  discount factor when paid at expiry. QuantLib's barrier engine itself refuses
  a touched barrier, so it supplies no value for these rows.

``seasoned`` rows hold a discretely monitored option whose past observation
recorded a hit: a knock-in is the vanilla at the live spot and a knock-out keeps
only its at-expiry rebate, discounted from the valuation date to expiry. A
recorded hit does not show whether at-hit cash settled, so no at-hit row exists.
"""

from __future__ import annotations

import datetime as dt
import json
import math
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "barrier_boundary_quantlib.json"
SCRIPT = "finstack-quant/valuations/exotics/tests/barrier_option/generate_barrier_boundary_quantlib.py"
COMMAND = f"uv run --no-sync python {SCRIPT}"

AS_OF = ql.Date(30, 4, 2026)
EXPIRY = ql.Date(30, 4, 2027)
RATE = 0.05
DIVIDEND_YIELD = 0.02
VOLATILITY = 0.20
STRIKE = 100.0
REBATE = 3.0
UP_BARRIER = 120.0
DOWN_BARRIER = 80.0
LIVE_SPOT = 100.0
# Both libraries evaluate the same closed forms; the bound is the 5e-9 relative
# normal-CDF agreement between them applied to the 100-unit spot scale.
CLOSED_FORM_TOLERANCE = 5e-7
CLOSED_FORM_REASON = (
    "QuantLib and Finstack evaluate the same Reiner-Rubinstein / Black-Scholes closed form; the bound is "
    "the 5e-9 relative normal-CDF agreement between the two libraries on the 100-unit spot scale."
)
EXACT_TOLERANCE = 1e-12
EXACT_REASON = "A fixed rebate or rebate times one discount factor; only binary64 rounding separates the values."

BARRIER_TYPES = {
    "up_and_out": (ql.Barrier.UpOut, UP_BARRIER, True, True),
    "up_and_in": (ql.Barrier.UpIn, UP_BARRIER, True, False),
    "down_and_out": (ql.Barrier.DownOut, DOWN_BARRIER, False, True),
    "down_and_in": (ql.Barrier.DownIn, DOWN_BARRIER, False, False),
}
OPTION_TYPES = {"call": ql.Option.Call, "put": ql.Option.Put}


def process(spot: float) -> ql.BlackScholesMertonProcess:
    """Flat Black-Scholes-Merton process at ``spot``."""
    day_count = ql.Actual365Fixed()
    return ql.BlackScholesMertonProcess(
        ql.QuoteHandle(ql.SimpleQuote(spot)),
        ql.YieldTermStructureHandle(ql.FlatForward(AS_OF, DIVIDEND_YIELD, day_count, ql.Continuous)),
        ql.YieldTermStructureHandle(ql.FlatForward(AS_OF, RATE, day_count, ql.Continuous)),
        ql.BlackVolTermStructureHandle(ql.BlackConstantVol(AS_OF, ql.NullCalendar(), VOLATILITY, day_count)),
    )


def expiry_discount_factor() -> float:
    """QuantLib discount factor from the valuation date to expiry."""
    curve = ql.FlatForward(AS_OF, RATE, ql.Actual365Fixed(), ql.Continuous)
    return curve.discount(EXPIRY)


def barrier_npv(barrier_type: str, option_type: str, spot: float) -> float:
    """QuantLib analytic continuous barrier NPV of a live (untouched) option."""
    ql_type, barrier, _, _ = BARRIER_TYPES[barrier_type]
    option = ql.BarrierOption(
        ql_type,
        barrier,
        REBATE,
        ql.PlainVanillaPayoff(OPTION_TYPES[option_type], STRIKE),
        ql.EuropeanExercise(EXPIRY),
    )
    option.setPricingEngine(ql.AnalyticBarrierEngine(process(spot)))
    return option.NPV()


def vanilla_npv(option_type: str, spot: float) -> float:
    """QuantLib analytic European NPV."""
    option = ql.VanillaOption(ql.PlainVanillaPayoff(OPTION_TYPES[option_type], STRIKE), ql.EuropeanExercise(EXPIRY))
    option.setPricingEngine(ql.AnalyticEuropeanEngine(process(spot)))
    return option.NPV()


def spot_for(position: str, barrier: float, is_up: bool) -> float:
    """Spot on, beyond, or one binary64 step short of the barrier."""
    if position == "equal":
        return barrier
    if position == "beyond":
        return barrier * (1.05 if is_up else 0.95)
    return math.nextafter(barrier, 0.0 if is_up else math.inf)


def boundary_case(barrier_type: str, option_type: str, position: str, timing: str) -> dict[str, object]:
    """One continuously monitored boundary row."""
    _, barrier, is_up, is_out = BARRIER_TYPES[barrier_type]
    spot = spot_for(position, barrier, is_up)
    if position == "adjacent":
        expected, source = barrier_npv(barrier_type, option_type, spot), "AnalyticBarrierEngine"
        tolerance, reason = CLOSED_FORM_TOLERANCE, CLOSED_FORM_REASON
    elif not is_out:
        expected, source = vanilla_npv(option_type, spot), "AnalyticEuropeanEngine"
        tolerance, reason = CLOSED_FORM_TOLERANCE, CLOSED_FORM_REASON
    elif timing == "at_hit":
        expected, source = REBATE, "rebate paid at the valuation-date hit"
        tolerance, reason = EXACT_TOLERANCE, EXACT_REASON
    else:
        expected, source = REBATE * expiry_discount_factor(), "rebate x FlatForward.discount(expiry)"
        tolerance, reason = EXACT_TOLERANCE, EXACT_REASON
    return {
        "id": f"{barrier_type}_{option_type}_{position}_{timing}",
        "barrier_type": barrier_type,
        "option_type": option_type,
        "position": position,
        "spot": spot,
        "barrier": barrier,
        "rebate_timing": timing,
        "source": source,
        "expected_pv": expected,
        "abs_tolerance": tolerance,
        "tolerance_reason": reason,
    }


def seasoned_case(barrier_type: str, option_type: str, timing: str) -> dict[str, object]:
    """A discretely monitored option whose past observation recorded a hit."""
    _, barrier, _, is_out = BARRIER_TYPES[barrier_type]
    if is_out:
        expected, source = REBATE * expiry_discount_factor(), "rebate x FlatForward.discount(expiry)"
        tolerance, reason = EXACT_TOLERANCE, EXACT_REASON
    else:
        expected, source = vanilla_npv(option_type, LIVE_SPOT), "AnalyticEuropeanEngine"
        tolerance, reason = CLOSED_FORM_TOLERANCE, CLOSED_FORM_REASON
    return {
        "id": f"seasoned_{barrier_type}_{option_type}_{timing}",
        "barrier_type": barrier_type,
        "option_type": option_type,
        "position": "seasoned_hit",
        "spot": LIVE_SPOT,
        "barrier": barrier,
        "rebate_timing": timing,
        "source": source,
        "expected_pv": expected,
        "abs_tolerance": tolerance,
        "tolerance_reason": reason,
    }


def main() -> None:
    """Write the regenerated fixture."""
    ql.Settings.instance().evaluationDate = AS_OF
    cases = []
    for barrier_type, (_, _, _, is_out) in BARRIER_TYPES.items():
        timings = ["at_hit", "at_expiry"] if is_out else ["at_expiry"]
        for option_type in OPTION_TYPES:
            for position in ["adjacent", "equal", "beyond"]:
                # QuantLib pays a live knock-out rebate at the hit only.
                position_timings = ["at_hit"] if position == "adjacent" and is_out else timings
                cases.extend(boundary_case(barrier_type, option_type, position, t) for t in position_timings)
            # A recorded hit does not show whether at-hit cash settled, so only
            # the at-expiry rebate has a reference value.
            cases.append(seasoned_case(barrier_type, option_type, "at_expiry"))
    suite = {
        "meta": {
            "suite_id": "barrier_boundary_quantlib",
            "description": (
                "Equity barrier values on, beyond and one binary64 step short of the barrier, plus recorded "
                "historical hits (record CORE-CONVENTIONS-020)."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_barrier_boundary_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": SCRIPT,
                "command": COMMAND,
            },
            "status": "certified",
            "schema_version": 1,
        },
        "market": {
            "as_of": "2026-04-30",
            "expiry": "2027-04-30",
            "day_count": "act_365f",
            "rate": RATE,
            "dividend_yield": DIVIDEND_YIELD,
            "volatility": VOLATILITY,
            "strike": STRIKE,
            "rebate": REBATE,
        },
        "cases": cases,
    }
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
