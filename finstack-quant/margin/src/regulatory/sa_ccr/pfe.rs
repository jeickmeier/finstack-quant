//! PFE (Potential Future Exposure) computation for SA-CCR.
//!
//! PFE = multiplier * AddOn_aggregate

use super::add_on::asset_class_add_on;
use super::types::{SaCcrAssetClass, SaCcrNettingSetConfig, SaCcrTrade};
use crate::aggregation::{canonical_scaled_sum, min_or_nan};
use finstack_quant_core::math::summation::scaled_sum;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

/// PFE multiplier floor per BCBS 279 paragraph 149.
const MULTIPLIER_FLOOR: f64 = 0.05;

/// Compute PFE components: (multiplier, add_on_aggregate, add_on_by_class).
///
/// `multiplier = min(1, floor + (1 - floor) * exp(V_minus_C / (2 * (1-floor) * AddOn)))`
/// `PFE = multiplier * AddOn_aggregate`
///
/// The per-asset-class add-ons compute their own per-trade maturity
/// factors from `config` (see [`super::add_on::asset_class_add_on`]), so
/// this function no longer collapses MF to a netting-set-level scalar.
///
/// # Arguments
///
/// * `config` - Netting-set collateral and margin-agreement terms.
/// * `trades` - Derivative trades in the netting set.
///
/// # Returns
///
/// Tuple of `(multiplier, add_on_aggregate, add_on_by_asset_class)`.
///
/// # Errors
///
/// Returns [`Error::Validation`] if any asset-class add-on is non-finite or
/// negative, or if the aggregate add-on or `V - C` overflows to a non-finite
/// value.
///
/// # References
///
/// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
pub(super) fn pfe(
    config: &SaCcrNettingSetConfig,
    trades: &[SaCcrTrade],
) -> Result<(f64, f64, BTreeMap<SaCcrAssetClass, f64>)> {
    // Compute add-on per asset class.
    let mut add_on_by_class = BTreeMap::new();
    let mut add_on_terms = Vec::new();
    for &ac in SaCcrAssetClass::ALL {
        let ao = asset_class_add_on(ac, trades, config);
        if !ao.is_finite() || ao < 0.0 {
            return Err(Error::Validation(format!(
                "SA-CCR add-on for {ac:?} produced invalid value {ao}"
            )));
        }
        if ao > 0.0 {
            add_on_by_class.insert(ac, ao);
            add_on_terms.push(ao);
        }
    }
    let add_on_aggregate = scaled_sum(&add_on_terms).map_err(|_| {
        Error::Validation("SA-CCR aggregate add-on overflowed to non-finite value".into())
    })?;

    // Compute multiplier. Basel 279 para 149: the multiplier input is
    // V - C where C is *total* net collateral, i.e. VM + NICA.
    let mut v_minus_c_terms = Vec::with_capacity(trades.len() + 2);
    v_minus_c_terms.extend(trades.iter().map(|t| t.mtm));
    v_minus_c_terms.push(-config.collateral);
    v_minus_c_terms.push(-config.nica);
    let v_minus_c = canonical_scaled_sum(&mut v_minus_c_terms).map_err(|_| {
        Error::Validation("SA-CCR net exposure (V - C) overflowed to non-finite value".into())
    })?;
    let mult = multiplier(v_minus_c, add_on_aggregate);

    Ok((mult, add_on_aggregate, add_on_by_class))
}

/// PFE multiplier per BCBS 279 paragraph 149.
///
/// Recognizes excess collateral by scaling AddOn below 1.0
/// when the netting set is over-collateralized (V - C < 0).
/// Floor of 5% prevents the multiplier from reaching zero.
///
/// # Arguments
///
/// * `v_minus_c` - Net current exposure after collateral.
/// * `add_on` - Aggregate add-on before multiplier.
///
/// # Returns
///
/// PFE multiplier in `[0.05, 1.0]`, or `f64::NAN` if either input is non-finite.
///
/// # References
///
/// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
pub(super) fn multiplier(v_minus_c: f64, add_on: f64) -> f64 {
    if !v_minus_c.is_finite() || !add_on.is_finite() {
        return f64::NAN;
    }
    if add_on <= 0.0 {
        return MULTIPLIER_FLOOR;
    }
    if v_minus_c >= 0.0 {
        return 1.0;
    }
    let ratio = (v_minus_c / add_on) / (2.0 * (1.0 - MULTIPLIER_FLOOR));
    min_or_nan(
        1.0,
        MULTIPLIER_FLOOR + (1.0 - MULTIPLIER_FLOOR) * ratio.exp(),
    )
}
