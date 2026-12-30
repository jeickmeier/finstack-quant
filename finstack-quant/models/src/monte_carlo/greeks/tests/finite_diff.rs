use super::super::super::engine::McEngineConfig;
use super::*;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::types::OptionType;

use finstack_quant_core::math::time_grid::TimeGrid;

const SPOT: f64 = 100.0;
const STRIKE: f64 = 100.0;
const RATE: f64 = 0.05;
const DIVIDEND_YIELD: f64 = 0.0;
const VOLATILITY: f64 = 0.2;
const EXPIRY: f64 = 1.0;

#[test]
fn decimal_pv_residual_and_tiny_width_survive_until_final_quotient() {
    let money = |s| Money::from_decimal_str(s, Currency::USD).unwrap();
    let zero = Money::zero(Currency::USD);
    let delta = Stencil::new(FiniteDiffUnit::CurrencyPerSpot, 1.0, 2.0, 3.0, false).unwrap();
    let low = money("1000000000000000000");
    let high = money("1000000000000000000.01");
    assert_eq!(low.amount(), high.amount());
    assert_eq!(delta.observation(&[[low, zero, high]]).unwrap(), 0.005);
    let gamma = Stencil::new(
        FiniteDiffUnit::CurrencyPerSpotSquared,
        1e-163,
        2e-163,
        3e-163,
        false,
    )
    .unwrap();
    let tiny = money("0.0000000000000000000000000001");
    assert!((gamma.observation(&[[zero, zero, tiny]]).unwrap() / 1e298 - 1.0).abs() < 1e-14);
}

#[test]
fn reflected_leg_cancellation_happens_before_binary64_conversion() {
    let zero = Money::zero(Currency::USD);
    let low = Money::from_decimal_str("1000000000000000000", Currency::USD).unwrap();
    let high = Money::from_decimal_str("1000000000000000000.01", Currency::USD).unwrap();
    let paired = Stencil::new(FiniteDiffUnit::CurrencyPerSpot, 1.0, 2.0, 3.0, true).unwrap();
    assert_eq!(
        paired
            .observation(&[[zero, zero, high], [low, zero, zero]])
            .unwrap(),
        0.0025
    );
    let tiny = Stencil::new(
        FiniteDiffUnit::CurrencyPerSpot,
        1e-300,
        2e-300,
        3e-300,
        true,
    )
    .unwrap();
    assert_eq!(
        tiny.observation(&[[zero, zero, low], [low, zero, zero]])
            .unwrap(),
        0.0
    );
}

#[test]
fn state_dependent_uniform_schedule_fails_at_first_group_and_node() {
    #[derive(Clone)]
    struct VariableDraws(bool);
    impl Payoff for VariableDraws {
        fn reset(&mut self) {
            self.0 = false;
        }
        fn needs_uniform_random(&self) -> bool {
            self.0
        }
        fn on_event(&mut self, state: &mut PathState) -> Result<()> {
            self.0 = state.spot().is_some_and(|spot| spot < SPOT);
            Ok(())
        }
        fn value(&self, currency: Currency) -> Result<Money> {
            Ok(Money::zero(currency))
        }
    }
    let inputs = FiniteDiffInputs {
        engine: &test_engine(8),
        seed: 42,
        process: &GbmProcess::new(GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).unwrap()),
        disc: &ExactGbm::new(),
        payoff: &VariableDraws(false),
        currency: Currency::USD,
        discount_factor: 1.0,
    };
    let error = finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpot)
        .unwrap_err()
        .to_string();
    assert!(error.contains("group 0, scenario down, leg 0"), "{error}");
    assert!(
        error.contains("state-dependent uniform demand at node 1"),
        "{error}"
    );
}

#[test]
fn replay_workspace_is_checked_before_allocation() {
    let engine = test_engine(2);
    for workspace in [64_000_000, usize::MAX] {
        assert!(replay_budget(engine.config(), 1, true, workspace, 1, 3).is_err());
    }
    assert!(replay_budget(engine.config(), usize::MAX, false, 0, 1, 2).is_err());
    assert!(replay_budget(engine.config(), 4_000, false, 0, 1, 2).is_err());
    assert!(replay_budget(engine.config(), 1, true, 1_000_000, 64, 3).is_err());
}

fn test_engine(num_paths: usize) -> McEngine {
    let time_grid = TimeGrid::uniform(EXPIRY, 1).expect("valid time grid");
    McEngine::new(
        McEngineConfig::new(num_paths, time_grid)
            .parallel(false)
            .antithetic(false),
    )
}

