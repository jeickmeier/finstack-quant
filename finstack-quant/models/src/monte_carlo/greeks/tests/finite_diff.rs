use super::super::super::engine::McEngineConfig;
use super::*;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::types::OptionType;
use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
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
    let error = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01)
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

fn bs_call(spot: f64) -> f64 {
    crate::closed_form::bs_price(&crate::types::OptionMarketParams {
        spot,
        strike: STRIKE,
        rate: RATE,
        dividend_yield: DIVIDEND_YIELD,
        volatility: VOLATILITY,
        time_to_expiry: EXPIRY,
        option_type: crate::types::OptionType::Call,
    })
    .expect("valid Black-Scholes inputs")
}

fn deterministic_stencil(bump_fraction: f64) -> (f64, f64) {
    let base = SPOT;
    let h = base * bump_fraction;
    let (down, up) = (base - h, base + h);
    let up_value = bs_call(up);
    let base_value = bs_call(base);
    let down_value = bs_call(down);
    (
        (up_value - down_value) / (2.0 * h),
        (up_value - 2.0 * base_value + down_value) / (h * h),
    )
}

fn analytic_bs_greeks() -> (f64, f64) {
    let root_t = EXPIRY.sqrt();
    let d1 = ((SPOT / STRIKE).ln()
        + (RATE - DIVIDEND_YIELD + 0.5 * VOLATILITY * VOLATILITY) * EXPIRY)
        / (VOLATILITY * root_t);
    let carry_discount = (-DIVIDEND_YIELD * EXPIRY).exp();
    (
        carry_discount * norm_cdf(d1).expect("valid Gaussian variate"),
        carry_discount * norm_pdf(d1).expect("valid Gaussian variate")
            / (SPOT * VOLATILITY * root_t),
    )
}

fn assert_within_reported_error(label: &str, estimate: f64, reference: f64, stderr: f64) {
    assert!(
        stderr.is_finite() && stderr >= 0.0,
        "{label} reported invalid stderr {stderr}"
    );
    let tolerance = 5.0 * stderr + 1e-10 * reference.abs().max(1.0);
    assert!(
        (estimate - reference).abs() <= tolerance,
        "{label} estimate {estimate} differs from reference {reference} by {}, tolerance {tolerance}, stderr {stderr}",
        (estimate - reference).abs()
    );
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
    let (analytic_delta, analytic_gamma) = analytic_bs_greeks();
    let mut previous_delta_error = f64::INFINITY;
    let mut previous_gamma_error = f64::INFINITY;

    for bump_fraction in [0.02, 0.01, 0.005] {
        let (delta, gamma) = deterministic_stencil(bump_fraction);
        let delta_error = (delta - analytic_delta).abs();
        let gamma_error = (gamma - analytic_gamma).abs();
        assert!(
            delta_error < previous_delta_error,
            "delta error did not decrease at bump {bump_fraction}: {delta_error} >= {previous_delta_error}"
        );
        assert!(
            gamma_error < previous_gamma_error,
            "gamma error did not decrease at bump {bump_fraction}: {gamma_error} >= {previous_gamma_error}"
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
    let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
    let discount_factor = (-RATE * EXPIRY).exp();
    let bump_fraction = 0.01;
    let (reference_delta, reference_gamma) = deterministic_stencil(bump_fraction);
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
    } = finite_diff_delta_from_inputs(&inputs, SPOT, bump_fraction).expect("paired delta");
    let FiniteDiffEstimate {
        mean: gamma,
        stderr: gamma_stderr,
        ..
    } = finite_diff_gamma_from_inputs(&inputs, SPOT, bump_fraction).expect("paired gamma");

    assert_within_reported_error("paired delta", delta, reference_delta, delta_stderr);
    assert_within_reported_error("paired gamma", gamma, reference_gamma, gamma_stderr);

    // The paired standard errors must sit below the bound obtained by
    // combining the three valuations' standard errors as if independent.
    let stencil_stderr = |spot: f64| {
        engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &gbm,
                disc: &disc,
                initial_state: &[spot],
                payoff: &call,
                currency: Currency::USD,
                discount_factor,
            })
            .expect("stencil valuation")
            .estimate
            .stderr
            .expect("independent groups")
    };
    let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
    let (se_down, se_base, se_up) = (
        stencil_stderr(down),
        stencil_stderr(base),
        stencil_stderr(up),
    );
    let delta_bound = (se_up * se_up + se_down * se_down).sqrt() / (2.0 * h);
    let gamma_bound =
        (se_up * se_up + 4.0 * se_base * se_base + se_down * se_down).sqrt() / (h * h);
    assert!(
        delta_stderr < delta_bound,
        "paired delta stderr {delta_stderr} should be below independence bound {delta_bound}"
    );
    assert!(
        gamma_stderr < gamma_bound,
        "paired gamma stderr {gamma_stderr} should be below independence bound {gamma_bound}"
    );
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
    let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
    let discount_factor = (-RATE * EXPIRY).exp();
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
            finite_diff_delta_from_inputs(&inputs, spot, bump_fraction),
            expected,
        );
        assert_validation_contains(
            finite_diff_gamma_from_inputs(&inputs, spot, bump_fraction),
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
            finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
            finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01),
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
        finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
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
        discount_factor: (-RATE * EXPIRY).exp(),
    };
    // The paired estimates must equal the finite difference of the
    // engine's own antithetic prices at the stencil points.
    let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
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
    let (v_down, v_base, v_up) = (price(down), price(base), price(up));
    let delta = (v_up - v_down) / (2.0 * h);
    let gamma = (v_up - 2.0 * v_base + v_down) / (h * h);
    let delta_paired = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01)
        .unwrap()
        .mean;
    let gamma_paired = finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01)
        .unwrap()
        .mean;
    assert!((delta - delta_paired).abs() < 1e-12);
    assert!((gamma - gamma_paired).abs() < 1e-12);
}

