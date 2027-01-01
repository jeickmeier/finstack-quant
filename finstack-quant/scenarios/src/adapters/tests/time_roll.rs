use super::*;

fn roll(ctx: &mut ExecutionContext, period: &str, mode: TimeRollMode) -> Result<RollForwardReport> {
    let provider =
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default();
    let options = finstack_quant_valuations::instruments::PricingOptions::default();
    apply_time_roll_forward(ctx, period, mode, &[], &provider, &options, None)
}
use crate::TimeRollMode;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use time::Month;
use time::macros::date;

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
        vec![Box::new(Bond::example_floating().expect("FRN"))];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: origin,
    };
    let error = roll(&mut ctx, "1M", TimeRollMode::CalendarDays)
        .expect_err("fixing projection must fail before committing the roll");
    assert!(
        matches!(
            error,
            crate::Error::Core(finstack_quant_core::Error::Validation(ref msg))
                if msg.contains("USD-SOFR-3M") && msg.contains("FIXING:USD-SOFR-3M")
        ),
        "expected unwrapped Core::Validation for FIXING:USD-SOFR-3M, got: {error:?}"
    );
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
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
    use finstack_quant_valuations::instruments::fx::fx_swap::FxSwap;
    // The two marks have dated EUR/USD quotes. Period cash also needs a
    // fixing on January 5, the near settlement, deliberately absent here.
    let start = date!(2024 - 01 - 02);
    let end = date!(2024 - 01 - 09);
    let fx = FxMatrix::new(std::sync::Arc::new(SimpleFxProvider::new()), None);
    for date in [start, end] {
        fx.set_quote_on(
            Currency::EUR,
            Currency::USD,
            date,
            FxConversionPolicy::CashflowDate,
            1.14,
        )
        .unwrap();
    }
    let mut market = MarketContext::new().insert_fx(fx);
    for id in ["USD-OIS", "EUR-OIS"] {
        let curve = DiscountCurve::builder(id)
            .base_date(start)
            .knots([(0., 1.), (1., 0.96)])
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        market.insert_mut(curve).unwrap();
    }
    let instruments: Vec<Box<dyn Instrument>> = vec![Box::new(FxSwap::example().expect("FX swap"))];
    let rolled = market.condition(end).expect("condition");
    let pricing_options = PricingOptions::default();
    let markets = RollMarkets {
        opening: &market,
        rolled: &rolled,
        pricing_options: &pricing_options,
    };
    let (instrument_carry, total_carry, failed_instruments) =
        calculate_instrument_pnl(&instruments, &markets, start, end);
    assert!(instrument_carry.is_empty());
    assert!(total_carry.is_empty());
    assert_eq!(failed_instruments.len(), 1);
    assert_eq!(failed_instruments[0].0, "FXSWAP-EURUSD-6M");
    let reason = &failed_instruments[0].1;
    assert!(reason.starts_with("period cash failed:"), "{reason}");
    assert!(reason.contains("EUR") && reason.contains("USD"), "{reason}");
}

#[test]
fn roll_forward_report_keeps_only_live_fields() {
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 01 - 01),
        instruments: None,
        model: None,
        calendar: None,
    };
    let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("calendar month");
    assert_eq!(report.old_date, date!(2025 - 01 - 01));
    assert_eq!(report.new_date, date!(2025 - 02 - 01));
    assert!(report.instrument_carry.is_empty());
    assert!(report.total_carry.is_empty());
    assert!(report.failed_instruments.is_empty());
    assert_eq!(
        serde_json::to_value(&report)
            .unwrap()
            .as_object()
            .unwrap()
            .len(),
        6
    );
    assert_eq!(report.days, 31);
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
            .maturity(time::macros::date!(2027 - 01 - 01))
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

    // Hagan-West cubic log discounts for USD 5 and 105 at 1y and 2y,
    // conditioned on 31 calendar days. No intervening payments.
    let new_date = date!(2025 - 02 - 01);
    let expected_carry = 0.18053327502791205;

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

    assert!(report.failed_instruments.is_empty());
    assert_eq!(report.instrument_carry.len(), 1);
    assert_eq!(report.instrument_carry[0].0, "BOND1");
    assert!((report.instrument_carry[0].1.amount() - expected_carry).abs() < 1e-10);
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

    for mode in [TimeRollMode::CalendarDays, TimeRollMode::BusinessDays] {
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.955), (5.0, 0.90)])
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
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");

    let rolled_curve = market.get_discount("USD-OIS").expect("rolled curve");
    assert_eq!(report.new_date, date!(2025 - 02 - 01));
    // ACT/365F times remaining to each source knot, divided discounts
    // from the first Hagan-West interval evaluated offline at day 31.
    for (remaining, expected) in [
        (0.915068493150685, 0.9815662984805382),
        (1.915068493150685, 0.9565263418866469),
        (4.9150684931506845, 0.9014384373800861),
    ] {
        let actual = rolled_curve.df(remaining).expect("df");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{remaining}: {actual} vs {expected}"
        );
    }
}

