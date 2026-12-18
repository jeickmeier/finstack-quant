use super::super::super::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
use super::*;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::math::fractional::HurstExponent;

fn make_process() -> RoughHestonProcess {
    let hurst = HurstExponent::new(0.1).expect("valid hurst");
    let params = RoughHestonParams {
        r: 0.05,
        q: 0.02,
        hurst,
        model: HestonParams {
            v0: 0.04,
            kappa: 2.0,
            theta: 0.04,
            vol_of_vol: 0.3,
            rho: -0.7,
        },
    };
    RoughHestonProcess::new(params)
}

fn uniform_grid(n: usize, t_max: f64) -> Vec<f64> {
    finstack_quant_core::math::time_grid::TimeGrid::uniform(t_max, n)
        .unwrap()
        .times()
        .to_vec()
}

#[test]
fn test_construction_valid() {
    let times = uniform_grid(100, 1.0);
    let disc = RoughHestonHybrid::new(&times, 0.1);
    assert!(disc.is_ok());
}

#[test]
fn test_construction_too_few_points() {
    let res = RoughHestonHybrid::new(&[0.0], 0.1);
    assert!(res.is_err());
}

#[test]
fn test_construction_hurst_out_of_range() {
    let times = uniform_grid(10, 1.0);
    assert!(RoughHestonHybrid::new(&times, 0.0).is_err());
    assert!(RoughHestonHybrid::new(&times, 0.5).is_err());
    assert!(RoughHestonHybrid::new(&times, 0.6).is_err());
}

#[test]
fn test_single_step_zero_shocks() {
    let process = make_process();
    let times = uniform_grid(10, 1.0);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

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
    let h = 0.1;

    let times = vec![0.0, 0.01];
    let disc = RoughHestonHybrid::new(&times, h).expect("valid");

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

    // Python math.gamma, exact power-kernel integral, zero bridge.
    assert!((x[1] - 0.05271072982651888).abs() < 1e-12);
    assert!((x[0] - 100.30460582645675).abs() < 1e-10);
    assert!((work[0] - 0.18).abs() < 1e-14);
    assert_eq!(&work[1..], &[0.0, 1.0]);
}

#[test]
fn test_volterra_integral_accumulates_history() {
    let process = make_process();
    let n = 5;
    let times = uniform_grid(n, 0.05);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.1, 0.1, 0.1]; // Small constant shocks
    let mut work = vec![0.0; disc.work_size(&process)];

    for i in 0..n {
        let t = times[i];
        let dt_step = times[i + 1] - times[i];
        disc.step(&process, t, dt_step, &mut x, &z, &mut work)
            .expect("valid simulation step");
    }

    let step_count = work[2 * n] as usize;
    assert_eq!(step_count, n, "Step counter should track executed steps");

    assert!(x[1] >= 0.0, "Variance must be non-negative");
}

/// Analytic Gaussian kernel projections on the driver and orthogonal bridge.
/// Separate step values pin the variance, covariance and spot response.
#[test]
fn near_field_noise_has_exact_variance_and_brownian_covariance() {
    let process = make_process();
    let disc = RoughHestonHybrid::new(&[0.0, 0.01], 0.1).unwrap();
    // Integral power .6, gamma(.6) normalized. Python math at 1% of a year.
    for (z, spot, variance) in [
        ([0., 0., 0.], 100.01000050001667, 0.04),
        ([0., 1., 0.], 98.61961589479402, 0.0823690994217296),
        ([0., 0., 1.], 100.01000050001667, 0.07789607458097378),
    ] {
        let mut x = [100.0, 0.04];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .unwrap();
        assert!((x[0] - spot).abs() < 1e-12);
        assert!((x[1] - variance).abs() < 1e-14);
    }
}

