"""Regenerate ``data/fx_barrier_boundary_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/valuations/fx/tests/fx_barrier_option/generate_fx_barrier_boundary_quantlib.py

Record CORE-CONVENTIONS-020 boundary rows at the FX barrier and FX touch
consumers. One Garman-Kohlhagen market (flat continuous Actual/365F domestic USD
and foreign EUR rates, constant volatility, one-year expiry) values continuously
monitored EUR/USD contracts whose spot sits on, beyond, or one binary64 step
short of the barrier:

* ``adjacent``: spot is ``nextafter(H)`` on the unhit side, so no hit has
  occurred. QuantLib ``AnalyticBarrierEngine`` prices a barrier option (knock-out
  rebate at the hit, knock-in rebate at expiry on no hit) and
  ``AnalyticDigitalAmericanEngine`` / ``AnalyticDigitalAmericanKOEngine`` price a
  one-touch / no-touch cash payout.
* ``equal`` / ``beyond``: spot is ``H`` or past it, an inclusive hit at the
  valuation-date observation. A knock-in barrier is the vanilla
  (``AnalyticEuropeanEngine``); a knock-out barrier keeps only its rebate, the
  full amount at the hit or the rebate times QuantLib's domestic expiry discount
  factor at expiry. A one-touch pays its payout now (at hit) or discounted from
  expiry; a no-touch pays nothing. QuantLib's barrier engines refuse a touched
  barrier, so they supply no value for these rows.

``seasoned`` rows hold a contract whose monitoring window opened before the
valuation date with a recorded hit: a knock-in is the vanilla at the live spot,
an at-expiry knock-out rebate or one-touch payout is discounted from expiry, and
a no-touch pays nothing. A recorded hit does not show whether at-hit cash
settled, so no at-hit row exists.

Barrier values are per unit of EUR notional times ``NOTIONAL``; touch values are
in USD for ``PAYOUT``.
"""

from __future__ import annotations

import datetime as dt
import json
import math
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "fx_barrier_boundary_quantlib.json"
SCRIPT = "finstack-quant/valuations/fx/tests/fx_barrier_option/generate_fx_barrier_boundary_quantlib.py"
COMMAND = f"uv run --no-sync python {SCRIPT}"

AS_OF = ql.Date(30, 4, 2026)
EXPIRY = ql.Date(30, 4, 2027)
DOMESTIC_RATE = 0.04
FOREIGN_RATE = 0.025
VOLATILITY = 0.10
STRIKE = 1.10
LIVE_SPOT = 1.10
UP_BARRIER = 1.25
DOWN_BARRIER = 0.95
NOTIONAL = 1_000_000.0
REBATE_PER_UNIT = 0.01
PAYOUT = 100_000.0
# Both libraries evaluate the same closed forms; the bound is the 5e-9 relative
# normal-CDF agreement between them applied to the 100,000-unit cash scale.
CLOSED_FORM_TOLERANCE = 5e-4
CLOSED_FORM_REASON = (
    "QuantLib and Finstack evaluate the same Reiner-Rubinstein / Garman-Kohlhagen closed form; the bound is "
    "the 5e-9 relative normal-CDF agreement between the two libraries on the 100,000 USD cash scale."
)
EXACT_TOLERANCE = 1e-8
EXACT_REASON = "A fixed cash amount or that amount times one discount factor; only binary64 rounding separates them."

BARRIER_TYPES = {
    "up_and_out": (ql.Barrier.UpOut, UP_BARRIER, True, True),
    "up_and_in": (ql.Barrier.UpIn, UP_BARRIER, True, False),
    "down_and_out": (ql.Barrier.DownOut, DOWN_BARRIER, False, True),
    "down_and_in": (ql.Barrier.DownIn, DOWN_BARRIER, False, False),
}
OPTION_TYPES = {"call": ql.Option.Call, "put": ql.Option.Put}


