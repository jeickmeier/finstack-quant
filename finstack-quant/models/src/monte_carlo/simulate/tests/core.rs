//! Tests for [`simulate_paths`](super::super::simulate_paths): the GBM bit pin, the
//! process x scheme matrix, analytic moments per process, and input errors.

use super::super::runner::{dispatch, scheme_tag};
use super::super::*;
use crate::monte_carlo::discretization::exact::{ExactGbm, ExactMultiGbm};
use crate::monte_carlo::discretization::qe_heston::QeHeston;
use crate::monte_carlo::engine::McEngineConfig;
use crate::monte_carlo::engine::{MAX_CAPTURED_PATHS, McEngine};
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::brownian::BrownianParams;
use crate::monte_carlo::process::cir::CirParams;
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess, MultiGbmProcess};
use crate::monte_carlo::process::gbm_dividends::Dividend;
use crate::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
use crate::monte_carlo::process::local_vol::LocalVolParams;
use crate::monte_carlo::process::multi_ou::MultiOuParams;
use crate::monte_carlo::process::ou::HullWhite1FParams;
use crate::monte_carlo::process::schwartz_smith::{SchwartzSmithParams, SchwartzSmithProcess};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{Discretization, ProcessMetadata, StochasticProcess};
use crate::types::OptionType;
use crate::volatility::local_vol::LocalVolSurface;
use finstack_quant_core::currency::Currency;

const SCHEMES: [SchemeSpec; 4] = [
    SchemeSpec::Default,
    SchemeSpec::Euler,
    SchemeSpec::LogEuler,
    SchemeSpec::Milstein,
];

/// Paths per moment check. Tolerances are stated in standard errors of the
/// sample mean at this size.
const N: usize = 20_000;

pub(super) fn spec(
    process: ProcessSpec,
    initial_state: &[f64],
    num_steps: usize,
) -> PathSimulationSpec {
    PathSimulationSpec {
        process,
        scheme: SchemeSpec::Default,
        initial_state: initial_state.to_vec(),
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps,
        },
        num_paths: N,
        seed: 20_261_004,
        antithetic: false,
        fbm: None,
    }
}

fn gbm() -> ProcessSpec {
    ProcessSpec::Gbm(GbmParams::new(0.04, 0.01, 0.25).unwrap())
}

fn gbm_with_dividends() -> ProcessSpec {
    ProcessSpec::GbmWithDividends {
        params: GbmParams::new(0.04, 0.0, 0.25).unwrap(),
        dividends: vec![
            (0.6, Dividend::Cash(1.5)),
            (0.25, Dividend::Proportional(0.02)),
        ],
    }
}

fn multi_gbm() -> ProcessSpec {
    ProcessSpec::MultiGbm {
        assets: vec![
            GbmParams::new(0.04, 0.01, 0.25).unwrap(),
            GbmParams::new(0.04, 0.03, 0.15).unwrap(),
        ],
        correlation: Some(vec![1.0, 0.6, 0.6, 1.0]),
    }
}

fn brownian() -> ProcessSpec {
    ProcessSpec::Brownian(BrownianParams::new(0.3, 0.5).unwrap())
}

fn multi_brownian() -> ProcessSpec {
    ProcessSpec::MultiBrownian {
        mus: vec![0.3, -0.1],
        sigmas: vec![0.5, 0.2],
        correlation: Some(vec![1.0, -0.4, -0.4, 1.0]),
    }
}

fn multi_ou() -> ProcessSpec {
    ProcessSpec::MultiOu(
        MultiOuParams::new(
            vec![2.0, 0.5],
            vec![1.0, -1.0],
            vec![0.3, 0.4],
            Some(vec![1.0, 0.5, 0.5, 1.0]),
        )
        .unwrap(),
    )
}

fn hull_white() -> ProcessSpec {
    ProcessSpec::HullWhite1F(HullWhite1FParams::new(0.8, 0.01, 0.05).unwrap())
}

fn cir() -> ProcessSpec {
    ProcessSpec::Cir(CirParams::new(0.5, 0.04, 0.1).unwrap())
}

fn cir_plus_plus() -> ProcessSpec {
    ProcessSpec::CirPlusPlus {
        params: CirParams::new(0.5, 0.04, 0.1).unwrap(),
        shift_curve: vec![0.01, 0.02],
        shift_times: vec![0.0, 0.5],
    }
}

fn heston() -> ProcessSpec {
    ProcessSpec::Heston(HestonProcessParams::new(0.04, 0.01, 2.0, 0.05, 0.3, -0.7, 0.03).unwrap())
}

fn schwartz_smith() -> ProcessSpec {
    ProcessSpec::SchwartzSmith(
        SchwartzSmithParams::new(1.5, 0.3, 0.02, 0.15, 0.3)
            .unwrap()
            .with_lambda_x(0.05)
            .unwrap(),
    )
}

/// Every process with a valid initial state, in `ProcessSpec` order.
fn local_vol() -> ProcessSpec {
    let surface = LocalVolSurface::new(
        vec![0.25, 1.0],
        vec![80.0, 100.0, 120.0],
        vec![0.30, 0.22, 0.18, 0.26, 0.20, 0.17],
    )
    .unwrap();
    ProcessSpec::LocalVol(LocalVolParams::new(0.04, 0.01, surface).unwrap())
}

fn processes() -> Vec<(ProcessSpec, Vec<f64>)> {
    vec![
        (gbm(), vec![100.0]),
        (gbm_with_dividends(), vec![100.0]),
        (multi_gbm(), vec![100.0, 50.0]),
        (brownian(), vec![1.0]),
        (multi_brownian(), vec![1.0, -2.0]),
        (multi_ou(), vec![2.0, 0.0]),
        (hull_white(), vec![0.02]),
        (cir(), vec![0.03]),
        (cir_plus_plus(), vec![0.04]),
        (heston(), vec![100.0]),
        (schwartz_smith(), vec![0.2, 4.0]),
        (local_vol(), vec![100.0]),
    ]
}

