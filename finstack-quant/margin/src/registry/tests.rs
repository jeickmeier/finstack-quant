use super::loader::*;
use super::simm_validation::*;
use super::*;
use crate::types::{CollateralAssetClass, SimmCreditSector, SimmRiskClass, ordered_pair};

#[test]
fn embedded_registry_loads_successfully() {
    let registry = embedded_registry().expect("embedded registry should load");

    assert!(
        !registry.schedule_im.is_empty(),
        "schedule_im should have entries"
    );
    assert!(
        registry.schedule_im.contains_key("bcbs_iosco"),
        "bcbs_iosco schedule should be present"
    );

    assert!(
        !registry.collateral_schedules.is_empty(),
        "collateral_schedules should have entries"
    );
    assert!(
        registry.collateral_schedules.contains_key("bcbs_standard"),
        "bcbs_standard collateral schedule should be present"
    );
    assert!(
        registry.collateral_schedules.contains_key("cash_only"),
        "cash_only collateral schedule should be present"
    );

    assert_eq!(
        CollateralAssetClass::Cash
            .standard_haircut()
            .expect("Cash default haircut should load"),
        0.0
    );
    assert_eq!(
        CollateralAssetClass::Cash
            .fx_addon()
            .expect("Cash default FX addon should load"),
        0.08
    );

    assert!(
        registry.simm.contains_key("v2_6"),
        "v2_6 SIMM params should be present"
    );

    assert!(
        registry.defaults.im.simm.mpor_days > 0,
        "simm mpor_days should be positive"
    );
}

#[test]
fn simm_params_have_required_weights() {
    let registry = embedded_registry().expect("embedded registry should load");
    let params = registry.simm.get("v2_6").expect("v2_6 simm params");

    assert!(
        params.ir_delta_weights.contains_key("5Y"),
        "5y IR weight should be present"
    );
    assert!(
        params
            .cq_bucket_weights
            .contains_key(&SimmCreditSector::Financial),
        "financial CQ bucket weight should be present"
    );
    assert!(params.cnq_delta_weight > 0.0, "CNQ weight should be > 0");
    assert!(
        params.equity_delta_weight > 0.0,
        "equity weight should be > 0"
    );
    assert!(params.fx_delta_weight > 0.0, "FX weight should be > 0");
    assert!(
        !params.risk_class_correlations.is_empty(),
        "risk class correlations should be populated"
    );
}

// ---- PSD validation at registry load --------------------------------------

/// Clone the embedded v2_6 SIMM params for mutation in PSD tests.
fn base_simm_params() -> SimmParams {
    let registry = embedded_registry().expect("embedded registry should load");
    registry.simm.get("v2_6").expect("v2_6 simm params").clone()
}

#[test]
fn psd_check_accepts_embedded_registry() {
    // Regression guard: shipped ISDA correlation matrices must continue to
    // satisfy PSD after the new check is wired in.
    let params = base_simm_params();
    validate_simm_correlations_psd(&params).expect("embedded SIMM correlations must be PSD");
}

#[test]
fn simm_v26_credit_qualifying_tables_are_registry_backed() {
    let registry = embedded_registry().expect("embedded registry should load");
    let params = registry.simm.get("v2_6").expect("v2_6 params");

    assert_eq!(
        params
            .cq_bucket_weights
            .get(&SimmCreditSector::Sovereign)
            .copied(),
        Some(75.0)
    );
    assert_eq!(
        params
            .cq_inter_bucket_correlations
            .get(&ordered_pair(
                SimmCreditSector::Sovereign,
                SimmCreditSector::Financial
            ))
            .copied(),
        Some(0.38)
    );
    assert_eq!(
        params
            .cq_concentration_thresholds
            .get(&SimmCreditSector::Sovereign)
            .copied(),
        Some(1_000_000.0)
    );
}

