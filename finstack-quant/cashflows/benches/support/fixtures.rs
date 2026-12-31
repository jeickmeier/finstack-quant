//! Shared schedule and market fixtures for cashflow Criterion targets.
#![allow(dead_code)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CashflowRepresentation, CouponType,
    FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, OvernightIndexConstraintApplication, PrincipalExchange, ScheduleParams,
};

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, Period, StubKind, Tenor, build_periods,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

pub(super) const INDEX_ID: &str = "USD-SOFR-3M";

pub(super) fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).unwrap()
}

pub(super) fn maturity_of(base: Date, years: i32) -> Date {
    Date::from_calendar_date(base.year() + years, base.month(), base.day()).unwrap()
}

pub(super) fn weekends_params(frequency: Tenor) -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency,
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

pub(super) fn float_params(frequency: Tenor) -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency,
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

pub(super) fn make_discount_market(base: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.951),
            (3.0, 0.865),
            (5.0, 0.790),
            (10.0, 0.640),
            (30.0, 0.375),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

/// Curve origin and valuation date, before issue so T-2 term resets and
/// 5-business-day overnight lookback observations project instead of requiring
/// fixings.
pub(super) fn curve_base(base: Date) -> Date {
    base + time::Duration::days(-45)
}

pub(super) fn make_forward_market(base: Date) -> MarketContext {
    let curve_base = curve_base(base);
    let fwd = ForwardCurve::builder(INDEX_ID)
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (10.0, 0.6376281516217733),
            (40.0, 0.16529888822158653),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
}

pub(super) fn make_sloped_monthly_forward_market(base: Date, index_id: &str) -> MarketContext {
    let curve_base = curve_base(base);
    let knots: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("../data/sloped_monthly.json")).unwrap();
    let fwd = ForwardCurve::builder(index_id)
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::monthly())
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid sloped monthly forward curve");
    MarketContext::new()
        .insert(fwd)
        .expect("insert sloped monthly forward curve")
}

pub(super) fn make_neg_amort_monthly_forward_market(base: Date, index_id: &str) -> MarketContext {
    let curve_base = curve_base(base);
    let knots = [
        (0.0, 1.0),
        (1.0, 0.9801986733067553),
        (2.0, 0.9093729344682314),
        (5.0, 0.7261490370736909),
        (10.0, 0.49907444798513595),
        (20.0, 0.23574607655586352),
        (35.0, 0.0765355454239115),
    ];
    let fwd = ForwardCurve::builder(index_id)
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::monthly())
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid neg-amort monthly forward curve");
    MarketContext::new()
        .insert(fwd)
        .expect("insert neg-amort monthly forward curve")
}

pub(super) fn make_fixed_schedule(base: Date, years: i32, frequency: Tenor) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity_of(base, years),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(frequency),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap()
}

pub(super) fn build_monthly(base: Date, years: i32) -> CashFlowSchedule {
    let maturity = maturity_of(base, years);
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap()
}

pub(super) fn build_adjusted(
    base: Date,
    years: i32,
    adjust_accrual_dates: bool,
    lag: i32,
) -> CashFlowSchedule {
    let maturity = maturity_of(base, years);
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: lag,
                adjust_accrual_dates,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap()
}

pub(super) fn make_amortizing_monthly_schedule(
    base: Date,
    months: usize,
    exchange: PrincipalExchange,
    payment_lag_days: i32,
) -> CashFlowSchedule {
    let maturity = base
        .add_months(i32::try_from(months).expect("valid month count"))
        .expect("valid maturity date");
    let business_day_convention = if payment_lag_days == 0 {
        BusinessDayConvention::Unadjusted
    } else {
        BusinessDayConvention::ModifiedFollowing
    };
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(exchange)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::zero(Currency::USD),
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .expect("valid monthly amortizing schedule")
}

pub(super) fn term_float_spec(frequency: Tenor) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: INDEX_ID.into(),
            forward_curve_id: Some(INDEX_ID.into()),
            spread_bp: dec!(200.0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: float_params(frequency),
    }
}