/// Whether `scheme` is documented as available for `process`.
fn supported(process: &ProcessSpec, scheme: SchemeSpec) -> bool {
    match scheme {
        SchemeSpec::Default => true,
        SchemeSpec::Euler => !matches!(process, ProcessSpec::GbmWithDividends { .. }),
        SchemeSpec::LogEuler => matches!(
            process,
            ProcessSpec::Gbm(_) | ProcessSpec::MultiGbm { .. } | ProcessSpec::LocalVol(_)
        ),
        SchemeSpec::Milstein => {
            matches!(process, ProcessSpec::Gbm(_) | ProcessSpec::MultiGbm { .. })
        }
    }
}

/// Small spec for every supported process x scheme pair.
fn supported_specs() -> Vec<PathSimulationSpec> {
    let mut specs = Vec::new();
    for (process, x0) in processes() {
        for scheme in SCHEMES {
            if supported(&process, scheme) {
                let mut s = spec(process.clone(), &x0, 6);
                s.scheme = scheme;
                s.num_paths = 9;
                specs.push(s);
            }
        }
    }
    specs
}

/// Fixed streams computed in NumPy from Random123 Philox4x32-10
/// (zero-key known-answer vector checked), reflected Box-Muller pairs and
/// the stated process laws. Allow platform libm roundoff over the full path.
pub(super) fn assert_paths(paths: &PathSummary, data: &str) {
    let reference: Vec<f64> = data
        .split_whitespace()
        .map(|x| x.parse().unwrap())
        .collect();
    assert_eq!(paths.values.len(), reference.len());
    for (i, (actual, target)) in paths.values.iter().zip(reference).enumerate() {
        assert!(
            (actual - target).abs() <= 64.0 * f64::EPSILON * target.abs(),
            "index {i}: {actual} vs {target}"
        );
    }
}

pub(super) fn terminal(summary: &PathSummary, factor: usize) -> Vec<f64> {
    summary
        .terminal_values(factor)
        .unwrap()
        .expect("simulated factor")
}

pub(super) fn mean_var(xs: &[f64]) -> (f64, f64) {
    let (mean, var) = finstack_quant_core::math::stats::mean_var(xs).unwrap();
    (mean.unwrap(), var.unwrap())
}

/// Assert the sample mean is within four standard errors of `expected`.
pub(super) fn assert_mean(xs: &[f64], expected: f64, what: &str) {
    let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
    for &x in xs {
        stats.update(x).unwrap();
    }
    let mean = stats.get_mean().unwrap().unwrap();
    let stderr = stats.get_stderr().unwrap().unwrap();
    assert!(
        (mean - expected).abs() <= 4.0 * stderr,
        "{what}: mean {mean} vs {expected}, stderr {stderr}"
    );
}

#[test]
fn one_step_qe_paths_recover_the_forward_in_the_underflow_regime() {
    for sigma in [0.0, 1e-100, 1e-5] {
        let params = HestonProcessParams::new(0.0, 0.0, 2.0, 0.01, sigma, -0.7, 0.09).unwrap();
        let mut request = spec(ProcessSpec::Heston(params), &[100.0], 1);
        request.time_grid = TimeGridSpec::Uniform {
            expiry: 0.08333333333333333,
            num_steps: 1,
        };
        let paths = simulate_paths(&request).unwrap();
        let spots: Vec<_> = paths
            .values
            .as_chunks::<4>()
            .0
            .iter()
            .map(|row| row[2])
            .collect();
        assert_mean(&spots, 100.0, "Heston one-step stock martingale");
    }
}

/// Assert the sample variance is within four standard errors of `expected`
/// (normal-sample standard error `σ² √(2/n)`).
fn assert_var(xs: &[f64], expected: f64, what: &str) {
    let (_, var) = mean_var(xs);
    let stderr = expected * 0.01; // Normal samples, N=20,000.
    assert!(
        (var - expected).abs() <= 4.0 * stderr,
        "{what}: variance {var} vs {expected}, stderr {stderr}"
    );
}

/// Assert the sample correlation is within four standard errors
/// Four asymptotic standard errors at the declared sample size.
fn assert_correlation(xs: &[f64], ys: &[f64], expected: f64, tolerance: f64, what: &str) {
    let rho = finstack_quant_core::math::stats::correlation(xs, ys)
        .unwrap()
        .unwrap();
    assert!(
        (rho - expected).abs() <= tolerance,
        "{what}: correlation {rho} vs {expected}"
    );
}

pub(super) fn error_message(spec: &PathSimulationSpec) -> String {
    simulate_paths(spec)
        .expect_err("spec should be rejected")
        .to_string()
}

// ---------------------------------------------------------------------------
// GBM seeded path references
// ---------------------------------------------------------------------------

/// Exact lognormal law applied to the accumulated Brownian path, including
/// a negative carry scenario and a grid with an odd number of innovations.
#[test]
fn gbm_default_paths_match_independent_reflected_box_muller_draws() {
    let grid = [
        0.0,
        0.07647058823529412,
        0.15294117647058825,
        0.22941176470588237,
        0.3058823529411765,
        0.3823529411764706,
        0.45882352941176474,
        0.5352941176470588,
        0.611764705882353,
        0.6882352941176471,
        0.7647058823529412,
        0.8411764705882354,
        0.9176470588235295,
        0.9941176470588236,
        1.0705882352941176,
        1.1470588235294117,
        1.223529411764706,
        1.3,
    ];
    for (r, q, sigma, initial, expiry, steps, paths, seed, times, reference) in [
        (
            0.04,
            0.01,
            0.25,
            100.0,
            1.3,
            17,
            32,
            19,
            &grid[..],
            include_str!("references/gbm.txt"),
        ),
        (
            -0.01,
            0.03,
            0.6,
            42.5,
            0.37,
            1,
            5,
            7919,
            &[0., 0.37][..],
            include_str!("references/gbm_short.txt"),
        ),
    ] {
        let summary = simulate_paths(&PathSimulationSpec {
            process: ProcessSpec::Gbm(GbmParams::new(r, q, sigma).unwrap()),
            scheme: SchemeSpec::Default,
            initial_state: vec![initial],
            time_grid: TimeGridSpec::Uniform {
                expiry,
                num_steps: steps,
            },
            num_paths: paths,
            seed,
            antithetic: false,
            fbm: None,
        })
        .unwrap();
        assert_eq!(summary.times, times);
        assert_paths(&summary, reference);
    }
}

