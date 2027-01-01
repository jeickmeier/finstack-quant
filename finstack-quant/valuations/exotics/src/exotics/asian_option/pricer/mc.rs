//! Monte Carlo GBM pricer for Asian options with geometric control-variate
//! variance reduction.

use super::inputs::{fixed_value, gbm_schedule, live_inputs};
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::control_variate::{AsianControl, Coefficient};
use finstack_quant_models::monte_carlo::payoff::asian::Asian;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::{
    attach_mc_diagnostics, check_mc_precision, merged_path_config,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Asian option Monte Carlo pricer.
pub struct AsianOptionMcPricer {
    pub(super) config: PathDependentPricerConfig,
}

impl AsianOptionMcPricer {
    /// Create a new Asian option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn price_internal(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        Ok(self.price_result(inst, curves, as_of)?.value)
    }

    fn price_result(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<ValuationResult> {
        let overrides = &inst.instrument_pricing_overrides;
        let model = &overrides.model_config;
        model.validate()?;
        if let Some(value) = fixed_value(inst, curves, as_of, self.key().model)? {
            return Ok(ValuationResult::stamped(inst.id(), as_of, value));
        }
        let (bs, params) = live_inputs(inst, curves, as_of)?;
        let (fixing_grid, drift, fixing_multipliers) =
            gbm_schedule(&bs, &params.projected_fixings)?;
        let process = GbmProcess::new(GbmParams::new(bs.r_eff()?, bs.q, bs.sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config = merged_path_config(&self.config, overrides, &inst.id, Some("base"))?;
        let payoff = Asian::with_history(
            inst.option_type,
            inst.strike,
            inst.quantity,
            inst.averaging_method,
            fixing_grid.fixing_steps.clone(),
            &params.observed_fixings,
        )?
        .with_fixing_multipliers(&fixing_multipliers)?
        .with_observation_dates(
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &fixing_grid.time_grid,
                as_of,
                inst.expiry,
                params
                    .projected_fixings
                    .iter()
                    .map(|f| f.time)
                    .zip(inst.fixing_dates.iter().copied().filter(|&d| d > as_of)),
            ),
        );
        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);

        let (estimate, diagnostics) = if let Some(groups) = model.asian_control_pilot_groups {
            let controlled = pricer.price_controlled_asian(
                &process,
                bs.spot,
                fixing_grid.time_grid,
                &payoff,
                inst.currency,
                AsianControl {
                    discount_factor: bs.df,
                    coefficient: Coefficient::Pilot(groups),
                },
            )?;
            let diagnostics = [
                ("mc_control_beta", controlled.beta),
                ("mc_geometric_control_pv", controlled.expectation.amount()),
                ("mc_pilot_groups", controlled.pilot_groups as f64),
                (
                    "mc_pilot_trajectories",
                    controlled.pilot_trajectories as f64,
                ),
            ];
            (controlled.pricing.estimate, Some(diagnostics))
        } else {
            (
                pricer
                    .price(
                        &process,
                        bs.spot,
                        fixing_grid.time_grid,
                        &payoff,
                        inst.currency,
                        bs.df,
                    )?
                    .estimate,
                None,
            )
        };
        check_mc_precision(&estimate, model.mc_target_ci_half_width)?;
        let mut result = ValuationResult::stamped(inst.id(), as_of, estimate.mean);
        attach_mc_diagnostics(&mut result, &estimate)?;
        if let Some(terms) = diagnostics {
            for (name, value) in terms {
                result.set_measure(MetricId::custom(name), value)?;
            }
        }
        Ok(result)
    }
}

impl Default for AsianOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for AsianOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "asian_option.mc.price_dyn",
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
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
        self.price_result(asian, market, as_of).map_err(|e| {
            PricingError::from_core(
                e,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(asian)
                    .model(self.key().model),
            )
        })
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let result = self.price_dyn(instrument, market, as_of)?;
        Ok((result.value.amount(), result.value.currency()))
    }
}
