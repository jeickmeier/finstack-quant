//! Operation dispatch, effect processing, and market-bump batching.

use super::instrument_shocks::apply_instrument_operation;
use crate::adapters;
use crate::adapters::curves::{CurveApplyCtx, HazardApplyEnv};
use crate::adapters::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::report::changes::{
    AppliedShock, AppliedShockTarget, LevelChange, ScenarioChangeManifest, ScenarioMarketTarget,
    ShockMagnitude, ShockNode, ShockUnit,
};
use crate::spec::{CurveKind, OperationSpec};
use crate::warning::Warning;
use finstack_quant_core::market_data::bumps::{BumpType, MarketBump};
use finstack_quant_core::types::{CurveId, PriceId};

/// Dispatch one operation to its adapter and produce effects.
///
/// Only market operations produce effects. Hierarchy variants, `TimeRollForward`,
/// statement operations and instrument-scoped operations are handled elsewhere;
/// reaching them here is an engine bug and returns
/// [`crate::error::Error::Internal`].
fn generate_effects(
    op: &OperationSpec,
    ctx: &ExecutionContext,
    env: &HazardApplyEnv<'_>,
) -> Result<Vec<ScenarioEffect>> {
    match op {
        OperationSpec::MarketFxPct {
            base,
            quote,
            pct,
            policy,
        } => adapters::fx::fx_pct_effects(*base, *quote, *pct, *policy, ctx),
        OperationSpec::EquityPricePct { ids, pct } => {
            adapters::equity::equity_pct_effects(ids, *pct, ctx)
        }
        OperationSpec::HazardReplay { curve_id, action } => {
            adapters::curves::hazard_effects(curve_id, action, ctx.market, env)
        }
        OperationSpec::CurveParallelBp {
            curve_kind,
            curve_id,
            discount_curve_id,
            bp,
        } => adapters::curves::curve_parallel_effects(
            *curve_kind,
            curve_id,
            discount_curve_id.as_ref(),
            *bp,
            &CurveApplyCtx::new(ctx, env),
        ),
        OperationSpec::CurveNodeBp {
            curve_kind,
            curve_id,
            discount_curve_id,
            nodes,
            match_mode,
        } => adapters::curves::curve_node_effects(
            *curve_kind,
            curve_id,
            discount_curve_id.as_ref(),
            nodes,
            *match_mode,
            &CurveApplyCtx::new(ctx, env),
        ),
        OperationSpec::CommodityCurveParallelPct { curve_id, pct } => {
            adapters::curves::commodity_curve_parallel_pct_effects(curve_id, *pct, ctx.market)
        }
        OperationSpec::CommodityCurveNodePct {
            curve_id,
            nodes,
            match_mode,
        } => adapters::curves::commodity_curve_node_pct_effects(
            curve_id,
            nodes,
            *match_mode,
            ctx.market,
        ),
        OperationSpec::VolIndexParallelPts { curve_id, points } => {
            adapters::curves::vol_index_parallel_effects(curve_id, *points, ctx)
        }
        OperationSpec::VolIndexNodePts {
            curve_id,
            nodes,
            match_mode,
        } => adapters::curves::vol_index_node_effects(curve_id, nodes, *match_mode, ctx),
        OperationSpec::VolSurfaceParallelPct {
            vol_surface_id,
            pct,
        } => adapters::vol::vol_effects(vol_surface_id, None, None, *pct, ctx),
        OperationSpec::VolSurfaceBucketPct {
            vol_surface_id,
            expiries,
            secondary,
            pct,
        } => adapters::vol::vol_effects(
            vol_surface_id,
            expiries.as_deref(),
            secondary.as_ref(),
            *pct,
            ctx,
        ),
        OperationSpec::BaseCorrParallelPts { .. }
        | OperationSpec::BaseCorrBucketPts { .. }
        | OperationSpec::StmtForecastPercent { .. }
        | OperationSpec::StmtForecastAssign { .. }
        | OperationSpec::RateBinding { .. }
        | OperationSpec::InstrumentPricePctByType { .. }
        | OperationSpec::InstrumentPricePctByAttr { .. }
        | OperationSpec::InstrumentSpreadBpByType { .. }
        | OperationSpec::InstrumentSpreadBpByAttr { .. }
        | OperationSpec::AssetCorrelationPts { .. }
        | OperationSpec::StructuredCreditAssumptions { .. }
        | OperationSpec::TimeRollForward { .. }
        | OperationSpec::HierarchyCurveParallelBp { .. }
        | OperationSpec::HierarchyCommodityCurveParallelPct { .. }
        | OperationSpec::HierarchyVolSurfaceParallelPct { .. }
        | OperationSpec::HierarchyEquityPricePct { .. }
        | OperationSpec::HierarchyBaseCorrParallelPts { .. } => {
            Err(crate::error::Error::Internal(format!(
                "scenario engine reached market-effect dispatch for an op that should have \
                 been handled elsewhere (Phase 0, hierarchy expansion, statement or instrument \
                 application); this indicates a bug in the dispatch pipeline. Operation: {op:?}"
            )))
        }
    }
}

