//! Retained curve delivery and typed ownership checks for each staged action.

use crate::{CurveKind, Error, OperationSpec, Result};
use finstack_quant_core::market_data::context::{CurveState, MarketContext};

/// Realized move of one uniquely bound quote in the par-risk basis.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParSpreadChange {
    /// ID shared by the opening and rebuilt quote.
    pub id: String,
    /// Contractual CDS maturity after applying its quote rule.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    pub pillar_date: finstack_quant_core::dates::Date,
    /// Exact quote pillar in years on the hazard source clock.
    pub pillar_time: f64,
    /// Par spread in basis points before this action.
    pub before_bp: f64,
    /// Par spread in basis points recorded by the resulting fit.
    pub after_bp: f64,
    /// Signed difference in basis points, measured on the two admitted recipes.
    pub delta_bp: f64,
}

/// Actual native states bounding a single executed curve action.
///
/// Factor states retain the interpolant and cumulative zero-shock shape,
/// including the origin wing. CPI levels retain their series and fixed
/// anchor. Price levels retain their kind and original grid. Hazard states
/// include the recovery, calibration evidence and exact quote bindings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurveDelivery {
    /// Resolved direct instruction including node coordinates, elected match
    /// mode and any named discount dependency. This survives even when a
    /// zero request emits no key-rate bumps.
    pub request: OperationSpec,
    /// State immediately preceding the action, after all earlier actions.
    pub before: CurveState,
    /// State after the entire action, including unchanged and zero rows.
    pub after: CurveState,
    /// One entry per par-risk quote for a CDS spread action, otherwise empty.
    pub par_spreads: Vec<ParSpreadChange>,
}

// Core clears a transcribed benchmark list when its underlying evaluator
// changes. Only a recorded fit carries construction history across a shock.
fn keeps_history(
    before: Option<&finstack_quant_core::market_data::term_structures::RateCalibrationRecipe>,
    after: Option<&finstack_quant_core::market_data::term_structures::RateCalibrationRecipe>,
) -> bool {
    before == after || (after.is_none() && before.is_some_and(|r| r.execution.fit().is_none()))
}

impl CurveDelivery {
    pub(crate) fn verify_transition(
        &self,
        shocks: &[crate::AppliedShock],
        warnings: &mut Vec<crate::Warning>,
    ) -> Result<()> {
        let id = self.before.id();
        let is_par = matches!(
            &self.request,
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                ..
            } | OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                ..
            }
        );
        if curve_target(&self.request) != Some(id)
            || self.after.id() != id
            || is_par == self.par_spreads.is_empty()
        {
            return Err(Error::Validation(
                "Curve action disagrees with retained owner or quote evidence".into(),
            ));
        }
        crate::engine::verify_curve_change(&self.request, self, shocks, warnings)
    }

    /// Number of changed stored levels, plus recovery when changed. A
    /// replacement affecting only the evaluator or calibration state counts
    /// once even if the reporting grid is unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error for mismatched owners or unrepresentable curve states.
    pub fn changed_effects(&self) -> crate::Result<usize> {
        self.request.validate()?;
        if curve_target(&self.request) != Some(self.before.id())
            || self.before.id() != self.after.id()
        {
            return Err(Error::Validation(
                "Curve request does not match its delivery".into(),
            ));
        }
        let same_family = match (&self.before, &self.after) {
            (CurveState::Price(a), CurveState::Price(b)) => {
                a.kind() == b.kind()
                    && a.knots() == b.knots()
                    && a.base_date() == b.base_date()
                    && a.day_count() == b.day_count()
                    && a.calendar_id() == b.calendar_id()
                    && a.interp_style() == b.interp_style()
                    && a.extrapolation() == b.extrapolation()
            }
            (CurveState::Inflation(a), CurveState::Inflation(b)) => {
                a.get_series() == b.get_series()
                    && a.knots() == b.knots()
                    && a.base_cpi().to_bits() == b.base_cpi().to_bits()
                    && a.base_date() == b.base_date()
                    && a.day_count() == b.day_count()
                    && a.calendar_id() == b.calendar_id()
                    && a.interp_style() == b.interp_style()
                    && a.extrapolation() == b.extrapolation()
            }
            (CurveState::Discount(a), CurveState::Discount(b)) => {
                a.knots() == b.knots()
                    && a.base_date() == b.base_date()
                    && a.source_base_date() == b.source_base_date()
                    && a.calendar_id() == b.calendar_id()
                    && a.day_count() == b.day_count()
                    && a.fx_policy() == b.fx_policy()
                    && keeps_history(a.rate_calibration(), b.rate_calibration())
                    && a.interp_style() == b.interp_style()
                    && a.extrapolation() == b.extrapolation()
            }
            (CurveState::Forward(a), CurveState::Forward(b)) => {
                a.knots() == b.knots()
                    && a.base_date() == b.base_date()
                    && a.source_base_date() == b.source_base_date()
                    && a.calendar_id() == b.calendar_id()
                    && a.day_count() == b.day_count()
                    && a.fx_policy() == b.fx_policy()
                    && keeps_history(a.rate_calibration(), b.rate_calibration())
                    && a.index_tenor() == b.index_tenor()
                    && a.interp_style() == b.interp_style()
                    && a.extrapolation() == b.extrapolation()
            }
            (CurveState::Hazard(a), CurveState::Hazard(b)) => {
                a.knots() == b.knots()
                    && a.base_date() == b.base_date()
                    && a.source_base_date() == b.source_base_date()
                    && a.calendar_id() == b.calendar_id()
                    && a.day_count() == b.day_count()
            }
            _ => false,
        };
        if !same_family
            || (!self.par_spreads.is_empty()
                && self.par_spreads != par_spread_changes(&self.before, &self.after)?)
        {
            return Err(crate::Error::Validation(
                "Curve delivery owners disagree".into(),
            ));
        }
        fn levels(state: &CurveState) -> &[f64] {
            match state {
                CurveState::Discount(c) => c.dfs(),
                CurveState::Forward(c) => c.factors(),
                CurveState::Inflation(c) => c.cpi_levels(),
                CurveState::Price(c) => c.prices(),
                CurveState::Hazard(c) => c.hazard_rates(),
                _ => &[],
            }
        }
        let before = levels(&self.before);
        let after = levels(&self.after);
        let mut changed = before.len().abs_diff(after.len())
            + before
                .iter()
                .zip(after)
                .filter(|(a, b)| a.partial_cmp(b) != Some(std::cmp::Ordering::Equal))
                .count();
        if let (CurveState::Hazard(a), CurveState::Hazard(b)) = (&self.before, &self.after) {
            changed += usize::from(a.recovery_rate().to_bits() != b.recovery_rate().to_bits());
        }
        if changed == 0 {
            use finstack_quant_core::canonical::to_canonical_bytes;
            changed =
                usize::from(to_canonical_bytes(&self.before)? != to_canonical_bytes(&self.after)?);
        }
        Ok(changed)
    }
}

