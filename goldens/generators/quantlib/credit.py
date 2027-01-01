"""Native QuantLib credit-product golden builders."""

from __future__ import annotations

import math
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import SCHEMA, metadata, tolerance

CDS_VALUATION_DATE = "2026-01-05"
NOTIONAL = 10_000_000.0
RECOVERY = 0.40
COUPON = 0.01
FLAT_RATE = 0.02
FLAT_HAZARD = 0.01
BUMP_BP = 1e-4
FORWARD_PROTECTION_START = "2026-06-22"
FORWARD_MATURITY = "2031-06-20"


def _quantlib_cds(
    rate: float = FLAT_RATE,
    hazard: float = FLAT_HAZARD,
    *,
    forward: bool = False,
) -> ql.CreditDefaultSwap:
    """QuantLib ISDA CDS: spot 5Y, or forward-starting with protection and accrual from 2026-06-22.

    The forward CDS passes its protection start explicitly and sets
    `rebatesAccrual=False`: its accrual starts on the protection start, so no
    accrued premium is rebated at trade (QuantLib's default would rebate two
    days, which only its `fairSpread` denominator sees).
    """
    today = ql.Date(5, ql.January, 2026)
    ql.Settings.instance().evaluationDate = today
    start = ql.DateParser.parseISO(FORWARD_PROTECTION_START) if forward else today
    end = ql.DateParser.parseISO(FORWARD_MATURITY) if forward else ql.Date(20, ql.December, 2030)
    schedule = ql.Schedule(
        start,
        end,
        ql.Period(3, ql.Months),
        ql.WeekendsOnly(),
        ql.Following,
        ql.Unadjusted,
        ql.DateGeneration.CDS,
        False,
    )
    forward_terms = (start, None, ql.Actual360(True), False) if forward else ()
    cds = ql.CreditDefaultSwap(
        ql.Protection.Buyer,
        NOTIONAL,
        COUPON,
        schedule,
        ql.Following,
        ql.Actual360(True),
        True,
        True,
        *forward_terms,
    )
    discount = ql.YieldTermStructureHandle(ql.FlatForward(today, rate, ql.Actual365Fixed(), ql.Continuous, ql.Annual))
    default_curve = ql.DefaultProbabilityTermStructureHandle(
        ql.FlatHazardRate(
            today,
            ql.QuoteHandle(ql.SimpleQuote(hazard)),
            ql.Actual365Fixed(),
        )
    )
    cds.setPricingEngine(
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
    return cds


def _flat_market(plan_id: str) -> dict[str, Any]:
    """Flat 1% hazard and flat 2% continuous discount curves shared by the CDS fixtures."""
    return {
        "kind": "envelope",
        "envelope": {
            "schema": "finstack_quant.calibration/1",
            "plan": {
                "id": plan_id,
                "description": "Pre-built deterministic flat curves; no calibration steps required.",
                "quote_sets": {},
                "steps": [],
                "settings": {
                    "fx": {
                        "pivot_currency": "USD",
                        "cache_capacity": 256,
                    }
                },
            },
            "market_data": [],
            "prior_market": [
                {
                    "kind": "hazard_curve",
                    "id": "QL-FLAT-HAZARD",
                    "base": CDS_VALUATION_DATE,
                    "knot_points": [[10.0, FLAT_HAZARD]],
                    "recovery_rate": RECOVERY,
                    "issuer": None,
                    "seniority": None,
                    "currency": None,
                    "day_count": "act_365f",
                },
                {
                    "kind": "discount_curve",
                    "id": "USD-FLAT-2PCT",
                    "base": CDS_VALUATION_DATE,
                    "day_count": "act_365f",
                    "knot_points": [[0.0, 1.0], [10.0, 0.8187307530779818]],
                    "interp_style": "log_linear",
                    "extrapolation": "extend",
                    "rate_calibration": None,
                    "fx_policy": None,
                },
            ],
        },
    }


def _risky_annuity(cds: ql.CreditDefaultSwap) -> float:
    """Sum of accrual x DF x survival at each unpaid coupon's payment date, per unit notional.

    Built from QuantLib's own coupons and flat curves: the premium annuity without
    accrual on default, which QuantLib's engines do not report separately.
    """
    today = ql.Settings.instance().evaluationDate
    discount = ql.FlatForward(today, FLAT_RATE, ql.Actual365Fixed(), ql.Continuous, ql.Annual)
    hazard = ql.FlatHazardRate(today, ql.QuoteHandle(ql.SimpleQuote(FLAT_HAZARD)), ql.Actual365Fixed())
    return sum(
        coupon.accrualPeriod() * discount.discount(coupon.date()) * hazard.survivalProbability(coupon.date())
        for coupon in map(ql.as_fixed_rate_coupon, cds.coupons())
        if coupon.date() > today
    )


def build_single_name_cds() -> dict[str, Any]:
    """Build the existing flat-hazard single-name CDS decomposition fixture."""
    cds = _quantlib_cds()
    premium_leg_pv = abs(cds.couponLegNPV())
    risky_annuity = _risky_annuity(cds)
    dv01 = (_quantlib_cds(rate=FLAT_RATE + BUMP_BP).NPV() - _quantlib_cds(rate=FLAT_RATE - BUMP_BP).NPV()) / 2.0
    quantlib_reason = "Strict executable QuantLib IsdaCdsEngine decomposition benchmark."
    canonical_reason = (
        "Sum of QuantLib coupon accruals discounted and survival-weighted at each payment date on "
        "QuantLib's flat curves, excluding the accrual-on-default contribution included in "
        "QuantLib couponLegNPV."
    )
    fixture = {
        "schema": SCHEMA,
        "metadata": metadata(
            name="cds_quantlib_flat_hazard_decomposition",
            domain="credit.cds",
            description="QuantLib IsdaCdsEngine flat hazard/flat discount CDS decomposition benchmark.",
            product="single_name_cds",
            valuation_date=CDS_VALUATION_DATE,
            source_detail=(
                f"QuantLib {ql.__version__}; IsdaCdsEngine(Taylor, HalfDayBias, Piecewise), "
                "flat 1% Actual/365F hazard and flat 2% continuous Actual/365F discount curve."
            ),
        ),
        "kind": "pricing",
        "model": "hazard_rate",
        "market": _flat_market("cds_quantlib_flat_hazard_decomposition_tier_a_wrap"),
        "instrument": {
            "type": "credit_default_swap",
            "spec": {
                "id": "QL-FLAT-HAZARD-CDS-5Y-20260105",
                "notional": {"amount": "10000000", "currency": "USD"},
                "include_valuation_date_cashflows": False,
                "side": "pay",
                "convention": "isda_na",
                "premium_leg": {
                    "start": "2025-09-22",
                    "end": "2030-12-20",
                    "frequency": {"count": 3, "unit": "months"},
                    "date_regime": "standard",
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "day_count": "act_360",
                    "coupon_bp": "100.0",
                    "discount_curve_id": "USD-FLAT-2PCT",
                },
                "protection_leg": {
                    "credit_curve_id": "QL-FLAT-HAZARD",
                    "recovery_rate": RECOVERY,
                    "settlement_delay": 0,
                },
                "valuation_convention": "quant_lib_isda_parity",
                "doc_clause": "xr14",
                "protection_effective_date": CDS_VALUATION_DATE,
                "attributes": {
                    "tags": ["golden", "quantlib", "cds", "flat-hazard", "decomposition"],
                    "meta": {
                        "quantlib_engine": "IsdaCdsEngine",
                        "quantlib_version": ql.__version__,
                        "schedule_generation": "DateGeneration.CDS",
                        "calendar": "WeekendsOnly",
                        "discount_rate_continuous": "0.02",
                        "flat_hazard_rate": "0.01",
                    },
                },
            },
        },
        "expected": {
            "npv": cds.NPV(),
            "par_spread": cds.fairSpread() * 10_000.0,
            "risky_annuity": risky_annuity,
            "risky_pv01": abs(cds.couponLegBPS()),
            "scheduled_pv01": risky_annuity * NOTIONAL * BUMP_BP,
            "protection_leg_pv": cds.defaultLegNPV(),
            "premium_leg_pv": premium_leg_pv,
            "dv01": dv01,
        },
        "tolerances": {
            "npv": tolerance(1.0, quantlib_reason),
            "par_spread": tolerance(0.01, quantlib_reason),
            "risky_annuity": tolerance(0.0001, canonical_reason),
            "risky_pv01": tolerance(0.1, quantlib_reason),
            "scheduled_pv01": tolerance(0.1, canonical_reason),
            "protection_leg_pv": tolerance(1.0, quantlib_reason),
            "premium_leg_pv": tolerance(1.0, quantlib_reason),
            "dv01": tolerance(0.1, "QuantLib central finite difference under a 1bp parallel continuous-rate bump."),
        },
    }
    fixture["instrument"] = {
        "schema": "finstack_quant.instrument/1",
        "instrument": fixture["instrument"],
    }
    return fixture


def build_forward_single_name_cds() -> dict[str, Any]:
    """Build the forward-starting single-name CDS fixture (protection and accrual from 2026-06-22)."""
    cds = _quantlib_cds(forward=True)
    assert math.isclose(cds.accrualRebateNPV(), 0.0, abs_tol=1e-12)  # noqa: S101 - generator invariant, see _quantlib_cds
    dv01 = (
        _quantlib_cds(rate=FLAT_RATE + BUMP_BP, forward=True).NPV()
        - _quantlib_cds(rate=FLAT_RATE - BUMP_BP, forward=True).NPV()
    ) / 2.0
    quantlib_reason = (
        "Strict executable QuantLib IsdaCdsEngine benchmark. QuantLib integrates the protection leg from "
        "max(protectionStart, evaluationDate + 1) - 1, so a forward CDS is covered from the day before its "
        "protection start; the quant_lib_isda_parity convention follows that rule."
    )
    fixture = {
        "schema": SCHEMA,
        "metadata": metadata(
            name="cds_quantlib_flat_hazard_forward_start",
            domain="credit.cds",
            description="QuantLib IsdaCdsEngine forward-starting CDS: protection and accrual from 2026-06-22.",
            product="forward_single_name_cds",
            valuation_date=CDS_VALUATION_DATE,
            source_detail=(
                f"QuantLib {ql.__version__}; IsdaCdsEngine(Taylor, HalfDayBias, Piecewise), flat 1% Actual/365F "
                "hazard and flat 2% continuous Actual/365F discount curve. CreditDefaultSwap with a "
                f"DateGeneration.CDS schedule from {FORWARD_PROTECTION_START} to {FORWARD_MATURITY}, protectionStart "
                f"{FORWARD_PROTECTION_START}, Actual360(true) for every period and rebatesAccrual=false: accrual "
                "starts on the protection start, so there is no accrued premium to rebate."
            ),
        ),
        "kind": "pricing",
        "model": "hazard_rate",
        "market": _flat_market("cds_quantlib_flat_hazard_forward_start_tier_a_wrap"),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "credit_default_swap",
                "spec": {
                    "id": "QL-FLAT-HAZARD-CDS-FWD-5Y-20260622",
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "include_valuation_date_cashflows": False,
                    "side": "pay",
                    "convention": "isda_na",
                    "premium_leg": {
                        "start": FORWARD_PROTECTION_START,
                        "end": FORWARD_MATURITY,
                        "frequency": {"count": 3, "unit": "months"},
                        "date_regime": "standard",
                        "business_day_convention": "following",
                        "calendar_id": "weekends_only",
                        "day_count": "act_360",
                        "coupon_bp": "100.0",
                        "discount_curve_id": "USD-FLAT-2PCT",
                    },
                    "protection_leg": {
                        "credit_curve_id": "QL-FLAT-HAZARD",
                        "recovery_rate": RECOVERY,
                        "settlement_delay": 0,
                    },
                    "valuation_convention": "quant_lib_isda_parity",
                    "doc_clause": "xr14",
                    "protection_effective_date": FORWARD_PROTECTION_START,
                    "attributes": {
                        "tags": ["golden", "quantlib", "cds", "flat-hazard", "forward-start"],
                        "meta": {
                            "quantlib_engine": "IsdaCdsEngine",
                            "quantlib_version": ql.__version__,
                            "schedule_generation": "DateGeneration.CDS",
                            "calendar": "WeekendsOnly",
                            "discount_rate_continuous": "0.02",
                            "flat_hazard_rate": "0.01",
                        },
                    },
                },
            },
        },
        "expected": {
            "npv": cds.NPV(),
            "par_spread": cds.fairSpread() * 10_000.0,
            "protection_leg_pv": cds.defaultLegNPV(),
            "premium_leg_pv": abs(cds.couponLegNPV()),
            "dv01": dv01,
        },
        "tolerances": {
            "npv": tolerance(1.0, quantlib_reason),
            "par_spread": tolerance(0.01, quantlib_reason),
            "protection_leg_pv": tolerance(1.0, quantlib_reason),
            "premium_leg_pv": tolerance(1.0, quantlib_reason),
            "dv01": tolerance(0.1, "QuantLib central finite difference under a 1bp parallel continuous-rate bump."),
        },
    }
    return fixture