#[derive(Clone)]
struct UnregisteredBondWrapper {
    bond: Bond,
}

impl finstack_quant_cashflows::CashflowScheduleSource for UnregisteredBondWrapper {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.bond.raw_cashflow_schedule(market, as_of)
    }
}

impl Instrument for UnregisteredBondWrapper {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.bond.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.bond.id()
    }
    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        self.bond.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.bond.default_model()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        self.bond.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.bond.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.bond.base_value(market, as_of)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.bond.base_value_raw_with_currency(market, as_of)
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.bond.market_dependencies()
    }
}

#[test]
fn custom_unregistered_instrument_computes_carry() {
    let base_date = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let bond = Bond::builder()
        .id("BOND1".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(base_date)
        .maturity(date!(2027 - 01 - 01))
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
        .expect("valid bond");
    let wrapper = UnregisteredBondWrapper { bond };
    assert!(std::ptr::eq(wrapper.family(), Family::unregistered()));
    assert!(matches!(
        wrapper.price_with_metrics(&market, base_date, &[], PricingOptions::default()),
        Err(PricingError::UnknownPricer { .. })
    ));

    let expected_carry = 0.18053327502791205;
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(wrapper)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };
    let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");
    assert!(
        report.failed_instruments.is_empty(),
        "unexpected failures: {:?}",
        report.failed_instruments
    );
    assert_eq!(report.instrument_carry.len(), 1);
    assert_eq!(report.instrument_carry[0].0, "BOND1");
    assert!((report.instrument_carry[0].1.amount() - expected_carry).abs() < 1e-10);
    let total_usd = report
        .total_carry
        .get(&Currency::USD)
        .expect("USD carry")
        .amount();
    assert!((total_usd - expected_carry).abs() < 1e-10);
}

fn forward_starting_bond() -> (Date, MarketContext, Bond) {
    use finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams;

    let origin = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(origin)
        .knots([(0.0, 1.0), (2.0, 0.96)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert discount curve");
    let frn =
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            FloatingBondParams {
                id: "FRN-UNSEASONED".into(),
                notional: Money::from((100_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: finstack_quant_core::decimal::parse_decimal("100").expect("spread"),
                issue_date: date!(2025 - 01 - 15),
                maturity: date!(2027 - 01 - 01),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                quote_compounding: finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ),
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate,
        )
        .expect("unseasoned FRN");
    (origin, market, frn)
}

#[test]
fn missing_projection_curve_preserves_not_found_error() {
    let (origin, mut market, frn) = forward_starting_bond();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(frn)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: origin,
    };
    let error = roll(&mut ctx, "6M", TimeRollMode::CalendarDays)
        .expect_err("missing projection curve must fail");
    assert!(
        matches!(
            error,
            crate::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::MissingCurve { ref requested, ref suggestions }
            )) if requested == "USD-SOFR-3M" && suggestions.is_empty()
        ),
        "expected NotFound for USD-SOFR-3M, got: {error:?}"
    );
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::NotFound);
}

#[test]
fn scenario_rejects_an_unpublished_actual_at_a_crossing_key_without_mutation() {
    use finstack_quant_core::market_data::{
        scalars::{ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation},
        term_structures::ForwardCurve,
    };
    let (origin, market, frn) = forward_starting_bond();
    // The 15 January issue resets two US business days earlier.
    let reset = date!(2025 - 01 - 13);
    let mut market = market
        .insert(ForwardCurve::flat("USD-SOFR-3M", origin, 0.03, DayCount::Act360).unwrap())
        .unwrap()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(reset, 0.075)],
                Some(Currency::USD),
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
    let before = serde_json::to_value(&market).unwrap();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(frn)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: origin,
    };
    let error = roll(&mut ctx, "1M", TimeRollMode::CalendarDays)
        .expect_err("a selected actual dataset cannot be revised");
    assert!(
        error.to_string().contains("unpublished exact observation"),
        "{error}"
    );
    assert_eq!(ctx.as_of, origin);
    assert_eq!(serde_json::to_value(&*ctx.market).unwrap(), before);
}
