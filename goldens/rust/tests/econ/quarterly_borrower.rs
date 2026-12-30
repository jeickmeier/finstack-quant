//! The quarterly borrower study's nowcast and guided macro path, against NumPy.

use finstack_quant_econ::{
    ConditionalVarSpec, InitialMoments, NowcastSpec, Scenario, conditional_var, nowcast,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Expected {
    errors: usize,
    bridge_mean: Vec<f64>,
    bridge_covariance: Vec<f64>,
    lags: usize,
    innovations: Vec<f64>,
    base_mean: Vec<f64>,
    downside_mean: Vec<f64>,
}

#[derive(Deserialize)]
struct PathInputs {
    names: Vec<String>,
    history: Vec<(i32, Vec<f64>)>,
    current: i32,
    end: i32,
    max_lags: usize,
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
struct Case {
    nowcast: NowcastSpec,
    conditional_var: PathInputs,
    expected: Expected,
}

fn compare(got: &[f64], want: &[f64], tolerance: f64) {
    assert_eq!(got.len(), want.len());
    for (i, (a, b)) in got.iter().zip(want).enumerate() {
        assert!((a - b).abs() <= tolerance, "coordinate {i}: {a} vs {b}");
    }
}

#[test]
fn september_bridge_and_guided_path_match_numpy_least_squares() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/quarterly_borrower.json"))
            .unwrap();
    assert_eq!(suite.cases.len(), 1);
    for Case {
        nowcast: spec,
        conditional_var: inputs,
        expected,
    } in suite.cases
    {
        let bridge = nowcast(&spec).unwrap();
        assert_eq!(bridge.errors, expected.errors);
        let mean: Vec<f64> = bridge.means.into_iter().map(Option::unwrap).collect();
        let covariance = bridge.covariance.unwrap();
        compare(&mean, &expected.bridge_mean, 1e-12);
        compare(&covariance, &expected.bridge_covariance, 1e-14);

        let fit = conditional_var(&ConditionalVarSpec {
            names: inputs.names,
            history: inputs.history,
            initial: Some(InitialMoments { mean, covariance }),
            current: inputs.current,
            end: inputs.end,
            max_lags: inputs.max_lags,
            scenarios: inputs.scenarios,
        })
        .unwrap();
        assert!(fit.warnings.is_empty());
        let [base, downside] = fit.paths.as_slice() else {
            panic!("expected a base and a downside path");
        };
        assert_eq!(
            (base.name.as_str(), downside.name.as_str()),
            ("base", "downside")
        );
        assert_eq!(base.lags, expected.lags);
        compare(&base.innovations, &expected.innovations, 1e-12);
        compare(&base.mean, &expected.base_mean, 1e-12);
        compare(&downside.mean, &expected.downside_mean, 1e-12);
    }
}
