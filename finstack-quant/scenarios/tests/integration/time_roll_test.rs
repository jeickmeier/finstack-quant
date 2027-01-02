//! Tests for time roll-forward with carry/theta.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TimeRollMode,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use time::Month;
use time::macros::date;

#[test]
fn test_time_roll_1_day() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "roll_1d".into(),
        name: Some("Roll 1 Day".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1D".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let original_date = ctx.as_of;
    let report = engine.apply(&scenario, &mut ctx).unwrap();

    assert_eq!(report.operations_applied, 1);

    // Verify date advanced by 1 day
    let expected_date = time::macros::date!(2025 - 01 - 02);
    assert_eq!(ctx.as_of, expected_date);
    assert_ne!(ctx.as_of, original_date);
}

/// W8 regression: TimeRollForward must reject negative day shifts. The engine
/// is only meaningful for forward time; a negative period (whether produced
/// by Tenor::parse or a downstream calculation) silently corrupts carry and
/// market-data roll. Either Tenor::parse rejects the string (preferred) or
/// the time-roll adapter's explicit guard does.
#[test]
fn test_time_roll_negative_period_is_rejected() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "backward_roll".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "-1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("backward roll must be rejected");
    let msg = err.to_string();
    assert!(
        matches!(err, finstack_quant_scenarios::Error::Validation(_)),
        "expected Error::Validation, got: {err:?}"
    );
    assert!(
        msg.contains("backward")
            || msg.to_ascii_lowercase().contains("negative")
            || msg.to_ascii_lowercase().contains("invalid"),
        "error should describe the negative period, got: {msg}"
    );
}

#[test]
fn test_time_roll_1_month() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: Some("Roll 1 Month".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify date advanced using calendar-aware month addition. 2025-01-01 + 1M
    // is Saturday 2025-02-01, so Modified Following on weekends only carries the
    // target to Monday 2025-02-03 (33 calendar days).
    let expected_date = time::macros::date!(2025 - 02 - 03);
    assert_eq!(ctx.as_of, expected_date);
}

#[test]
fn test_time_roll_1_year() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "roll_1y".into(),
        name: Some("Roll 1 Year".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1Y".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify date advanced by 365 days
    let expected_date = time::macros::date!(2026 - 01 - 01);
    assert_eq!(ctx.as_of, expected_date);
}