// ---------------------------------------------------------------------------
// Every supported pair: shape, determinism, execution-mode independence
// ---------------------------------------------------------------------------

#[test]
fn every_pair_is_either_supported_or_a_named_error() {
    for (process, x0) in processes() {
        for scheme in SCHEMES {
            let mut s = spec(process.clone(), &x0, 4);
            s.scheme = scheme;
            s.num_paths = 3;
            let result = simulate_paths(&s);
            if supported(&process, scheme) {
                assert!(result.is_ok(), "{} + {scheme:?}", process.tag());
            } else {
                let message = result.expect_err("unsupported pair").to_string();
                assert!(
                    message.contains(process.tag()) && message.contains(scheme_tag(scheme)),
                    "{message}"
                );
            }
        }
    }
}

#[test]
fn every_supported_pair_has_the_documented_shape() {
    for s in supported_specs() {
        let out = simulate_paths(&s).unwrap();
        let mut opening = s.initial_state.clone();
        if let ProcessSpec::Heston(params) = &s.process {
            opening.push(params.model.v0);
        }
        let dim = opening.len();
        assert_eq!(out.num_paths, 9);
        assert_eq!(out.num_simulated_paths, 9);
        assert_eq!(out.dim, dim);
        assert_eq!(out.factor_names.len(), dim);
        assert_eq!(out.times.len(), 7);
        assert_eq!(out.times[0], 0.0);
        assert_eq!(out.times[6], 1.0);
        assert_eq!(out.values.len(), 9 * 7 * dim);
        for path in out.values.chunks(7 * dim) {
            assert_eq!(&path[..dim], opening.as_slice());
        }
        assert!(out.values.iter().all(|value| value.is_finite()));
    }
}

#[test]
fn factor_names_follow_the_state_layout() {
    let names = |process: ProcessSpec, x0: &[f64]| {
        let mut s = spec(process, x0, 2);
        s.num_paths = 1;
        simulate_paths(&s).unwrap().factor_names
    };
    assert_eq!(names(gbm(), &[100.0]), ["spot"]);
    assert_eq!(names(gbm_with_dividends(), &[100.0]), ["spot"]);
    assert_eq!(names(multi_gbm(), &[100.0, 50.0]), ["spot_0", "spot_1"]);
    assert_eq!(names(brownian(), &[1.0]), ["x"]);
    assert_eq!(names(multi_brownian(), &[1.0, -2.0]), ["x_0", "x_1"]);
    assert_eq!(names(multi_ou(), &[2.0, 0.0]), ["x_0", "x_1"]);
    assert_eq!(names(hull_white(), &[0.02]), ["short_rate"]);
    assert_eq!(names(cir(), &[0.03]), ["short_rate"]);
    assert_eq!(names(cir_plus_plus(), &[0.04]), ["short_rate"]);
    assert_eq!(names(heston(), &[100.0]), ["spot", "variance"]);
    assert_eq!(names(schwartz_smith(), &[0.2, 4.0]), ["x", "y"]);
}

#[test]
fn same_spec_reproduces_and_a_new_seed_differs() {
    for s in supported_specs() {
        let first = simulate_paths(&s).unwrap();
        assert_eq!(first, simulate_paths(&s).unwrap());

        let mut reseeded = s.clone();
        reseeded.seed += 1;
        let other = simulate_paths(&reseeded).unwrap();
        assert_eq!(first.times, other.times);
        assert_ne!(first.values, other.values, "{}", s.process.tag());
    }
}

#[test]
fn serial_and_parallel_runs_are_identical() {
    for mut s in supported_specs() {
        for antithetic in [false, true] {
            s.antithetic = antithetic;
            assert_eq!(
                dispatch(&s, false).unwrap(),
                dispatch(&s, true).unwrap(),
                "{} + {:?}",
                s.process.tag(),
                s.scheme
            );
        }
    }
}

#[test]
fn stream_values_do_not_depend_on_the_number_of_streams() {
    let mut few = spec(multi_gbm(), &[100.0, 50.0], 5);
    few.num_paths = 4;
    let mut many = few.clone();
    many.num_paths = 11;
    let (few, many) = (
        simulate_paths(&few).unwrap(),
        simulate_paths(&many).unwrap(),
    );
    assert_eq!(few.values, many.values[..few.values.len()]);
}

#[test]
fn explicit_times_grid_is_honoured() {
    let mut s = spec(hull_white(), &[0.02], 0);
    s.num_paths = 3;
    // 0.03 + (0.29 - 0.03) rounds one ULP above the stored 0.29 knot.
    let knots = vec![0.0, 0.03, 0.29, 2.0];
    s.time_grid = TimeGridSpec::Times {
        times: knots.clone(),
    };
    let out = simulate_paths(&s).unwrap();
    assert_eq!(out.values.len(), 3 * 4);
    assert_eq!(out.times, knots);
}

// ---------------------------------------------------------------------------
// Agreement with the generic engine's captured paths
// ---------------------------------------------------------------------------

/// States captured by `McEngine` for the same process, scheme, seed and grid.
pub(super) fn engine_states<P, D>(process: &P, scheme: &D, x0: &[f64], num_paths: usize) -> Vec<f64>
where
    P: StochasticProcess + ProcessMetadata,
    D: Discretization<P> + Clone,
{
    let engine = McEngine::new(
        McEngineConfig::uniform(num_paths, 1.0, 6)
            .unwrap()
            .antithetic(false)
            .parallel(false)
            .capture(crate::capture::PathRequest::all())
            .process_params(process.metadata()),
    );
    let dataset = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(20_261_004),
            process,
            disc: scheme,
            initial_state: x0,
            payoff: &European::new(OptionType::Call, 0.0, 1.0, 6),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .unwrap()
        .capture
        .unwrap()
        .paths
        .unwrap();
    dataset
        .paths
        .iter()
        .flat_map(|path| path.states.iter().copied())
        .collect()
}

