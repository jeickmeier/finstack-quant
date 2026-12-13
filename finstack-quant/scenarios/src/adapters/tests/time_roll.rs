use super::*;

fn roll(ctx: &mut ExecutionContext, period: &str, mode: TimeRollMode) -> Result<RollForwardReport> {
    let provider =
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default();
    apply_time_roll_forward(ctx, period, mode, &[], &provider)
}
use crate::TimeRollMode;
use crate::engine::ExecutionContext;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use time::Month;
use time::macros::date;

#[derive(Clone)]
struct MissingCashflows(Attributes);

impl finstack_quant_cashflows::CashflowScheduleSource for MissingCashflows {
    fn raw_cashflow_schedule(
        &self,
        _: &MarketContext,
        _: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        Err(finstack_quant_core::Error::Validation(
            "missing fixing for coupon".into(),
        ))
    }
}

impl Instrument for MissingCashflows {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        "missing-cashflows"
    }
    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::Bond
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        &self.0
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.0
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
        Money::new(100.0, Currency::USD)
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(Default::default())
    }
}

#[test]
fn fixing_projection_failure_leaves_market_and_date_unchanged() {
    use finstack_quant_core::market_data::{
        context::MarketContextState, scalars::ScalarTimeSeries,
    };

    let origin = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(origin)
        .knots([(0.0, 1.0), (1.0, 0.98)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(origin, 0.035)],
                Some(Currency::USD),
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
    let before = serde_json::to_value(
        MarketContextState::try_from(&market).expect("coherent market snapshot"),
    )
    .unwrap();
    let mut instruments: Vec<Box<dyn Instrument>> =
        vec![Box::new(MissingCashflows(Attributes::new()))];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: origin,
    };
    let error = roll(&mut ctx, "1M", TimeRollMode::CalendarDays)
        .expect_err("fixing projection must fail before committing the roll");
    assert!(matches!(error, crate::Error::Validation(_)));
    let message = error.to_string();
    for detail in [
        "pre-roll fixing projection",
        "missing-cashflows",
        "missing fixing for coupon",
    ] {
        assert!(message.contains(detail), "{message}");
    }
    assert_eq!(ctx.as_of, origin);
    assert_eq!(
        serde_json::to_value(
            MarketContextState::try_from(&*ctx.market).expect("coherent market snapshot")
        )
        .unwrap(),
        before
    );
}

#[test]
fn cashflow_failure_excludes_instrument_from_carry() {
    let market = MarketContext::new();
    let instruments: Vec<Box<dyn Instrument>> = vec![Box::new(MissingCashflows(Attributes::new()))];
    let markets = RollMarkets {
        opening: &market,
        projected: &market,
        rolled: &market,
    };
    let (instrument_carry, total_carry, failed_instruments) = calculate_instrument_pnl(
        &instruments,
        &markets,
        date!(2025 - 01 - 01),
        date!(2025 - 02 - 01),
    );
    assert!(instrument_carry.is_empty());
    assert!(total_carry.is_empty());
    assert_eq!(failed_instruments.len(), 1);
    assert_eq!(failed_instruments[0].0, "missing-cashflows");
    assert!(
        failed_instruments[0].1.starts_with("period cash failed:"),
        "{}",
        failed_instruments[0].1
    );
    assert!(
        failed_instruments[0]
            .1
            .contains("missing fixing for coupon")
    );
}

#[test]
fn roll_forward_report_keeps_only_live_fields() {
    let report = RollForwardReport {
        old_date: date!(2025 - 01 - 01),
        new_date: date!(2025 - 02 - 01),
        days: 31,
        instrument_carry: Vec::new(),
        total_carry: IndexMap::new(),
        failed_instruments: Vec::new(),
    };

    assert_eq!(report.days, 31);
}