#[test]
fn psd_check_rejects_non_psd_risk_class_matrix() {
    // Non-PSD 3-way pattern: ρ(IR,CQ)=0.9, ρ(IR,EQ)=0.9, ρ(CQ,EQ)=-0.9.
    // Determinant of the embedded 3x3 submatrix is -2.888 < 0 → one negative
    // eigenvalue → NOT positive semi-definite, even though every entry is in
    // [-1, 1]. Exactly the silent-propagation failure mode the PSD
    // check targets.
    let mut params = base_simm_params();
    params.risk_class_correlations.insert(
        ordered_pair(SimmRiskClass::InterestRate, SimmRiskClass::CreditQualifying),
        0.9,
    );
    params.risk_class_correlations.insert(
        ordered_pair(SimmRiskClass::InterestRate, SimmRiskClass::Equity),
        0.9,
    );
    params.risk_class_correlations.insert(
        ordered_pair(SimmRiskClass::CreditQualifying, SimmRiskClass::Equity),
        -0.9,
    );

    let err = validate_simm_correlations_psd(&params)
        .expect_err("non-PSD risk-class matrix must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("risk_class_correlations"),
        "error should name the offending matrix: {msg}"
    );
}

#[test]
fn psd_check_rejects_non_psd_cq_inter_bucket_matrix() {
    // Same 3-way non-PSD pattern applied to the CQ inter-bucket matrix.
    let mut params = base_simm_params();
    params.cq_inter_bucket_correlations.insert(
        ordered_pair(SimmCreditSector::Sovereign, SimmCreditSector::Financial),
        0.9,
    );
    params.cq_inter_bucket_correlations.insert(
        ordered_pair(
            SimmCreditSector::Sovereign,
            SimmCreditSector::BasicMaterials,
        ),
        0.9,
    );
    params.cq_inter_bucket_correlations.insert(
        ordered_pair(
            SimmCreditSector::Financial,
            SimmCreditSector::BasicMaterials,
        ),
        -0.9,
    );

    let err = validate_simm_correlations_psd(&params)
        .expect_err("non-PSD CQ inter-bucket matrix must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("cq_inter_bucket_correlations"),
        "error should name the offending matrix: {msg}"
    );
}

#[test]
fn psd_check_rejects_non_psd_commodity_matrix() {
    // Same 3-way non-PSD pattern applied to the commodity matrix.
    // Write (i,j) and (j,i) symmetrically so only the PSD branch fires.
    let mut params = base_simm_params();
    let n = usize::from(crate::types::SIMM_COMMODITY_BUCKET_COUNT);
    let set = |m: &mut Vec<f64>, i: usize, j: usize, v: f64| {
        m[i * n + j] = v;
        m[j * n + i] = v;
    };
    set(&mut params.commodity_inter_bucket_correlations, 0, 1, 0.9);
    set(&mut params.commodity_inter_bucket_correlations, 0, 2, 0.9);
    set(&mut params.commodity_inter_bucket_correlations, 1, 2, -0.9);

    let err = validate_simm_correlations_psd(&params)
        .expect_err("non-PSD commodity matrix must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("commodity_inter_bucket_correlations"),
        "error should name the offending matrix: {msg}"
    );
}

#[test]
fn psd_check_rejects_wrong_shape_commodity_matrix() {
    let mut params = base_simm_params();
    params.commodity_inter_bucket_correlations.truncate(16 * 16);
    let err = validate_simm_correlations_psd(&params)
        .expect_err("wrong-shape commodity matrix must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("commodity_inter_bucket_correlations") && msg.contains("expected"),
        "error should name the matrix and expected shape: {msg}"
    );
}

#[test]
fn psd_check_rejects_out_of_range_correlation() {
    // |ρ| > 1 is a range-check failure (validate_correlation_matrix catches
    // it before the Cholesky stage). Still routed through the PSD validator
    // so the registry rejects at load time rather than producing complex
    // sqrt downstream.
    let mut params = base_simm_params();
    params.risk_class_correlations.insert(
        ordered_pair(SimmRiskClass::InterestRate, SimmRiskClass::Equity),
        1.5,
    );
    let err = validate_simm_correlations_psd(&params).expect_err("|ρ| > 1 must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("risk_class_correlations"),
        "error should name the offending matrix: {msg}"
    );
}

#[test]
fn parse_credit_sector_number_map_rejects_negative_values() {
    // Use serde_json::json! which permits regular floats; -5.0
    // exercises the validate_non_negative call, not the finiteness
    // check.
    let val = serde_json::json!({
        "sovereign": -5.0,
    });
    let err = parse_credit_sector_number_map(&val, "simm.cq_bucket_weights")
        .expect_err("negative bucket weight must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("simm.cq_bucket_weights"),
        "error should name the offending field: {msg}"
    );
}

