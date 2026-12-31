//! Public Sobol pricing records for CCM-I4, independent of bridge preparation.
//!
//! Floating observations are encoded as hexadecimal bit strings. Export C0
//! before candidate implementation; compare whole records without loosening
//! the exact preparation gate or pooling QMC points as IID observations.

use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::PathRequest;
use serde::Deserialize;

use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig, SobolConstruction, SobolProfile,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::results::{MonteCarloResult, Sampling};
use finstack_quant_models::types::OptionType;
use serde_json::{Value, json};
use std::path::PathBuf;

const SEEDS: [u64; 5] = [0, 7, 13, 42, 0x1234_5678];
const DISCOUNT: f64 = 0.951229424500714;
const RATE: f64 = 0.05;
const DIVIDEND: f64 = 0.02;
const VOLATILITY: f64 = 0.20;

#[derive(Clone, Copy)]
struct Case {
    id: &'static str,
    steps: usize,
    points: usize,
    irregular: bool,
    bridge: bool,
}

const TIMING_CASES: [Case; 6] = [
    Case {
        id: "arithmetic_uniform8_points4096",
        steps: 8,
        points: 4_096,
        irregular: false,
        bridge: true,
    },
    Case {
        id: "arithmetic_uniform32_points4096",
        steps: 32,
        points: 4_096,
        irregular: false,
        bridge: true,
    },
    Case {
        id: "arithmetic_uniform40_points4096",
        steps: 40,
        points: 4_096,
        irregular: false,
        bridge: true,
    },
    Case {
        id: "arithmetic_uniform32_points16384",
        steps: 32,
        points: 16_384,
        irregular: false,
        bridge: true,
    },
    Case {
        id: "arithmetic_irregular17_points4096",
        steps: 17,
        points: 4_096,
        irregular: true,
        bridge: true,
    },
    Case {
        id: "arithmetic_uniform32_points4096_no_bridge",
        steps: 32,
        points: 4_096,
        irregular: false,
        bridge: false,
    },
];

const CAPTURE_CASE: Case = Case {
    id: "arithmetic_irregular5_points32_capture",
    steps: 5,
    points: 32,
    irregular: true,
    bridge: true,
};

// Independent Python/NumPy panel. Joe-Kuo digital nets were multiplied
// directly by binary point indices, then permuted with the documented
// prefix hashes. NormalDist quantiles and a Cholesky factor of min(s,t)
// in terminal-first order give Brownian levels, with no recursive bridge.
// GBM levels use the closed-form marginal at each time. Replicate means
// and their sample dispersion are tabulated offline for all 19 cases.
#[derive(Deserialize)]
struct Replicates {
    seed: u64,
    labels: [String; 16],
}
#[derive(Deserialize)]
struct Price {
    seed: u64,
    id: String,
    mean: f64,
    sd: f64,
}
#[derive(Deserialize, serde::Serialize)]
struct Capture {
    seed: u64,
    replicate: usize,
    point: usize,
    spot: [f64; 6],
    payoff: f64,
    pv: f64,
}
#[derive(Deserialize)]
struct Panel {
    replicates: [Replicates; 5],
    prices: [Price; 19],
    captures: Vec<Capture>,
}

fn panel() -> &'static Panel {
    static REFERENCES: std::sync::OnceLock<Panel> = std::sync::OnceLock::new();
    REFERENCES.get_or_init(|| {
        let data: Panel =
            serde_json::from_str(include_str!("../fixtures/sobol_bridge.json")).unwrap();
        assert_eq!(data.captures.len(), 160);
        data
    })
}

fn bits(value: f64) -> String {
    assert!(value.is_finite());
    format!("{:016x}", value.to_bits())
}

fn float_bits(values: &[f64]) -> Vec<String> {
    values.iter().map(|&value| bits(value)).collect()
}

fn encode_float_numbers(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => {
            Value::String(bits(number.as_f64().expect("floating JSON number")))
        }
        Value::Array(values) => {
            Value::Array(values.into_iter().map(encode_float_numbers).collect())
        }
        Value::Object(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, encode_float_numbers(value)))
                .collect(),
        ),
        other => other,
    }
}

fn money_record(value: Money) -> Value {
    let decimal = value.amount_decimal();
    json!({
        "currency": value.currency().to_string(),
        "mantissa": decimal.mantissa().to_string(),
        "scale": decimal.scale(),
        "amount_bits": bits(value.amount()),
    })
}