/// Analytic mean from the Mittag-Leffler solution of the fractional mean ODE.
#[test]
fn variance_mean_matches_fractional_riccati_mean() {
    use crate::monte_carlo::simulate::{
        PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    };

    // Milder parameters keep the V ≥ 0 floor mostly inactive so the
    // linear mean ODE is the right reference.
    let h = 0.25_f64;
    let (r, q, kappa, theta, vol_of_vol, rho, v0) =
        (0.0, 0.0, 2.0_f64, 0.06_f64, 0.15_f64, -0.5, 0.03_f64);
    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = RoughHestonParams {
        r,
        q,
        hurst,
        model: HestonParams {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        },
    };
    let summary = simulate_paths(&PathSimulationSpec {
        process: ProcessSpec::RoughHeston(params),
        scheme: SchemeSpec::Default,
        initial_state: vec![100.0],
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 50,
        },
        num_paths: 20_000,
        seed: 98765,
        antithetic: false,
        fbm: None,
    })
    .unwrap();
    let values = summary.terminal_values(1).unwrap().unwrap();
    let mc_mean = finstack_quant_core::math::stats::mean(&values)
        .unwrap()
        .unwrap();
    // E_.75(-2), 80-term series (Python math.fsum). The 2% relative
    // band accommodates Monte Carlo noise and the positive variance floor.
    let reference = 0.053937645497611396;
    assert!(
        (mc_mean - reference).abs() < 0.02 * reference,
        "variance mean {mc_mean}"
    );
}

/// MC ATM call price vs the (post-B1/M7) rough-Heston Fourier pricer.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn mc_atm_price_matches_fourier_pricer() {
    use super::super::super::rng::philox::PhiloxRng;
    use crate::monte_carlo::{
        engine::{McEngine, McEngineConfig, McPricingInputs},
        payoff::vanilla::European,
    };
    use crate::volatility::rough_heston::RoughHestonFourierParams;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::math::fractional::HurstExponent;

    let h = 0.1_f64;
    let (r, q, kappa, theta, vol_of_vol, rho, v0) =
        (0.0, 0.0, 2.0_f64, 0.04_f64, 0.3_f64, -0.7, 0.04_f64);
    let (s0, strike, t_end) = (100.0_f64, 100.0_f64, 0.5_f64);

    let fourier = RoughHestonFourierParams::new(v0, kappa, theta, vol_of_vol, rho, h)
        .expect("valid fourier params");
    let fourier_price = fourier
        .price_european(
            &crate::types::OptionContractParams {
                spot: s0,
                strike,
                rate: r,
                dividend_yield: q,
                time_to_expiry: t_end,
                option_type: crate::types::OptionType::Call,
            },
            &crate::volatility::rough_heston::RoughHestonControls::new(0.001, 0.001).unwrap(),
        )
        .unwrap();
    // Independent fractional Riccati product integration, 2048 steps,
    // Lewis inversion with 96 Gauss-Legendre nodes. Fourier budget 0.001.
    let reference = 5.31604420689591;
    assert!((fourier_price - reference).abs() < 0.001);

    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = RoughHestonParams {
        r,
        q,
        hurst,
        model: HestonParams {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        },
    };
    let process = RoughHestonProcess::new(params);

    // Positive-part Euler converges slowly at small H. On this fixture,
    // 200 steps give about 4.5% pricing bias (roughly ten sampling standard
    // errors); the one-step raw variance is negative with probability
    // about 21%, so clipping already raises its mean from 0.04 to 0.04586.
    // Use 1600 steps to resolve that discretization bias, preserving the
    // original price tolerance and plain Monte Carlo estimator. The
    // O(n²) Volterra history makes this deliberately an ignored slow test.
    let num_paths = 100_000usize;
    let price = |n| {
        let times = uniform_grid(n, t_end);
        let disc = RoughHestonHybrid::new(&times, h).expect("valid");

        let engine = McEngine::new(
            McEngineConfig::uniform(num_paths, t_end, n)
                .unwrap()
                .antithetic(false),
        );
        engine
            .price(McPricingInputs {
                rng: &PhiloxRng::new(192837),
                process: &process,
                disc: &disc,
                initial_state: &[s0, v0],
                payoff: &European::new(crate::types::OptionType::Call, strike, 1.0, n),
                currency: Currency::USD,
                discount_factor: 1.0,
            })
            .expect("rough Heston MC")
            .estimate
            .mean
            .amount()
    };
    let coarse = price(50);
    let fine = price(1600);
    assert!((fine - reference).abs() < (coarse - reference).abs());
    assert!(
        (fine - reference).abs() < 0.03 * reference,
        "fine MC {fine}"
    );
    assert!((fine - fourier_price).abs() < 0.03 * fourier_price);
}

