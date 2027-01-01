//! Lookback option pricers (Monte Carlo and analytical).

// Common imports for all pricers
use crate::exotics::lookback_option::types::{LookbackOption, LookbackType};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

// MC-specific imports
use finstack_quant_models::monte_carlo::payoff::lookback::{FloatingStrikeLookback, Lookback};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};

/// Lookback option Monte Carlo pricer.
pub struct LookbackOptionMcPricer {
    config: PathDependentPricerConfig,
}

impl LookbackOptionMcPricer {
    /// Create a new lookback option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
        }
    }

    /// Price a lookback option using Monte Carlo.
    ///
    /// Returns the present value with the Monte Carlo estimate behind it;
    /// the estimate is `None` at or after expiry, where the payoff is known.
    pub(crate) fn price_internal(
        &self,
        inst: &LookbackOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(
        finstack_quant_core::money::Money,
        Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    )> {
        require_observed_extremum(inst, as_of)?;
        if as_of >= inst.expiry {
            let payoff = completed_payoff(inst, curves, as_of)?;
            return Ok((
                finstack_quant_core::money::Money::from_model_value(
                    payoff * inst.quantity,
                    inst.currency,
                )?,
                None,
            ));
        }

        let t = inst
            .day_count
            .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
        if t <= 0. {
            return Err(finstack_quant_core::Error::Validation(
                "live lookback requires positive model time".into(),
            ));
        }

        let LookbackInputs {
            spot,
            r,
            q,
            sigma,
            df: discount_factor,
            ..
        } = collect_lookback_inputs(inst, curves, as_of)?;
        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;

        let gbm_params = GbmParams::new(r, q, sigma)?;
        let process = GbmProcess::new(gbm_params);

        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
                Some("base"),
            )?;

        // Continuous monitoring samples bridge extrema between grid points.
        // Discrete monitoring puts each remaining contractual observation date
        // on the grid and observes the extremum only there.
        let (time_grid, monitoring) =
            inst.monitoring
                .time_grid(as_of, inst.day_count, None, t, &config)?;
        let num_steps = time_grid.get_num_steps();
        let dates =
            inst.monitoring
                .capture_dates(&time_grid, as_of, inst.expiry, None, &monitoring);

        // Time-varying drift: project each MC step with the curve-implied
        // forward drift, so the running extremum is sampled from unbiased
        // per-step spots on a non-flat rate curve. On a flat curve this is
        // bit-equivalent to the constant `(r - q)` drift.
        let process = process.with_drift_schedule(std::sync::Arc::new(
            crate::exotics::bs_gbm::build_gbm_drift_schedule(
                disc_curve.as_ref(),
                as_of,
                inst.expiry,
                inst.day_count,
                q,
                &time_grid,
            )?,
        ));

        // `maturity_step` must equal `num_steps`: the engine fires `on_event` with
        // `state.step = num_steps` on the last iteration (after the final diffusion step),
        // so both the terminal-spot capture and the running-extremum update must include
        // that final step.  Using `num_steps - 1` would read the spot one step before
        // maturity (at time T·(N-1)/N) and exclude the last spot from the tracked extremum.
        let maturity_step = num_steps;

        let currency = inst.currency;

        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
        // Seed the tracked extremum with the observed one if seasoned.
        let initial_extremum = if tracks_max(inst) {
            inst.observed_max
        } else {
            inst.observed_min
        };
        let result = match inst.lookback_type {
            LookbackType::FloatingStrike => {
                // Call pays S_T - S_min, put pays S_max - S_T.
                let payoff = match initial_extremum {
                    Some(level) => FloatingStrikeLookback::with_initial_extremum(
                        inst.option_type,
                        inst.quantity,
                        maturity_step,
                        level,
                    ),
                    None => {
                        FloatingStrikeLookback::new(inst.option_type, inst.quantity, maturity_step)
                    }
                }
                .with_monitoring(monitoring)
                .with_observation_dates(dates);
                let payoff = if matches!(
                    inst.monitoring,
                    finstack_quant_valuations_core::instruments::Monitoring::Continuous
                ) {
                    payoff.with_continuous_monitoring(sigma)?
                } else {
                    payoff
                };
                pricer.price(
                    &process,
                    spot,
                    time_grid,
                    &payoff,
                    currency,
                    discount_factor,
                )?
            }
            LookbackType::FixedStrike => {
                // Call pays max(S_max - K, 0), put pays max(K - S_min, 0).
                let strike = inst.strike.as_ref().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "FixedStrike lookback requires a strike".into(),
                    )
                })?;
                let payoff = match initial_extremum {
                    Some(level) => Lookback::with_initial_extremum(
                        inst.option_type,
                        *strike,
                        inst.quantity,
                        maturity_step,
                        level,
                    ),
                    None => Lookback::new(inst.option_type, *strike, inst.quantity, maturity_step),
                }
                .with_monitoring(monitoring)
                .with_observation_dates(dates);
                let payoff = if matches!(
                    inst.monitoring,
                    finstack_quant_valuations_core::instruments::Monitoring::Continuous
                ) {
                    payoff.with_continuous_monitoring(sigma)?
                } else {
                    payoff
                };
                pricer.price(
                    &process,
                    spot,
                    time_grid,
                    &payoff,
                    currency,
                    discount_factor,
                )?
            }
        };

        Ok((result.estimate.mean, Some(result.estimate)))
    }
}

