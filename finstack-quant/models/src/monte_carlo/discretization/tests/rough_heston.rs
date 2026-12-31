use super::super::super::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
use super::*;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::math::fractional::HurstExponent;

fn make_process() -> RoughHestonProcess {
    let hurst = HurstExponent::new(0.1).expect("valid hurst");
    let params = RoughHestonParams::new(
        0.05,
        0.02,
        hurst,
        HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
    )
    .expect("valid rough model");
    RoughHestonProcess::new(params)
}

fn uniform_grid(n: usize, t_max: f64) -> Vec<f64> {
    finstack_quant_core::math::time_grid::TimeGrid::uniform(t_max, n)
        .unwrap()
        .get_times()
        .to_vec()
}

#[test]
fn test_construction_valid() {
    let times = uniform_grid(100, 1.0);
    let disc = RoughHestonHybrid::new(&times, &make_process());
    assert!(disc.is_ok());
}

#[test]
fn checked_rough_heston_origin_and_budget() {
    let process = make_process();
    assert!(RoughHestonHybrid::new(&[], &process).is_err());
    assert!(RoughHestonHybrid::new(&[0.], &process).is_ok());
    assert!(RoughHestonHybrid::new(&uniform_grid(8001, 1.), &process).is_err());
    let changed = RoughHestonParams::new(
        0.05,
        0.05,
        HurstExponent::new(0.1).unwrap(),
        process.params().model,
    )
    .unwrap();
    let plan = RoughHestonHybrid::new(&[0., 1.], &process).unwrap();
    assert!(
        plan.validate_grid(
            &RoughHestonProcess::new(changed),
            &finstack_quant_core::math::time_grid::TimeGrid::uniform(1., 1).unwrap()
        )
        .is_err()
    );
}

#[test]
fn test_single_step_zero_shocks() {
    let process = make_process();
    let times = uniform_grid(10, 1.0);
    let disc = RoughHestonHybrid::new(&times, &process).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.0, 0.0, 0.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, 0.1, &mut x, &z, &mut work)
        .expect("valid simulation step");

    assert!(x[0] > 0.0, "Spot must remain positive");
    assert!(
        (x[0] - 100.0).abs() < 5.0,
        "Spot should stay near 100 with zero shocks: got {}",
        x[0]
    );
    assert!(x[1] >= 0.0, "Variance must be non-negative");
}

#[test]
fn test_single_step_deterministic() {
    let process = make_process();

    let times = vec![0.0, 0.01];
    let disc = RoughHestonHybrid::new(&times, &process).expect("valid");

    let s0 = 100.0;
    let v0 = 0.04;
    let dt = 0.01_f64;
    let z_indep = 0.5;
    let z_vol = 0.3;

    let mut x = vec![s0, v0];
    let z = vec![z_indep, z_vol, 0.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // Independent Python evaluation of Andersen's exponential branch for both
    // half-mean draws, with math.gamma and math.erfc.
    assert!((x[1] - 0.009617349332574087).abs() < 1e-14);
    assert!((x[0] - 101.06616242816335).abs() < 1e-11);
    assert!((work[0] - -0.14513833159878917).abs() < 1e-14);
    assert_eq!(work.len(), 1);
}

#[test]
fn test_volterra_integral_accumulates_history() {
    let process = make_process();
    let n = 5;
    let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(0.05, n).unwrap();
    let times = grid.get_times();
    let disc = RoughHestonHybrid::new(times, &process).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.1, 0.1, 0.1]; // Small constant shocks
    let mut work = vec![0.0; disc.work_size(&process)];

    for (&t, &dt_step) in times.iter().zip(grid.get_dts()) {
        disc.step(&process, t, dt_step, &mut x, &z, &mut work)
            .expect("valid simulation step");
    }

    assert_eq!(work.len(), n);

    assert!(x[1] >= 0.0, "Variance must be non-negative");
}

