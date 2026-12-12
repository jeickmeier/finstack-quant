//! Shared interpretation of explicit Asian contracts for pricing and density scores.

use super::PathDependentPricer;
use super::lrm::lrm_storage_bytes;
use crate::monte_carlo::convenience::{pricing_grid, resolve_currency};
use crate::monte_carlo::greeks::lrm::LrmGreeks;
use crate::monte_carlo::payoff::asian::{Asian, AsianFixingHistory, AveragingMethod};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::results::MoneyEstimate;
use crate::monte_carlo::simulate::TimeGridSpec;
use crate::types::OptionMarketParams;
use finstack_quant_core::cashflow::flat_discount_factor;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

/// One observation of the simulated spot on an Asian option's model grid.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct AsianFixing {
    /// Zero-based grid index. Step zero observes the initial spot and is ineligible for LRM.
    pub step: usize,
    /// Finite, strictly positive level multiplier. Each row counts once in the average.
    pub multiplier: f64,
}

/// The simulation grid and contractual observations of a unit-notional Asian option.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AsianMcSettings {
    /// Model years from zero to the exact market expiry, including all future fixing times.
    pub time_grid: TimeGridSpec,
    /// Arithmetic or geometric average of the history and all scheduled observations.
    pub averaging: AveragingMethod,
    /// Nondecreasing grid indices. Tied rows observe the same spot with their own multipliers.
    pub fixings: Vec<AsianFixing>,
    /// Already observed contractual levels in strike units. Supply an empty list for a new trade.
    /// Arithmetic levels may be signed. Geometric levels must be nonnegative.
    pub history: Vec<f64>,
}

struct AsianRun {
    process: GbmProcess,
    grid: TimeGrid,
    payoff: Asian,
    currency: Currency,
    discount_factor: f64,
}

impl AsianMcSettings {
    fn checked_history(&self) -> Result<AsianFixingHistory> {
        let mut history = AsianFixingHistory::default();
        for &level in &self.history {
            if !level.is_finite() {
                return Err(Error::Validation(
                    "Asian history requires finite levels".into(),
                ));
            }
            match self.averaging {
                AveragingMethod::Arithmetic => history.sum += level,
                AveragingMethod::Geometric if level < 0.0 => {
                    return Err(Error::Validation(
                        "geometric Asian history cannot contain a negative level".into(),
                    ));
                }
                // A zero level has zero product, including after subsequent positive observations.
                AveragingMethod::Geometric => history.log_sum += level.ln(),
            }
        }
        if !history.sum.is_finite() {
            return Err(Error::Validation(
                "Asian fixing history sum overflowed".into(),
            ));
        }
        history.count = self.history.len();
        Ok(history)
    }
}

