//! Regression coverage for multi-asset factor model configuration.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{AttributeFilter, DependencyFilter, MappingRule, MatchingConfig};
use finstack_quant_factor::{
    BumpSizeConfig, DependencyType, FactorCovarianceMatrix, FactorDefinition, FactorId,
    FactorModelConfig, FactorModelConfigEnvelope, FactorType, MarketMapping, RiskMeasure,
    UnmatchedPolicy,
};

#[test]
fn factor_model_config_envelope_requires_its_schema_marker() {
    let config = FactorModelConfig {
        factors: Vec::new(),
        covariance: FactorCovarianceMatrix::new(Vec::new(), Vec::new())
            .expect("empty covariance is valid"),
        matching: MatchingConfig::MappingTable(Vec::new()),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    let envelope = FactorModelConfigEnvelope::new(config).expect("valid config");
    let bytes = serde_json::to_vec(&envelope).expect("serialize envelope");
    let loaded: FactorModelConfigEnvelope = serde_json::from_slice(&bytes).expect("valid envelope");
    loaded.config.validate().expect("valid config");
    assert!(loaded.config.factors.is_empty());

    let bare = serde_json::to_value(&loaded.config).expect("serialize bare config");
    assert!(
        serde_json::from_value::<FactorModelConfigEnvelope>(bare).is_err(),
        "the envelope requires its schema marker"
    );

    for schema in [
        "finstack_quant.factor_model_config/0",
        "finstack_quant.factor_model_config/2",
        "finstack_quant.factor_model_config/not-a-version",
    ] {
        let value = serde_json::json!({"schema": schema, "config": loaded.config});
        assert!(
            serde_json::from_value::<FactorModelConfigEnvelope>(value).is_err(),
            "{schema} must fail"
        );
    }
}

#[test]
fn factor_model_config_supports_multi_asset_factor_universe() {
    let factors = vec![
        curve_factor(
            "rates::usd_ois",
            FactorType::Rates,
            "USD-OIS",
            BumpUnits::RateBp,
        ),
        curve_factor(
            "credit::acme_hzd",
            FactorType::Credit,
            "ACME-HZD",
            BumpUnits::RateBp,
        ),
        FactorDefinition {
            id: FactorId::new("equity::aapl"),
            factor_type: FactorType::Equity,
            market_mapping: MarketMapping::EquitySpot {
                tickers: vec!["AAPL".to_string()],
            },
            description: Some("AAPL spot factor".to_string()),
        },
        FactorDefinition {
            id: FactorId::new("fx::eur_usd"),
            factor_type: FactorType::Fx,
            market_mapping: MarketMapping::FxRate {
                pair: (Currency::EUR, Currency::USD),
            },
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("vol::spx"),
            factor_type: FactorType::Volatility,
            market_mapping: MarketMapping::VolShift {
                vol_surface_ids: vec!["SPX-VOL".to_string()],
            },
            description: None,
        },
        curve_factor(
            "commodity::wti",
            FactorType::Commodity,
            "WTI-FWD",
            BumpUnits::Percent,
        ),
        curve_factor(
            "inflation::usd_cpi",
            FactorType::Inflation,
            "USD-CPI",
            BumpUnits::RateBp,
        ),
    ];
    let factor_ids: Vec<FactorId> = factors.iter().map(|factor| factor.id.clone()).collect();
    let covariance = FactorCovarianceMatrix::new(factor_ids.clone(), identity(factor_ids.len()))
        .expect("identity covariance is valid");

    let matching = MatchingConfig::MappingTable(
        factor_ids
            .iter()
            .map(|factor_id| MappingRule {
                dependency_filter: DependencyFilter::default(),
                attribute_filter: AttributeFilter {
                    tags: vec![factor_id.as_str().to_string()],
                    meta: vec![],
                },
                factor_id: factor_id.clone(),
            })
            .collect(),
    );

    let config = FactorModelConfig {
        factors,
        covariance,
        matching,

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(BumpSizeConfig {
            rates_bp: Some(1.0),
            credit_bp: Some(1.0),
            equity_pct: Some(1.0),
            fx_pct: Some(1.0),
            vol_points: Some(1.0),
            overrides: Default::default(),
        }),
        unmatched_policy: Some(UnmatchedPolicy::Strict),
    };

    config
        .validate()
        .expect("all mapping-table factors are declared");
    let round_trip: FactorModelConfig =
        serde_json::from_str(&serde_json::to_string(&config).expect("serialize config"))
            .expect("deserialize config");
    assert_eq!(round_trip.factors.len(), 7);
    assert_eq!(
        round_trip.covariance.factor_ids(),
        config.covariance.factor_ids()
    );
}

#[test]
fn matching_config_validation_rejects_undeclared_non_credit_factor() {
    let factors = vec![curve_factor(
        "rates::usd_ois",
        FactorType::Rates,
        "USD-OIS",
        BumpUnits::RateBp,
    )];
    let covariance = FactorCovarianceMatrix::new(vec![FactorId::new("rates::usd_ois")], vec![1.0])
        .expect("single factor covariance is valid");
    let config = FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Spot),
                curve_type: None,
                id: None,
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("equity::missing"),
        }]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };

    assert!(config.validate().is_err());
}

