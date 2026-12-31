//! Canonical Heston European Monte Carlo pricing entry points.
//!
//! These free functions own the `TimeGrid` + engine + QE-process + payoff
//! composition that the Python and WASM bindings expose as
//! `price_heston` (Python) / `priceHeston` (WASM), so the pipeline — including its
//! explicit settings for path count, seed, currency and
//! parallelism — is defined once, in Rust. Both hosts are thin delegations.
//!
//! Paths are generated with the Quadratic-Exponential (QE) discretization of
//! Andersen (2008), which stays stable when the Feller condition
//! (`2κθ ≥ σ_v²`, see [`crate::volatility::heston::HestonParams::satisfies_feller`]) is
//! violated — the common case for equity calibrations.
//!
//! # Determinism
//!
//! The same seed reproduces the same price on any thread count; parallel and
//! serial execution are guaranteed identical. On `wasm32` targets parallelism
//! must be disabled because no thread pool is available there.
//!
//! # References
//!
//! - Andersen, L. (2008). "Simple and Efficient Simulation of the Heston
//!   Stochastic Volatility Model." *Journal of Computational Finance*,
//!   11(3), 1-42. `docs/REFERENCES.md#andersen-2008-heston-qe`
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with
//!   Stochastic Volatility with Applications to Bond and Currency Options."
//!   *Review of Financial Studies*, 6(2), 327-343. `docs/REFERENCES.md#heston-1993`

use crate::monte_carlo::discretization::qe_heston::QeHeston;
use crate::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
use crate::monte_carlo::results::MonteCarloResult;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::simulate::TimeGridSpec;
use crate::types::OptionContractParams;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::flat_discount_factor;
use finstack_quant_core::currency::Currency;

/// Monte Carlo run settings of [`price_heston`].
///
/// All simulation controls are required. Only diagnostic capture is optional.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HestonMcSettings {
    /// Independent path estimators in `2..=10_000_000`; each antithetic pair
    /// counts once.
    #[schemars(range(min = 2, max = 10000000))]
    pub num_paths: usize,
    /// Root seed of the Philox path streams, a canonical decimal string in
    /// JSON.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Simulate each estimator as a pair with negated innovations.
    pub antithetic: bool,
    /// Distribute estimators across native workers. Must be false on WASM.
    pub use_parallel: bool,
    /// Uniform or explicit year fractions starting at zero and ending at contract expiry.
    pub time_grid: TimeGridSpec,
    /// Currency stamped on the result.
    pub currency: Currency,
    /// Optional diagnostic selection for physical spot and variance trajectories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<crate::capture::PathRequest>,
}