fn market_target_for_id(op: &OperationSpec, id: &CurveId) -> Option<ScenarioMarketTarget> {
    match op {
        OperationSpec::HazardReplay { .. } => Some(ScenarioMarketTarget::Curve {
            curve_kind: CurveKind::HazardIntensity,
            curve_id: id.clone(),
        }),
        OperationSpec::CurveParallelBp { curve_kind, .. }
        | OperationSpec::CurveNodeBp { curve_kind, .. } => Some(ScenarioMarketTarget::Curve {
            curve_kind: *curve_kind,
            curve_id: id.clone(),
        }),
        OperationSpec::CommodityCurveParallelPct { .. }
        | OperationSpec::CommodityCurveNodePct { .. } => Some(ScenarioMarketTarget::Curve {
            curve_kind: CurveKind::Commodity,
            curve_id: id.clone(),
        }),
        OperationSpec::VolIndexParallelPts { .. } | OperationSpec::VolIndexNodePts { .. } => {
            Some(ScenarioMarketTarget::VolatilityIndex {
                curve_id: id.clone(),
            })
        }
        OperationSpec::BaseCorrParallelPts { .. } | OperationSpec::BaseCorrBucketPts { .. } => {
            Some(ScenarioMarketTarget::BaseCorrelation {
                surface_id: id.clone(),
            })
        }
        OperationSpec::VolSurfaceParallelPct { .. } | OperationSpec::VolSurfaceBucketPct { .. } => {
            Some(ScenarioMarketTarget::VolSurface {
                vol_surface_id: id.clone(),
            })
        }
        OperationSpec::MarketFxPct { .. }
        | OperationSpec::EquityPricePct { .. }
        | OperationSpec::StmtForecastPercent { .. }
        | OperationSpec::StmtForecastAssign { .. }
        | OperationSpec::RateBinding { .. }
        | OperationSpec::InstrumentPricePctByType { .. }
        | OperationSpec::InstrumentPricePctByAttr { .. }
        | OperationSpec::InstrumentSpreadBpByType { .. }
        | OperationSpec::InstrumentSpreadBpByAttr { .. }
        | OperationSpec::AssetCorrelationPts { .. }
        | OperationSpec::StructuredCreditAssumptions { .. }
        | OperationSpec::HierarchyCurveParallelBp { .. }
        | OperationSpec::HierarchyCommodityCurveParallelPct { .. }
        | OperationSpec::HierarchyVolSurfaceParallelPct { .. }
        | OperationSpec::HierarchyEquityPricePct { .. }
        | OperationSpec::HierarchyBaseCorrParallelPts { .. }
        | OperationSpec::TimeRollForward { .. } => None,
    }
}

