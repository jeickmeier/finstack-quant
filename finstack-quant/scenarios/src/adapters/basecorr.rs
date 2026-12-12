//! Convert scenario detachment coordinates to the core curve's percentage units.

use crate::engine::ScenarioEffect;
use crate::error::Result;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::types::{CurveId, TrancheStrike};

/// Construct a decimal correlation shock for core to validate and apply atomically.
pub(crate) fn base_corr_effects(
    surface_id: &CurveId,
    detachment_bp: Option<&[i32]>,
    points: f64,
) -> Result<Vec<ScenarioEffect>> {
    let detachments = detachment_bp
        .map(|values| {
            values
                .iter()
                .map(|&bp| TrancheStrike::from_bp(bp).map(TrancheStrike::as_percent))
                .collect::<finstack_quant_core::Result<Vec<_>>>()
        })
        .transpose()?;
    Ok(vec![ScenarioEffect::MarketBump(
        MarketBump::BaseCorrBucketPts {
            surface_id: surface_id.clone(),
            detachments,
            points,
        },
    )])
}
