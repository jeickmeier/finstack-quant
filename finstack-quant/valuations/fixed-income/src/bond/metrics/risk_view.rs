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
//! - **Credit** (`hazard_rate` or `rates_credit`, callable or not) → a clone on
//!   the default model at the spread that reproduces the quote, original market.
//!   CS01 bumps the hazard curve and DV01 the discount curve while that spread is
//!   held. An OAS already contains the default risk that CS01 moves, so it cannot
//!   be held here, and a bond quoted by its OAS is converted too.
//! - **Embedded options** (call, put, or return floor) on `tree` → OAS-pinned
//!   clone, base market.
//! - **Plain rate** → periodic `quoted_z_spread` clone, base market (the convention
//!   used by `ZSpread`/`price_from_z_spread`; a continuous curve shift is deliberately
//!   NOT used — wrong compounding basis).

use crate::bond::Bond;
use crate::bond::pricing::hazard::PreparedHazardBond;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricingDispatch};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) fn uses_standard_hazard_fast_path(context: &MetricContext, bond: &Bond) -> bool {
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    if super::active_model(context, bond) != ModelKey::HazardRate
        || bond
            .scenario_pricing_overrides
            .scenario_spread_shock_bp
            .is_some()
        || bond.has_exercise_rights()
        || quotes.has_price_driver()
    {
        return false;
    }
    match context.clone_pricer_dispatch() {
        PricingDispatch::FamilyDefault => true,
        PricingDispatch::RegistryDefault { registry }
        | PricingDispatch::Registered { registry, .. } => {
            registry.has_canonical_kernel(InstrumentType::Bond, ModelKey::HazardRate)
        }
    }
}

pub(super) fn active_model_consumes_credit(context: &MetricContext, bond: &Bond) -> bool {
    matches!(
        super::active_model(context, bond),
        ModelKey::HazardRate | ModelKey::RatesCredit
    )
}

pub(crate) fn plain_rate_quote_requires_z_spread(_context: &MetricContext, _bond: &Bond) -> bool {
    // VALUATIONS-BONDS-15 §2: all non-credit quoted bonds (including plain
    // discounting bonds) anchor curve risk on valuation-origin model OAS
    // solved on `J(s) - F*Q = 0`, rather than settlement Z-spread.
    false
}

/// The selected model, settlement and source market belong to the original
/// context. Scoped reprices use this view without changing those inputs.
struct PinnedBond {
    bond: Arc<Bond>,
    prepared_hazard: Option<Arc<PreparedHazardBond>>,
}

/// An OAS requested after a rate shock is the same calibrated pin. Models that
/// read a hazard curve pin another spread, and then this is `None`.
///
/// # Arguments
///
/// * `context` - Restored original bond and market after a scoped risk calculation.
pub(super) fn cached_oas(context: &MetricContext) -> Option<f64> {
    context
        .ext::<PinnedBond>()?
        .bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas
}

/// Resolve the spread only after the metric has checked its market prerequisites.
///
/// # Arguments
///
/// * `context` - Request supplying the original bond, model and market at the valuation date.
#[cfg(test)]
pub(super) fn bond_risk_view(
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<Arc<Bond>>> {
    Ok(resolve_pinned_bond(context)?.map(|pinned| pinned.bond))
}

fn resolve_pinned_bond(context: &MetricContext) -> finstack_quant_core::Result<Option<PinnedBond>> {
    if let Some(view) = context.ext::<PinnedBond>() {
        return Ok(Some(PinnedBond {
            bond: Arc::clone(&view.bond),
            prepared_hazard: view.prepared_hazard.as_ref().map(Arc::clone),
        }));
    }
    let bond: &Bond = context.instrument_as()?;
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    if !quotes.has_price_driver() {
        return Ok(None);
    }
    let pinned = if active_model_consumes_credit(context, bond) {
        let spread = super::price_yield_spread::oas::curve_fit_spread(bond, context)?;
        super::curve_fit_pinned(bond.clone(), spread)
    } else {
        // Anchor all non-credit quoted bonds (callable/putable AND plain) on
        // valuation-origin model OAS `J(s) - F*Q = 0` (VALUATIONS-BONDS-15 §2).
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
    };
    let prepared_hazard = if uses_standard_hazard_fast_path(context, &pinned) {
        Some(Arc::new(PreparedHazardBond::prepare(
            &pinned,
            context.curves.as_ref(),
            context.as_of,
        )?))
    } else {
        None
    };
    Ok(Some(PinnedBond {
        bond: Arc::new(pinned),
        prepared_hazard,
    }))
}

/// A shared calculator run on the quote-reproducing view of a bond.
///
/// Carry and breakeven reprice the bond at a later date or on a shifted curve.
/// A quoted price would pin both reprices, so they use the same view as DV01
/// and CS01: the spread the quote implies is held and the price moves.
pub(crate) struct InBondRiskView<C>(pub(crate) C);

impl<C: MetricCalculator> MetricCalculator for InBondRiskView<C> {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_bond_risk_view(context, |ctx| self.0.calculate(ctx))
    }

    fn dependencies(&self) -> &[MetricId] {
        self.0.dependencies()
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        let inner = self.0.dynamic_dependencies(context);
        let needs_z_spread = context
            .instrument_as::<Bond>()
            .is_ok_and(|bond| plain_rate_quote_requires_z_spread(context, bond));
        if !needs_z_spread || inner.contains(&MetricId::ZSpread) {
            return inner;
        }
        let mut dependencies = inner.into_owned();
        dependencies.push(MetricId::ZSpread);
        Cow::Owned(dependencies)
    }
}

/// Run rate or quote-space spread risk against the quote-reproducing view.
///
/// Quoted credit bonds retain the source hazard calibration recipe and hold the
/// spread that reproduces the quote. The original context is restored on all
/// paths.
pub(crate) fn with_bond_risk_view<R>(
    context: &mut MetricContext,
    f: impl FnOnce(&mut MetricContext) -> finstack_quant_core::Result<R>,
) -> finstack_quant_core::Result<R> {
    match resolve_pinned_bond(context)? {
        None => f(context),
        Some(pinned) => {
            let result = context.with_instrument(Arc::<Bond>::clone(&pinned.bond), |ctx| {
                if let Some(prepared) = &pinned.prepared_hazard {
                    ctx.set_ext(Arc::clone(prepared));
                }
                f(ctx)
            });
            // with_instrument drops all view-specific caches. This pin belongs
            // to the original bond, which has now been restored.
            context.set_ext(pinned);
            result
        }
    }
}
