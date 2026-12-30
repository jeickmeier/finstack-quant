//! Empirical benchmarks paired with `benchmarks/econ.mjs`. Parse the independent suites and
//! check one result before timing each estimator.

use criterion::Criterion;
use finstack_quant_econ as econ;
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::hint::black_box;

fn read<T: DeserializeOwned>(input: &Value) -> T {
    serde_json::from_value(input.clone()).expect("typed empirical input")
}
fn case(source: &str) -> Value {
    load_suite_from_str::<Value>(source)
        .expect("empirical suite")
        .cases
        .pop()
        .expect("empirical case")
}
fn measure<T>(c: &mut Criterion, name: &str, run: impl Fn() -> T, check: impl Fn(&T)) {
    check(&run());
    c.bench_function(&format!("empirical/{name}"), |b| b.iter(&run));
}

pub(super) fn studies(c: &mut Criterion) {
    let iv = case(include_str!("../../tests/golden/iv.json"));
    let controls: Vec<f64> = read(&iv["controls"]);
    let treatment: Vec<f64> = read(&iv["treatment"]);
    let outcome: Vec<f64> = read(&iv["y"]);
    let instruments: Vec<f64> = read(&iv["instruments"]);
    let spec = read(&iv["spec"]);
    measure(
        c,
        "panel_iv",
        || {
            econ::iv(
                black_box(&controls),
                &outcome,
                &treatment,
                &instruments,
                &spec,
            )
            .unwrap()
        },
        |fit| assert!((fit.fit.coefficients[1] - 2.9826314991180167).abs() < 1e-9),
    );

    let gmm = case(include_str!("../../tests/golden/gmm.json"));
    let x: Vec<f64> = read(&gmm["x"]);
    let y: Vec<f64> = read(&gmm["y"]);
    let z: Vec<f64> = read(&gmm["instruments"]);
    let spec = read(&gmm["spec"]);
    measure(
        c,
        "two_step",
        || econ::gmm(black_box(&x), &y, &z, &spec).unwrap(),
        |fit| assert!((fit.hansen_j.unwrap() - 4.181065815488679).abs() < 1e-9),
    );

    let panel = econ::StaticPanelSpec {
        data: serde_json::from_str(include_str!(
            "../../tests/golden/static_panel_grunfeld.json"
        ))
        .unwrap(),
        method: econ::StaticPanelMethod::Random,
        level: 0.95,
        covariance: None,
        effects: vec![],
    };
    measure(
        c,
        "grunfeld",
        || econ::static_panel(black_box(&panel)).unwrap(),
        |fit| assert!((fit.fit.coefficients[0] + 57.8344149).abs() < 5e-8),
    );

    let pmg = read(&case(include_str!("../../tests/golden/panel_ardl.json"))["spec"]);
    measure(
        c,
        "pmg",
        || econ::panel_ardl(black_box(&pmg)).unwrap(),
        |fit| {
            assert!(
                fit.converged
                    && (fit.long_run.as_ref().unwrap()[0] - 0.7649144741868458).abs() < 1e-7
            )
        },
    );

    let selection =
        read(&case(include_str!("../../tests/golden/limited.json"))["selection"]["spec"]);
    measure(
        c,
        "joint_selection",
        || econ::heckman(black_box(&selection)).unwrap(),
        |fit| assert_eq!(fit.selected, 328),
    );

    let q = case(include_str!("../../tests/golden/quantile.json"));
    let x: Vec<f64> = read(&q["x"]);
    let y: Vec<f64> = read(&q["y"]);
    let spec = read(&q["spec"]);
    measure(
        c,
        "three_quantiles",
        || econ::quantile(black_box(&x), &y, &spec).unwrap(),
        |fit| assert!((fit.objectives[1] - 9.007280701754386).abs() < 1e-8),
    );

    let smooth =
        load_suite_from_str::<Value>(include_str!("../../tests/golden/smooth.json")).unwrap();
    let rd = read(&smooth.cases[12]["spec"]);
    measure(
        c,
        "automatic_rd",
        || econ::discontinuity(black_box(&rd)).unwrap(),
        |fit| assert!((fit.fit.bias_corrected - 1.3616443336791613).abs() < 2e-11),
    );

    let did = case(include_str!("../../tests/golden/did.json"));
    let spec = read(
        &json!({"panel":did["spec"],"outcomes":did["y"],"treated":did["treated"],
    "method":"group_time","horizons":[-2,0,1,2],"seed":419,"draws":999,
    "sensitivity":{"relative":1.5,"smoothness":0.1}}),
    );
    measure(
        c,
        "joint_bands",
        || econ::adoption(black_box(&spec)).unwrap(),
        |fit| assert!((fit.pooled.unwrap() - 7.257936507936487).abs() < 5e-9),
    );
}
