//! Tests for the path-dependent arms of [`simulate_paths`]: `lmm`,
//! `rough_bergomi`, `rough_heston` and `cheyette_rough`, and the fractional
//! noise choice.

use super::super::*;
use super::core::{
    assert_mean, assert_paths, engine_states, error_message, mean_var, spec, terminal,
};
use crate::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
use crate::monte_carlo::process::cheyette_rough::BaseVolatility;
use crate::monte_carlo::process::cheyette_rough::CheyetteRoughVolParams;
use crate::monte_carlo::process::lmm::LmmParams;
use crate::monte_carlo::process::rough_bergomi::RoughBergomiParams;
use crate::monte_carlo::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
use crate::volatility::heston::HestonParams;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;

/// Steps of the shared uniform grid on `[0, 1]`; `0.5` is a grid time, as the
/// LMM fixture needs.
const STEPS: usize = 8;

fn hurst() -> HurstExponent {
    HurstExponent::new(0.1).unwrap()
}

/// Three semi-annual forwards fixing at 0.5, 1.0 and 1.5, two factors.
fn lmm_params() -> LmmParams {
    LmmParams {
        num_forwards: 3,
        num_factors: 2,
        tenors: vec![0.5, 1.0, 1.5, 2.0],
        accrual_factors: vec![0.5, 0.5, 0.5],
        displacements: vec![0.005, 0.005, 0.005],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.15, 0.05, 0.0],
            [0.12, 0.08, 0.0],
            [0.10, 0.10, 0.0],
        ]],
        initial_forwards: vec![0.03, 0.032, 0.034],
    }
}

fn rough_bergomi_params() -> RoughBergomiParams {
    let xi = ForwardVarianceCurve::from_points(&[(0.0, 0.04), (1.0, 0.05)]).unwrap();
    RoughBergomiParams::new(0.03, 0.01, hurst(), 1.2, -0.7, xi).unwrap()
}

fn rough_heston_params() -> RoughHestonParams {
    RoughHestonParams::new(
        0.03,
        0.01,
        hurst(),
        HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
    )
    .expect("valid rough model")
}

fn cheyette_params() -> CheyetteRoughVolParams {
    CheyetteRoughVolParams::new(
        0.03,
        BaseVolatility::flat(0.005).unwrap(),
        hurst(),
        1.5,
        -0.5,
        &[(0.0, 0.02), (10.0, 0.03)],
    )
    .unwrap()
}

/// Every path-dependent process with a valid initial state, in
/// `ProcessSpec` order.
fn processes() -> Vec<(ProcessSpec, Vec<f64>)> {
    vec![
        (ProcessSpec::Lmm(lmm_params()), vec![]),
        (
            ProcessSpec::RoughBergomi(rough_bergomi_params()),
            vec![100.0],
        ),
        (ProcessSpec::RoughHeston(rough_heston_params()), vec![100.0]),
        (
            ProcessSpec::CheyetteRough(cheyette_params()),
            vec![0.0, 0.0],
        ),
    ]
}

fn small_specs() -> Vec<PathSimulationSpec> {
    let mut specs = Vec::new();
    for (process, x0) in processes() {
        let mut s = spec(process, &x0, STEPS);
        s.num_paths = 7;
        specs.push(s);
    }
    specs
}

fn label(spec: &PathSimulationSpec) -> String {
    format!("{} + {:?}", spec.process.tag(), spec.scheme)
}

// ---------------------------------------------------------------------------
// Shape, names, determinism, wire format
// ---------------------------------------------------------------------------

