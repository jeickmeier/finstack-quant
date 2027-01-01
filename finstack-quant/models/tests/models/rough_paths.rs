//! Rough-path references use Gaussian moment identities and independently
//! tabulated frozen Gaussian and log-Euler states. Production code owns all payoffs and statistics.
use finstack_quant_core::{
    currency::Currency,
    market_data::term_structures::ForwardVarianceCurve,
    math::{
        fractional::HurstExponent,
        stats::{OnlineStats, mean, std_dev},
        time_grid::TimeGrid,
    },
};
use finstack_quant_models::monte_carlo::{
    discretization::{
        cheyette_rough::CheyetteRoughFrozenAmplitude, rough_bergomi::RoughBergomiEuler,
    },
    engine::{McEngine, McEngineConfig, McPricingInputs},
    payoff::vanilla::{European, Forward},
    process::{
        cheyette_rough::{BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess},
        rough_bergomi::{RoughBergomiParams, RoughBergomiProcess},
    },
    rng::philox::PhiloxRng,
    simulate::{
        PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    },
    traits::{Discretization, Payoff, StochasticProcess},
};
use finstack_quant_models::types::OptionType;

fn cheyette() -> CheyetteRoughVolProcess {
    let sigma = BaseVolatility::flat(0.005).unwrap();
    let hurst = HurstExponent::new(0.1).unwrap();
    CheyetteRoughVolProcess::new(
        CheyetteRoughVolParams::new(0.03, sigma, hurst, 1.5, 1.0, &[(0.0, 0.0)]).unwrap(),
    )
}

fn bergomi(h: f64, eta: f64, rho: f64) -> RoughBergomiProcess {
    let xi = ForwardVarianceCurve::flat(0.04).unwrap();
    RoughBergomiProcess::new(
        RoughBergomiParams::new(0.0, 0.0, HurstExponent::new(h).unwrap(), eta, rho, xi).unwrap(),
    )
}

#[test]
fn rough_states_follow_the_left_endpoint_at_each_step() {
    let rates = cheyette();
    let equity = bergomi(0.1, 1.9, -0.9);
    let mut rate_state = [0.0; 2];
    let mut spot = [100.0];
    let grid = TimeGrid::uniform(1., 4).unwrap();
    let rate_step = CheyetteRoughFrozenAmplitude::new(&rates, &grid).unwrap();
    let equity_step = RoughBergomiEuler::new(&equity, &grid).unwrap();
    let mut rate_history = [0.; 6];
    let mut equity_history = [0.; 6];
    // Offline V8 integration with direct powers for the RL row, explicit
    // sampled variances and a Gaussian OU covariance factor. Absolute
    // roundoff budgets in model units include elementary function error.
    for (t, z, x, y, s) in [
        (
            0.00,
            [0.3, 0.1, 0.25],
            0.0007493180366197944,
            0.000006203358498723891,
            97.9118352403759,
        ),
        (
            0.25,
            [-0.25, -0.2, 1.0],
            0.00025860412379562014,
            0.000009974399575789826,
            101.9423553968044,
        ),
        (
            0.50,
            [0.7, 0.5, -0.5],
            0.0011932579238249147,
            0.000011611352930320949,
            98.593388125838,
        ),
        (
            0.75,
            [0.1, -0.4, -0.8],
            0.001439212121568154,
            0.000017972179449565708,
            94.57325325182053,
        ),
    ] {
        rate_step
            .step(&rates, t, 0.25, &mut rate_state, &z, &mut rate_history)
            .unwrap();
        equity_step
            .step(&equity, t, 0.25, &mut spot, &z, &mut equity_history)
            .unwrap();
        assert!((rate_state[0] - x).abs() < 1e-16);
        assert!((rate_state[1] - y).abs() < 1e-18);
        assert!((spot[0] - s).abs() < 1e-12);
    }
}

/// Mean and standard deviation of one factor at the end of 500 seeded paths.
fn terminal_moments(paths: &PathSummary, factor: usize) -> [f64; 2] {
    let values = paths.terminal_values(factor).unwrap().unwrap();
    [mean(&values), std_dev(&values)].map(|statistic| statistic.unwrap().unwrap())
}

fn seeded_paths(process: ProcessSpec, scheme: SchemeSpec, initial_state: &[f64]) -> PathSummary {
    simulate_paths(&PathSimulationSpec {
        process,
        scheme,
        initial_state: initial_state.to_vec(),
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.,
            num_steps: 64,
        },
        num_paths: 500,
        seed: 42,
        antithetic: false,
        use_parallel: false,
    })
    .unwrap()
}

/// Undiscounted payoff mean and standard error on 64 steps.
fn seeded_estimate<P: StochasticProcess, D: Discretization<P> + Clone>(
    process: &P,
    disc: &D,
    initial_state: &[f64],
    num_paths: usize,
    payoff: &European,
) -> [f64; 2] {
    let grid = TimeGrid::uniform(1., 64).unwrap();
    let config = McEngineConfig::new(num_paths, grid, false, false);
    let estimate = McEngine::new(config)
        .price(McPricingInputs {
            process,
            disc,
            initial_state,
            rng: &PhiloxRng::with_stream(42, 0),
            payoff,
            currency: Currency::USD,
            discount_factor: 1.,
        })
        .unwrap()
        .estimate;
    [estimate.mean.amount(), estimate.stderr.unwrap()]
}