#[test]
fn single_factor_correlated_and_internally_correlated_arms_match_the_engine() {
    let mut s = spec(gbm(), &[100.0], 6);
    s.num_paths = 8;
    let process = crate::monte_carlo::process::gbm::GbmParams::new(0.04, 0.01, 0.25)
        .map(GbmProcess::new)
        .unwrap();
    let out = simulate_paths(&s).unwrap();
    assert_eq!(
        out.values,
        engine_states(&process, &ExactGbm::new(), &[100.0], 8)
    );
    assert_eq!(out.num_simulated_paths, 8);

    let mut s = spec(multi_gbm(), &[100.0, 50.0], 6);
    s.num_paths = 8;
    let process = MultiGbmProcess::new(
        vec![
            GbmParams::new(0.04, 0.01, 0.25).unwrap(),
            GbmParams::new(0.04, 0.03, 0.15).unwrap(),
        ],
        Some(vec![1.0, 0.6, 0.6, 1.0]),
    )
    .unwrap();
    assert_eq!(
        simulate_paths(&s).unwrap().values,
        engine_states(&process, &ExactMultiGbm::new(), &[100.0, 50.0], 8)
    );

    let mut s = spec(heston(), &[100.0], 6);
    s.num_paths = 8;
    let process = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.04, 0.01, 2.0, 0.05, 0.3, -0.7, 0.03,
    )
    .map(HestonProcess::new)
    .unwrap();
    assert_eq!(
        simulate_paths(&s).unwrap().values,
        engine_states(&process, &QeHeston::new(), &[100.0, 0.03], 8)
    );
}

// ---------------------------------------------------------------------------
// Antithetic sampling
// ---------------------------------------------------------------------------

#[test]
fn antithetic_partner_mirrors_the_stream_draws() {
    // Driftless Brownian motion from zero: every increment is `σ √Δt z`, so
    // the partner path is the exact negation of the stream's path.
    let mut s = spec(
        ProcessSpec::Brownian(BrownianParams::new(0.0, 0.5).unwrap()),
        &[0.0],
        5,
    );
    s.num_paths = 7;
    let plain = simulate_paths(&s).unwrap();
    s.antithetic = true;
    let paired = simulate_paths(&s).unwrap();

    assert_eq!(paired.num_paths, 7);
    assert_eq!(paired.num_simulated_paths, 14);
    assert_eq!(paired.values.len(), 14 * 6);
    for (stream, pair) in paired.values.chunks(12).enumerate() {
        let (primary, mirrored) = pair.split_at(6);
        assert_eq!(primary, &plain.values[stream * 6..(stream + 1) * 6]);
        for (p, m) in primary.iter().zip(mirrored) {
            assert_eq!(*m, -*p);
        }
    }
}

// ---------------------------------------------------------------------------
// Independent Python math references for 1Y endpoint distributions
// and Euler recursions. Four sampling standard errors at N=20,000.
// ---------------------------------------------------------------------------

#[test]
fn gbm_exact_lognormal_moments() {
    let out = simulate_paths(&spec(gbm(), &[100.0], 8)).unwrap();
    let spots = terminal(&out, 0);
    assert_mean(&spots, 103.0454533953517, "GBM mean");
    let (_, variance) = mean_var(&spots);
    // Same 4% relative variance error bound used for the Gaussian tests.
    assert!((variance - 684.8257352865144).abs() < 27.393029411460574);
}

#[test]
fn gbm_approximate_schemes_recover_the_forward() {
    // Euler and Milstein compound the drift as (1 + (r-q)Δt)^N; log-Euler is
    // exact for constant coefficients.
    let compounded = 103.04472908589189;
    for (scheme, forward) in [
        (SchemeSpec::Euler, compounded),
        (SchemeSpec::Milstein, compounded),
        (SchemeSpec::LogEuler, 103.0454533953517),
    ] {
        let mut s = spec(gbm(), &[100.0], 64);
        s.scheme = scheme;
        let out = simulate_paths(&s).unwrap();
        assert_mean(&terminal(&out, 0), forward, &format!("gbm {scheme:?}"));
    }
}

#[test]
fn gbm_with_dividends_forward_drops_by_each_dividend() {
    // 2% of spot at t = 0.25 (a grid knot), then 1.5 in cash at t = 0.6
    // (inside a step), both carried forward at r = 4%.
    let out = simulate_paths(&spec(gbm_with_dividends(), &[100.0], 4)).unwrap();
    assert_mean(
        &terminal(&out, 0),
        100.47526284274491,
        "gbm with dividends forward",
    );
}

#[test]
fn multi_gbm_terminal_means_and_correlation() {
    // Exact lognormal and discretized product moments, including
    // the Euler and Milstein cross terms at 32 steps.
    for (scheme, first, second, rho) in [
        (
            SchemeSpec::Default,
            103.0454533953517,
            50.502508354208395,
            0.5939878261687662,
        ),
        (
            SchemeSpec::LogEuler,
            103.0454533953517,
            50.502508354208395,
            0.5939878261687662,
        ),
        (
            SchemeSpec::Euler,
            103.04400523387609,
            50.50242946053639,
            0.5941921458416478,
        ),
        (
            SchemeSpec::Milstein,
            103.04400523387609,
            50.50242946053639,
            0.5939989116403659,
        ),
    ] {
        let mut s = spec(multi_gbm(), &[100.0, 50.0], 32);
        s.scheme = scheme;
        let out = simulate_paths(&s).unwrap();
        let a = terminal(&out, 0);
        let b = terminal(&out, 1);
        assert_correlation(&a, &b, rho, 0.01810, &format!("multi GBM {scheme:?}"));
        assert_mean(&a, first, "asset 0 mean");
        assert_mean(&b, second, "asset 1 mean");
    }
}

#[test]
fn brownian_moments() {
    let out = simulate_paths(&spec(brownian(), &[1.0], 8)).unwrap();
    let xs = terminal(&out, 0);
    assert_mean(&xs, 1.3, "brownian mean");
    assert_var(&xs, 0.25, "brownian variance");
}

#[test]
fn multi_brownian_moments_and_correlation() {
    let out = simulate_paths(&spec(multi_brownian(), &[1.0, -2.0], 8)).unwrap();
    let (a, b) = (terminal(&out, 0), terminal(&out, 1));
    assert_mean(&a, 1.3, "component 0 mean");
    assert_mean(&b, -2.1, "component 1 mean");
    assert_var(&a, 0.25, "component 0 variance");
    assert_var(&b, 0.04, "component 1 variance");
    assert_correlation(&a, &b, -0.4, 0.02375, "multi brownian");
}