/// Price a European option under Heston stochastic volatility by Monte Carlo.
///
/// Uses the same contract and dynamics as [`crate::closed_form::heston_price`]
/// with an explicit Monte Carlo simulation grid.
///
/// # Arguments
///
/// * `contract` - Positive spot and strike in quote currency, positive
///   expiry in years, annual continuous rate and dividend yield, and call
///   or put payoff direction.
/// * `heston` - Canonical opening variance and annual dynamics with the
///   spot/variance correlation in `(-1, 1)`.
/// * `settings` - Required model-year grid, estimator count, seed, pairing,
///   execution and currency, with optional path capture.
///
/// # Returns
///
/// A [`MonteCarloResult`] with a discounted estimate, run metadata and requested path diagnostics.
///
/// # Errors
///
/// Returns an error if the expiry, step count, path count, execution mode or
/// discount factor fail validation, or a simulated discounted payoff is
/// non-finite.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::monte_carlo::pricer::heston::{price_heston, HestonMcSettings};
/// use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
/// use finstack_quant_models::types::{OptionContractParams, OptionType};
/// use finstack_quant_models::volatility::heston::HestonParams;
///
/// let contract = OptionContractParams {
///     spot: 100.0, strike: 100.0, rate: 0.03, dividend_yield: 0.0,
///     time_to_expiry: 1.0, option_type: OptionType::Call,
/// };
/// let heston = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7)?;
/// let settings = HestonMcSettings {
///     num_paths: 2_000,
///     seed: 42,
///     time_grid: TimeGridSpec::Uniform { expiry: 1.0, num_steps: 16 },
///     currency: finstack_quant_core::currency::Currency::USD,
///     antithetic: false,
///     use_parallel: false,
///     capture: None,
/// };
/// let result = price_heston(&contract, &heston, &settings)?;
/// assert!(result.estimate.mean.amount() > 0.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn price_heston(
    contract: &OptionContractParams,
    heston: &HestonParams,
    settings: &HestonMcSettings,
) -> Result<MonteCarloResult> {
    contract.validate()?;
    heston.validate()?;
    let expiry = contract.time_to_expiry;
    let num_paths = settings.num_paths;
    let seed = settings.seed;
    let currency = settings.currency;
    let time_grid = crate::monte_carlo::convenience::pricing_grid(
        &settings.time_grid,
        expiry,
        num_paths,
        settings.antithetic,
        2,
        0,
    )?;
    let num_steps = time_grid.get_num_steps();
    let rng = PhiloxRng::with_stream(seed, 0);
    let process = HestonProcess::new(HestonProcessParams {
        r: contract.rate,
        q: contract.dividend_yield,
        model: *heston,
    });
    let mut config = McEngineConfig::new(
        num_paths,
        time_grid,
        settings.use_parallel,
        settings.antithetic,
    );
    config.seed = Some(seed);
    config.capture = settings.capture;
    let engine = McEngine::new(config.with_process(&process));
    let disc = QeHeston::new();
    let initial_state = [contract.spot, heston.get_v0()];
    let discount_factor = flat_discount_factor(contract.rate, expiry)?;

    let payoff = European::new(contract.option_type, contract.strike, 1.0, num_steps)?;
    let mut result = engine.price(McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &initial_state,
        payoff: &payoff,
        currency,
        discount_factor,
    })?;
    result.replay = crate::monte_carlo::results::PricingReplay::QeMHestonEuropean {
        contract: *contract,
        heston: *heston,
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::OptionType;

    fn params() -> HestonProcessParams {
        HestonProcessParams::new(0.03, 0.01, 2.0, 0.04, 0.3, -0.7, 0.04)
            .expect("valid Heston parameters")
    }

    fn settings(seed: u64) -> HestonMcSettings {
        HestonMcSettings {
            num_paths: 4_000,
            seed,
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 16,
            },
            currency: Currency::USD,
            antithetic: false,
            use_parallel: false,
            capture: None,
        }
    }

    #[test]
    fn captured_heston_retains_both_coordinates_and_correlation() {
        let process = params();
        let contract = OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: process.r,
            dividend_yield: process.q,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        };
        let mut config = settings(17);
        config.num_paths = 13;
        let plain = price_heston(&contract, &process.model, &config).unwrap();
        config.capture = Some(crate::capture::PathRequest::sample(5, 42).with_payoffs());
        let observed = price_heston(&contract, &process.model, &config).unwrap();
        assert_eq!(plain.estimate, observed.estimate);
        assert_eq!(plain.run, observed.run);
        assert_eq!(plain.replay, observed.replay);
        let mut wire = serde_json::to_value(&observed).unwrap();
        assert_eq!(wire["replay"]["type"], "qe_m_heston_european");
        assert_eq!(
            wire["replay"]["heston"],
            serde_json::to_value(process.model).unwrap()
        );
        serde_json::from_value::<MonteCarloResult>(wire.clone()).unwrap();
        wire["replay"]["contract"]["spot"] = serde_json::json!(90.);
        assert!(serde_json::from_value::<MonteCarloResult>(wire).is_err());
        let data = observed.capture.unwrap().paths.unwrap();
        assert_eq!(data.paths.len(), 5);
        assert_eq!(data.factors[0].name, "spot");
        assert_eq!(data.factors[1].name, "variance");
        assert_eq!(
            data.correlation.unwrap(),
            [1., process.model.get_rho(), process.model.get_rho(), 1.]
        );
        for path in data.paths {
            assert_eq!(path.states[..2], [100., process.model.get_v0()]);
            assert_eq!(path.states.len(), 2 * 17);
            assert_eq!(path.times.len(), 17);
            assert_eq!(path.payoffs[16], path.settlement.map(|v| v.amount()));
        }
    }

    #[test]
    fn heston_requires_an_explicit_grid_matching_expiry() {
        assert!(serde_json::from_str::<HestonMcSettings>("{}").is_err());
        assert!(serde_json::from_str::<HestonMcSettings>(r#"{"num_steps":12}"#).is_err());
        let config: HestonMcSettings = serde_json::from_str(
            r#"{"time_grid":{"type":"times","times":[0,0.1,1.0]},"num_paths":12,"currency":"USD","antithetic":false,"use_parallel":false,"seed":"42"}"#,
        )
        .unwrap();
        let mut contract = OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 2.0,
            option_type: OptionType::Call,
        };
        assert!(price_heston(&contract, &params().model, &config).is_err());
        contract.time_to_expiry = 1.0;
        assert!(price_heston(&contract, &params().model, &config).is_ok());
    }

    fn atm_call(seed: u64) -> MonteCarloResult {
        {
            let dynamics = &params();
            price_heston(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: OptionType::Call,
                },
                &dynamics.model,
                &settings(seed),
            )
        }
        .expect("Heston call pricing should succeed")
    }

    #[test]
    fn qe_grid_prices_track_fourier_calls_on_both_sides_of_feller()
    -> finstack_quant_core::Result<()> {
        let contract = OptionContractParams {
            spot: 100.,
            strike: 100.,
            rate: 0.03,
            dividend_yield: 0.01,
            time_to_expiry: 1.,
            option_type: OptionType::Call,
        };
        // Independent NumPy Lewis inversion on [0,600] with 512 and 1024
        // Gauss-Legendre nodes (prices agree within 6e-11). The second
        // model can visit the QE zero atom. The screening budget grants
        // five pair errors plus 1% of spot per year times the step width.
        for (sigma, rho, target) in [(0.3, -0.7, 8.5995881013), (0.8, 0.6, 7.6697767877)] {
            let model = HestonParams::new(0.04, 2., 0.04, sigma, rho)?;
            for (num_steps, grid_budget) in [(2, 0.5), (8, 0.125), (32, 0.03125)] {
                let controls = HestonMcSettings {
                    num_paths: 8192,
                    seed: 73,
                    time_grid: TimeGridSpec::Uniform {
                        expiry: 1.,
                        num_steps,
                    },
                    currency: Currency::USD,
                    antithetic: true,
                    use_parallel: false,
                    capture: None,
                };
                let estimate = price_heston(&contract, &model, &controls)?.estimate;
                let price = estimate.mean.amount();
                let se = estimate.stderr.expect("pair standard error");
                assert!(
                    (price - target).abs() < 5. * se + grid_budget,
                    "sigma={sigma}, steps={num_steps}, price={price}, se={se}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn one_step_qe_prices_recover_forward_for_zero_and_tiny_vol_of_vol() {
        let mut contract = OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 0.08333333333333333,
            option_type: OptionType::Call,
        };
        let config = HestonMcSettings {
            num_paths: 8192,
            time_grid: TimeGridSpec::Uniform {
                expiry: contract.time_to_expiry,
                num_steps: 1,
            },
            seed: 59,
            currency: Currency::USD,
            antithetic: false,
            use_parallel: false,
            capture: None,
        };
        for sigma in [0.0, 1e-100, 1e-5] {
            let model = HestonParams::new(0.09, 2.0, 0.01, sigma, -0.7).expect("model");
            contract.option_type = OptionType::Call;
            let call = price_heston(&contract, &model, &config).expect("call");
            contract.option_type = OptionType::Put;
            let put = price_heston(&contract, &model, &config).expect("put");
            // One month of deterministic mean-reverting variance gives
            // equal ATM call and put PVs by independent Black-Scholes
            // integration (NormalDist). At vol-of-vol up to 1e-5 the price
            // change is negligible relative to five sampling errors.
            for result in [call, put] {
                let value = result.estimate.mean.amount();
                let se = result.estimate.stderr.expect("standard error");
                assert!(
                    (value - 3.330633572282049).abs() < 5.0 * se,
                    "vol-of-vol {sigma}, PV {value}, SE {se}"
                );
            }
        }
    }

    #[test]
    fn heston_call_is_deterministic_and_positive() {
        let first = atm_call(42);
        let second = atm_call(42);
        assert_eq!(first.estimate.mean, second.estimate.mean);
        assert_eq!(
            first.estimate.stderr.expect("standard error"),
            second.estimate.stderr.expect("standard error")
        );
        assert!(first.estimate.mean.amount() > 0.0);
        assert!(
            first.estimate.stderr.expect("standard error").is_finite()
                && first.estimate.stderr.expect("standard error") > 0.0
        );
    }

    #[test]
    fn heston_stamps_selected_currency() {
        let result = atm_call(7);
        assert_eq!(result.estimate.mean.currency(), Currency::USD);
    }

    #[test]
    fn heston_put_call_have_distinct_values() {
        let call = atm_call(42);
        let put = {
            let dynamics = &params();
            price_heston(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: OptionType::Put,
                },
                &dynamics.model,
                &settings(42),
            )
        }
        .expect("Heston put pricing should succeed");
        // QuantLib 1.43 AnalyticHestonEngine, 160-point quadrature.
        // Allow five standard errors for the 4,000-path QE sample.
        assert!(
            (call.estimate.mean.amount() - 8.599588101521702).abs()
                < 5.0 * call.estimate.stderr.unwrap()
        );
        assert!(
            (put.estimate.mean.amount() - 6.639158081455719).abs()
                < 5.0 * put.estimate.stderr.unwrap()
        );
        assert_ne!(call.estimate.mean.amount(), put.estimate.mean.amount());
    }
}
