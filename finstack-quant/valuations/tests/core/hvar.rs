//! Historical VaR and expected shortfall through the metrics framework.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::metrics::risk::var_calculator::calculate_var_with_dispatch;
use finstack_quant_valuations::metrics::risk::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, VarConfig,
    apply_market_scenario,
};
use finstack_quant_valuations::pricer::{PricingDispatch, STANDARD};
use std::sync::Arc;
use time::macros::date;

fn sample_as_of() -> Date {
    date!(2024 - 01 - 01)
}

fn usd_ois_curve(as_of: Date) -> Result<DiscountCurve> {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(vec![(0.0, 1.0), (5.0, 0.85), (10.0, 0.70)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
}

fn usd_ois_market(as_of: Date) -> Result<MarketContext> {
    Ok(MarketContext::new()
        .insert(usd_ois_curve(as_of)?)
        .expect("insert market curve"))
}

/// Fixed-rate USD bond used by the VaR tests.
fn standard_bond(id: &str, as_of: Date, maturity: Date) -> Bond {
    Bond::fixed(
        id,
        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("standard_bond should build successfully")
}

/// Single-factor USD-OIS rate scenario.
fn usd_ois_rate_scenario(date: Date, shift: f64) -> MarketScenario {
    MarketScenario::new(
        date,
        vec![RiskFactorShift {
            factor: RiskFactorType::DiscountRate {
                curve_id: CurveId::from("USD-OIS"),
                tenor_years: 5.0,
                grid_years: finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
            },
            shift,
        }],
    )
}

/// Market history from `(date, shift)` pairs on the USD-OIS 5y node.
fn history_from_rate_shifts(as_of: Date, shifts: &[(Date, f64)]) -> MarketHistory {
    let scenarios = shifts
        .iter()
        .map(|(date, shift)| usd_ois_rate_scenario(*date, *shift))
        .collect();
    MarketHistory::new(as_of, shifts.len() as u32, scenarios)
}

// Reference data for the same five-year issue and USD-OIS discount
// factors as var_calculator.rs. Offline USD cash-flow revaluation on the
// 5y node gives the sorted loss tail. VaR is the type-7 quantile and ES
// the mean of that interpolated tail. Both are negative for losses.
#[test]
fn test_hvar_via_metrics_framework() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("TEST-BOND", as_of, date!(2029 - 01 - 01));
    let shifts = [
        (date!(2023 - 12 - 31), -0.0003),
        (date!(2023 - 12 - 30), 0.0008),
        (date!(2023 - 12 - 29), -0.0009),
        (date!(2023 - 12 - 28), 0.0016),
        (date!(2023 - 12 - 27), -0.0015),
        (date!(2023 - 12 - 26), 0.0024),
        (date!(2023 - 12 - 25), -0.0021),
        (date!(2023 - 12 - 24), 0.0032),
        (date!(2023 - 12 - 23), -0.0027),
        (date!(2023 - 12 - 22), 0.0040),
        (date!(2023 - 12 - 21), -0.0033),
        (date!(2023 - 12 - 20), 0.0048),
        (date!(2023 - 12 - 19), -0.0039),
        (date!(2023 - 12 - 18), 0.0056),
        (date!(2023 - 12 - 17), -0.0045),
        (date!(2023 - 12 - 16), 0.0064),
        (date!(2023 - 12 - 15), -0.0051),
        (date!(2023 - 12 - 14), 0.0072),
        (date!(2023 - 12 - 13), -0.0057),
        (date!(2023 - 12 - 12), 0.0080),
        (date!(2023 - 12 - 11), -0.0063),
        (date!(2023 - 12 - 10), 0.0088),
        (date!(2023 - 12 - 09), -0.0069),
        (date!(2023 - 12 - 08), 0.0096),
        (date!(2023 - 12 - 07), -0.0075),
    ];
    let history = Arc::new(history_from_rate_shifts(as_of, &shifts));
    let market = usd_ois_market(as_of)?;
    let direct = calculate_var_with_dispatch(
        &[&bond],
        &market,
        &history,
        as_of,
        &VarConfig::var_95(),
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    // The 5% tail spans two complete observations and part of a third.
    assert!((direct.var - (-3791.2657132431)).abs() < 1e-10);
    assert!((direct.expected_shortfall - (-3997.14017484725)).abs() < 1e-10);
    assert_eq!(direct.num_scenarios, 25);
    for metrics in [
        [MetricId::HVar, MetricId::ExpectedShortfall],
        [MetricId::ExpectedShortfall, MetricId::HVar],
    ] {
        let result = bond.price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_metric_registry(STANDARD.shared_metrics())
                .with_market_history(Arc::clone(&history)),
        )?;
        assert!((result.measures["hvar"] - (-3791.2657132431)).abs() < 1e-10);
        assert!((result.measures["expected_shortfall"] - (-3997.14017484725)).abs() < 1e-10);
        assert_eq!(result.measures["hvar_num_scenarios"], 25.0);
    }
    Ok(())
}

#[test]
fn request_config_applies_to_both_historical_risk_metrics_in_either_order() -> Result<()> {
    let as_of = sample_as_of();
    let mut bond = standard_bond("RISK-CONFIG", as_of, date!(2029 - 01 - 01));
    let config = VarConfig::var_99();
    bond.metric_pricing_overrides.var_config = Some(config.clone());
    let shifts = [
        (date!(2023 - 12 - 31), 0.0001),
        (date!(2023 - 12 - 30), 0.0002),
        (date!(2023 - 12 - 29), 0.0003),
        (date!(2023 - 12 - 28), 0.0004),
        (date!(2023 - 12 - 27), 0.0005),
        (date!(2023 - 12 - 26), 0.0006),
        (date!(2023 - 12 - 25), 0.0007),
        (date!(2023 - 12 - 24), 0.0008),
        (date!(2023 - 12 - 23), 0.0009),
        (date!(2023 - 12 - 22), 0.0010),
        (date!(2023 - 12 - 21), 0.0011),
        (date!(2023 - 12 - 20), 0.0012),
        (date!(2023 - 12 - 19), 0.0013),
        (date!(2023 - 12 - 18), 0.0014),
        (date!(2023 - 12 - 17), 0.0015),
        (date!(2023 - 12 - 16), 0.0016),
        (date!(2023 - 12 - 15), 0.0017),
        (date!(2023 - 12 - 14), 0.0018),
        (date!(2023 - 12 - 13), 0.0019),
        (date!(2023 - 12 - 12), 0.0020),
        (date!(2023 - 12 - 11), 0.0021),
        (date!(2023 - 12 - 10), 0.0022),
        (date!(2023 - 12 - 09), 0.0023),
        (date!(2023 - 12 - 08), 0.0024),
        (date!(2023 - 12 - 07), 0.0025),
        (date!(2023 - 12 - 06), 0.0026),
        (date!(2023 - 12 - 05), 0.0027),
        (date!(2023 - 12 - 04), 0.0028),
        (date!(2023 - 12 - 03), 0.0029),
        (date!(2023 - 12 - 02), 0.0030),
        (date!(2023 - 12 - 01), 0.0031),
        (date!(2023 - 11 - 30), 0.0032),
        (date!(2023 - 11 - 29), 0.0033),
        (date!(2023 - 11 - 28), 0.0034),
        (date!(2023 - 11 - 27), 0.0035),
        (date!(2023 - 11 - 26), 0.0036),
        (date!(2023 - 11 - 25), 0.0037),
        (date!(2023 - 11 - 24), 0.0038),
        (date!(2023 - 11 - 23), 0.0039),
        (date!(2023 - 11 - 22), 0.0040),
        (date!(2023 - 11 - 21), 0.0041),
        (date!(2023 - 11 - 20), 0.0042),
        (date!(2023 - 11 - 19), 0.0043),
        (date!(2023 - 11 - 18), 0.0044),
        (date!(2023 - 11 - 17), 0.0045),
        (date!(2023 - 11 - 16), 0.0046),
        (date!(2023 - 11 - 15), 0.0047),
        (date!(2023 - 11 - 14), 0.0048),
        (date!(2023 - 11 - 13), 0.0049),
        (date!(2023 - 11 - 12), 0.0050),
        (date!(2023 - 11 - 11), 0.0051),
        (date!(2023 - 11 - 10), 0.0052),
        (date!(2023 - 11 - 09), 0.0053),
        (date!(2023 - 11 - 08), 0.0054),
        (date!(2023 - 11 - 07), 0.0055),
        (date!(2023 - 11 - 06), 0.0056),
        (date!(2023 - 11 - 05), 0.0057),
        (date!(2023 - 11 - 04), 0.0058),
        (date!(2023 - 11 - 03), 0.0059),
        (date!(2023 - 11 - 02), 0.0060),
        (date!(2023 - 11 - 01), 0.0061),
        (date!(2023 - 10 - 31), 0.0062),
        (date!(2023 - 10 - 30), 0.0063),
        (date!(2023 - 10 - 29), 0.0064),
        (date!(2023 - 10 - 28), 0.0065),
        (date!(2023 - 10 - 27), 0.0066),
        (date!(2023 - 10 - 26), 0.0067),
        (date!(2023 - 10 - 25), 0.0068),
        (date!(2023 - 10 - 24), 0.0069),
        (date!(2023 - 10 - 23), 0.0070),
        (date!(2023 - 10 - 22), 0.0071),
        (date!(2023 - 10 - 21), 0.0072),
        (date!(2023 - 10 - 20), 0.0073),
        (date!(2023 - 10 - 19), 0.0074),
        (date!(2023 - 10 - 18), 0.0075),
        (date!(2023 - 10 - 17), 0.0076),
        (date!(2023 - 10 - 16), 0.0077),
        (date!(2023 - 10 - 15), 0.0078),
        (date!(2023 - 10 - 14), 0.0079),
        (date!(2023 - 10 - 13), 0.0080),
        (date!(2023 - 10 - 12), 0.0081),
        (date!(2023 - 10 - 11), 0.0082),
        (date!(2023 - 10 - 10), 0.0083),
        (date!(2023 - 10 - 09), 0.0084),
        (date!(2023 - 10 - 08), 0.0085),
        (date!(2023 - 10 - 07), 0.0086),
        (date!(2023 - 10 - 06), 0.0087),
        (date!(2023 - 10 - 05), 0.0088),
        (date!(2023 - 10 - 04), 0.0089),
        (date!(2023 - 10 - 03), 0.0090),
        (date!(2023 - 10 - 02), 0.0091),
        (date!(2023 - 10 - 01), 0.0092),
        (date!(2023 - 09 - 30), 0.0093),
        (date!(2023 - 09 - 29), 0.0094),
        (date!(2023 - 09 - 28), 0.0095),
        (date!(2023 - 09 - 27), 0.0096),
        (date!(2023 - 09 - 26), 0.0097),
        (date!(2023 - 09 - 25), 0.0098),
        (date!(2023 - 09 - 24), 0.0099),
        (date!(2023 - 09 - 23), 0.0100),
        (date!(2023 - 09 - 22), 0.0101),
    ];
    let history = Arc::new(history_from_rate_shifts(as_of, &shifts));
    let market = usd_ois_market(as_of)?;
    for (request, expected_var, expected_es) in [
        (&config, -4373.64128987234, -4394.97152179736),
        (&VarConfig::var_95(), -4202.78974048867, -4309.58769629110),
    ] {
        let direct = calculate_var_with_dispatch(
            &[&bond],
            &market,
            &history,
            as_of,
            request,
            PricingDispatch::InstrumentDefault,
            None,
        )?;
        assert!((direct.var - expected_var).abs() < 1e-10);
        assert!((direct.expected_shortfall - expected_es).abs() < 1e-10);
        assert_eq!(direct.num_scenarios, 101);
    }
    for metrics in [
        [MetricId::HVar, MetricId::ExpectedShortfall],
        [MetricId::ExpectedShortfall, MetricId::HVar],
    ] {
        let result = bond.price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_metric_registry(STANDARD.shared_metrics())
                .with_market_history(Arc::clone(&history)),
        )?;
        assert!((result.measures["hvar"] - (-4373.64128987234)).abs() < 1e-10);
        assert!((result.measures["expected_shortfall"] - (-4394.97152179736)).abs() < 1e-10);
        assert_eq!(result.measures["hvar_num_scenarios"], 101.0);
    }
    Ok(())
}

#[test]
fn historical_discount_shock_requires_a_policy_for_unchanged_credit_quotes() -> Result<()> {
    use finstack_quant_valuations::metrics::risk::UnshiftedHazardPolicy;
    let as_of = sample_as_of();
    let market = usd_ois_market(as_of)?;
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &market, as_of, "CREDIT", "ENTITY", "USD-OIS",
    )?;
    let market = market.insert(hazard)?;
    let options = finstack_quant_calibration::recalibration::pricing_options();
    let provider = options.recalibration_provider.as_deref();
    let mut scenario = usd_ois_rate_scenario(as_of, 0.01);

    let error =
        apply_market_scenario(&scenario, &market, provider).expect_err("missing replay policy");
    assert!(error.to_string().contains("explicit hazard replay policy"));
    scenario
        .unshifted_hazard_policies
        .insert("CREDIT".into(), UnshiftedHazardPolicy::FrozenIntensity);
    let frozen = apply_market_scenario(&scenario, &market, provider)?;
    assert_eq!(
        frozen.get_hazard("CREDIT")?.hazard_rates(),
        market.get_hazard("CREDIT")?.hazard_rates()
    );
    scenario
        .unshifted_hazard_policies
        .insert("CREDIT".into(), UnshiftedHazardPolicy::RefitOriginalQuotes);
    let refit = apply_market_scenario(&scenario, &market, provider)?;
    assert_ne!(
        refit.get_hazard("CREDIT")?.hazard_rates(),
        market.get_hazard("CREDIT")?.hazard_rates()
    );
    Ok(())
}
