//! Bond spread duration on the quote-reproducing Z-spread basis.
//!
//! Canonical bond CS01 may use a hazard/par-CDS curve. Campisi attribution,
//! however, needs a spread duration paired with an observed bond spread.
//! This calculator therefore always bumps the bond's solved Z-spread and
//! normalizes around the quote-reproducing base PV:
//!
//! ```text
//! Spread Duration = -(PV(z + 1bp) - PV(z)) / (PV(z) * 1bp)
//! ```

use super::cs01::z_spread_bumped_pvs;
use crate::bond::Bond;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Bond spread duration calculated from a quote-reproducing Z-spread bump.
pub(crate) struct BondSpreadDurationCalculator;

impl MetricCalculator for BondSpreadDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let notional = context.instrument_as::<Bond>()?.notional.amount();
        if !notional.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread duration requires finite notional; got {notional}"
            )));
        }

        let (base_pv, bumped_pv) = z_spread_bumped_pvs(context)?;
        if !base_pv.is_finite() || base_pv <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread duration requires a strictly positive finite quote-reproducing \
                 base PV ({base_pv})"
            )));
        }

        let spread_pnl = bumped_pv - base_pv;
        if !spread_pnl.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread duration requires a finite Z-spread bump result; \
                 bumped PV - base PV = {spread_pnl}"
            )));
        }

        let spread_duration = -spread_pnl / (base_pv * ONE_BASIS_POINT);
        if !spread_duration.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread duration result must be finite; got {spread_duration}"
            )));
        }

        Ok(spread_duration)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::ZSpread]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use std::sync::Arc;
    use time::Month;

    fn context(notional: f64) -> MetricContext {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
        let bond = {
    let __issue = as_of;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("SPREAD-DURATION-VALIDATION".into())
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.8)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            MetricContext::default_config(),
        );
        context
            .insert_computed(MetricId::ZSpread, 0.0)
            .expect("insert");
        context
    }

    #[test]
    fn rejects_zero_quote_reproducing_base_pv() {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
        };

        let base_ctx = context(100.0);
        let mut bond: Bond = base_ctx.instrument_as::<Bond>().expect("bond").clone();
        bond.cashflow_spec = crate::bond::CashflowSpec::custom(
            CashFlowSchedule::from_flows(
                Vec::new(),
                Some(Opening {
                    opening_date: base_ctx.as_of,
                    balance: Money::zero(Currency::USD),
                    through_date: base_ctx.as_of,
                }),
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            )
            .expect("empty schedule"),
        );
        let mut zero_ctx = MetricContext::new(
            Arc::new(bond),
            Arc::clone(&base_ctx.curves),
            base_ctx.as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        zero_ctx
            .insert_computed(MetricId::ZSpread, 0.0)
            .expect("insert");
        let err = BondSpreadDurationCalculator
            .calculate(&mut zero_ctx)
            .expect_err("zero base PV must fail closed");
        assert!(
            err.to_string().contains("zero")
                || err.to_string().contains("positive")
                || err.to_string().contains("non-positive"),
            "error must identify the invalid denominator; got: {err}"
        );
    }

    #[test]
    fn rejects_nonfinite_z_spread_input() {
        let mut context = context(100.0);
        let err = context
            .insert_computed(MetricId::ZSpread, f64::NAN)
            .expect_err("non-finite Z-spread must be rejected at write boundary");
        assert!(
            err.to_string().contains("non-finite"),
            "error must identify the non-finite value; got: {err}"
        );
    }
}
