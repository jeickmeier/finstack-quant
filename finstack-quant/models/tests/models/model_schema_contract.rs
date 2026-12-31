//! Generated model schemas describe exactly what serde writes.
//!
//! Covers the contracts with a custom wire shape: `try_from` raw/wire
//! structs, hand-written `Serialize`/`Deserialize`, nalgebra matrices (a
//! `[data, nrows, ncols]` tuple), flattened state vectors and date adapters.
//! Each value is serialized, validated against the schema the registry
//! publishes for its type (a root artifact or a `$defs` entry of one) and read
//! back for inputs. Monte Carlo examples also exercise the statistical
//! consistency checks that run on deserialization.

use finstack_quant_core::dates::Date;
use finstack_quant_models::capture::CapturedPath;
use finstack_quant_models::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingScale, TransitionMatrix,
};
use finstack_quant_models::credit::pd::MasterScale;
use finstack_quant_models::liquidity::{LiquidityProfile, lvar_bangia};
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
    if let Some(artifact) = finstack_quant_models::schema::ARTIFACTS
        .iter()
        .find(|artifact| artifact.type_name() == type_name)
    {
        return artifact.generate().expect("schema renders");
    }
    for artifact in finstack_quant_models::schema::ARTIFACTS {
        let schema = artifact.generate().expect("schema renders");
        if schema["$defs"].get(type_name).is_some() {
            return json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$ref": format!("#/$defs/{type_name}"),
                "$defs": schema["$defs"].clone(),
            });
        }
    }
    panic!("{type_name} is not published by the models registry")
}

#[test]
fn published_monte_carlo_examples_preserve_sampling_statistics() {
    use finstack_quant_models::monte_carlo::{
        estimate::Estimate, greeks::lrm::LrmGreeks, results::MonteCarloResult,
    };

    // Rounding the sample deviation and standard error independently can
    // break SE = SD / sqrt(n) even when the JSON Schema accepts both fields.
    fn restore<T: DeserializeOwned>(name: &str) {
        let schema = schema_for(name);
        let examples = schema["examples"].as_array().expect("published examples");
        assert!(!examples.is_empty(), "{name}");
        for example in examples {
            serde_json::from_value::<T>(example.clone())
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        }
    }

    restore::<Estimate>("Estimate");
    restore::<LrmGreeks>("LrmGreeks");
    restore::<MonteCarloResult>("MonteCarloResult");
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
    // Eight dated decimal yield observations across the four tenor columns.
    let rows = vec![
        vec![
            0.030377638188607312,
            0.030298834536305882,
            0.03036842439760115,
            0.031157584287606257,
        ],
        vec![
            0.030998542198559697,
            0.031043618084083274,
            0.031144996633987423,
            0.0313472254137743,
        ],
        vec![
            0.030148614152467078,
            0.030320127198640943,
            0.03042462053394423,
            0.02989201236820692,
        ],
        vec![
            0.02962461492754872,
            0.029337129454041655,
            0.02899177639459725,
            0.02909653725869276,
        ],
        vec![
            0.029086647600556667,
            0.028961277756734287,
            0.028717227433961944,
            0.028330297236370722,
        ],
        vec![
            0.029831524565171,
            0.029941389427971875,
            0.02992474706640776,
            0.02919664805738349,
        ],
        vec![
            0.031342017779314085,
            0.031135248067739166,
            0.030953682334600583,
            0.03133840223125481,
        ],
        vec![
            0.03034449842522982,
            0.030409231629219484,
            0.030540848096821015,
            0.03076657942318565,
        ],
    ];
    YieldPanel::from_rows(vec![0.5, 2.0, 5.0, 10.0], rows, Some(dates)).expect("valid panel")
}

#[test]
fn migration_contracts_validate_against_their_schemas() {
    let scale =
        RatingScale::custom(vec!["IG".into(), "HY".into(), "D".into()], Some("D")).expect("scale");
    assert_wire_matches_schema("RatingScale", &scale);
    let matrix = TransitionMatrix::new(
        scale,
        &[0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0],
        1.0,
    )
    .expect("valid matrix");
    assert_wire_matches_schema("TransitionMatrix", &matrix);
    let generator = GeneratorMatrix::from_transition_matrix(
        &matrix,
        finstack_quant_models::credit::migration::FitMode::DiagonalAdjustment,
        1e-2,
        1e-2,
    )
    .expect("generator");
    assert_wire_matches_schema("GeneratorMatrix", &generator);
    let simulator = MigrationSimulator::new(generator, 1.0).expect("simulator");
    assert_wire_matches_schema("MigrationSimulator", &simulator);
    let master = serde_json::from_str::<MasterScale>(include_str!("../data/pd_scale.json"))
        .expect("explicit master scale");
    assert_wire_matches_schema("MasterScale", &master);
}