#[test]
fn test_time_roll_with_bond_carry() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Setup discount curve
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    // Create a bond instrument
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("BOND1".into())
            .notional(
                finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("valid money fixture"),
            )
            .issue_date(base_date)
            .maturity(time::macros::date!(2027 - 01 - 01))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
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
            .unwrap(),
    )];

    // 2025-01-01 + 1M is Saturday 2025-02-01; WeekendsOnlyModifiedFollowing carries the target
    // to Monday 2025-02-03 (33 calendar days).
    let expected_date = time::macros::date!(2025 - 02 - 03);
    use finstack_quant_valuations::metrics::MetricId;

    let pv_base = {
        instruments
            .first()
            .expect("bond instrument")
            .as_ref()
            .value(&market, base_date)
            .expect("pv at base as_of before roll")
            .amount()
    };

    let report = {
        let scenario = ScenarioSpec {
            id: "roll_bond_carry".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: true,
                    hazard_rolls: vec![],
                },
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };
        let engine = ScenarioEngine::default();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut instruments),
            calendar: None,
            as_of: base_date,
        };
        let report = engine.apply(&scenario, &mut ctx).unwrap();
        assert_eq!(ctx.as_of, expected_date);
        report
    };

    assert_eq!(report.operations_applied, 1);

    // Reprice at the rolled horizon (explicit as_of, not the pre-roll base date).
    let rolled = instruments
        .first()
        .expect("bond instrument")
        .as_ref()
        .price_with_metrics(
            &market,
            expected_date,
            &[MetricId::Theta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("metrics at rolled as_of");
    // Independent discounted 5 and 105 USD cash flows at 1y and 2y under
    // Hagan-West (cubic log discounts here), conditioned on calendar day 33.
    // No intervening cash. Tolerance covers floating-point discounting.
    assert!((pv_base - 105.68995841315838).abs() < 1e-10);
    assert!((rolled.value.amount() - 105.88215057954622).abs() < 1e-10);
    assert!((rolled.get_measures()["theta"] - 0.005829996716286701).abs() < 1e-10);
    let roll = report.time_roll.expect("roll details");
    assert!(roll.failed_instruments.is_empty());
    assert_eq!(roll.instrument_carry.len(), 1);
    assert_eq!(roll.instrument_carry[0].0, "BOND1");
    assert!((roll.instrument_carry[0].1.amount() - 0.19219216638784076).abs() < 1e-10);
    assert!((roll.total_carry[&Currency::USD].amount() - 0.19219216638784076).abs() < 1e-10);
}

/// Horizon return over a forward-start deposit's opening draw.
///
/// 100k USD at 4.5% ACT/360, drawn 2024-01-04 and repaid with 1,137.50 of
/// interest on 2024-04-04, valued 2024-01-02 and rolled one week to
/// 2024-01-09 on a log-linear curve with DF = 0.96^(days/365) from its base
/// date. The draw is in the opening PV and paid inside the horizon:
///   PV(t0) = 101,137.50 * 0.96^(93/365) - 100,000 * 0.96^(2/365) = 113.3642
///   PV(t1) = 101,137.50 * 0.96^(86/365)                         = 100,169.3891
///   total P&L = PV(t1) + (-100,000) - PV(t0) = 56.0250
#[test]
fn horizon_return_counts_forward_start_deposit_draw_as_period_cash() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_scenarios::compute_horizon_return;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;

    let as_of = Date::from_calendar_date(2024, Month::January, 2).unwrap();
    // The example deposit is 100k USD at 4.5% ACT/360 discounted on USD-OIS.
    let mut deposit = Deposit::example().expect("deposit");
    deposit.start_date = Date::from_calendar_date(2024, Month::January, 4).unwrap();
    deposit.maturity = Date::from_calendar_date(2024, Month::April, 4).unwrap();
    assert_eq!(deposit.notional, Money::from((100_000_i64, Currency::USD)));
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let scenario = ScenarioSpec {
        id: "roll_1w".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1W".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let instrument: Arc<dyn Instrument> = Arc::new(deposit);
    let result = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        finstack_quant_scenarios::HorizonControls {
            model: None,
            method: finstack_quant_attribution::AttributionMethod::Parallel,
            execution_policy: finstack_quant_attribution::ExecutionPolicy::Parallel,
            full_cross_attribution: false,
            residual_abs: 1.0,
            residual_fraction: 0.001,
            calendar_id: None,
        },
        None,
    )
    .expect("horizon return");

    let expected = 56.02496502593567;
    let total = result.get_attribution().total_pnl.amount();
    assert!(
        (total - expected).abs() < 1e-6,
        "total P&L {total}, expected {expected}"
    );
}

/// Roll `ctx` forward by `period` calendar days through the engine.
fn roll(ctx: &mut ExecutionContext, period: &str) -> finstack_quant_scenarios::RollForwardReport {
    let spec = ScenarioSpec {
        id: "roll".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: period.into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: true,
                hazard_rolls: vec![],
            },
        }],
        ..ScenarioSpec::default()
    };
    ScenarioEngine::default()
        .apply(&spec, ctx)
        .expect("roll succeeds")
        .time_roll
        .expect("roll report")
}