fn curve_target(op: &OperationSpec) -> Option<&finstack_quant_core::types::CurveId> {
    match op {
        OperationSpec::CurveParallelBp { curve_id, .. }
        | OperationSpec::CurveNodeBp { curve_id, .. }
        | OperationSpec::HazardReplay { curve_id, .. }
        | OperationSpec::CommodityCurveParallelPct { curve_id, .. }
        | OperationSpec::CommodityCurveNodePct { curve_id, .. }
        | OperationSpec::VolIndexParallelPts { curve_id, .. }
        | OperationSpec::VolIndexNodePts { curve_id, .. } => Some(curve_id),
        _ => None,
    }
}

/// Capture the actual owner, including its retained transform.
pub(crate) fn curve_snapshot(
    op: &OperationSpec,
    market: &MarketContext,
) -> Result<Option<CurveState>> {
    let Some(id) = curve_target(op) else {
        return Ok(None);
    };
    let source = market
        .curve(id)
        .ok_or_else(|| Error::MarketDataNotFound { id: id.to_string() })?;
    Ok(Some(source.to_state()))
}

pub(crate) fn curve_delivery(
    before: Option<CurveState>,
    op: &OperationSpec,
    market: &MarketContext,
) -> Result<Option<CurveDelivery>> {
    let Some(before) = before else {
        return Ok(None);
    };
    let after = curve_snapshot(op, market)?
        .ok_or_else(|| Error::Internal("Missing post-shock curve".into()))?;
    let par_spreads = if matches!(
        op,
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            ..
        } | OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            ..
        }
    ) {
        par_spread_changes(&before, &after)?
    } else {
        Vec::new()
    };
    Ok(Some(CurveDelivery {
        request: op.clone(),
        before,
        after,
        par_spreads,
    }))
}

