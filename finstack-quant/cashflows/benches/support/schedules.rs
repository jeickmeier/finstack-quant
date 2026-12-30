//! Schedule builders shared by the hot-path and scaling benches.

use super::common::{INDEX_ID, curve_base, maturity_of, schedule_params, usd};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, FixedCouponSpec,
    FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, PrincipalExchange, ScheduleParams,
};
use finstack_quant_cashflows::{ScheduleBuildOpts, schedule_from_classified_flows};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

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

pub(crate) fn fixed_schedule(base: Date, years: i32, frequency: Tenor) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .fixed_cf(fixed_spec(frequency))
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
            base.add_months(months).expect("valid maturity"),
        )
        .principal_exchange(exchange)
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd(0.0),
        })
        .fixed_cf(FixedCouponSpec {
            schedule: ScheduleParams {
                business_day_convention,
                payment_lag_days,
                ..schedule_params(Tenor::monthly(), DayCount::Act365F)
            },
            ..fixed_spec(Tenor::monthly())
        })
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
    schedule_from_classified_flows(
        flows,
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(usd(1_000_000.0)),
            meta: CashFlowMeta {
                issue_date: Some(base),
                ..Default::default()
            },
        },
    )
    .expect("valid installment schedule")
}

/// Three-month term coupon plus 200 bp, reset two business days before accrual.
pub(crate) fn term_float_spec(frequency: Tenor) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: INDEX_ID.into(),
            forward_curve_id: INDEX_ID.into(),
            spread_bp: dec!(200),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: frequency,
            index_tenor: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: None,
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
            reset_lag_days: 0,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: Some(method),
            overnight_basis: Some(DayCount::Act360),
            ..term.rate_spec
        },
        ..term
    }
}

pub(crate) fn overnight_schedule(
    base: Date,
    years: i32,
    method: FloatingLegCompounding,
    market: &MarketContext,
) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .floating_cf(overnight_float_spec(Tenor::quarterly(), method))
        .build(Some(market), Some(curve_base(base)))
        .expect("valid overnight schedule")
}