fn assert_close(actual: [f64; 2], expected: [f64; 2], tolerance: [f64; 2]) {
    for ((actual, expected), tolerance) in actual.into_iter().zip(expected).zip(tolerance) {
        assert!(
            (actual - expected).abs() < tolerance,
            "{actual} vs {expected}"
        );
    }
}

// Offline V8 replay of all 500 Philox streams, with a direct RL convolution and the
// discrete Gaussian variance compensator.
#[test]
fn seeded_bergomi_streams_match_an_independent_replay() {
    let xi = ForwardVarianceCurve::flat(0.04).unwrap();
    let hurst = HurstExponent::new(0.1).unwrap();
    let params = RoughBergomiParams::new(0.05, 0.02, hurst, 1.9, -0.9, xi).unwrap();
    let paths = seeded_paths(
        ProcessSpec::RoughBergomi(params.clone()),
        SchemeSpec::RoughBergomiEuler,
        &[100.],
    );
    assert_close(
        terminal_moments(&paths, 0),
        [102.649_269_513_059_11, 16.944_304_085_635_94],
        [1e-10; 2],
    );
    let process = RoughBergomiProcess::new(params);
    let disc = RoughBergomiEuler::new(&process, &TimeGrid::uniform(1., 64).unwrap()).unwrap();
    let call = European::new(OptionType::Call, 100.0, 1.0, 64).unwrap();
    assert_close(
        seeded_estimate(&process, &disc, &[100.], 500, &call),
        [8.166_885_891_705_679, 0.398_184_168_744_154_35],
        [1e-10, 1e-11],
    );
}

// The same replay with exact frozen Gaussian transitions for the rate and variance states.
#[test]
fn seeded_cheyette_streams_match_an_independent_replay() {
    let params = |sigma| {
        let base = BaseVolatility::flat(sigma).unwrap();
        let hurst = HurstExponent::new(0.1).unwrap();
        let curve = [(0.0, 0.025), (1.0, 0.03), (5.0, 0.035)];
        CheyetteRoughVolParams::new(0.03, base, hurst, 1.5, -0.3, &curve).unwrap()
    };
    let paths = seeded_paths(
        ProcessSpec::CheyetteRough(params(0.005)),
        SchemeSpec::CheyetteRoughFrozenAmplitude,
        &[0., 0.],
    );
    assert_close(
        terminal_moments(&paths, 0),
        [-0.000_110_483_821_120_970_16, 0.004_696_072_831_275_06],
        [1e-14; 2],
    );
    assert_close(
        terminal_moments(&paths, 1),
        [0.000_023_768_334_279_736_927, 0.000_019_514_587_428_938_347],
        [1e-16; 2],
    );
    let grid = TimeGrid::uniform(1., 64).unwrap();
    let process = CheyetteRoughVolProcess::new(params(0.005));
    let disc = CheyetteRoughFrozenAmplitude::new(&process, &grid).unwrap();
    let call = European::on_short_rate(OptionType::Call, 0.03, 1.0, 64).unwrap();
    assert_close(
        seeded_estimate(&process, &disc, &[0., 0.], 500, &call),
        [0.001_688_660_540_341_087_9, 0.000_109_540_837_952_652_24],
        [1e-14, 1e-15],
    );

    // With no diffusion the rate is the curve level plus the decayed initial factor.
    let still = CheyetteRoughVolProcess::new(params(0.0));
    let disc = CheyetteRoughFrozenAmplitude::new(&still, &grid).unwrap();
    let rate = European::on_short_rate(OptionType::Call, 0.0, 1.0, 64).unwrap();
    for (initial, expected) in [([0.0, 0.0], 0.03), ([0.01, 0.0], 0.039_704_455_335_485_084)] {
        assert_close(
            seeded_estimate(&still, &disc, &initial, 4, &rate),
            [expected, 0.0],
            [1e-12, 1e-15],
        );
    }
}

fn cheyette_moments(seeds: &[u64]) -> [[OnlineStats; 2]; 3] {
    // The public simulator admits at most 100,000 streams per request.
    // Use a distinct Philox key for each batch, without mirrored legs.
    let mut samples = [[OnlineStats::new(); 2]; 3];
    for &seed in seeds {
        let paths = simulate_paths(&PathSimulationSpec {
            process: ProcessSpec::CheyetteRough(cheyette().params().clone()),
            scheme: SchemeSpec::CheyetteRoughFrozenAmplitude,
            initial_state: vec![0., 0.],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.,
                num_steps: 50,
            },
            num_paths: 100_000,
            seed,
            antithetic: false,
            use_parallel: !cfg!(target_arch = "wasm32"),
        })
        .unwrap();
        assert_eq!(paths.validate().unwrap(), [100_000, 51, 2]);
        for path in paths.values.as_chunks::<102>().0 {
            let states = path.as_chunks::<2>().0;
            for (sample, step) in samples.iter_mut().zip([11, 26, 50]) {
                for (stats, &value) in sample.iter_mut().zip(&states[step]) {
                    stats.update(value).unwrap();
                }
            }
        }
    }
    samples
}