impl Default for LookbackOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for LookbackOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::LookbackOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "lookback_option.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;

        let (pv, estimate) = self.price_internal(lookback, market, as_of)?;

        let mut result = ValuationResult::stamped(lookback.id(), as_of, pv);
        if let Some(estimate) = estimate {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate)?;
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;
        let (pv, _) = self.price_internal(lookback, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
    }
}

use finstack_quant_models::closed_form::{LookbackPriceParams, lookback_option_price};

/// Whether the payoff depends on the running maximum (fixed-strike call,
/// floating-strike put) rather than the running minimum.
pub(super) fn tracks_max(inst: &LookbackOption) -> bool {
    use finstack_quant_models::types::OptionType;
    matches!(
        (inst.lookback_type, inst.option_type),
        (LookbackType::FixedStrike, OptionType::Call)
            | (LookbackType::FloatingStrike, OptionType::Put)
    )
}

pub(super) fn require_observed_extremum(
    inst: &LookbackOption,
    as_of: Date,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_valuations_core::instruments::Monitoring;
    let has_history = match &inst.monitoring {
        Monitoring::Continuous => {
            if inst.monitoring_start.is_some_and(|date| date > as_of) {
                return Err(finstack_quant_core::Error::Validation(
                    "continuous lookback monitoring has not started".into(),
                ));
            }
            inst.monitoring_start != Some(as_of.min(inst.expiry))
        }
        Monitoring::Discrete { observation_dates } => {
            observation_dates.iter().any(|date| *date < as_of)
        }
    };
    let needs_max = tracks_max(inst);
    if has_history
        && if needs_max {
            inst.observed_max.is_none()
        } else {
            inst.observed_min.is_none()
        }
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LookbackOption '{}' requires {} for elapsed monitoring or explicit monitoring_start for a fresh continuous window",
            inst.id,
            if needs_max {
                "observed_max"
            } else {
                "observed_min"
            }
        )));
    }
    Ok(())
}

/// Underlying positive spot from `spot_id`; a price-typed scalar must be quoted
/// in the option currency (a lookback has no quanto leg), else `CurrencyMismatch`.
fn lookback_spot(
    inst: &LookbackOption,
    curves: &MarketContext,
) -> finstack_quant_core::Result<f64> {
    crate::exotics::bs_gbm::resolve_positive_spot(
        curves,
        &inst.spot_id,
        inst.currency,
        "LookbackOption",
    )
}

