"""Independent replication reference for the ATM CMS-10Y floorlet fixture.

Run with ``uv run --no-sync python goldens/generators/academic/cms_floorlet_reference.py``;
add ``--write`` to refresh this internal formula fixture's reference values.

The model is the one ``static_replication`` documents: the 10Y swap rate is
lognormal under the annuity measure, the payment is mapped to the annuity
with Hagan's (2003) standard function ``h(s) = (1 + s/m)^(-m * delay) / A(s)``,
and the replication is normalized by ``E[h(S)]``. Here the expectation is a
Gauss-Legendre integral over the lognormal density, with the forward swap rate
built in closed form from the flat curve on the adjusted reference-swap
schedule. QuantLib supplies only business-day adjustment of schedule dates,
and its ``NumericHaganPricer`` (which normalizes by ``h(F)``) is reported as a
cross-check. DV01 is the central difference of the same integral under a
+/-1bp parallel move of the continuous rate, volatility fixed.

The fixture's former reference, 3076.90, came from a hand-derived Hagan
first-order formula whose convexity adjustment was 0.52bp; the adjustment for
this contract is 3.2bp, and the 3.5% gap that formula left was attributed to
replication error and absorbed by a 10% band.
"""

import argparse
from itertools import pairwise
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = (
    ROOT
    / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens/cms_option/usd_10y_cms_floorlet_atm_hagan_ref.json"
)
RATE = 0.04
VOLATILITY = 0.20
TENOR_YEARS = 10
PAYMENTS_PER_YEAR = 2.0
CALENDAR = ql.UnitedStates(ql.UnitedStates.GovernmentBond)
DAY_COUNT = ql.Actual365Fixed()
NODES, WEIGHTS = np.polynomial.legendre.leggauss(400)


def iso(value: str) -> ql.Date:
    """QuantLib date from an ISO string."""
    return ql.Date(value, "%Y-%m-%d")


def check(fixture: dict) -> dict:
    """Return the instrument spec after checking the contract this reference assumes."""
    spec = fixture["instrument"]["instrument"]["spec"]
    expected = {
        "option_type": "put",
        "fixing_dates": ["2027-05-18"],
        "payment_dates": ["2027-05-18"],
        "accrual_fractions": [1.0],
        "cms_tenor": {"count": TENOR_YEARS, "unit": "years"},
        "swap_fixed_frequency": {"count": 6, "unit": "months"},
        "swap_fixed_day_count": "act_365f",
        "index_id": "USD-LIBOR-3M",
    }
    for key, value in expected.items():
        if spec[key] != value:
            msg = f"reference assumes {key} = {value!r}, fixture has {spec[key]!r}"
            raise ValueError(msg)
    if fixture["model"] != "static_replication":
        raise ValueError("reference assumes the static_replication model")
    return spec


def value(spec: dict, valuation: ql.Date, shift: float) -> float:
    """Floorlet PV under a parallel shift of the flat continuous rate."""
    rate = RATE + shift

    def discount(date: ql.Date) -> float:
        return math.exp(-rate * DAY_COUNT.yearFraction(valuation, date))

    fixing = iso(spec["fixing_dates"][0])
    pay = iso(spec["payment_dates"][0])
    start = CALENDAR.advance(fixing, 2, ql.Days)
    end = start + ql.Period(TENOR_YEARS, ql.Years)
    schedule = list(
        ql.Schedule(
            start,
            end,
            ql.Period(6, ql.Months),
            CALENDAR,
            ql.ModifiedFollowing,
            ql.ModifiedFollowing,
            ql.DateGeneration.Backward,
            False,
        )
    )
    annuity = sum(DAY_COUNT.yearFraction(a, b) * discount(b) for a, b in pairwise(schedule))
    # Single curve: the floating leg telescopes on the adjusted dates.
    forward = (discount(schedule[0]) - discount(schedule[-1])) / annuity
    time = DAY_COUNT.yearFraction(valuation, fixing)
    exponent = PAYMENTS_PER_YEAR * DAY_COUNT.yearFraction(start, pay)
    strike = float(spec["strike"])
    deviation = VOLATILITY * math.sqrt(time)
    drift = -0.5 * VOLATILITY**2 * time

    def integral(lower: float, upper: float, put: bool) -> float:
        """Gauss-Legendre integral over standard normal z in [lower, upper]."""
        z = 0.5 * (upper - lower) * NODES + 0.5 * (upper + lower)
        weights = 0.5 * (upper - lower) * WEIGHTS * np.exp(-0.5 * z * z) / math.sqrt(2.0 * math.pi)
        rates = forward * np.exp(drift + deviation * z)
        level = (1.0 - (1.0 + rates / PAYMENTS_PER_YEAR) ** (-PAYMENTS_PER_YEAR * TENOR_YEARS)) / rates
        mapping = (1.0 + rates / PAYMENTS_PER_YEAR) ** (-exponent) / level
        return float(np.sum(weights * mapping * ((strike - rates) if put else 1.0)))

    # The put payoff is smooth below the strike and zero above it, so its
    # integral stops at the strike's z; the normalization spans the density.
    kink = (math.log(strike / forward) - drift) / deviation
    expectation = integral(-12.0, kink, put=True) / (integral(-12.0, kink, put=False) + integral(kink, 12.0, put=False))
    notional = float(spec["notional"]["amount"])
    return notional * spec["accrual_fractions"][0] * discount(pay) * expectation


