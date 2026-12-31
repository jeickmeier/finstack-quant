//! `Marginable` implementation for [`FiIndexTotalReturnSwap`].

use super::FiIndexTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::margin::netting_set_id_from_spec;
use finstack_quant_valuations_core::margin::split_ir_tenor;

impl Marginable for FiIndexTotalReturnSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().map(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.notional.currency();
        let mut sens = SimmSensitivities::new(currency);
        if as_of >= self.schedule.reset_date_for(self.schedule.end)? {
            return Ok(sens);
        }

        let duration = self.index_duration(market)?;

        let dv01 = self.notional.amount().abs() * duration * ONE_BASIS_POINT;

        let signed_dv01 = match self.side {
            PayReceive::Receive => -dv01, // Long bond = short rates
            PayReceive::Pay => dv01,      // Short bond = long rates
        };

        // Split the duration-tenor DV01 between its bracketing SIMM vertices.
        for (vertex, weight) in split_ir_tenor(duration)? {
            if weight > 0.0 {
                sens.add_ir_delta(currency, vertex, weight * signed_dv01);
            }
        }

        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.value(market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}
