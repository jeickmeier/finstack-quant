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
use finstack_quant_valuations_core::margin::simm_ir_subcurve_deltas;

impl Marginable for Repo {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        // Repos carry no OTC CSA terms.
        None
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        // Record 18 §7: trade IDs and synthetic labels ("REPO_NETTING") cannot
        // establish netting scope without an explicit agreement.
        None
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.cash_amount.currency();
        let mut sens = SimmSensitivities::new(currency);
        let (_, adj_maturity) = self.adjusted_dates()?;
        if as_of >= adj_maturity {
            return Ok(sens);
        }

        // Exact ISDA SIMM IR vertex upward +1 bp repricing on the repo's
        // discount curve (replaces the scalar duration proxy).
        let curves = [self.discount_curve_id.clone()];
        for (curve_id, vertex, dv01) in simm_ir_subcurve_deltas(self, market, as_of, &curves)? {
            sens.add_ir_subcurve_delta(currency, curve_id.as_str(), vertex, dv01);
        }

        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.pv(market, as_of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repo_marginable_has_no_synthetic_netting_set() {
        let repo = Repo::example().expect("example");
        assert!(repo.margin_spec().is_none());
        assert!(
            repo.netting_set_id().is_none(),
            "repo without an explicit netting agreement must not fabricate REPO_NETTING"
        );
    }
}