/// Independent Python evaluation of Andersen's two branches for the half-mean
/// draws. The 1% and 50% cells use the exponential branch, the unit cell of
/// the path test below the quadratic one.
#[test]
fn one_cell_draws_match_independent_quadratic_exponential_laws() {
    let step = |dt: f64, vol_of_vol: f64, z: [f64; 3]| {
        let params = RoughHestonParams::new(
            0.05,
            0.02,
            HurstExponent::new(0.1).unwrap(),
            HestonParams::new(0.04, 2.0, 0.04, vol_of_vol, -0.7).unwrap(),
        )
        .unwrap();
        let process = RoughHestonProcess::new(params);
        let disc = RoughHestonHybrid::new(&[0.0, dt], &process).unwrap();
        let mut x = [100.0, 0.04];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, 0.0, dt, &mut x, &z, &mut work).unwrap();
        x
    };
    for (dt, vol_of_vol, z, spot, variance) in [
        (
            0.01,
            0.3,
            [0., 0., 0.],
            100.77666994082726,
            0.002357914281040139,
        ),
        (
            0.01,
            0.3,
            [0., 1., 0.],
            99.01966521127056,
            0.0486924478097207,
        ),
        (
            0.01,
            0.3,
            [0., 0., 1.],
            100.76580638765549,
            0.04547955644879476,
        ),
        (
            0.01,
            0.3,
            [1., 0., 0.],
            101.82949478473826,
            0.002357914281040139,
        ),
        (0.5, 0.6, [0., -1., -1.], 105.06595466822574, 0.0),
        (
            0.5,
            0.6,
            [0., 3., -2.],
            46.44729550104286,
            0.3921199943376132,
        ),
    ] {
        let x = step(dt, vol_of_vol, z);
        assert!((x[0] - spot).abs() < 1e-11, "{dt} {z:?}: spot {}", x[0]);
        assert!(
            (x[1] - variance).abs() < 1e-14,
            "{dt} {z:?}: variance {}",
            x[1]
        );
    }
}

/// Fast mean reversion after a variance spike takes the conditional mean of
/// the third cell below zero. The variance is then exactly zero, and later
/// cells recover.
#[test]
fn a_negative_conditional_mean_gives_zero_variance_and_does_not_absorb() {
    let params = RoughHestonParams::new(
        0.,
        0.,
        HurstExponent::new(0.1).unwrap(),
        HestonParams::new(0.09, 5.0, 0.04, 0.6, -0.7).expect("valid Heston parameters"),
    )
    .unwrap();
    let process = RoughHestonProcess::new(params);
    let times = [0.0, 0.04, 0.08, 0.12, 0.16, 0.2];
    let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(times.to_vec()).unwrap();
    let disc = RoughHestonHybrid::new(&times, &process).unwrap();
    let mut x = [100.0, 0.09];
    let mut work = vec![0.0; disc.work_size(&process)];
    // Independent Python recursion on the same normals.
    for (k, (z, spot, variance)) in [
        ([0.0, -1.0, 2.0], 101.47074199564929, 0.22331282059471855),
        ([0.5, -1.0, 2.5], 104.55338887291332, 0.14078443497839005),
        ([-0.4, -0.2, 0.6], 102.90662213709274, 0.0),
        ([0.3, 0.8, 1.4], 103.72123702327364, 0.02190065472211335),
        ([0.1, 1.2, 0.5], 103.98766668018462, 0.007671536174815111),
    ]
    .into_iter()
    .enumerate()
    {
        disc.step(&process, times[k], grid.get_dts()[k], &mut x, &z, &mut work)
            .unwrap();
        assert!((x[0] - spot).abs() < 1e-11, "spot {k}: {}", x[0]);
        assert!((x[1] - variance).abs() < 1e-14, "variance {k}: {}", x[1]);
    }
}

#[test]
fn invalid_opening_variance_is_rejected() {
    let process = make_process();
    let disc = RoughHestonHybrid::new(&[0.0, 0.01], &process).unwrap();
    for variance in [-1e-12, f64::NAN, f64::INFINITY] {
        let mut work = vec![0.0; disc.work_size(&process)];
        assert!(
            disc.step(
                &process,
                0.0,
                0.01,
                &mut [100.0, variance],
                &[0.0; 3],
                &mut work
            )
            .is_err()
        );
    }
}