#[test]
fn time_roll_materializes_raw_index_fixings_before_curve_roll() {
    let origin = date!(2025 - 01 - 02);
    let reset = date!(2025 - 01 - 03);
    let mut bond =
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "ROLL-FRN".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 150.into(),
                issue_date: reset,
                maturity: date!(2026 - 01 - 03),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate,
        )
        .expect("floating bond");
    if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
        spec.rate_spec.reset_lag_days = 0;
    }
    let mut market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(origin)
                .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(ForwardCurve::flat("USD-SOFR-3M", origin, 0.03, DayCount::Act360).expect("forward"))
        .expect("insert market curve");
    market.insert_series_mut(
        finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![],
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    // Ninety days ACT/360, 3% continuous projection converted to a simple rate.
    let expected_index = 0.030112781778135755;

    // A later publication can be loaded but is outside the selected opening
    // phase. Preserve retains the dataset and cutoff. If the date alone
    // published this fixing the bond would use 7.5% and omit this projection.
    let mut later = market
        .clone()
        .insert_series(
            finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(reset, 0.075)],
                Some(Currency::USD),
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .with_published_fixings(reset, vec!["USD-SOFR-3M".into()])
        .unwrap();
    let mut held = ExecutionContext {
        market: &mut later,
        model: None,
        instruments: None,
        calendar: None,
        as_of: origin,
    };
    ScenarioEngine::default()
        .apply(
            &market_roll("2025-01-03", TimeRollMode::ExactDate),
            &mut held,
        )
        .unwrap();
    let restored: MarketContext =
        serde_json::from_str(&serde_json::to_string(held.market).unwrap()).unwrap();
    assert_eq!(restored.get_information_date(reset), origin);
    assert!(!restored.get_fixing_published("USD-SOFR-3M", reset));
    assert_eq!(
        restored
            .get_series("FIXING:USD-SOFR-3M")
            .unwrap()
            .get_value_exact(reset)
            .unwrap(),
        0.075
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: origin,
    };
    let report = roll(&mut ctx, "4D");
    assert!(
        report.failed_instruments.is_empty(),
        "{:?}",
        report.failed_instruments
    );
    let series = ctx
        .market
        .get_series("FIXING:USD-SOFR-3M")
        .expect("crossed fixing");
    let fixing = series.get_value_exact(reset).expect("reset observation");
    let model = series.model_fixing(reset).expect("hypothetical reset");
    assert_eq!(model.as_of(), origin);
    assert_eq!(model.source(), "USD-SOFR-3M");
    assert!(
        (fixing - expected_index).abs() < 1e-12,
        "raw index must exclude the 150bp coupon spread: {fixing} vs {expected_index}"
    );
    roll(&mut ctx, "1D");
    assert_eq!(
        ctx.market
            .get_series("FIXING:USD-SOFR-3M")
            .expect("retained series")
            .get_value_exact(reset)
            .expect("retained fixing"),
        fixing
    );
}

fn market_roll(period: &str, mode: TimeRollMode) -> ScenarioSpec {
    ScenarioSpec {
        id: "dated-market".into(),
        operations: vec![OperationSpec::time_roll_forward(
            period,
            false,
            mode,
            finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Preserve,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        )],
        ..Default::default()
    }
}

fn project_resets(date: &str) -> ScenarioSpec {
    let mut roll = market_roll(date, TimeRollMode::ExactDate);
    let OperationSpec::TimeRollForward { policy, .. } = &mut roll.operations[0] else {
        unreachable!()
    };
    policy.fixings = finstack_quant_scenarios::RollFixings::Project;
    roll
}

fn sofr_market(origin: Date) -> MarketContext {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", origin, 0.03, DayCount::Act360).unwrap())
        .unwrap()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![],
                Some(Currency::USD),
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
}

#[test]
fn time_roll_distinguishes_overnight_projection_date_from_preserved_cutoff() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
    let thursday = date!(2025 - 01 - 02);
    let friday = date!(2025 - 01 - 03);
    let mut swap = InterestRateSwap::example().unwrap();
    swap.float_leg.start = friday;
    swap.float_leg.end = date!(2025 - 07 - 03);
    swap.fixed_leg.start = friday;
    swap.fixed_leg.end = date!(2025 - 07 - 03);
    swap.float_leg.index_id = "USD-SOFR".into();
    swap.float_leg.forward_curve_id = "USD-SOFR".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let mut market = sofr_market(thursday)
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(thursday)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .unwrap();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(swap)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: thursday,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
    };
    let engine = ScenarioEngine::default();
    engine
        .apply(
            &market_roll("2025-01-03", TimeRollMode::ExactDate),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(ctx.market.get_information_date(friday), thursday);
    engine
        .apply(&project_resets("2025-01-07"), &mut ctx)
        .unwrap();
    let series = ctx.market.get_series("FIXING:USD-SOFR").unwrap();
    let row = series.model_fixing(friday).unwrap();
    assert_eq!(row.as_of(), friday);
    assert_eq!(row.source(), "USD-SOFR");
    // Friday to Monday is three ACT/360 days. Decimal expm1(0.03 / 120) × 120.
    assert!((row.value() - 0.030003750312519534).abs() < 1e-12);
    assert!(series.model_fixing(date!(2025 - 01 - 06)).is_none());
}