fn curve_factor(
    id: &str,
    factor_type: FactorType,
    curve_id: &str,
    units: BumpUnits,
) -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new(id),
        factor_type,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new(curve_id)],
            units,
        },
        description: None,
    }
}

fn identity(n: usize) -> Vec<f64> {
    let mut data = vec![0.0; n * n];
    for idx in 0..n {
        data[idx * n + idx] = 1.0;
    }
    data
}

#[test]
fn factor_configuration_rechecks_mutations_on_restore_and_envelope_construction() {
    let rate = curve_factor("USD", FactorType::Rates, "USD-OIS", BumpUnits::RateBp);
    let config = FactorModelConfig::new(
        vec![rate],
        FactorCovarianceMatrix::new(vec![FactorId::new("USD")], vec![1.0]).unwrap(),
        MatchingConfig::MappingTable(vec![]),
        RiskMeasure::Variance,
        Some(BumpSizeConfig {
            rates_bp: Some(1.0),
            ..Default::default()
        }),
        None,
        0.25,
    )
    .unwrap();
    let assert_invalid = |bad: FactorModelConfig| {
        assert!(bad.validate().is_err());
        let encoded = serde_json::to_value(&bad).unwrap();
        assert!(serde_json::from_value::<FactorModelConfig>(encoded).is_err());
        assert!(FactorModelConfigEnvelope::new(bad).is_err());
    };
    for horizon in [-1.0, 0.0] {
        let mut invalid = config.clone();
        invalid.horizon_years = horizon;
        assert_invalid(invalid);
    }
    let mut unknown = config.clone();
    unknown
        .bump_config
        .as_mut()
        .unwrap()
        .overrides
        .insert(FactorId::new("EUR"), 2.0);
    assert_invalid(unknown);
    for rates_bp in [None, Some(0.0), Some(-0.1)] {
        let mut invalid = config.clone();
        invalid.bump_config.as_mut().unwrap().rates_bp = rates_bp;
        assert_invalid(invalid);
    }
    let mut invalid = config;
    invalid.factors[0].factor_type = FactorType::Commodity;
    assert_invalid(invalid);
}