/// With positive correlation the correlated draw needs a finite exponential
/// moment. The bound 5 rho sigma D / (1 + kappa D) < 3 fails for one 1-year
/// cell (12.6 / 3.24 by hand) and holds for 100 cells.
#[test]
fn a_grid_without_a_finite_spot_mean_is_rejected_before_simulation() {
    for (rho, steps, valid) in [(0.9, 1, false), (0.9, 100, true), (-0.9, 1, true)] {
        let params = RoughHestonParams::new(
            0.05,
            0.02,
            HurstExponent::new(0.1).unwrap(),
            HestonParams::new(0.04, 2.0, 0.04, 2.5, rho).unwrap(),
        )
        .unwrap();
        let process = RoughHestonProcess::new(params);
        let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, steps).unwrap();
        let checked = RoughHestonHybrid::new(grid.get_times(), &process);
        assert_eq!(
            checked.is_ok(),
            valid,
            "rho {rho}, {steps} steps: {checked:?}"
        );
    }
}

/// With `v0 = theta` the variance mean stays at `theta` on every node. At this
/// roughness many draws are zero, and a floored Gaussian step raises the mean
/// by 13%.
#[test]
fn rough_variance_keeps_its_stationary_mean() {
    use crate::monte_carlo::simulate::{
        PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    };

    let params = RoughHestonParams::new(
        0.,
        0.,
        HurstExponent::new(0.1).unwrap(),
        HestonParams::new(0.04, 0.3, 0.04, 0.3, -0.7).unwrap(),
    )
    .unwrap();
    let summary = simulate_paths(&PathSimulationSpec {
        process: ProcessSpec::RoughHeston(params),
        scheme: SchemeSpec::RoughHestonHybrid,
        initial_state: vec![100.0],
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 50,
        },
        num_paths: 40_000,
        seed: 98765,
        antithetic: false,
        use_parallel: false,
    })
    .unwrap();
    let values = summary.terminal_values(1).unwrap().unwrap();
    let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
    for value in values {
        stats.update(value).unwrap();
    }
    let mean = stats.get_mean().unwrap().unwrap();
    let stderr = stats.get_stderr().unwrap().unwrap();
    assert!(
        (mean - 0.04).abs() < 4.0 * stderr,
        "variance mean {mean}, stderr {stderr}"
    );
}

/// Analytic mean from the Mittag-Leffler solution of the fractional mean ODE.
#[test]
fn variance_mean_matches_fractional_riccati_mean() {
    use crate::monte_carlo::simulate::{
        PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    };

    let h = 0.25_f64;
    let (r, q, kappa, theta, vol_of_vol, rho, v0) =
        (0.0, 0.0, 2.0_f64, 0.06_f64, 0.15_f64, -0.5, 0.03_f64);
    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = RoughHestonParams::new(
        r,
        q,
        hurst,
        HestonParams::new(v0, kappa, theta, vol_of_vol, rho).expect("valid Heston parameters"),
    )
    .expect("valid rough model");
    let summary = simulate_paths(&PathSimulationSpec {
        process: ProcessSpec::RoughHeston(params),
        scheme: SchemeSpec::RoughHestonHybrid,
        initial_state: vec![100.0],
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 50,
        },
        num_paths: 20_000,
        seed: 98765,
        antithetic: false,
        use_parallel: false,
    })
    .unwrap();
    let values = summary.terminal_values(1).unwrap().unwrap();
    let mc_mean = finstack_quant_core::math::stats::mean(&values)
        .unwrap()
        .unwrap();
    // E_.75(-2), 80-term series (Python math.fsum). The 2% relative band
    // covers Monte Carlo noise and the first-order mean-reversion error of
    // 50 cells (0.17%, independent deterministic recursion).
    let reference = 0.053937645497611396;
    assert!(
        (mc_mean - reference).abs() < 0.02 * reference,
        "variance mean {mc_mean}"
    );
}

struct RiccatiReferenceCase {
    hurst: f64,
    kappa: f64,
    theta: f64,
    vol_of_vol: f64,
    rho: f64,
    v0: f64,
    expiry: f64,
    reference: f64,
}

