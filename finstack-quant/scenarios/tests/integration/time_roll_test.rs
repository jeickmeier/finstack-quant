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
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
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
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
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
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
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
    // is Saturday 2025-02-01, so BusinessDays (ModifiedFollowing) carries the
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
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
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

    // 2025-01-01 + 1M is Saturday 2025-02-01; BusinessDays carries the target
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
                roll_mode: TimeRollMode::BusinessDays,
            }],
            priority: 0,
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
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let instrument: Arc<dyn Instrument> = Arc::new(deposit);
    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)
        .expect("horizon return");

    let expected = 56.02496502593567;
    let total = result.attribution.total_pnl.amount();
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
