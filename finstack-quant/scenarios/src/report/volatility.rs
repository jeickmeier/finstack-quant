//! Structural and final-market checks for stored annual-sigma transitions.

use crate::adapters::vol::{expiry_years, sigma_factor};
use crate::{
    ApplicationReport, AppliedShock, AppliedShockTarget, Error, Result, ScenarioMarketTarget,
    ShockMagnitude, ShockUnit,
};
use crate::{OperationSpec, ScenarioSpec};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::{FxHashMap, FxHashSet};

fn inconsistent() -> Error {
    Error::Validation(
        "volatility shock evidence disagrees with the selected grid or native sigma change".into(),
    )
}

fn filter_keys(filter: Option<&[f64]>, positive: bool) -> Result<Option<FxHashSet<u64>>> {
    let Some(values) = filter else {
        return Ok(None);
    };
    let mut keys = FxHashSet::default();
    for &value in values {
        if !value.is_finite() || (positive && value <= 0.0) || !keys.insert(value.to_bits()) {
            return Err(inconsistent());
        }
    }
    Ok(Some(keys))
}

impl AppliedShock {
    /// Check the selector, quote units, grid order and native arithmetic without a market.
    pub(crate) fn validate_vol_shock(&self) -> Result<()> {
        let target = match &self.applies_to {
            AppliedShockTarget::Market {
                target: ScenarioMarketTarget::VolSurface { vol_surface_id },
            } => Some(vol_surface_id),
            _ => None,
        };
        let ShockMagnitude::VolBucket {
            expiries_years,
            secondary,
            axis,
            quote_type,
            flat,
            cells,
            factor,
            value,
            unit,
        } = &self.shock
        else {
            return if target.is_some() {
                Err(inconsistent())
            } else {
                Ok(())
            };
        };
        let id = target.ok_or_else(inconsistent)?;
        if self.level_change.is_some()
            || id.as_str().trim().is_empty()
            || *unit != ShockUnit::Percent
            || factor.to_bits() != sigma_factor(id, *value)?.to_bits()
            || secondary.as_ref().is_some_and(|s| s.axis != *axis)
            || (*flat
                && (expiries_years.is_some()
                    || secondary.is_some()
                    || *quote_type == VolQuoteType::ShiftedBlackLognormal
                    || !matches!(cells.as_slice(), [c] if c.expiry_years.to_bits() == 1.0_f64.to_bits() && c.secondary_value.to_bits() == 1.0_f64.to_bits())))
        {
            return Err(inconsistent());
        }
        let positive =
            *axis == VolSurfaceAxis::Tenor || *quote_type == VolQuoteType::BlackLognormal;
        let rows = filter_keys(expiries_years.as_deref(), true)?;
        let columns = filter_keys(secondary.as_ref().map(|s| s.values.as_slice()), positive)?;
        let empty = rows.as_ref().is_some_and(FxHashSet::is_empty)
            || columns.as_ref().is_some_and(FxHashSet::is_empty);
        if empty != cells.is_empty() {
            return Err(inconsistent());
        }
        if empty {
            return Ok(());
        }
        let mut seen_rows = FxHashSet::default();
        let mut seen_columns = FxHashSet::default();
        for cell in cells {
            let row = cell.expiry_years.to_bits();
            let column = cell.secondary_value.to_bits();
            if !cell.expiry_years.is_finite()
                || cell.expiry_years <= 0.0
                || !cell.secondary_value.is_finite()
                || (positive && cell.secondary_value <= 0.0)
                || rows.as_ref().is_some_and(|set| !set.contains(&row))
                || columns.as_ref().is_some_and(|set| !set.contains(&column))
                || !cell.before.is_finite()
                || cell.before < 0.0
                || !cell.after.is_finite()
                || cell.after.to_bits() != (cell.before * factor).to_bits()
                || (cell.before > 0.0 && *factor > 0.0 && cell.after == 0.0)
            {
                return Err(inconsistent());
            }
            seen_rows.insert(row);
            seen_columns.insert(column);
        }
        if cells.windows(2).any(|w| {
            (w[0].expiry_years, w[0].secondary_value) >= (w[1].expiry_years, w[1].secondary_value)
        }) || rows.is_some_and(|set| set != seen_rows)
            || columns.is_some_and(|set| set != seen_columns)
            || seen_rows.len().checked_mul(seen_columns.len()) != Some(cells.len())
        {
            return Err(inconsistent());
        }
        Ok(())
    }
}