def process(spot: float) -> ql.GarmanKohlagenProcess:
    """Flat Garman-Kohlhagen process at ``spot``."""
    day_count = ql.Actual365Fixed()
    return ql.GarmanKohlagenProcess(
        ql.QuoteHandle(ql.SimpleQuote(spot)),
        ql.YieldTermStructureHandle(ql.FlatForward(AS_OF, FOREIGN_RATE, day_count, ql.Continuous)),
        ql.YieldTermStructureHandle(ql.FlatForward(AS_OF, DOMESTIC_RATE, day_count, ql.Continuous)),
        ql.BlackVolTermStructureHandle(ql.BlackConstantVol(AS_OF, ql.NullCalendar(), VOLATILITY, day_count)),
    )


def domestic_discount_factor() -> float:
    """QuantLib domestic discount factor from the valuation date to expiry."""
    return ql.FlatForward(AS_OF, DOMESTIC_RATE, ql.Actual365Fixed(), ql.Continuous).discount(EXPIRY)


def spot_for(position: str, barrier: float, is_up: bool) -> float:
    """Spot on, beyond, or one binary64 step short of the barrier."""
    if position == "equal":
        return barrier
    if position == "beyond":
        return barrier * (1.05 if is_up else 0.95)
    if position == "adjacent":
        return math.nextafter(barrier, 0.0 if is_up else math.inf)
    return LIVE_SPOT


def barrier_npv(barrier_type: str, option_type: str, spot: float) -> float:
    """QuantLib analytic continuous barrier NPV of a live option, scaled to the notional."""
    ql_type, barrier, _, _ = BARRIER_TYPES[barrier_type]
    option = ql.BarrierOption(
        ql_type,
        barrier,
        REBATE_PER_UNIT,
        ql.PlainVanillaPayoff(OPTION_TYPES[option_type], STRIKE),
        ql.EuropeanExercise(EXPIRY),
    )
    option.setPricingEngine(ql.AnalyticBarrierEngine(process(spot)))
    return option.NPV() * NOTIONAL


def vanilla_npv(option_type: str, spot: float) -> float:
    """QuantLib analytic European NPV scaled to the notional."""
    option = ql.VanillaOption(ql.PlainVanillaPayoff(OPTION_TYPES[option_type], STRIKE), ql.EuropeanExercise(EXPIRY))
    option.setPricingEngine(ql.AnalyticEuropeanEngine(process(spot)))
    return option.NPV() * NOTIONAL


def touch_npv(*, spot: float, barrier: float, up: bool, no_touch: bool, at_expiry: bool) -> float:
    """QuantLib analytic one-touch / no-touch NPV of a live (untouched) contract."""
    option = ql.VanillaOption(
        ql.CashOrNothingPayoff(ql.Option.Call if up else ql.Option.Put, barrier, PAYOUT),
        ql.AmericanExercise(AS_OF, EXPIRY, at_expiry),
    )
    engine = ql.AnalyticDigitalAmericanKOEngine if no_touch else ql.AnalyticDigitalAmericanEngine
    option.setPricingEngine(engine(process(spot)))
    return option.NPV()


def row(case_id: str, source: str, expected: float, *, exact: bool, **fields: object) -> dict[str, object]:
    """One fixture row with its reference source and tolerance."""
    return {
        "id": case_id,
        **fields,
        "source": source,
        "expected_pv": expected,
        "abs_tolerance": EXACT_TOLERANCE if exact else CLOSED_FORM_TOLERANCE,
        "tolerance_reason": EXACT_REASON if exact else CLOSED_FORM_REASON,
    }


