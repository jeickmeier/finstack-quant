//! Independent spread-unit and crossed-reset contracts for historical scenarios.

use finstack_quant_core::{
    currency::Currency,
    dates::{DayCount, Tenor},
    market_data::{
        context::MarketContext,
        term_structures::{DiscountCurve, ForwardCurve, HazardCurve},
    },
    money::Money,
};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TimeRollMode,
};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::{
    instruments::Instrument,
    instruments::fixed_income::bond::CashflowSpec,
    metrics::risk::{MarketScenario, RiskFactorShift, RiskFactorType, apply_market_scenario},
};
use time::macros::date;

#[test]
fn production_history_requires_quote_recalibration_for_credit_spreads() {
    let origin = date!(2025 - 01 - 02);
    let market = MarketContext::new()
        .insert(
            HazardCurve::builder("ACME-HZD")
                .base_date(origin)
                .recovery_rate(0.4)
                .knots([(1.0, 0.02), (5.0, 0.02)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        )
        .expect("insert market curve");
    let scenario = MarketScenario::new(
        origin,
        vec![RiskFactorShift {
            factor: RiskFactorType::CreditSpread {
                curve_id: "ACME-HZD".into(),
                tenor_years: 5.0,
            },
            shift: 0.001,
        }],
    );
    let error = apply_market_scenario(&scenario, &market, None)
        .expect_err("par-spread shocks require a provider");
    assert!(
        error.to_string().contains("recalibration provider"),
        "{error}"
    );
    assert_eq!(
        market
            .get_hazard("ACME-HZD")
            .expect("source")
            .hazard_rate(5.0)
            .expect("hazard_rate"),
        0.02
    );
}

#[test]
fn production_history_reuses_the_pricing_boundary_recalibration_provider() {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use finstack_quant_valuations::{
        instruments::PricingOptions,
        metrics::{MetricId, risk::MarketHistory},
    };
    use std::sync::Arc;
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration inputs");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let market =
        MarketContext::try_from(calibrated.result.final_market).expect("calibrated market");
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
    let origin = hazard.base_date();
    let recipe = hazard.hazard_calibration().expect("replay recipe");
    // First IMM quote from example 03, delivered at 20 June 2027.
    let first = &recipe.spread_risk_inputs()[0];
    assert_eq!(first.pillar_date, date!(2027 - 06 - 20));
    assert_eq!(first.quote["spread_bp"].as_f64(), Some(80.));
    let provider = Arc::new(CachedRecalibrationProvider::default());
    let shift = MarketScenario::new(
        origin,
        vec![RiskFactorShift {
            factor: RiskFactorType::CreditSpread {
                curve_id: "ISSUER-A-CDS".into(),
                tenor_years: 1.1333333333333333,
            },
            shift: 0.001,
        }],
    );
    let shocked =
        apply_market_scenario(&shift, &market, Some(provider.as_ref())).expect("credit replay");
    let shifted = shocked.get_hazard("ISSUER-A-CDS").unwrap();
    assert_eq!(
        shifted.hazard_calibration().unwrap().spread_risk_inputs()[0].quote["spread_bp"].as_f64(),
        Some(90.)
    );
    let mut bond = Bond::fixed(
        "HVAR-CREDIT",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("coupon"),
        origin,
        // Keep the bond inside the first shocked CDS pillar: later pillar
        // quotes stay fixed and can offset front-end credit exposure.
        date!(2027 - 05 - 08),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("credit bond");
    bond.credit_curve_id = Some("ISSUER-A-CDS".into());
    let history = MarketHistory::new(origin, 1, vec![shift]);
    let result = bond
        .price_with_metrics(
            &market,
            origin,
            &[MetricId::HVar],
            PricingOptions::default()
                .with_metric_registry(finstack_quant_valuations::pricer::STANDARD.shared_metrics())
                .with_market_history(Arc::new(history))
                .with_recalibration_provider(provider),
        )
        .expect("historical full revaluation");
    // Independent daily midpoint integration with 40% recovery of par,
    // U.S. semiannual coupons, ACT/360 intensity and a 5.1% 1Y OIS quote.
    // Allow USD 15 on USD 1mm for CDS accrual and OIS settlement dates.
    let actual = result.measures["hvar"];
    assert!(
        (actual - (-994.17259)).abs() < 15.,
        "historical credit P&L {actual}"
    );
    // Routing parity, separate from the independent control above: the
    // metric replays the scenario through the same recalibration provider as
    // `apply_market_scenario`, so its one-scenario P&L is the bond's own
    // revaluation on that replayed market.
    let replayed = bond.value(&shocked, origin).expect("shocked PV").amount()
        - bond.value(&market, origin).expect("source PV").amount();
    assert!(
        (actual - replayed).abs() < 1e-6,
        "historical P&L {actual} must equal the replayed market P&L {replayed}"
    );
}

#[test]
fn production_par_cds_spread_shock_rejects_uncalibrated_hazard_curve() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
    let origin = date!(2025 - 01 - 02);
    for recovery in [0.0, 0.4, 0.8] {
        let curve = HazardCurve::builder("ACME-HZD")
            .base_date(origin)
            .day_count(DayCount::Act365F)
            .recovery_rate(recovery)
            .knots([(1.0, 0.02), (5.0, 0.02)])
            .build()
            .expect("hazard");

        // Direct intensity bumps shift hazard intensity directly (+10bp = +0.001)
        // independent of recovery rate, never scaling by 1/(1-R).
        let direct = curve
            .apply_bump(BumpSpec::parallel_bp(10.0))
            .expect("direct intensity bump");
        let direct_rate = direct.hazard_rate(5.0).expect("hazard rate");
        assert!(
            (direct_rate - 0.021).abs() < 1e-12,
            "R={recovery}: direct intensity bump should add 0.001, got {direct_rate}"
        );

        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let spec = ScenarioSpec {
            id: "spread-units".into(),
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "ACME-HZD".into(),
                discount_curve_id: None,
                bp: 10.0,
            }],
            ..Default::default()
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: origin,
        };
        assert!(
            ScenarioEngine::default().apply(&spec, &mut ctx).is_err(),
            "R={recovery}: ParCDS spread shock must fail closed without a calibration recipe"
        );
    }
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
fn production_time_roll_materializes_raw_index_fixings_before_curve_roll() {
    let origin = date!(2025 - 01 - 02);
    let reset = date!(2025 - 01 - 03);
    let mut bond = Bond::floating(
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