fn market_target_for_bump(op: &OperationSpec, bump: &MarketBump) -> Option<ScenarioMarketTarget> {
    match bump {
        MarketBump::BaseCorrBucketPts { surface_id, .. } => market_target_for_id(op, surface_id),
        other => other
            .target_and_spec()
            .and_then(|(target, _)| market_target_for_id(op, target.id())),
    }
}

fn node_shock(nodes: &[(String, f64)], unit: ShockUnit) -> ShockMagnitude {
    ShockMagnitude::Nodes {
        nodes: nodes
            .iter()
            .map(|(tenor, value)| ShockNode {
                tenor: tenor.clone(),
                value: *value,
            })
            .collect(),
        unit,
    }
}

/// Shock size as requested on a direct operation, in its own quote space.
///
/// `None` for operations that shock neither market data nor instruments
/// (statement forecasts, rate bindings) and for the variants handled upstream
/// of effect dispatch.
pub(crate) fn requested_shock(op: &OperationSpec) -> Option<ShockMagnitude> {
    let uniform = |value: f64, unit: ShockUnit| Some(ShockMagnitude::Uniform { value, unit });
    match op {
        OperationSpec::CommodityCurveParallelPct { pct, .. }
        | OperationSpec::InstrumentPricePctByType { pct, .. }
        | OperationSpec::InstrumentPricePctByAttr { pct, .. } => uniform(*pct, ShockUnit::Percent),
        OperationSpec::HazardReplay { action, .. } => Some(ShockMagnitude::HazardReplay {
            action: action.clone(),
        }),
        OperationSpec::CurveNodeBp { nodes, .. } => Some(node_shock(nodes, ShockUnit::Bp)),
        OperationSpec::CommodityCurveNodePct { nodes, .. } => {
            Some(node_shock(nodes, ShockUnit::Percent))
        }
        OperationSpec::VolIndexParallelPts { points, .. } => uniform(*points, ShockUnit::Absolute),
        OperationSpec::VolIndexNodePts { nodes, .. } => {
            Some(node_shock(nodes, ShockUnit::Absolute))
        }
        OperationSpec::CurveParallelBp { bp, .. }
        | OperationSpec::InstrumentSpreadBpByType { bp, .. }
        | OperationSpec::InstrumentSpreadBpByAttr { bp, .. } => uniform(*bp, ShockUnit::Bp),
        OperationSpec::AssetCorrelationPts { delta_pts, .. } => {
            uniform(*delta_pts, ShockUnit::Absolute)
        }
        OperationSpec::MarketFxPct { .. }
        | OperationSpec::EquityPricePct { .. }
        | OperationSpec::VolSurfaceBucketPct { .. }
        | OperationSpec::VolSurfaceParallelPct { .. }
        | OperationSpec::BaseCorrParallelPts { .. }
        | OperationSpec::BaseCorrBucketPts { .. }
        | OperationSpec::StmtForecastPercent { .. }
        | OperationSpec::StmtForecastAssign { .. }
        | OperationSpec::RateBinding { .. }
        | OperationSpec::StructuredCreditAssumptions { .. }
        | OperationSpec::HierarchyCurveParallelBp { .. }
        | OperationSpec::HierarchyCommodityCurveParallelPct { .. }
        | OperationSpec::HierarchyVolSurfaceParallelPct { .. }
        | OperationSpec::HierarchyEquityPricePct { .. }
        | OperationSpec::HierarchyBaseCorrParallelPts { .. }
        | OperationSpec::TimeRollForward { .. } => None,
    }
}

/// Shock size for one batched market bump.
///
/// A bump that carries a resolved location (the knot of a key-rate bump, the
/// snapped surface expiries of a bucket bump) reports that location; every
/// other bump reports the operation's request.
fn shock_for_bump(op: &OperationSpec, bump: &MarketBump) -> Option<ShockMagnitude> {
    match (op, bump.target_and_spec()) {
        (OperationSpec::CurveNodeBp { .. }, Some((_, spec))) => match spec.bump_type {
            BumpType::TriangularKeyRate { target_bucket, .. } => Some(ShockMagnitude::KeyRate {
                time_years: target_bucket,
                value: spec.value,
                unit: ShockUnit::Bp,
            }),
            BumpType::Parallel => Some(ShockMagnitude::Uniform {
                value: spec.value,
                unit: ShockUnit::Bp,
            }),
        },
        _ => requested_shock(op),
    }
}

