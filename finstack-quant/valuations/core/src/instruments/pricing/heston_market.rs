//! Valuation-side resolution of scoped Heston parameters.

use finstack_quant_core::market_data::context::{
    MarketContext, StochasticVolModelKind, StochasticVolParameters,
};
use finstack_quant_models::volatility::heston::HestonParams;

/// Validate that a scoped stochastic-volatility parameter block's `base_date`
/// and `day_count` match the valuation date and instrument day count.
///
/// # Arguments
///
/// * `market` - Market context holding scoped stochastic-volatility parameter blocks.
/// * `kind` - Stochastic-volatility model family key.
/// * `underlying` - Underlying identifier scoping the parameter block.
/// * `as_of` - Valuation date that `model.base_date` must equal.
/// * `day_count` - Instrument day-count basis that `model.day_count` must equal.
///
/// # Errors
///
/// Returns `InputError::NotFound` when no block exists for `(kind, underlying)`,
/// or `Error::Validation` when `base_date` or `day_count` does not match.
pub fn validate_stochastic_vol_clock(
    market: &MarketContext,
    kind: StochasticVolModelKind,
    underlying: &str,
    as_of: finstack_quant_core::dates::Date,
    day_count: finstack_quant_core::dates::DayCount,
) -> finstack_quant_core::Result<()> {
    let model = market.get_stochastic_vol_model(kind, underlying)?;
    if model.base_date != as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic volatility block ({kind:?}, '{underlying}') base_date {} does not match valuation date {as_of}",
            model.base_date
        )));
    }
    if model.day_count != day_count {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic volatility block ({kind:?}, '{underlying}') day_count {:?} does not match instrument day_count {day_count:?}",
            model.day_count
        )));
    }
    Ok(())
}

/// Resolve a scoped Heston parameter block for `underlying` from a valuation
/// market context.
///
/// Replaces the retired global `HESTON_*` scalar lookup with a typed
/// [`StochasticVolParameters::Heston`] block keyed by `(Heston, underlying)`.
///
/// # Arguments
///
/// * `market` - Market context holding scoped stochastic-volatility parameter blocks.
/// * `underlying` - Underlying identifier scoping the Heston parameter block
///   (for example, `"SPX"` or `"AAPL"`).
///
/// # Errors
///
/// Returns `InputError::NotFound` when no Heston block exists for `underlying`,
/// or `Error::Validation` when the parameter set violates [`HestonParams::new`].
pub fn heston_params_from_market_strict(
    market: &MarketContext,
    underlying: &str,
) -> finstack_quant_core::Result<HestonParams> {
    let model = market.get_stochastic_vol_model(StochasticVolModelKind::Heston, underlying)?;
    let StochasticVolParameters::Heston {
        v0,
        kappa,
        theta,
        vol_of_vol,
        rho,
    } = model.parameters
    else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic volatility block for '{underlying}' is not Heston"
        )));
    };
    HestonParams::new(v0, kappa, theta, vol_of_vol, rho)
}

/// Simulation parameters for running the shared Heston QE Monte Carlo engine.
pub struct HestonMcRequest<'a> {
    /// Instrument identifier used for deterministic seed derivation.
    pub instrument_id: &'a finstack_quant_core::types::InstrumentId,
    /// Underlying identifier scoping the Heston parameter block in `market`.
    pub underlying: &'a str,
    /// Model configuration overrides (`mc_paths`, `mc_antithetic`, `mc_seed_scenario`, `mc_target_ci_half_width`).
    pub model_config: &'a crate::instruments::pricing_overrides::ModelConfig,
    /// Explicit path count used when `model_config.mc_paths` is unset; must be in `2..=10_000_000`.
    pub default_num_paths: Option<usize>,
    /// Initial underlying spot price.
    pub spot: f64,
    /// Continuously compounded risk-free rate consistent with `discount_factor`.
    pub r: f64,
    /// Continuously compounded dividend yield.
    pub q: f64,
    /// Discount factor from valuation date to settlement.
    pub discount_factor: f64,
    /// Contractual terminal payment date, which may follow the last fixing.
    pub settlement_date: finstack_quant_core::dates::Date,
    /// Payoff and valuation currency.
    pub currency: finstack_quant_core::currency::Currency,
    /// Discretized simulation time grid.
    pub time_grid: finstack_quant_core::math::time_grid::TimeGrid,
    /// Optional cumulative deterministic drift schedule attached to the Heston process.
    pub drift_schedule:
        Option<std::sync::Arc<finstack_quant_models::monte_carlo::process::gbm::DriftSchedule>>,
}