fn assert_validation_contains(result: Result<FiniteDiffEstimate>, expected: &str) {
    match result {
        Err(finstack_quant_core::Error::Validation(message)) => assert!(
            message.contains(expected),
            "validation message {message:?} did not contain {expected:?}"
        ),
        other => panic!("expected validation error containing {expected:?}, got {other:?}"),
    }
}

#[test]
fn deterministic_central_stencil_converges_to_analytic_greeks() {
    // Black-Scholes values from Python NormalDist on the three spot grids,
    // including finite-width central quotients and the zero-width limit.
    // The 1e-13 allowance covers decimal input rounding at the narrowest grid.
    let (analytic_delta, analytic_gamma) = (0.636830651175619, 0.018762017345846895);
    let mut previous_delta_error = f64::INFINITY;
    let mut previous_gamma_error = f64::INFINITY;
    for (down, up, low, high, expected_delta, expected_gamma) in [
        (
            98.0,
            102.0,
            9.21511470482725,
            11.761063750361359,
            0.6364872613835271,
            0.018752827704370034,
        ),
        (
            99.0,
            101.0,
            9.823218737631592,
            11.096708127437417,
            0.6367446949029123,
            0.018759720697879345,
        ),
        (
            99.5,
            100.5,
            10.134524174939365,
            10.771333330239663,
            0.6368091553002984,
            0.018761443231596786,
        ),
    ] {
        let prices = [low, 10.450583572185565, high].map(|x| Money::new(x, Currency::USD).unwrap());
        let observe = |unit| {
            Stencil::new(unit, down, SPOT, up, false)
                .unwrap()
                .observation(&[prices])
                .unwrap()
        };
        let delta = observe(FiniteDiffUnit::CurrencyPerSpot);
        let gamma = observe(FiniteDiffUnit::CurrencyPerSpotSquared);
        assert!((delta - expected_delta).abs() < 1e-13);
        assert!((gamma - expected_gamma).abs() < 1e-13);
        let delta_error = (delta - analytic_delta).abs();
        let gamma_error = (gamma - analytic_gamma).abs();
        assert!(
            delta_error < previous_delta_error,
            "delta error did not decrease at upper spot {up}: {delta_error} >= {previous_delta_error}"
        );
        assert!(
            gamma_error < previous_gamma_error,
            "gamma error did not decrease at upper spot {up}: {gamma_error} >= {previous_gamma_error}"
        );
        previous_delta_error = delta_error;
        previous_gamma_error = gamma_error;
    }

    assert!(
        previous_delta_error < 2.5e-5,
        "delta error {previous_delta_error}"
    );
    assert!(
        previous_gamma_error < 7e-7,
        "gamma error {previous_gamma_error}"
    );
}

#[test]
fn monte_carlo_estimators_match_the_black_scholes_stencil() {
    let engine = test_engine(20_000);
    let rng = PhiloxRng::new(42);
    let gbm = GbmProcess::new(
        GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
    );
    let disc = ExactGbm::new();
    let call = European::new(OptionType::Call, STRIKE, 1.0, 1);
    let discount_factor = 0.951229424500714;
    let bump_fraction = 0.01;
    let (reference_delta, reference_gamma) = (0.6367446949029123, 0.018759720697879345);
    let inputs = FiniteDiffInputs {
        engine: &engine,
        seed: 42,
        process: &gbm,
        disc: &disc,
        payoff: &call,
        currency: Currency::USD,
        discount_factor,
    };

    let FiniteDiffEstimate {
        mean: delta,
        stderr: delta_stderr,
        ..
    } = finite_diff_from_inputs(
        &inputs,
        SPOT,
        bump_fraction,
        FiniteDiffUnit::CurrencyPerSpot,
    )
    .expect("paired delta");
    let FiniteDiffEstimate {
        mean: gamma,
        stderr: gamma_stderr,
        ..
    } = finite_diff_from_inputs(
        &inputs,
        SPOT,
        bump_fraction,
        FiniteDiffUnit::CurrencyPerSpotSquared,
    )
    .expect("paired gamma");

    // Independent Random123 Philox4x32-10 streams, direct lognormal terminal
    // values and NumPy sample standard errors. The final two bounds use
    // independent node samples, so the paired estimator must improve on them.
    assert!((delta - reference_delta).abs() < 5.0 * delta_stderr);
    assert!((gamma - reference_gamma).abs() < 5.0 * gamma_stderr);
    assert!((delta - 0.6367302885212044).abs() < 1e-12);
    assert!((gamma - 0.019315308483007124).abs() < 1e-12);
    assert!((delta_stderr - 0.004046660692377852).abs() < 1e-12);
    assert!((gamma_stderr - 0.0007789957962914154).abs() < 1e-12);
    for (spot, expected_se) in [
        (99.0, 0.10142244196095866),
        (100.0, 0.10460166746651962),
        (101.0, 0.10774728004219421),
    ] {
        let node = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &gbm,
                disc: &disc,
                initial_state: &[spot],
                payoff: &call,
                currency: Currency::USD,
                discount_factor,
            })
            .expect("stencil valuation");
        assert!((node.estimate.stderr.expect("independent groups") - expected_se).abs() < 1e-12);
    }
    assert!(delta_stderr < 0.0739864651301423);
    assert!(gamma_stderr < 0.25624602130944485);
    assert!(delta > 0.0);
    assert!(gamma > 0.0);
}