fn terminal_lookback_spot(
    inst: &LookbackOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if let Some(fixing) = inst.expiry_fixing {
        return Ok(fixing);
    }
    if as_of == inst.expiry {
        return lookback_spot(inst, curves);
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "LookbackOption '{}' requires expiry_fixing when valued after expiry {}",
        inst.id, inst.expiry
    )))
}

pub(super) fn completed_payoff(
    inst: &LookbackOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    use finstack_quant_valuations_core::instruments::Monitoring;
    if inst.lookback_type == LookbackType::FixedStrike
        && matches!(&inst.monitoring,Monitoring::Discrete{observation_dates} if !observation_dates.contains(&inst.expiry))
    {
        // All scheduled observations precede expiry. The certified extremum
        // fixes this payoff independently of any terminal underlying fixing.
        let extremum = if tracks_max(inst) {
            inst.observed_max
        } else {
            inst.observed_min
        }
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing final fixed lookback extremum".into())
        })?;
        let strike = inst.strike.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing fixed lookback strike".into())
        })?;
        return Ok(inst.option_type.intrinsic(extremum, strike));
    }
    expired_lookback_payoff(inst, terminal_lookback_spot(inst, market, as_of)?)
}

fn expired_lookback_payoff(inst: &LookbackOption, spot: f64) -> finstack_quant_core::Result<f64> {
    let observes_expiry = match &inst.monitoring {
        finstack_quant_valuations_core::instruments::Monitoring::Continuous => true,
        finstack_quant_valuations_core::instruments::Monitoring::Discrete { observation_dates } => {
            observation_dates.contains(&inst.expiry)
        }
    };
    // When expiry is the only eligible observation there is no earlier
    // extremum to certify. The terminal fixing supplies the entire window.
    let singleton = match &inst.monitoring {
        finstack_quant_valuations_core::instruments::Monitoring::Continuous => {
            inst.monitoring_start == Some(inst.expiry)
        }
        finstack_quant_valuations_core::instruments::Monitoring::Discrete { observation_dates } => {
            observation_dates.as_slice() == [inst.expiry]
        }
    };
    let require_max = || {
        if singleton {
            return Ok(spot);
        }
        inst.observed_max.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' requires observed_max for settled payoff",
                inst.id
            ))
        })
    };
    let require_min = || {
        if singleton {
            return Ok(spot);
        }
        inst.observed_min.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' requires observed_min for settled payoff",
                inst.id
            ))
        })
    };
    let payoff = match inst.lookback_type {
        LookbackType::FixedStrike => {
            let strike = inst.strike.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FixedStrike lookback requires a strike".to_string(),
                )
            })?;
            match inst.option_type {
                finstack_quant_models::types::OptionType::Call => {
                    let observed_max = require_max()?;
                    let maximum = if observes_expiry {
                        observed_max.max(spot)
                    } else {
                        observed_max
                    };
                    (maximum - strike).max(0.0)
                }
                finstack_quant_models::types::OptionType::Put => {
                    let observed_min = require_min()?;
                    let minimum = if observes_expiry {
                        observed_min.min(spot)
                    } else {
                        observed_min
                    };
                    (strike - minimum).max(0.0)
                }
            }
        }
        LookbackType::FloatingStrike => match inst.option_type {
            finstack_quant_models::types::OptionType::Call => {
                let observed_min = require_min()?;
                let minimum = if observes_expiry {
                    observed_min.min(spot)
                } else {
                    observed_min
                };
                (spot - minimum).max(0.0)
            }
            finstack_quant_models::types::OptionType::Put => {
                let observed_max = require_max()?;
                let maximum = if observes_expiry {
                    observed_max.max(spot)
                } else {
                    observed_max
                };
                (maximum - spot).max(0.0)
            }
        },
    };
    Ok(payoff)
}

/// Market inputs shared by the Monte Carlo and analytical lookback pricers.
struct LookbackInputs {
    spot: f64,
    /// Zero rate consistent with the dated discount factor `df`.
    r: f64,
    q: f64,
    /// Volatility at the strike (spot for floating-strike lookbacks).
    sigma: f64,
    /// Instrument-day-count time to expiry.
    t: f64,
    /// Dated discount factor to expiry.
    df: f64,
}