#[test]
fn time_roll_requires_explicit_calendar_and_respects_exact_dates() {
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 07 - 03),
        instruments: None,
        calendar: None,
        model: None,
    };
    let engine = ScenarioEngine::default();
    for invalid in [
        market_roll("1D", TimeRollMode::Following),
        market_roll("2025-07-02", TimeRollMode::ExactDate),
        market_roll("2025-02-29", TimeRollMode::ExactDate),
        market_roll("0D", TimeRollMode::CalendarDays),
        market_roll(" 1D", TimeRollMode::CalendarDays),
    ] {
        assert!(engine.apply(&invalid, &mut ctx).is_err());
        assert_eq!(ctx.as_of, date!(2025 - 07 - 03));
    }
    let same = engine
        .apply(
            &market_roll("2025-07-03", TimeRollMode::ExactDate),
            &mut ctx,
        )
        .unwrap();
    let roll = same.time_roll.unwrap();
    assert_eq!(roll.days, 0);
    assert_eq!(
        roll.coverage.status,
        finstack_quant_scenarios::CarryStatus::Identity
    );
    assert!(roll.hazard_replays.is_empty());
    ctx.calendar = Some(finstack_quant_core::dates::calendar_by_id_strict("nyse").unwrap());
    // July 4 was a Friday NYSE holiday. Following reaches Monday after the weekend.
    let roll = engine
        .apply(&market_roll("1D", TimeRollMode::Following), &mut ctx)
        .unwrap()
        .time_roll
        .unwrap();
    assert_eq!(roll.new_date, date!(2025 - 07 - 07));
    assert_eq!(roll.calendar_id.as_deref(), Some("nyse"));
    assert_eq!(roll.days, 4);
    // An absolute date stays on Saturday even with the holiday calendar in scope.
    let roll = engine
        .apply(
            &market_roll("2025-07-12", TimeRollMode::ExactDate),
            &mut ctx,
        )
        .unwrap()
        .time_roll
        .unwrap();
    assert_eq!(roll.new_date, date!(2025 - 07 - 12));
    assert!(roll.calendar_id.is_none());
    assert_eq!(roll.days, 5);
}

#[test]
fn time_roll_adjusts_once_at_a_month_boundary_and_rechecks_direction() {
    use TimeRollMode::{Following, ModifiedFollowing, ModifiedPreceding, Preceding};
    let engine = ScenarioEngine::default();
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("nyse").unwrap();
    let august = date!(2025 - 08 - 29);
    let october = date!(2025 - 10 - 31);
    // August 30 and November 1 are Saturdays. The NYSE was also closed
    // for Labor Day on Monday, September 1.
    for (opening, mode, target, days) in [
        (august, Following, date!(2025 - 09 - 02), 4),
        (august, ModifiedFollowing, august, 0),
        (october, Preceding, october, 0),
        (october, ModifiedPreceding, date!(2025 - 11 - 03), 3),
    ] {
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            as_of: opening,
            instruments: None,
            calendar: Some(calendar),
            model: None,
        };
        let row = engine
            .apply(&market_roll("1D", mode), &mut ctx)
            .unwrap()
            .time_roll
            .unwrap();
        assert_eq!(ctx.as_of, target);
        assert_eq!(row.new_date, target);
        assert_eq!(row.days, days);
    }
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 08 - 30),
        instruments: None,
        calendar: Some(calendar),
        model: None,
    };
    // Adjusting August 31 back to August 29 would reverse time.
    let error = engine
        .apply(&market_roll("1D", ModifiedFollowing), &mut ctx)
        .unwrap_err();
    assert!(error.to_string().contains("backward"));
    assert_eq!(ctx.as_of, date!(2025 - 08 - 30));
}