#[test]
fn tags_shapes_and_factor_names_follow_the_state_layout() {
    let expected: [(&str, &[&str]); 4] = [
        ("lmm", &["forward_0", "forward_1", "forward_2"]),
        ("rough_bergomi", &["spot"]),
        ("rough_heston", &["spot", "variance"]),
        ("cheyette_rough", &["x", "y"]),
    ];
    for ((process, x0), (tag, names)) in processes().into_iter().zip(expected) {
        assert_eq!(serde_json::to_value(&process).unwrap()["type"], tag);
        assert_eq!(process.tag(), tag);
        let mut opening = x0.clone();
        if matches!(process, ProcessSpec::Lmm(_)) {
            opening = vec![0.03, 0.032, 0.034];
        }
        if let ProcessSpec::RoughHeston(params) = &process {
            opening.push(params.model.get_v0());
        }
        let mut s = spec(process, &x0, STEPS);
        let dim = opening.len();
        s.num_paths = 5;
        for antithetic in [false, true] {
            s.antithetic = antithetic;
            let out = simulate_paths(&s).unwrap();
            let stored = if antithetic { 10 } else { 5 };
            assert_eq!(out.factor_names, names, "{tag}");
            assert_eq!(out.dim, dim, "{tag}");
            assert_eq!(out.num_paths, 5);
            assert_eq!(out.num_simulated_paths, stored);
            assert_eq!(out.times.len(), STEPS + 1);
            assert_eq!(out.values.len(), stored * (STEPS + 1) * dim);
            for path in out.values.chunks((STEPS + 1) * dim) {
                assert_eq!(path[..dim], opening[..], "{tag}");
            }
        }
    }
}

#[test]
fn same_spec_reproduces_and_a_new_seed_differs() {
    for s in small_specs() {
        let first = simulate_paths(&s).unwrap();
        assert_eq!(
            first.values,
            simulate_paths(&s).unwrap().values,
            "{}",
            label(&s)
        );
        let mut reseeded = s.clone();
        reseeded.seed += 1;
        assert_ne!(
            first.values,
            simulate_paths(&reseeded).unwrap().values,
            "{}",
            label(&s)
        );
    }
}

#[test]
fn serial_and_parallel_runs_are_identical() {
    for mut s in small_specs() {
        for antithetic in [false, true] {
            s.antithetic = antithetic;
            assert_eq!(
                simulate_paths(&s).unwrap().values,
                simulate_paths(&PathSimulationSpec {
                    use_parallel: true,
                    ..s.clone()
                })
                .unwrap()
                .values,
                "{}",
                label(&s)
            );
        }
    }
}

#[test]
fn stream_values_do_not_depend_on_the_number_of_streams_or_on_pairing() {
    for few in small_specs() {
        let mut many = few.clone();
        many.num_paths = 12;
        let (few_out, many_out) = (
            simulate_paths(&few).unwrap(),
            simulate_paths(&many).unwrap(),
        );
        assert_eq!(
            few_out.values,
            many_out.values[..few_out.values.len()],
            "{}",
            label(&few)
        );

        // The first leg of every antithetic pair is the unpaired stream.
        let mut paired = few.clone();
        paired.antithetic = true;
        let paired_out = simulate_paths(&paired).unwrap();
        let path_len = few_out.times.len() * few_out.dim;
        for (stream, path) in few_out.values.chunks(path_len).enumerate() {
            let start = 2 * stream * path_len;
            assert_eq!(
                path,
                &paired_out.values[start..start + path_len],
                "{}",
                label(&few)
            );
            assert_ne!(
                path,
                &paired_out.values[start + path_len..start + 2 * path_len],
                "{}",
                label(&few)
            );
        }
    }
}

#[test]
fn specs_round_trip_through_json_without_changing_the_paths() {
    for s in small_specs() {
        let json = serde_json::to_string(&s).unwrap();
        let restored: PathSimulationSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(
            simulate_paths(&s).unwrap().values,
            simulate_paths(&restored).unwrap().values,
            "{json}"
        );
    }
}

#[test]
fn json_specs_need_every_curve_and_reject_unknown_fields() {
    let parse = |process: serde_json::Value| {
        serde_json::from_value::<PathSimulationSpec>(serde_json::json!({
            "process": process,
            "initial_state": [100.0], "antithetic":false, "use_parallel":false, "scheme":"rough_bergomi_euler",
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
            "num_paths": 2,
            "seed": "1",
        }))
    };
    let tagged = |process: &ProcessSpec| serde_json::to_value(process).unwrap();

    let bergomi = tagged(&ProcessSpec::RoughBergomi(rough_bergomi_params()));
    assert_eq!(bergomi["hurst"], serde_json::json!({"h": 0.1}));
    assert!(parse(bergomi.clone()).is_ok());
    // The forward variance curve has no default.
    let mut missing = bergomi.clone();
    missing.as_object_mut().unwrap().remove("xi");
    assert!(parse(missing).is_err());
    let mut cheyette = tagged(&ProcessSpec::CheyetteRough(cheyette_params()));
    assert_eq!(
        cheyette["sigma_base"]["amplitudes"],
        serde_json::json!([[0.0, 0.005]])
    );
    assert!(parse(cheyette.clone()).is_ok());
    cheyette["sigma_base"] = bergomi["xi"].clone();
    assert!(parse(cheyette).is_err());
    let mut bad_hurst = bergomi;
    bad_hurst["hurst"]["h"] = serde_json::json!(1.5);
    assert!(parse(bad_hurst).is_err());

    for (process, _) in processes() {
        let mut value = tagged(&process);
        value["unknown"] = serde_json::json!(1.0);
        assert!(parse(value).is_err(), "{}", process.tag());
    }
}

