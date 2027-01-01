//! Pricing model selection and diagnostics for bonds with credit risk.

use super::hazard_fixtures::{build_flat_discount, build_flat_hazard, build_test_bond};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingError};
use finstack_quant_valuations_core::results::ValuationDetails;
use finstack_quant_valuations_fixed_income::FIXED_INCOME;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::Month;

#[test]
fn explicit_registry_model_matrix_preserves_rates_and_credit_boundaries() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid exercise date");
    let bullet = build_test_bond(issue, maturity);
    let mut callable = bullet.clone();
    callable.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 90.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });

    // The rates-only tree reads its Hull-White pair from the scoped
    // SwaptionHullWhiteModel block, leaving the joint model's overrides deterministic.
    let discount_only = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert_swaption_hw1f(
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: issue,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                kappa: 0.03,
                sigma: 0.01,
            },
        )
        .expect("scoped hw1f");
    let credit_market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");
    let registry = FIXED_INCOME.pricers();
    let options = finstack_quant_valuations_core::instruments::PricingOptions::default();

    let discounting = registry
        .price_with_metrics(
            &bullet,
            ModelKey::Discounting,
            &discount_only,
            issue,
            &[],
            options.clone(),
        )
        .expect("straight bond must support explicit discounting");
    let hazard = registry
        .price_with_metrics(
            &bullet,
            ModelKey::HazardRate,
            &credit_market,
            issue,
            &[],
            options.clone(),
        )
        .expect("straight bond must support explicit hazard pricing");
    assert!(discounting.value.amount().is_finite());
    assert!(hazard.value.amount().is_finite());

    for model in [ModelKey::Discounting, ModelKey::HazardRate] {
        let err = registry
            .price_with_metrics(
                &callable,
                model,
                &credit_market,
                issue,
                &[],
                options.clone(),
            )
            .expect_err("straight-bond model must reject callable bonds");
        assert!(
            matches!(err, PricingError::InvalidInput { .. }),
            "{model} callable rejection must remain typed, got {err:?}"
        );
    }

    let tree_with_credit_id = registry
        .price_with_metrics(
            &callable,
            ModelKey::Tree,
            &discount_only,
            issue,
            &[],
            options.clone(),
        )
        .expect("rates-only tree must not require an attached credit curve");
    let mut rates_only_callable = callable.clone();
    rates_only_callable.credit_curve_id = None;
    let tree_without_credit_id = registry
        .price_with_metrics(
            &rates_only_callable,
            ModelKey::Tree,
            &discount_only,
            issue,
            &[],
            options.clone(),
        )
        .expect("rates-only tree must price without a credit curve id");
    assert!(
        (tree_with_credit_id.value.amount() - tree_without_credit_id.value.amount()).abs() < 1.0e-9,
        "Tree must remain rates-only when the instrument also names a credit curve"
    );

    let missing_hazard = registry
        .price_with_metrics(
            &callable,
            ModelKey::RatesCredit,
            &discount_only,
            issue,
            &[],
            options,
        )
        .expect_err("joint rates-credit pricing must require its hazard curve");
    assert!(
        matches!(missing_hazard, PricingError::MissingMarketData { .. }),
        "missing joint-model hazard data must remain typed, got {missing_hazard:?}"
    );
}

#[test]
fn explicit_rates_credit_registry_values_calls_puts_and_raw_path() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid exercise date");
    let mut bullet = build_test_bond(issue, maturity);
    bullet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    bullet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    bullet
        .instrument_pricing_overrides
        .model_config
        .hazard_sigma = Some(0.0);
    bullet
        .instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    bullet.instrument_pricing_overrides.model_config.tree_steps = Some(20);

    let mut callable = bullet.clone();
    callable.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 80.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });

    let mut puttable = bullet.clone();
    puttable.call_put = Some(CallPutSchedule {
        calls: Vec::new(),
        puts: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 130.0,
            make_whole: None,
        }],
    });

    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");
    let registry = FIXED_INCOME.pricers();
    let price = |bond: &Bond| {
        registry
            .price_with_metrics(
                bond,
                ModelKey::RatesCredit,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("explicit rates-credit pricing")
            .value
            .amount()
    };

    let bullet_pv = price(&bullet);
    let callable_pv = price(&callable);
    let puttable_pv = price(&puttable);
    assert!(
        callable_pv < bullet_pv,
        "issuer call must lower holder value: callable={callable_pv}, bullet={bullet_pv}"
    );
    assert!(
        puttable_pv > bullet_pv,
        "holder put must raise holder value: puttable={puttable_pv}, bullet={bullet_pv}"
    );

    let default_pv = callable
        .value(&market, issue)
        .expect("default callable valuation")
        .amount();
    assert!(
        (callable_pv - default_pv).abs() < 1e-9,
        "explicit rates-credit and default bond policy must share the option-aware tree"
    );

    let raw_registered = registry
        .price_raw(&callable, ModelKey::RatesCredit, &market, issue)
        .expect("registered raw rates-credit valuation");
    let raw_default = callable
        .value_raw(&market, issue)
        .expect("default raw callable valuation");
    assert!(
        (raw_registered - raw_default).abs() < 1e-9,
        "registered and default raw paths must share the option-aware rates-credit tree"
    );
}

#[test]
fn stochastic_rates_credit_bullet_surfaces_reproducibility_diagnostics() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    let mut bond = build_test_bond(issue, maturity);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(8);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("hazard_bullet".to_string());
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(4);
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");

    let result = FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &bond,
            ModelKey::RatesCredit,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("stochastic rates-credit bullet price");
    assert!(result.value.amount().is_finite());
    assert_eq!(result.get_metric("mc_num_paths"), Some(8.0));
    assert_eq!(result.get_metric("mc_num_simulated_paths"), Some(16.0));
    let Some(ValuationDetails::MonteCarlo(details)) = result.details else {
        panic!("stochastic rates-credit result must include Monte Carlo details");
    };
    assert_eq!(details.model_key, ModelKey::RatesCredit);
    assert_eq!(details.training_paths, 0);
    assert_eq!(details.training_simulated_paths, 0);
    assert_eq!(details.make_whole_training_paths, 0);
    assert_eq!(details.make_whole_training_simulated_paths, 0);
    assert_eq!(details.estimator_paths, 8);
    assert_eq!(details.simulated_paths, 16);
    assert!(details.time_grid.len() >= 366);
    assert_eq!(
        details.sampling,
        finstack_quant_models::monte_carlo::results::Sampling::Antithetic
    );
}

#[test]
fn explicit_hazard_validates_credit_before_quote_short_circuit() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let mut quoted = build_test_bond(issue, maturity);
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_dirty_price_currency = Some(1_000_000.0);
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve");
    let registry = FIXED_INCOME.pricers();

    let missing_curve = registry
        .price_with_metrics(
            &quoted,
            ModelKey::HazardRate,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("quoted hazard bond must still require its market hazard curve");
    assert!(
        matches!(missing_curve, PricingError::MissingMarketData { .. }),
        "missing hazard curve must retain its typed error, got {missing_curve:?}"
    );

    quoted.credit_curve_id = None;
    let missing_id = registry
        .price_with_metrics(
            &quoted,
            ModelKey::HazardRate,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("explicit hazard model must require credit_curve_id");
    assert!(
        matches!(missing_id, PricingError::InvalidInput { .. }),
        "missing credit_curve_id must be invalid input, got {missing_id:?}"
    );
}