/// At-the-money call on the default 100-step grid against an independent
/// fractional Riccati solution.
// Fractional Adams, 800 steps, and Lewis inversion with 160 Legendre
// nodes in NumPy; halving the steps moves each price by less than 6e-6.
// The half-year price is from 2048 steps and 96 nodes. Zero rates, spot
// and strike 100. The 2% band holds the scheme's own bias (-0.9% to +0.1%
// in independent NumPy runs) and three sampling errors.
fn assert_mc_atm_price_matches_riccati(case: RiccatiReferenceCase) {
    use super::super::super::rng::philox::PhiloxRng;
    use crate::monte_carlo::{
        engine::{McEngine, McEngineConfig, McPricingInputs},
        payoff::vanilla::European,
    };
    use finstack_quant_core::currency::Currency;

    let process = RoughHestonProcess::new(
        RoughHestonParams::new(
            0.0,
            0.0,
            HurstExponent::new(case.hurst).unwrap(),
            HestonParams::new(case.v0, case.kappa, case.theta, case.vol_of_vol, case.rho)
                .expect("valid Heston parameters"),
        )
        .expect("valid rough model"),
    );
    let config = McEngineConfig::uniform(200_000, case.expiry, 100, true, true).unwrap();
    let disc = RoughHestonHybrid::new(config.time_grid.get_times(), &process).unwrap();
    let price = McEngine::new(config)
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(192837, 0),
            process: &process,
            disc: &disc,
            initial_state: &[100.0, case.v0],
            payoff: &European::new(crate::types::OptionType::Call, 100.0, 1.0, 100)
                .expect("valid payoff"),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .unwrap()
        .estimate
        .mean
        .amount();
    assert!(
        (price - case.reference).abs() < 0.02 * case.reference,
        "H {}: price {price} vs {}",
        case.hurst,
        case.reference
    );
}

#[test]
fn mc_atm_price_matches_riccati_h005_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.05,
        kappa: 1e-6,
        theta: 0.0256,
        vol_of_vol: 0.40,
        rho: -0.65,
        v0: 0.0256,
        expiry: 1.0,
        reference: 4.54711795,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h010_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.10,
        kappa: 0.3,
        theta: 0.04,
        vol_of_vol: 0.30,
        rho: -0.70,
        v0: 0.04,
        expiry: 1.0,
        reference: 6.92385092,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h012_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.12,
        kappa: 0.1,
        theta: 0.04,
        vol_of_vol: 0.33,
        rho: -0.68,
        v0: 0.04,
        expiry: 1.0,
        reference: 6.62021432,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h020_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.20,
        kappa: 1.0,
        theta: 0.04,
        vol_of_vol: 0.30,
        rho: -0.70,
        v0: 0.04,
        expiry: 1.0,
        reference: 7.33878600,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h035_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.35,
        kappa: 2.0,
        theta: 0.04,
        vol_of_vol: 0.60,
        rho: -0.70,
        v0: 0.09,
        expiry: 1.0,
        reference: 8.74828427,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h010_pos_rho_1y() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.10,
        kappa: 1.0,
        theta: 0.04,
        vol_of_vol: 0.50,
        rho: 0.60,
        v0: 0.04,
        expiry: 1.0,
        reference: 7.13136563,
    });
}

#[test]
fn mc_atm_price_matches_riccati_h010_6m() {
    assert_mc_atm_price_matches_riccati(RiccatiReferenceCase {
        hurst: 0.10,
        kappa: 2.0,
        theta: 0.04,
        vol_of_vol: 0.30,
        rho: -0.70,
        v0: 0.04,
        expiry: 0.5,
        reference: 5.31604420689591,
    });
}