#[test]
fn estimators_reject_invalid_or_collapsed_stencils() {
    let engine = test_engine(8);
    let gbm = GbmProcess::new(
        GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
    );
    let disc = ExactGbm::new();
    let call = European::new(OptionType::Call, STRIKE, 1.0, 1);
    let discount_factor = 0.951229424500714;
    let inputs = FiniteDiffInputs {
        engine: &engine,
        seed: 42,
        process: &gbm,
        disc: &disc,
        payoff: &call,
        currency: Currency::USD,
        discount_factor,
    };
    let cases = [
        (0.0, 0.01, "initial_spot"),
        (-1.0, 0.01, "initial_spot"),
        (f64::NAN, 0.01, "initial_spot"),
        (f64::INFINITY, 0.01, "initial_spot"),
        (SPOT, 0.0, "bump_fraction"),
        (SPOT, -0.01, "bump_fraction"),
        (SPOT, f64::NAN, "bump_fraction"),
        (SPOT, f64::INFINITY, "bump_fraction"),
        (f64::MAX, 0.5, "stencil"),
        (1e9, 1e-18, "stencil"),
        (1e-8, 2.0, "bump_fraction"),
    ];

    for (spot, bump_fraction, expected) in cases {
        assert_validation_contains(
            finite_diff_from_inputs(
                &inputs,
                spot,
                bump_fraction,
                FiniteDiffUnit::CurrencyPerSpot,
            ),
            expected,
        );
        assert_validation_contains(
            finite_diff_from_inputs(
                &inputs,
                spot,
                bump_fraction,
                FiniteDiffUnit::CurrencyPerSpotSquared,
            ),
            expected,
        );
    }
}

#[test]
fn paired_greeks_preserve_engine_validation() {
    let gbm = crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
        .map(GbmProcess::new)
        .unwrap();
    let disc = ExactGbm::new();
    for (paths, maturity_step, discount_factor, message) in [
        (0, 1, 1.0, "num_paths"),
        (1, 1, 1.0, "num_paths"),
        (8, 2, 1.0, "event at step 2"),
        (8, 1, -1.0, "discount_factor"),
        (8, 1, 0.0, "discount_factor"),
    ] {
        let engine = test_engine(paths);
        let payoff = European::new(OptionType::Call, STRIKE, 1.0, maturity_step);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: 42,
            process: &gbm,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor,
        };
        for result in [
            finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpot),
            finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpotSquared),
        ] {
            assert_validation_contains(result, message);
        }
    }
}

#[test]
fn paired_greeks_reject_missing_dedicated_dividend_scheme() {
    use crate::monte_carlo::discretization::euler::EulerMaruyama;
    use crate::monte_carlo::process::gbm_dividends::GbmWithDividends;

    let engine = test_engine(8);
    let process = crate::monte_carlo::process::gbm::GbmParams::new(RATE, 0.0, VOLATILITY)
        .and_then(|params| GbmWithDividends::new(params, vec![]))
        .unwrap();
    let disc = EulerMaruyama::new();
    let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
    let inputs = FiniteDiffInputs {
        engine: &engine,
        seed: 42,
        process: &process,
        disc: &disc,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    };
    assert_validation_contains(
        finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpot),
        "dedicated discretization",
    );
}

#[test]
fn paired_greeks_honor_the_same_antithetic_estimator_as_engine_prices() {
    let engine = McEngine::new(
        McEngineConfig::uniform(64, EXPIRY, 1)
            .unwrap()
            .parallel(false)
            .antithetic(true),
    );
    let rng = PhiloxRng::new(42);
    let process =
        crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
            .map(GbmProcess::new)
            .unwrap();
    let disc = ExactGbm::new();
    let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
    let inputs = FiniteDiffInputs {
        engine: &engine,
        seed: 42,
        process: &process,
        disc: &disc,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 0.951229424500714,
    };
    // Independent Philox terminal samples, paired before computing moments.
    let price = |spot: f64| {
        engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &[spot],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: inputs.discount_factor,
            })
            .unwrap()
            .estimate
            .mean
            .amount()
    };
    for (spot, pv) in [
        (99.0, 9.613472330101995),
        (100.0, 10.226902136845158),
        (101.0, 10.857755326427835),
    ] {
        assert!((price(spot) - pv).abs() < 1e-12);
    }
    let delta_paired =
        finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpot)
            .unwrap()
            .mean;
    let gamma_paired =
        finite_diff_from_inputs(&inputs, SPOT, 0.01, FiniteDiffUnit::CurrencyPerSpotSquared)
            .unwrap()
            .mean;
    assert!((0.6221414981629183 - delta_paired).abs() < 1e-12);
    assert!((0.017423382839513932 - gamma_paired).abs() < 1e-12);
}