// ---------------------------------------------------------------------------
// Agreement with the production drivers
// ---------------------------------------------------------------------------

/// Force the serial driver to reuse one scratch allocation for consecutive
/// streams. Independent V8 Bergomi and Cheyette references use Random123 Philox4x32-10 with
/// 52-bit midpoint Box-Muller triples, direct RL row integrals and frozen Gaussian transitions.
/// Absolute bounds cover floating-point and platform libm rounding.
#[test]
fn consecutive_paths_reset_volterra_state_and_history() {
    let cheyette = CheyetteRoughVolParams::new(
        0.03,
        BaseVolatility::flat(0.005).unwrap(),
        hurst(),
        1.5,
        -0.3,
        &[(0.0, 0.02), (10., 0.03)],
    )
    .unwrap();
    let bergomi = RoughBergomiParams::new(
        0.05,
        0.02,
        hurst(),
        1.9,
        -0.9,
        ForwardVarianceCurve::flat(0.04).unwrap(),
    )
    .unwrap();
    let heston = RoughHestonParams::new(0.05, 0.02, hurst(), rough_heston_params().model).unwrap();
    for (process, initial_state, expiry, num_steps, expected, tol) in [
        (
            ProcessSpec::CheyetteRough(cheyette),
            vec![0., 0.],
            0.02,
            2,
            vec![
                0.,
                0.,
                -0.0003159659645357911,
                2.4992501499775027e-7,
                -0.000949802878439786,
                4.387494026556902e-7,
                0.,
                0.,
                0.0002426522447689507,
                2.4992501499775027e-7,
                0.00007870489514172688,
                3.561988501552622e-7,
            ],
            1e-15,
        ),
        (
            ProcessSpec::RoughBergomi(bergomi),
            vec![100.],
            0.02,
            2,
            vec![
                100.,
                100.36022952852176,
                99.04831563937778,
                100.,
                100.64499670720868,
                97.92709854682255,
            ],
            1e-12,
        ),
        (
            ProcessSpec::RoughHeston(heston),
            vec![100.],
            0.05,
            5,
            vec![
                100.0,
                0.04,
                98.28435814479646,
                0.04273439750481906,
                99.07367968174917,
                0.012924464499506228,
                96.46539645111709,
                0.06403988866971869,
                99.12866532005428,
                0.07272706034027959,
                97.64078817372373,
                0.14943689565344828,
                100.0,
                0.04,
                100.61887448029366,
                0.019210957756708745,
                103.92346313656324,
                0.00981737527090322,
                105.25098394120033,
                0.0,
                105.76528806296884,
                0.0,
                106.24861254774703,
                0.0,
            ],
            1e-12,
        ),
    ] {
        let request = PathSimulationSpec {
            scheme: process.scheme(),
            process,
            initial_state,
            time_grid: TimeGridSpec::Uniform { expiry, num_steps },
            num_paths: 2,
            seed: 42,
            antithetic: false,
            use_parallel: false,
        };
        let out = simulate_paths(&request).unwrap();
        assert_eq!(out.values.len(), expected.len());
        for (actual, target) in out.values.iter().zip(expected) {
            assert!(
                (actual - target).abs() < tol,
                "{}: {actual} vs {target}",
                request.process.tag()
            );
        }
    }
}

/// Offline Random123 (V8 BigInt), direct-power RL rows, sampled variances and chronological triples.
#[test]
fn rough_bergomi_streams_match_independent_volterra_paths() {
    let mut s = spec(
        ProcessSpec::RoughBergomi(rough_bergomi_params()),
        &[100.0],
        12,
    );
    s.time_grid = TimeGridSpec::Uniform {
        expiry: 0.75,
        num_steps: 12,
    };
    s.num_paths = 6;
    s.seed = 77;
    let out = simulate_paths(&s).unwrap();
    assert_paths(&out, include_str!("references/bergomi.txt"));
}

