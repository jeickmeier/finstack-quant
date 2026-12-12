//! Generated model schemas describe exactly what serde writes.
//!
//! Covers the contracts with a custom wire shape: `try_from` raw/wire
//! structs, hand-written `Serialize`/`Deserialize`, nalgebra matrices (a
//! `[data, nrows, ncols]` tuple), `SmallVec` state vectors and date adapters.
//! Each value is serialized, validated against the schema the registry
//! publishes for its type (a root artifact or a `$defs` entry of one) and read
//! back.

use finstack_quant_core::dates::Date;
use finstack_quant_models::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingScale, TransitionMatrix,
};
use finstack_quant_models::credit::pd::MasterScale;
use finstack_quant_models::liquidity::{LiquidityProfile, lvar_bangia};
use finstack_quant_models::monte_carlo::paths::PathPoint;
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPanel, YieldPca};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::volatility::rough_heston::RoughHestonFourierParams;
use finstack_quant_models::volatility::svi::SviParams;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use time::Month;

/// Schema for `type_name`: its root artifact, or a `$defs` entry of any
/// registered artifact, wrapped so its local references still resolve.
fn schema_for(type_name: &str) -> Value {
    let mut nested = None;
    for artifact in finstack_quant_models::schema::ARTIFACTS {
        let schema = artifact.generate().expect("schema renders");
        if artifact.type_name() == type_name {
            return schema;
        }
        if nested.is_none() && schema["$defs"].get(type_name).is_some() {
            nested = Some(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$ref": format!("#/$defs/{type_name}"),
                "$defs": schema["$defs"].clone(),
            }));
        }
    }
    nested.unwrap_or_else(|| panic!("{type_name} is not published by the models registry"))
}

fn assert_wire_matches_schema<T: Serialize + DeserializeOwned>(type_name: &str, value: &T) {
    let wire = serde_json::to_value(value).expect("serialize");
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema_for(type_name))
        .expect("schema compiles");
    let errors: Vec<String> = validator
        .iter_errors(&wire)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{type_name}: {errors:?}\n{wire}");
    let back: T = serde_json::from_value(wire.clone()).expect("deserialize");
    assert_eq!(
        serde_json::to_value(&back).expect("reserialize"),
        wire,
        "{type_name} round trip"
    );
}

fn yield_panel() -> YieldPanel {
    let dates = (1..=8)
        .map(|day| Date::from_calendar_date(2025, Month::March, day).expect("valid date"))
        .collect();
    let rows = (0..8)
        .map(|t| {
            let t = f64::from(t);
            let level = 0.0010 * (1.3 * t).sin();
            let slope = 0.0008 * (0.7 * t + 0.4).cos();
            let curve = 0.0005 * (2.1 * t + 1.0).sin();
            [0.5_f64, 2.0, 5.0, 10.0]
                .iter()
                .map(|tenor| {
                    0.03 + level + slope * tenor / 10.0 + curve * (tenor / 5.0 - 1.0).powi(2)
                })
                .collect()
        })
        .collect();
    YieldPanel::from_rows(vec![0.5, 2.0, 5.0, 10.0], rows, Some(dates)).expect("valid panel")
}

#[test]
fn migration_contracts_validate_against_their_schemas() {
    let scale =
        RatingScale::custom(vec!["IG".into(), "HY".into(), "D".into()], None).expect("scale");
    assert_wire_matches_schema("RatingScale", &scale);
    let matrix = TransitionMatrix::new(
        scale,
        &[0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0],
        1.0,
    )
    .expect("valid matrix");
    assert_wire_matches_schema("TransitionMatrix", &matrix);
    let generator = GeneratorMatrix::from_transition_matrix(&matrix, None).expect("generator");
    assert_wire_matches_schema("GeneratorMatrix", &generator);
    let simulator = MigrationSimulator::new(generator, 1.0).expect("simulator");
    assert_wire_matches_schema("MigrationSimulator", &simulator);
    let master = MasterScale::default_calibration().expect("embedded master scale");
    assert_wire_matches_schema("MasterScale", &master);
}

#[test]
fn nalgebra_matrices_validate_as_data_rows_cols_tuples() {
    let panel = yield_panel();
    let wire = serde_json::to_value(&panel).expect("serialize");
    assert_eq!(wire["yields"][1], json!(8));
    assert_eq!(wire["yields"][2], json!(4));
    assert_wire_matches_schema("YieldPanel", &panel);
    assert_wire_matches_schema("YieldPca", &YieldPca::fit(&panel).expect("pca"));
    let model = DieboldLi::new(None).unwrap().fit(&panel).expect("fit");
    assert_wire_matches_schema("DieboldLi", &model);
}

#[test]
fn raw_parameter_wires_validate_against_their_schemas() {
    assert_wire_matches_schema(
        "HullWhiteParams",
        &HullWhiteParams::constant(0.05, 0.01).expect("params"),
    );
    assert_wire_matches_schema(
        "HullWhite1FParams",
        &HullWhite1FParams::new(0.05, 0.01, 0.03).expect("params"),
    );
    assert_wire_matches_schema(
        "RoughHestonFourierParams",
        &RoughHestonFourierParams::new(0.04, 1.5, 0.04, 0.5, -0.7, 0.1).expect("params"),
    );
    let svi: SviParams = serde_json::from_value(json!({
        "a": 0.04, "b": 0.1, "rho": -0.3, "m": 0.0, "sigma": 0.2
    }))
    .expect("svi");
    assert_wire_matches_schema("SviParams", &svi);
}

