//! Native detachment selection and delivered correlation evidence.

use crate::error::{Error, Result};
use crate::report::changes::{DetachmentChange, ShockMagnitude, ShockUnit};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{CurveId, TrancheStrike};

/// Resolve the qualified credit pool and apply one complete native bump.
/// Read the result back through the rebound context, including on zero actions.
pub(crate) fn apply_base_corr(
    market: &mut MarketContext,
    as_of: Date,
    surface_id: &CurveId,
    detachment_bp: Option<&[i32]>,
    points: f64,
) -> Result<ShockMagnitude> {
    let before = market.get_base_correlation(surface_id)?;
    let (index_id, bindings) = market.get_tranche_correlation_scope(surface_id, as_of)?;
    let detachments = detachment_bp
        .map(|values| {
            values
                .iter()
                .map(|&bp| TrancheStrike::from_bp(bp).map(TrancheStrike::as_percent))
                .collect::<finstack_quant_core::Result<Vec<_>>>()
        })
        .transpose()?;
    let exposure_fingerprint = market
        .get_credit_index(&index_id)?
        .get_exposure_fingerprint(index_id.as_str())?;
    let selected = before.get_detachment_indices(detachments.as_deref())?;
    let candidate = market.bump([MarketBump::BaseCorrBucketPts {
        surface_id: surface_id.clone(),
        detachments,
        points,
    }])?;
    let after = candidate.get_base_correlation(surface_id)?;
    let levels = selected
        .into_iter()
        .map(|index| DetachmentChange {
            detachment_pct: before.detachment_points()[index],
            before: before.correlations()[index],
            after: after.correlations()[index],
        })
        .collect();
    if before.correlations() != after.correlations() {
        *market = candidate;
    }
    Ok(ShockMagnitude::BaseCorrelation {
        index_id,
        exposure_fingerprint,
        fit_fingerprint: before.get_fit_fingerprint().map(str::to_owned),
        bindings,
        detachments_bp: detachment_bp.map(<[i32]>::to_vec),
        value: points,
        unit: ShockUnit::Absolute,
        levels,
    })
}

/// Walk the last reported levels back to the first action. Every selected
/// knot must join the later action, or the restored market at that knot.
pub(crate) fn verify_delivery(
    market: &MarketContext,
    as_of: Date,
    report: &crate::ApplicationReport,
) -> Result<()> {
    let mut previous = std::collections::HashMap::new();
    for shock in report.applied_shocks.iter().rev() {
        let ShockMagnitude::BaseCorrelation {
            index_id,
            exposure_fingerprint,
            fit_fingerprint,
            bindings,
            detachments_bp,
            levels,
            ..
        } = &shock.shock
        else {
            continue;
        };
        let invalid = || {
            Error::Replay("Base correlation disagrees with the bound index or native curve".into())
        };
        let crate::AppliedShockTarget::Market {
            target: crate::ScenarioMarketTarget::BaseCorrelation { surface_id },
        } = &shock.applies_to
        else {
            return Err(invalid());
        };
        let (id, scope) = market.get_tranche_correlation_scope(surface_id, as_of)?;
        let curve = market.get_base_correlation(surface_id)?;
        if &id != index_id
            || &scope != bindings
            || curve.get_fit_fingerprint() != fit_fingerprint.as_deref()
            || market
                .get_credit_index(&id)?
                .get_exposure_fingerprint(id.as_str())?
                != *exposure_fingerprint
            || (detachments_bp.is_none()
                && !levels
                    .iter()
                    .map(|level| level.detachment_pct)
                    .eq(curve.detachment_points().iter().copied()))
        {
            return Err(invalid());
        }
        let selected = levels
            .iter()
            .map(|level| level.detachment_pct)
            .collect::<Vec<_>>();
        for (level, index) in levels
            .iter()
            .zip(curve.get_detachment_indices(Some(&selected))?)
        {
            let expected = previous
                .insert((surface_id, index), level.before)
                .unwrap_or(curve.correlations()[index]);
            if expected.to_bits() != level.after.to_bits() {
                return Err(invalid());
            }
        }
    }
    Ok(())
}