#[test]
fn parse_concentration_thresholds_rejects_negative() {
    let val = serde_json::json!({
        "interest_rate": -10.0,
    });
    let err = parse_concentration_thresholds(&val)
        .expect_err("negative concentration threshold must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("concentration_thresholds"),
        "error should name the offending field: {msg}"
    );
}

#[test]
fn parse_ir_tenor_correlations_rejects_out_of_range() {
    let val = serde_json::json!({
        "1y_5y": 1.5,
    });
    let err = parse_ir_tenor_correlations(&val).expect_err("|ρ| > 1 must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("ir_tenor_correlations") && msg.contains("[-1,1]"),
        "error should name the offending field and range: {msg}"
    );
}

#[test]
fn parse_ir_tenor_correlations_rejects_malformed_key() {
    // No underscore separator → parse error mentioning the
    // tenor-label-no-underscore convention.
    let val = serde_json::json!({
        "5Y": 0.5,
    });
    let err = parse_ir_tenor_correlations(&val).expect_err("malformed key must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("expected format 'tenor1_tenor2'"),
        "error should describe the expected format: {msg}"
    );
}

#[test]
fn registry_files_reject_a_foreign_schema_or_version() {
    assert!(check_envelope(None, None, "finstack_quant.margin.ccp.v1").is_ok());
    assert!(
        check_envelope(
            Some("finstack_quant.margin.ccp.v1"),
            Some(1),
            "finstack_quant.margin.ccp.v1"
        )
        .is_ok()
    );
    let schema = check_envelope(
        Some("finstack_quant.margin.simm.v1"),
        None,
        "finstack_quant.margin.ccp.v1",
    )
    .expect_err("a SIMM file must not parse as a CCP file");
    assert!(
        schema
            .to_string()
            .contains("expected \"finstack_quant.margin.ccp.v1\"")
    );
    let version = check_envelope(None, Some(2), "finstack_quant.margin.ccp.v1")
        .expect_err("a version-2 file must be rejected");
    assert!(version.to_string().contains("version 2"));
}

#[test]
fn schedule_im_rejects_implausible_default_maturity() {
    // Synthesise a minimal ScheduleImFile with a bogus
    // default_maturity_years = 1000.0 and verify the parser bails.
    let val = serde_json::json!({
        "schema": "finstack_quant.margin.schedule_im.v1",
        "version": 1,
        "entries": [{
            "ids": ["test"],
            "record": {
                "default_rate": 0.04,
                "default_asset_class": "interest_rate",
                "default_maturity_years": 1000.0,
                "mpor_days": 10,
                "bucket_boundaries_years": {
                    "short_to_medium": 2.0,
                    "medium_to_long": 5.0,
                },
                "rates": [],
            }
        }]
    });
    let err = parse_schedule_im(Some(&val))
        .expect_err("implausible default_maturity_years must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("default_maturity_years"),
        "error should name the offending field: {msg}"
    );
}

#[test]
fn v26_overlay_missing_cq_bucket_weights_is_rejected() {
    // Build a minimal v2.6-tagged record that omits cq_bucket_weights
    // entirely; the parser must reject because v2.6 requires the
    // explicit table and no fabricated fallback is permitted.
    let val = serde_json::json!({
        "schema": "finstack_quant.margin.simm.v1",
        "version": 1,
        "entries": [{
            "ids": ["v2_6"],
            "record": {
                "ir_delta_weights": { "5Y": 50.0 },
                "cnq_delta_weight": 169.0,
                "equity_delta_weight": 25.0,
                "fx_delta_weight": 8.1,
                "fx_intra_bucket_correlation": 0.5,
                "commodity_bucket_weights": {},
                "risk_class_correlations": [],
                "ir_tenor_correlations": {},
                "concentration_thresholds": {},
                "mpor_days": 10,
                "cq_bucket_weights": null
            }
        }]
    });
    let result = parse_simm(Some(&val));
    assert!(
        result.is_err(),
        "v2.6 without cq_bucket_weights must be rejected, got {result:?}"
    );
}

