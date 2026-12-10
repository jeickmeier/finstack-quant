//! Quote-reproducing risk view for bond bump-based sensitivities.
//!
//! When a bond carries a price-driving quote override, `Bond::base_value`
//! short-circuits to the constant quoted price, so any metric that bumps a curve
//! and reprices sees no change (DV01/CS01 collapse to zero). This module builds a
//! single calibrated *risk view* — a clone whose price is pinned by a calibrated
//! spread, so the bump moves the PV. The request caches the calibrated bond
//! without publishing an unrequested spread or pricing an unused base leg.
//!
//! Routing:
//! - **Embedded options** (call, put, or return floor) → OAS-pinned clone, base
//!   market. Every reprice preserves the caller-selected model; under
//!   `rates_credit`, CS01 bumps the hazard curve and DV01 bumps the discount
//!   curve while holding the calibrated OAS constant.
//! - **Credit** (hazard curve, non-callable) → OAS-pinned clone on the original
//!   market for rate and par-spread risk. This retains the calibrated hazard
//!   recipe and holds the bond-specific quote adjustment constant.
//! - **Plain rate** → periodic `quoted_z_spread` clone, base market (the convention
//!   used by `ZSpread`/`price_from_z_spread`; a continuous curve shift is deliberately
//!   NOT used — wrong compounding basis).

use crate::bond::Bond;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;
use std::sync::Arc;

pub(super) fn active_model_consumes_credit(context: &MetricContext, bond: &Bond) -> bool {
    matches!(
        super::active_model(context, bond),
        ModelKey::HazardRate | ModelKey::RatesCredit
    )
}

pub(super) fn plain_rate_quote_requires_z_spread(context: &MetricContext, bond: &Bond) -> bool {
    bond.instrument_pricing_overrides
        .market_quotes
        .has_price_driver()
        && !bond.uses_oas_risk_view(super::active_model(context, bond))
}

/// The selected model, settlement and source market belong to the original
/// context. Scoped reprices use this view without changing those inputs.
struct PinnedBond(Arc<Bond>);

/// An OAS requested after a rate or credit shock is the same calibrated pin.
///
/// # Arguments
///
/// * `context` - Restored original bond and market after a scoped risk calculation.
pub(super) fn cached_oas(context: &MetricContext) -> Option<f64> {
    context
        .ext::<PinnedBond>()?
        .0
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas
}

/// Resolve the spread only after the metric has checked its market prerequisites.
///
/// # Arguments
///
/// * `context` - Request supplying the original bond, model and market at the valuation date.
pub(super) fn bond_risk_view(
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<Arc<Bond>>> {
    if let Some(view) = context.ext::<PinnedBond>() {
        return Ok(Some(Arc::clone(&view.0)));
    }
    let bond: &Bond = context.instrument_as()?;
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    if !quotes.has_price_driver() {
        return Ok(None);
    }
    let pinned = if bond.uses_oas_risk_view(super::active_model(context, bond)) {
        let oas = match quotes
            .quoted_oas
            .or_else(|| context.computed.get(&MetricId::Oas).copied())
        {
            Some(oas) => oas,
            None => {
                super::price_yield_spread::oas::oas_decimal_from_quote_overrides(bond, context)?
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Internal(
                            "bond risk could not resolve its quoted OAS".into(),
                        )
                    })?
            }
        };
        super::oas_pinned(bond.clone(), oas)
    } else {
        super::z_pinned(bond.clone(), context.computed_metric(&MetricId::ZSpread)?)
    };
    Ok(Some(Arc::new(pinned)))
}

/// Run rate or quote-space spread risk against the quote-reproducing view.
///
/// Quoted credit bonds retain the source hazard calibration recipe and pin the
/// observed bond price with OAS. The original context is restored on all paths.
pub(crate) fn with_bond_risk_view<R>(
    context: &mut MetricContext,
    f: impl FnOnce(&mut MetricContext) -> finstack_quant_core::Result<R>,
) -> finstack_quant_core::Result<R> {
    match bond_risk_view(context)? {
        None => f(context),
        Some(risk_bond) => {
            let result = context.with_instrument(Arc::<Bond>::clone(&risk_bond), f);
            // with_instrument drops all view-specific caches. This pin belongs
            // to the original bond, which has now been restored.
            context.set_ext(PinnedBond(risk_bond));
            result
        }
    }
}
