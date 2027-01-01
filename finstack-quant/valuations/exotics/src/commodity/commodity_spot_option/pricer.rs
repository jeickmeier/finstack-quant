//! Commodity option pricer engine.
//!
//! Provides deterministic PV for `CommoditySpotOption` using Black-76 for
//! European exercise, binomial tree for American exercise, and Monte Carlo
//! with Schwartz-Smith two-factor dynamics.

use crate::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Commodity option pricer using Monte Carlo with Schwartz-Smith dynamics.
///
/// Volatility comes from the registered Schwartz-Smith parameters and the
/// simulated forward is pinned to the market price curve, so the option's
/// volatility surface is not read and, with the curve held fixed, neither is
/// the spot level.
///
/// This pricer is registered under `ModelKey::MonteCarloSchwartzSmith` and
/// reports the estimator standard error, path counts, seed and time grid in
/// `ValuationDetails::MonteCarlo`. The position estimate's standard error,
/// 95% bounds and path counts are also published as the `mc_*` measures
/// (`mc_stderr`, `mc_ci_95_low`, ...) every Monte Carlo pricer reports. Parameters come from registration, with
/// the instrument path-count override taking precedence.
pub struct CommoditySpotOptionMcPricer {
    mc_params: super::types::CommodityMcParams,
}

impl CommoditySpotOptionMcPricer {
    /// Create a new Schwartz-Smith MC pricer.
    ///
    /// # Arguments
    /// * `mc_params` - Risk-neutral model parameters, path count, grid steps and RNG seed.
    pub fn new(mc_params: super::types::CommodityMcParams) -> Self {
        Self { mc_params }
    }
}

impl Pricer for CommoditySpotOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::CommoditySpotOption,
            ModelKey::MonteCarloSchwartzSmith,
        )
    }

    #[tracing::instrument(
        name = "commodity_spot_option.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(
            inst_id = %instrument.id(),
            as_of = %as_of,
            num_paths = self.mc_params.num_paths,
            num_steps = self.mc_params.num_steps,
        ),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let option =
            expect_inst::<CommoditySpotOption>(instrument, InstrumentType::CommoditySpotOption)?;

        // Instrument-level mc_paths override takes precedence over the pricer
        // registration defaults (consistent with autocallable/asian/lookback/etc.).
        let mut mc_params = self.mc_params.clone();
        if let Some(n) = option.instrument_pricing_overrides.model_config.mc_paths
            && n > 0
        {
            mc_params.num_paths = n;
        }

        let (pv, diagnostics) = option.price_mc(&mc_params, market, as_of)?;

        let mut result = ValuationResult::stamped(option.id(), as_of, pv);
        Ok(match diagnostics {
            Some((details, estimate)) => {
                finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(
                    &mut result,
                    &estimate,
                )?;
                result.with_details(
                    finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(details),
                )
            }
            None => result,
        })
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let option =
            expect_inst::<CommoditySpotOption>(instrument, InstrumentType::CommoditySpotOption)?;
        let mut mc_params = self.mc_params.clone();
        if let Some(n) = option.instrument_pricing_overrides.model_config.mc_paths
            && n > 0
        {
            mc_params.num_paths = n;
        }
        let (pv, _) = option.price_mc(&mc_params, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
    }
}
