"""Native QuantLib rate-instrument golden builders."""

from __future__ import annotations

import math
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import (
    SCHEMA,
    VALUATION_DATE,
    central_difference,
    flat_discount_curve,
    flat_forward_curve,
    market_snapshot,
    metadata,
    ql_date,
    tolerance,
)


def build_fra() -> dict[str, Any]:
    """Build a native QuantLib USD 3x6 FRA golden fixture."""
    evaluation_date = ql_date(VALUATION_DATE)
    start_date = ql.Date(3, 8, 2026)
    maturity_date = ql.Date(3, 11, 2026)
    notional = 10_000_000.0
    fixed_rate = 0.0425
    discount_rate = 0.04
    forward_rate = 0.043
    day_count = ql.Actual360()
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    ql.Settings.instance().evaluationDate = evaluation_date
    ql.IndexManager.instance().clearHistories()

    # Continuous Act/365F projection rate whose Act/360 3M index fixing is `forward_rate`.
    accrual = day_count.yearFraction(start_date, maturity_date)
    curve_time = ql.Actual365Fixed().yearFraction(start_date, maturity_date)
    projection_rate = math.log1p(forward_rate * accrual) / curve_time

    def forward_handle(continuous_rate: float) -> ql.YieldTermStructureHandle:
        return ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, continuous_rate, ql.Actual365Fixed(), ql.Continuous)
        )

    def npv(shift: float) -> float:
        discount_curve = ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, discount_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        )
        forward_curve = forward_handle(projection_rate + shift)
        index = ql.IborIndex(
            "USD-Term-SOFR-3M",
            ql.Period(3, ql.Months),
            2,
            ql.USDCurrency(),
            calendar,
            ql.ModifiedFollowing,
            False,
            day_count,
            forward_curve,
        )
        fra = ql.ForwardRateAgreement(
            index,
            start_date,
            ql.Position.Short,
            fixed_rate,
            notional,
            discount_curve,
        )
        return fra.NPV()

    forward_curve = forward_handle(projection_rate)
    index = ql.IborIndex(
        "USD-Term-SOFR-3M",
        ql.Period(3, ql.Months),
        2,
        ql.USDCurrency(),
        calendar,
        ql.ModifiedFollowing,
        False,
        day_count,
        forward_curve,
    )
    par_rate = index.fixing(index.fixingDate(start_date))
    expected = {
        "dv01": central_difference(npv, 0.0),
        "npv": npv(0.0),
        "par_rate": par_rate,
    }
    reason = "QuantLib native FRA benchmark; tolerance allows only cross-engine floating-point residual."
    return {
        "schema": SCHEMA,
        "metadata": metadata(
            name="usd_fra_3x6_quantlib",
            domain="rates.fra",
            description="QuantLib native USD 3x6 term-SOFR-style FRA on deterministic flat curves.",
            product="fra",
        ),
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot([
            flat_discount_curve("USD-OIS", discount_rate),
            flat_forward_curve("USD-SOFR-3M", projection_rate),
        ]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "forward_rate_agreement",
                "spec": {
                    "id": "USD-FRA-3X6-QUANTLIB",
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "fixing_date": "2026-07-30",
                    "start_date": "2026-08-03",
                    "maturity": "2026-11-03",
                    "fixed_rate": "0.0425",
                    "day_count": "act_360",
                    "reset_lag_days": 2,
                    "fixing_calendar_id": "usny",
                    "fixing_business_day_convention": "modified_following",
                    "discount_curve_id": "USD-OIS",
                    "forward_curve_id": "USD-SOFR-3M",
                    "side": "receive",
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": {metric: tolerance(1e-8, reason) for metric in expected},
    }


def _term_sofr_index(curve: ql.YieldTermStructureHandle) -> ql.IborIndex:
    """Build the custom term-SOFR-style index used by rate goldens."""
    return ql.IborIndex(
        "USD-Term-SOFR-3M",
        ql.Period(3, ql.Months),
        2,
        ql.USDCurrency(),
        ql.UnitedStates(ql.UnitedStates.SOFR),
        ql.ModifiedFollowing,
        False,
        ql.Actual360(),
        curve,
    )


def build_irs() -> dict[str, Any]:
    """Build a native QuantLib five-year receive-fixed USD IRS fixture."""
    evaluation_date = ql_date(VALUATION_DATE)
    start_date = ql.Date(4, 5, 2026)
    end_date = ql.Date(4, 5, 2031)
    notional = 10_000_000.0
    fixed_rate = 0.0425
    discount_rate = 0.04
    projection_rate = 0.043
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    ql.Settings.instance().evaluationDate = evaluation_date
    ql.IndexManager.instance().clearHistories()

    fixed_schedule = ql.Schedule(
        start_date,
        end_date,
        ql.Period(6, ql.Months),
        calendar,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )
    float_schedule = ql.Schedule(
        start_date,
        end_date,
        ql.Period(3, ql.Months),
        calendar,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )

    def priced_swap(shift: float) -> ql.VanillaSwap:
        discount_curve = ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, discount_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        )
        projection_curve = ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, projection_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        )
        swap = ql.VanillaSwap(
            ql.VanillaSwap.Receiver,
            notional,
            fixed_schedule,
            fixed_rate,
            ql.Thirty360(ql.Thirty360.BondBasis),
            float_schedule,
            _term_sofr_index(projection_curve),
            0.0,
            ql.Actual360(),
            ql.ModifiedFollowing,
        )
        swap.setPricingEngine(ql.DiscountingSwapEngine(discount_curve))
        return swap

    base_swap = priced_swap(0.0)
    expected = {
        "dv01": central_difference(lambda shift: priced_swap(shift).NPV(), 0.0),
        "npv": base_swap.NPV(),
        "par_rate": base_swap.fairRate(),
    }
    reason = "QuantLib native VanillaSwap benchmark; tolerance allows only cross-engine floating-point residual."
    return {
        "schema": SCHEMA,
        "metadata": metadata(
            name="usd_term_sofr_5y_quantlib",
            domain="rates.irs",
            description="QuantLib native five-year USD receive-fixed term-SOFR-style swap.",
            product="irs",
            source_detail=(
                f"QuantLib {ql.__version__} VanillaSwap with DiscountingSwapEngine on flat curves. "
                "Floating coupons are QuantLib indexed coupons: each projects its index over the index tenor from the fixing's spot value date, as the contract defines it (CASHFLOWS-006 decision 3)."
            ),
        ),
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot([
            flat_discount_curve("USD-OIS", discount_rate),
            flat_forward_curve("USD-SOFR-3M", projection_rate),
        ]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "interest_rate_swap",
                "spec": {
                    "id": "USD-TERM-SOFR-5Y-QUANTLIB",
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "side": "receive",
                    "fixed_leg": {
                        "discount_curve_id": "USD-OIS",
                        "rate": "0.0425",
                        "frequency": {"count": 6, "unit": "months"},
                        "day_count": "30_360",
                        "business_day_convention": "modified_following",
                        "calendar_id": "usny",
                        "stub": "none",
                        "start": "2026-05-04",
                        "end": "2031-05-04",
                        "payment_lag_days": 0,
                    },
                    "float_leg": {
                        "discount_curve_id": "USD-OIS",
                        "index_id": "USD-SOFR-3M",
                        "forward_curve_id": "USD-SOFR-3M",
                        "spread_bp": "0",
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "modified_following",
                        "calendar_id": "usny",
                        "stub": "none",
                        "reset_lag_days": 2,
                        "payment_lag_days": 0,
                        "fixing_calendar_id": "usny",
                        "start": "2026-05-04",
                        "end": "2031-05-04",
                        "compounding": "simple",
                    },
                    # QuantLib's Schedule accrues on ModifiedFollowing-adjusted dates.
                    "adjust_fixed_accrual_dates": True,
                    "adjust_float_accrual_dates": True,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": {metric: tolerance(1e-8, reason) for metric in expected},
    }


def build_ois() -> dict[str, Any]:
    """Build a native QuantLib five-year receive-fixed USD SOFR OIS fixture.

    Annual fixed against daily SOFR compounded in arrears, both legs Act/360
    and paid two business days after each adjusted period end, as cleared USD
    OIS trade. The projection curve is a continuous flat forward, so daily
    compounding telescopes and the comparison isolates schedule, payment-lag
    and discounting conventions.
    """
    evaluation_date = ql_date(VALUATION_DATE)
    start_date = ql.Date(4, 5, 2026)
    end_date = ql.Date(4, 5, 2031)
    notional = 10_000_000.0
    fixed_rate = 0.0375
    discount_rate = 0.04
    projection_rate = 0.039
    payment_lag = 2
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    ql.Settings.instance().evaluationDate = evaluation_date
    ql.IndexManager.instance().clearHistories()

    schedule = ql.Schedule(
        start_date,
        end_date,
        ql.Period(1, ql.Years),
        calendar,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )

    def priced_swap(shift: float) -> ql.OvernightIndexedSwap:
        discount_curve = ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, discount_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        )
        projection_curve = ql.YieldTermStructureHandle(
            ql.FlatForward(evaluation_date, projection_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        )
        swap = ql.OvernightIndexedSwap(
            ql.Swap.Receiver,
            notional,
            schedule,
            fixed_rate,
            ql.Actual360(),
            ql.Sofr(projection_curve),
            0.0,
            payment_lag,
            ql.ModifiedFollowing,
            calendar,
        )
        swap.setPricingEngine(ql.DiscountingSwapEngine(discount_curve))
        return swap

    base_swap = priced_swap(0.0)
    expected = {
        "dv01": central_difference(lambda shift: priced_swap(shift).NPV(), 0.0),
        "npv": base_swap.NPV(),
        "par_rate": base_swap.fairRate(),
    }
    reason = (
        "QuantLib native OvernightIndexedSwap benchmark; tolerance allows only the floating-point residual "
        "of compounding about 1,260 daily fixings in two engines."
    )
    leg_common = {
        "discount_curve_id": "USD-OIS",
        "frequency": {"count": 1, "unit": "years"},
        "day_count": "act_360",
        "business_day_convention": "modified_following",
        "calendar_id": "usny",
        "stub": "none",
        "start": "2026-05-04",
        "end": "2031-05-04",
        "payment_lag_days": payment_lag,
    }
    return {
        "schema": SCHEMA,
        "metadata": metadata(
            name="usd_sofr_ois_5y_quantlib",
            domain="rates.irs",
            description="QuantLib native five-year USD receive-fixed SOFR OIS, daily compounded in arrears.",
            product="ois",
        ),
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot([
            flat_discount_curve("USD-OIS", discount_rate),
            flat_forward_curve("USD-SOFR", projection_rate, index_tenor={"count": 1, "unit": "days"}),
        ]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "interest_rate_swap",
                "spec": {
                    "id": "USD-SOFR-OIS-5Y-QUANTLIB",
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "side": "receive",
                    "fixed_leg": {**leg_common, "rate": "0.0375"},
                    "float_leg": {
                        **leg_common,
                        "index_id": "USD-SOFR",
                        "forward_curve_id": "USD-SOFR",
                        "spread_bp": "0",
                        "reset_lag_days": 0,
                        "fixing_calendar_id": "usny",
                        "compounding": {"compounded_in_arrears": {"lookback_days": 0}},
                    },
                    # QuantLib's Schedule accrues on ModifiedFollowing-adjusted dates.
                    "adjust_fixed_accrual_dates": True,
                    "adjust_float_accrual_dates": True,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": {
            "dv01": tolerance(1e-6, reason),
            "npv": tolerance(1e-6, reason),
            "par_rate": tolerance(1e-12, reason),
        },
    }


def build_sofr_future() -> dict[str, Any]:
    """Build a native SOFR future-rate-helper quote fixture."""
    evaluation_date = ql_date(VALUATION_DATE)
    ql.Settings.instance().evaluationDate = evaluation_date
    quoted_price = 95.7
    contract_scale = 10.0 * 2500.0
    helper = ql.SofrFutureRateHelper(quoted_price, ql.June, 2026, ql.Quarterly, 0.0)
    if not math.isclose(helper.quote().value(), quoted_price):
        raise RuntimeError("QuantLib SOFR future helper did not retain its input quote")
    implied_forward = (100.0 - quoted_price) / 100.0
    period_start = ql.Date(19, 6, 2026)
    period_end = ql.Date(18, 9, 2026)
    accrual = ql.Actual360().yearFraction(period_start, period_end)
    # Continuous Act/365F projection rate whose Act/360 period forward is the quoted rate.
    projection_rate = math.log1p(implied_forward * accrual) / ql.Actual365Fixed().yearFraction(period_start, period_end)

    def contract_value(shift: float) -> float:
        projection = ql.FlatForward(evaluation_date, projection_rate + shift, ql.Actual365Fixed(), ql.Continuous)
        forward = projection.forwardRate(period_start, period_end, ql.Actual360(), ql.Simple).rate()
        return contract_scale * (100.0 * (1.0 - forward) - quoted_price)

    expected = {
        "convexity_adjustment": 0.0,
        "dv01": central_difference(contract_value, 0.0),
        "futures_price": quoted_price,
        "implied_forward": implied_forward,
        "npv": 0.0,
    }
    zero_reason = "At-market QuantLib SofrFutureRateHelper quote with explicit zero convexity adjustment."
    return {
        "schema": SCHEMA,
        "metadata": metadata(
            name="sofr_3m_quarterly_quantlib",
            domain="rates.ir_future",
            description="QuantLib native quarterly SOFR future helper with CME SR3 tick economics.",
            product="sofr_future",
        ),
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot([
            flat_discount_curve("USD-OIS", 0.04),
            flat_forward_curve("USD-SOFR-3M", projection_rate),
        ]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "interest_rate_future",
                "spec": {
                    "id": "SOFR-3M-QUARTERLY-QUANTLIB",
                    # 10 CME SR3 contracts at $2,500 per price point ($6.25 per 0.0025 tick).
                    "terms": {
                        "contracts": 10.0,
                        "multiplier": 2500.0,
                        "currency": "USD",
                        "entry_price": quoted_price,
                        "last_trading_date": "2026-06-17",
                        "settlement_date": "2026-06-17",
                        "settlement": {"type": "cash"},
                        "position": "long",
                    },
                    "fixing_date": "2026-06-17",
                    "period_start": "2026-06-19",
                    "period_end": "2026-09-18",
                    "compounding": "simple",
                    "day_count": "act_360",
                    "contract_specs": {
                        "face_value": 1000000.0,
                        "tick_size": 0.0025,
                        "delivery_months": 3,
                        "convexity_adjustment": 0.0,
                    },
                    "discount_curve_id": "USD-OIS",
                    "forward_curve_id": "USD-SOFR-3M",
                    "index_id": "USD-SOFR-3M",
                    "vol_surface_id": None,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": {
            "convexity_adjustment": tolerance(1e-12, zero_reason),
            "dv01": tolerance(1e-9),
            "futures_price": tolerance(1e-12),
            "implied_forward": tolerance(1e-12),
            "npv": tolerance(1e-9),
        },
    }
