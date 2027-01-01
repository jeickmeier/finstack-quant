//! Canonical bytes, hash, and insertion-order invariance for factor-model envelopes.

use std::collections::BTreeMap;

use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::dates::{Date, DateExt, create_date};
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::FactorModelConfigEnvelope;
use finstack_quant_factor::credit::calibration::{
    BucketSizeThresholds, BucketWeighting, CovarianceStrategy, CreditCalibrationConfig,
    CreditCalibrationInputs, CreditCalibrator, GenericFactorSeries, HistoryPanel, IssuerTagPanel,
    PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    CreditFactorModel, CreditHierarchySpec, GenericFactorSpec, HierarchyDimension,
    IssuerBetaPolicy, IssuerTags,
};
use time::Month;

fn config_bytes(overrides: &str) -> Vec<u8> {
    include_str!("../data/canonical/factor_model_config.json")
        .replace(
            r#""overrides":{"credit:acme":1.0,"rates:usd":2.0}"#,
            &format!(r#""overrides":{overrides}"#),
        )
        .into_bytes()
}

#[test]
fn undeclared_overrides_never_bind_to_an_empty_factor_universe() {
    // Exact pre-FACTOR-001 canonical packet. Its overrides were unused and
    // no horizon was declared. Adding only the horizon still cannot admit it.
    let previous = r#"{"config":{"bump_config":{"credit_bp":1.0,"equity_pct":1.0,"fx_pct":1.0,"overrides":{"credit:acme":1.0,"rates:usd":2.0},"rates_bp":1.0,"vol_points":1.0},"covariance":{"data":[],"factor_ids":[],"n":0},"factors":[],"matching":{"mapping_table":[]},"risk_measure":"variance"},"schema":"finstack_quant.factor_model_config/1"}"#;
    assert!(serde_json::from_str::<FactorModelConfigEnvelope>(previous).is_err());
    let mut with_horizon: serde_json::Value = serde_json::from_str(previous).unwrap();
    with_horizon["config"]["horizon_years"] = serde_json::json!(1.0);
    let error = serde_json::from_value::<FactorModelConfigEnvelope>(with_horizon).unwrap_err();
    assert!(error.to_string().contains("unknown bump factor ID"));
}

// The canonical config binds both override IDs to an explicit annual
// identity covariance. This packet tests ordering and serialization only.
#[test]
fn factor_model_envelope_has_pinned_canonical_bytes_hash_and_order_invariance() {
    let first_bytes = config_bytes(r#"{"rates:usd":2.0,"credit:acme":1.0}"#);
    let second_bytes = config_bytes(r#"{"credit:acme":1.0,"rates:usd":2.0}"#);
    let first: FactorModelConfigEnvelope =
        serde_json::from_slice(&first_bytes).expect("first envelope parses");
    let second: FactorModelConfigEnvelope =
        serde_json::from_slice(&second_bytes).expect("second envelope parses");
    first
        .config
        .validate()
        .expect("first factor model is valid");
    second
        .config
        .validate()
        .expect("second factor model is valid");

    let canonical = to_canonical_bytes(&first).expect("factor model canonicalizes");
    assert_eq!(
        canonical,
        include_bytes!("../data/canonical/factor_model_config.json")
    );
    assert_eq!(
        content_hash(&first).expect("factor model hashes"),
        include_str!("../data/canonical/factor_model_config.sha256").trim()
    );
    assert_eq!(
        canonical,
        to_canonical_bytes(&second).expect("reverse-order factor model canonicalizes")
    );
}

fn eom_months_before(end: Date, steps: i32) -> Date {
    let stepped = end.add_months(-steps).expect("valid date shift");
    stepped.end_of_month()
}

// The 24-date decimal panel is an input shared with the independent
// covariance checks. This contract measures serialization only.
fn build_canonical_credit_model() -> CreditFactorModel {
    let n = 24usize;
    let end = create_date(2024, Month::March, 31).expect("end date");
    let dates: Vec<Date> = (0..n)
        .map(|i| eom_months_before(end, i32::try_from(n - 1 - i).expect("fit")))
        .collect();
    let panel: [Vec<f64>; 7] =
        serde_json::from_str(include_str!("../data/monthly_credit.json")).unwrap();
    let generic = panel[0].clone();
    let specs = [
        ("ISSUER-A", "IG", "EU"),
        ("ISSUER-B", "IG", "NA"),
        ("ISSUER-C", "IG", "APAC"),
        ("ISSUER-D", "HY", "EU"),
        ("ISSUER-E", "HY", "NA"),
        ("ISSUER-F", "HY", "APAC"),
    ];
    let mut tags = BTreeMap::new();
    let mut spreads = BTreeMap::new();
    let mut as_of_spreads = BTreeMap::new();
    let mut spread_durations = BTreeMap::new();
    for (idx, (id, rating, region)) in specs.into_iter().enumerate() {
        let issuer = IssuerId::new(id);
        let series = &panel[idx + 1];
        tags.insert(
            issuer.clone(),
            IssuerTags(BTreeMap::from([
                ("rating".to_string(), rating.to_string()),
                ("region".to_string(), region.to_string()),
            ])),
        );
        spreads.insert(issuer.clone(), series.iter().map(|v| Some(*v)).collect());
        as_of_spreads.insert(issuer.clone(), series[n - 1]);
        spread_durations.insert(issuer, 5.0);
    }
    let config = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 12,
            overrides: BTreeMap::new(),
        },
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        beta_shrinkage: finstack_quant_factor::credit::calibration::BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        bucket_weighting: BucketWeighting::Dts,
        correlation_repair: finstack_quant_factor::credit::calibration::CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
        allow_unit_beta_proxy: true,
        daily_calendar: None,
        allow_global_residual_proxy: false,
        min_residual_peers: None,
    };
    CreditCalibrator::new(config)
        .calibrate(CreditCalibrationInputs {
            history_panel: HistoryPanel {
                observation_cut: "close".into(),
                dates: dates.clone(),
                spreads,
            },
            issuer_tags: IssuerTagPanel { tags },
            generic_factor: GenericFactorSeries {
                observation_cut: "close".into(),
                spec: GenericFactorSpec {
                    name: "CDX IG 5Y".to_string(),
                    series_id: "cdx.ig.5y".to_string(),
                },
                values: generic,
            },
            as_of: dates[n - 1],
            as_of_spreads,
            idiosyncratic_overrides: specs
                .into_iter()
                .map(|(id, _, _)| (IssuerId::new(id), 0.0))
                .collect(),
            spread_durations,
        })
        .expect("canonical credit model calibrates")
}

#[test]
fn credit_factor_model_has_exact_canonical_bytes_and_hash() {
    // FACTOR-001/011/014. Besides the approved assignment, basis, cut
    // and digest metadata, exact 12 × sample variance of the original
    // 23 monthly changes moves HY.EU down one binary64 step and IG.APAC
    // and IG.EU up one each. See the credit-variance decision for the
    // rational references. Hash the compact sorted JSON after the
    // finstack-canon/c2 NUL-terminated domain separator.
    let source = include_bytes!("../data/canonical/credit_factor_model.json");
    let live = build_canonical_credit_model();
    let first = to_canonical_bytes(&live).expect("first serialization");
    assert_eq!(first, source);
    let expected_hash = include_str!("../data/canonical/credit_factor_model.sha256").trim();
    assert_eq!(content_hash(&live).expect("live hash"), expected_hash);
    let model = CreditFactorModel::from_json(std::str::from_utf8(source).expect("UTF-8"))
        .expect("valid credit factor model");
    let canonical = to_canonical_bytes(&model).expect("credit factor model canonicalizes");
    let hash = content_hash(&model).expect("credit factor model hashes");

    assert_eq!(canonical, source);
    assert_eq!(hash, expected_hash);
}