#[test]
fn crn_replay_matches_independent_engine_across_plain_antithetic_and_barrier() {
    use crate::monte_carlo::engine::{PathInputs, PathScratch};
    use crate::monte_carlo::payoff::barrier::{
        BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
    };
    use finstack_quant_core::types::BarrierType;

    let grid = TimeGrid::uniform(EXPIRY, 12).expect("12-step grid");
    let process = GbmProcess::new(
        GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
    );
    let disc = ExactGbm::new();
    let discount_factor = (-RATE * EXPIRY).exp();
    let bump_fraction = 0.01;
    let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
    let rng = PhiloxRng::new(0xC0DE_51DE);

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
    let european_payoff = European::new(OptionType::Call, STRIKE, EXPIRY, 12);

    for antithetic in [false, true] {
        let engine = McEngine::new(
            McEngineConfig::new(64, grid.clone())
                .parallel(false)
                .antithetic(antithetic),
        );
        let (prepared_disc, correlation) = engine
            .prepare_run(&process, &disc)
            .expect("prepare discretization");

        // Check both European (no uniforms) and Continuous Barrier (uniforms + 1 - u antithetic).
        // European check
        let mut ref_delta_eu = OnlineStats::new();
        let mut ref_gamma_eu = OnlineStats::new();
        let base_inputs = PathInputs {
            process: &process,
            disc: &prepared_disc,
            initial_state: &[base],
            correlation: correlation.as_ref(),
            currency: Currency::USD,
            discount_factor,
        };
        let mut scratch = PathScratch::new(base_inputs, &european_payoff, antithetic);
        for path_id in 0..64 {
            let split = rng.split(path_id as u64).expect("split");
            let mut eval = |s0: f64| {
                let mut r = split.clone();
                let inp = PathInputs {
                    initial_state: &[s0],
                    ..base_inputs
                };
                engine
                    .simulate_discounted(&mut r, inp, &mut scratch, path_id, None)
                    .expect("ref eval")
            };
            let vu = eval(up);
            let vb = eval(base);
            let vd = eval(down);
            ref_delta_eu.update((vu - vd) / (2.0 * h)).unwrap();
            ref_gamma_eu.update((vu - 2.0 * vb + vd) / (h * h)).unwrap();
        }
        let fd_eu = FiniteDiffInputs {
            engine: &engine,
            seed: 0xC0DE_51DE,
            process: &process,
            disc: &disc,
            payoff: &european_payoff,
            currency: Currency::USD,
            discount_factor,
        };
        let delta = finite_diff_delta_from_inputs(&fd_eu, SPOT, bump_fraction).expect("eu delta");
        let gamma = finite_diff_gamma_from_inputs(&fd_eu, SPOT, bump_fraction).expect("eu gamma");
        // The independent engine takes binary64 views of leg cash before
        // discounting. The stencil retains the exact stored decimal PVs.
        for (estimate, reference) in [(delta, ref_delta_eu), (gamma, ref_gamma_eu)] {
            assert!((estimate.mean - reference.get_mean().unwrap().unwrap()).abs() < 1e-13);
            assert!((estimate.stderr - reference.get_stderr().unwrap().unwrap()).abs() < 1e-13);
            assert_eq!(estimate.grid, grid.times());
        }

        // Continuous Barrier check (exercises uniform recording & antithetic 1 - u replay)
        let mut ref_delta_bar = OnlineStats::new();
        let mut ref_gamma_bar = OnlineStats::new();
        let mut scratch_bar = PathScratch::new(base_inputs, &barrier_payoff, antithetic);
        for path_id in 0..64 {
            let split = rng.split(path_id as u64).expect("split");
            let mut eval = |s0: f64| {
                let mut r = split.clone();
                let inp = PathInputs {
                    initial_state: &[s0],
                    ..base_inputs
                };
                engine
                    .simulate_discounted(&mut r, inp, &mut scratch_bar, path_id, None)
                    .expect("ref barrier eval")
            };
            let vu = eval(up);
            let vb = eval(base);
            let vd = eval(down);
            ref_delta_bar.update((vu - vd) / (2.0 * h)).unwrap();
            ref_gamma_bar
                .update((vu - 2.0 * vb + vd) / (h * h))
                .unwrap();
        }
        let fd_bar = FiniteDiffInputs {
            engine: &engine,
            seed: 0xC0DE_51DE,
            process: &process,
            disc: &disc,
            payoff: &barrier_payoff,
            currency: Currency::USD,
            discount_factor,
        };
        let delta = finite_diff_delta_from_inputs(&fd_bar, SPOT, bump_fraction).expect("bar delta");
        let gamma = finite_diff_gamma_from_inputs(&fd_bar, SPOT, bump_fraction).expect("bar gamma");
        // The independent engine takes binary64 views of leg cash before
        // discounting. The stencil retains the exact stored decimal PVs.
        for (estimate, reference) in [(delta, ref_delta_bar), (gamma, ref_gamma_bar)] {
            assert!((estimate.mean - reference.get_mean().unwrap().unwrap()).abs() < 1e-13);
            assert!((estimate.stderr - reference.get_stderr().unwrap().unwrap()).abs() < 1e-13);
            assert_eq!(estimate.grid, grid.times());
        }
    }
}
