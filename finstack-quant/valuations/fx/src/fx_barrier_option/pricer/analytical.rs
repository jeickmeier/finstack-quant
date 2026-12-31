//! Analytical Reiner-Rubinstein pricer for continuously monitored FX barrier options.

use super::{BarrierState, barrier_pricing_context, barrier_state, validate_monitoring_state};
use crate::fx_barrier_option::types::FxBarrierOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{BarrierCash, BarrierParams, barrier_cash, barrier_price};
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// FX Barrier option analytical pricer (continuous monitoring).
pub(crate) struct FxBarrierOptionAnalyticalPricer;

/// Scale the option once by base notional. The rebate is already quote cash.
fn bs_barrier_value(
    fx_barrier: &FxBarrierOption,
    fx_spot: f64,
    r_dom: f64,
    r_for: f64,
    sigma: f64,
    t: f64,
    analytical_barrier_type: BarrierType,
) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
    let params = BarrierParams::new(fx_spot, fx_barrier.barrier, t, r_dom, r_for, sigma)?;
    let price = barrier_price(
        &params,
        fx_barrier.strike,
        analytical_barrier_type,
        fx_barrier.option_type,
    )?;

    let rebate_val = if let Some((rebate, timing)) = fx_barrier.rebate.zip(fx_barrier.rebate_timing)
    {
        barrier_cash(
            &params,
            analytical_barrier_type.direction(),
            BarrierCash::from_rebate(analytical_barrier_type, timing)?,
            rebate.amount(),
        )?
    } else {
        0.0
    };

    finstack_quant_core::money::Money::from_model_value(
        price.mul_add(fx_barrier.notional.amount(), rebate_val),
        fx_barrier.quote_currency,
    )
}

impl Pricer for FxBarrierOptionAnalyticalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::FxBarrierOption,
            ModelKey::FxBarrierBSContinuous,
        )
    }

    #[tracing::instrument(
        name = "fx_barrier_option.analytical.price_dyn",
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
        let fx_barrier =
            expect_inst::<FxBarrierOption>(instrument, InstrumentType::FxBarrierOption)?;

        let context = barrier_pricing_context(fx_barrier, ModelKey::FxBarrierBSContinuous);
        validate_monitoring_state(fx_barrier, as_of)
            .map_err(|error| PricingError::from_core(error, context.clone()))?;

        if matches!(fx_barrier.monitoring, Monitoring::Discrete { .. }) {
            return Err(PricingError::invalid_input_with_context(
                "Discrete FX barrier monitoring requires the Monte Carlo pricer; the analytical \
                 Reiner-Rubinstein pricer assumes continuous monitoring.",
                context,
            ));
        }

        if fx_barrier
            .monitoring_start_date
            .is_some_and(|start| start > as_of)
        {
            return Err(PricingError::invalid_input_with_context(
                "Future FX barrier monitoring requires the Monte Carlo pricer; the analytical \
                 Reiner-Rubinstein pricer requires monitoring_start_date on or before as_of.",
                context,
            ));
        }

        let pv = barrier_state(fx_barrier, market, as_of)
            .and_then(|state| match state {
                BarrierState::Fixed(amount) => Ok(amount),
                BarrierState::Live(inputs) => bs_barrier_value(
                    fx_barrier,
                    inputs.spot,
                    inputs.r_domestic,
                    inputs.r_foreign,
                    inputs.sigma,
                    inputs.t,
                    fx_barrier.barrier_type,
                ),
            })
            .map_err(|error| PricingError::from_core(error, context))?;
        let mut result = ValuationResult::stamped(fx_barrier.id(), as_of, pv);
        if let Some(details) = fx_barrier.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        Ok(result)
    }
}
