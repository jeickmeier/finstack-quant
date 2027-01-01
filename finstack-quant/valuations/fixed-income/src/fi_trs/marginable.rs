//! `Marginable` implementation for [`FiIndexTotalReturnSwap`].

use super::FiIndexTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::margin::netting_set_id_from_spec;
use finstack_quant_valuations_core::margin::simm_ir_subcurve_deltas;

impl Marginable for FiIndexTotalReturnSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().and_then(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.notional.currency();
        let mut sens = SimmSensitivities::new(currency);
        // Preserve exposure for unpaid delayed cash past the final reset date.
        if as_of >= self.schedule.payment_date_for(self.schedule.end)? {
            return Ok(sens);
        }

        // Exact ISDA SIMM IR vertex upward +1 bp repricing on active curves
        // (replaces the scalar duration proxy and linear vertex splitting).
        let deps = self.market_dependencies()?;
        let mut rate_curves: Vec<finstack_quant_core::types::CurveId> = deps
            .curves
            .discount_curves
            .iter()
            .chain(deps.curves.forward_curves.iter())
            .cloned()
            .collect();
        rate_curves.sort();
        rate_curves.dedup();

        for (curve_id, vertex, dv01) in simm_ir_subcurve_deltas(self, market, as_of, &rate_curves)?
        {
            sens.add_ir_subcurve_delta(currency, curve_id.as_str(), vertex, dv01);
        }

        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.validate()?;
        let currency = self.notional.currency();
        if as_of >= self.schedule.payment_date_for(self.schedule.end)? {
            return Ok(Money::zero(currency));
        }
        let mark_id = self.vm_mark_id.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "FiIndexTotalReturnSwap '{}': carry-only PV cannot be selected automatically \
                 for variation margin; supply an authorized VM mark via vm_mark_id",
                self.id.as_str()
            ))
        })?;
        let scalar = market.get_price(mark_id).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "FiIndexTotalReturnSwap '{}': authorized VM mark '{mark_id}' is missing from market context",
                self.id.as_str()
            ))
        })?;
        let amount =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                scalar, currency,
            )?;
        if !amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FiIndexTotalReturnSwap '{}': authorized VM mark '{mark_id}' must be finite, got {amount}",
                self.id.as_str()
            )));
        }
        Money::from_model_value(amount, currency)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}