#[test]
fn generated_compile_time_defaults_match_embedded_json_registry() {
    use finstack_quant_core::FxHashMap;

    let file: super::wire::CollateralSchedulesFile =
        serde_json::from_str(super::embedded::COLLATERAL_SCHEDULES_PATH)
            .expect("embedded collateral_schedules.v1.json should parse");
    let mut parsed_by_class = FxHashMap::default();
    for def in file.asset_class_defaults {
        let asset_class: CollateralAssetClass =
            parse_enum("collateral asset class", &def.asset_class)
                .expect("asset class name should parse");
        assert!(
            parsed_by_class.insert(asset_class, def).is_none(),
            "duplicate asset_class_defaults entry for {asset_class}"
        );
    }

    let all_classes = [
        CollateralAssetClass::Cash,
        CollateralAssetClass::GovernmentBonds,
        CollateralAssetClass::AgencyBonds,
        CollateralAssetClass::CoveredBonds,
        CollateralAssetClass::CorporateBonds,
        CollateralAssetClass::Equity,
        CollateralAssetClass::Gold,
        CollateralAssetClass::MutualFunds,
    ];
    assert_eq!(parsed_by_class.len(), all_classes.len());

    for asset_class in all_classes {
        let generated = default_collateral_asset_class(asset_class);
        let parsed = &parsed_by_class[&asset_class];
        assert_eq!(generated.standard_haircut, parsed.standard_haircut);
        assert_eq!(generated.fx_addon, parsed.fx_addon);
        assert_eq!(generated.concentration_limit, parsed.concentration_limit);
        assert_eq!(
            asset_class.standard_haircut().expect("standard haircut"),
            parsed.standard_haircut
        );
        assert_eq!(asset_class.fx_addon().expect("fx addon"), parsed.fx_addon);
    }
}

#[test]
fn overlay_ccp_section_is_rejected() {
    let overlay = serde_json::json!({ "ccp": { "entries": [] } });
    let err = build_registry(Some(&overlay)).expect_err("ccp overlay must be rejected");
    assert!(err.to_string().contains("'ccp' is not supported"), "{err}");
}

#[test]
fn overlay_collateral_asset_class_defaults_is_rejected() {
    let overlay = serde_json::json!({
        "collateral_schedules": {
            "asset_class_defaults": [
                { "asset_class": "cash", "standard_haircut": 0.01, "fx_addon": 0.08 }
            ]
        }
    });
    let err = build_registry(Some(&overlay))
        .expect_err("collateral_schedules.asset_class_defaults overlay must be rejected");
    assert!(
        err.to_string()
            .contains("'collateral_schedules.asset_class_defaults' is not supported"),
        "{err}"
    );
}

#[test]
fn validate_simm_params_rejects_invalid_cq_intra_bucket_correlation() {
    for bad in [1.5, -1.5, f64::NAN, f64::INFINITY] {
        let mut params = base_simm_params();
        params.cq_intra_bucket_correlation = bad;
        let err = validate_simm_params(&params)
            .expect_err("out-of-range or non-finite cq_intra_bucket_correlation must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("simm.cq_intra_bucket_correlation") && msg.contains("[-1,1]"),
            "unexpected error for {bad}: {msg}"
        );
    }
}

#[test]
fn b8_cq_and_concentration_thresholds_reject_zero_and_non_positive() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut params = base_simm_params();
        params
            .cq_concentration_thresholds
            .insert(SimmCreditSector::Financial, bad);
        assert!(
            validate_simm_params(&params).is_err(),
            "cq_concentration_thresholds={bad} must be rejected"
        );
    }
    let zero_cq = serde_json::json!({ "financial": 0.0 });
    assert!(parse_cq_concentration_thresholds(&zero_cq).is_err());

    let zero_rc = serde_json::json!({ "interest_rate": 0.0 });
    assert!(parse_concentration_thresholds(&zero_rc).is_err());

    let mut simm_section =
        super::embedded::load_embedded_root().expect("embedded root loads")["simm"].clone();
    simm_section["entries"][0]["record"]["cq_concentration_thresholds"]["financial"] =
        serde_json::json!(0.0);
    let overlay = serde_json::json!({ "simm": simm_section });
    let err = build_registry(Some(&overlay))
        .expect_err("zero cq_concentration_thresholds overlay must be rejected");
    assert!(
        err.to_string().contains("cq_concentration_thresholds"),
        "expected cq_concentration_thresholds error, got: {err}"
    );
}