/// NumPy two-factor displaced terminal-measure predictor-corrector paths.
#[test]
fn lmm_streams_match_independent_terminal_measure_paths() {
    let mut s = spec(ProcessSpec::Lmm(lmm_params()), &[], STEPS);
    s.num_paths = 5;
    let out = simulate_paths(&s).unwrap();
    assert_paths(&out, include_str!("references/lmm.txt"));
}

/// Both routes prepare the hybrid kernel from the exact simulation knots.
#[test]
fn rough_heston_streams_match_the_engine() {
    let mut s = spec(ProcessSpec::RoughHeston(rough_heston_params()), &[100.0], 6);
    s.num_paths = 8;
    let process = RoughHestonProcess::new(rough_heston_params());
    let grid = s.time_grid.build().unwrap();
    let scheme = RoughHestonHybrid::new(grid.get_times(), &process).unwrap();
    assert_eq!(
        simulate_paths(&s).unwrap().values,
        engine_states(&process, &scheme, &[100.0, 0.04], 8)
    );
}

// ---------------------------------------------------------------------------
// Model properties
// ---------------------------------------------------------------------------

const N: usize = 20_000;

/// The left-point log-Euler step makes the discounted spot an exact
/// martingale on the sampled grid. The step variance depends only on
/// earlier normals.
#[test]
fn rough_bergomi_spot_recovers_the_forward() {
    for antithetic in [false, true] {
        let mut s = spec(
            ProcessSpec::RoughBergomi(rough_bergomi_params()),
            &[100.0],
            STEPS,
        );
        s.num_paths = N;

        s.antithetic = antithetic;
        let out = simulate_paths(&s).unwrap();
        assert!(out.values.iter().all(|spot| *spot > 0.0));
        let spots = terminal(&out, 0);
        // Each leg separately has N independent draws and the same forward.
        let primary: Vec<_> = spots.iter().copied().step_by(2).collect();
        let partner: Vec<_> = spots.iter().copied().skip(1).step_by(2).collect();
        if antithetic {
            assert_mean(&partner, 102.02013400267558, "rough Bergomi antithetic leg");
        }
        assert_mean(
            if antithetic { &primary } else { &spots },
            102.02013400267558,
            &format!("rough Bergomi forward, antithetic {antithetic}"),
        );
    }
}

#[test]
fn rough_heston_variance_is_non_negative_and_spot_recovers_the_forward() {
    for rho in [-0.7, 0.6] {
        let params = RoughHestonParams::new(
            0.03,
            0.01,
            hurst(),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, rho).unwrap(),
        )
        .unwrap();
        let mut s = spec(ProcessSpec::RoughHeston(params), &[100.0], 16);
        s.num_paths = N;
        let out = simulate_paths(&s).unwrap();
        for state in out.values.chunks(2) {
            assert!(state[0] > 0.0 && state[1] >= 0.0, "{state:?}");
        }
        assert_mean(
            &terminal(&out, 0),
            102.02013400267558,
            &format!("rough Heston forward, rho {rho}"),
        );
    }
}

/// Under the terminal measure the last forward is a martingale, displaced
/// forwards stay positive, and a forward is frozen from its fixing date.
#[test]
fn lmm_forwards_fix_stay_positive_and_the_last_is_a_martingale() {
    let params = lmm_params();
    let mut s = spec(ProcessSpec::Lmm(params), &[], STEPS);
    s.num_paths = N;
    let out = simulate_paths(&s).unwrap();
    let fixing_step = STEPS / 2;
    for path in out.values.chunks((STEPS + 1) * 3) {
        for state in path.chunks(3) {
            assert!(state.iter().all(|forward| *forward > -0.005));
        }
        let fixed = path[fixing_step * 3];
        assert_ne!(fixed, 0.03);
        for step in fixing_step..=STEPS {
            assert_eq!(path[step * 3], fixed);
        }
    }
    assert_mean(&terminal(&out, 2), 0.034, "last LMM forward");
    let (_, var) = mean_var(&terminal(&out, 2));
    assert!(var > 0.0);
}

