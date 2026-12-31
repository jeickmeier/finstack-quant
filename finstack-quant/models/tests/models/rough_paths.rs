//! Rough-path references use Gaussian moment identities and independently
//! tabulated frozen Gaussian and log-Euler states. Production code owns all payoffs and statistics.
use finstack_quant_core::{
    currency::Currency,
    market_data::term_structures::ForwardVarianceCurve,
    math::{
        fractional::HurstExponent, stable_positive_log_ratio, stats::OnlineStats,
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
    traits::{Discretization, Payoff, RandomStream, StepInterval},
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

fn cheyette_moments(seed: u64, paths: usize) -> [[OnlineStats; 2]; 3] {
    let process = cheyette();
    let grid = TimeGrid::uniform(1.0, 50).unwrap();
    let disc = CheyetteRoughFrozenAmplitude::new(&process, &grid).unwrap();
    let mut rng = PhiloxRng::with_stream(seed, 0);
    let mut samples = [[OnlineStats::new(); 2]; 3];
    for _ in 0..paths {
        let mut state = [0.; 2];
        let mut history = [0.; 52];
        for index in 0..grid.get_num_steps() {
            let interval = StepInterval {
                index,
                t: grid.get_time(index).unwrap(),
                dt: grid.get_dt(index).unwrap(),
            };
            let mut z = [0.; 3];
            rng.fill_std_normals(&mut z).unwrap();
            disc.step_at(interval, &process, &mut state, &z, &mut history)
                .unwrap();
            if let Some(pos) = [10, 25, 49].iter().position(|&i| i == index) {
                for (stats, value) in samples[pos].iter_mut().zip(state) {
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
    let moments = cheyette_moments(24680, 200_000);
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
    let [x, _] = cheyette_moments(13579, 100_000)[2];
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
fn rbergomi_forward_variance_is_martingale() {
    // The production step exposes spot, not instantaneous variance. At
    // zero carry its conditional log drift for a 0.01 year interval with
    // mean forward variance 0.04 is -0.0002. A zero-shock continuation
    // observes that drift at both checkpoints with no diffusion noise.
    let process = bergomi(0.1, 1.9, 0.0);
    let mut times = TimeGrid::uniform(1., 100).unwrap().get_times().to_vec();
    times.push(1.01);
    let grid = TimeGrid::from_times(times).unwrap();
    let disc = RoughBergomiEuler::new(&process, &grid).unwrap();
    let mut rng = PhiloxRng::with_stream(20240517, 0);
    let mut samples = [OnlineStats::new(); 2];
    // Generate the original chronological Philox stream in bounded batches.
    // Evaluate independent histories concurrently. Accumulate checkpoints in
    // their original path order irrespective of thread scheduling.
    let mut draws = vec![[[0.0; 3]; 100]; 1_000];
    let mut observations = vec![[0.; 2]; 1_000];
    for _ in 0..200 {
        rng.fill_std_normals(draws.as_flattened_mut().as_flattened_mut())
            .unwrap();
        let evaluate = |(row, observation): (&[[f64; 3]; 100], &mut [f64; 2])| {
            let mut spot = [100.];
            let mut history = [0.; 103];
            for (index, z) in row.iter().enumerate() {
                let interval = StepInterval {
                    index,
                    t: grid.get_time(index).unwrap(),
                    dt: grid.get_dt(index).unwrap(),
                };
                disc.step_at(interval, &process, &mut spot, z, &mut history)
                    .unwrap();
                if let Some(pos) = [49, 99].iter().position(|&i| i == index) {
                    let mut next = spot;
                    let mut continuation = history;
                    disc.step(
                        &process,
                        grid.get_time(index + 1).unwrap(),
                        grid.get_dt(index + 1).unwrap(),
                        &mut next,
                        &[0.0; 3],
                        &mut continuation,
                    )
                    .unwrap();
                    observation[pos] = stable_positive_log_ratio(next[0], spot[0]).unwrap();
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            draws
                .par_iter()
                .zip(observations.par_iter_mut())
                .for_each(evaluate);
        }
        #[cfg(target_arch = "wasm32")]
        draws.iter().zip(&mut observations).for_each(evaluate);
        for row in &observations {
            for (stat, &value) in samples.iter_mut().zip(row) {
                stat.update(value).unwrap();
            }
        }
    }
    for stats in samples {
        assert!((stats.get_mean().unwrap().unwrap() + 0.0002).abs() < 4e-6);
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
    use finstack_quant_models::monte_carlo::simulate::PathSummary;
    use finstack_quant_models::monte_carlo::{
        process::gbm::GbmParams,
        simulate::{PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec},
    };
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
    let mut other_grid = summary(vec![100.0, 104.0, 100.0, 99.0]);
    other_grid.times = vec![0.0, 2.0];
    assert!(approximate.strong_error(&other_grid, 0).is_err());
}