#[test]
fn b8_ir_inter_currency_correlation_and_missing_risk_class_pairs_validated() {
    for bad in [1.5, -1.5, f64::NAN, f64::INFINITY] {
        let mut params = base_simm_params();
        params.ir_inter_currency_correlation = bad;
        let err = validate_simm_params(&params)
            .expect_err("invalid ir_inter_currency_correlation must be rejected");
        assert!(
            err.to_string()
                .contains("simm.ir_inter_currency_correlation"),
            "{err}"
        );
    }

    // Valid negative scalar in [-1, 1] is admitted at registry validation time.
    let mut neg_params = base_simm_params();
    neg_params.ir_inter_currency_correlation = -0.75;
    validate_simm_params(&neg_params).expect("-0.75 scalar correlation passes");

    // Removing a single risk_class_correlations pair must fail both PSD and full validation.
    let mut missing_one = base_simm_params();
    missing_one.risk_class_correlations.remove(&ordered_pair(
        SimmRiskClass::InterestRate,
        SimmRiskClass::Equity,
    ));
    assert!(validate_simm_correlations_psd(&missing_one).is_err());
    assert!(validate_simm_params(&missing_one).is_err());

    // Clearing risk_class_correlations completely must fail.
    let mut empty_rc = base_simm_params();
    empty_rc.risk_class_correlations.clear();
    assert!(validate_simm_correlations_psd(&empty_rc).is_err());
    assert!(validate_simm_params(&empty_rc).is_err());
}

#[test]
fn h9_overlay_rejects_non_object_and_unknown_top_level_sections() {
    assert!(build_registry(Some(&serde_json::json!([]))).is_err());
    assert!(build_registry(Some(&serde_json::json!("bad"))).is_err());
    for bad_key in ["default", "unknown", "bogus_section"] {
        let overlay = serde_json::json!({ bad_key: {} });
        let err = build_registry(Some(&overlay))
            .expect_err("unknown top-level overlay key must be rejected");
        assert!(
            err.to_string().contains(bad_key),
            "error should name '{bad_key}': {err}"
        );
    }
}

