"""Independent replication reference for the ATM CMS-10Y floorlet fixture.

Run with ``uv run --no-sync python goldens/generators/academic/cms_floorlet_reference.py``;
add ``--write`` to refresh this internal formula fixture's reference values.

The accepted model (VALUATIONS-RATES-12-CMS-REPLICATION, Decision #18 Option A)
uses the finite-support ``[L, U]`` piecewise-linear call-price chord law over
the fixture's authored quoted strike strip (Davis and Hobson, 2007), with
discrete annuity-measure atom masses ``p_i = s_right - s_left`` and dated
flat-yield Hagan (2003) payment weights ``h_i = w(r_i) / w(F)`` normalized by
``Z = sum(p_i * h_i)``. DV01 is the central difference of the same discrete
chord law under a +/-1bp parallel move of the continuous flat rate, volatility
and authored support ``[L, U]`` fixed.

For cross-check provenance, the continuous 400-point Gauss-Legendre integral
over the lognormal density (2969.6919) and QuantLib's ``NumericHaganPricer``
(which normalizes by ``h(F)``) are both reported in ``metadata.source_detail``.
"""

import argparse
from itertools import pairwise
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "goldens/data/pricing/published/cms_option/usd_10y_cms_floorlet_atm_hagan_ref.json"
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


def norm_cdf(x: float) -> float:
    """Standard normal cumulative distribution function."""
    return 0.5 * math.erfc(-x / math.sqrt(2.0))


def black_call(forward: float, strike: float, time: float, vol: float) -> float:
    """Undiscounted Black-76 unit call price."""
    stddev = vol * math.sqrt(time)
    d1 = (math.log(forward / strike) + 0.5 * stddev * stddev) / stddev
    d2 = d1 - stddev
    return forward * norm_cdf(d1) - strike * norm_cdf(d2)


def reference_swap(
    spec: dict, valuation: ql.Date, shift: float
) -> tuple[float, ql.Date, ql.Date, list[tuple[float, float]], float]:
    """Return ``(forward, fixing, pay, dated_fixed_periods, discount_pay)``."""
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
    periods = [(DAY_COUNT.yearFraction(a, b), DAY_COUNT.yearFraction(start, b)) for a, b in pairwise(schedule)]
    annuity = sum(DAY_COUNT.yearFraction(a, b) * discount(b) for a, b in pairwise(schedule))
    forward = (discount(schedule[0]) - discount(schedule[-1])) / annuity
    return forward, fixing, pay, periods, discount(pay)


def chord_law_value(fixture: dict, spec: dict, valuation: ql.Date, shift: float) -> float:
    """Floorlet PV under the Rec 12 finite-support piecewise-linear call-price chord law."""
    forward, fixing, pay, periods, discount_pay = reference_swap(spec, valuation, shift)
    start = CALENDAR.advance(fixing, 2, ql.Days)
    time = DAY_COUNT.yearFraction(valuation, fixing)
    delta = DAY_COUNT.yearFraction(start, pay)
    support = spec["replication_support"]
    lower = float(support["lower"])
    upper = float(support["upper"])
    vol_surface = next(item for item in fixture["market"]["envelope"]["prior_market"] if item["kind"] == "vol_surface")
    strikes = [float(k) for k in vol_surface["secondary_values"]]
    if not (lower < forward < upper):
        raise ValueError(f"forward {forward} outside support ({lower}, {upper})")
    if any(not (lower < k < upper) for k in strikes):
        raise ValueError("quoted strikes must lie strictly inside (lower, upper)")

    nodes = [(lower, forward - lower)]
    nodes.extend((k, black_call(forward, k, time, VOLATILITY)) for k in strikes)
    nodes.append((upper, 0.0))

    slopes = [(c1 - c0) / (k1 - k0) for (k0, c0), (k1, c1) in pairwise(nodes)]
    if any(s < -1.0 - 1e-12 or s > 1e-12 for s in slopes):
        raise ValueError("secant slope violates [-1, 0]")
    if any(b < a - 1e-12 for a, b in pairwise(slopes)):
        raise ValueError("secant slopes are not nondecreasing")

    left_slopes = [-1.0, *slopes]
    right_slopes = [*slopes, 0.0]
    atoms = [(nodes[i][0], right_slopes[i] - left_slopes[i]) for i in range(len(nodes))]
    mass_sum = sum(p for _, p in atoms)
    mean_check = sum(r * p for r, p in atoms)
    if abs(mass_sum - 1.0) > 1e-12 or abs(mean_check - forward) > 1e-12:
        raise ValueError(f"atom moments failed: mass={mass_sum}, mean={mean_check} vs F={forward}")

    def weight(r: float) -> float:
        q = 1.0 + r / PAYMENTS_PER_YEAR
        a_flat = sum(alpha * q ** (-PAYMENTS_PER_YEAR * u) for alpha, u in periods)
        return (q ** (-PAYMENTS_PER_YEAR * delta)) / a_flat

    w_fwd = weight(forward)
    strike = float(spec["strike"])
    norm = sum(p * (weight(r) / w_fwd) for r, p in atoms)
    payoff = sum(p * (weight(r) / w_fwd) * max(strike - r, 0.0) for r, p in atoms)
    notional = float(spec["notional"]["amount"])
    return notional * spec["accrual_fractions"][0] * discount_pay * (payoff / norm)


