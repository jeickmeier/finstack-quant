//! Historical VaR over credit-spread shifts: hazard curves recalibrate from quotes.

use finstack_quant_calibration::{
    api::{engine, schema::CalibrationEnvelope},
    recalibration::CachedRecalibrationProvider,
};
use finstack_quant_core::{
    currency::Currency,
    market_data::{context::MarketContext, term_structures::HazardCurve},
    money::Money,
};
use finstack_quant_valuations::{
    instruments::{Instrument, PricingOptions},
    metrics::{
        MetricId,
        risk::{
            MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, apply_market_scenario,
        },
    },
};
use std::sync::Arc;
use time::macros::date;

#[test]
fn credit_spread_history_requires_quote_recalibration() {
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
fn credit_spread_history_reuses_the_pricing_boundary_recalibration_provider() {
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
    let cached = apply_market_scenario(&shift, &market, Some(provider.as_ref())).expect("cached");
    let fresh = CachedRecalibrationProvider::default();
    let fresh = apply_market_scenario(&shift, &market, Some(&fresh)).expect("fresh provider");
    // Only the shifted quote moves, whether or not the provider holds the solve.
    for replayed in [&shocked, &cached, &fresh] {
        let hazard = replayed
            .get_hazard("ISSUER-A-CDS")
            .expect("replayed hazard");
        let recipe = hazard.hazard_calibration().expect("replay recipe");
        let quotes: Vec<_> = recipe
            .spread_risk_inputs()
            .iter()
            .map(|input| input.quote["spread_bp"].as_f64().expect("par quote"))
            .collect();
        assert_eq!(quotes, [90., 110., 130., 145., 155.]);
    }
    let mut bond = {
        let __issue = origin;
        // Keep the bond inside the first shocked CDS pillar: later pillar
        // quotes stay fixed and can offset front-end credit exposure.
        let __maturity = date!(2027 - 05 - 08);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
                .id("HVAR-CREDIT".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("credit bond");
    bond.credit_curve_id = Some("ISSUER-A-CDS".into());
    bond.metric_pricing_overrides.var_config =
        Some(finstack_quant_valuations::metrics::risk::VarConfig::new(
            0.95,
            finstack_quant_valuations::metrics::risk::VarMethod::FullRevaluation,
        ));
    let history = MarketHistory::new(origin, vec![shift]);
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
    // Independent chained USD-SOFR-OIS bootstrap + ISDA CDS bootstrap with
    // 40% daily fractional recovery of par on U.S. corporate semiannual cashflows.
    let actual = result.get_measures()["hvar"];
    assert!(
        (actual - (-992.76653735)).abs() < 0.01,
        "historical credit P&L {actual}"
    );
    assert!(
        (bond.value(&market, origin).expect("source PV").amount() - 990_661.478137).abs() < 0.01,
        "source PV mismatch"
    );
    assert!(
        (bond.value(&shocked, origin).expect("shocked PV").amount() - 989_668.711600).abs() < 0.01,
        "shocked PV mismatch"
    );
}
