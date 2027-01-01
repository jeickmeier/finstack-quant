//! A caller-implemented trade that only hands fixed inputs to portfolio code.
//!
//! `Instrument` and `Marginable` are public traits, and no shipped instrument
//! supplies an approved CCP exposure base (`Marginable::im_exposure_base`). A
//! desk that holds such a statement presents it through its own
//! implementation, and that is the only way the cleared branch of
//! `portfolio_margin` is reached end to end. The stated base doubles as the
//! trade's regulatory notional (`Marginable::regulatory_notional`) for the
//! schedule branch.
//! A custom `Marginable` is also convenient to test two distinct netting sets
//! under one shared CSA (`portfolio/src/margin/tests/aggregator.rs`).
//!
//! Every method returns a stored field. Nothing here prices, bumps, nets or
//! scales: the margin calculators and the aggregation under test do all of it.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::{NettingSetId, OtcMarginSpec, SimmSensitivities};
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;

/// Stated trade inputs: a mark, one USD-style 5Y rate delta, an optional
/// exposure base and the agreement the trade sits under.
#[derive(Clone)]
pub struct FixedTrade {
    /// Instrument identifier.
    pub id: String,
    /// Netting set the trade reports.
    pub netting_set: NettingSetId,
    /// Stated SIMM interest-rate delta at the 5Y vertex, in `mtm`'s currency
    /// per basis point.
    pub ir_delta_5y: f64,
    /// Stated mark-to-market, used for value and variation margin.
    pub mtm: Money,
    /// Margin agreement, when the trade carries one.
    pub margin_spec: Option<OtcMarginSpec>,
    /// Stated CCP or schedule exposure base.
    pub exposure_base: Option<Money>,
    /// Contractual expiry reported to the schedule grid.
    pub expiry: Date,
    /// Instrument attributes.
    pub attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    FixedTrade,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for FixedTrade {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Irs
    }

    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        finstack_quant_valuations::pricer::ModelKey::Discounting
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        Ok(MarketDependencies::new())
    }

    fn as_marginable(&self) -> Option<&dyn Marginable> {
        Some(self)
    }
}

impl Marginable for FixedTrade {
    fn id(&self) -> &str {
        &self.id
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        Some(self.netting_set.clone())
    }

    fn simm_sensitivities(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<SimmSensitivities> {
        let mut sensitivities = SimmSensitivities::new(self.mtm.currency());
        sensitivities.add_ir_delta(self.mtm.currency(), "5Y", self.ir_delta_5y);
        Ok(sensitivities)
    }

    fn mtm_for_vm(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }

    fn im_exposure_base(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Money>> {
        Ok(self.exposure_base)
    }

    fn regulatory_notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(self.exposure_base)
    }
}
