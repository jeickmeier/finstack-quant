//! Compare the opening and final authorities without erasing intermediate effects.

use crate::{
    ApplicationReport, AppliedShock, AppliedShockTarget, Result, ScenarioChangeManifest,
    ScenarioMarketTarget, ShockMagnitude, StatementReport,
};
use finstack_quant_core::canonical::to_canonical_bytes;
use finstack_quant_core::market_data::context::{CurveState, MarketContext};
use finstack_quant_valuations::instruments::{Instrument, json_loader::instrument_json_of};
use indexmap::IndexMap;

/// Why direct dependency keys alone cannot prove safe position reuse.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RepriceReason {
    /// A new valuation date can alter all product states.
    EffectiveDate,
    /// Native pricing may use the shocked pair through triangulation.
    FxRouting,
    /// Volatility-index dependencies lack an authoritative portfolio key.
    VolatilityIndex,
    /// At least one change could not be classified by source.
    UnknownTarget,
}

impl ScenarioChangeManifest {
    pub(crate) fn reconcile(
        &mut self,
        opening: &MarketContext,
        closing: &MarketContext,
        shocks: &[AppliedShock],
        statements: Option<&StatementReport>,
    ) -> Result<()> {
        use ScenarioMarketTarget as Target;
        let fx_changed = fx_changed(shocks);
        self.refresh_reporting_fx = fx_changed || self.as_of_changed;
        for target in std::mem::take(&mut self.market_targets) {
            let changed = match &target {
                Target::EquityPrice { spot_id } => {
                    opening.get_price(spot_id)? != closing.get_price(spot_id)?
                }
                Target::Curve { curve_id, .. } | Target::VolatilityIndex { curve_id } => {
                    let state = |market: &MarketContext| {
                        let curve = market.curve(curve_id).ok_or_else(|| {
                            crate::Error::MarketDataNotFound {
                                id: curve_id.to_string(),
                            }
                        })?;
                        Ok::<_, crate::Error>(to_canonical_bytes(&curve.to_state())?)
                    };
                    state(opening)? != state(closing)?
                }
                Target::BaseCorrelation { surface_id } => {
                    opening.get_base_correlation(surface_id)?.correlations()
                        != closing.get_base_correlation(surface_id)?.correlations()
                }
                Target::VolSurface { vol_surface_id } => {
                    to_canonical_bytes(opening.get_surface(vol_surface_id)?.as_ref())?
                        != to_canonical_bytes(closing.get_surface(vol_surface_id)?.as_ref())?
                }
                Target::Fx { .. } => fx_changed,
            };
            if changed {
                self.market_targets.push(target);
            }
        }
        self.full_reprice_reason = self.reprice_reason(self.all_dirty, fx_changed);
        self.all_dirty = self.full_reprice_reason.is_some();
        self.statement_nodes = changed_nodes(statements)?;
        Ok(())
    }

    fn reprice_reason(&self, unknown: bool, fx_changed: bool) -> Option<RepriceReason> {
        if self.as_of_changed {
            Some(RepriceReason::EffectiveDate)
        } else if unknown {
            Some(RepriceReason::UnknownTarget)
        } else if fx_changed {
            Some(RepriceReason::FxRouting)
        } else if self
            .market_targets
            .iter()
            .any(|t| matches!(t, ScenarioMarketTarget::VolatilityIndex { .. }))
        {
            Some(RepriceReason::VolatilityIndex)
        } else {
            None
        }
    }

    fn validate_scope(
        &self,
        shocks: &[AppliedShock],
        statements: Option<&StatementReport>,
    ) -> Result<bool> {
        let fx = fx_changed(shocks);
        // An admitted report reconciles every effect to an explicit typed target.
        if self.statement_nodes != changed_nodes(statements)?
            || self.full_reprice_reason != self.reprice_reason(false, fx)
            || self.all_dirty != self.full_reprice_reason.is_some()
            || self.refresh_reporting_fx != (fx || self.as_of_changed)
        {
            return Err(inconsistent());
        }
        Ok(fx)
    }

    pub(crate) fn reconcile_inventory(
        &mut self,
        opening: &[Box<dyn Instrument>],
        closing: &[Box<dyn Instrument>],
    ) -> Result<()> {
        for i in std::mem::take(&mut self.changed_instrument_indices) {
            let (Some(a), Some(b)) = (opening.get(i), closing.get(i)) else {
                return Err(crate::Error::Internal(
                    "invalid inventory occurrence".into(),
                ));
            };
            // An opaque external instrument cannot establish equal definitions.
            if let (Some(left), Some(right)) = (
                instrument_json_of(a.as_ref()),
                instrument_json_of(b.as_ref()),
            ) && to_canonical_bytes(&left)? == to_canonical_bytes(&right)?
            {
                continue;
            }
            self.changed_instrument_indices.push(i);
        }
        Ok(())
    }
}

