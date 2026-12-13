//! Financial invariants and invalid-input regressions from the models audit.

use finstack_quant_core::{currency::Currency, market_data::surfaces::VolSurface};
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::correlation::PortfolioLossResult;
use finstack_quant_models::fourier::cos::bs_cos_price;
use finstack_quant_models::monte_carlo::{
    pricer::lsmc::{LsmcPricer, LsmcSettings},
    simulate::TimeGridSpec,
};
use finstack_quant_models::pde::{BlackScholesPde, Grid1D, PdeProblem1D, Solver1D};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageStatus, check_surface,
};

#[test]
fn checked_black_scholes_rejects_invalid_inputs_without_masking_nan() {
    let valid = [100.0, 100.0, 0.05, 0.0, 0.2, 1.0];
    for i in 0..valid.len() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut p = valid;
            p[i] = invalid;
            assert!(
                bs_price(&finstack_quant_models::types::OptionMarketParams {
                    spot: p[0],
                    strike: p[1],
                    rate: p[2],
                    dividend_yield: p[3],
                    volatility: p[4],
                    time_to_expiry: p[5],
                    option_type: OptionType::Call
                })
                .is_err()
            );
        }
    }
    for i in [0, 1, 4, 5] {
        let mut p = valid;
        p[i] = -1.0;
        assert!(
            bs_price(&finstack_quant_models::types::OptionMarketParams {
                spot: p[0],
                strike: p[1],
                rate: p[2],
                dividend_yield: p[3],
                volatility: p[4],
                time_to_expiry: p[5],
                option_type: OptionType::Call
            })
            .is_err()
        );
    }
    assert!(
        bs_price(&finstack_quant_models::types::OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: -1000.0,
            dividend_yield: -1000.0,
            volatility: 0.0,
            time_to_expiry: 1.0,
            option_type: OptionType::Call
        })
        .is_err()
    );
    assert_eq!(
        bs_price(&finstack_quant_models::types::OptionMarketParams {
            spot: 120.0,
            strike: 100.0,
            rate: 0.05,
            dividend_yield: 0.0,
            volatility: 0.2,
            time_to_expiry: 0.0,
            option_type: OptionType::Call
        })
        .unwrap(),
        20.0
    );
    let deterministic = bs_price(&finstack_quant_models::types::OptionMarketParams {
        spot: 50.0,
        strike: 100.0,
        rate: 0.2,
        dividend_yield: 0.0,
        volatility: 0.0,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    })
    .unwrap();
    assert!((deterministic - (100.0 * (-0.2_f64).exp() - 50.0)).abs() < 1e-12);
}

#[test]
fn cos_requires_a_nonempty_expansion_and_reconciles_to_black_scholes() {
    let market = finstack_quant_models::types::OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    };
    assert!(finstack_quant_models::fourier::cos::CosConfig::new(0, 10.0, 1e-8).is_err());
    let exact = bs_price(&market).unwrap();
    assert!(
        (bs_cos_price(
            &market,
            &finstack_quant_models::fourier::cos::CosConfig::new(128, 10.0, 1e-8).unwrap()
        )
        .unwrap()
            - exact)
            .abs()
            < 1e-8
    );
}

#[test]
fn lsmc_only_applies_immediate_exercise_when_scheduled_in_both_pricing_modes() {
    let market = finstack_quant_models::types::OptionMarketParams {
        spot: 50.0,
        strike: 100.0,
        rate: 0.2,
        dividend_yield: 0.0,
        volatility: 0.0,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    };
    for (exercise_at_start, expected) in [(false, 100.0 * (-0.2_f64).exp() - 50.0), (true, 50.0)] {
        let pricer = LsmcPricer::new(LsmcSettings {
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 1,
            },
            exercise_at_start,
            training_paths: 32,
            num_paths: 32,
            seed: 7,
            antithetic: false,
            use_parallel: false,
            basis_degree: 1,
            rank_tolerance: 1e-10,
            max_iterations: 100,
            currency: Currency::USD,
        })
        .unwrap();
        for result in [
            pricer.price_american(&market),
            pricer.price_american_unbiased(&market, 32),
        ] {
            let result = result.unwrap();
            assert!((result.estimate.mean.amount() - expected).abs() < 1e-10);
            assert_eq!(result.exercised_at_start, exercise_at_start);
            assert_eq!(result.estimate.num_paths, 0);
        }
    }
}

#[test]
fn empirical_es_has_exact_tail_mass_and_is_invariant_to_replication() {
    let losses = vec![0.0, 0.0, 10.0, 20.0];
    for (confidence, expected) in [(0.75, 20.0), (0.625, 50.0 / 3.0), (0.99, 20.0)] {
        let result = PortfolioLossResult::from_losses(losses.clone(), confidence).unwrap();
        let repeated = PortfolioLossResult::from_losses(losses.repeat(10), confidence).unwrap();
        assert!((result.expected_shortfall - expected).abs() < 1e-12);
        assert!((result.expected_shortfall - repeated.expected_shortfall).abs() < 1e-12);
    }
    let tied = PortfolioLossResult::from_losses(vec![0.0, 10.0, 10.0, 20.0], 0.5).unwrap();
    assert_eq!(tied.expected_shortfall, 15.0);
    let tranche = PortfolioLossResult::from_losses(losses, 0.75)
        .unwrap()
        .tranche_loss_statistics(0.0, 100.0, 100.0)
        .unwrap();
    assert!((tranche.expected_shortfall_amount - 20.0).abs() < 1e-12);
}