#[test]
fn nalgebra_matrices_validate_as_data_rows_cols_tuples() {
    let panel = yield_panel();
    let wire = serde_json::to_value(&panel).expect("serialize");
    assert_eq!(wire["yields"][1], json!(8));
    assert_eq!(wire["yields"][2], json!(4));
    assert_wire_matches_schema("YieldPanel", &panel);
    assert_wire_matches_schema("YieldPca", &YieldPca::fit(&panel, "daily").expect("pca"));
    let model = DieboldLi::new(0.7308)
        .unwrap()
        .fit(&panel, "daily")
        .expect("fit");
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
fn liquidity_output_schemas_require_nullable_ratios_and_distinguish_capacity() {
    use finstack_quant_models::liquidity::{KyleLambdaModel, TradeParams, days_to_liquidate};

    let model = KyleLambdaModel::new(1.0).unwrap();
    for (schema, key, values) in [
        (
            "LvarBangiaScalar",
            "lvar_ratio",
            [0.0, -1e-16]
                .map(|var| serde_json::to_value(lvar_bangia(var, 100.0, 0.02).unwrap()).unwrap()),
        ),
        (
            "ImpactEstimate",
            "cost_bp",
            [0.0, 100.0].map(|q| {
                let trade = TradeParams::new(q, 1.0, 0.0, 100.0).unwrap();
                serde_json::to_value(model.estimate_cost(&trade).unwrap()).unwrap()
            }),
        ),
    ] {
        let validator = jsonschema::options()
            .build(&schema_for(schema))
            .expect("schema");
        for (i, mut value) in values.into_iter().enumerate() {
            assert_eq!(value[key].is_null(), i == 0);
            assert!(validator.is_valid(&value));
            value.as_object_mut().unwrap().remove(key);
            assert!(!validator.is_valid(&value));
        }
    }
    let validator = jsonschema::options()
        .build(&schema_for("LiquidationHorizon"))
        .expect("capacity schema");
    for adv in [0.0, 100.0] {
        let days = days_to_liquidate(1.0, adv, 0.5).unwrap();
        assert!(validator.is_valid(&serde_json::to_value(days).unwrap()));
    }
    assert!(!validator.is_valid(&json!({"kind": "finite"})));
    assert!(!validator.is_valid(&json!({"kind": "no_capacity", "days": 1.0})));
}

#[test]
fn liquidity_input_schemas_enforce_positive_quotes_clocks_and_coefficients() {
    let profile = json!({
        "instrument_id":"AC", "bid":1.0, "ask":1.0, "avg_daily_volume":0.0,
        "observation_days":1, "spread_volatility":{"kind":"absolute", "value":0.0},
    });
    let trade = json!({
        "quantity":-1.0, "horizon_days":1.0, "daily_volatility":0.0, "reference_price":1.0
    });
    let ac = json!({"gamma":0.0, "eta":1.0, "delta":1.0});
    for (name, wire, invalid) in [
        (
            "LiquidityProfile",
            profile,
            vec![
                ("bid", json!(0.0)),
                ("ask", json!(-1.0)),
                ("avg_daily_volume", json!(-1.0)),
                ("observation_days", json!(0)),
            ],
        ),
        (
            "TradeParams",
            trade,
            vec![
                ("horizon_days", json!(0.0)),
                ("daily_volatility", json!(-1.0)),
                ("reference_price", json!(0.0)),
            ],
        ),
        (
            "AlmgrenChrissModel",
            ac,
            vec![
                ("gamma", json!(-1.0)),
                ("eta", json!(0.0)),
                ("delta", json!(0.0)),
                ("delta", json!(1.01)),
            ],
        ),
        (
            "KyleLambdaModel",
            json!({"lambda": 0.0}),
            vec![("lambda", json!(-1.0))],
        ),
    ] {
        let validator = jsonschema::options()
            .build(&schema_for(name))
            .expect("schema");
        assert!(validator.is_valid(&wire));
        for (field, value) in invalid {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(!validator.is_valid(&bad), "{name} accepted {bad}");
        }
    }
}

#[test]
fn liquidity_profile_and_captured_path_validate_against_their_schemas() {
    let profile = LiquidityProfile::new("BOND-1", 99.5, 100.5, 1.0e6, 20, None).expect("profile");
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

    let mut path = CapturedPath::new(3);
    path.point(0.0, &[100.0, 0.04], None);
    path.point(0.25, &[101.0, 0.04], Some(1.0));
    path.settlement = Some(finstack_quant_core::money::Money::from((
        1_i64,
        finstack_quant_core::currency::Currency::USD,
    )));
    path.pv = 0.99;
    assert_wire_matches_schema("CapturedPath", &path);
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
            json!({"type": "logistic_normal", "center": 0.4, "logit_scale": 0.0, "systematic_loading": 0.4}),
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
            &RecoverySpec::logistic_normal(0.4, 0.5, correlation).expect("recovery"),
        );
        assert_wire_matches_schema(
            "LatentFactorSpec",
            &LatentFactorSpec::two_factor(0.0, 3.0, correlation).expect("factors"),
        );
    }
    assert_wire_matches_schema(
        "LatentFactorSpec",
        &LatentFactorSpec::single_factor(3.0).expect("factors"),
    );
}