fn grid(case: Case) -> TimeGrid {
    if case.irregular {
        let times = match case.steps {
            5 => vec![0.0, 0.04, 0.16, 0.36, 0.64, 1.0],
            17 => vec![
                0.0,
                0.0034602076124567475,
                0.01384083044982699,
                0.031141868512110725,
                0.05536332179930796,
                0.08650519031141868,
                0.1245674740484429,
                0.1695501730103806,
                0.22145328719723184,
                0.28027681660899656,
                0.3460207612456747,
                0.4186851211072664,
                0.4982698961937716,
                0.5847750865051903,
                0.6782006920415224,
                0.7785467128027682,
                0.8858131487889274,
                1.0,
            ],
            steps => panic!("missing irregular grid with {steps} intervals"),
        };
        TimeGrid::from_times(times).expect("irregular frozen grid")
    } else {
        TimeGrid::uniform(1.0, case.steps).expect("uniform frozen grid")
    }
}

fn config(case: Case, seed: u64, capture: bool) -> PathDependentPricerConfig {
    PathDependentPricerConfig {
        num_paths: case.points,
        seed,
        use_parallel: false,
        chunk_size: 256,
        capture: capture.then(|| PathRequest::all().with_payoffs()),
        steps_per_year: 252.0,
        min_steps: 8,
        antithetic: false,
        sobol: Some(SobolProfile {
            seed,
            replicates: 16,
            points_per_replicate: case.points / 16,
            construction: if case.bridge {
                SobolConstruction::BrownianBridge
            } else {
                SobolConstruction::Chronological
            },
        }),
    }
}

fn replicate_record(points: usize, seed: u64) -> Value {
    let replicates = 16;
    let labels = &panel()
        .replicates
        .iter()
        .find(|row| row.seed == seed)
        .unwrap()
        .labels;
    json!({
        "total_dependent_points": points,
        "physical_paths": points,
        "permuted_replicates": replicates,
        "replicates": (0..replicates).map(|index| json!({
            "index": index,
            "points": points / replicates,
            "scramble_seed_hex": &labels[index],
        })).collect::<Vec<_>>(),
    })
}

fn run(
    case: Case,
    seed: u64,
    averaging: AveragingMethod,
    request: Option<PathRequest>,
) -> MonteCarloResult {
    let config = PathDependentPricerConfig {
        capture: request,
        ..config(case, seed, false)
    };
    let process =
        GbmProcess::new(GbmParams::new(RATE, DIVIDEND, VOLATILITY).expect("valid frozen GBM"));
    let payoff = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        averaging,
        (1..=case.steps).collect(),
    )
    .expect("post-step Asian fixing schedule");
    PathDependentPricer::new(config)
        .price(
            &process,
            100.0,
            grid(case),
            &payoff,
            Currency::USD,
            DISCOUNT,
        )
        .expect("supported public Sobol pricing")
}

fn check_result(result: &MonteCarloResult, case: Case, seed: u64, capture: bool) {
    let estimate = &result.estimate;
    assert_eq!(estimate.num_paths, 16);
    assert_eq!(estimate.num_simulated_paths, case.points);
    assert_eq!(estimate.mean.currency(), Currency::USD);
    assert!(estimate.mean.amount().is_finite() && estimate.mean.amount() >= 0.0);
    assert!(estimate.stderr.is_none() && estimate.ci_95.is_none() && estimate.std_dev.is_none());
    let Sampling::Sobol {
        profile,
        times,
        use_parallel,
        replicate_std_dev,
    } = &estimate.sampling
    else {
        panic!("Sobol diagnostics missing")
    };
    assert_eq!(Some(*profile), config(case, seed, capture).sobol);
    assert_eq!(times, grid(case).get_times());
    assert!(!use_parallel);
    assert!(replicate_std_dev.is_finite() && *replicate_std_dev > 0.0);
    let metadata = result.run.as_ref().expect("public run metadata");
    assert_eq!(metadata.seed, Some(seed));
    assert!(!metadata.use_parallel && !metadata.antithetic);
    assert_eq!(metadata.chunk_size, case.points / 16);
    assert_eq!(metadata.num_steps, case.steps);
    assert_eq!(result.capture.is_some(), capture);
    let summary = result
        .capture
        .as_ref()
        .and_then(|data| data.paths.as_ref())
        .and_then(|dataset| dataset.distribution.as_ref());
    assert_eq!(
        summary.map(|values| values.count),
        capture.then_some(case.points)
    );
}

