//! Fixed trade inputs for margin calculator unit tests.

use crate::Marginable;
use crate::types::{NettingSetId, OtcMarginSpec, SimmSensitivities};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

// The margin crate cannot depend on valuations. For calculator unit
// tests, expose only fixed trade inputs through the public trait.
// Portfolio tests exercise the actual IRS and repo implementations.
pub(super) struct TradeInputs {
    pub id: &'static str,
    pub mtm: Money,
    pub exposure: Option<Money>,
    pub sensitivities: SimmSensitivities,
}

impl Marginable for TradeInputs {
    fn id(&self) -> &str {
        self.id
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        None
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        None
    }

    fn simm_sensitivities(&self, _: &MarketContext, _: Date) -> Result<SimmSensitivities> {
        Ok(self.sensitivities.clone())
    }

    fn mtm_for_vm(&self, _: &MarketContext, _: Date) -> Result<Money> {
        Ok(self.mtm)
    }

    fn im_exposure_base(&self, _: &MarketContext, _: Date) -> Result<Option<Money>> {
        Ok(self.exposure)
    }

    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(self.exposure)
    }
}
