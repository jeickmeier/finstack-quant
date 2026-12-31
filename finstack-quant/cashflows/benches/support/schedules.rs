//! Schedule builders shared by the hot-path and scaling benches.

use super::common::{
    INDEX_ID, curve_base, forward_curve, maturity_of, rising_rate, schedule_params,
    schedule_params_with, usd,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
    CouponType, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    Opening, OvernightIndexConstraintApplication, PrincipalExchange,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

const OVERNIGHT_ID: &str = "USD-SOFR";

/// Require a valid schedule of `expected_rows` finite flows before timing it.
pub(crate) fn require_rows(schedule: &CashFlowSchedule, expected_rows: usize) {
    schedule.validate().expect("valid schedule");
    assert_eq!(schedule.get_flows().len(), expected_rows);
    for flow in schedule.get_flows() {
        assert!(flow.get_amount().amount().is_finite());
        assert!(flow.get_accrual_factor().is_finite());
        assert!(flow.get_rate().is_none_or(f64::is_finite));
    }
}

/// 6% ACT/365F cash coupon.
pub(crate) fn fixed_spec(frequency: Tenor) -> FixedCouponSpec {
    FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.06),
        schedule: schedule_params(frequency, DayCount::Act365F),
    }
}

/// Builder with par principal, both exchanges and the given repayment.
pub(crate) fn loan(
    principal: Money,
    issue: Date,
    maturity: Date,
    amortization: AmortizationSpec,
) -> CashFlowBuilder {
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(principal, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(amortization)
        .expect("valid amortization");
    builder
}

/// USD 1mm repaid at maturity.
pub(crate) fn bullet(issue: Date, maturity: Date) -> CashFlowBuilder {
    loan(usd(1_000_000.0), issue, maturity, AmortizationSpec::None)
}

pub(crate) fn fixed_schedule(base: Date, years: i32, frequency: Tenor) -> CashFlowSchedule {
    bullet(base, maturity_of(base, years))
        .fixed_cf(fixed_spec(frequency))
        .expect("valid coupon")
        .build(None, None)
        .expect("valid fixed schedule")
}

/// Monthly 6% loan repaid in equal installments over `months`.
pub(crate) fn amortizing_monthly_schedule(
    base: Date,
    months: i32,
    exchange: PrincipalExchange,
    payment_lag_days: i32,
) -> CashFlowSchedule {
    let business_day_convention = if payment_lag_days == 0 {
        BusinessDayConvention::Unadjusted
    } else {
        BusinessDayConvention::ModifiedFollowing
    };
    CashFlowSchedule::builder()
        .principal(
            usd(1_000_000.0),
            base,
            base,
            base.add_months(months).expect("valid maturity"),
        )
        .expect("valid principal")
        .principal_exchange(exchange)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd(0.0),
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            schedule: schedule_params_with(Tenor::monthly(), DayCount::Act365F, |input| {
                input.business_day_convention = business_day_convention;
                input.payment_lag_days = payment_lag_days;
            }),
            ..fixed_spec(Tenor::monthly())
        })
        .expect("valid coupon")
        .build(None, None)
        .expect("valid monthly amortizing schedule")
}

/// USD 1mm repaid in `n_periods` equal installments of whole cents, 90 days apart.
pub(crate) fn installment_schedule(base: Date, n_periods: usize) -> CashFlowSchedule {
    let installment = Money::from_decimal(
        (Decimal::from(1_000_000) / Decimal::from(n_periods)).round_dp(2),
        Currency::USD,
    );
    let delta = Money::from_decimal(-installment.amount_decimal(), installment.currency());
    let flows = (1..=n_periods)
        .map(|i| {
            let date = base + time::Duration::days(90 * i as i64);
            CashFlowParams::new(date, None, installment, CFKind::Amortization, 0.25, None)
                .with_principal(delta, date)
                .build()
                .expect("valid installment")
        })
        .collect();
    let opening = Opening {
        opening_date: base,
        balance: usd(1_000_000.0),
        through_date: base + time::Duration::days(90 * n_periods as i64),
    };
    let meta = CashFlowMeta {
        issue_date: Some(base),
        ..CashFlowMeta::new(CashflowRepresentation::Contractual)
    };
    CashFlowSchedule::from_flows(flows, Some(opening), meta).expect("valid installment schedule")
}

/// Three-month term coupon plus 200 bp, reset two business days before accrual.
pub(crate) fn term_float_spec(frequency: Tenor) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: INDEX_ID.into(),
            forward_curve_id: Some(INDEX_ID.into()),
            spread_bp: dec!(200),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: schedule_params(frequency, DayCount::Act360),
    }
}

/// Overnight coupon plus 200 bp on weekday observations.
pub(crate) fn overnight_float_spec(
    frequency: Tenor,
    method: FloatingLegCompounding,
) -> FloatingCouponSpec {
    let term = term_float_spec(frequency);
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: OVERNIGHT_ID.into(),
            forward_curve_id: Some(OVERNIGHT_ID.into()),
            reset_lag_days: 0,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: method,
            overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
            overnight_basis: Some(DayCount::Act360),
            ..term.rate_spec
        },
        ..term
    }
}

pub(crate) fn overnight_market(base: Date) -> MarketContext {
    MarketContext::new()
        .insert(forward_curve(
            OVERNIGHT_ID,
            curve_base(base),
            None,
            rising_rate,
        ))
        .expect("insert overnight curve")
}

pub(crate) fn overnight_schedule(
    base: Date,
    years: i32,
    method: FloatingLegCompounding,
    market: &MarketContext,
) -> CashFlowSchedule {
    bullet(base, maturity_of(base, years))
        .floating_cf(overnight_float_spec(Tenor::quarterly(), method))
        .expect("valid coupon")
        .build(Some(market), Some(curve_base(base)))
        .expect("valid overnight schedule")
}