#[test]
fn test_spot_stays_positive_under_large_shocks() {
    let process = make_process();
    let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(0.1, 10).unwrap();
    let disc = RoughHestonHybrid::new(grid.get_times(), &process).expect("valid");

    for z in [
        [-3., -1.5, 0.75],
        [-2., -1., 0.5],
        [2., 1., -0.5],
        [3., 1.5, -0.75],
    ] {
        let mut x = vec![100.0, 0.04];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(
            &process,
            0.0,
            grid.get_dt(0).unwrap(),
            &mut x,
            &z,
            &mut work,
        )
        .expect("valid simulation step");

        assert!(
            x[0] > 0.0,
            "Spot must remain positive with z={z:?}: got {}",
            x[0]
        );
        assert!(
            x[1] >= 0.0,
            "Variance must be non-negative with z={z:?}: got {}",
            x[1]
        );
    }
}

#[test]
fn uniform_and_non_uniform_kernels_match_independent_integrals() {
    // Independent Python recursion: gamma-normalized cell weights, implicit mean
    // reversion and Andersen's two branches. One state per time step.
    type Case = (
        &'static [f64],
        &'static [[f64; 3]],
        &'static [[f64; 2]],
        &'static [f64],
        bool,
    );
    const CASES: &[Case] = &[
        (
            &[0.0, 1.0],
            &[[0.16918234906699603, 0.9427546655283462, 0.08489768280241602]],
            &[[92.23861745980952, 0.05347379535896203]],
            &[0.021889253998281885],
            true,
        ),
        (
            &[
                0.0, 0.0625, 0.125, 0.1875, 0.25, 0.3125, 0.375, 0.4375, 0.5, 0.5625, 0.625,
                0.6875, 0.75, 0.8125, 0.875, 0.9375, 1.0,
            ],
            &[
                [0.16918234906699603, 0.9427546655283462, 0.08489768280241602],
                [0.3334870921408144, 0.7775727187509279, 0.16918234906699603],
                [0.4881772468829075, 0.5233659512516495, 0.25224540863437805],
                [0.6287930240184686, 0.20923866589141926, 0.3334870921408144],
                [0.7512804051402927, -0.12884449429552486, 0.4123207817434248],
                [0.852108021949363, -0.45217616214091194, 0.4881772468829075],
                [0.9283689672491667, -0.7237378787025689, 0.5605087544987443],
                [0.9778646024353163, -0.912438361391958, 0.6287930240184686],
                [0.999167945271476, -0.9966731657160466, 0.6925369985634013],
                [0.9916648104524686, -0.9667981925794609, 0.7512804051402927],
                [0.955571516852944, -0.8262338476412722, 0.8045990781119691],
                [0.8919286509533796, -0.5910734367830314, 0.852108021949363],
                [0.8025710662467472, -0.2882406327528816, 0.8934641911498635],
                [0.6900749835569361, 0.0475930341377887, 0.9283689672491667],
                [0.5576837173914166, 0.37797774271298107, 0.956570315040986],
                [0.4092141696720173, 0.6650875266792828, 0.9778646024353163],
            ],
            &[
                [98.49015993946281, 0.04923941039624734],
                [98.21787603808329, 0.058245569698168624],
                [99.87385676256261, 0.05274124197506566],
                [103.47545501920106, 0.038242943387567285],
                [108.38546220562986, 0.021853883337667288],
                [112.87271569340302, 0.018121046312240218],
                [117.35152022219617, 0.01704641834371539],
                [121.94157822484328, 0.01705540607384295],
                [126.66896313850941, 0.017541213740401428],
                [131.50291664197658, 0.018216662637776028],
                [136.3728947612638, 0.018928029694265717],
                [141.17977997541695, 0.019585456236511527],
                [145.80569065945895, 0.020133272174378044],
                [150.1240829855528, 0.020536074243690416],
                [154.01051304058902, 0.020771595496438016],
                [157.05202425468593, 0.023031824469993894],
            ],
            &[
                0.13295746180251644,
                0.07851755601563,
                0.0019266015459932333,
                -0.07199336776208537,
                -0.11604471115844552,
                -0.0790686288864795,
                -0.06180461455469052,
                -0.05227258210328913,
                -0.04634785833279978,
                -0.042267673635119074,
                -0.039178872578068395,
                -0.036631835313835195,
                -0.034375389861047025,
                -0.03226431289858857,
                -0.03021381629481789,
                -0.017776034670117437,
            ],
            true,
        ),
        (
            &[0.0, 0.01, 0.03, 0.08, 0.2, 0.5, 1.0],
            &[
                [0.9582438755126972, 0.28595222510483553, -0.4791219377563486],
                [0.8364626499151869, 0.5480239367918736, -0.41823132495759346],
                [0.6448265472400013, 0.764328937025505, -0.32241327362000066],
                [0.3993395294062732, 0.9168031087717669, -0.1996697647031366],
                [
                    0.12050276936736662,
                    0.9927129910375885,
                    -0.06025138468368331,
                ],
                [-0.1683974479490768, 0.9857191788355535, 0.0841987239745384],
            ],
            &[
                [101.57959898698634, 0.006639095724767649],
                [102.68310131192335, 0.015273593309035431],
                [103.39245078848232, 0.03015491977928],
                [102.16505976300485, 0.04840414659118439],
                [96.57124653313083, 0.06113491218938303],
                [86.07424422419886, 0.06815135653570598],
            ],
            &[
                -0.14920729197817245,
                0.01638909101774115,
                0.10053366775233846,
                0.09960263304895424,
                0.05525436507925999,
                0.023592800654324647,
            ],
            false,
        ),
    ];
    let process = make_process();
    for &(times, shocks, states, history, uniform) in CASES {
        let disc = RoughHestonHybrid::new(times, &process).unwrap();
        assert_eq!(
            matches!(disc.kernel.as_ref(), VolterraKernel::Uniform { .. }),
            uniform
        );
        let mut state = [100.0, 0.04];
        let mut work = vec![0.0; disc.work_size(&process)];
        let grid =
            finstack_quant_core::math::time_grid::TimeGrid::from_times(times.to_vec()).unwrap();
        assert_eq!(grid.get_num_steps(), shocks.len());
        assert_eq!(states.len(), shocks.len());
        for (k, (shock, expected)) in shocks.iter().zip(states).enumerate() {
            disc.step(
                &process,
                times[k],
                grid.get_dts()[k],
                &mut state,
                shock,
                &mut work,
            )
            .unwrap();
            assert!(
                (state[0] - expected[0]).abs() < 1e-11,
                "spot {k}: {state:?}"
            );
            assert!(
                (state[1] - expected[1]).abs() < 1e-13,
                "variance {k}: {state:?}"
            );
        }
        assert_eq!(history.len(), work.len());
        for (actual, expected) in work.iter().zip(history) {
            assert!(
                (actual - expected).abs() < 1e-13,
                "work {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn adjacent_event_requires_its_own_rough_heston_kernel() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::math::time_grid::TimeGrid;

    let knots = [0.0, 0.5000000000000001, 1.0];
    let shifted = TimeGrid::from_times(knots.to_vec())?;
    let canonical = TimeGrid::uniform(1.0, 2)?;
    let process = make_process();
    let scheme = RoughHestonHybrid::new(shifted.get_times(), &process)?;
    scheme.validate_grid(&process, &shifted)?;
    assert!(scheme.validate_grid(&process, &canonical).is_err());
    assert!(matches!(
        scheme.kernel.as_ref(),
        VolterraKernel::General { .. }
    ));
    Ok(())
}

#[test]
fn old_cell_weights_preserve_the_width_on_both_layouts() -> finstack_quant_core::Result<()> {
    // 70-digit decimal power differences divided by Python math.gamma(1.6).
    // The absolute bounds allow binary64 log-Gamma and exponent rounding.
    let process = make_process();
    let uniform = RoughHestonHybrid::new(&uniform_grid(4096, 4096.), &process)?;
    let (row, _) = uniform.kernel.cells(4095);
    assert!((row[0] - 0.02410607266898688).abs() < 2e-16);

    // The final receiving time 2^60 and the lag back to t=1 round identically.
    let graded = RoughHestonHybrid::new(&[0., 1., 1.152_921_504_606_847e18], &process)?;
    let (row, _) = graded.kernel.cells(1);
    assert!((row[0] - 4.002481534731825e-8).abs() < 4e-22);
    Ok(())
}