def quantlib_cross_check(spec: dict, valuation: ql.Date) -> float:
    """QuantLib NumericHaganPricer floorlet, normalized by h(F), with the vol clock pinned to the valuation date."""
    ql.Settings.instance().evaluationDate = valuation
    curve = ql.YieldTermStructureHandle(ql.FlatForward(valuation, RATE, DAY_COUNT, ql.Continuous))
    ibor = ql.IborIndex(
        "USD-3M", ql.Period(3, ql.Months), 2, ql.USDCurrency(), CALENDAR, ql.ModifiedFollowing, False, DAY_COUNT, curve
    )
    index = ql.SwapIndex(
        "USD-CMS",
        ql.Period(TENOR_YEARS, ql.Years),
        2,
        ql.USDCurrency(),
        CALENDAR,
        ql.Period(6, ql.Months),
        ql.ModifiedFollowing,
        DAY_COUNT,
        ibor,
        curve,
    )
    vol = ql.SwaptionVolatilityStructureHandle(
        ql.ConstantSwaptionVolatility(valuation, CALENDAR, ql.ModifiedFollowing, VOLATILITY, DAY_COUNT)
    )
    pricer = ql.NumericHaganPricer(
        vol, ql.GFunctionFactory.Standard, ql.QuoteHandle(ql.SimpleQuote(0.0)), 0.0, 1.0, 1e-10
    )
    start = CALENDAR.advance(iso(spec["fixing_dates"][0]), 2, ql.Days)
    coupon = ql.CmsCoupon(
        iso(spec["payment_dates"][0]), 1.0, start, start + 365, 2, index, 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT
    )
    coupon.setPricer(pricer)
    coupon.rate()
    return float(spec["notional"]["amount"]) * pricer.floorletPrice(float(spec["strike"]))


def main() -> None:
    """Print, and with ``--write`` store, the reference values."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Refresh the fixture's reference values")
    fixture = json.loads(FIXTURE.read_text())
    spec = check(fixture)
    valuation = iso(fixture["metadata"]["valuation_date"])
    npv = value(spec, valuation, 0.0)
    dv01 = (value(spec, valuation, 1e-4) - value(spec, valuation, -1e-4)) / 2.0
    cross_check = quantlib_cross_check(spec, valuation)
    print(f"npv {npv!r} dv01 {dv01!r} quantlib h(F)-normalized npv {cross_check!r}")
    if not parser.parse_args().write:
        return
    fixture["expected"] = {"dv01": dv01, "npv": npv}
    reason = (
        "Same model computed independently: Gauss-Legendre quadrature of the replication integral against the "
        "pricer's adaptive Simpson in log strike, with the forward rebuilt in closed form. The band covers "
        "both integration budgets."
    )
    fixture["tolerances"] = {
        "dv01": {"rel": 1e-7, "tolerance_reason": reason},
        "npv": {"rel": 1e-7, "tolerance_reason": reason},
    }
    meta = fixture["metadata"]
    meta["description"] = (
        "Single-period ATM CMS-10Y floorlet priced by static replication against an independent replication "
        "integral. Locks the replication's put branch (the Task-8 sign fix) at the JSON-framework level."
    )
    meta["source_detail"] = (
        "Replication integral of Hagan's (2003) standard annuity mapping, h(s) = (1+s/2)^(-2*delay)/A(s), "
        "normalized by E[h(S)], over a lognormal 10Y swap rate (flat 20% vol, flat 4% continuous Act/365F "
        "curve, forward rebuilt on the adjusted semiannual Act/365F schedule from 2027-05-20), by 400-point "
        "Gauss-Legendre quadrature split at the strike; DV01 by a central +/-1bp parallel move of the rate, vol fixed. "
        f"Cross-check: QuantLib {ql.__version__} NumericHaganPricer, which normalizes by h(F), gives "
        f"{cross_check:.4f}. The former reference, 3076.90 from a hand-derived first-order formula, used a "
        "0.52bp convexity adjustment where this contract's is 3.2bp."
    )
    meta["regen_command"] = "uv run --no-sync python goldens/generators/academic/cms_floorlet_reference.py --write"
    meta["captured_by"] = meta["last_reviewed_by"] = "finstack-quant"
    meta["captured_on"] = meta["last_reviewed_on"] = "2026-12-05"
    FIXTURE.write_text(json.dumps(fixture, indent=2, ensure_ascii=False) + "\n")
    print(f"wrote {FIXTURE}")


if __name__ == "__main__":
    main()
