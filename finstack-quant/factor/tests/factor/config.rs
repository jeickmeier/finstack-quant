//! Factor model configuration, risk measures, bump units and matching rules.

use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{
    AttributeFilter, BumpSizeConfig, CreditHierarchicalConfig, DependencyFilter,
    FactorCovarianceMatrix, FactorDefinition, FactorId, FactorModelConfig, FactorType, MappingRule,
    MarketMapping, MatchingConfig, RiskMeasure, UnmatchedPolicy,
};

/// S15 (S-3). A mapping that names no market object bumps nothing, so its
/// exposure column is silently zero. Assignment-driven credit has a dedicated route.
#[test]
fn mappings_that_name_no_market_object_are_rejected() {
    let config = |factor_type: FactorType, market_mapping: MarketMapping| FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("F"),
            factor_type,
            market_mapping,
            description: None,
        }],
        covariance: FactorCovarianceMatrix::new(vec![FactorId::new("F")], vec![0.04])
            .expect("covariance"),
        matching: MatchingConfig::MappingTable(vec![]),
        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    let empty = [
        (
            FactorType::Rates,
            MarketMapping::CurveParallel {
                curve_ids: vec![],
                units: BumpUnits::RateBp,
            },
        ),
        (
            FactorType::Rates,
            MarketMapping::CurveBucketed {
                curve_id: CurveId::new("USD-OIS"),
                tenor_weights: vec![],
            },
        ),
        (
            FactorType::Equity,
            MarketMapping::EquitySpot { tickers: vec![] },
        ),
        (
            FactorType::Volatility,
            MarketMapping::VolShift {
                vol_surface_ids: vec![],
            },
        ),
    ];
    for (factor_type, mapping) in empty {
        let err = config(factor_type, mapping.clone())
            .validate()
            .expect_err("empty mapping");
        assert!(err.to_string().contains("'F'"), "{mapping:?}: {err}");
    }
    // An empty parallel list cannot serve as an assignment marker (execution 012).
    assert!(
        config(FactorType::Credit, MarketMapping::AssignmentCredit)
            .validate()
            .is_ok()
    );
    assert!(
        config(
            FactorType::Credit,
            MarketMapping::CurveParallel {
                curve_ids: vec![],
                units: BumpUnits::RateBp,
            },
        )
        .validate()
        .is_err()
    );
}

#[test]
fn test_unmatched_policy_default() {
    assert_eq!(UnmatchedPolicy::default(), UnmatchedPolicy::Strict);
}

#[test]
fn unsupported_residual_policy_is_rejected() {
    assert!(serde_json::from_str::<UnmatchedPolicy>("\"residual\"").is_err());
}

#[test]
fn unmatched_policy_serializes_snake_case_and_rejects_pascal_case() {
    let policy = UnmatchedPolicy::Strict;
    let json = serde_json::to_string(&policy).expect("serialize Strict");
    assert_eq!(json, "\"strict\"");
    assert_eq!(
        serde_json::from_str::<UnmatchedPolicy>(&json).expect("deserialize Strict"),
        policy
    );
    assert!(serde_json::from_str::<UnmatchedPolicy>("\"Residual\"").is_err());
}

#[test]
fn test_risk_measure_serde_roundtrip_for_all_variants() {
    let cases = [
        (RiskMeasure::Variance, "\"variance\""),
        (RiskMeasure::Volatility, "\"volatility\""),
        (
            RiskMeasure::VaR { confidence: 0.99 },
            r#"{"var":{"confidence":0.99}}"#,
        ),
        (
            RiskMeasure::ExpectedShortfall { confidence: 0.975 },
            r#"{"expected_shortfall":{"confidence":0.975}}"#,
        ),
    ];

    for (measure, expected_json) in cases {
        let json_result = serde_json::to_string(&measure);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        assert_eq!(json, expected_json);

        let back_result: Result<RiskMeasure, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };

        assert_eq!(measure, back);
    }
}