fn par_spread_changes(before: &CurveState, after: &CurveState) -> Result<Vec<ParSpreadChange>> {
    let mismatch = || Error::Validation("Par-CDS action lost its quote bindings".into());
    let (CurveState::Hazard(a), CurveState::Hazard(b)) = (before, after) else {
        return Err(mismatch());
    };
    let opening = a
        .hazard_calibration()
        .ok_or_else(mismatch)?
        .spread_risk_inputs();
    let final_quotes = b
        .hazard_calibration()
        .ok_or_else(mismatch)?
        .spread_risk_inputs();
    if opening.len() != final_quotes.len() {
        return Err(mismatch());
    }
    opening
        .iter()
        .zip(final_quotes)
        .map(|(a, b)| {
            let id = a.quote["id"].as_str().ok_or_else(mismatch)?;
            let before_bp = a.quote["spread_bp"].as_f64().ok_or_else(mismatch)?;
            let after_bp = b.quote["spread_bp"].as_f64().ok_or_else(mismatch)?;
            let delta_bp = after_bp - before_bp;
            if b.quote["id"].as_str() != Some(id)
                || a.pillar_date != b.pillar_date
                || a.pillar_time.to_bits() != b.pillar_time.to_bits()
                || !delta_bp.is_finite()
            {
                return Err(mismatch());
            }
            Ok(ParSpreadChange {
                id: id.to_owned(),
                pillar_date: a.pillar_date,
                pillar_time: a.pillar_time,
                before_bp,
                after_bp,
                delta_bp,
            })
        })
        .collect()
}

impl crate::ApplicationReport {
    /// Check consecutive curve versions against each other and the published market.
    pub(crate) fn validate_curve_shocks(
        &self,
        operations: &[OperationSpec],
        market: &MarketContext,
    ) -> Result<()> {
        use finstack_quant_core::canonical::to_canonical_bytes;
        let invalid = || {
            Error::Validation("Curve delivery disagrees with the scenario or applied market".into())
        };
        // Undo any later rate shocks before checking the discount evaluator
        // bound to this particular hazard refit or horizon requote.
        let staged_discount = |prior: Option<&&CurveState>| -> Result<Option<MarketContext>> {
            match prior {
                Some(CurveState::Discount(curve)) => {
                    Ok(Some(MarketContext::new().insert(curve.clone())?))
                }
                Some(_) => Err(invalid()),
                None => Ok(None),
            }
        };
        let mut previous = finstack_quant_core::FxHashMap::<_, &CurveState>::default();
        let mut operations = operations.iter().rev().filter(|op| {
            !matches!(op, OperationSpec::TimeRollForward { .. }) && !op.is_statement()
        });
        for action in self
            .actions
            .iter()
            .rev()
            .filter(|a| a.phase == crate::ActionPhase::Market)
        {
            let op = operations.next().ok_or_else(invalid)?;
            let Some(change) = &action.curve else {
                if curve_target(op).is_some() {
                    return Err(invalid());
                }
                continue;
            };
            let id = change.before.id();
            if op != &change.request || curve_target(op) != Some(id) {
                return Err(invalid());
            }
            if crate::adapters::curves::hazard_refit_id(op).is_some() {
                let CurveState::Hazard(after) = &change.after else {
                    return Err(invalid());
                };
                let discount_id =
                    crate::adapters::curves::refit_discount_id(op).ok_or_else(invalid)?;
                let staged = staged_discount(previous.get(discount_id))?;
                // Standalone validation already established the refit's
                // economics. The envelope adds its external market evidence.
                finstack_quant_calibration::recalibration::verify_hazard_discount(
                    after,
                    discount_id,
                    staged.as_ref().unwrap_or(market),
                )?;
            }
            let expected = match previous.insert(id, &change.before) {
                Some(next) => to_canonical_bytes(next)?,
                None => to_canonical_bytes(&market.curve(id).ok_or_else(invalid)?.to_state())?,
            };
            if expected != to_canonical_bytes(&change.after)? {
                return Err(invalid());
            }
        }
        if operations.next().is_some() {
            return Err(invalid());
        }
        // Walk one step further back to the explicitly requoted horizon,
        // before any later dependency, recovery or spread risk operation.
        if let Some(roll) = &self.time_roll {
            for replay in &roll.hazard_replays {
                let id = replay.replayed.id();
                let expected = match previous.get(id) {
                    Some(CurveState::Hazard(curve)) => to_canonical_bytes(curve)?,
                    Some(_) => return Err(invalid()),
                    None => to_canonical_bytes(market.get_hazard(id)?.as_ref())?,
                };
                if expected != to_canonical_bytes(&replay.replayed)? {
                    return Err(invalid());
                }
                let discount_id = &replay.election.discount_curve_id;
                let staged = staged_discount(previous.get(discount_id))?;
                finstack_quant_calibration::recalibration::verify_hazard_discount(
                    &replay.replayed,
                    discount_id,
                    staged.as_ref().unwrap_or(market),
                )?;
            }
        }
        Ok(())
    }
}