#[test]
fn equity_comparison_schema_and_restoration_reject_invalid_controls() {
    use finstack_quant_models::credit::{EquityComparisonParams, ToggleExerciseModel};
    let params = EquityComparisonParams {
        paths: 1,
        steps: 4,
        asset_vol: 0.0,
        risk_free_rate: -0.01,
        horizon: 1.0,
        seed: u64::MAX,
        stream: 2,
        work_budget: 4,
    };
    let model = ToggleExerciseModel::equity_comparison(params).expect("valid comparison");
    assert_wire_matches_schema("ToggleExerciseModel", &model);
    let validator = jsonschema::options()
        .build(&schema_for("ToggleExerciseModel"))
        .expect("schema");
    let wire = serde_json::to_value(&model).expect("wire");
    for (field, invalid) in [
        ("paths", json!(0)),
        ("steps", json!(0)),
        ("asset_vol", json!(-0.1)),
        ("horizon", json!(0.0)),
        ("seed", json!(2)),
        ("stream", json!("bad")),
        ("work_budget", json!(0)),
        ("equity_discount_rate", json!(0.03)),
    ] {
        let mut invalid_wire = wire.clone();
        invalid_wire["equity_comparison"][field] = invalid;
        assert!(!validator.is_valid(&invalid_wire), "{field}");
        assert!(serde_json::from_value::<ToggleExerciseModel>(invalid_wire).is_err());
    }
}

#[test]
fn sobol_profile_and_unavailable_inference_match_wire_contracts() {
    use finstack_quant_models::monte_carlo::pricer::path_dependent::{
        SobolConstruction, SobolProfile,
    };
    use finstack_quant_models::monte_carlo::results::{MoneyEstimate, Sampling};

    let profile = SobolProfile {
        seed: u64::MAX,
        replicates: 3,
        points_per_replicate: 4,
        construction: SobolConstruction::BrownianBridge,
    };
    assert_wire_matches_schema("SobolProfile", &profile);
    let sampling = Sampling::Sobol {
        profile,
        times: vec![0.0, 0.5, 1.0],
        use_parallel: false,
        replicate_std_dev: 0.25,
    };
    assert_wire_matches_schema("Sampling", &sampling);
    let mut wire = json!({
        "mean":{"amount":"2","currency":"USD"}, "stderr":null, "ci_95":null,
        "num_paths":3, "num_simulated_paths":12, "sampling":sampling,
    });
    let result: MoneyEstimate = serde_json::from_value(wire.clone()).expect("valid Sobol wire");
    assert_wire_matches_schema("MoneyEstimate", &result);
    for key in ["sampling", "stderr", "ci_95"] {
        let mut omitted = wire.clone();
        omitted.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<MoneyEstimate>(omitted.clone()).is_err());
        assert!(
            !jsonschema::options()
                .build(&schema_for("MoneyEstimate"))
                .unwrap()
                .is_valid(&omitted)
        );
    }
    for (key, bad) in [
        ("times", json!([0.0, 0.5, 0.5])),
        ("replicate_std_dev", json!(-0.1)),
        ("use_parallel", json!(true)),
    ] {
        let mut invalid = wire.clone();
        invalid["sampling"][key] = bad;
        assert!(serde_json::from_value::<Sampling>(invalid["sampling"].clone()).is_err());
        assert!(serde_json::from_value::<MoneyEstimate>(invalid).is_err());
    }
    wire["sampling"]["profile"]["points_per_replicate"] = json!(5);
    assert!(serde_json::from_value::<MoneyEstimate>(wire).is_err());
}