#[test]
fn risk_measure_requires_explicit_selection() {
    // FACTOR-001 retires the implicit variance selection.
    assert!(serde_json::from_str::<RiskMeasure>("null").is_err());
    assert_eq!(
        serde_json::from_str::<RiskMeasure>(r#""variance""#).unwrap(),
        RiskMeasure::Variance
    );
}

#[test]
fn test_risk_measure_validate_rejects_invalid_confidence() {
    let invalid_measures = [
        RiskMeasure::VaR { confidence: 0.1 },
        RiskMeasure::VaR { confidence: 0.5 },
        RiskMeasure::VaR { confidence: 0.0 },
        RiskMeasure::VaR { confidence: 1.0 },
        RiskMeasure::ExpectedShortfall { confidence: 0.25 },
        RiskMeasure::ExpectedShortfall { confidence: 0.5 },
        RiskMeasure::ExpectedShortfall { confidence: -0.1 },
        RiskMeasure::ExpectedShortfall { confidence: 1.1 },
    ];

    for measure in invalid_measures {
        assert!(measure.validate().is_err());
    }
}

#[test]
fn test_risk_measure_serde_rejects_invalid_confidence() {
    let invalid_payloads = [
        r#"{"var":{"confidence":0.1}}"#,
        r#"{"var":{"confidence":0.5}}"#,
        r#"{"var":{"confidence":0.0}}"#,
        r#"{"var":{"confidence":1.0}}"#,
        r#"{"expected_shortfall":{"confidence":0.25}}"#,
        r#"{"expected_shortfall":{"confidence":0.5}}"#,
        r#"{"expected_shortfall":{"confidence":-0.1}}"#,
        r#"{"expected_shortfall":{"confidence":1.1}}"#,
    ];

    for payload in invalid_payloads {
        let result: Result<RiskMeasure, _> = serde_json::from_str(payload);
        assert!(result.is_err());
    }
}
fn one_unit_steps() -> BumpSizeConfig {
    BumpSizeConfig {
        rates_bp: Some(1.0),
        credit_bp: Some(1.0),
        equity_pct: Some(1.0),
        fx_pct: Some(1.0),
        vol_points: Some(1.0),
        overrides: Default::default(),
    }
}

#[test]
fn bump_sizes_require_explicit_steps() {
    let config = one_unit_steps();
    for factor in [
        FactorType::Rates,
        FactorType::Credit,
        FactorType::Equity,
        FactorType::Commodity,
        FactorType::Fx,
        FactorType::Volatility,
        FactorType::Inflation,
    ] {
        let id = FactorId::new("F");
        assert!(
            BumpSizeConfig::default()
                .bump_size_for_factor(&id, &factor)
                .is_err()
        );
        assert!((config.bump_size_for_factor(&id, &factor).unwrap() - 1.0).abs() < 1e-12);
    }
    assert!(config.overrides.is_empty());
}

#[test]
fn test_bump_size_for_factor_override() {
    let mut config = one_unit_steps();
    config.overrides.insert(FactorId::new("USD-Rates"), 0.5);

    let overridden = config
        .bump_size_for_factor(&FactorId::new("USD-Rates"), &FactorType::Rates)
        .unwrap();
    assert!((overridden - 0.5).abs() < 1e-12);

    let class_step = config
        .bump_size_for_factor(&FactorId::new("EUR-Rates"), &FactorType::Rates)
        .unwrap();
    assert!((class_step - 1.0).abs() < 1e-12);
}

#[test]
fn test_bump_size_config_serde() {
    let config = one_unit_steps();
    let json_result = serde_json::to_string(&config);
    assert!(json_result.is_ok());
    let Ok(json) = json_result else {
        return;
    };

    let back_result: Result<BumpSizeConfig, _> = serde_json::from_str(&json);
    assert!(back_result.is_ok());
    let Ok(back) = back_result else {
        return;
    };

    assert!((config.rates_bp.unwrap() - back.rates_bp.unwrap()).abs() < 1e-12);
    assert!((config.credit_bp.unwrap() - back.credit_bp.unwrap()).abs() < 1e-12);
    assert!((config.equity_pct.unwrap() - back.equity_pct.unwrap()).abs() < 1e-12);
    assert!((config.fx_pct.unwrap() - back.fx_pct.unwrap()).abs() < 1e-12);
    assert!((config.vol_points.unwrap() - back.vol_points.unwrap()).abs() < 1e-12);
    assert_eq!(config.overrides, back.overrides);
}

#[test]
fn test_factor_model_config_serde_roundtrip() {
    let config = FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance: {
            let covariance_result =
                FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
            assert!(covariance_result.is_ok());
            let Ok(covariance) = covariance_result else {
                return;
            };
            covariance
        },
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    };

    let json_result = serde_json::to_string_pretty(&config);
    assert!(json_result.is_ok());
    let Ok(json) = json_result else {
        return;
    };
    let back_result: Result<FactorModelConfig, _> = serde_json::from_str(&json);
    assert!(back_result.is_ok());
    let Ok(back) = back_result else {
        return;
    };

    assert_eq!(back.factors.len(), 1);

    assert_eq!(back.risk_measure, RiskMeasure::Variance);
    assert_eq!(back.unmatched_policy, Some(UnmatchedPolicy::Warn));
}