#[test]
fn time_roll_freezes_fx_and_preserves_original_hazard_tail_after_underflow() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxQuery, SimpleFxProvider};
    use std::sync::Arc;
    let source = Arc::new(SimpleFxProvider::new());
    source
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.125)])
        .unwrap();
    let hazard = HazardCurve::builder("H")
        .base_date(date!(2025 - 01 - 01))
        .day_count(DayCount::Act360)
        .recovery_rate(0.4)
        .knots([(0.5, 1000.0)])
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(hazard)
        .unwrap()
        .insert_fx(FxMatrix::new(Arc::<SimpleFxProvider>::clone(&source), None))
        .with_published_fixings(date!(2025 - 01 - 01), vec!["USD-SOFR".into()])
        .unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 01 - 01),
        instruments: None,
        calendar: None,
        model: None,
    };
    ScenarioEngine::default()
        .apply(
            &market_roll("2025-12-27", TimeRollMode::ExactDate),
            &mut ctx,
        )
        .unwrap();
    assert!(
        ctx.market
            .get_fixing_published("USD-SOFR", date!(2025 - 01 - 01))
    );
    assert!(
        !ctx.market
            .get_fixing_published("USD-SOFR", date!(2025 - 12 - 27))
    );
    assert_eq!(
        ctx.market.get_information_date(ctx.as_of),
        date!(2025 - 01 - 01)
    );
    let restored: MarketContext =
        serde_json::from_str(&serde_json::to_string(ctx.market).unwrap()).unwrap();
    assert_eq!(
        restored.get_information_date(date!(2026 - 01 - 01)),
        date!(2025 - 01 - 01)
    );
    source
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
        .unwrap();
    let quote = ctx
        .market
        .fx()
        .unwrap()
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            ctx.as_of,
            FxConversionPolicy::PeriodEnd,
        ))
        .unwrap();
    assert_eq!(quote.rate, 1.125);
    let rolled = ctx.market.get_hazard("H").unwrap();
    assert_eq!(rolled.source_base_date(), date!(2025 - 01 - 01));
    // SCENARIOS-013: Act/360 at days 360 and 396 underflows both absolute
    // survivals. The local 36-day tail gives exp(-100). Allow 3e-13 relative
    // error in the rounded source coordinates amplified by intensity 1000.
    let survival = rolled.sp_on_date(date!(2026 - 02 - 01)).unwrap();
    assert!((survival - 3.720075976020836e-44).abs() < 1e-56);
}