def barrier_case(barrier_type: str, option_type: str, position: str, timing: str) -> dict[str, object]:
    """One FX barrier boundary row."""
    _, barrier, is_up, is_out = BARRIER_TYPES[barrier_type]
    spot = spot_for(position, barrier, is_up)
    fields = {
        "barrier_type": barrier_type,
        "option_type": option_type,
        "position": position,
        "spot": spot,
        "barrier": barrier,
        "rebate_timing": timing,
    }
    case_id = f"{barrier_type}_{option_type}_{position}_{timing}"
    if position == "adjacent":
        return row(
            case_id, "AnalyticBarrierEngine", barrier_npv(barrier_type, option_type, spot), exact=False, **fields
        )
    if not is_out:
        return row(case_id, "AnalyticEuropeanEngine", vanilla_npv(option_type, spot), exact=False, **fields)
    if timing == "at_hit":
        return row(case_id, "rebate paid at the valuation-date hit", REBATE_PER_UNIT * NOTIONAL, exact=True, **fields)
    expected = REBATE_PER_UNIT * NOTIONAL * domestic_discount_factor()
    return row(case_id, "rebate x domestic FlatForward.discount(expiry)", expected, exact=True, **fields)


def touch_case(touch_type: str, direction: str, position: str, timing: str) -> dict[str, object]:
    """One FX touch boundary row."""
    up = direction == "up"
    barrier = UP_BARRIER if up else DOWN_BARRIER
    spot = spot_for(position, barrier, up)
    no_touch = touch_type == "no_touch"
    fields = {
        "touch_type": touch_type,
        "barrier_direction": direction,
        "position": position,
        "spot": spot,
        "barrier": barrier,
        "payout_timing": timing,
    }
    case_id = f"{touch_type}_{direction}_{position}_{timing}"
    if position == "adjacent":
        engine = "AnalyticDigitalAmericanKOEngine" if no_touch else "AnalyticDigitalAmericanEngine"
        value = touch_npv(spot=spot, barrier=barrier, up=up, no_touch=no_touch, at_expiry=timing == "at_expiry")
        return row(case_id, engine, value, exact=False, **fields)
    if no_touch:
        return row(case_id, "no-touch extinguished by the hit", 0.0, exact=True, **fields)
    if timing == "at_hit":
        return row(case_id, "payout paid at the valuation-date hit", PAYOUT, exact=True, **fields)
    expected = PAYOUT * domestic_discount_factor()
    return row(case_id, "payout x domestic FlatForward.discount(expiry)", expected, exact=True, **fields)


def main() -> None:
    """Write the regenerated fixture."""
    ql.Settings.instance().evaluationDate = AS_OF
    barrier_cases = []
    for barrier_type, (_, _, _, is_out) in BARRIER_TYPES.items():
        timings = ["at_hit", "at_expiry"] if is_out else ["at_expiry"]
        for option_type in OPTION_TYPES:
            for position in ["adjacent", "equal", "beyond"]:
                # QuantLib pays a live knock-out rebate at the hit only.
                position_timings = ["at_hit"] if position == "adjacent" and is_out else timings
                barrier_cases.extend(barrier_case(barrier_type, option_type, position, t) for t in position_timings)
            barrier_cases.append(barrier_case(barrier_type, option_type, "seasoned_hit", "at_expiry"))
    touch_cases = []
    for direction in ["up", "down"]:
        for touch_type, timings in [("one_touch", ["at_hit", "at_expiry"]), ("no_touch", ["at_expiry"])]:
            for timing in timings:
                touch_cases.extend(
                    touch_case(touch_type, direction, p, timing) for p in ["adjacent", "equal", "beyond"]
                )
                if not (touch_type == "one_touch" and timing == "at_hit"):
                    touch_cases.append(touch_case(touch_type, direction, "seasoned_hit", timing))
    suite = {
        "meta": {
            "suite_id": "fx_barrier_boundary_quantlib",
            "description": (
                "FX barrier and touch values on, beyond and one binary64 step short of the barrier, plus recorded "
                "historical hits (record CORE-CONVENTIONS-020)."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_fx_barrier_boundary_quantlib.py in this directory.",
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
            "domestic_rate": DOMESTIC_RATE,
            "foreign_rate": FOREIGN_RATE,
            "volatility": VOLATILITY,
            "strike": STRIKE,
            "notional_eur": NOTIONAL,
            "rebate_usd": REBATE_PER_UNIT * NOTIONAL,
            "payout_usd": PAYOUT,
        },
        "barrier_cases": barrier_cases,
        "touch_cases": touch_cases,
    }
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
