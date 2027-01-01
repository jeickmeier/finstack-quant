//! Historical VaR and expected shortfall through the metrics framework.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::metrics::risk::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, UnshiftedHazardPolicy,
    VarConfig, VarMethod, apply_market_scenario,
};
use finstack_quant_valuations::pricer::STANDARD;
use std::sync::Arc;
use time::Duration;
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

fn equity_loss_history(as_of: Date) -> MarketHistory {
    // 30 scenarios: [-20%, -10%, and 28 unchanged 0% days] on 10 shares at $100 ($1000 notional).
    // P&Ls: -200, -100, and 28 zeros.
    // At 95% confidence (p = 0.05, m = 30 * 0.05 = 1.5):
    //   R-7 rank = 29 * 0.05 = 1.45 -> VaR = -100 + 0.45 * (0 - (-100)) = -55.0
    //   Empirical fractional ES = (-200 + 0.5 * (-100)) / 1.5 = -500 / 3
    let mut scenarios = Vec::with_capacity(30);
    for i in 0..28_i64 {
        scenarios.push(
            MarketScenario::new(
                as_of - Duration::days(30 - i),
                vec![RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "EQ-SPOT".to_string(),
                    },
                    shift: 0.0,
                }],
            )
            .with_id(format!("s-{i:02}")),
        );
    }
    scenarios.push(
        MarketScenario::new(
            as_of - Duration::days(2),
            vec![RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "EQ-SPOT".to_string(),
                },
                shift: -0.10,
            }],
        )
        .with_id("s-28"),
    );
    scenarios.push(
        MarketScenario::new(
            as_of - Duration::days(1),
            vec![RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "EQ-SPOT".to_string(),
                },
                shift: -0.20,
            }],
        )
        .with_id("s-29"),
    );
    MarketHistory::new(as_of, scenarios)
}

#[test]
fn hvar_requires_explicit_var_config() -> Result<()> {
    let as_of = sample_as_of();
    let bond = {
        let __issue = as_of;
        let __maturity = as_of + Duration::days(365 * 5);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05)?;
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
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
            .id("NO-CFG".into())
            .notional(Money::new(100_000.0, Currency::USD)?)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
    }?;
    let market = usd_ois_market(as_of)?;
    let history = Arc::new(MarketHistory::new(
        as_of,
        vec![usd_ois_rate_scenario(as_of - Duration::days(1), 0.001)],
    ));
    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::HVar],
            PricingOptions::default()
                .with_metric_registry(STANDARD.shared_metrics())
                .with_market_history(history),
        )
        .expect_err("missing var_config must fail under Decision #6");
    assert!(
        err.to_string().contains("VarConfig"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn hvar_and_es_match_independent_reference_without_leaking_unrequested_metrics() -> Result<()> {
    let as_of = sample_as_of();
    let mut equity = Equity::new("EQ", "EQ", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(10.0)
        .with_spot_id("EQ-SPOT");
    equity.metric_pricing_overrides.var_config =
        Some(VarConfig::new(0.95, VarMethod::FullRevaluation));
    let market = usd_ois_market(as_of)?.insert_price(
        "EQ-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let history = Arc::new(equity_loss_history(as_of));

    // Request HVar alone: must NOT leak expected_shortfall or hvar_num_scenarios.
    let only_var = equity.price_with_metrics(
        &market,
        as_of,
        &[MetricId::HVar],
        PricingOptions::default()
            .with_metric_registry(STANDARD.shared_metrics())
            .with_market_history(Arc::clone(&history)),
    )?;
    assert!((only_var.get_measures()["hvar"] - (-55.0)).abs() < 1e-12);
    assert!(!only_var.get_measures().contains_key("expected_shortfall"));
    assert!(!only_var.get_measures().contains_key("hvar_num_scenarios"));

    // Request ES alone: must NOT leak hvar or hvar_num_scenarios.
    let only_es = equity.price_with_metrics(
        &market,
        as_of,
        &[MetricId::ExpectedShortfall],
        PricingOptions::default()
            .with_metric_registry(STANDARD.shared_metrics())
            .with_market_history(Arc::clone(&history)),
    )?;
    assert!((only_es.get_measures()["expected_shortfall"] - (-500.0 / 3.0)).abs() < 1e-12);
    assert!(!only_es.get_measures().contains_key("hvar"));
    assert!(!only_es.get_measures().contains_key("hvar_num_scenarios"));

    // Request both in either order: exact independent values, no leaked diagnostic metric.
    for metrics in [
        [MetricId::HVar, MetricId::ExpectedShortfall],
        [MetricId::ExpectedShortfall, MetricId::HVar],
    ] {
        let result = equity.price_with_metrics(
            &market,
            as_of,
            &metrics,
            PricingOptions::default()
                .with_metric_registry(STANDARD.shared_metrics())
                .with_market_history(Arc::clone(&history)),
        )?;
        assert!((result.get_measures()["hvar"] - (-55.0)).abs() < 1e-12);
        assert!((result.get_measures()["expected_shortfall"] - (-500.0 / 3.0)).abs() < 1e-12);
        assert!(!result.get_measures().contains_key("hvar_num_scenarios"));
    }
    Ok(())
}

#[test]
fn request_config_confidence_applies_to_both_metrics_in_either_order() -> Result<()> {
    // 4 scenarios on 10 shares at $100: losses [-400, -300, -200, -100].
    // At 75% confidence (p = 0.25, m = 1.0):
    //   R-7 rank = 3 * 0.25 = 0.75 -> VaR = -400 + 0.75 * 100 = -325.0
    //   Empirical ES = -400.0
    let as_of = sample_as_of();
    let mut equity = Equity::new("EQ-75", "EQ-75", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(10.0)
        .with_spot_id("EQ-SPOT");
    equity.metric_pricing_overrides.var_config =
        Some(VarConfig::new(0.75, VarMethod::FullRevaluation));
    let market = usd_ois_market(as_of)?.insert_price(
        "EQ-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let scenarios = [-0.10, -0.40, -0.20, -0.30]
        .into_iter()
        .enumerate()
        .map(|(i, shift)| {
            MarketScenario::new(
                as_of - Duration::days(4 - i as i64),
                vec![RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "EQ-SPOT".to_string(),
                    },
                    shift,
                }],
            )
        })
        .collect();
    let history = Arc::new(MarketHistory::new(as_of, scenarios));
    for metrics in [
        [MetricId::HVar, MetricId::ExpectedShortfall],
        [MetricId::ExpectedShortfall, MetricId::HVar],
    ] {
        let result = equity.price_with_metrics(
            &market,
            as_of,
            &metrics,
            PricingOptions::default()
                .with_metric_registry(STANDARD.shared_metrics())
                .with_market_history(Arc::clone(&history)),
        )?;
        assert!((result.get_measures()["hvar"] - (-325.0)).abs() < 1e-12);
        assert!((result.get_measures()["expected_shortfall"] - (-400.0)).abs() < 1e-12);
    }
    Ok(())
}

#[test]
fn historical_discount_shock_requires_a_policy_for_unchanged_credit_quotes() -> Result<()> {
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
