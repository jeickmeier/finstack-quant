//! Independent payoff and Gaussian-moment regressions for lookbacks and commodities.
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::closed_form::{LookbackPriceParams, lookback_option_price};
use finstack_quant_models::monte_carlo::{
    discretization::schwartz_smith::ExactSchwartzSmith,
    process::schwartz_smith::{SchwartzSmithParams, SchwartzSmithProcess},
    traits::{Discretization, StepInterval},
};
use finstack_quant_models::types::OptionType;

// Independent reflection-principle integrals, evaluated offline with
// 192-point Gauss-Legendre quadrature out to 15 standard deviations.
// Preserve the 1e-8 absolute option price budget across carry regimes.
#[test]
fn lookbacks_match_independent_extremum_integrals_across_carry_and_history() {
    for (carry, discount, maximum, floating, targets) in [
        (
            -0.03,
            1.010050167084168,
            100.0,
            18.452548238499517,
            [25.56790053159992, 15.46739886075824, 1.610662133594822],
        ),
        (
            -0.03,
            1.010050167084168,
            120.0,
            26.82441756500785,
            [33.939769858108264, 23.839268187266583, 1.610662133594822],
        ),
        (
            0.0,
            0.9801986733067553,
            100.0,
            16.647962919805565,
            [26.449949652873112, 16.64796291980556, 2.062323499751336],
        ),
        (
            0.0,
            0.9801986733067553,
            120.0,
            24.017464215759986,
            [33.81945094882754, 24.017464215759983, 2.062323499751336],
        ),
        (
            0.03,
            0.951229424500714,
            100.0,
            15.010268140036032,
            [27.419487265647295, 17.907193020640154, 2.608446384255215],
        ),
        (
            0.03,
            0.951229424500714,
            120.0,
            21.42971949806406,
            [33.838938623675325, 24.326644378668185, 2.608446384255215],
        ),
    ] {
        let put = lookback_option_price(&LookbackPriceParams {
            spot: 100.0,
            strike: None,
            time: 1.0,
            carry,
            discount,
            volatility: 0.2,
            extremum: maximum,
            option_type: OptionType::Put,
        })
        .unwrap();
        assert!((put - floating).abs() < 1e-8);
        for (strike, expected) in [90.0, 100.0, 130.0].into_iter().zip(targets) {
            let call = lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: Some(strike),
                time: 1.0,
                carry,
                discount,
                volatility: 0.2,
                extremum: maximum,
                option_type: OptionType::Call,
            })
            .unwrap();
            assert!(
                (call - expected).abs() < 1e-8,
                "call at {strike}, carry {carry}, maximum {maximum}"
            );
        }
    }
    for (carry, discount, minimum, targets) in [
        (
            -0.03,
            1.010050167084168,
            80.0,
            [0.6537161382481904, 23.046547859712476, 33.147049530554156],
        ),
        (
            -0.03,
            1.010050167084168,
            100.0,
            [0.6537161382481904, 16.46244865333865, 26.56295032418033],
        ),
        (
            0.0,
            0.9801986733067553,
            80.0,
            [0.46944519707414223, 21.831261764914466, 31.633248497982017],
        ),
        (
            0.0,
            0.9801986733067553,
            100.0,
            [0.46944519707414223, 14.687565573192087, 24.48955230625964],
        ),
        (
            0.03,
            0.951229424500714,
            80.0,
            [0.3321581749872375, 20.747810542882647, 30.260104787889787],
        ),
        (
            0.03,
            0.951229424500714,
            100.0,
            [0.3321581749872375, 13.078984886300008, 22.591279131307147],
        ),
    ] {
        for (strike, expected) in [70.0, 100.0, 110.0].into_iter().zip(targets) {
            let put = lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: Some(strike),
                time: 1.0,
                carry,
                discount,
                volatility: 0.2,
                extremum: minimum,
                option_type: OptionType::Put,
            })
            .unwrap();
            assert!(
                (put - expected).abs() < 1e-8,
                "put at {strike}, carry {carry}, minimum {minimum}"
            );
        }
    }
}

#[test]
fn lookback_zero_carry_small_vol_converges_to_locked_in_payoffs() {
    for vol in [0.0, 1e-4] {
        let call = lookback_option_price(&LookbackPriceParams {
            spot: 100.0,
            strike: Some(100.0),
            time: 1.0,
            carry: 0.0,
            discount: 0.9801986733067553,
            volatility: vol,
            extremum: 120.0,
            option_type: OptionType::Call,
        })
        .unwrap();
        let put = lookback_option_price(&LookbackPriceParams {
            spot: 100.0,
            strike: Some(100.0),
            time: 1.0,
            carry: 0.0,
            discount: 0.9801986733067553,
            volatility: vol,
            extremum: 80.0,
            option_type: OptionType::Put,
        })
        .unwrap();
        let floating = lookback_option_price(&LookbackPriceParams {
            spot: 100.0,
            strike: None,
            time: 1.0,
            carry: 0.0,
            discount: 0.9801986733067553,
            volatility: vol,
            extremum: 120.0,
            option_type: OptionType::Put,
        })
        .unwrap();
        for price in [call, put, floating] {
            assert!((price - 19.603973466135105).abs() < 1e-10);
        }
    }
}