/// Squared amplitude has mean 0.000025 at every node. Independent continuous
/// integration against the exponential kernel gives the one-year y mean.
#[test]
fn cheyette_rough_accumulated_variance_has_the_compensated_mean() {
    {
        let expected = 2.4264777673229703e-5;
        let mut s = spec(
            ProcessSpec::CheyetteRough(cheyette_params()),
            &[0.0, 0.0],
            STEPS,
        );
        s.num_paths = N;

        let out = simulate_paths(&s).unwrap();
        assert!(out.values.iter().all(|value| value.is_finite()));
        for state in out.values.chunks(2) {
            assert!(state[1] >= 0.0);
        }
        assert_mean(&terminal(&out, 1), expected, "Cheyette y");
        let (_, var_x) = mean_var(&terminal(&out, 0));
        assert!(var_x > 0.0);
    }
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

#[test]
fn reject_unrelated_schemes() {
    for (process, x0) in processes() {
        for scheme in [SchemeSpec::Exact, SchemeSpec::LogEuler, SchemeSpec::Qe] {
            let mut s = spec(process.clone(), &x0, STEPS);
            s.num_paths = 2;
            s.scheme = scheme;
            let message = error_message(&s);
            assert!(
                message.contains("is not available for process")
                    && message.contains(s.process.tag()),
                "{message}"
            );
        }
    }
}

#[test]
fn initial_states_must_agree_with_the_parameters() {
    let mut s = spec(ProcessSpec::Lmm(lmm_params()), &[0.03, 0.032, 0.035], STEPS);
    s.num_paths = 2;
    assert!(error_message(&s).contains("initial_forwards"));
    s.initial_state = vec![0.03, 0.032];
    assert!(error_message(&s).contains("initial_state must be empty"));

    let mut s = spec(
        ProcessSpec::RoughHeston(rough_heston_params()),
        &[100.0, 0.04],
        STEPS,
    );
    s.num_paths = 2;
    assert!(error_message(&s).contains("v0"));
    s.initial_state = vec![-1.0];
    assert!(error_message(&s).contains("strictly positive"));

    let mut s = spec(
        ProcessSpec::RoughBergomi(rough_bergomi_params()),
        &[0.0],
        STEPS,
    );
    s.num_paths = 2;
    assert!(error_message(&s).contains("strictly positive"));
}

#[test]
fn out_of_range_parameters_and_grids_are_errors() {
    let run = |process: ProcessSpec, x0: &[f64]| {
        let mut s = spec(process, x0, STEPS);
        s.num_paths = 2;
        error_message(&s)
    };

    let mut bergomi = serde_json::to_value(rough_bergomi_params()).unwrap();
    bergomi["eta"] = serde_json::json!(-1.0);
    assert!(
        serde_json::from_value::<RoughBergomiParams>(bergomi)
            .unwrap_err()
            .to_string()
            .contains("eta")
    );

    let mut heston = serde_json::to_value(rough_heston_params()).unwrap();
    heston["kappa"] = serde_json::json!(0.0);
    assert!(
        serde_json::from_value::<RoughHestonParams>(heston)
            .unwrap_err()
            .to_string()
            .contains("kappa")
    );
    // The hybrid kernel is defined for rough exponents only.
    let mut heston = serde_json::to_value(rough_heston_params()).unwrap();
    heston["hurst"]["h"] = serde_json::json!(0.6);
    assert!(
        serde_json::from_value::<RoughHestonParams>(heston)
            .unwrap_err()
            .to_string()
            .contains("Hurst")
    );

    let mut cheyette = serde_json::to_value(cheyette_params()).unwrap();
    cheyette["rho"] = serde_json::json!(1.5);
    assert!(
        serde_json::from_value::<CheyetteRoughVolParams>(cheyette)
            .unwrap_err()
            .to_string()
            .contains("rho")
    );

    let mut lmm = lmm_params();
    lmm.num_factors = 5;
    assert!(run(ProcessSpec::Lmm(lmm), &[]).contains("factors"));
    // A fixing date inside the horizon must be a grid time.
    let mut s = spec(ProcessSpec::Lmm(lmm_params()), &[], STEPS + 1);
    s.num_paths = 2;
    assert!(error_message(&s).contains("fixing date"));

    // Quadratic generator and kernel storage is bounded before allocation.
    let mut s = spec(
        ProcessSpec::RoughHeston(rough_heston_params()),
        &[100.0],
        8_001,
    );
    s.num_paths = 1;
    assert!(error_message(&s).contains("at most 8000 steps"));
}