fn observation(case: Case, seed: u64, averaging: AveragingMethod, capture: bool) -> Value {
    let request = capture.then(|| PathRequest::all().with_payoffs());
    let result = run(case, seed, averaging, request);
    let expected = panel()
        .prices
        .iter()
        .find(|row| row.seed == seed && row.id == case.id)
        .expect("case and seed in pricing panel");
    // Binary64 roundoff budget for the independent normal transform,
    // matrix factorization and incremental versus direct GBM evolution.
    assert!(
        (result.estimate.mean.amount() - expected.mean).abs() < 1e-12,
        "{} seed {seed}, mean {}, reference {}",
        case.id,
        result.estimate.mean.amount(),
        expected.mean
    );
    assert!(
        matches!(result.estimate.sampling,Sampling::Sobol{replicate_std_dev,..} if (replicate_std_dev-expected.sd).abs()<1e-12)
    );
    check_result(&result, case, seed, capture);
    result_record(case, seed, averaging, capture, &result)
}

fn result_record(
    case: Case,
    seed: u64,
    averaging: AveragingMethod,
    capture: bool,
    result: &MonteCarloResult,
) -> Value {
    let time_grid = grid(case);
    let dts: Vec<f64> = (0..case.steps)
        .map(|step| time_grid.get_dt(step).unwrap())
        .collect();
    let mut record = json!({
        "case_id": format!("sobol_bridge_price/{}", case.id),
        "seed_hex": format!("{seed:016x}"),
        "grid": { "constructor": if case.irregular { "from_times_i_squared" } else { "uniform" },
            "steps": case.steps, "factors": 1, "sobol_dimension": case.steps,
            "times_bits": float_bits(time_grid.get_times()), "dts_bits": float_bits(&dts) },
        "config": { "num_paths": case.points, "use_parallel": false, "chunk_size": 256,
            "capture": config(case, seed, capture).capture,
            "steps_per_year_bits": bits(252.0), "min_steps": 8, "sobol": config(case, seed, capture).sobol,
            "antithetic": false },
        "process": { "type": "gbm", "spot_bits": bits(100.0), "rate_bits": bits(RATE),
            "dividend_bits": bits(DIVIDEND), "volatility_bits": bits(VOLATILITY),
            "drift_schedule": null },
        "payoff": { "type": "asian", "option_type": "call", "averaging": averaging.to_string(),
            "strike_bits": bits(100.0), "quantity_bits": bits(1.0),
            "fixing_steps": (1..=case.steps).collect::<Vec<_>>(),
            "fixing_multipliers_bits": vec![bits(1.0); case.steps],
            "history": { "count": 0, "sum_bits": bits(0.0), "log_sum_bits": bits(0.0) } },
        "discount_bits": bits(DISCOUNT),
        "qmc_counts": replicate_record(case.points, seed),
        "result": encode_float_numbers(serde_json::to_value(result).expect("serialize full result")),
        "money_exact": { "mean": money_record(result.estimate.mean) },
        "comparison_policy": "exact_complete_record_same_target",
    });
    if capture {
        record["independent_direct_reference"] = check_captured_reference(result, case, seed);
    }
    record
}