#[test]
fn schwartz_smith_joint_moments_match_futures_for_any_step_partition() {
    // Offline 80-digit Decimal integration of the continuous Gaussian
    // transition kernels from Schwartz & Smith (2000), Eq. 9. Columns give
    // the zero and unit normal responses. For |rho|=1 and negligible kappa
    // the independent loading is ill-conditioned (sqrt of a rounded zero).
    // Its separate binary64 bound leaves the covariance column at 1e-13.
    #[derive(serde::Deserialize)]
    struct Reference {
        kappa: f64,
        rho: f64,
        forward: f64,
        terminal: [f64; 2],
        transitions: [[[f64; 2]; 3]; 5],
        independent_y_tolerance: f64,
    }
    let cases: [Reference; 10] =
        serde_json::from_str(include_str!("../fixtures/schwartz_smith_moments.json")).unwrap();
    for case in cases {
        let params = SchwartzSmithParams::new(case.kappa, 0.3, 0.02, 0.15, case.rho, 0.05).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.1, 4.5).unwrap();
        assert!((process.expected_spot(1.0).unwrap() / case.forward - 1.0).abs() < 1e-12);
        for (grid, rows) in [
            (TimeGrid::uniform(1.0, 1).unwrap(), vec![0]),
            (TimeGrid::uniform(1.0, 12).unwrap(), vec![1; 12]),
            (
                TimeGrid::from_times(vec![0.0, 0.01, 0.20, 1.0]).unwrap(),
                vec![2, 3, 4],
            ),
        ] {
            let mut disc = ExactSchwartzSmith::new();
            disc.prepare(&process, &grid);
            let mut state = process.initial_state();
            for (index, row) in rows.into_iter().enumerate() {
                let interval = StepInterval {
                    index,
                    t: grid.get_time(index).unwrap(),
                    dt: grid.get_dt(index).unwrap(),
                };
                for ((z, tol), target) in [
                    ([0.0, 0.0], 1e-13),
                    ([1.0, 0.0], 1e-13),
                    ([0.0, 1.0], case.independent_y_tolerance),
                ]
                .into_iter()
                .zip(case.transitions[row])
                {
                    let mut prepared = [0.0; 2];
                    let mut direct = [0.0; 2];
                    disc.step_at(interval, &process, &mut prepared, &z, &mut [])
                        .unwrap();
                    disc.step(&process, interval.t, interval.dt, &mut direct, &z, &mut [])
                        .unwrap();
                    for actual in [prepared, direct] {
                        assert!((actual[0] - target[0]).abs() < 1e-13);
                        assert!((actual[1] - target[1]).abs() < tol);
                    }
                }
                disc.step_at(interval, &process, &mut state, &[0.0; 2], &mut [])
                    .unwrap();
            }
            for (actual, expected) in state.into_iter().zip(case.terminal) {
                assert!((actual - expected).abs() < 1e-13);
            }
        }
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn continuous_lookback_grid_and_seed_convergence_meets_one_bp_budget() {
    use finstack_quant_core::currency::Currency;

    use finstack_quant_models::monte_carlo::payoff::lookback::{FloatingStrikeLookback, Lookback};
    use finstack_quant_models::monte_carlo::pricer::path_dependent::{
        PathDependentPricer, PathDependentPricerConfig,
    };
    use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
    use finstack_quant_models::types::OptionType;
    // For zero log drift, the reflection principle gives
    // max(log(S/S0)) ~ |N(0, sigma² T)|. Integrating its density yields
    // E[max(S)] = 2 S0 exp(sigma² T/2) Phi(sigma sqrt(T)).
    // This reference uses neither the lookback kernel nor bridge sampling.
    let sigma = 0.03_f64;
    let rate = 0.00045;
    let df = 0.9995501012348142;
    let fixed_reference = 2.4382845593411133;
    let floating_reference = 2.3932946828225425;
    let process = GbmProcess::new(GbmParams::new(rate, 0.0, sigma).unwrap());
    let budget = 0.01;
    let mut fixed_values = Vec::new();
    let mut floating_values = Vec::new();
    for steps in [1, 8, 32] {
        for seed in [17, 29] {
            let pricer = PathDependentPricer::new(PathDependentPricerConfig {
                num_paths: 1_000_000,
                seed,
                use_parallel: true,
                antithetic: true,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            });
            let fixed = Lookback::new(OptionType::Call, 100.0, 1.0, steps)
                .with_continuous_monitoring(sigma)
                .unwrap();
            let floating = FloatingStrikeLookback::new(OptionType::Put, 1.0, steps)
                .with_continuous_monitoring(sigma)
                .unwrap();
            let fixed = pricer
                .price(
                    &process,
                    100.0,
                    TimeGrid::uniform(1.0, steps).unwrap(),
                    &fixed,
                    Currency::USD,
                    df,
                )
                .unwrap();
            let floating = pricer
                .price(
                    &process,
                    100.0,
                    TimeGrid::uniform(1.0, steps).unwrap(),
                    &floating,
                    Currency::USD,
                    df,
                )
                .unwrap();
            for (result, reference) in [(&fixed, fixed_reference), (&floating, floating_reference)]
            {
                // Two-sided 99% interval half-width below one bp of spot.
                assert!(result.estimate.stderr.unwrap() < 0.0038822448312946438);
                assert!(
                    (result.estimate.mean.amount() - reference).abs() < budget,
                    "steps={steps}, seed={seed}, value={}, reference={reference}, stderr={}",
                    result.estimate.mean.amount(),
                    result.estimate.stderr.unwrap()
                );
            }
            fixed_values.push(fixed.estimate.mean.amount());
            floating_values.push(floating.estimate.mean.amount());
        }
    }
    for values in [fixed_values, floating_values] {
        let min = values.iter().copied().fold(f64::INFINITY, f64::min);
        let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(
            max - min < budget,
            "grid/seed refinement spread {} exceeds {budget}",
            max - min
        );
    }
}