fn inconsistent() -> crate::Error {
    crate::Error::Validation("Inconsistent scenario invalidation manifest".into())
}

fn fx_changed(shocks: &[AppliedShock]) -> bool {
    let mut deliveries = shocks.iter().filter_map(|s| match &s.shock {
        ShockMagnitude::Fx(fx) => Some(fx),
        _ => None,
    });
    // Never query a live provider again to decide whether quotes changed.
    // Without a proof for an individual route, keep every touched FX key.
    deliveries.next().is_some_and(|first| {
        let last = deliveries.next_back().unwrap_or(first);
        first.before_state != last.after_state
    })
}

fn changed_nodes(statements: Option<&StatementReport>) -> Result<Vec<String>> {
    let mut nodes = IndexMap::new();
    for action in statements.into_iter().flat_map(|report| &report.actions) {
        let cells = nodes.entry(&action.node_id).or_insert_with(IndexMap::new);
        for effect in &action.effects {
            let bounds = cells
                .entry(&effect.period)
                .or_insert((effect.before, effect.before));
            if bounds.1 != effect.before {
                return Err(inconsistent());
            }
            bounds.1 = effect.after;
        }
    }
    Ok(nodes
        .into_iter()
        .filter_map(|(id, cells)| {
            cells
                .values()
                .any(|(before, after)| before != after)
                .then(|| id.to_string())
        })
        .collect())
}

/// Retain endpoints for each edited cell and reject disconnected histories.
fn changed_cells<K: Eq + std::hash::Hash>(
    moves: impl Iterator<Item = (K, f64, f64)>,
) -> Result<bool> {
    let mut cells = finstack_quant_core::FxHashMap::default();
    for (key, before, after) in moves {
        let bounds = cells.entry(key).or_insert((before, before));
        if bounds.1.partial_cmp(&before) != Some(std::cmp::Ordering::Equal) {
            return Err(inconsistent());
        }
        bounds.1 = after;
    }
    Ok(cells
        .values()
        .any(|(before, after)| before.partial_cmp(after) != Some(std::cmp::Ordering::Equal)))
}

/// A selective replacement can touch a different subset of models each time.
fn model_transition<'a, T: PartialEq>(
    slots: &mut finstack_quant_core::FxHashMap<usize, (&'a T, &'a T)>,
    slot: usize,
    before: Option<&'a T>,
    after: Option<&'a T>,
) -> Result<()> {
    match (before, after) {
        (Some(before), Some(after)) => {
            let bounds = slots.entry(slot).or_insert((before, before));
            if bounds.1 != before {
                return Err(inconsistent());
            }
            bounds.1 = after;
        }
        (None, None) => {}
        _ => return Err(inconsistent()),
    }
    Ok(())
}

impl ApplicationReport {
    /// The action spans and native target families have already been checked.
    pub(super) fn validate_manifest(&self) -> Result<()> {
        self.net_shock_targets().map(drop)
    }