/// Mutable sinks shared while applying one operation's effects.
pub(super) struct EffectSink<'a> {
    pub pending_bumps: &'a mut Vec<MarketBump>,
    pub warnings: &'a mut Vec<Warning>,
    pub applied: &'a mut usize,
    pub changes: &'a mut ScenarioChangeManifest,
    pub applied_shocks: &'a mut Vec<AppliedShock>,
}

impl EffectSink<'_> {
    /// Record a changed market target together with the size of its shock.
    fn record_market_shock(
        &mut self,
        target: ScenarioMarketTarget,
        shock: Option<ShockMagnitude>,
        level_change: Option<LevelChange>,
    ) {
        if let Some(shock) = shock {
            self.applied_shocks.push(AppliedShock {
                applies_to: AppliedShockTarget::Market {
                    target: target.clone(),
                },
                shock,
                level_change,
            });
        }
        self.changes.record_market_target(target);
    }

    /// Record instruments mutated in place together with the size of their shock.
    fn record_instrument_shock(
        &mut self,
        op: &OperationSpec,
        outcome: crate::adapters::instruments::InstrumentShockOutcome,
    ) {
        let shock = match op {
            OperationSpec::StructuredCreditAssumptions { .. } => {
                Some(ShockMagnitude::CollateralAssumptions {
                    changes: outcome.collateral,
                })
            }
            _ => requested_shock(op),
        };
        if let Some(shock) = shock {
            let mut indices = outcome.changed_indices.clone();
            indices.sort_unstable();
            indices.dedup();
            self.applied_shocks.push(AppliedShock {
                applies_to: AppliedShockTarget::Instruments {
                    indices,
                    overrides: outcome.overrides,
                },
                shock,
                level_change: None,
            });
        }
        self.changes
            .record_instrument_indices(outcome.changed_indices);
    }
}

pub(super) fn process_effects(
    op: &OperationSpec,
    ctx: &mut ExecutionContext,
    env: &HazardApplyEnv<'_>,
    sink: &mut EffectSink<'_>,
) -> Result<()> {
    if let Some(outcome) = apply_instrument_operation(op, &mut ctx.instruments, ctx.as_of)? {
        *sink.applied += outcome.count;
        sink.record_instrument_shock(op, outcome);
        return Ok(());
    }
    if let OperationSpec::BaseCorrParallelPts { surface_id, points }
    | OperationSpec::BaseCorrBucketPts {
        surface_id, points, ..
    } = op
    {
        let filter = match op {
            OperationSpec::BaseCorrBucketPts { detachment_bp, .. } => detachment_bp.as_deref(),
            _ => None,
        };
        let shock = adapters::basecorr::apply_base_corr(
            ctx.market, ctx.as_of, surface_id, filter, *points,
        )?;
        let target = ScenarioMarketTarget::BaseCorrelation {
            surface_id: surface_id.clone(),
        };
        if let ShockMagnitude::BaseCorrelation { levels, .. } = &shock
            && levels
                .iter()
                .any(|level| level.before.to_bits() != level.after.to_bits())
        {
            *sink.applied += 1;
            sink.changes.record_market_target(target.clone());
        }
        sink.applied_shocks.push(AppliedShock {
            applies_to: AppliedShockTarget::Market { target },
            shock,
            level_change: None,
        });
        return Ok(());
    }
    let effects = generate_effects(op, ctx, env)?;
    apply_generated_effects(op, effects, ctx, sink)
}

