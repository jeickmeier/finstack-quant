//! Monte Carlo GBM pricer for Asian options with geometric control-variate
//! variance reduction.

use super::inputs::{fixed_value, gbm_schedule, live_inputs};
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::asian_option_price;
use finstack_quant_models::monte_carlo::control_variate::apply_control_variate;
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_valuations_core::instruments::Instrument;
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
            config: PathDependentPricerConfig::default(),
        }
    }

    /// Price an Asian option using Monte Carlo.
    pub(crate) fn price_internal(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        if let Some(value) = fixed_value(inst, curves, as_of)? {
            return Ok(value);
        }
        let (bs, mut params) = live_inputs(inst, curves, as_of)?;
        let (grid, drift, multipliers) = gbm_schedule(&bs, &params.projected_fixings)?;
        let process = GbmProcess::new(GbmParams::new(bs.r_eff()?, bs.q, bs.sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let payoff = Asian::with_history(
            inst.option_type,
            inst.strike,
            inst.quantity,
            inst.averaging_method,
            grid.fixing_steps,
            &params.observed_fixings,
        )?
        .with_fixing_multipliers(&multipliers)?
        .with_observation_dates(
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &grid.time_grid,
                as_of,
                inst.expiry,
                params
                    .projected_fixings
                    .iter()
                    .map(|f| f.time)
                    .zip(inst.fixing_dates.iter().copied().filter(|&d| d > as_of)),
            ),
        );
        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;

        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
        if inst.averaging_method == AveragingMethod::Geometric {
            return Ok(pricer
                .price(
                    &process,
                    bs.spot,
                    grid.time_grid,
                    &payoff,
                    inst.currency,
                    bs.df,
                )?
                .estimate
                .mean);
        }

        // The paired collector stores discounted payoffs for the entire
        // position. Scale the per-unit geometric expectation exactly once.
        params.averaging = AveragingMethod::Geometric;
        let control = inst.quantity * asian_option_price(&params)?;
        let (moments, _) = pricer.price_asian_pair(
            &process,
            bs.spot,
            grid.time_grid,
            &payoff,
            inst.currency,
            bs.df,
        )?;
        let n = moments.get_count();
        let missing = || {
            finstack_quant_core::Error::Validation(
                "Asian control variate requires at least two paired observations".into(),
            )
        };
        let mean_x = moments.get_mean_x()?.ok_or_else(missing)?;
        let mean_y = moments.get_mean_y()?.ok_or_else(missing)?;
        let var_x = moments.get_variance_x()?.ok_or_else(missing)?;
        let var_y = moments.get_variance_y()?.ok_or_else(missing)?;
        let cov_xy = moments.get_covariance()?.ok_or_else(missing)?;

        let adj = apply_control_variate(mean_x, var_x, mean_y, var_y, cov_xy, control, n)?;
        Ok(MoneyEstimate::from_estimate(adj, inst.currency)?.mean)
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

        let pv = self.price_internal(asian, market, as_of)?;

        Ok(ValuationResult::stamped(asian.id(), as_of, pv))
    }
}