/// Price an instrument under the Heston QE Monte Carlo engine using a scoped
/// market parameter block and explicit simulation controls.
///
/// Resolves the Heston block for `req.underlying` via
/// [`heston_params_from_market_strict`], requires explicit `mc_paths` (or
/// `req.default_num_paths`) in `2..=10_000_000` and an explicit
/// `model_config.mc_seed_scenario` (no implicit `"base"` fallback), and runs
/// [QE Heston](finstack_quant_models::monte_carlo::discretization::qe_heston::QeHeston)
/// with [PhiloxRng](finstack_quant_models::monte_carlo::rng::philox::PhiloxRng).
///
/// # Arguments
///
/// * `market` - Market context supplying the scoped Heston parameter block.
/// * `req` - Prepared grid, carry, spot, currency, underlying, and override inputs.
/// * `build_payoff` - Factory constructing the path payoff on the resolved simulation grid.
///
/// # Errors
///
/// Returns `Error::Validation` when `mc_paths` or `mc_seed_scenario` is missing
/// or invalid, when the precision target is missed, or when Heston parameters
/// are missing or inadmissible.
pub fn price_heston_mc<P>(
    market: &MarketContext,
    req: HestonMcRequest<'_>,
    build_payoff: impl FnOnce(
        &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<P>,
) -> finstack_quant_core::Result<finstack_quant_models::monte_carlo::results::MoneyEstimate>
where
    P: finstack_quant_models::monte_carlo::traits::Payoff + Sync,
{
    use crate::instruments::pricing::monte_carlo::resolve_mc_paths;
    use finstack_quant_models::monte_carlo::discretization::qe_heston::QeHeston;
    use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
    use finstack_quant_models::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
    use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;

    let heston_params = heston_params_from_market_strict(market, req.underlying)?;
    let num_paths = match (req.model_config.mc_paths, req.default_num_paths) {
        (Some(n), _) => resolve_mc_paths(Some(n), n)?,
        (None, Some(d)) => resolve_mc_paths(None, d)?,
        (None, None) => {
            return Err(finstack_quant_core::Error::Validation(
                "Heston Monte Carlo requires an explicit mc_paths count in 2..=10000000".into(),
            ));
        }
    };
    let scenario = req
        .model_config
        .mc_seed_scenario
        .as_deref()
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Heston Monte Carlo requires an explicit mc_seed_scenario label".into(),
            )
        })?;
    // Preflight trajectory-step budget before allocating paths or RNG state.
    const MAX_HESTON_TRAJECTORY_STEPS: usize = 50_000_000;
    let total_steps = num_paths
        .checked_mul(req.time_grid.get_num_steps())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Heston Monte Carlo trajectory step count overflows usize".into(),
            )
        })?;
    if total_steps > MAX_HESTON_TRAJECTORY_STEPS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Heston Monte Carlo trajectory budget exceeded: {num_paths} paths × {} steps = {total_steps} > {MAX_HESTON_TRAJECTORY_STEPS}",
            req.time_grid.get_num_steps()
        )));
    }
    let payoff = build_payoff(&req.time_grid)?;
    let mut process = HestonProcess::new(HestonProcessParams {
        r: req.r,
        q: req.q,
        model: heston_params,
    });
    if let Some(drift_schedule) = req.drift_schedule {
        process = process.with_drift_schedule(drift_schedule);
    }

    let mut engine_config = McEngineConfig::new(
        num_paths,
        req.time_grid,
        !cfg!(target_arch = "wasm32"),
        false,
    );
    if let Some(antithetic) = req.model_config.mc_antithetic {
        engine_config.antithetic = antithetic;
    }
    let seed = finstack_quant_models::monte_carlo::seed::derive_seed(req.instrument_id, scenario);
    engine_config.seed = Some(seed);
    engine_config.settlement_date = Some(req.settlement_date);
    let engine = McEngine::new(engine_config.with_process(&process));
    let rng = PhiloxRng::with_stream(seed, 0);
    let discretization = QeHeston::new();
    let initial_state = [req.spot, heston_params.get_v0()];

    let result = engine
        .price(McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &discretization,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: req.currency,
            discount_factor: req.discount_factor,
        })?
        .estimate;

    super::monte_carlo::check_mc_precision(&result, req.model_config.mc_target_ci_half_width)?;
    if result.stderr.is_none() {
        return Err(finstack_quant_core::Error::Internal(
            "fixed-budget Heston estimate missing standard error".into(),
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::StochasticVolModel;
    use time::macros::date;

    #[test]
    fn strict_resolution_rejects_missing_scoped_heston_block() {
        let error = heston_params_from_market_strict(&MarketContext::new(), "SPX")
            .expect_err("missing Heston block must fail");
        assert!(error.to_string().contains("SPX"), "{error}");
    }

    #[test]
    fn scoped_heston_blocks_isolate_distinct_underliers() {
        let as_of = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "SPX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::Heston {
                    v0: 0.04,
                    kappa: 1.5,
                    theta: 0.05,
                    vol_of_vol: 0.4,
                    rho: -0.7,
                },
            })
            .expect("SPX block")
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "AAPL".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::Heston {
                    v0: 0.09,
                    kappa: 2.2,
                    theta: 0.08,
                    vol_of_vol: 0.6,
                    rho: -0.4,
                },
            })
            .expect("AAPL block");

        let spx = heston_params_from_market_strict(&market, "SPX").expect("SPX");
        let aapl = heston_params_from_market_strict(&market, "AAPL").expect("AAPL");
        assert_eq!(spx.get_kappa(), 1.5);
        assert_eq!(spx.get_v0(), 0.04);
        assert_eq!(aapl.get_kappa(), 2.2);
        assert_eq!(aapl.get_v0(), 0.09);
        assert!(heston_params_from_market_strict(&market, "MSFT").is_err());
    }

    #[test]
    fn heston_mc_rejects_excessive_trajectory_budget() {
        let as_of = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "SPX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::Heston {
                    v0: 0.04,
                    kappa: 1.5,
                    theta: 0.04,
                    vol_of_vol: 0.4,
                    rho: -0.7,
                },
            })
            .expect("SPX block");
        let cfg = crate::instruments::pricing_overrides::ModelConfig {
            mc_paths: Some(200_000),
            mc_seed_scenario: Some("budget-test".into()),
            ..Default::default()
        };
        let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 252).expect("grid");
        let err = price_heston_mc(
            &market,
            HestonMcRequest {
                instrument_id: &finstack_quant_core::types::InstrumentId::new("TEST-HESTON"),
                underlying: "SPX",
                model_config: &cfg,
                default_num_paths: None,
                spot: 100.0,
                r: 0.03,
                q: 0.01,
                discount_factor: 0.97,
                settlement_date: date!(2026 - 01 - 01),
                currency: finstack_quant_core::currency::Currency::USD,
                time_grid: grid,
                drift_schedule: None,
            },
            |g| {
                finstack_quant_models::monte_carlo::payoff::vanilla::European::new(
                    finstack_quant_models::types::OptionType::Call,
                    100.0,
                    1.0,
                    g.get_num_steps(),
                )
            },
        )
        .expect_err("200k * 252 = 50.4M > 50M must fail preflight");
        assert!(
            err.to_string().contains("trajectory budget exceeded"),
            "unexpected error: {err}"
        );
    }
}