    /// Reconcile the manifest and retain the markets that changed relative
    /// to the post-roll state. Calendar conditioning itself belongs to Carry.
    pub(crate) fn net_shock_targets(&self) -> Result<Vec<&ScenarioMarketTarget>> {
        use ScenarioMarketTarget as Target;
        use ShockMagnitude as Move;
        let fx = self
            .changes
            .validate_scope(&self.applied_shocks, self.statements.as_ref())?;
        self.validate_inventory_manifest()?;
        let mut curves = finstack_quant_core::FxHashMap::<_, (&CurveState, &CurveState)>::default();
        for curve in self
            .actions
            .iter()
            .filter_map(|action| action.curve.as_ref())
        {
            match curves.entry(curve.before.id()) {
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    let bounds = entry.get_mut();
                    if to_canonical_bytes(bounds.1)? != to_canonical_bytes(&curve.before)? {
                        return Err(inconsistent());
                    }
                    bounds.1 = &curve.after;
                }
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert((&curve.before, &curve.after));
                }
            }
        }
        let mut targets = IndexMap::new();
        for shock in &self.applied_shocks {
            let AppliedShockTarget::Market { target } = &shock.applies_to else {
                continue;
            };
            // A base correlation request that changed no knot did not emit
            // a market effect. It cannot determine the first change order.
            if matches!(&shock.shock, Move::BaseCorrelation { levels, .. }
                if levels.iter().all(|c| c.before.to_bits() == c.after.to_bits()))
            {
                continue;
            }
            targets
                .entry(target)
                .or_insert_with(Vec::new)
                .push(&shock.shock);
        }
        let mut manifest = self.changes.market_targets.iter().peekable();
        let mut changed_targets = Vec::new();
        for (target, moves) in targets {
            let included = manifest.next_if_eq(&target).is_some();
            let expected = match target {
                Target::Fx { .. } => fx,
                Target::EquityPrice { .. } => {
                    // PriceHistory has already verified the intermediate path.
                    let (Some(Move::Equity(first)), Some(Move::Equity(last))) =
                        (moves.first(), moves.last())
                    else {
                        return Err(inconsistent());
                    };
                    first.before != last.after
                }
                Target::BaseCorrelation { .. } => {
                    changed_cells(moves.into_iter().flat_map(|row| {
                        let levels = match row {
                            Move::BaseCorrelation { levels, .. } => levels.as_slice(),
                            _ => &[],
                        };
                        levels
                            .iter()
                            .map(|c| (c.detachment_pct.to_bits(), c.before, c.after))
                    }))?
                }
                Target::VolSurface { .. } => {
                    let changed = changed_cells(moves.into_iter().flat_map(|row| {
                        let cells = match row {
                            Move::VolBucket { cells, .. } => cells.as_slice(),
                            _ => &[],
                        };
                        cells.iter().map(|c| {
                            (
                                (c.expiry_years.to_bits(), c.secondary_value.to_bits()),
                                c.before,
                                c.after,
                            )
                        })
                    }))?;
                    // A roll may re-anchor the expiry clock without moving any sigma.
                    if !changed && self.changes.as_of_changed {
                        continue;
                    }
                    changed
                }
                Target::Curve { curve_id, .. } | Target::VolatilityIndex { curve_id } => {
                    let (before, after) = curves.get(curve_id).ok_or_else(inconsistent)?;
                    to_canonical_bytes(before)? != to_canonical_bytes(after)?
                }
            };
            if expected {
                changed_targets.push(target);
            }
            // The first observed curve follows conditioning. Only the
            // replay package can recover an earlier opening state.
            if self.changes.as_of_changed
                && matches!(
                    target,
                    Target::Curve { .. } | Target::VolatilityIndex { .. }
                )
            {
                continue;
            }
            if included != expected {
                return Err(inconsistent());
            }
        }
        if manifest.next().is_some() {
            return Err(inconsistent());
        }
        Ok(changed_targets)
    }

    /// Opaque instruments can require conservative invalidation after a
    /// cancellation. No index can appear without an actual replacement.
    fn validate_inventory_manifest(&self) -> Result<()> {
        let mut touched = finstack_quant_core::FxHashSet::default();
        let mut overrides_by_slot = finstack_quant_core::FxHashMap::default();
        let mut prepayments = finstack_quant_core::FxHashMap::default();
        let mut defaults = finstack_quant_core::FxHashMap::default();
        let mut recoveries = finstack_quant_core::FxHashMap::default();
        for event in &self.applied_shocks {
            let AppliedShockTarget::Instruments { indices, overrides } = &event.applies_to else {
                continue;
            };
            touched.extend(indices.iter().copied());
            for row in overrides {
                let key = (row.root_index, &row.leg_path, row.parameter);
                let bounds = overrides_by_slot
                    .entry(key)
                    .or_insert((row.before, row.before));
                if bounds.1 != row.before {
                    return Err(inconsistent());
                }
                bounds.1 = row.after;
            }
            if let ShockMagnitude::CollateralAssumptions { changes } = &event.shock {
                for row in changes {
                    let slot = row.root_index;
                    model_transition(
                        &mut prepayments,
                        slot,
                        row.before.prepayment.as_ref(),
                        row.after.prepayment.as_ref(),
                    )?;
                    model_transition(
                        &mut defaults,
                        slot,
                        row.before.default.as_ref(),
                        row.after.default.as_ref(),
                    )?;
                    model_transition(
                        &mut recoveries,
                        slot,
                        row.before.recovery.as_ref(),
                        row.after.recovery.as_ref(),
                    )?;
                }
            }
        }
        let saved = &self.changes.changed_instrument_indices;
        let missing = |slot| saved.binary_search(&slot).is_err();
        if saved.windows(2).any(|pair| pair[0] >= pair[1])
            || saved.iter().any(|slot| !touched.contains(slot))
            || overrides_by_slot
                .into_iter()
                .any(|((slot, _, _), (before, after))| before != after && missing(slot))
            || prepayments
                .into_iter()
                .any(|(slot, (a, b))| a != b && missing(slot))
            || defaults
                .into_iter()
                .any(|(slot, (a, b))| a != b && missing(slot))
            || recoveries
                .into_iter()
                .any(|(slot, (a, b))| a != b && missing(slot))
        {
            return Err(inconsistent());
        }
        Ok(())
    }
}