#[test]
fn ordered_signed_buckets_require_distinct_finite_knots_and_nonzero_weight() {
    let factor = |tenor_weights| FactorDefinition {
        id: FactorId::new("USD-SLOPE"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveBucketed {
            curve_id: CurveId::new("USD-OIS"),
            tenor_weights,
        },
        description: None,
    };
    // Execution 012 allows signed weights, a singleton, and no normalization.
    for weights in [vec![(1.0, 1.0), (3.0, -1.0), (7.0, 0.5)], vec![(0.0, -2.0)]] {
        factor(weights).validate_mapping().unwrap();
    }
    for weights in [
        vec![(1.0, 0.0), (3.0, -0.0)],
        vec![(3.0, 1.0), (1.0, 2.0)],
        vec![(3.0, 1.0), (3.0, -1.0)],
        vec![(-f64::MAX, 1.0), (f64::MAX, 1.0)],
        vec![(1.0, f64::NAN)],
        vec![(f64::INFINITY, 1.0)],
    ] {
        assert!(factor(weights).validate_mapping().is_err());
    }
}

#[test]
fn invalid_targets_and_units_do_not_reach_pricing() {
    for (factor_type, market_mapping) in [
        (
            FactorType::Credit,
            MarketMapping::CurveParallel {
                curve_ids: vec!["ACME".into(), "ACME".into()],
                units: BumpUnits::RateBp,
            },
        ),
        (
            FactorType::Rates,
            MarketMapping::CurveParallel {
                curve_ids: vec!["  ".into()],
                units: BumpUnits::RateBp,
            },
        ),
        (FactorType::Rates, MarketMapping::AssignmentCredit),
        (
            FactorType::Fx,
            MarketMapping::FxRate {
                pair: (Currency::EUR, Currency::EUR),
            },
        ),
        (
            FactorType::Equity,
            MarketMapping::EquitySpot {
                tickers: vec!["ABC".into(), "ABC".into()],
            },
        ),
        (
            FactorType::Volatility,
            MarketMapping::VolShift {
                vol_surface_ids: vec!["VOL".into(), "VOL".into()],
            },
        ),
        (
            FactorType::Volatility,
            MarketMapping::EquitySpot {
                tickers: vec!["ABC".into()],
            },
        ),
    ] {
        let def = FactorDefinition {
            id: FactorId::new("factor"),
            factor_type,
            market_mapping,
            description: None,
        };
        assert!(def.validate_mapping().is_err());
        assert!(
            serde_json::from_value::<FactorDefinition>(serde_json::to_value(def).unwrap()).is_err()
        );
    }
    // The previous untyped volatility field is no longer admitted.
    assert!(
        serde_json::from_str::<MarketMapping>(
            r#"{"vol_shift":{"vol_surface_ids":[],"units":"fraction"}}"#
        )
        .is_err()
    );
    // A relative percent tag cannot be used to size an additive volatility move.
    assert!(
        serde_json::from_str::<MarketMapping>(
            r#"{"vol_shift":{"vol_surface_ids":["V"],"units":"percent"}}"#
        )
        .is_err()
    );
}

#[test]
fn custom_curve_steps_are_never_inherited_from_rates() {
    let custom = curve_factor(
        "CORR",
        FactorType::Custom {
            name: "correlation".into(),
            units: BumpUnits::Fraction,
        },
        "CORR-INDEX",
        BumpUnits::Fraction,
    );
    let mut bumps = BumpSizeConfig {
        rates_bp: Some(1.0),
        ..Default::default()
    };
    assert!(bumps.validate(std::slice::from_ref(&custom)).is_err());
    bumps.overrides.insert(custom.id.clone(), 0.0001);
    bumps.validate(std::slice::from_ref(&custom)).unwrap();
    assert_eq!(
        bumps
            .bump_size_for_factor(&custom.id, &custom.factor_type)
            .unwrap(),
        0.0001
    );
    assert!(bumps.validate(&[custom.clone(), custom.clone()]).is_err());
    for invalid in [f64::INFINITY, f64::NAN, 0.0, -1.0] {
        bumps.overrides.insert(custom.id.clone(), invalid);
        assert!(bumps.validate(std::slice::from_ref(&custom)).is_err());
    }
}

#[test]
fn factor_basis_distinguishes_relative_price_percent_and_absolute_vol_points() {
    use finstack_quant_factor::{FactorBasis, FactorCoordinate};
    let factors = [
        FactorDefinition {
            id: FactorId::new("SPX"),
            factor_type: FactorType::Equity,
            market_mapping: MarketMapping::EquitySpot {
                tickers: vec!["SPX".into()],
            },
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("SPX-VOL"),
            factor_type: FactorType::Volatility,
            market_mapping: MarketMapping::VolShift {
                vol_surface_ids: vec!["SPX-VOL".into()],
            },
            description: None,
        },
    ];
    let mut basis = FactorBasis::from_definitions(&factors, Currency::USD, 0.25);
    basis.validate(2).unwrap();
    assert_eq!(basis.reporting_currency, Currency::USD);
    assert_eq!(basis.horizon_years, 0.25);
    assert_eq!(
        basis.sensitivity_units,
        [FactorCoordinate::EquityPct, FactorCoordinate::VolPoints]
    );
    assert!(basis.validate(1).is_err());
    basis.covariance_units.swap(0, 1);
    assert!(basis.validate(2).is_err());
}

#[test]
fn credit_spread_and_native_hazard_are_distinct_bases() {
    use finstack_quant_factor::{FactorBasis, FactorCoordinate};
    let mut credit = curve_factor("ACME", FactorType::Credit, "ACME-HZD", BumpUnits::RateBp);
    credit.validate_mapping().unwrap();
    assert_eq!(credit.coordinate(), FactorCoordinate::HazardBp);
    credit.market_mapping = MarketMapping::CurveBucketed {
        curve_id: CurveId::new("ACME-HZD"),
        tenor_weights: vec![(5.0, 1.0)],
    };
    credit.validate_mapping().unwrap();
    assert_eq!(credit.coordinate(), FactorCoordinate::HazardBp);
    credit.market_mapping = MarketMapping::CreditSpread {
        curve_ids: vec![CurveId::new("ACME-HZD")],
    };
    credit.validate_mapping().unwrap();
    assert_eq!(credit.coordinate(), FactorCoordinate::CreditBp);
    assert_eq!(
        serde_json::to_value(&credit.market_mapping).unwrap(),
        serde_json::json!({"credit_spread":{"curve_ids":["ACME-HZD"]}})
    );
    let mut basis =
        FactorBasis::from_definitions(std::slice::from_ref(&credit), Currency::USD, 1.0);
    basis.covariance_units = vec![FactorCoordinate::HazardBp];
    assert!(basis.validate(1).is_err());
    credit.market_mapping = MarketMapping::AssignmentCredit;
    assert_eq!(credit.coordinate(), FactorCoordinate::CreditBp);
    credit.market_mapping = MarketMapping::CreditSpread { curve_ids: vec![] };
    assert!(credit.validate_mapping().is_err());
    credit.market_mapping = MarketMapping::CreditSpread {
        curve_ids: vec!["ACME".into(), "ACME".into()],
    };
    assert!(credit.validate_mapping().is_err());
    credit.market_mapping = MarketMapping::CreditSpread {
        curve_ids: vec!["ACME".into()],
    };
    credit.factor_type = FactorType::Rates;
    assert!(credit.validate_mapping().is_err());
}
