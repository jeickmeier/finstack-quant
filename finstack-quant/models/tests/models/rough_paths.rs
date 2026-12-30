//! Rough-path references use Gaussian moment identities and independently
//! tabulated Euler states. Production code owns all payoffs and statistics.
use finstack_quant_core::{
    currency::Currency,
    market_data::term_structures::ForwardVarianceCurve,
    math::{
        fractional::HurstExponent, stable_positive_log_ratio, stats::OnlineStats,
        time_grid::TimeGrid,
    },
};
use finstack_quant_models::monte_carlo::{
    discretization::{cheyette_rough::CheyetteRoughEuler, rough_bergomi::RoughBergomiEuler},
    engine::{FractionalPath, simulate_path_fractional},
    payoff::vanilla::{European, Forward},
    process::{
        cheyette_rough::{BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess},
        rough_bergomi::{RoughBergomiParams, RoughBergomiProcess},
    },
    rng::{fbm::FractionalNoiseGenerator, philox::PhiloxRng, volterra::RiemannLiouvilleVolterra},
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
fn rough_euler_states_follow_the_left_endpoint_at_each_step() {
    let rates = cheyette();
    let equity = bergomi(0.1, 1.9, -0.9);
    let mut rate_state = [0.0; 2];
    let mut spot = [100.0];
    let mut rate_history = [0.0];
    let mut equity_history = [0.0];
    // Independent four-step Euler worksheet. The two Brownian coordinates
    // differ, so choosing the wrong driver even at full correlation is visible.
    for (t, z, x, y, s) in [
        (0.0, [0.3, 0.1, 0.25], 0.000625, 6.25e-6, 98.56802143818219),
        (
            0.25,
            [-0.25, -0.2, 1.0],
            0.002381314772929859,
            9.251878314567472e-6,
            93.05767058618358,
        ),
        (
            0.5,
            [0.7, 0.5, -0.5],
            0.0016550936522145665,
            1.1133331581733352e-5,
            95.93400595454706,
        ),
        (
            0.75,
            [0.1, -0.4, -0.8],
            5.806299253916631e-5,
            1.490358359029114e-5,
            100.41811321429219,
        ),
    ] {
        CheyetteRoughEuler::new()
            .step(&rates, t, 0.25, &mut rate_state, &z, &mut rate_history)
            .unwrap();
        RoughBergomiEuler::new()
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
    let mut disc = CheyetteRoughEuler::new();
    disc.prepare(&process, &grid);
    let noise = RiemannLiouvilleVolterra::new(1.0, 50, 0.1).unwrap();
    let mut rng = PhiloxRng::new(seed);
    let mut samples = [[OnlineStats::new(); 2]; 3];
    for _ in 0..paths {
        let mut normals = [0.0; 100];
        let mut independent = [0.0; 50];
        let mut increments = [0.0; 50];
        let mut driving = [0.0; 50];
        rng.fill_std_normals(&mut normals).unwrap();
        rng.fill_std_normals(&mut independent).unwrap();
        noise.generate(&normals, &mut increments);
        noise.driving_normals_into(&normals, &mut driving);
        let mut state = [0.0; 2];
        let mut history = [0.0];
        for index in 0..grid.get_num_steps() {
            let interval = StepInterval {
                index,
                t: grid.get_time(index).unwrap(),
                dt: grid.get_dt(index).unwrap(),
            };
            let z = [independent[index], increments[index], driving[index]];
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
    // mean through the 50 Euler intervals gives these y moments at steps
    // 11, 26 and 50. Preserve the 5% statistical band on variance.
    let moments = cheyette_moments(24680, 200_000);
    for ([_, y], expected) in moments.into_iter().zip([
        5.467118515358427e-6,
        1.280685915111524e-5,
        2.4278915197907964e-5,
    ]) {
        assert!((y.get_mean().unwrap().unwrap() / expected - 1.0).abs() < 0.05);
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn stochastic_increment_sum_has_zero_mean() {
    // The rate state retains its drift. Its independently integrated Euler
    // mean at rho=1 includes that drift but no contribution from the noise.
    let [x, _] = cheyette_moments(13579, 100_000)[2];
    let mean = x.get_mean().unwrap().unwrap();
    assert!((mean - 1.1902935545739179e-5).abs() < 5.0 * x.get_stderr().unwrap().unwrap());
}

fn fractional_payoff(h: f64, eta: f64, rho: f64, seed: u64, mut payoff: impl Payoff) -> f64 {
    let process = bergomi(h, eta, rho);
    let grid = TimeGrid::uniform(1.0, 100).unwrap();
    let mut disc = RoughBergomiEuler::new();
    disc.prepare(&process, &grid);
    let noise = RiemannLiouvilleVolterra::new(1.0, 100, h).unwrap();
    let mut rng = PhiloxRng::new(seed);
    let mut stats = OnlineStats::new();
    let mut normals = [0.0; 200];
    let mut increments = [0.0; 100];
    let mut drivers = [0.0; 100];
    for _ in 0..200_000 {
        rng.fill_std_normals(&mut normals).unwrap();
        noise.generate(&normals, &mut increments);
        noise.driving_normals_into(&normals, &mut drivers);
        let path = FractionalPath {
            time_grid: &grid,
            process: &process,
            disc: &disc,
            initial_state: &[100.0],
            currency: Currency::USD,
            fbm_increments: &increments,
            fbm_z_index: 1,
            aux: Some((2, &drivers)),
        };
        let value = simulate_path_fractional(
            &mut rng,
            &path,
            &mut payoff,
            &mut [0.0],
            &mut [0.0; 3],
            &mut [0.0],
            None,
        )
        .unwrap();
        stats.update(value).unwrap();
    }
    stats.get_mean().unwrap().unwrap()
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn rbergomi_spot_is_a_martingale() {
    // At zero carry a forward struck at spot has zero PV. The original
    // 1.5% spot band allows for sampling error under strong leverage.
    for (h, eta, rho) in [(0.1, 1.9, -0.9), (0.07, 2.5, -0.7)] {
        let pv = fractional_payoff(h, eta, rho, 424242, Forward::long(100.0, 1.0, 100));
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
    let grid = TimeGrid::uniform(1.0, 100).unwrap();
    let mut disc = RoughBergomiEuler::new();
    disc.prepare(&process, &grid);
    let noise = RiemannLiouvilleVolterra::new(1.0, 100, 0.1).unwrap();
    let mut rng = PhiloxRng::new(20240517);
    let mut spot_rng = rng.substream(1);
    let mut samples = [OnlineStats::new(); 2];
    for _ in 0..200_000 {
        let mut normals = [0.0; 200];
        let mut independent = [0.0; 100];
        let mut increments = [0.0; 100];
        let mut drivers = [0.0; 100];
        rng.fill_std_normals(&mut normals).unwrap();
        spot_rng.fill_std_normals(&mut independent).unwrap();
        noise.generate(&normals, &mut increments);
        noise.driving_normals_into(&normals, &mut drivers);
        let mut spot = [100.0];
        let mut history = [0.0];
        for index in 0..grid.get_num_steps() {
            let interval = StepInterval {
                index,
                t: grid.get_time(index).unwrap(),
                dt: grid.get_dt(index).unwrap(),
            };
            let z = [independent[index], increments[index], drivers[index]];
            disc.step_at(interval, &process, &mut spot, &z, &mut history)
                .unwrap();
            if let Some(pos) = [49, 99].iter().position(|&i| i == index) {
                let mut next = spot;
                let mut continuation = history;
                disc.step(
                    &process,
                    grid.get_time(index + 1).unwrap(),
                    0.01,
                    &mut next,
                    &[0.0; 3],
                    &mut continuation,
                )
                .unwrap();
                samples[pos]
                    .update(stable_positive_log_ratio(next[0], spot[0]).unwrap())
                    .unwrap();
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
        European::new(OptionType::Call, 100.0, 1.0, 100),
    );
    assert!((pv / 7.965567455405804 - 1.0).abs() < 0.03, "PV={pv}");
}

#[test]
fn path_summary_strong_error_is_rms_of_terminal_differences() {
    use finstack_quant_models::monte_carlo::simulate::PathSummary;
    let summary = |values: Vec<f64>| PathSummary {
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
