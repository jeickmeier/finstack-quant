//! Shared interpretation of explicit Asian contracts for pricing and density scores.

use super::PathDependentPricer;
use super::lrm::lrm_storage_bytes;
use crate::monte_carlo::convenience::pricing_grid;
use crate::monte_carlo::engine::McEngine;
use crate::monte_carlo::greeks::lrm::LrmGreeks;
use crate::monte_carlo::payoff::asian::{Asian, AsianFixing, AveragingMethod};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::results::MonteCarloResult;
use crate::monte_carlo::simulate::TimeGridSpec;
use crate::types::OptionMarketParams;
use finstack_quant_core::cashflow::flat_discount_factor;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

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

impl PathDependentPricer {
    fn asian_run(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Currency,
        score: bool,
    ) -> Result<AsianRun> {
        self.config.validate()?;
        params.validate()?;
        if score {
            finstack_quant_core::validation::validate_f64_positive(
                params.volatility,
                "Asian LRM volatility",
            )?;
            self.validate_lrm_mode()?;
            if settings.fixings.is_empty() || settings.fixings.iter().any(|row| row.step == 0) {
                return Err(Error::Validation(
                    "LRM requires at least one fixing and all live fixings must have positive time"
                        .into(),
                ));
            }
        }

        let steps = settings.time_grid.get_num_steps();
        self.config.check_sobol_dimension(steps, 1)?;
        if settings.fixings.iter().any(|row| row.step > steps) {
            return Err(Error::Validation(
                "Asian fixing steps must lie on the simulation grid".into(),
            ));
        }
        let discount_factor = flat_discount_factor(params.rate, params.time_to_expiry)?;
        let process = GbmProcess::new(GbmParams::new(
            params.rate,
            params.dividend_yield,
            params.volatility,
        )?);

        // Count both the caller's rows and the immutable schedule shared by path clones.
        let estimator_bytes = if score {
            lrm_storage_bytes(&self.config, steps)?
        } else {
            let _capture_scope = crate::capture::enter_direct_price(self.config.capture);
            let request = self.config.capture.or_else(crate::capture::path_request);
            let parallel = self.config.use_parallel && !crate::capture::streaming();
            let capture = request.map_or(Ok(0), |request| {
                request.storage_bytes_for_run(
                    self.config.num_paths * (1 + usize::from(self.config.antithetic)),
                    steps,
                    1,
                    parallel,
                    self.config.antithetic,
                )
            })?;
            if self.config.sobol.is_some() {
                capture
            } else {
                McEngine::pricing_storage_bytes(
                    self.config.num_paths,
                    self.config.chunk_size,
                    parallel,
                    capture,
                )?
            }
        };
        let extra_bytes = settings
            .fixings
            .len()
            .checked_mul(2 * size_of::<AsianFixing>())
            .and_then(|n| n.checked_add(size_of_val(settings.history.as_slice())))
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
        let payoff = Asian::from_fixings(
            params.option_type,
            params.strike,
            1.0,
            settings.averaging,
            settings.fixings.as_slice().into(),
            &settings.history,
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
    /// * `currency` - Estimate currency.
    ///
    /// # Errors
    ///
    /// Rejects invalid market inputs, unmatched expiry, invalid observations,
    /// inadmissible simulation resources and failed simulation.
    pub fn price_asian(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Currency,
    ) -> Result<MonteCarloResult> {
        let run = self.asian_run(params, settings, currency, false)?;
        let mut result = self.price(
            &run.process,
            params.spot,
            run.grid,
            &run.payoff,
            run.currency,
            run.discount_factor,
        )?;
        drop(run.payoff);
        result.replay = crate::monte_carlo::results::PricingReplay::ExactGbmAsian {
            market: params.clone(),
            averaging: settings.averaging,
            fixings: settings.fixings.clone(),
            history: settings.history.clone(),
            settlement_date: self.settlement_date,
        };
        Ok(result)
    }

    /// Price the same Asian contract and estimate its likelihood-ratio delta and vega.
    ///
    /// # Arguments
    ///
    /// * `params` - Market as for [`Self::price_asian`], with strictly positive
    ///   decimal volatility and strictly positive expiry in years.
    /// * `settings` - Explicit grid and observations as for [`Self::price_asian`].
    ///   Supply at least one live fixing and no step-zero rows. History stays fixed.
    /// * `currency` - Required settlement and reporting currency.
    ///
    /// # Errors
    ///
    /// Rejects invalid markets or schedules, QMC, capture and inadmissible work
    /// or storage. Propagates errors from the shared simulation and score calculation.
    pub fn price_with_lrm_greeks(
        &self,
        params: &OptionMarketParams,
        settings: &AsianMcSettings,
        currency: Currency,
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