#[test]
fn test_factor_model_config_deserialize_uses_defaults_for_omitted_optionals() {
    let original = FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance: {
            let covariance_result =
                FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
            assert!(covariance_result.is_ok());
            let Ok(covariance) = covariance_result else {
                return;
            };
            covariance
        },
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };

    let value_result = serde_json::to_value(original);
    assert!(value_result.is_ok());
    let Ok(mut value) = value_result else {
        return;
    };
    assert!(value.is_object());
    let Some(object) = value.as_object_mut() else {
        return;
    };
    // FACTOR-001 requires both the measure and the horizon.
    for required in ["risk_measure", "horizon_years"] {
        let mut missing = object.clone();
        missing.remove(required);
        assert!(
            serde_json::from_value::<FactorModelConfig>(serde_json::Value::Object(missing))
                .is_err()
        );
    }
    object.remove("bump_config");
    object.remove("unmatched_policy");

    let config_result: Result<FactorModelConfig, _> = serde_json::from_value(value);
    assert!(config_result.is_ok());
    let Ok(config) = config_result else {
        return;
    };

    assert_eq!(config.risk_measure, RiskMeasure::Variance);
    assert_eq!(config.bump_config, None);
    assert_eq!(config.unmatched_policy, None);
}

// A vol bump of 1.0 vol point is an additive percent bump: it resolves to
// 0.01 absolute vol, not 1.0 (a 100x oversized bump).
#[test]
fn vol_point_resolves_to_one_percent_additive() {
    use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType};

    let size = one_unit_steps()
        .bump_size_for_factor(&FactorId::new("VOL-1"), &FactorType::Volatility)
        .unwrap();
    let units = FactorType::Volatility.bump_units();
    assert!((size - 1.0).abs() < 1e-12);
    assert_eq!(units, BumpUnits::Percent);
    let spec = BumpSpec {
        mode: BumpMode::Additive,
        units,
        value: size,
        bump_type: BumpType::Parallel,
    };
    assert_eq!(
        spec.resolve_standard_values(),
        Some((0.01, false)),
        "one vol point must be 0.01 absolute vol"
    );
}

#[test]
fn factor_model_config_rejects_retired_bump_size_key() {
    let mut value = serde_json::json!({
        "factors": [],
        "covariance": {"data": [], "factor_ids": [], "n": 0},
        "matching": {"mapping_table": []},
        "risk_measure": "variance",
        "horizon_years": 1.0,
    });
    assert!(serde_json::from_value::<FactorModelConfig>(value.clone()).is_ok());
    value["bump_size"] = serde_json::json!({}); // schema-rejection-test
    let err = serde_json::from_value::<FactorModelConfig>(value)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("unknown field"), "unexpected error: {err}");
}

#[test]
fn bump_size_config_rejects_unknown_fields() {
    let json = r#"{"credit_bps": 5.0}"#; // schema-rejection-test
    let result: Result<BumpSizeConfig, _> = serde_json::from_str(json);
    assert!(result.is_err());
}

