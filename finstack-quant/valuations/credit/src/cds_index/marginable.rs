//! `Marginable` implementation for [`CdsIndex`].

use super::CdsIndex;
use crate::cds::marginable::{CreditSimmTerms, credit_simm_sensitivities};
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

impl Marginable for CdsIndex {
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
        credit_simm_sensitivities(
            self,
            market,
            as_of,
            CreditSimmTerms {
                qualifier: &self.index_name,
                maturity: self.premium_leg.end,
                notional: Money::new(
                    self.notional.amount() * self.index_factor,
                    self.notional.currency(),
                )?,
                side: self.side,
            },
        )
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.value(market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        // Regulatory notional of an index trade is its outstanding notional:
        // the original notional times the index factor after defaults.
        Ok(Some(Money::new(
            self.notional.amount() * self.index_factor,
            self.notional.currency(),
        )?))
    }
}