#[test]
fn test_spot_stays_positive_under_large_shocks() {
    let process = make_process();
    let times = uniform_grid(10, 0.1);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    for &z_val in &[-3.0, -2.0, 2.0, 3.0] {
        let mut x = vec![100.0, 0.04];
        let z = vec![z_val, z_val * 0.5, -z_val * 0.25];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            x[0] > 0.0,
            "Spot must remain positive with z={z_val}: got {}",
            x[0]
        );
        assert!(
            x[1] >= 0.0,
            "Variance must be non-negative with z={z_val}: got {}",
            x[1]
        );
    }
}

#[test]
fn uniform_and_non_uniform_kernels_match_independent_integrals() {
    // NumPy integration of the piecewise constant integrand, gamma-normalized
    // power kernel and independent Brownian bridge. One state per time step.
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
            &[[90.68106820939093, 0.10840550387579652]],
            &[0.05656527993170077, 0.0, 1.0],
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
                [97.40132272360582, 0.09184167773251802],
                [95.0734967874197, 0.11438699042490484],
                [94.7698865603038, 0.1125232749895026],
                [97.04600693988225, 0.09284932740071579],
                [101.68708677597634, 0.06479556299924284],
                [107.83672483065186, 0.038364363919517204],
                [114.27027596166634, 0.020452076297329758],
                [120.01361546229234, 0.012388282080326326],
                [125.00593241767989, 0.01057798904863209],
                [129.73785459764048, 0.01135928238451056],
                [134.37432152213808, 0.01422919303218019],
                [138.84992287773193, 0.0202690923160781],
                [142.91020025000665, 0.031404551066781],
                [145.97966248927645, 0.05014340427576072],
                [147.1215417622484, 0.07855140645966377],
                [145.2614098528693, 0.11636619517681557],
            ],
            &[
                0.22626111972680307,
                0.17909239606829436,
                0.06363605297373626,
                -0.06082090017724118,
                -0.15281119189071712,
                -0.18771270780260507,
                -0.16683743745989302,
                -0.11749035230239648,
                -0.07789541332475067,
                -0.06047745835095424,
                -0.0483905037560579,
                -0.03306665778400619,
                -0.00978221595526841,
                0.027311839806511366,
                0.08128060210084853,
                0.14658227456767303,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                16.0,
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
                [100.98311402017588, 0.03395869756873632],
                [101.57362674911641, 0.05362907329079552],
                [101.19847863739369, 0.07500979511156229],
                [97.74412453816376, 0.0965295689773639],
                [87.64240832830573, 0.09866933892689862],
                [72.50291532547615, 0.09527153534273175],
            ],
            &[
                0.17157133506290131,
                0.22631310301900187,
                0.21021619967912722,
                0.14743355746155057,
                0.055873870433644626,
                0.014026593836038173,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                6.0,
            ],
            false,
        ),
    ];
    let process = make_process();
    for &(times, shocks, states, history, uniform) in CASES {
        let disc = RoughHestonHybrid::new(times, 0.1).unwrap();
        assert_eq!(
            matches!(disc.kernel, VolterraKernel::Uniform { .. }),
            uniform
        );
        let mut state = [100.0, 0.04];
        let mut work = vec![0.0; disc.work_size(&process)];
        let grid =
            finstack_quant_core::math::time_grid::TimeGrid::from_times(times.to_vec()).unwrap();
        assert_eq!(grid.num_steps(), shocks.len());
        assert_eq!(states.len(), shocks.len());
        for (k, (shock, expected)) in shocks.iter().zip(states).enumerate() {
            disc.step(
                &process,
                times[k],
                grid.dts()[k],
                &mut state,
                shock,
                &mut work,
            )
            .unwrap();
            assert!(
                (state[0] - expected[0]).abs() < 1e-12,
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