/// Check the snapshot's local transition using the same direct adapter and
/// bump flush as execution. Only a calibration replay needs external inputs.
pub(crate) fn verify_curve_change(
    op: &OperationSpec,
    change: &crate::CurveDelivery,
    shocks: &[AppliedShock],
    warnings: &mut Vec<Warning>,
) -> Result<()> {
    use finstack_quant_core::canonical::to_canonical_bytes;
    use finstack_quant_core::market_data::context::{CurveState, MarketContext};
    let invalid = || Error::Validation("Curve delivery disagrees with its declared action".into());
    let id = change.before.id();
    if let Some(refit) = adapters::curves::hazard_refit_id(op) {
        let [shock] = shocks else {
            return Err(invalid());
        };
        let (CurveState::Hazard(before), CurveState::Hazard(after)) =
            (&change.before, &change.after)
        else {
            return Err(invalid());
        };
        if id != refit
            || requested_shock(op).as_ref() != Some(&shock.shock)
            || shock.level_change.is_some()
            || !matches!(&shock.applies_to, AppliedShockTarget::Market { target }
                if Some(target) == market_target_for_id(op, id).as_ref())
        {
            return Err(invalid());
        }
        return adapters::curves::verify_hazard_action(op, before, after, warnings);
    }
    let (mut market, as_of) = match &change.before {
        CurveState::Discount(c) => (MarketContext::new().insert(c.clone())?, c.base_date()),
        CurveState::Forward(c) => (MarketContext::new().insert(c.clone())?, c.base_date()),
        CurveState::Inflation(c) => (MarketContext::new().insert(c.clone())?, c.base_date()),
        CurveState::Price(c) => (MarketContext::new().insert(c.clone())?, c.base_date()),
        CurveState::Hazard(c) => (MarketContext::new().insert(c.clone())?, c.base_date()),
        _ => return Err(invalid()),
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let mut sink = EffectSink {
        pending_bumps: &mut Vec::new(),
        warnings,
        applied: &mut 0,
        changes: &mut ScenarioChangeManifest::default(),
        applied_shocks: &mut Vec::new(),
    };
    let env = HazardApplyEnv {
        provider: &finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default(
        ),
        source_market: None,
    };
    process_effects(op, &mut ctx, &env, &mut sink)?;
    flush_pending_bumps(sink.pending_bumps, ctx.market)?;
    let observed = ctx.market.curve(id).ok_or_else(invalid)?.to_state();
    if shocks != sink.applied_shocks.as_slice()
        || to_canonical_bytes(&observed)? != to_canonical_bytes(&change.after)?
    {
        return Err(invalid());
    }
    Ok(())
}

/// Reconstruct every market action on the frozen inputs in execution order.
/// Curve deliveries have separate owner validation. Insert their admitted
/// states here to rebind dependants before verifying subsequent actions.
pub(crate) fn verify_market_actions(
    opening: &finstack_quant_core::market_data::context::MarketContext,
    ctx: &mut ExecutionContext,
    expanded: &[OperationSpec],
    report: &crate::ApplicationReport,
) -> Result<()> {
    let mut sink = EffectSink {
        pending_bumps: &mut Vec::new(),
        warnings: &mut Vec::new(),
        applied: &mut 0,
        changes: &mut ScenarioChangeManifest::default(),
        applied_shocks: &mut Vec::new(),
    };
    let env = HazardApplyEnv {
        provider: &finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default(
        ),
        source_market: None,
    };
    let mut sources =
        super::runner::hazard_sources(expanded, opening, ctx.market, report.time_roll.as_ref());
    // The report validator has already checked this bijection and the
    // complete contiguous range of every action.
    let market_ops = expanded
        .iter()
        .filter(|op| !matches!(op, OperationSpec::TimeRollForward { .. }) && !op.is_statement());
    let actions = report
        .actions
        .iter()
        .filter(|action| action.phase == crate::ActionPhase::Market);
    for (op, action) in market_ops.zip(actions) {
        if let Some(change) = &action.curve {
            use finstack_quant_core::canonical::content_hash;
            let before = crate::report::curves::curve_snapshot(op, ctx.market)?
                .ok_or_else(|| Error::Replay("missing opening curve".into()))?;
            if content_hash(&before)? != content_hash(&change.before)? {
                return Err(Error::Replay(
                    "curve delivery differs from frozen opening".into(),
                ));
            }
            // The discount in the staged market may already include an earlier
            // shock. Bind the incoming fit only to its own source snapshot.
            let source = if let Some(id) = adapters::curves::hazard_refit_id(op) {
                let source = sources
                    .get_mut(id)
                    .ok_or_else(|| Error::Replay("missing hazard source market".into()))?;
                let discount = adapters::curves::refit_discount_id(op)
                    .ok_or_else(|| Error::Replay("missing hazard discount curve".into()))?;
                let hazard = ctx.market.get_hazard(id)?;
                finstack_quant_calibration::recalibration::verify_hazard_source(
                    &hazard,
                    discount,
                    source.as_ref(),
                )?;
                Some(source)
            } else {
                None
            };
            ctx.market.insert_mut(change.after.clone())?;
            if let Some(source) = source {
                *source = std::sync::Arc::new(ctx.market.clone());
            }
            continue;
        }
        sink.applied_shocks.clear();
        process_effects(op, ctx, &env, &mut sink)?;
        flush_pending_bumps(sink.pending_bumps, ctx.market)?;
        let expected =
            &report.applied_shocks[action.shock_start..action.shock_start + action.shock_count];
        if sink.applied_shocks.as_slice() != expected {
            return Err(Error::Replay(
                "delivered shock disagrees with frozen opening inputs".into(),
            ));
        }
    }
    Ok(())
}

/// Apply precomputed effects for one operation, preserving flush-before-write order.
fn apply_generated_effects(
    op: &OperationSpec,
    effects: Vec<ScenarioEffect>,
    ctx: &mut ExecutionContext,
    sink: &mut EffectSink<'_>,
) -> Result<()> {
    for effect in effects {
        match effect {
            ScenarioEffect::PriceBump { id, delivery } => {
                flush_pending_bumps(sink.pending_bumps, ctx.market)?;
                let levels = delivery.levels();
                ctx.market
                    .insert_price_mut(id.as_str(), delivery.after.clone());
                sink.record_market_shock(
                    ScenarioMarketTarget::EquityPrice {
                        spot_id: PriceId::new(id.as_str()),
                    },
                    Some(ShockMagnitude::Equity(delivery)),
                    Some(levels),
                );
                *sink.applied += 1;
            }
            ScenarioEffect::MarketBump(b) => {
                match market_target_for_bump(op, &b) {
                    Some(target) => sink.record_market_shock(target, shock_for_bump(op, &b), None),
                    None => sink.changes.all_dirty = true,
                }
                sink.pending_bumps.push(b);
                *sink.applied += 1;
            }
            ScenarioEffect::Warning(w) => sink.warnings.push(w),
            ScenarioEffect::UpdateVolSurface { surface, shock } => {
                flush_pending_bumps(sink.pending_bumps, ctx.market)?;
                let target = ScenarioMarketTarget::VolSurface {
                    vol_surface_id: surface.id().clone(),
                };
                ctx.market.insert_surface_mut(surface);
                sink.record_market_shock(target, Some(*shock), None);
                *sink.applied += 1;
            }
            ScenarioEffect::UpdateFx {
                fx,
                base,
                quote,
                delivery,
            } => {
                flush_pending_bumps(sink.pending_bumps, ctx.market)?;
                ctx.market.insert_fx_mut(fx);
                sink.record_market_shock(
                    ScenarioMarketTarget::Fx { base, quote },
                    Some(ShockMagnitude::Fx(delivery)),
                    None,
                );
                *sink.applied += 1;
            }
            ScenarioEffect::UpdateCurve(storage) => {
                flush_pending_bumps(sink.pending_bumps, ctx.market)?;
                let target = market_target_for_id(op, storage.id());
                ctx.market.insert_mut(storage)?;
                match target {
                    Some(target) => sink.record_market_shock(target, requested_shock(op), None),
                    None => sink.changes.all_dirty = true,
                }
                *sink.applied += 1;
            }
        }
    }
    Ok(())
}

/// Flush any accumulated [`MarketBump`]s through `MarketContext::bump` in a
/// single batched call. No-op when the buffer is empty.
pub(super) fn flush_pending_bumps(
    pending: &mut Vec<MarketBump>,
    market: &mut finstack_quant_core::market_data::context::MarketContext,
) -> Result<()> {
    if pending.is_empty() {
        return Ok(());
    }
    let drained: Vec<MarketBump> = std::mem::take(pending);
    *market = market.bump(drained)?;
    Ok(())
}

#[cfg(test)]
mod replace_curve_tests {
    use super::*;
    use crate::spec::TenorMatchMode;

    fn assert_first_failure(mut operations: Vec<OperationSpec>, expected: &str) {
        use crate::{ScenarioEngine, ScenarioSpec};
        use finstack_quant_core::{
            currency::Currency,
            market_data::{context::MarketContext, scalars::MarketScalar},
            money::Money,
        };
        let opening = Money::from((100_i64, Currency::USD));
        let mut market = MarketContext::new().insert_price("SPX", MarketScalar::price(opening));
        let as_of = time::macros::date!(2025 - 01 - 15);
        operations.insert(
            0,
            OperationSpec::EquityPricePct {
                ids: vec!["SPX".into()],
                pct: -10.0,
            },
        );
        let spec = ScenarioSpec {
            id: "replacement-order".into(),
            operations,
            ..Default::default()
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let error = ScenarioEngine::default()
            .apply(&spec, &mut ctx)
            .expect_err("missing curve");
        assert!(
            matches!(error, Error::MarketDataNotFound { ref id } if id == expected),
            "{error}"
        );
        assert_eq!(ctx.as_of, as_of);
        assert_eq!(
            ctx.market
                .get_price("SPX")
                .expect("SPX")
                .get_price()
                .expect("USD"),
            opening
        );
    }

    fn par_cds_node(id: &str) -> OperationSpec {
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: id.into(),
            discount_curve_id: Some("USD-OIS".into()),
            nodes: vec![("5Y".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }
    }

    fn inflation_node(id: &str) -> OperationSpec {
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Inflation,
            curve_id: id.into(),
            discount_curve_id: None,
            nodes: vec![("5Y".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }
    }

    #[test]
    fn repeated_curve_does_not_reorder_earlier_distinct_targets() {
        let ops = vec![
            par_cds_node("A"),
            par_cds_node("B"),
            par_cds_node("A"),
            par_cds_node("C"),
        ];
        assert_first_failure(ops, "A");
    }

    #[test]
    fn credit_failure_precedes_discount_action() {
        let ops = vec![
            par_cds_node("A"),
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 1.0,
            },
        ];
        assert_first_failure(ops, "A");
    }

    #[test]
    fn one_and_two_credit_actions_have_the_same_first_failure() {
        let one = vec![par_cds_node("A")];
        assert_first_failure(one, "A");

        let two = vec![par_cds_node("A"), par_cds_node("B")];
        assert_first_failure(two, "A");
        assert_first_failure(vec![par_cds_node("B"), par_cds_node("A")], "B");
    }

    #[test]
    fn inflation_targets_fail_in_authored_order() {
        let ops = vec![inflation_node("CPI-US"), inflation_node("CPI-EU")];
        assert_first_failure(ops, "CPI-US");
    }

    #[test]
    fn credit_failure_precedes_inflation() {
        let ops = vec![par_cds_node("A"), inflation_node("CPI")];
        assert_first_failure(ops, "A");
    }
}
