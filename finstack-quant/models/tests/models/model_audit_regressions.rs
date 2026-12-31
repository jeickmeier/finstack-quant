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
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrFitControls, SabrFitMode,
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
    assert!((deterministic - 31.87307530779819).abs() < 1e-12);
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
    // QuantLib 1.43 BlackCalculator, one-year ATM spot with 5% carry.
    let exact = 10.450_583_572_185_565;
    assert!((bs_price(&market).unwrap() - exact).abs() < 1e-12);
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
    for (exercise_at_start, expected) in [(false, 31.87307530779819), (true, 50.0)] {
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
    for (confidence, expected) in [(0.75, 20.0), (0.625, 16.666_666_666_666_668), (0.99, 20.0)] {
        let result = PortfolioLossResult::from_losses(losses.clone(), confidence).unwrap();
        let repeated = PortfolioLossResult::from_losses(losses.repeat(10), confidence).unwrap();
        assert!((result.get_expected_shortfall() - expected).abs() < 1e-12);
        assert!(
            (result.get_expected_shortfall() - repeated.get_expected_shortfall()).abs() < 1e-12
        );
    }
    let tied = PortfolioLossResult::from_losses(vec![0.0, 10.0, 10.0, 20.0], 0.5).unwrap();
    assert_eq!(tied.get_expected_shortfall(), 15.0);
    let tranche = PortfolioLossResult::from_losses(losses, 0.75)
        .unwrap()
        .tranche_loss_statistics(0.0, 100.0, 100.0)
        .unwrap();
    assert!((tranche.expected_shortfall_amount - 20.0).abs() < 1e-12);
}

#[test]
fn local_density_uses_log_moneyness_derivatives_and_is_price_scale_invariant() {
    // Fixed ordinates of the quadratic log-moneyness variance below.
    let row = vec![0.15492286435244917, 0.2, 0.23664099276346087];
    let vols = vec![row; 2];
    let mut magnitudes = Vec::new();
    for (strikes, forward) in [
        ([98.0, 100.0, 102.0], 100.0),
        ([0.98, 1.0, 1.02], 1.0),
        ([9800.0, 10000.0, 10200.0], 10000.0),
    ] {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        let surface = VolSurface::builder("density")
            .expiries(&[1.0, 2.0])
            .secondary_values(&strikes)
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
                forward_prices: Some(vec![forward; 2]),
                ..Default::default()
            },
        )
        .unwrap()
        .violations;
        assert_eq!(violations.len(), 6);
        let atm = violations
            .iter()
            .find(|v| v.location.strike == forward && v.location.expiry == 1.0)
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
    let problem = BlackScholesPde::new(0.2, 0.1, 0.0, 100., false).expect("valid model");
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
        .interpolate(3.912023005428146)
        .expect("valid query");
    let bermudan = Solver1D::builder()
        .grid(grid)
        .crank_nicolson(10)
        .bermudan(payoffs, vec![0.5])
        .build()
        .unwrap()
        .solve(&problem, 1.0)
        .unwrap();
    // QuantLib 1.43 BlackCalculator and FdBlackScholesVanillaEngine
    // (2000 x 2000) at spot 50. Exercise at exactly half a year and at
    // expiry. Allow one cent for interpolation and ten CN time steps.
    assert!((european - 40.489516152872014).abs() < 0.01);
    assert!(
        (bermudan
            .interpolate(3.912023005428146)
            .expect("valid query")
            - 45.122964661718335)
            .abs()
            < 0.01
    );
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
    use finstack_quant_models::volatility::sabr::SabrCalibrator;

    // Decimal exact CEV with midpoint correction, alpha .05, beta .5, nu .4, rho -.1, shift .02.
    let forward = -0.005;
    let strikes = vec![-0.015, -0.01, -0.005, 0.0, 0.005];
    let vols = [
        0.6077599246003149,
        0.4740883658981478,
        0.4134853824051215,
        0.3844683330485394,
        0.37155554205605185,
    ];
    let fitted = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward,
        strikes: strikes.to_vec(),
        market_vols: vols.to_vec(),
        time_to_expiry: 1.0,
        beta: 0.5,
        convention: finstack_quant_models::volatility::VolatilityConvention::ShiftedLognormal {
            shift: 0.02,
        },
        shift: Some(0.02),
        mode: SabrFitMode::Free,
        max_abs_quote_error: 1e-4,
        companion_quotes: vec![],
    })
    .expect("shifted Black calibration")
    .parameters;
    let shift = fitted
        .shift()
        .expect("negative-rate fit must carry a shift");
    assert!(shift > 0.0);
    assert!(fitted.is_shifted());
    assert!((shift - 0.02).abs() < 1e-12);
    // Same 1 bp relative quote budget as the normal calibration.
    for (k, target) in strikes.into_iter().zip(vols) {
        let fitted_vol = fitted
            .implied_vol(
                forward,
                k,
                1.0,
                finstack_quant_models::volatility::VolatilityConvention::ShiftedLognormal {
                    shift: 0.02,
                },
            )
            .unwrap();
        assert!((fitted_vol / target - 1.0).abs() < 1e-4);
    }
}