#[test]
fn multi_brownian_retains_the_rank_of_process_correlations() {
    let simulate = |rho: f64| {
        let process = ProcessSpec::MultiBrownian {
            mus: vec![0.0; 3],
            sigmas: vec![1.0; 3],
            correlation: Some(vec![1.0, rho, rho, rho, 1.0, rho, rho, rho, 1.0]),
        };
        let mut request = spec(process, &[0.0; 3], 1);
        request.num_paths = 32;
        simulate_paths(&request)
    };
    // Three blocks of 32 paths, initial and terminal components in path order.
    // Independent Random123 Philox streams with 80-digit Decimal conditional
    // Gaussian moments. The singular and admitted indefinite cases have no
    // third innovation. Just above the boundary its standard deviation is
    // 7.745e-7. In that coordinate a 1e-15 variance roundoff can move the
    // largest draw (|z| < 2.15) by 1.4e-9. All other errors are libm-scale.
    let mut reference = include_str!("references/multi_brownian_rank.txt")
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap());
    for (rho, third_tolerance) in [
        (-0.5, 1e-14),
        (-0.4999999999999, 1.4e-9),
        (-0.500000000001, 1e-14),
    ] {
        let paths = simulate(rho).unwrap();
        assert_eq!(paths.values.len(), 192);
        for (index, state) in paths.values.as_chunks::<3>().0.iter().enumerate() {
            for (actual, tolerance) in state.iter().zip([1e-14, 1e-14, third_tolerance]) {
                let expected = reference.next().unwrap();
                assert!(
                    (actual - expected).abs() < tolerance,
                    "rho {rho}, state {index}: {actual} vs {expected}"
                );
            }
        }
    }
    assert!(reference.next().is_none());
    assert!(simulate(-0.5001).is_err());
}

#[test]
fn multi_ou_euler_mean() {
    // The Euler mean recursion is exact: m_N = θ + (x0 - θ)(1 - κΔt)^N.
    let out = simulate_paths(&spec(multi_ou(), &[2.0, 0.0], 252)).unwrap();
    assert_mean(&terminal(&out, 0), 1.1342597729502821, "ou component 0");
    assert_mean(&terminal(&out, 1), -0.39377052250048317, "ou component 1");
}

#[test]
fn hull_white_moments() {
    let exact = simulate_paths(&spec(hull_white(), &[0.02], 4)).unwrap();
    let rates = terminal(&exact, 0);
    assert_mean(&rates, 0.03652013107648336, "hull-white exact mean");
    assert_var(&rates, 4.988146762533404e-5, "hull-white exact variance");

    let mut s = spec(hull_white(), &[0.02], 64);
    s.scheme = SchemeSpec::Euler;
    let euler = simulate_paths(&s).unwrap();
    assert_mean(
        &terminal(&euler, 0),
        0.036587926343519594,
        "hull-white euler mean",
    );
}

#[test]
fn cir_means() {
    let qe = simulate_paths(&spec(cir(), &[0.03], 12)).unwrap();
    assert!(qe.values.iter().all(|rate| *rate >= 0.0));
    assert_mean(&terminal(&qe, 0), 0.03393469340287367, "cir qe mean");

    // Feller holds comfortably (2κθ = 0.04 > σ² = 0.01), so truncation is
    // inactive and the Euler mean recursion is exact.
    let mut s = spec(cir(), &[0.03], 64);
    s.scheme = SchemeSpec::Euler;
    let euler = simulate_paths(&s).unwrap();
    assert_mean(&terminal(&euler, 0), 0.033946590085563035, "cir euler mean");
}

#[test]
fn cir_plus_plus_is_the_cir_factor_plus_the_shift() {
    use crate::monte_carlo::process::cir::{CirPlusPlusProcess, CirProcess};
    let model = CirPlusPlusProcess::new(
        CirProcess::new(CirParams::new(0.5, 0.04, 0.1).unwrap()),
        vec![0.01, 0.02],
        vec![0., 0.5],
    )
    .unwrap();
    assert_eq!(model.actual_rate(0.03, 0.25), 0.04);
    assert_eq!(model.actual_rate(0.03, 0.5), 0.05);
    for scheme in [SchemeSpec::Default, SchemeSpec::Euler] {
        let mut shifted = spec(cir_plus_plus(), &[0.04], 12);
        shifted.scheme = scheme;
        shifted.num_paths = 50;
        let mut factor = spec(cir(), &[0.03], 12);
        factor.scheme = scheme;
        factor.num_paths = 50;
        let (shifted, factor) = (
            simulate_paths(&shifted).unwrap(),
            simulate_paths(&factor).unwrap(),
        );
        for (r, x) in shifted.values.chunks(13).zip(factor.values.chunks(13)) {
            assert_eq!(r[0], 0.04);
            for step in 1..13 {
                assert_eq!(r[step], model.actual_rate(x[step], shifted.times[step]));
            }
        }
    }

    let out = simulate_paths(&spec(cir_plus_plus(), &[0.04], 12)).unwrap();
    assert_mean(&terminal(&out, 0), 0.053934693402873664, "cir++ mean");
}

#[test]
fn heston_qe_forward_and_variance_mean() {
    let out = simulate_paths(&spec(heston(), &[100.0], 50)).unwrap();
    assert_mean(&terminal(&out, 0), 103.0454533953517, "heston forward");
    assert_mean(
        &terminal(&out, 1),
        0.04729329433526775,
        "heston variance mean",
    );
    assert!(terminal(&out, 1).iter().all(|v| *v >= 0.0));
}

#[test]
fn heston_euler_recovers_the_forward() {
    // The Euler spot recursion multiplies by (1 + (r-q)Δt + √v √Δt z), whose
    // conditional mean is (1 + (r-q)Δt) whatever the variance path does.
    let mut s = spec(heston(), &[100.0], 100);
    s.scheme = SchemeSpec::Euler;
    let out = simulate_paths(&s).unwrap();
    assert_mean(
        &terminal(&out, 0),
        103.04498978457404,
        "heston euler forward",
    );
}

