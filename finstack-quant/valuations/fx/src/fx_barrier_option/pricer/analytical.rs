//! Analytical Reiner-Rubinstein pricer for continuously monitored FX barrier options.

use super::{
    BarrierState, FxBarrierLiveInputs, barrier_pricing_context, barrier_state,
    validate_monitoring_state,
};
use crate::fx_barrier_option::types::FxBarrierOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::closed_form::{BarrierCash, BarrierParams, barrier_cash, barrier_price};
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring, SettlementType};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// FX Barrier option analytical pricer (continuous monitoring).
pub(crate) struct FxBarrierOptionAnalyticalPricer;

/// Scale the option once by base notional and apply delivery lag and holder position sign.
fn bs_barrier_value_raw(
    fx_barrier: &FxBarrierOption,
    live: FxBarrierLiveInputs,
    analytical_barrier_type: BarrierType,
) -> finstack_quant_core::Result<f64> {
    let inputs = live.option;
    let params = BarrierParams::new(
        inputs.spot,
        fx_barrier.barrier,
        inputs.t,
        inputs.r_domestic,
        inputs.r_foreign,
        inputs.sigma,
    )?;
    let (eff_strike, opt_scale) = match fx_barrier.settlement_type {
        SettlementType::Cash => (fx_barrier.strike, live.d_q_lag),
        SettlementType::Physical => (
            fx_barrier.strike * live.d_q_lag / live.d_b_lag,
            live.d_b_lag,
        ),
    };
    let price = barrier_price(
        &params,
        eff_strike,
        analytical_barrier_type,
        fx_barrier.option_type,
    )?;

    let rebate_val = if let Some((rebate, timing)) = fx_barrier.rebate.zip(fx_barrier.rebate_timing)
    {
        let raw_rebate = barrier_cash(
            &params,
            analytical_barrier_type.direction(),
            BarrierCash::from_rebate(analytical_barrier_type, timing)?,
            rebate.amount(),
        )?;
        match timing {
            PayoutTiming::AtHit => raw_rebate,
            PayoutTiming::AtExpiry => raw_rebate * live.d_q_lag,
        }
    } else {
        0.0
    };

    Ok(fx_barrier.position.sign()
        * (price * opt_scale).mul_add(fx_barrier.notional.amount(), rebate_val))
}

impl FxBarrierOptionAnalyticalPricer {
    fn price_raw_internal(
        fx_barrier: &FxBarrierOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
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

        barrier_state(fx_barrier, market, as_of)
            .and_then(|state| match state {
                BarrierState::Fixed(amount) => Ok(amount.amount()),
                BarrierState::Live(live) => {
                    bs_barrier_value_raw(fx_barrier, live, fx_barrier.barrier_type)
                }
            })
            .map_err(|error| PricingError::from_core(error, context))
    }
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
        let raw = Self::price_raw_internal(fx_barrier, market, as_of)?;
        let pv =
            finstack_quant_core::money::Money::from_model_value(raw, fx_barrier.quote_currency)
                .map_err(|error| PricingError::from_core(error, context))?;
        let mut result = ValuationResult::stamped(fx_barrier.id(), as_of, pv);
        if let Some(details) = fx_barrier.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let fx_barrier =
            expect_inst::<FxBarrierOption>(instrument, InstrumentType::FxBarrierOption)?;
        let raw = Self::price_raw_internal(fx_barrier, market, as_of)?;
        Ok((raw, fx_barrier.quote_currency))
    }
}
