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
/// Volatility comes from explicit calibrated Schwartz-Smith parameters and
/// one exact joint Gaussian terminal transition pinned in log space to the
/// fixing-basis market forward, so the option's volatility surface is not read.
///
/// This pricer is registered under `ModelKey::MonteCarloSchwartzSmith` and
/// reports the estimator standard error, path counts, seed and single-step
/// time grid in `ValuationDetails::MonteCarlo` and `mc_*` measures. Explicit
/// parameters come from `CommoditySpotOption::mc_params` or pricer
/// registration; uncalibrated default parameters are never fabricated.
pub struct CommoditySpotOptionMcPricer {
    mc_params: Option<super::types::CommodityMcParams>,
}

impl CommoditySpotOptionMcPricer {
    /// Create a new Schwartz-Smith MC pricer with explicit registered parameters.
    ///
    /// # Arguments
    /// * `mc_params` - Explicit risk-neutral model parameters, initial short
    ///   deviation, path count, and Philox RNG seed.
    pub fn new(mc_params: super::types::CommodityMcParams) -> Self {
        Self {
            mc_params: Some(mc_params),
        }
    }

    /// Create a pricer that requires explicit `mc_params` on each instrument.
    pub fn instrument_configured() -> Self {
        Self { mc_params: None }
    }

    fn resolve_mc_params(
        &self,
        option: &CommoditySpotOption,
    ) -> std::result::Result<super::types::CommodityMcParams, PricingError> {
        let mut mc_params = option
            .mc_params
            .clone()
            .or_else(|| self.mc_params.clone())
            .ok_or_else(|| {
                PricingError::from(finstack_quant_core::Error::Validation(format!(
                    "CommoditySpotOption '{}' Monte Carlo Schwartz-Smith requires explicit calibrated mc_params (parameters, initial_short_deviation, num_paths, seed); uncalibrated defaults are not permitted",
                    option.id
                )))
            })?;
        if let Some(n) = option.instrument_pricing_overrides.model_config.mc_paths
            && n > 0
        {
            mc_params.num_paths = n;
        }
        Ok(mc_params)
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
        let mc_params = self.resolve_mc_params(option)?;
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
        let mc_params = self.resolve_mc_params(option)?;
        let (pv, _) = option.price_mc(&mc_params, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
    }
}
