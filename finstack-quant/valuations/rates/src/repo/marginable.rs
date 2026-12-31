//! `Marginable` implementation for [`Repo`].

use super::Repo;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;

impl Marginable for Repo {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        // Repos carry no OTC CSA terms.
        None
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        // No synthetic bilateral netting set without an actual agreement (Rec 15 Cl. 8).
        None
    }

    fn simm_sensitivities(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> Result<SimmSensitivities> {
        Err(finstack_quant_core::Error::Validation(format!(
            "SIMM sensitivities are unavailable for Repo '{}': repo margin requires an \
             authorized agreement and repriced sensitivities, not a 3M/6M duration proxy",
            self.id
        )))
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.pv(market, as_of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repo_marginable() {
        let repo = Repo::example().expect("example");
        assert!(repo.margin_spec().is_none());
        assert!(repo.netting_set_id().is_none());
    }
}
