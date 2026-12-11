//! Shared schedule and market fixtures for cashflow Criterion targets.
#![allow(dead_code)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CashflowRepresentation, CouponType,
    FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, Notional, OvernightIndexConstraintApplication, PrincipalExchange, RollRule,
    ScheduleParams,
};
use finstack_quant_cashflows::{ScheduleBuildOpts, schedule_from_classified_flows};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, Period, PeriodId, StubKind, Tenor,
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
    ScheduleParams {
        frequency,
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

pub(super) fn float_params(frequency: Tenor) -> ScheduleParams {
    ScheduleParams {
        frequency,
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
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

pub(super) fn make_forward_market(base: Date) -> MarketContext {
    // Curve origin sits before issue so T-2 term resets and 5-business-day
    // overnight lookback observations project instead of requiring fixings.
    let curve_base = base + time::Duration::days(-45);
    let fwd = ForwardCurve::builder(INDEX_ID)
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (10.0, (-0.045_f64 * 10.0).exp()),
            (40.0, (-0.045_f64 * 40.0).exp()),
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
    let curve_base = base + time::Duration::days(-45);
    let knots: Vec<(f64, f64)> = (0..=35)
        .map(|year| {
            let t = f64::from(year);
            let df = (-(0.03 * t + 0.04 * t * t / 70.0)).exp();
            (t, df)
        })
        .collect();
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
    let curve_base = base + time::Duration::days(-45);
    let df_1y = (-0.02_f64).exp();
    let knots = [
        (0.0, 1.0),
        (1.0, df_1y),
        (2.0, df_1y * (-0.075_f64 * 1.0).exp()),
        (5.0, df_1y * (-0.075_f64 * 4.0).exp()),
        (10.0, df_1y * (-0.075_f64 * 9.0).exp()),
        (20.0, df_1y * (-0.075_f64 * 19.0).exp()),
        (35.0, df_1y * (-0.075_f64 * 34.0).exp()),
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
            maturity_of(base, years),
        )
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(frequency),
        })
        .build(None)
        .unwrap()
}

pub(super) fn build_monthly(base: Date, years: i32) -> CashFlowSchedule {
    let maturity = maturity_of(base, years);
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            maturity,
        )
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        })
        .build(None)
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
            maturity,
        )
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: lag,
                adjust_accrual_dates,
                roll_rule: RollRule::None,
            },
        })
        .build(None)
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
            maturity,
        )
        .principal_exchange(exchange)
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::zero(Currency::USD),
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        })
        .build(None)
        .expect("valid monthly amortizing schedule")
}

pub(super) fn term_float_spec(frequency: Tenor) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: INDEX_ID.into(),
            forward_curve_id: INDEX_ID.into(),
            spread_bp: dec!(200.0),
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
            forward_curve_id: INDEX_ID.into(),
            spread_bp: dec!(200.0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: frequency,
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: Some(method),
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
            maturity_of(base, years),
        )
        .floating_cf(term_float_spec(Tenor::quarterly()))
        .build(Some(market))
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
            maturity_of(base, years),
        )
        .floating_cf(overnight_float_spec(Tenor::quarterly(), method))
        .build(Some(market))
        .unwrap()
}

pub(super) fn build_amortizing_linear(base: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            maturity_of(base, years),
        )
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(Tenor::quarterly()),
        })
        .build(None)
        .unwrap()
}

pub(super) fn build_fixed_with_periodic_fee(base: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            base,
            maturity_of(base, years),
        )
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: weekends_params(Tenor::quarterly()),
        })
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(25),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".to_string(),
            stub: StubKind::None,
            accrual_basis: Default::default(),
        })
        .build(None)
        .unwrap()
}