#[test]
fn apply_time_roll_forward_reports_bond_carry() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("BOND1".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(730))
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Thirty360)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()
            .expect("valid bond"),
    )];

    let pv_base = instruments
        .first()
        .expect("bond instrument")
        .as_ref()
        .value(&market, base_date)
        .expect("pv at base as_of before roll")
        .amount();

    // 2025-01-01 + 1M lands on Saturday 2025-02-01; ModifiedFollowing under
    // the weekends-only fallback carries it to Monday 2025-02-03.
    let expected_date = base_date + time::Duration::days(33);
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let report = roll(&mut ctx, "1M", TimeRollMode::BusinessDays).expect("time roll succeeds");
    assert_eq!(ctx.as_of, expected_date);
    assert_eq!(report.new_date, expected_date);
    assert_eq!(report.days, 33);
    assert!(
        !report.instrument_carry.is_empty(),
        "expected instrument carry to be populated"
    );

    let bond_carry = report
        .instrument_carry
        .iter()
        .find(|(id, _)| id == "BOND1")
        .expect("BOND1 should have carry entry");
    assert_eq!(
        bond_carry.1.currency(),
        Currency::USD,
        "bond carry is in the bond's PV currency"
    );
    assert!(
        report.total_carry.get(&Currency::USD).is_some(),
        "total carry should have USD entry"
    );

    let rolled = instruments
        .first()
        .expect("bond instrument")
        .as_ref()
        .price_with_metrics(
            &market,
            report.new_date,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("metrics at rolled as_of");
    assert!(rolled.value.amount().is_finite());
    assert_ne!(rolled.value.amount(), pv_base);
    let theta = *rolled
        .measures
        .get("theta")
        .expect("theta at rolled horizon");
    assert!(theta.is_finite());
}

/// Realized-forward theta: carry uses PV on the rolled market at t1,
/// not a frozen-knot lookup of the unrolled curve at a shifted as_of.
#[test]
fn apply_time_roll_forward_carry_uses_rolled_market_theta() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("BOND1".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(730))
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Thirty360)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()
            .expect("valid bond"),
    )];

    let instrument = instruments.first().expect("bond instrument").as_ref();
    let pv_old = instrument
        .value(&market, base_date)
        .expect("pv at t0 on unrolled market");

    // 2025-01-01 + 1M calendar is 2025-02-01 (31 days, unadjusted).
    let new_date = base_date + time::Duration::days(31);
    let cf_sum = finstack_quant_valuations::metrics::collect_period_cash(
        instrument,
        &market,
        base_date,
        new_date,
        Currency::USD,
    )
    .expect("period cash")
    .total;

    let rolled = market
        .condition(new_date)
        .expect("condition market for expected t1");
    let pv_new = instrument
        .value(&rolled, new_date)
        .expect("pv at t1 on rolled market");
    let expected = pv_new
        .checked_sub(pv_old)
        .and_then(|diff| diff.checked_add(cf_sum))
        .expect("pv diff");
    let expected_carry = expected.amount();

    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");
    assert_eq!(ctx.as_of, new_date);
    assert_eq!(report.days, 31);

    let actual = report
        .total_carry
        .get(&Currency::USD)
        .expect("USD carry")
        .amount();
    assert!(
        (actual - expected_carry).abs() < 1e-10,
        "total_carry[USD] should equal value(rolled, t1) - value(old, t0) + period cash: \
         actual={actual} expected={expected_carry}"
    );
}

/// Roll a bare context and return `(new_date, days)` for the given mode.
fn roll_dates(base_date: Date, period: &str, mode: TimeRollMode) -> (Date, i64) {
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    let report = roll(&mut ctx, period, mode).expect("time roll succeeds");
    (report.new_date, report.days)
}

#[test]
fn time_roll_rejects_out_of_range_dates_without_mutating_context() {
    use finstack_quant_core::market_data::context::MarketContextState;

    for mode in [
        TimeRollMode::Approximate,
        TimeRollMode::CalendarDays,
        TimeRollMode::BusinessDays,
    ] {
        let mut market = MarketContext::new();
        let before = serde_json::to_value(
            MarketContextState::try_from(&market).expect("coherent market snapshot"),
        )
        .expect("market snapshot");
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: Date::MAX,
        };

        let error = roll(&mut ctx, "1D", mode).expect_err("out-of-range roll returns an error");
        assert!(matches!(error, crate::error::Error::Core(_)), "{error}");
        assert_eq!(ctx.as_of, Date::MAX);
        assert_eq!(
            serde_json::to_value(
                MarketContextState::try_from(&*ctx.market).expect("coherent market snapshot")
            )
            .expect("unchanged market snapshot"),
            before
        );
    }
}