fn check_captured_reference(result: &MonteCarloResult, case: Case, seed: u64) -> Value {
    let paths = result.capture.as_ref().unwrap().paths.as_ref().unwrap();
    assert_eq!(paths.num_paths_total, case.points);
    assert_eq!(paths.paths.len(), case.points);
    let reference: Vec<_> = panel()
        .captures
        .iter()
        .filter(|row| row.seed == seed)
        .collect();
    assert_eq!(reference.len(), case.points);

    // Check exact delivery parity separately from the independently
    // evaluated Cholesky panel. Sampling the whole population must retain
    // every state, payment, event and PV bit from all-path capture.
    let sampled = run(
        case,
        seed,
        AveragingMethod::Arithmetic,
        Some(PathRequest::sample(32, 7).with_payoffs()),
    );
    let selected = sampled.capture.as_ref().unwrap().paths.as_ref().unwrap();
    assert_eq!(selected.paths.len(), case.points);
    assert_eq!(
        encode_float_numbers(serde_json::to_value(&paths.paths).unwrap()),
        encode_float_numbers(serde_json::to_value(&selected.paths).unwrap())
    );

    let time_grid = grid(case);
    for (id, (path, row)) in paths.paths.iter().zip(&reference).enumerate() {
        assert_eq!(path.path_id, id);
        assert_eq!(path.replicate, Some(row.replicate));
        assert_eq!(path.point_index, Some(row.point));
        assert_eq!(path.times, time_grid.get_times());
        assert_eq!(path.states.len(), row.spot.len());
        for (&observed, expected) in path.states.iter().zip(row.spot) {
            assert!(
                (observed - expected).abs() < 1e-12,
                "seed {seed}, path {id}, expected {expected}, got {observed}"
            );
        }
        assert_eq!(path.payoffs.len(), 6);
        assert_eq!(path.payoffs[..5], [None; 5]);
        assert!((path.payoffs[5].expect("terminal payoff") - row.payoff).abs() < 1e-12);
        assert!((path.pv - row.pv).abs() < 1e-12);
    }
    json!({"kind":"independent_cholesky_gbm","exact_capture_delivery_parity":true,"paths":reference})
}

fn price_records() -> Vec<Value> {
    let mut records = Vec::new();
    for case in TIMING_CASES {
        records.push(observation(case, 42, AveragingMethod::Arithmetic, false));
    }
    for case in [TIMING_CASES[1], TIMING_CASES[4]] {
        for seed in SEEDS.into_iter().filter(|&seed| seed != 42) {
            records.push(observation(case, seed, AveragingMethod::Arithmetic, false));
        }
    }
    records
}

fn capture_records() -> Vec<Value> {
    SEEDS
        .into_iter()
        .map(|seed| observation(CAPTURE_CASE, seed, AveragingMethod::Arithmetic, true))
        .collect()
}

fn geometric_accuracy_records() -> Vec<Value> {
    let case = Case {
        id: "geometric_irregular17_points16384_accuracy",
        points: 16_384,
        ..TIMING_CASES[4]
    };
    // QuantLib 1.43 Black formula on the joint Gaussian log-average
    // over the seventeen fixed dates above, discounted one year at 5%.
    let reference = 3.661639430177829;
    SEEDS
        .into_iter()
        .map(|seed| {
            let result = run(case, seed, AveragingMethod::Geometric, None);
            check_result(&result, case, seed, false);
            let error = (result.estimate.mean.amount() - reference).abs();
            // Absolute price tolerance for this fixed-seed numerical panel.
            let bound = 0.025;
            assert!(
                error < bound,
                "seed {seed}: geometric error {error} >= absolute bound {bound}"
            );
            let mut record = result_record(case, seed, AveragingMethod::Geometric, false, &result);
            record["accuracy"] = json!({ "reference_kind": "exact_discrete_geometric_asian",
            "reference_bits": bits(reference), "absolute_error_bits": bits(error),
            "bound_bits": bits(bound), "absolute_bias_bits": bits(0.0),
            "gate": "strict_fixed_absolute_error" });
            record
        })
        .collect()
}