def value(spec: dict, valuation: ql.Date, shift: float) -> float:
    """Continuous 400-point Gauss-Legendre cross-check over the lognormal density."""
    forward, fixing, pay, _, discount_pay = reference_swap(spec, valuation, shift)
    start = CALENDAR.advance(fixing, 2, ql.Days)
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
    return notional * spec["accrual_fractions"][0] * discount_pay * expectation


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
    npv = chord_law_value(fixture, spec, valuation, 0.0)
    dv01 = (chord_law_value(fixture, spec, valuation, 1e-4) - chord_law_value(fixture, spec, valuation, -1e-4)) / 2.0
    gl_npv = value(spec, valuation, 0.0)
    cross_check = quantlib_cross_check(spec, valuation)
    print(
        f"chord npv {npv!r} dv01 {dv01!r} "
        f"| continuous 400pt GL npv {gl_npv!r} | quantlib h(F)-normalized npv {cross_check!r}"
    )
    if not parser.parse_args().write:
        return
    fixture["expected"] = {"dv01": dv01, "npv": npv}
    reason = (
        "Same accepted finite-support piecewise-linear call-price chord law (Rates Rec 12, Decision #18 Option A) "
        "computed independently in Python over the fixture's 11 quoted strikes with exact discrete atom masses and "
        "dated flat-yield payment weights; tight 1e-7 relative tolerance covers rounding only."
    )
    fixture["tolerances"] = {
        "dv01": {"rel": 1e-7, "tolerance_reason": reason},
        "npv": {"rel": 1e-7, "tolerance_reason": reason},
    }
    meta = fixture["metadata"]
    meta["description"] = (
        "Single-period ATM CMS-10Y floorlet priced by finite-support [0.0005, 0.5] piecewise-linear call-price "
        "chord-law static replication (Rates Rec 12, Decision #18 Option A) against an independent Python reference."
    )
    meta["source_detail"] = (
        "Discrete finite-support [0.0005, 0.5] piecewise-linear call-price chord law (VALUATIONS-RATES-12-CMS-"
        "REPLICATION, Decision #18 Option A) over the fixture's 11 quoted strikes [0.001..0.2] (flat 20% Black "
        "vol, flat 4% continuous Act/365F curve, forward rebuilt on the adjusted semiannual Act/365F schedule "
        "from 2027-05-20), with exact atom masses p_i = s_right - s_left and dated flat-yield payment weights "
        "h_i = w(r_i)/w(F) normalized by sum(p_i * h_i); DV01 by a central +/-1bp parallel move of the rate, "
        "vol and support fixed. "
        f"Cross-checks: continuous 400-point Gauss-Legendre integral over the lognormal density gives {gl_npv:.6f}, "
        f"and QuantLib {ql.__version__} NumericHaganPricer (normalized by h(F)) gives {cross_check:.4f}."
    )
    meta["regen_command"] = "uv run --no-sync python goldens/generators/academic/cms_floorlet_reference.py --write"
    meta["captured_by"] = meta["last_reviewed_by"] = "finstack-quant"
    meta["captured_on"] = meta["last_reviewed_on"] = "2026-12-31"
    FIXTURE.write_text(json.dumps(fixture, indent=2, ensure_ascii=False) + "\n")
    print(f"wrote {FIXTURE}")


if __name__ == "__main__":
    main()