#[test]
fn approximate_mode_preserves_core_month_rounding() {
    let base_date = date!(2025 - 01 - 01);
    assert_eq!(
        roll_dates(base_date, "6M", TimeRollMode::Approximate).1,
        183
    );
    assert_eq!(
        roll_dates(base_date, "12M", TimeRollMode::Approximate).1,
        365
    );
}

/// `BusinessDays` must not silently degrade into `CalendarDays`.
///
/// `Tenor::add_to_date` discards the business-day convention when no
/// calendar is supplied, which previously made the two modes bit-identical
/// and landed horizons on weekends. The weekends-only fallback keeps them
/// distinct whenever the unadjusted target is not a business day.
#[test]
fn business_days_mode_differs_from_calendar_days_on_weekend_targets() {
    // Wed 2025-01-01 + 1M = Sat 2025-02-01.
    let base_date = date!(2025 - 01 - 01);

    let (cal_date, cal_days) = roll_dates(base_date, "1M", TimeRollMode::CalendarDays);
    assert_eq!(
        cal_date,
        date!(2025 - 02 - 01),
        "calendar mode is unadjusted"
    );
    assert_eq!(cal_days, 31);
    assert!(cal_date.is_weekend(), "test premise: target is a weekend");

    let (bus_date, bus_days) = roll_dates(base_date, "1M", TimeRollMode::BusinessDays);
    assert_eq!(
        bus_date,
        date!(2025 - 02 - 03),
        "ModifiedFollowing should carry Saturday to Monday"
    );
    assert_eq!(bus_days, 33);

    assert_ne!(
        cal_date, bus_date,
        "BusinessDays must not be an alias for CalendarDays"
    );
}

/// ModifiedFollowing must roll *back* rather than cross a month boundary.
#[test]
fn business_days_mode_honours_modified_following_month_end() {
    // Fri 2025-04-25 + 1W = Fri 2025-05-02 (a business day, unchanged).
    let (plain, _) = roll_dates(date!(2025 - 04 - 25), "1W", TimeRollMode::BusinessDays);
    assert_eq!(plain, date!(2025 - 05 - 02));

    // Mon 2025-03-31 + 2M = Sat 2025-05-31, the last day of May. Plain
    // Following would cross into June, so ModifiedFollowing must step back
    // to Friday 2025-05-30.
    let (month_end, days) = roll_dates(date!(2025 - 03 - 31), "2M", TimeRollMode::BusinessDays);
    assert_eq!(
        month_end,
        date!(2025 - 05 - 30),
        "ModifiedFollowing must not cross the month boundary"
    );
    assert_eq!(days, 60);
}

/// When the unadjusted target is already a business day, the two
/// calendar-resolving modes must agree exactly.
#[test]
fn business_and_calendar_modes_agree_on_business_day_targets() {
    // Wed 2025-01-15 + 3M = Tue 2025-04-15, already a business day.
    let base_date = date!(2025 - 01 - 15);
    let calendar = roll_dates(base_date, "3M", TimeRollMode::CalendarDays);
    let business = roll_dates(base_date, "3M", TimeRollMode::BusinessDays);
    assert_eq!(calendar, business);
    assert_eq!(calendar.0, date!(2025 - 04 - 15));
}

/// Realized-forward roll semantics : after
/// `TimeRollForward`, the rolled discount curve satisfies
/// `DF_rolled(T - dt) = DF_old(T) / DF_old(dt)`, so the booked carry
/// equals the PV move and the post-roll market state is consistent.
#[test]
fn apply_time_roll_forward_realizes_discount_forwards() {
    use finstack_quant_core::dates::DayCountContext;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.955), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    let old_curve = curve.clone();

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");

    let rolled_curve = market.get_discount("USD-OIS").expect("rolled curve");
    let dt = old_curve
        .day_count()
        .year_fraction(base_date, report.new_date, DayCountContext::default())
        .expect("year fraction");
    let df_dt = old_curve.df(dt).expect("df");

    for t_old in [1.0_f64, 2.0, 5.0] {
        let expected = old_curve.df(t_old).expect("df") / df_dt;
        let actual = rolled_curve.df(t_old - dt).expect("df");
        assert!(
            (actual - expected).abs() < 1e-12,
            "DF_rolled({}) should equal DF_old({t_old})/DF_old(dt): {actual} vs {expected}",
            t_old - dt
        );
    }
}