#[test]
fn time_roll_preserves_credit_history_without_election_and_checks_replay_coverage() {
    use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
    use finstack_quant_scenarios::HazardRoll;

    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .unwrap();
    let calibrated = engine::calibrate(&envelope).unwrap();
    let source = MarketContext::try_from(calibrated.result.final_market).unwrap();
    let engine = ScenarioEngine::default();
    let mut market = source.clone();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2026 - 05 - 08),
        instruments: None,
        calendar: None,
        model: None,
    };
    let ordinary = market_roll("2Y", TimeRollMode::CalendarDays);
    let report = engine
        .apply(&ordinary, &mut ctx)
        .unwrap()
        .time_roll
        .unwrap();
    assert!(report.hazard_replays.is_empty());
    let held = ctx.market.get_hazard("ISSUER-A-CDS").unwrap();
    assert_eq!(held.base_date(), date!(2028 - 05 - 08));
    assert_eq!(held.source_base_date(), date!(2026 - 05 - 08));
    assert_eq!(
        held.hazard_calibration()
            .unwrap()
            .spread_risk_inputs()
            .len(),
        5
    );
    // Same issuer and dates as the independent TWO_YEARS CDS controls in
    // par_cds_bump.rs. Conditional 3Y survival rounded to 9 decimals; the
    // 1e-7 budget allows solver and convention differences within the
    // independent chained USD-SOFR-OIS and ISDA CDS control budget.
    let survival = held.sp_on_date(date!(2029 - 06 - 20)).unwrap();
    assert!((survival - 0.976149793).abs() < 1e-7);

    let replay = HazardRoll {
        hazard_id: "ISSUER-A-CDS".into(),
        discount_curve_id: "USD-OIS".into(),
        end_date: date!(2036 - 06 - 30),
        max_abs_error: 1e-8,
        max_days: 4500,
    };
    let mut market = source;
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2026 - 05 - 08),
        instruments: None,
        calendar: None,
        model: None,
    };
    let elected = |hazard_rolls| {
        let mut spec = ordinary.clone();
        let OperationSpec::TimeRollForward { policy, .. } = &mut spec.operations[0] else {
            unreachable!()
        };
        policy.hazard_rolls = hazard_rolls;
        spec
    };
    let mapped = elected(vec![replay.clone()])
        .retarget(&indexmap::IndexMap::from([
            ("ISSUER-A-CDS".into(), "NEW-ISSUER".into()),
            ("USD-OIS".into(), "USD-DISCOUNT".into()),
        ]))
        .unwrap();
    let OperationSpec::TimeRollForward { policy, .. } = &mapped.operations[0] else {
        unreachable!()
    };
    assert_eq!(policy.hazard_rolls[0].hazard_id.as_str(), "NEW-ISSUER");
    assert_eq!(
        policy.hazard_rolls[0].discount_curve_id.as_str(),
        "USD-DISCOUNT"
    );
    for invalid in [
        vec![replay.clone(), replay.clone()],
        vec![HazardRoll {
            end_date: date!(2036 - 06 - 19),
            ..replay.clone()
        }],
        vec![HazardRoll {
            max_days: 1,
            ..replay.clone()
        }],
        vec![HazardRoll {
            discount_curve_id: "MISSING".into(),
            ..replay.clone()
        }],
    ] {
        assert!(engine.apply(&elected(invalid), &mut ctx).is_err());
        assert_eq!(ctx.as_of, date!(2026 - 05 - 08));
        assert_eq!(
            ctx.market.get_hazard("ISSUER-A-CDS").unwrap().base_date(),
            date!(2026 - 05 - 08)
        );
    }
    let report = engine
        .apply(&elected(vec![replay]), &mut ctx)
        .unwrap()
        .time_roll
        .unwrap();
    assert_eq!(report.hazard_replays.len(), 1);
    assert_eq!(report.hazard_replays[0].expired_indices, [0]);
    assert_eq!(report.hazard_replays[0].live_count, 4);
    let origin = report.hazard_replays[0]
        .source
        .hazard_calibration()
        .unwrap();
    let derived = report.hazard_replays[0]
        .replayed
        .hazard_calibration()
        .unwrap();
    assert_eq!(
        origin.spread_risk_inputs()[0].quote["id"],
        "ISSUER-A-CDS-1Y"
    );
    assert_eq!(
        origin.spread_risk_inputs()[1].quote["id"],
        "ISSUER-A-CDS-3Y"
    );
    assert_eq!(
        derived.spread_risk_inputs()[0].quote["id"],
        "ISSUER-A-CDS-3Y"
    );
    assert_eq!(
        derived.spread_risk_inputs()[0].pillar_date,
        date!(2029 - 06 - 20)
    );
    assert!(report.hazard_replays[0].max_abs_error <= 1e-8);
}

fn dated_surface(
    clock: finstack_quant_core::dates::VolatilityClock,
) -> finstack_quant_core::market_data::surfaces::VolSurface {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    VolSurface::builder("EQUITY-VOL")
        .expiry_clock(clock)
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20])
        .row(&[0.25, 0.25, 0.25])
        .build()
        .unwrap()
}