#[test]
fn bangia_ratio_is_required_and_nullable_in_the_schema() {
    for var in [0.0, -1e-16] {
        let result = lvar_bangia(var, 0.02, 0.0, 0.99, 100.0).expect("valid adjustment");
        assert_wire_matches_schema("LvarBangiaScalar", &result);
    }
    let validator = jsonschema::options()
        .build(&schema_for("LvarBangiaScalar"))
        .expect("schema compiles");
    assert!(!validator.is_valid(&json!({"var": 0.0, "spread_cost": 1.0, "lvar": -1.0})));
}

#[test]
fn liquidity_profile_and_path_point_validate_against_their_schemas() {
    let profile =
        LiquidityProfile::new("BOND-1", 100.0, 99.5, 100.5, 1.0e6, 0.02).expect("profile");
    assert_wire_matches_schema("LiquidityProfile", &profile);
    let mut unknown = serde_json::to_value(&profile).expect("serialize");
    unknown["typo"] = json!(1);
    let validator = jsonschema::options()
        .build(&schema_for("LiquidityProfile"))
        .expect("schema compiles");
    assert!(
        !validator.is_valid(&unknown),
        "unknown keys are rejected like serde"
    );
    assert!(serde_json::from_value::<LiquidityProfile>(unknown).is_err());

    let point: PathPoint = serde_json::from_value(json!({
        "step": 3, "time": 0.25, "state": [101.0, 0.04], "payoff_value": null
    }))
    .expect("path point");
    assert_wire_matches_schema("PathPoint", &point);
}

#[test]
fn checked_exposure_recovery_and_factor_schemas_reject_out_of_range_wire_values() {
    for (name, wire) in [
        (
            "EadCalculator",
            json!({"drawn": -1.0, "undrawn": 2.0, "ccf": {"ccf": 0.75}}),
        ),
        (
            "EadCalculator",
            json!({"drawn": 1.0, "undrawn": 2.0, "ccf": {"ccf": 1.1}}),
        ),
        (
            "RecoverySpec",
            json!({"type": "market_correlated", "mean_recovery": 0.4, "recovery_volatility": 0.6, "factor_correlation": 0.4}),
        ),
        (
            "LatentFactorSpec",
            json!({"type": "single_factor", "volatility": -0.1, "mean_reversion": 0.0}),
        ),
        (
            "LatentFactorSpec",
            json!({"type": "single_factor", "volatility": 0.1, "mean_reversion": -1.0}),
        ),
        (
            "LatentFactorSpec",
            json!({"type": "two_factor", "prepay_vol": 0.1, "credit_vol": 0.2, "correlation": 1.1}),
        ),
        (
            "LatentFactorSpec",
            json!({"type": "multi_factor", "num_factors": 0, "volatilities": [], "correlations": []}),
        ),
    ] {
        let validator = jsonschema::options()
            .build(&schema_for(name))
            .expect("schema");
        assert!(!validator.is_valid(&wire), "{name} accepted {wire}");
    }
    use finstack_quant_models::correlation::{LatentFactorSpec, RecoverySpec};
    use finstack_quant_models::credit::lgd::{CreditConversionFactor, EadCalculator};
    assert_wire_matches_schema(
        "EadCalculator",
        &EadCalculator::new(100.0, 20.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("exposure"),
    );
    for correlation in [-1.0, 1.0] {
        assert_wire_matches_schema(
            "RecoverySpec",
            &RecoverySpec::market_correlated(0.4, 0.5, correlation).expect("recovery"),
        );
        assert_wire_matches_schema(
            "LatentFactorSpec",
            &LatentFactorSpec::two_factor(0.0, 3.0, correlation).expect("factors"),
        );
    }
    assert_wire_matches_schema(
        "LatentFactorSpec",
        &LatentFactorSpec::single_factor(3.0, 20.0).expect("factors"),
    );
}

#[test]
fn optimal_toggle_schema_matches_constructor_bounds() {
    use finstack_quant_models::credit::ToggleExerciseModel;
    let validator = jsonschema::options()
        .build(&schema_for("ToggleExerciseModel"))
        .expect("schema");
    let model = ToggleExerciseModel::optimal(1, 0.0, -0.01, 1.0).unwrap();
    let wire = serde_json::to_value(&model).unwrap();
    assert!(validator.is_valid(&wire));
    for (field, invalid) in [
        ("nested_paths", json!(0)),
        ("asset_vol", json!(-0.1)),
        ("horizon", json!(0.0)),
    ] {
        let mut payload = wire.clone();
        payload["optimal_exercise"][field] = invalid;
        assert!(!validator.is_valid(&payload), "{field} should be rejected");
    }
}

#[test]
fn optimal_toggle_schema_and_serde_reject_the_removed_discount_rate() {
    use finstack_quant_models::credit::{OptimalToggle, ToggleExerciseModel};
    let model = ToggleExerciseModel::optimal(100, 0.3, 0.03, 1.0).expect("valid optimal toggle");
    assert_wire_matches_schema("ToggleExerciseModel", &model);
    let mut wire = serde_json::to_value(&model).expect("serialize");
    assert!(
        wire["optimal_exercise"]
            .get("equity_discount_rate")
            .is_none()
    );
    wire["optimal_exercise"]["equity_discount_rate"] = json!(1000.0);
    assert!(serde_json::from_value::<ToggleExerciseModel>(wire.clone()).is_err());
    assert!(serde_json::from_value::<OptimalToggle>(wire["optimal_exercise"].clone()).is_err());
    let validator = jsonschema::options()
        .build(&schema_for("ToggleExerciseModel"))
        .expect("schema");
    assert!(!validator.is_valid(&wire));
}