#[test]
fn schwartz_smith_factor_means_and_futures() {
    let (x0, y0) = (0.2, 4.0);

    let exact = simulate_paths(&spec(schwartz_smith(), &[x0, y0], 4)).unwrap();
    assert_mean(
        &terminal(&exact, 0),
        0.018730370701300292,
        "Schwartz-Smith exact X",
    );
    assert_mean(&terminal(&exact, 1), 4.02, "Schwartz-Smith exact Y");
    let ProcessSpec::SchwartzSmith(params) = schwartz_smith() else {
        unreachable!()
    };
    let model = SchwartzSmithProcess::new(params, x0, y0);
    let spots: Vec<_> = exact
        .values
        .as_chunks::<10>()
        .0
        .iter()
        .map(|path| model.spot_from_state(&path[8..]))
        .collect();
    // Analytic joint Gaussian expectation, Python math at 1Y.
    assert!((model.futures_price(1.0) - 58.62876187987863).abs() < 1e-12);
    assert_mean(&spots, 58.62876187987863, "schwartz-smith futures");

    // Euler: x_N = a^N x0 - (λ/κ)(1 - a^N) with a = 1 - κΔt; y is exact.
    let mut s = spec(schwartz_smith(), &[x0, y0], 100);
    s.scheme = SchemeSpec::Euler;
    let euler = simulate_paths(&s).unwrap();
    assert_mean(
        &terminal(&euler, 0),
        0.0181420791095237,
        "schwartz-smith euler x",
    );
    assert_mean(&terminal(&euler, 1), 4.02, "schwartz-smith euler y");

    // First-step increments of the exact scheme (Δt = 0.25, four values per
    // time): corr(ΔX, ΔY) = ρ (1 - e^{-κΔt})/κ / sqrt((1 - e^{-2κΔt})/(2κ) Δt).
    // Correlation is translation invariant. Read the first observed states.
    let observations = |factor: usize| -> Vec<f64> {
        exact
            .values
            .as_chunks::<10>()
            .0
            .iter()
            .map(|path| path[2 + factor])
            .collect()
    };
    assert_correlation(
        &observations(0),
        &observations(1),
        0.2982615227546238,
        0.02576,
        "schwartz-smith increment correlation",
    );
}

// ---------------------------------------------------------------------------
// Input errors
// ---------------------------------------------------------------------------

#[test]
fn initial_state_must_match_the_process_dimension() {
    for (process, x0) in processes() {
        let tag = process.tag();
        let mut short = spec(process.clone(), &x0[1..], 2);
        short.num_paths = 2;
        assert!(error_message(&short).contains("initial_state"), "{tag}");

        let mut long = spec(process.clone(), &[x0.as_slice(), &[1.0]].concat(), 2);
        long.num_paths = 2;
        assert!(error_message(&long).contains("initial_state"), "{tag}");

        let mut nan = spec(process, &x0, 2);
        nan.initial_state[0] = f64::NAN;
        assert!(simulate_paths(&nan).is_err(), "{tag}");
    }
}

#[test]
fn initial_state_must_lie_in_the_process_domain() {
    let rejects = |process: ProcessSpec, x0: &[f64]| {
        let mut s = spec(process, x0, 2);
        s.num_paths = 2;
        for scheme in [SchemeSpec::Default, SchemeSpec::Euler] {
            s.scheme = scheme;
            assert!(simulate_paths(&s).is_err(), "{:?}", s.initial_state);
        }
    };
    rejects(gbm(), &[0.0]);
    rejects(gbm(), &[-1.0]);
    rejects(multi_gbm(), &[100.0, 0.0]);
    rejects(cir(), &[-0.01]);
    rejects(heston(), &[0.0]);
    // Authored state contains only spot, even when a supplied variance would match v0.
    rejects(heston(), &[100.0, 0.03]);
    // Short rate below the initial shift leaves a negative CIR factor.
    rejects(cir_plus_plus(), &[0.005]);

    let mut s = spec(gbm_with_dividends(), &[-1.0], 2);
    s.num_paths = 2;
    assert!(simulate_paths(&s).is_err());
}

#[test]
fn workload_is_bounded_before_allocation() {
    let run = |num_steps: usize, num_paths: usize, antithetic: bool| {
        let mut s = spec(multi_gbm(), &[100.0, 50.0], num_steps);
        s.num_paths = num_paths;
        s.antithetic = antithetic;
        simulate_paths(&s)
    };
    assert!(run(1, 0, false).is_err());
    assert!(run(1, MAX_CAPTURED_PATHS + 1, false).is_err());
    assert!(run(usize::MAX, 1, false).is_err());
    assert!(run(MAX_STORED_VALUES, 1, false).is_err());
    // 100 000 streams x 2 factors x 200 times is 40M values; the antithetic
    // partners double that past the 64M budget.
    assert!(
        error_message(&{
            let mut s = spec(multi_gbm(), &[100.0, 50.0], 199);
            s.num_paths = MAX_CAPTURED_PATHS;
            s.antithetic = true;
            s
        })
        .contains("64000000")
    );
    assert!(run(3, 5, true).is_ok());
}

#[test]
fn invalid_time_grids_are_errors() {
    let with_grid = |time_grid| {
        let mut s = spec(gbm(), &[100.0], 2);
        s.num_paths = 2;
        s.time_grid = time_grid;
        simulate_paths(&s)
    };
    let uniform = |expiry, num_steps| TimeGridSpec::Uniform { expiry, num_steps };
    let times = |times: &[f64]| TimeGridSpec::Times {
        times: times.to_vec(),
    };
    assert!(with_grid(uniform(1.0, 0)).is_err());
    assert!(with_grid(uniform(0.0, 4)).is_err());
    assert!(with_grid(uniform(f64::NAN, 4)).is_err());
    assert!(with_grid(times(&[])).is_err());
    assert!(with_grid(times(&[0.0])).is_err());
    assert!(with_grid(times(&[0.5, 1.0])).is_err());
    assert!(with_grid(times(&[0.0, 1.0, 0.5])).is_err());
    assert!(with_grid(times(&[0.0, 0.5, 1.0])).is_ok());
}

