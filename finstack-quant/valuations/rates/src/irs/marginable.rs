//! `Marginable` implementation for [`InterestRateSwap`].

use super::InterestRateSwap;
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

impl Marginable for InterestRateSwap {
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

        // Preserve exposure for unpaid delayed cash past accrual end.
        let last_cash_date = self
            .last_payment_date(market, as_of)?
            .unwrap_or(self.float_leg.end.max(self.fixed_leg.end));
        if as_of >= last_cash_date {
            return Ok(sens);
        }

        // Exact ISDA SIMM vertices (2W..30Y), upward +1 bp shock per curve
        // subcurve without STANDARD_BUCKET_LABELS scanning or linear splitting.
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
        Instrument::value(self, market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}