#[test]
fn credit_hierarchical_config_rejects_unknown_factor_id() {
    use finstack_quant_core::types::IssuerId;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let mut tags = BTreeMap::new();
    tags.insert("rating".to_owned(), "IG".to_owned());
    let betas = IssuerBetas {
        pc: 0.9,
        levels: vec![0.85],
    };
    let row = IssuerBetaRow {
        issuer_id: IssuerId::new("ISSUER-A"),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![None],
        spread_duration: Some(1.0),
    };
    let credit_config = CreditHierarchicalConfig {
        proxies: Default::default(),
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        issuer_betas: vec![row],
        require_issuer_id: false,
    };

    // Build a FactorModelConfig where `factors` only knows about
    // `credit::generic` but NOT the `credit::level0::Rating::IG` bucket
    // factor that the matcher will try to emit.
    let factor_id = FactorId::new("credit::generic");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Credit,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("CDX.IG")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let covariance = FactorCovarianceMatrix::new(vec![factor_id], vec![0.04]).unwrap();

    let config = FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(credit_config),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };

    let result = config.validate();
    assert!(
        result.is_err(),
        "validation must reject matcher referencing unknown factor IDs"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("credit::level0::Rating::IG"),
        "error must name the missing factor: {msg}"
    );
}

#[test]
fn validate_matching_factor_ids_accepts_aligned_config() {
    // Single MappingTable rule referencing a factor that does exist.
    let factor_id = FactorId::new("Rates");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let covariance = FactorCovarianceMatrix::new(vec![factor_id.clone()], vec![0.04]).unwrap();
    let config = FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter::default(),
            attribute_filter: AttributeFilter::default(),
            factor_id,
        }]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    assert!(config.validate().is_ok());
}

#[test]
fn validate_rejects_covariance_axis_order_mismatch() {
    let factor_id = FactorId::new("Rates");
    let config = FactorModelConfig {
        factors: vec![FactorDefinition {
            id: factor_id,
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance: FactorCovarianceMatrix::new(vec![FactorId::new("Other")], vec![0.04]).unwrap(),
        matching: MatchingConfig::MappingTable(Vec::new()),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };

    assert!(config.validate().is_err());
}

#[test]
fn validate_matching_factor_ids_rejects_duplicate_issuer_rows() {
    use finstack_quant_core::types::IssuerId;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let betas = IssuerBetas {
        pc: 1.0,
        levels: vec![1.0],
    };
    let row = |adder_vol: f64| IssuerBetaRow {
        issuer_id: IssuerId::new("ACME"),
        tags: IssuerTags(BTreeMap::from([("rating".to_string(), "IG".to_string())])),
        mode: IssuerBetaMode::BucketOnly,
        loadings: betas.supplied_loadings(),
        betas: betas.clone(),
        adder_at_anchor: 0.0,
        adder_vol_annualized: adder_vol,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![None],
        spread_duration: Some(1.0),
    };
    let generic = FactorId::new("credit::generic");
    let bucket = FactorId::new("credit::level0::Rating::IG");
    let factors: Vec<FactorDefinition> = [&generic, &bucket]
        .into_iter()
        .map(|id| FactorDefinition {
            id: id.clone(),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        })
        .collect();
    let covariance =
        FactorCovarianceMatrix::new(vec![generic, bucket], vec![1.0, 0.0, 0.0, 1.0]).unwrap();
    // Two rows for the same issuer: lookup and idiosyncratic-variance
    // consumers could silently pick different rows.
    let config = FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![row(20.0), row(200.0)],
            require_issuer_id: false,
        }),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    let err = config
        .validate()
        .expect_err("duplicate issuer rows in the matching config must be rejected");
    assert!(
        err.to_string().contains("ACME"),
        "error must name the duplicated issuer: {err}"
    );
}
#[test]
fn validate_matching_factor_ids_rejects_duplicates_across_cascade_members() {
    use finstack_quant_core::types::IssuerId;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let betas = IssuerBetas {
        pc: 1.0,
        levels: vec![1.0],
    };
    let row = || IssuerBetaRow {
        issuer_id: IssuerId::new("ACME"),
        tags: IssuerTags(BTreeMap::from([("rating".to_string(), "IG".to_string())])),
        mode: IssuerBetaMode::BucketOnly,
        loadings: betas.supplied_loadings(),
        betas: betas.clone(),
        adder_at_anchor: 0.0,
        adder_vol_annualized: 10.0,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![None],
        spread_duration: Some(1.0),
    };
    let member = |r: IssuerBetaRow| {
        MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![r],
            require_issuer_id: false,
        })
    };
    let generic = FactorId::new("credit::generic");
    let bucket = FactorId::new("credit::level0::Rating::IG");
    let factors: Vec<FactorDefinition> = [&generic, &bucket]
        .into_iter()
        .map(|id| FactorDefinition {
            id: id.clone(),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        })
        .collect();
    // Same issuer appears in two different cascade members: the
    // idiosyncratic-variance collector would let the later member
    // silently overwrite the earlier one's adder variance.
    let config = FactorModelConfig {
        factors,
        covariance: FactorCovarianceMatrix::new(vec![generic, bucket], vec![1.0, 0.0, 0.0, 1.0])
            .unwrap(),
        matching: MatchingConfig::Cascade(vec![member(row()), member(row())]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    let err = config
        .validate()
        .expect_err("same issuer in two cascade members must be rejected");
    assert!(err.to_string().contains("ACME"), "must name issuer: {err}");
}

#[test]
fn credit_hierarchy_cannot_redirect_a_loading_to_a_market_shock() {
    let generic = FactorId::new("credit::generic");
    let mut config = FactorModelConfig {
        factors: vec![FactorDefinition {
            id: generic.clone(),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        }],
        covariance: FactorCovarianceMatrix::new(vec![generic], vec![1.0]).unwrap(),
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: DependencyFilter::default(),
            hierarchy: finstack_quant_factor::credit::hierarchy::CreditHierarchySpec {
                levels: vec![],
            },
            issuer_betas: vec![],
            require_issuer_id: true,
        }),
        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };
    config.validate().unwrap();
    config.factors[0].market_mapping = MarketMapping::CurveParallel {
        curve_ids: vec![CurveId::new("ACME-HZD")],
        units: BumpUnits::RateBp,
    };
    assert!(
        config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("assignment_credit")
    );
}