/// Parameters are public fields, so a spec built in memory or read from JSON
/// can hold values the constructors reject; `simulate_paths` re-validates.
#[test]
fn out_of_range_parameters_are_errors() {
    let rejects = |process: ProcessSpec, x0: &[f64]| {
        let tag = process.tag();
        let mut s = spec(process, x0, 2);
        s.num_paths = 2;
        assert!(simulate_paths(&s).is_err(), "{tag}");
    };
    let bad_gbm = GbmParams {
        r: 0.0,
        q: 0.0,
        sigma: -0.2,
    };
    let bad_cir = CirParams {
        kappa: -1.0,
        theta: 0.04,
        sigma: 0.1,
    };
    rejects(ProcessSpec::Gbm(bad_gbm.clone()), &[100.0]);
    rejects(
        ProcessSpec::GbmWithDividends {
            params: bad_gbm.clone(),
            dividends: vec![],
        },
        &[100.0],
    );
    for dividend in [
        (0.0, Dividend::Cash(1.0)),
        (0.5, Dividend::Cash(-1.0)),
        (0.5, Dividend::Proportional(f64::NAN)),
    ] {
        rejects(
            ProcessSpec::GbmWithDividends {
                params: GbmParams::new(0.04, 0.0, 0.25).unwrap(),
                dividends: vec![dividend],
            },
            &[100.0],
        );
    }
    rejects(
        ProcessSpec::GbmWithDividends {
            params: GbmParams::new(0.04, 0.0, 0.25).unwrap(),
            dividends: vec![(0.5, Dividend::Cash(1.0)), (0.5, Dividend::Cash(2.0))],
        },
        &[100.0],
    );
    rejects(
        ProcessSpec::MultiGbm {
            assets: vec![bad_gbm.clone(), bad_gbm],
            correlation: None,
        },
        &[100.0, 50.0],
    );
    rejects(
        ProcessSpec::MultiGbm {
            assets: vec![
                GbmParams::new(0.0, 0.0, 0.2).unwrap(),
                GbmParams::new(0.0, 0.0, 0.2).unwrap(),
            ],
            correlation: Some(vec![1.0, 1.5, 1.5, 1.0]),
        },
        &[100.0, 50.0],
    );
    rejects(
        ProcessSpec::Brownian(BrownianParams {
            mu: f64::INFINITY,
            sigma: 0.1,
        }),
        &[0.0],
    );
    rejects(
        ProcessSpec::MultiBrownian {
            mus: vec![0.0, 0.0],
            sigmas: vec![0.1],
            correlation: None,
        },
        &[0.0, 0.0],
    );
    rejects(
        ProcessSpec::MultiOu(MultiOuParams {
            kappas: vec![1.0, 1.0],
            thetas: vec![0.0],
            sigmas: vec![0.1, 0.1],
            correlation: None,
        }),
        &[0.0, 0.0],
    );
    rejects(ProcessSpec::Cir(bad_cir.clone()), &[0.03]);
    rejects(
        ProcessSpec::CirPlusPlus {
            params: bad_cir,
            shift_curve: vec![0.01],
            shift_times: vec![0.0],
        },
        &[0.04],
    );
    rejects(
        ProcessSpec::CirPlusPlus {
            params: CirParams::new(0.5, 0.04, 0.1).unwrap(),
            shift_curve: vec![0.01, 0.02],
            shift_times: vec![0.0],
        },
        &[0.04],
    );
    rejects(
        ProcessSpec::SchwartzSmith(SchwartzSmithParams {
            kappa: 1.5,
            sigma_x: 0.3,
            mu_y: 0.02,
            sigma_y: 0.15,
            rho_xy: 1.5,
            lambda_x: 0.0,
        }),
        &[0.2, 4.0],
    );
}

// ---------------------------------------------------------------------------
// Wire format
// ---------------------------------------------------------------------------

#[test]
fn specs_round_trip_through_json_without_changing_the_paths() {
    for mut s in supported_specs() {
        s.antithetic = true;
        let json = serde_json::to_string(&s).unwrap();
        let restored: PathSimulationSpec = serde_json::from_str(&json).unwrap();
        let out = simulate_paths(&s).unwrap();
        assert_eq!(out, simulate_paths(&restored).unwrap(), "{json}");

        let summary_json = serde_json::to_string(&out).unwrap();
        assert_eq!(
            out,
            serde_json::from_str::<PathSummary>(&summary_json).unwrap()
        );
    }
}

#[test]
fn process_and_scheme_tags_are_stable() {
    let tags: Vec<String> = processes()
        .iter()
        .map(|(process, _)| {
            let value = serde_json::to_value(process).unwrap();
            assert_eq!(value["type"], process.tag());
            process.tag().to_string()
        })
        .collect();
    assert_eq!(
        tags,
        [
            "gbm",
            "gbm_with_dividends",
            "multi_gbm",
            "brownian",
            "multi_brownian",
            "multi_ou",
            "hull_white_1f",
            "cir",
            "cir_plus_plus",
            "heston",
            "schwartz_smith",
            "local_vol",
        ]
    );
    for scheme in SCHEMES {
        assert_eq!(serde_json::to_value(scheme).unwrap(), scheme_tag(scheme));
    }
}