#[test]
fn time_roll_uses_elected_clock_for_carry_and_subsequent_strict_pricing() {
    use finstack_quant_attribution::price_horizon_endpoint;
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_scenarios::RollVolatility;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    let start = date!(2025 - 01 - 01);
    let end = date!(2026 - 01 - 01);
    let mut option = EquityOption::example().unwrap();
    option.strike = 100.0;
    option.expiry = date!(2027 - 01 - 01);
    option.div_yield_id = None;
    let clock =
        VolatilityClock::new(start, DayCount::Act365F, DayCountContextState::default()).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0), (2.0, 1.0), (5.0, 1.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let source = MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert_surface(dated_surface(clock))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).unwrap()),
        );
    // SCENARIOS-013 independent Black-Scholes marks, USD. Zero rates, no
    // dividends, quantity 100, S=K=100. At 2y use 25%. At 1y use 25% under
    // the product's held-quote rule or 20% on the constant-tenor grid.
    // 1e-8 USD covers normal CDF evaluation and decimal Money conversion.
    for (volatility, anchor, closing) in [
        (RollVolatility::Preserve, start, 994.7644966022577),
        (RollVolatility::ConstantTenor, end, 796.5567455405798),
    ] {
        let mut scenario = market_roll("2026-01-01", TimeRollMode::ExactDate);
        let OperationSpec::TimeRollForward { policy, .. } = &mut scenario.operations[0] else {
            unreachable!()
        };
        policy.volatility = volatility;
        policy.carry = true;
        let mut market = source.clone();
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(option.clone())];
        let mut ctx = ExecutionContext {
            market: &mut market,
            as_of: start,
            instruments: Some(&mut instruments),
            calendar: None,
            model: None,
        };
        let report = ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .unwrap()
            .time_roll
            .unwrap();
        assert_eq!(ctx.as_of, end);
        assert!(
            report.failed_instruments.is_empty(),
            "{:?}",
            report.failed_instruments
        );
        let row = &report.coverage.rows[0];
        assert!((row.opening.unwrap().amount() - 1403.162048013338).abs() < 1e-8);
        assert!((row.closing.unwrap().amount() - closing).abs() < 1e-8);
        let surface = ctx.market.get_surface("EQUITY-VOL").unwrap();
        assert_eq!(surface.expiry_clock().unwrap().get_reference_date(), anchor);
        assert_eq!(surface.vols(), &[0.20, 0.20, 0.20, 0.25, 0.25, 0.25]);
        let direct = price_horizon_endpoint(
            &option,
            ctx.market,
            ctx.as_of,
            &[],
            PricingOptions::default(),
        )
        .map(|result| result.value);
        match volatility {
            RollVolatility::Preserve => assert!(
                direct
                    .unwrap_err()
                    .to_string()
                    .contains("expiry_clock is anchored on 2025-01-01, expected 2026-01-01")
            ),
            RollVolatility::ConstantTenor => {
                assert!((direct.unwrap().amount() - 796.5567455405798).abs() < 1e-8)
            }
        }
    }
}

#[test]
fn time_roll_rejects_invalid_constant_tenor_clock_before_date_or_market_commit() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    let start = date!(2026 - 05 - 01);
    let period = (date!(2026 - 04 - 15), date!(2026 - 05 - 15));
    let context = DayCountContextState::new(None, None, None, Some(period), None).unwrap();
    let clock = VolatilityClock::new(start, DayCount::Act365L, context).unwrap();
    let mut market = MarketContext::new().insert_surface(dated_surface(clock.clone()));
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: start,
        instruments: None,
        calendar: None,
        model: None,
    };
    let mut scenario = market_roll("2026-06-01", TimeRollMode::ExactDate);
    let OperationSpec::TimeRollForward { policy, .. } = &mut scenario.operations[0] else {
        unreachable!()
    };
    policy.volatility = finstack_quant_scenarios::RollVolatility::ConstantTenor;
    // ACT/365L requires a coupon period containing the new reference date.
    assert!(
        ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .is_err()
    );
    assert_eq!(ctx.as_of, start);
    assert_eq!(
        ctx.market.get_surface("EQUITY-VOL").unwrap().expiry_clock(),
        Some(&clock)
    );
}