#[test]
fn local_density_uses_log_moneyness_derivatives_and_is_price_scale_invariant() {
    let row: Vec<_> = [0.98_f64, 1.0, 1.02]
        .into_iter()
        .map(|m| {
            let k = m.ln();
            (0.04 + 0.8 * k + 0.4 * k * k).sqrt()
        })
        .collect();
    let vols = vec![row; 2];
    let mut magnitudes = Vec::new();
    for scale in [1.0, 0.01, 100.0] {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        let surface = VolSurface::builder("density")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[98.0 * scale, 100.0 * scale, 102.0 * scale])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .rows(&vols)
            .build()
            .unwrap();
        let violations = check_surface(
            &surface,
            &ArbitrageCheckConfig {
                check_butterfly: false,
                check_local_vol_density: true,
                forward_prices: Some(vec![100.0 * scale; 2]),
                ..Default::default()
            },
        )
        .unwrap()
        .violations;
        assert_eq!(violations.len(), 6);
        let atm = violations
            .iter()
            .find(|v| v.location.strike == 100.0 * scale && v.location.expiry == 1.0)
            .unwrap();
        // w(k)=0.04+0.8k+0.4k², so w_k=.8, w_kk=.8 and g(0)=-2.64.
        assert!((atm.magnitude - 2.64).abs() < 1e-10);
        magnitudes.push(violations.iter().map(|v| v.magnitude).collect::<Vec<_>>());
    }
    for other in &magnitudes[1..] {
        for (a, b) in magnitudes[0].iter().zip(other) {
            assert!((a - b).abs() < 1e-10);
        }
    }
}

#[test]
fn arbitrage_checks_reject_missing_or_invalid_forwards_and_tolerance() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let strikes = [90.0, 100.0, 110.0];
    let expiries = [1.0, 2.0];
    let vols = [vec![0.3; 3], vec![0.1; 3]];
    let surface = VolSurface::builder("bad-calendar")
        .expiries(&expiries)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .rows(&vols)
        .build()
        .unwrap();
    assert!(check_surface(&surface, &ArbitrageCheckConfig::default()).is_err());
    let check = |forwards, tolerance| {
        check_surface(
            &surface,
            &ArbitrageCheckConfig {
                forward_prices: Some(forwards),
                total_variance_abs_tol: Some(tolerance),
                ..Default::default()
            },
        )
    };
    for forward in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(check(vec![100.0, forward], 1e-10).is_err());
    }
    for tolerance in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(check(vec![100.0; 2], tolerance).is_err());
    }
    assert_eq!(
        check(vec![100.0; 2], 1e-10).unwrap().status,
        ArbitrageStatus::Failed
    );
    assert!(check(vec![100.0], 1e-10).is_err());
}

#[test]
fn pde_rejects_exercise_dates_that_would_be_silently_dropped() {
    let problem = BlackScholesPde {
        sigma: 0.2,
        rate: 0.1,
        dividend: 0.0,
        strike: 100.0,
        is_call: false,
    };
    let grid = Grid1D::uniform(1.0, 6.0, 401).unwrap();
    let payoffs: Vec<_> = grid.points()[1..grid.n() - 1]
        .iter()
        .map(|&x| problem.terminal_condition(x))
        .collect();
    for time in [0.51, -0.1, 1.1, f64::NAN, f64::INFINITY] {
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .crank_nicolson(10)
            .bermudan(payoffs.clone(), vec![time])
            .build()
            .unwrap();
        assert!(solver.solve(&problem, 1.0).is_err());
    }
    let european = Solver1D::builder()
        .grid(grid.clone())
        .crank_nicolson(10)
        .build()
        .unwrap()
        .solve(&problem, 1.0)
        .unwrap()
        .interpolate(50.0_f64.ln());
    let bermudan = Solver1D::builder()
        .grid(grid)
        .crank_nicolson(10)
        .bermudan(payoffs, vec![0.5])
        .build()
        .unwrap()
        .solve(&problem, 1.0)
        .unwrap();
    assert!(bermudan.interpolate(50.0_f64.ln()) > european + 4.0);
}

#[test]
fn arbitrage_check_config_requires_explicit_selection_and_rejects_unknown_fields() {
    let config: ArbitrageCheckConfig =
        serde_json::from_str(r#"{"forward_prices":[100.0,100.0],"total_variance_abs_tol":0.0}"#)
            .unwrap();
    assert!(!config.check_butterfly && !config.check_local_vol_density);
    assert_eq!(config.total_variance_abs_tol, Some(0.0));

    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::builder("flat")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[90.0, 100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .rows(&[vec![0.2; 3], vec![0.2; 3]])
            .build()
            .unwrap()
    };
    assert!(check_surface(&surface, &config).unwrap().status == ArbitrageStatus::Passed);

    assert!(serde_json::from_str::<ArbitrageCheckConfig>(r#"{"forwards":[100.0]}"#).is_err());
}

#[test]
fn sabr_explicit_shift_fits_negative_rate_smile() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};

    let p = SabrParameters::new_with_shift(0.05, 0.5, 0.4, -0.1, 0.02).expect("params");
    let forward = -0.005;
    let strikes = vec![-0.015, -0.01, -0.005, 0.0, 0.005];
    let vols = SabrSmile::new(p, forward, 1.0, VolQuoteType::ShiftedBlackLognormal)
        .generate_smile(&strikes)
        .expect("smile");

    let fitted = SabrCalibrator::new()
        .with_shift(Some(0.02))
        .expect("finite shift")
        .calibrate(
            forward,
            &strikes,
            &vols,
            1.0,
            0.5,
            VolQuoteType::ShiftedBlackLognormal,
        )
        .expect("shifted Black calibration")
        .parameters;
    let shift = fitted
        .shift()
        .expect("negative-rate fit must carry a shift");
    assert!(shift > 0.0);
    assert!(fitted.is_shifted());
    assert!((shift - 0.02).abs() < 1e-12);
}