pub(super) fn overnight_float_spec(
    frequency: Tenor,
    method: FloatingLegCompounding,
) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: INDEX_ID.into(),
            forward_curve_id: Some(INDEX_ID.into()),
            spread_bp: dec!(200.0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
            reset_lag_days: 0,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: method,
            overnight_basis: Some(DayCount::Act360),
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: float_params(frequency),
    }
}

pub(super) fn build_floating_term(
    base: Date,
    years: i32,
    market: &MarketContext,
) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity_of(base, years),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(term_float_spec(Tenor::quarterly()))
        .expect("valid floating cf")
        .build(Some(market), Some(curve_base(base)))
        .unwrap()
}

pub(super) fn build_overnight(
    base: Date,
    years: i32,
    method: FloatingLegCompounding,
    market: &MarketContext,
) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity_of(base, years),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(overnight_float_spec(Tenor::quarterly(), method))
        .expect("valid floating cf")
        .build(Some(market), Some(curve_base(base)))
        .unwrap()
}

pub(super) fn build_amortizing_linear(base: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity_of(base, years),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(Tenor::quarterly()),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap()
}

pub(super) fn build_fixed_with_periodic_fee(base: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            base,
            maturity_of(base, years),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(Tenor::quarterly()),
        })
        .expect("valid fixed cf")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(25),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".to_string(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee")
        .build(None, None)
        .unwrap()
}

pub(super) fn make_quarterly_periods(n_quarters: u32) -> finstack_quant_core::dates::PeriodPlan {
    let (range, end) = match n_quarters {
        20 => ("2025Q1..2029Q4", "2029Q4"),
        40 => ("2025Q1..2034Q4", "2034Q4"),
        _ => panic!("unknown quarterly workload"),
    };
    build_periods(range, Some(end)).unwrap()
}

pub(super) fn make_dated_flows(n: usize, base: Date) -> Vec<(Date, Money)> {
    (0..n)
        .map(|i| {
            let days = (i as i64) * 90 + 90;
            let d = base + time::Duration::days(days);
            (
                d,
                Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
            )
        })
        .collect()
}

pub(super) fn make_dense_multicurrency_flows(
    periods: &[Period],
    per_period: usize,
) -> Vec<(Date, Money)> {
    const CCYS: [Currency; 4] = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
    let mut presorted = Vec::with_capacity(periods.len() * per_period);
    for (p_idx, period) in periods.iter().enumerate() {
        for slot in 0..per_period {
            let ordinal = p_idx * per_period + slot;
            // For per_period = 25: 24 * 3 = 72 < 90 days, strictly inside [start, end).
            let date = period.get_start() + time::Duration::days((slot as i64) * 3);
            let ccy = CCYS[ordinal % 4];
            let cents = 100_000_i64 + ((ordinal as i64 * 37) % 50_000);
            let amount = Money::from_decimal(Decimal::new(cents, 2), ccy);
            presorted.push((date, amount));
        }
    }
    presorted
}

pub(super) fn make_fractional_repayments(base: Date, n: usize) -> Vec<(Date, Money)> {
    const TAILS: [i64; 4] = [1, 3, 7, 9];
    (0..n)
        .map(|i| {
            let date = base
                .add_months((i + 1) as i32)
                .expect("valid repayment date");
            let scale = match i % 3 {
                0 => 4_u32,
                1 => 6_u32,
                _ => 8_u32,
            };
            let unit = 10_i64.pow(scale);
            let frac = ((i as i64 * 1_373 + 17) % (unit / 10)) * 10 + TAILS[i % 4];
            let mantissa = (1_500 + (i as i64) * 7) * unit + frac;
            let amount = Money::from_decimal(Decimal::new(mantissa, scale), Currency::USD);
            (date, amount)
        })
        .collect()
}