#[test]
fn h9_defaults_and_schedule_im_validation_rejects_invalid_fields() {
    for bad_overlay in [
        serde_json::json!({ "defaults": { "defaults": { "vm": { "threshold": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "vm": { "mta": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "vm": { "rounding": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "vm": { "independent_amount": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "vm": { "settlement_lag": 3000000000_u64 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "simm": { "mpor_days": 0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "schedule": { "mpor_days": 0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "cleared": { "mpor_days": 0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "repo_haircut": { "mpor_days": 0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "simm": { "threshold": -100.0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "im": { "simm": { "mta": -1.0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "cleared_settlement": { "mta": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "cleared_settlement": { "rounding": -1.0 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "cleared_settlement": { "settlement_lag": 3000000000_u64 } } } }),
        serde_json::json!({ "defaults": { "defaults": { "currency_overrides": { "JPY": { "vm_mta": -1.0 } } } } }),
        serde_json::json!({ "defaults": { "defaults": { "currency_overrides": { "XXX_INVALID": { "vm_mta": 1.0 } } } } }),
    ] {
        assert!(
            build_registry(Some(&bad_overlay)).is_err(),
            "defaults overlay should be rejected: {bad_overlay}"
        );
    }

    for (mpor_days, default_rate, rate) in [(0, 0.04, 0.02), (10, 1.5, 0.02), (10, 0.04, 1.5)] {
        let val = serde_json::json!({
            "schema": "finstack_quant.margin.schedule_im.v1",
            "version": 1,
            "entries": [{
                "ids": ["test"],
                "record": {
                    "default_rate": default_rate,
                    "default_asset_class": "interest_rate",
                    "default_maturity_years": 5.0,
                    "mpor_days": mpor_days,
                    "bucket_boundaries_years": {
                        "short_to_medium": 2.0,
                        "medium_to_long": 5.0,
                    },
                    "rates": [
                        { "asset_class": "interest_rate", "bucket": "medium", "rate": rate }
                    ],
                }
            }]
        });
        assert!(
            parse_schedule_im(Some(&val)).is_err(),
            "schedule_im with mpor_days={mpor_days}, default_rate={default_rate}, rate={rate} must be rejected"
        );
    }
}

#[test]
fn h5_collateral_schedules_validate_combined_haircut_concentration_and_default_haircut() {
    let make_overlay_section =
        |haircut: f64, fx_addon: f64, concentration: Option<f64>, default_haircut: Option<f64>| {
            serde_json::json!({
                "schema": "finstack_quant.margin.collateral_schedules.v1",
                "version": 1,
                "entries": [{
                    "ids": ["custom"],
                    "record": {
                        "eligible": [{
                            "asset_class": "government_bonds",
                            "haircut": haircut,
                            "fx_haircut_addon": fx_addon,
                            "concentration_limit": concentration
                        }],
                        "default_haircut": default_haircut
                    }
                }]
            })
        };
    let with_defaults = |mut section: serde_json::Value| {
        section["asset_class_defaults"] = serde_json::json!([]);
        section
    };

    // Boundary 0.92 + 0.08 = 1.00 with valid concentration_limit and default_haircut passes.
    let valid_overlay = make_overlay_section(0.92, 0.08, Some(1.0), Some(0.0));
    parse_collateral_schedules(Some(&with_defaults(valid_overlay.clone())))
        .expect("boundary schedule must pass");
    build_registry(Some(&serde_json::json!({
        "collateral_schedules": valid_overlay
    })))
    .expect("boundary overlay must pass");

    // Combined haircut > 1.0, sub-ULP 1.0 + 1e-17, invalid concentration_limit, invalid default_haircut must fail.
    for (label, expected_field, overlay_section) in [
        (
            "combined 0.95 + 0.08",
            "fx_haircut_addon",
            make_overlay_section(0.95, 0.08, None, None),
        ),
        (
            "combined 1.0 + 1e-17",
            "fx_haircut_addon",
            make_overlay_section(1.0, 1e-17, None, None),
        ),
        (
            "negative concentration_limit",
            "concentration_limit",
            make_overlay_section(0.02, 0.08, Some(-0.01), None),
        ),
        (
            "excessive concentration_limit",
            "concentration_limit",
            make_overlay_section(0.02, 0.08, Some(1.01), None),
        ),
        (
            "negative default_haircut",
            "default_haircut",
            make_overlay_section(0.02, 0.08, None, Some(-0.01)),
        ),
        (
            "excessive default_haircut",
            "default_haircut",
            make_overlay_section(0.02, 0.08, None, Some(1.01)),
        ),
    ] {
        let parse_err = parse_collateral_schedules(Some(&with_defaults(overlay_section.clone())))
            .expect_err("parse_collateral_schedules must reject invalid collateral schedule");
        assert!(
            parse_err.to_string().contains(expected_field),
            "parse_collateral_schedules error for {label} must mention {expected_field}: {parse_err}"
        );
        let overlay_err = build_registry(Some(&serde_json::json!({
            "collateral_schedules": overlay_section
        })))
        .expect_err("build_registry overlay must reject invalid collateral schedule");
        assert!(
            overlay_err.to_string().contains(expected_field),
            "build_registry overlay error for {label} must mention {expected_field}: {overlay_err}"
        );
    }
}

#[test]
fn m1_fx_vega_correlation_validates_range_and_required_wire_field() {
    for bad in [1.5, -1.5, f64::NAN, f64::INFINITY] {
        let mut params = base_simm_params();
        params.fx_vega_correlation = bad;
        let err = validate_simm_params(&params)
            .expect_err("out-of-range or non-finite fx_vega_correlation must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("simm.fx_vega_correlation") && msg.contains("[-1,1]"),
            "unexpected error for {bad}: {msg}"
        );
    }

    // Valid boundary and negative scalar in [-1, 1] pass registry validation.
    for ok in [-1.0, -0.75, 0.0, 0.5, 1.0] {
        let mut params = base_simm_params();
        params.fx_vega_correlation = ok;
        validate_simm_params(&params).expect("valid fx_vega_correlation passes");
    }

    // Missing fx_vega_correlation in a SIMM overlay record must fail (required wire field).
    let mut simm_section =
        super::embedded::load_embedded_root().expect("embedded root loads")["simm"].clone();
    simm_section["entries"][0]["record"]
        .as_object_mut()
        .expect("record is object")
        .remove("fx_vega_correlation");
    let err = build_registry(Some(&serde_json::json!({ "simm": simm_section })))
        .expect_err("SIMM overlay missing fx_vega_correlation must be rejected");
    assert!(
        err.to_string().contains("fx_vega_correlation"),
        "expected missing fx_vega_correlation error, got: {err}"
    );
}