#[test]
fn simulated_variance_mean_pins_to_base_variance() {
    // The compensated Gaussian variance has mean 0.000025. Integrating its
    // mean against the exact OU kernel gives these y moments at steps
    // 11, 26 and 50. Preserve the 5% statistical band on variance.
    let moments = cheyette_moments(&[24680, 24681]);
    for ([_, y], expected) in moments.into_iter().zip([
        5.463859194312426e-6,
        1.2799292770987652e-5,
        2.4264777673229703e-5,
    ]) {
        assert!((y.get_mean().unwrap().unwrap() / expected - 1.0).abs() < 0.05);
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn stochastic_increment_sum_has_zero_mean() {
    // The rate state retains its drift. Its independently integrated frozen amplitude
    // mean at rho=1 includes that drift but no contribution from the noise.
    let [x, _] = cheyette_moments(&[13579])[2];
    let mean = x.get_mean().unwrap().unwrap();
    assert!((mean - 1.2131478989338272e-5).abs() < 5.0 * x.get_stderr().unwrap().unwrap());
}

fn fractional_payoff(h: f64, eta: f64, rho: f64, seed: u64, payoff: impl Payoff) -> f64 {
    let process = bergomi(h, eta, rho);
    let grid = TimeGrid::uniform(1.0, 100).unwrap();
    let disc = RoughBergomiEuler::new(&process, &grid).unwrap();
    let rng = PhiloxRng::with_stream(seed, 0);
    let mut config = McEngineConfig::new(200_000, grid, true, false);
    config.seed = Some(seed);
    McEngine::new(config.with_process(&process))
        .price(McPricingInputs {
            process: &process,
            disc: &disc,
            initial_state: &[100.],
            rng: &rng,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.,
        })
        .unwrap()
        .estimate
        .mean
        .amount()
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn rbergomi_spot_is_a_martingale() {
    // At zero carry a forward struck at spot has zero PV. The original
    // 1.5% spot band allows for sampling error under strong leverage.
    for (h, eta, rho) in [(0.1, 1.9, -0.9), (0.07, 2.5, -0.7)] {
        let pv = fractional_payoff(
            h,
            eta,
            rho,
            424242,
            Forward::new(100.0, 1.0, 100).expect("valid payoff"),
        );
        assert!(pv.abs() < 1.5, "H={h}, eta={eta}, rho={rho}, PV={pv}");
    }
}

#[test]
fn rbergomi_small_eta_converges_to_black_scholes_atm_call() {
    // QuantLib BlackCalculator, forward and strike 100, std dev 0.2,
    // discount 1. The original 3% budget includes MC noise and residual eta.
    let pv = fractional_payoff(
        0.1,
        1e-3,
        0.0,
        20240517,
        European::new(OptionType::Call, 100.0, 1.0, 100).expect("valid payoff"),
    );
    assert!((pv / 7.965567455405804 - 1.0).abs() < 0.03, "PV={pv}");
}

#[test]
fn path_summary_strong_error_is_rms_of_terminal_differences() {
    use finstack_quant_models::monte_carlo::process::gbm::GbmParams;
    use finstack_quant_models::monte_carlo::simulate::PathSummary;
    let summary = |values: Vec<f64>| PathSummary {
        replay: PathSimulationSpec {
            process: ProcessSpec::Gbm(GbmParams::new(0., 0., 0.2).unwrap()),
            initial_state: vec![100.],
            scheme: SchemeSpec::Exact,
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.,
                num_steps: 1,
            },
            seed: 7,
            num_paths: 2,
            antithetic: false,
            use_parallel: false,
        },
        num_paths: 2,
        num_simulated_paths: 2,
        dim: 1,
        times: vec![0.0, 1.0],
        factor_names: vec!["spot".to_string()],
        values,
    };
    let approximate = summary(vec![100.0, 103.0, 100.0, 96.0]);
    let exact = summary(vec![100.0, 104.0, 100.0, 99.0]);
    // Terminal differences -1 and -3: sqrt((1 + 9) / 2) = sqrt(5).
    let error = approximate.strong_error(&exact, 0).expect("matching runs");
    assert!((error - 2.236_067_977_499_79).abs() <= 1e-14, "{error}");
    assert_eq!(exact.strong_error(&exact, 0).expect("same run"), 0.0);
    assert!(approximate.strong_error(&exact, 1).is_err());
    let other_grid = simulate_paths(&PathSimulationSpec {
        time_grid: TimeGridSpec::Uniform {
            expiry: 2.,
            num_steps: 1,
        },
        ..exact.replay
    })
    .unwrap();
    other_grid
        .validate()
        .expect("individually valid two-year replay");
    let mismatch = approximate.strong_error(&other_grid, 0).unwrap_err();
    assert!(
        mismatch
            .to_string()
            .contains("strong error needs two simulations")
    );
}