impl ApplicationReport {
    /// Each grid keeps its native units and emits one delivery per action.
    pub(super) fn validate_vol_evidence(&self) -> Result<()> {
        let mut grids = FxHashMap::default();
        for action in &self.actions {
            let shocks = &self.applied_shocks[action.shock_start..][..action.shock_count];
            for shock in shocks {
                let ShockMagnitude::VolBucket {
                    axis,
                    quote_type,
                    flat,
                    ..
                } = &shock.shock
                else {
                    continue;
                };
                let AppliedShockTarget::Market {
                    target: ScenarioMarketTarget::VolSurface { vol_surface_id },
                } = &shock.applies_to
                else {
                    return Err(inconsistent());
                };
                let metadata = (axis, quote_type, flat);
                if shocks.len() != 1
                    || action.curve.is_some()
                    || grids
                        .insert(vol_surface_id, metadata)
                        .is_some_and(|prior| prior != metadata)
                {
                    return Err(inconsistent());
                }
            }
        }
        Ok(())
    }

    /// Check the complete Cartesian selection and link consecutive cell changes to the final grid.
    pub(crate) fn validate_vol_shocks(
        &self,
        market: &MarketContext,
        spec: &ScenarioSpec,
        as_of: Date,
    ) -> Result<()> {
        let mut expected = FxHashMap::default();
        let mut retained =
            self.hierarchy_selections.iter().rev().filter(|row| {
                row.retained && matches!(row.target, MarketDataTarget::VolSurface(_))
            });
        for action in self.actions.iter().rev() {
            // ApplicationReport::validate checks the action ranges before restoring the market.
            let (id, pct, labels, filter) = match &spec.operations[action.operation_index] {
                OperationSpec::VolSurfaceParallelPct {
                    vol_surface_id,
                    pct,
                } => (vol_surface_id, pct, None, None),
                OperationSpec::VolSurfaceBucketPct {
                    vol_surface_id,
                    pct,
                    expiries,
                    secondary,
                } => (vol_surface_id, pct, expiries.as_deref(), secondary.as_ref()),
                OperationSpec::HierarchyVolSurfaceParallelPct { pct, .. } => {
                    let Some(row) = retained.next() else {
                        return Err(inconsistent());
                    };
                    let MarketDataTarget::VolSurface(id) = &row.target else {
                        return Err(inconsistent());
                    };
                    if action.operation_index != row.operation_index {
                        return Err(inconsistent());
                    }
                    (id, pct, None, None)
                }
                _ => {
                    if self.applied_shocks[action.shock_start..][..action.shock_count]
                        .iter()
                        .any(|s| matches!(s.shock, ShockMagnitude::VolBucket { .. }))
                    {
                        return Err(inconsistent());
                    }
                    continue;
                }
            };
            if action.shock_count != 1 || action.curve.is_some() {
                return Err(inconsistent());
            }
            let entry = &self.applied_shocks[action.shock_start];
            let ShockMagnitude::VolBucket {
                expiries_years,
                secondary,
                axis,
                quote_type,
                flat,
                cells,
                value,
                ..
            } = &entry.shock
            else {
                return Err(inconsistent());
            };
            let AppliedShockTarget::Market {
                target: ScenarioMarketTarget::VolSurface { vol_surface_id },
            } = &entry.applies_to
            else {
                return Err(inconsistent());
            };
            let source = market.get_surface(vol_surface_id.as_str())?;
            let resolved = labels
                .map(|labels| {
                    labels
                        .iter()
                        .map(|label| expiry_years(&source, label, as_of))
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?;
            if id != vol_surface_id
                || pct.to_bits() != value.to_bits()
                || resolved != *expiries_years
                || filter != secondary.as_ref()
            {
                return Err(inconsistent());
            }
            let rows = expiries_years.as_deref().unwrap_or(source.expiries());
            let columns = secondary
                .as_ref()
                .map_or_else(|| source.secondary_values(), |s| s.values.as_slice());
            let locate = |axis: &[f64], x: f64| axis.binary_search_by(|v| v.total_cmp(&x));
            if (*axis, *quote_type, *flat)
                != (
                    source.secondary_axis(),
                    source.quote_type(),
                    source.is_flat(),
                )
                || rows.len().checked_mul(columns.len()) != Some(cells.len())
                || (expiries_years.is_some()
                    && rows.iter().any(|&x| locate(source.expiries(), x).is_err()))
                || (secondary.is_some()
                    && columns
                        .iter()
                        .any(|&x| locate(source.secondary_values(), x).is_err()))
            {
                return Err(inconsistent());
            }
            for cell in cells {
                let row =
                    locate(source.expiries(), cell.expiry_years).map_err(|_| inconsistent())?;
                let col = locate(source.secondary_values(), cell.secondary_value)
                    .map_err(|_| inconsistent())?;
                let index = row * source.secondary_values().len() + col;
                let after = expected
                    .insert((vol_surface_id, index), cell.before)
                    .unwrap_or(source.vols()[index]);
                if cell.after.to_bits() != after.to_bits() {
                    return Err(inconsistent());
                }
            }
        }
        if retained.next().is_some() {
            return Err(inconsistent());
        }
        Ok(())
    }
}