pub(super) fn make_heterogeneous_multicurrency_schedules(
    base: Date,
    count: usize,
) -> Vec<CashFlowSchedule> {
    const CURRENCIES: [Currency; 4] = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
    const CALENDARS: [&str; 4] = ["usny", "target2", "gblo", "jpto"];

    (0..count)
        .map(|i| {
            let ccy = CURRENCIES[i % 4];
            let cal = CALENDARS[i % 4];
            let issue = base + time::Duration::days((i % 7) as i64 * 15);
            let years = 3 + (i % 5) as i32;
            let maturity = issue.add_months(years * 12).expect("valid leg maturity");
            let freq = if i % 2 == 0 {
                Tenor::quarterly()
            } else {
                Tenor::semi_annual()
            };
            let rate = dec!(0.03) + Decimal::new((i % 9) as i64 * 25, 4);
            let principal = Money::new(500_000.0 + (i % 5) as f64 * 250_000.0, ccy)
                .expect("valid leg principal");
            let day_count = if i % 2 == 0 {
                DayCount::Act360
            } else {
                DayCount::Act365F
            };
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(principal, issue, issue, maturity)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate,
                    schedule: ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: freq,
                            day_count,
                            business_day_convention: BusinessDayConvention::ModifiedFollowing,
                            calendar_id: Some(cal.into()),
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("valid schedule conventions"),
                })
                .expect("valid fixed cf");
            if i % 3 == 1 {
                let _ = builder
                    .amortization(AmortizationSpec::LinearTo {
                        final_notional: Money::zero(ccy),
                    })
                    .expect("valid amortization");
            } else if i % 3 == 2 {
                let _ = builder
                    .fee(FeeSpec::PeriodicBp {
                        base: FeeBase::Drawn,
                        bp: dec!(25),
                        frequency: freq,
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::ModifiedFollowing,
                        calendar_id: cal.to_string(),
                        stub: StubKind::None,
                        accrual_basis: FeeAccrualBasis::Opening,
                    })
                    .expect("valid fee");
            }
            let built = builder.build(None, None).expect("valid heterogeneous leg");
            CashFlowSchedule::from_flows(
                built.into_flows(),
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            )
            .expect("valid untracked multi-currency leg")
        })
        .collect()
}

pub(super) fn make_amortizing_schedule(base: Date, n_periods: usize) -> CashFlowSchedule {
    let (cash, principal) = match n_periods {
        40 => (25_000.0, -25_000.0),
        80 => (12_500.0, -12_500.0),
        160 => (6_250.0, -6_250.0),
        320 => (3_125.0, -3_125.0),
        _ => panic!("unknown amortization workload"),
    };
    let amount = Money::new(cash, Currency::USD).expect("valid repayment");
    let delta = Money::new(principal, Currency::USD).expect("valid principal delta");
    let flows: Vec<CashFlow> = (0..n_periods)
        .map(|i| {
            let days = ((i + 1) as i64) * 90;
            let date = base + time::Duration::days(days);
            CashFlowParams::new(date, None, amount, CFKind::Amortization, 0.25, None)
                .with_principal(delta, date)
                .build()
                .expect("valid cashflow")
        })
        .collect();

    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: base,
            balance: Money::from((1_000_000_i64, Currency::USD)),
            through_date: base + time::Duration::days(90 * n_periods as i64),
        }),
        CashFlowMeta {
            issue_date: Some(base),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture")
}

pub(super) fn five_year_fixed_json() -> &'static str {
    r#"{
      "principal_exchange": "initial_and_final",
      "notional": {
        "opening_date": "2025-01-15",
        "initial": { "amount": "1000000", "currency": "USD" },
        "amort": "none"
      },
      "issue_date": "2025-01-15",
      "maturity": "2030-01-15",
      "coupon_program": [{
        "kind": "fixed",
        "spec": {
          "coupon_type": "cash",
          "rate": "0.06",
          "schedule": {
            "frequency": { "count": 3, "unit": "months" },
            "day_count": "act_365f",
            "business_day_convention": "modified_following",
            "calendar_id": "weekends_only",
            "stub": "none",
            "grid": "natural",
            "payment_lag_days": 0,
            "adjust_accrual_dates": false
          }
        }
      }]
    }"#
}