#[test]
fn crn_replay_matches_independent_references_across_plain_antithetic_and_barrier() {
    use crate::monte_carlo::payoff::barrier::{
        BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
    };
    use finstack_quant_core::types::BarrierType;

    let grid = TimeGrid::uniform(EXPIRY, 12).expect("12-step grid");
    let process = GbmProcess::new(
        GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
    );
    let disc = ExactGbm::new();
    let discount_factor = 0.951229424500714;
    let bump_fraction = 0.01;

    let barrier_payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: STRIKE,
        barrier: 85.0,
        barrier_type: BarrierType::DownAndOut,
        option_type: OptionType::Call,
        rebate: Some(Money::new(2.0, Currency::USD).unwrap()),
        notional: 1.0,
        maturity_step: 12,
        bridge: BarrierBridge::Gbm { sigma: VOLATILITY },
        time_grid: &grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });
    assert!(barrier_payoff.needs_uniform_random());
    let european_payoff = European::new(OptionType::Call, STRIKE, 1.0, 12);

    // Independent NumPy path worksheet. Each group uses Random123 draws
    // in chronological order with a uniform per monitored interval. The
    // reflected leg uses complementary uniforms. Rows give delta and gamma
    // (mean, sample SE) for vanilla and continuously monitored calls.
    for (antithetic, vanilla, barrier) in [
        (
            false,
            [
                (0.6710387680230129, 0.06943820767490796),
                (0.03352388644381443, 0.01962845428883384),
            ],
            [
                (0.4666363900453031, 0.08166620874576859),
                (0.15801110844702843, 0.06061347827414279),
            ],
        ),
        (
            true,
            [
                (0.6196119808761287, 0.01472175561288066),
                (0.02610279470153612, 0.011125819111656112),
            ],
            [
                (0.5377432648735045, 0.028258157609156804),
                (0.08488296021963945, 0.03724418377825421),
            ],
        ),
    ] {
        let engine = McEngine::new(
            McEngineConfig::new(64, grid.clone())
                .parallel(false)
                .antithetic(antithetic),
        );
        let check = |estimate: FiniteDiffEstimate, (mean, se): (f64, f64)| {
            assert!(
                (estimate.mean - mean).abs() < 1e-13,
                "{estimate:?} vs {mean}"
            );
            assert!((estimate.stderr - se).abs() < 1e-13, "{estimate:?} vs {se}");
            assert_eq!(estimate.grid, grid.get_times());
        };
        let fd_eu = FiniteDiffInputs {
            engine: &engine,
            seed: 0xC0DE_51DE,
            process: &process,
            disc: &disc,
            payoff: &european_payoff,
            currency: Currency::USD,
            discount_factor,
        };
        let delta =
            finite_diff_from_inputs(&fd_eu, SPOT, bump_fraction, FiniteDiffUnit::CurrencyPerSpot)
                .expect("eu delta");
        let gamma = finite_diff_from_inputs(
            &fd_eu,
            SPOT,
            bump_fraction,
            FiniteDiffUnit::CurrencyPerSpotSquared,
        )
        .expect("eu gamma");
        check(delta, vanilla[0]);
        check(gamma, vanilla[1]);
        let fd_bar = FiniteDiffInputs {
            engine: &engine,
            seed: 0xC0DE_51DE,
            process: &process,
            disc: &disc,
            payoff: &barrier_payoff,
            currency: Currency::USD,
            discount_factor,
        };
        let delta = finite_diff_from_inputs(
            &fd_bar,
            SPOT,
            bump_fraction,
            FiniteDiffUnit::CurrencyPerSpot,
        )
        .expect("bar delta");
        let gamma = finite_diff_from_inputs(
            &fd_bar,
            SPOT,
            bump_fraction,
            FiniteDiffUnit::CurrencyPerSpotSquared,
        )
        .expect("bar gamma");
        check(delta, barrier[0]);
        check(gamma, barrier[1]);
    }
}