impl PathDependentPricer {
    fn asian_run(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Option<Currency>,
        score: bool,
    ) -> Result<AsianRun> {
        self.config.validate()?;
        if score {
            params.validate()?;
            self.validate_lrm_mode()?;
            if settings.fixings.is_empty() || settings.fixings.iter().any(|row| row.step == 0) {
                return Err(Error::Validation(
                    "LRM requires at least one fixing and all live fixings must have positive time"
                        .into(),
                ));
            }
        } else {
            params.validate_allow_zero_vol()?;
        }

        let steps = settings.time_grid.num_steps();
        if self.config.use_sobol {
            self.validate_sobol_configuration(steps, 1)?;
        }
        if settings.fixings.is_empty() && settings.history.is_empty() {
            return Err(Error::Validation(
                "Asian pricing requires fixings or history".into(),
            ));
        }
        if !settings.fixings.is_sorted_by_key(|row| row.step)
            || settings
                .fixings
                .iter()
                .any(|row| row.step > steps || !row.multiplier.is_finite() || row.multiplier <= 0.0)
        {
            return Err(Error::Validation("Asian fixings require nondecreasing indices on time_grid and finite positive multipliers".into()));
        }
        let history = settings.checked_history()?;
        let currency = resolve_currency(currency)?;
        let discount_factor = flat_discount_factor(params.rate, params.time_to_expiry)?;
        let process = GbmProcess::new(GbmParams::new(
            params.rate,
            params.dividend_yield,
            params.volatility,
        )?);

        // Bound the input rows, temporary indices and multipliers, and the
        // prepared schedule. Cloned payoffs share their immutable schedule.
        let estimator_bytes = if score {
            lrm_storage_bytes(&self.config, steps)?
        } else {
            let capture =
                self.config
                    .path_capture
                    .storage_bytes(self.config.num_paths, steps, 1)?;
            let chunks = if self.config.use_sobol {
                0
            } else {
                self.config.num_paths.div_ceil(self.config.chunk_size)
            };
            // Parallel pricing keeps each chunk's moments and captured paths
            // alongside the range table until the ordered merge.
            let mut bytes_per_chunk = size_of::<std::ops::Range<usize>>();
            if self.config.use_parallel && !cfg!(target_arch = "wasm32") {
                use crate::monte_carlo::paths::SimulatedPath;
                use finstack_quant_core::math::stats::OnlineStats;
                bytes_per_chunk += size_of::<Result<(OnlineStats, Vec<SimulatedPath>)>>();
            }
            chunks
                .checked_mul(bytes_per_chunk)
                .and_then(|n| n.checked_add(capture))
                .ok_or_else(|| Error::Validation("Asian estimator storage overflow".into()))?
        };
        let extra_bytes = settings
            .fixings
            .len()
            .checked_mul(size_of::<AsianFixing>() + Asian::PREPARATION_BYTES_PER_FIXING)
            .and_then(|n| n.checked_add(size_of_val(settings.history.as_slice())))
            .and_then(|n| n.checked_add(estimator_bytes))
            .ok_or_else(|| Error::Validation("Asian live storage overflow".into()))?;
        let grid = pricing_grid(
            &settings.time_grid,
            params.time_to_expiry,
            self.config.num_paths,
            self.config.antithetic,
            1,
            extra_bytes,
        )?;
        let (indices, multipliers): (Vec<_>, Vec<_>) = settings
            .fixings
            .iter()
            .map(|row| (row.step, row.multiplier))
            .unzip();
        let payoff = Asian::with_weighted_history(
            params.option_type,
            params.strike,
            1.0,
            settings.averaging,
            indices,
            history,
            &multipliers,
        )?;
        Ok(AsianRun {
            process,
            grid,
            payoff,
            currency,
            discount_factor,
        })
    }

    /// Price a unit-notional Asian under exact GBM with flat continuous discounting.
    ///
    /// # Arguments
    ///
    /// * `params` - Positive spot and strike, signed annual continuous rates,
    ///   nonnegative annual decimal volatility, positive expiry in years and payoff direction.
    /// * `settings` - Required simulation grid, averaging rule, contractual fixing rows
    ///   and observed levels. At least one observation is required, including history.
    /// * `currency` - Estimate currency. Omission selects the registry currency.
    ///
    /// # Errors
    ///
    /// Rejects invalid market inputs, unmatched expiry, invalid observations,
    /// inadmissible simulation resources and failed simulation.
    pub fn price_asian(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Option<Currency>,
    ) -> Result<MoneyEstimate> {
        let run = self.asian_run(params, settings, currency, false)?;
        self.price(
            &run.process,
            params.spot,
            run.grid,
            &run.payoff,
            run.currency,
            run.discount_factor,
        )
    }

    /// Price the same Asian contract and estimate its likelihood-ratio delta and vega.
    ///
    /// # Arguments
    ///
    /// * `params` - Market as for [`Self::price_asian`], with strictly positive
    ///   decimal volatility and strictly positive expiry in years.
    /// * `settings` - Explicit grid and observations as for [`Self::price_asian`].
    ///   Supply at least one live fixing and no step-zero rows. History stays fixed.
    /// * `currency` - Estimate currency. Omission selects the registry currency.
    ///
    /// # Errors
    ///
    /// Rejects invalid markets or schedules, QMC, capture and inadmissible work
    /// or storage. Propagates errors from the shared simulation and score calculation.
    pub fn price_with_lrm_greeks(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Option<Currency>,
    ) -> Result<LrmGreeks> {
        let run = self.asian_run(params, settings, currency, true)?;
        self.price_with_lrm_greeks_from_payoff(
            &run.process,
            params.spot,
            run.grid,
            &run.payoff,
            run.currency,
            run.discount_factor,
        )
    }
}