pub(super) fn make_quarterly_periods(base: Date, n_quarters: u32) -> Vec<Period> {
    let mut periods = Vec::with_capacity(n_quarters as usize);
    let mut year = base.year();
    let mut q = ((base.month() as u8 - 1) / 3) + 1;

    for _ in 0..n_quarters {
        let start_month = (q - 1) * 3 + 1;
        let end_month = q * 3;
        let end_year = if end_month == 12 { year + 1 } else { year };
        let end_m = if end_month == 12 { 1 } else { end_month + 1 };

        let start =
            Date::from_calendar_date(year, Month::try_from(start_month).unwrap(), 1).unwrap();
        let end = Date::from_calendar_date(end_year, Month::try_from(end_m).unwrap(), 1).unwrap();

        periods.push(Period {
            id: PeriodId::quarter(year, q).expect("valid period fixture"),
            start,
            end,
            is_actual: true,
        });

        q += 1;
        if q > 4 {
            q = 1;
            year += 1;
        }
    }
    periods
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
            let date = period.start + time::Duration::days((slot as i64) * 3);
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

pub(super) fn heterogeneous_schedule_row_count(count: usize) -> usize {
    (0..count)
        .map(|i| {
            let years = 3 + (i % 5);
            let periods = years * if i % 2 == 0 { 4 } else { 2 };
            match i % 3 {
                0 => periods + 2,
                1 => 2 * periods + 1,
                _ => 2 * periods + 2,
            }
        })
        .sum()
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
                .principal(principal, issue, maturity)
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate,
                    schedule: ScheduleParams {
                        frequency: freq,
                        day_count,
                        business_day_convention: BusinessDayConvention::ModifiedFollowing,
                        calendar_id: cal.into(),
                        stub: StubKind::None,
                        end_of_month: false,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                        roll_rule: RollRule::None,
                    },
                });
            if i % 3 == 1 {
                let _ = builder.amortization(AmortizationSpec::LinearTo {
                    final_notional: Money::zero(ccy),
                });
            } else if i % 3 == 2 {
                let _ = builder.fee(FeeSpec::PeriodicBp {
                    base: FeeBase::Drawn,
                    bp: dec!(25),
                    frequency: freq,
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: cal.to_string(),
                    stub: StubKind::None,
                    accrual_basis: FeeAccrualBasis::PointInTime,
                });
            }
            let built = builder.build(None).expect("valid heterogeneous leg");
            let mut meta = built.get_meta().clone();
            meta.untracked_principal = true;
            if i % 3 == 0 {
                meta.representation = CashflowRepresentation::Projected;
            }
            let notional = built.get_notional().clone();
            let dc = built.get_day_count();
            CashFlowSchedule::from_flows(built.into_flows(), notional, dc, meta)
                .expect("valid untracked multi-currency leg")
        })
        .collect()
}

pub(super) fn make_amortizing_schedule(base: Date, n_periods: usize) -> CashFlowSchedule {
    let per = 1_000_000.0 / n_periods as f64;
    let flows: Vec<CashFlow> = (0..n_periods)
        .map(|i| {
            let days = ((i + 1) as i64) * 90;
            let date = base + time::Duration::days(days);
            let amount = Money::new(per, Currency::USD).expect("valid repayment");
            CashFlowParams::new(date, None, amount, CFKind::Amortization, 0.25, None)
                .with_principal_delta(amount.checked_neg())
                .with_principal_date(date)
                .build()
                .expect("valid cashflow")
        })
        .collect();

    schedule_from_classified_flows(
        flows,
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            ),
            meta: CashFlowMeta {
                issue_date: Some(base),
                ..Default::default()
            },
        },
    )
    .expect("valid schedule fixture")
}

pub(super) fn five_year_fixed_json() -> &'static str {
    r#"{
      "notional": {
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
          "frequency": { "count": 3, "unit": "months" },
          "day_count": "act_365f",
          "business_day_convention": "modified_following",
          "calendar_id": "weekends_only",
          "stub": "none",
          "end_of_month": false,
          "payment_lag_days": 0
        }
      }]
    }"#
}

pub(super) fn notional(k: f64) -> Notional {
    Notional::par(k, Currency::USD).expect("valid notional fixture")
}