#[test]
fn descriptive_rules_cannot_authorize_credit_loading_even_in_nested_cascades() {
    use finstack_quant_factor::credit::hierarchy::{CreditHierarchySpec, HierarchyDimension};
    use finstack_quant_factor::{FactorNode, HierarchicalConfig};
    let generic = FactorId::new("credit::generic");
    let bucket = FactorId::new("credit::level0::Rating::IG");
    let credit = MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
        proxies: Default::default(),
        horizon_years: 1.,
        dependency_filter: DependencyFilter::default(),
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        issuer_betas: vec![],
        require_issuer_id: true,
    });
    let mut config = FactorModelConfig {
        factors: [generic.clone(), bucket.clone()]
            .into_iter()
            .map(|id| FactorDefinition {
                id,
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::AssignmentCredit,
                description: None,
            })
            .collect(),
        covariance: FactorCovarianceMatrix::new(
            vec![generic.clone(), bucket.clone()],
            vec![1., 0., 0., 1.],
        )
        .unwrap(),
        matching: credit.clone(),
        horizon_years: 1.,
        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    };
    config.validate().unwrap();
    let wildcard = MatchingConfig::MappingTable(vec![MappingRule {
        dependency_filter: DependencyFilter::default(),
        attribute_filter: AttributeFilter::default(),
        factor_id: generic,
    }]);
    let tree = MatchingConfig::Hierarchical(HierarchicalConfig {
        dependency_filter: DependencyFilter::default(),
        root: FactorNode {
            filter: AttributeFilter::default(),
            factor_id: None,
            children: vec![FactorNode {
                filter: AttributeFilter::default(),
                factor_id: Some(bucket),
                children: vec![],
            }],
        },
    });
    for ordinary in [wildcard, tree] {
        config.matching = MatchingConfig::Cascade(vec![
            MatchingConfig::Cascade(vec![ordinary.clone()]),
            credit.clone(),
        ]);
        assert!(
            config
                .matching
                .build_matcher(config.covariance.factor_ids())
                .is_err()
        );
        assert!(
            config
                .validate()
                .unwrap_err()
                .to_string()
                .contains("assignment_credit")
        );
        let json = serde_json::to_string(&config).unwrap();
        assert!(serde_json::from_str::<FactorModelConfig>(&json).is_err());
        config.matching = ordinary;
        assert!(
            config
                .validate()
                .unwrap_err()
                .to_string()
                .contains("assignment_credit")
        );
    }
}
