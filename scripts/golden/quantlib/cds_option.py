"""Native QuantLib CDS option golden builder: single-name no-knockout front-end protection.

QuantLib's ``BlackCdsOptionEngine`` is Black on the forward spread with a frozen
risky annuity, plus front-end protection when the option does not knock out.
Finstack prices CDS options with the Bloomberg CDSO quadrature, whose forward
annuity excludes accrual on default and whose delivered protection runs one
day past maturity, so the two agree on the option value only to about 1e-3.
The one value both compute identically is the front-end protection a
no-knockout single-name payer receives for a default before expiry:
``(1 - R) * N * P(default before expiry) * DF(expiry)``. This fixture prices a
payer far out of the money at a 1% volatility, so the Black value is zero to
double precision and the price is exactly that protection.
"""

from __future__ import annotations

from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import SCHEMA, metadata, tolerance
from .credit import BUMP_BP, CDS_VALUATION_DATE, COUPON, FLAT_HAZARD, FLAT_RATE, NOTIONAL, RECOVERY, _flat_market

EXPIRY = "2026-06-22"
UNDERLYING_MATURITY = "2031-06-20"
VOLATILITY = 0.01
VOL_SURFACE_ID = "QL-CDSO-FLAT-1PCT"


def _quantlib_option(rate: float = FLAT_RATE) -> tuple[ql.CdsOption, float]:
    """Return the QuantLib no-knockout payer and its front-end protection computed by hand."""
    today = ql.DateParser.parseISO(CDS_VALUATION_DATE)
    ql.Settings.instance().evaluationDate = today
    expiry = ql.DateParser.parseISO(EXPIRY)
    discount = ql.YieldTermStructureHandle(ql.FlatForward(today, rate, ql.Actual365Fixed(), ql.Continuous, ql.Annual))
    default_curve = ql.DefaultProbabilityTermStructureHandle(
        ql.FlatHazardRate(today, ql.QuoteHandle(ql.SimpleQuote(FLAT_HAZARD)), ql.Actual365Fixed())
    )
    schedule = ql.Schedule(
        expiry,
        ql.DateParser.parseISO(UNDERLYING_MATURITY),
        ql.Period(3, ql.Months),
        ql.WeekendsOnly(),
        ql.Following,
        ql.Unadjusted,
        ql.DateGeneration.CDS,
        False,
    )
    underlying = ql.CreditDefaultSwap(
        ql.Protection.Buyer, NOTIONAL, COUPON, schedule, ql.Following, ql.Actual360(), True, True
    )
    underlying.setPricingEngine(
        ql.IsdaCdsEngine(
            default_curve,
            RECOVERY,
            discount,
            False,
            ql.IsdaCdsEngine.Taylor,
            ql.IsdaCdsEngine.HalfDayBias,
            ql.IsdaCdsEngine.Piecewise,
        )
    )
    option = ql.CdsOption(underlying, ql.EuropeanExercise(expiry), False)
    option.setPricingEngine(
        ql.BlackCdsOptionEngine(default_curve, RECOVERY, discount, ql.QuoteHandle(ql.SimpleQuote(VOLATILITY)))
    )
    front_end_protection = (
        (1.0 - RECOVERY) * NOTIONAL * default_curve.defaultProbability(expiry) * discount.discount(expiry)
    )
    return option, front_end_protection


def build_single_name_front_end_protection() -> dict[str, Any]:
    """Build the single-name no-knockout payer fixture that pins front-end protection."""
    option, front_end_protection = _quantlib_option()
    npv = option.NPV()
    dv01 = (_quantlib_option(FLAT_RATE + BUMP_BP)[0].NPV() - _quantlib_option(FLAT_RATE - BUMP_BP)[0].NPV()) / 2.0
    # Generator invariant: the Black part is zero, so the fixture pins only the protection.
    assert abs(npv - front_end_protection) <= 1e-9 * front_end_protection  # noqa: S101
    assert option.atmRate() < COUPON / 1.5  # noqa: S101 - payer is far out of the money
    market = _flat_market("cds_option_quantlib_front_end_protection_tier_a_wrap")
    market["envelope"]["prior_market"].append({
        "kind": "vol_surface",
        "id": VOL_SURFACE_ID,
        "expiries": [0.25, 1.0],
        "secondary_values": [0.001, 0.1],
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        "vols_row_major": [VOLATILITY] * 4,
    })
    reason = (
        "Deterministic front-end protection (1 - R) N P(default before expiry) DF(expiry) on flat curves; "
        "the out-of-the-money option part is zero at 1% volatility in both libraries, so only "
        "floating-point evaluation order differs."
    )
    return {
        "schema": SCHEMA,
        "metadata": metadata(
            name="cds_option_quantlib_single_name_front_end_protection",
            domain="credit.cds_option",
            description=(
                "QuantLib BlackCdsOptionEngine single-name no-knockout payer, far out of the money: "
                "the price is the front-end protection."
            ),
            product="cds_option_front_end_protection",
            valuation_date=CDS_VALUATION_DATE,
            source_detail=(
                f"QuantLib {ql.__version__}; CdsOption(knocksOut=false) with BlackCdsOptionEngine at "
                f"{VOLATILITY:.0%} volatility on a CDS from {EXPIRY} to {UNDERLYING_MATURITY} (IsdaCdsEngine), "
                "flat 1% Actual/365F hazard and flat 2% continuous Actual/365F discount curve. Strike and "
                "running coupon 100bp against a forward near 59bp, so the Black value is zero and the price "
                "is the front-end protection. Finstack's option value away from this limit follows the "
                "Bloomberg CDSO model and is not comparable to QuantLib's frozen-annuity Black."
            ),
        ),
        "kind": "pricing",
        "model": "bloomberg_cdso",
        "market": market,
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "cds_option",
                "spec": {
                    "id": "QL-CDSO-SN-FEP-20260622",
                    "strike": {"spread": str(COUPON)},
                    "option_type": "call",
                    "expiry": EXPIRY,
                    "underlying_maturity": UNDERLYING_MATURITY,
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "recovery_rate": RECOVERY,
                    "discount_curve_id": "USD-FLAT-2PCT",
                    "credit_curve_id": "QL-FLAT-HAZARD",
                    "vol_surface_id": VOL_SURFACE_ID,
                    "underlying_convention": "isda_na",
                    "knockout": False,
                    "underlying_is_index": False,
                    "coupon_bp": "100",
                    "settlement": "cash",
                    "protection_start_convention": "forward",
                    "attributes": {
                        "tags": ["golden", "quantlib", "cds-option", "front-end-protection"],
                        "meta": {
                            "quantlib_engine": "BlackCdsOptionEngine",
                            "quantlib_version": ql.__version__,
                        },
                    },
                },
            },
        },
        "expected": {"npv": npv, "dv01": dv01},
        "tolerances": {
            "npv": tolerance(1e-6, reason),
            "dv01": tolerance(
                1e-6,
                "QuantLib central finite difference under a 1bp parallel continuous-rate bump of the flat "
                "discount curve with the hazard curve held; the protection is discounted from expiry only.",
            ),
        },
    }