#[test]
fn json_spec_uses_defaults_and_rejects_unknown_fields() {
    let json = |process: &str, extra: &str| {
        format!(
            r#"{{"process": {process}, "initial_state": [100.0],
                "time_grid": {{"type": "uniform", "expiry": 1.0, "num_steps": 4}},
                "num_paths": 3, "seed": "5"{extra}}}"#
        )
    };
    let gbm = r#"{"type": "gbm", "r": 0.03, "q": 0.0, "sigma": 0.2}"#;
    let parsed: PathSimulationSpec = serde_json::from_str(&json(gbm, "")).unwrap();
    assert_eq!(parsed.scheme, SchemeSpec::Default);
    assert!(!parsed.antithetic);
    assert_eq!(simulate_paths(&parsed).unwrap().values.len(), 15);

    let parse = |text: String| serde_json::from_str::<PathSimulationSpec>(&text);
    // Unknown key on the spec, on a parameter struct, and on a struct variant.
    assert!(parse(json(gbm, r#", "paths": 3"#)).is_err());
    assert!(
        parse(json(
            r#"{"type": "gbm", "r": 0.03, "q": 0.0, "sigma": 0.2, "vol": 0.2}"#,
            ""
        ))
        .is_err()
    );
    // Heston flattens its model block; the flat raw struct still denies extras.
    let heston = r#"{"type": "heston", "r": 0.03, "q": 0.0, "v0": 0.04, "kappa": 2.0,
        "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7"#;
    assert!(parse(json(&format!("{heston}}}"), "")).is_ok());
    assert!(parse(json(&format!(r#"{heston}, "sigma": 0.3}}"#), "")).is_err());
    assert!(
        parse(json(
            r#"{"type": "multi_brownian", "mus": [0.0], "sigmas": [0.1], "rho": 0.0}"#,
            ""
        ))
        .is_err()
    );
    assert!(parse(json(r#"{"type": "local_vol"}"#, "")).is_err());
    assert!(parse(json(gbm, r#", "scheme": "exact""#)).is_err());

    let dividends = r#"{"type": "gbm_with_dividends",
        "params": {"r": 0.03, "q": 0.0, "sigma": 0.2},
        "dividends": [[0.5, {"cash": 1.0}], [0.75, {"proportional": 0.01}]]}"#;
    let parsed: PathSimulationSpec = serde_json::from_str(&json(dividends, "")).unwrap();
    assert!(simulate_paths(&parsed).is_ok());
}

/// Two paths of one factor, by hand: path 0 is 1, -1, 2 and path 1 is
/// 1, 3, 4. At the middle time the mean is 1, the sample deviation is
/// sqrt(((-1 - 1)^2 + (3 - 1)^2) / 1) = sqrt(8), half the paths are below
/// zero and the median is 1. At the last time no path is below zero, but the
/// running columns keep the -1 low and the one path that went below.
#[test]
fn statistics_report_cross_sections_and_running_extremes() {
    use finstack_quant_core::table::TableColumnData;
    let summary = PathSummary {
        num_paths: 2,
        num_simulated_paths: 2,
        dim: 1,
        times: vec![0.0, 0.5, 1.0],
        factor_names: vec!["spot".into()],
        values: vec![1.0, -1.0, 2.0, 1.0, 3.0, 4.0],
    };
    let table = summary.statistics(&[0.5]).expect("statistics");
    let floats = |name: &str| match &table
        .get_columns()
        .iter()
        .find(|c| c.name == name)
        .expect(name)
        .data
    {
        TableColumnData::Float64(values) => values.clone(),
        TableColumnData::NullableFloat64(values) => {
            values.iter().map(|v| v.expect("observed")).collect()
        }
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(floats("time"), vec![0.0, 0.5, 1.0]);
    assert_eq!(floats("mean"), vec![1.0, 1.0, 3.0]);
    assert_eq!(floats("min"), vec![1.0, -1.0, 2.0]);
    assert_eq!(floats("max"), vec![1.0, 3.0, 4.0]);
    assert_eq!(floats("share_below_zero"), vec![0.0, 0.5, 0.0]);
    assert_eq!(floats("min_to_date"), vec![1.0, -1.0, -1.0]);
    assert_eq!(floats("share_below_zero_to_date"), vec![0.0, 0.5, 0.5]);
    assert_eq!(floats("q50"), vec![1.0, 1.0, 3.0]);
    assert_eq!(
        table
            .get_columns()
            .iter()
            .find(|c| c.name == "count")
            .map(|c| &c.data),
        Some(&TableColumnData::UInt32(vec![2, 2, 2]))
    );
    let Some(TableColumnData::NullableFloat64(std_dev)) = table
        .get_columns()
        .iter()
        .find(|c| c.name == "std_dev")
        .map(|c| &c.data)
    else {
        panic!("std_dev column");
    };
    assert_eq!(std_dev[0], Some(0.0));
    assert!((std_dev[1].expect("two paths") - 8.0_f64.sqrt()).abs() < 1e-12);
    assert!((std_dev[2].expect("two paths") - 2.0_f64.sqrt()).abs() < 1e-12);
    summary
        .statistics(&[1.5])
        .expect_err("quantile outside [0, 1]");
    summary
        .statistics(&[0.5, 0.5])
        .expect_err("repeated quantile");
}

#[test]
fn strong_error_table_matches_each_pair_of_runs() {
    use finstack_quant_core::table::TableColumnData;
    let base = PathSimulationSpec {
        num_paths: 256,
        scheme: SchemeSpec::Euler,
        ..spec(gbm(), &[100.0], 4)
    };
    let schemes = [SchemeSpec::Euler, SchemeSpec::Milstein, SchemeSpec::Default];
    let table = strong_error_table(&base, &schemes, &[4, 16], 0).unwrap();
    assert_eq!(
        table.column("num_steps").unwrap().data,
        TableColumnData::Int64(vec![4, 16])
    );
    for (index, &num_steps) in [4_usize, 16].iter().enumerate() {
        let exact = simulate_paths(&PathSimulationSpec {
            num_paths: 256,
            ..spec(gbm(), &[100.0], num_steps)
        })
        .unwrap();
        for scheme in schemes {
            let paths = simulate_paths(&PathSimulationSpec {
                num_paths: 256,
                scheme,
                ..spec(gbm(), &[100.0], num_steps)
            })
            .unwrap();
            let TableColumnData::Float64(column) = &table.column(scheme_tag(scheme)).unwrap().data
            else {
                panic!("{}", scheme_tag(scheme));
            };
            assert_eq!(column[index], paths.strong_error(&exact, 0).unwrap());
        }
    }
    let TableColumnData::Float64(exact_column) = &table.column("default").unwrap().data else {
        panic!("default");
    };
    assert_eq!(exact_column, &vec![0.0, 0.0]);
    let explicit = PathSimulationSpec {
        time_grid: TimeGridSpec::Times {
            times: vec![0.0, 1.0],
        },
        ..base
    };
    assert!(strong_error_table(&explicit, &schemes, &[4], 0).is_err());
}