/// Collect the lookback pricing inputs in a fixed read order: discount curve,
/// spot, dividend yield, volatility.
fn collect_lookback_inputs(
    inst: &LookbackOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<LookbackInputs> {
    let bs = crate::exotics::bs_gbm::collect_bs_inputs(
        curves,
        as_of,
        crate::exotics::bs_gbm::BsMarketInputSpec {
            context_label: "LookbackOption",
            day_count: inst.day_count,
            expiry: inst.expiry,
            discount_curve_id: &inst.discount_curve_id,
            spot_id: &inst.spot_id,
            vol_surface_id: &inst.vol_surface_id,
            div_yield_id: inst.div_yield_id.as_ref(),
            currency: inst.currency,
            market_quotes: &inst.instrument_pricing_overrides.market_quotes,
            vol_surface_extrapolation: inst
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            vol_strike: inst.strike,
        },
    )?;
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        bs.df,
        bs.t,
        "LookbackOption discount curve",
    )?;
    Ok(LookbackInputs {
        spot: bs.spot,
        r,
        q: bs.q,
        sigma: bs.sigma,
        t: bs.t,
        df: bs.df,
    })
}

/// Lookback option analytical pricer (continuous monitoring).
pub(crate) struct LookbackOptionAnalyticalPricer;

impl LookbackOptionAnalyticalPricer {
    fn price_raw_internal(
        lookback: &LookbackOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        if matches!(
            lookback.monitoring,
            finstack_quant_valuations_core::instruments::Monitoring::Discrete { .. }
        ) {
            return Err(PricingError::model_failure_with_context(
                "Analytical lookback pricing requires continuous monitoring; use Monte Carlo for discrete observation dates".to_string(),
                PricingErrorContext::from_instrument(lookback),
            ));
        }
        require_observed_extremum(lookback, as_of)?;

        if as_of >= lookback.expiry {
            let payoff = completed_payoff(lookback, market, as_of)?;
            return Ok(payoff * lookback.quantity);
        }

        let LookbackInputs {
            spot,
            r,
            q,
            sigma,
            t,
            df,
        } = collect_lookback_inputs(lookback, market, as_of)?;

        if t <= 0. {
            return Err(PricingError::invalid_input_with_context(
                "live lookback requires positive model time",
                PricingErrorContext::from_instrument(lookback),
            ));
        }

        // The dated instrument holds prior history; continuous monitoring
        // includes this eligible observation before the inclusive quote.
        let spot_extremum = if tracks_max(lookback) {
            lookback.observed_max.unwrap_or(spot).max(spot)
        } else {
            lookback.observed_min.unwrap_or(spot).min(spot)
        };

        let strike = match lookback.lookback_type {
            LookbackType::FixedStrike => {
                let strike = lookback.strike.ok_or_else(|| {
                    PricingError::model_failure_with_context(
                        "FixedStrike lookback requires a strike",
                        PricingErrorContext::default(),
                    )
                })?;
                Some(strike)
            }
            LookbackType::FloatingStrike => None,
        };
        let price = lookback_option_price(&LookbackPriceParams {
            spot,
            strike,
            carry: r - q,
            discount: df,
            time: t,
            volatility: sigma,
            extremum: spot_extremum,
            option_type: lookback.option_type,
        })?;
        Ok(price * lookback.quantity)
    }
}

impl Pricer for LookbackOptionAnalyticalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::LookbackOption,
            ModelKey::LookbackBSContinuous,
        )
    }

    #[tracing::instrument(
        name = "lookback_option.analytical.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;
        let raw = Self::price_raw_internal(lookback, market, as_of)?;
        let pv = Money::from_model_value(raw, lookback.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    lookback,
                ),
            )
        })?;
        Ok(ValuationResult::stamped(lookback.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;
        let raw = Self::price_raw_internal(lookback, market, as_of)?;
        Ok((raw, lookback.currency))
    }
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