fn european_accuracy_record() -> Value {
    let case = Case {
        id: "european_uniform16_points16384_accuracy",
        steps: 16,
        points: 16_384,
        irregular: false,
        bridge: true,
    };
    let process =
        GbmProcess::new(GbmParams::new(RATE, 0.0, VOLATILITY).expect("existing European fixture"));
    let payoff = European::new(OptionType::Call, 100.0, 1.0, case.steps).expect("valid payoff");
    let result = PathDependentPricer::new(config(case, 42, false))
        .price(
            &process,
            100.0,
            grid(case),
            &payoff,
            Currency::USD,
            DISCOUNT,
        )
        .expect("existing European QMC control");
    check_result(&result, case, 42, false);
    // QuantLib 1.43, spot and strike 100, rate 5%, sigma 20%, no dividends.
    let reference = 10.450583572185565;
    let error = (result.estimate.mean.amount() - reference).abs();
    assert!(error < 0.025);
    let time_grid = grid(case);
    let dts: Vec<f64> = (0..case.steps)
        .map(|step| time_grid.get_dt(step).unwrap())
        .collect();
    json!({ "case_id": case.id, "seed_hex": format!("{:016x}", 42),
        "grid": { "constructor": "uniform", "steps": case.steps,
            "times_bits": float_bits(time_grid.get_times()), "dts_bits": float_bits(&dts),
            "factors": 1, "sobol_dimension": case.steps },
        "config": { "num_paths": case.points, "use_parallel": false, "chunk_size": 256,
            "capture": null,
            "steps_per_year_bits": bits(252.0), "min_steps": 8, "sobol": config(case, 42, false).sobol,
            "antithetic": false },
        "process": { "type": "gbm", "spot_bits": bits(100.0), "rate_bits": bits(RATE),
            "dividend_bits": bits(0.0), "volatility_bits": bits(VOLATILITY), "drift_schedule": null },
        "payoff": { "type": "european", "option_type": "call", "strike_bits": bits(100.0),
            "quantity_bits": bits(1.0), "maturity_step": case.steps },
        "discount_bits": bits(DISCOUNT),
        "reference_kind": "existing_black_scholes_qmc_gate", "reference_bits": bits(reference),
        "absolute_error_bits": bits(error), "bound_bits": bits(0.025), "qmc_counts": replicate_record(case.points, 42),
        "result": encode_float_numbers(serde_json::to_value(&result).expect("serialize European result")),
        "money_exact": { "mean": money_record(result.estimate.mean) } })
}

fn error_records() -> Vec<Value> {
    let process = GbmProcess::new(GbmParams::new(RATE, DIVIDEND, VOLATILITY).expect("GBM"));
    let mut records = Vec::new();
    for kind in [
        "parallel",
        "antithetic",
        "dimension_41",
        "one_point",
        "zero_chunk",
        "zero_capture_sample",
    ] {
        let mut case = TIMING_CASES[1];
        let mut configured = config(case, 42, false);
        match kind {
            "parallel" => configured.use_parallel = true,
            "antithetic" => configured.antithetic = true,
            "dimension_41" => case.steps = 41,
            "one_point" => configured.num_paths = 1,
            "zero_chunk" => configured.chunk_size = 0,
            "zero_capture_sample" => configured.capture = Some(PathRequest::sample(0, 42)),
            _ => unreachable!("enumerated error fixture"),
        }
        let payoff = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            (1..=case.steps).collect(),
        )
        .expect("payoff");
        let error = PathDependentPricer::new(configured)
            .price(
                &process,
                100.0,
                grid(case),
                &payoff,
                Currency::USD,
                DISCOUNT,
            )
            .expect_err("unsupported execution must fail before simulation");
        assert!(matches!(&error, Error::Validation(_)));
        records.push(
            json!({ "case_id": kind, "error_variant": "Validation", "message": error.to_string() }),
        );
    }
    records
}

#[test]
fn brownian_bridge_public_pricing_reference_panel() {
    assert_eq!(price_records().len(), 14);
}

#[test]
fn brownian_bridge_direct_capture_and_equal_replicate_panel() {
    assert_eq!(capture_records().len(), SEEDS.len());
}

#[test]
fn brownian_bridge_exact_geometric_and_european_accuracy() {
    assert_eq!(geometric_accuracy_records().len(), SEEDS.len());
    european_accuracy_record();
}

#[test]
fn brownian_bridge_public_capability_errors() {
    assert_eq!(error_records().len(), 6);
}

#[test]
#[ignore = "CCM numerical export; set CCM_MODELS_EXPORT_DIR to a new revision-specific directory"]
fn export_brownian_bridge_reference() {
    let directory =
        PathBuf::from(std::env::var_os("CCM_MODELS_EXPORT_DIR").expect("CCM_MODELS_EXPORT_DIR"));
    std::fs::create_dir_all(&directory).expect("create CCM export directory");
    let record = json!({ "schema": "ccm-models-brownian-bridge-v1",
        "comparison": "exact whole-record values on the same target; no tolerance relaxation after C0",
        "price_records": price_records(), "capture_records": capture_records(),
        "geometric_accuracy_records": geometric_accuracy_records(),
        "european_accuracy_record": european_accuracy_record(), "required_errors": error_records() });
    let path = directory.join("brownian-bridge-reference.json");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("new revision-specific export; never overwrite historical records");
    serde_json::to_writer_pretty(file, &record).expect("write CCM reference");
    println!("CCM Brownian bridge reference: {}", path.display());
}
