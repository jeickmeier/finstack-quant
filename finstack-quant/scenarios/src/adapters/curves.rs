//! Curve shock adapters (discount, forward, hazard, inflation, commodity, vol-index).
//!
//! Functions here translate curve-oriented [`OperationSpec`]
//! variants into [`ScenarioEffect`]s. Curves are rebuilt rather than mutated
//! in place to preserve determinism and metadata such as identifiers and base
//! dates.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::spec::coordinates::{NodeCoordinate, ParQuote};
use crate::spec::{CurveKind, OperationSpec, TenorMatchMode};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::hazard_tenor_pillar_time;
#[cfg(test)]
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable, MarketDataTarget,
};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::term_structures::{HazardCurve, PriceCurve};
use finstack_quant_core::math::units::checked_scale_pct;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, HazardSpreadRiskBucket, QuoteBump,
    RecalibrationProvider,
};
use std::cmp::Ordering;
use std::sync::Arc;

/// Read-only ParCDS delivery settings threaded through effect generation.
pub(crate) struct HazardApplyEnv<'a> {
    /// Quote-recalibration service scoped to one scenario application.
    pub provider: &'a dyn RecalibrationProvider,
    /// Source snapshot for the current quote replay, absent for direct actions.
    pub source_market: Option<&'a Arc<MarketContext>>,
}

/// Shared market snapshot for curve-effect generation without a mutable context.
pub(crate) struct CurveApplyCtx<'a> {
    market: &'a MarketContext,
    env: &'a HazardApplyEnv<'a>,
}

impl<'a> CurveApplyCtx<'a> {
    /// Borrow the market snapshot of an execution context. Node tenors are
    /// measured from each curve's own base date, so no valuation date is kept.
    pub(crate) fn new(ctx: &'a ExecutionContext<'_>, env: &'a HazardApplyEnv<'a>) -> Self {
        Self {
            market: ctx.market,
            env,
        }
    }
}

/// Preserve [`finstack_quant_core::InputError::WrongCurveType`] as
/// [`Error::Core`] and map all other curve lookup failures to
/// [`Error::MarketDataNotFound`].
pub(crate) fn map_curve_lookup_err(curve_id: &str, err: finstack_quant_core::Error) -> Error {
    if matches!(
        err,
        finstack_quant_core::Error::Input(finstack_quant_core::InputError::WrongCurveType { .. })
    ) {
        Error::Core(err)
    } else {
        Error::MarketDataNotFound {
            id: curve_id.to_string(),
        }
    }
}

/// Build the default effect vector for a curve shock: `UpdateCurve` followed by
/// any warnings accumulated during bump resolution.
fn update_effects<C>(new_curve: C, warnings: Vec<Warning>) -> Vec<ScenarioEffect>
where
    CurveStorage: From<C>,
{
    let mut effects = vec![ScenarioEffect::UpdateCurve(CurveStorage::from(new_curve))];
    effects.extend(warnings.into_iter().map(ScenarioEffect::Warning));
    effects
}

/// Convert resolved curve-node shocks into core triangular key-rate bumps.
fn node_market_bump_effects(
    target_ctor: fn(CurveId) -> MarketDataTarget,
    curve_id: &CurveId,
    knots: &[f64],
    indexed_targets: &[(usize, f64)],
    warnings: Vec<Warning>,
) -> Result<Vec<ScenarioEffect>> {
    let mut effects = Vec::with_capacity(indexed_targets.len() + warnings.len());
    for &(index, bump_bp) in indexed_targets {
        let target = *knots.get(index).ok_or_else(|| {
            Error::Internal(format!(
                "Resolved bucket {index} is outside the grid of '{curve_id}'"
            ))
        })?;
        let spec = BumpSpec::triangular_key_rate_bucket_bp(
            knots[..index].last().copied(),
            target,
            knots.get(index + 1).copied(),
            bump_bp,
        );
        effects.push(ScenarioEffect::MarketBump(
            target_ctor(curve_id.clone()).into_bump(spec),
        ));
    }
    effects.extend(warnings.into_iter().map(ScenarioEffect::Warning));
    Ok(effects)
}

/// Per-pillar node bumps resolved from a node request, plus warnings.
struct BumpTargetResult {
    /// `(pillar time, bump)` pairs, for quote-space delivery.
    targets: Vec<(f64, f64)>,
    /// `(knot index, bump)` pairs, for direct curve modification.
    indexed_targets: Vec<(usize, f64)>,
    /// Warnings generated during resolution (requested tenors outside the
    /// pillar span).
    warnings: Vec<Warning>,
}

/// Which native knots a node shock may move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PillarSet {
    /// Every native knot, including a knot at `t = 0` (rate factors, whose
    /// zero rate near the origin follows the first pillar's shift, and
    /// commodity / volatility-index spot levels).
    All,
    /// Exact zero-rate delivery has no zero-rate parameter at the reference.
    NonZero,
    /// Only knots at `t > 0`: a CPI curve's base level and a hazard curve's
    /// calibration quotes have no origin pillar to move.
    Positive,
}

/// Clock used for both the reference and the node. A conditioned source
/// retains its own day count and calendar, including on non-additive clocks.
#[derive(Clone, Copy)]
enum NodeClock<'a> {
    Anniversary {
        source: Date,
        as_of: Date,
        day_count: DayCount,
        context: DayCountContext<'static>,
    },
    Price(&'a PriceCurve),
    HazardIntensity {
        curve: &'a HazardCurve,
    },
    Hazard {
        curve: &'a HazardCurve,
        buckets: &'a [HazardSpreadRiskBucket],
        as_of: Date,
        day_count: DayCount,
    },
}

impl NodeClock<'_> {
    fn years(self, label: &str, pillars: PillarSet) -> Result<f64> {
        if let Self::Hazard { buckets, .. } = self
            && let Some(selector) = ParQuote::parse(label)?
        {
            let mut matches = buckets.iter().filter(|bucket| match selector {
                ParQuote::Id(id) => bucket.quote_id == id,
                ParQuote::Index(index) => bucket.quote_index == index,
            });
            return match (matches.next(), matches.next()) {
                (Some(bucket), None) => Ok(bucket.pillar_time),
                _ => Err(Error::Validation(format!(
                    "Par-CDS selector '{label}' must identify exactly one recipe quote"
                ))),
            };
        }
        let coordinate = NodeCoordinate::parse(label)?;
        if let NodeCoordinate::Time(time) = coordinate {
            return Ok(time);
        }
        let (source, reference, day_count, context) = match self {
            Self::Anniversary {
                source,
                as_of,
                day_count,
                context,
            } => (source, as_of, day_count, context),
            Self::Price(curve) => {
                return Ok(curve.source_time(coordinate.resolve(curve.base_date())?)?);
            }
            Self::HazardIntensity { curve } => (
                curve.source_base_date(),
                curve.base_date(),
                curve.day_count(),
                curve.day_count_context(),
            ),
            Self::Hazard {
                curve,
                as_of,
                day_count,
                ..
            } => {
                if let NodeCoordinate::Tenor {
                    origin: None,
                    tenor,
                } = coordinate
                    && let Some(t) = hazard_tenor_pillar_time(curve, &tenor)?
                {
                    return Ok(t);
                }
                (
                    curve.source_base_date(),
                    as_of,
                    day_count,
                    curve.day_count_context(),
                )
            }
        };
        let date = coordinate.resolve(reference)?;
        // Rates admit signed coordinates on both sides of the original
        // source base. A price source checks its own clock above. CPI and
        // hazard have nonnegative projection coordinates only.
        if date < reference && pillars == PillarSet::Positive {
            return Err(Error::Validation(format!(
                "Node '{label}' resolves before the curve reference {reference}"
            )));
        }
        let target = day_count.signed_year_fraction(source, date, context)?;
        let anchor = day_count.signed_year_fraction(source, reference, context)?;
        Ok(target - anchor)
    }
}

/// Resolve node shocks to per-pillar bumps.
///
/// `Exact` maps each node to the pillar at its tenor. `Interpolate` reads the
/// nodes as a shock curve in time — linear between adjacent requested
/// tenors, flat before the first and after the last — and moves every
/// eligible pillar by the shock curve's value at that pillar's time
/// (ADR SCENARIOS-006, amended 2026-12-20).
///
/// Exact targets must be unique. The interpolated shock curve can coalesce
/// requests at the same coordinate when their sizes agree.
fn resolve_bump_targets(
    curve_id: &str,
    nodes: &[(String, f64)],
    knots: &[f64],
    match_mode: TenorMatchMode,
    clock: NodeClock<'_>,
    pillars: PillarSet,
) -> Result<BumpTargetResult> {
    let mut targets = Vec::new();
    let mut indexed_targets = Vec::new();
    let mut warnings = Vec::new();
    // (time, size, tenor) of each distinct request. In `Interpolate` mode
    // these are the points of the shock curve.
    let mut requests: Vec<(f64, f64, &str)> = Vec::new();

    let eligible: Vec<usize> = (0..knots.len())
        .filter(|&i| match pillars {
            PillarSet::All => true,
            PillarSet::NonZero => knots[i] != 0.0,
            PillarSet::Positive => knots[i] > 0.0,
        })
        .collect();

    if eligible.is_empty() {
        return Err(Error::Validation(format!(
            "No eligible pillars on '{curve_id}'"
        )));
    }
    for (tenor_str, bp) in nodes {
        let t = clock.years(tenor_str, pillars)?;
        if !t.is_finite() || !bp.is_finite() {
            return Err(Error::Validation(format!("Nonfinite node on '{curve_id}'")));
        }
        let pillar = if match_mode == TenorMatchMode::Exact {
            let index = eligible
                .iter()
                .copied()
                .find(|&i| knots[i].partial_cmp(&t) == Some(Ordering::Equal))
                .ok_or_else(|| Error::TenorNotFound {
                    tenor: tenor_str.clone(),
                    curve_id: curve_id.to_string(),
                })?;
            Some(index)
        } else {
            None
        };
        if let Some(&(_, size, first)) = requests
            .iter()
            .find(|(seen, _, _)| seen.partial_cmp(&t) == Some(Ordering::Equal))
        {
            if match_mode == TenorMatchMode::Exact {
                let target = if matches!(clock, NodeClock::Hazard { .. }) {
                    "par-CDS quote"
                } else {
                    "exact node"
                };
                return Err(Error::Validation(format!(
                    "Duplicate {target} target on '{curve_id}': '{first}' ({size}) and \
                     '{tenor_str}' ({bp}) resolve to the same time {t}Y"
                )));
            }
            if size.partial_cmp(bp) != Some(Ordering::Equal) {
                return Err(Error::Validation(format!(
                    "Node shocks on '{curve_id}' at tenors '{first}' ({size}) and \
                     '{tenor_str}' ({bp}) resolve to the same time {t:.6}Y with \
                     different sizes"
                )));
            }
            continue;
        }
        requests.push((t, *bp, tenor_str));
        if let Some(idx) = pillar {
            targets.push((t, *bp));
            indexed_targets.push((idx, *bp));
        }
    }

    if match_mode == TenorMatchMode::Exact || requests.is_empty() {
        return Ok(BumpTargetResult {
            targets,
            indexed_targets,
            warnings,
        });
    }
    let mut shock_curve = requests;
    shock_curve.sort_by(|a, b| a.0.total_cmp(&b.0));

    if let (Some(&lo), Some(&hi)) = (eligible.first(), eligible.last()) {
        let (min_knot, max_knot) = (knots[lo], knots[hi]);
        for &(t, _, tenor) in &shock_curve {
            if t < min_knot || t > max_knot {
                warnings.push(Warning::TenorExtrapolated {
                    curve_id: curve_id.to_string(),
                    detail: format!(
                        "Tenor '{tenor}' ({t:.2}Y) on curve '{curve_id}' lies outside the \
                         pillar range [{min_knot:.2}Y, {max_knot:.2}Y]. Pillars beyond the \
                         nearest requested tenor take its size flat; the change delivered at \
                         '{tenor}' itself depends on the curve's extrapolation."
                    ),
                });
            }
        }
    }

    for idx in eligible {
        let bp = shock_curve_value(&shock_curve, knots[idx])?;
        if bp != 0.0 {
            targets.push((knots[idx], bp));
            indexed_targets.push((idx, bp));
        }
    }
    Ok(BumpTargetResult {
        targets,
        indexed_targets,
        warnings,
    })
}

/// Value at `t` of the shock curve through `points` (sorted by time,
/// distinct, non-empty): linear in time between adjacent points, flat before
/// the first and after the last. At a point's own time it is that point's
/// size exactly.
fn shock_curve_value(points: &[(f64, f64, &str)], t: f64) -> Result<f64> {
    use finstack_quant_core::math::interp::Interpolator;
    let after = points.partition_point(|&(time, _, _)| time <= t);
    match (after.checked_sub(1).map(|i| points[i]), points.get(after)) {
        (Some((t0, s0, _)), Some(&(t1, s1, _))) => {
            // Preserve exact cancellations. An artificial negative remainder
            // can turn a valid zero volatility-index level into a rejection.
            Ok(Interpolator::linear_segment((t0, s0), (t1, s1), t)?)
        }
        (Some((_, s0, _)), None) => Ok(s0),
        (None, Some(&(_, s1, _))) => Ok(s1),
        (None, None) => Err(Error::Internal("No shock curve coordinates".into())),
    }
}

/// Rebuild every native level on the original grid.
fn rebuild_price_levels(base: &PriceCurve, levels: Vec<f64>) -> Result<PriceCurve> {
    Ok(base.rebuild_with_knots(base.knots().iter().copied().zip(levels))?)
}

/// Resolve the discount curve a par-CDS bump re-bootstraps the hazard curve against.
///
/// The id must be supplied on the operation; no curve is inferred from a
/// currency prefix or from the set of discount curves in the market.
pub(crate) fn resolve_discount_curve_id(
    market: &finstack_quant_core::market_data::context::MarketContext,
    explicit_discount_curve_id: Option<&CurveId>,
    curve_id: &CurveId,
) -> Result<CurveId> {
    let Some(explicit) = explicit_discount_curve_id else {
        return Err(Error::Validation(format!(
            "par_cds bump of '{curve_id}' requires discount_curve_id: set it to the discount \
             curve the hazard curve is re-bootstrapped against"
        )));
    };
    market
        .get_discount(explicit.as_str())
        .map_err(|e| map_curve_lookup_err(explicit.as_str(), e))?;
    Ok(explicit.clone())
}

/// Affected fitted curve, excluding direct intensity and frozen recovery.
pub(crate) fn hazard_refit_id(op: &OperationSpec) -> Option<&CurveId> {
    match op {
        OperationSpec::HazardReplay { curve_id, action } => action.discount_id().map(|_| curve_id),
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id,
            ..
        }
        | OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id,
            ..
        } => Some(curve_id),
        _ => None,
    }
}

/// Discount authority explicitly selected by an authored hazard replay.
pub(crate) fn refit_discount_id(op: &OperationSpec) -> Option<&CurveId> {
    match op {
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            discount_curve_id,
            ..
        }
        | OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            discount_curve_id,
            ..
        } => discount_curve_id.as_ref(),
        OperationSpec::HazardReplay { action, .. } => action.discount_id(),
        _ => None,
    }
}

fn refit_action(action: &crate::HazardAction) -> Option<HazardRecalibrationAction> {
    match action {
        crate::HazardAction::FrozenRecovery { .. } => None,
        crate::HazardAction::RefitOriginal { .. } => {
            Some(HazardRecalibrationAction::DependencyMarketReplay)
        }
        crate::HazardAction::RecoveryReplay { recovery_rate, .. } => {
            Some(HazardRecalibrationAction::RecoveryRateReplay {
                recovery_rate: *recovery_rate,
            })
        }
    }
}

/// Resolve against the verified recipe, never against an arbitrary evaluator grid.
fn par_node_action(
    curve: &HazardCurve,
    nodes: &[(String, f64)],
    match_mode: TenorMatchMode,
) -> Result<(HazardRecalibrationAction, Vec<Warning>)> {
    // Resolve selectors on the recorded canonical grid. No custom
    // provider may participate before the source itself is admitted.
    let buckets = finstack_quant_calibration::recalibration::hazard_spread_risk_buckets(curve)?;
    let knots: Vec<f64> = buckets.iter().map(|bucket| bucket.pillar_time).collect();
    let result = resolve_bump_targets(
        curve.id().as_str(),
        nodes,
        &knots,
        match_mode,
        NodeClock::Hazard {
            curve,
            buckets: &buckets,
            as_of: curve.base_date(),
            day_count: curve.day_count(),
        },
        PillarSet::Positive,
    )?;
    // An all-zero curve still elects a par-risk fit on the current market.
    let bump = if result.targets.is_empty() {
        QuoteBump::ParallelBp(0.0)
    } else {
        QuoteBump::TenorsBp(result.targets)
    };
    Ok((HazardRecalibrationAction::SpreadBump(bump), result.warnings))
}

/// Check each fitted hazard action against its published observations.
pub(crate) fn verify_hazard_action(
    op: &OperationSpec,
    before: &HazardCurve,
    after: &HazardCurve,
    warnings: &mut Vec<Warning>,
) -> Result<()> {
    let discount_id = refit_discount_id(op)
        .ok_or_else(|| Error::Validation("expected a hazard discount dependency".into()))?;
    let action = match op {
        OperationSpec::HazardReplay { action, .. } => refit_action(action),
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            bp,
            ..
        } => Some(HazardRecalibrationAction::SpreadBump(
            QuoteBump::ParallelBp(*bp),
        )),
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            nodes,
            match_mode,
            ..
        } => {
            let (action, observed) = par_node_action(before, nodes, *match_mode)?;
            warnings.extend(observed);
            Some(action)
        }
        _ => None,
    }
    .ok_or_else(|| Error::Validation("expected a hazard refit action".into()))?;
    Ok(
        finstack_quant_calibration::recalibration::verify_hazard_transition(
            before,
            after,
            discount_id,
            &action,
        )?,
    )
}

/// Original-form replay and frozen-intensity recovery are separate elections.
pub(crate) fn hazard_effects(
    curve_id: &CurveId,
    action: &crate::HazardAction,
    market: &MarketContext,
    env: &HazardApplyEnv<'_>,
) -> Result<Vec<ScenarioEffect>> {
    if let Some(replay) = refit_action(action) {
        return par_cds_effects(
            curve_id,
            action.discount_id(),
            replay,
            market,
            Vec::new(),
            env,
        );
    }
    let curve = market
        .get_hazard(curve_id)
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
    let rate = action
        .recovery()
        .ok_or_else(|| Error::Validation("missing recovery".into()))?;
    Ok(update_effects(curve.with_recovery_rate(rate)?, Vec::new()))
}

fn par_cds_effects(
    curve_id: &CurveId,
    discount_curve_id: Option<&CurveId>,
    action: HazardRecalibrationAction,
    market: &MarketContext,
    extra_warnings: Vec<Warning>,
    env: &HazardApplyEnv<'_>,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = market
        .get_hazard(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
    let provider = env.provider;
    let discount_id = resolve_discount_curve_id(market, discount_curve_id, curve_id)?;
    if base_curve.source_base_date() != base_curve.base_date() {
        return Err(Error::Validation(format!(
            "conditioned hazard '{curve_id}' requires an explicit horizon requote before quote replay"
        )));
    }
    let target_market = std::sync::Arc::new(market.clone());
    let source_market = env.source_market.cloned().ok_or_else(|| {
        Error::Validation(format!(
            "missing calibration source market for '{curve_id}'"
        ))
    })?;
    let request = HazardRecalibrationRequest {
        hazard: base_curve,
        source_market,
        target_market,
        discount_curve_id: discount_id,
        doc_clause: None,
        cds_valuation_convention: None,
        deal_quote_override: None,
        action,
    };
    finstack_quant_calibration::recalibration::verify_hazard_source(
        &request.hazard,
        &request.discount_curve_id,
        &request.source_market,
    )?;
    let new_curve = provider.rebuild_hazard_curve(&request)?;
    finstack_quant_calibration::recalibration::verify_hazard_refit(
        &request.hazard,
        &new_curve,
        &request.discount_curve_id,
        market,
        &request.action,
    )?;
    Ok(update_effects(new_curve.as_ref().clone(), extra_warnings))
}

/// Generate effects for a parallel curve bump.
pub(crate) fn curve_parallel_effects(
    curve_kind: CurveKind,
    curve_id: &CurveId,
    discount_curve_id: Option<&CurveId>,
    bp: f64,
    ctx: &CurveApplyCtx<'_>,
) -> Result<Vec<ScenarioEffect>> {
    let market = ctx.market;
    let env = ctx.env;
    let bump_req = QuoteBump::ParallelBp(bp);

    match curve_kind {
        // Direct shifts, not solve-to-par re-bootstraps: discount and forward
        // bumps shift the continuous zero rate (`P' = P · exp(−δ t)`), and
        // inflation bumps shift the annual-compounded CPI growth rate
        // (`CPI' = CPI · ((1 + r + δ) / (1 + r))^t`).
        CurveKind::Discount | CurveKind::Forward | CurveKind::Inflation => {
            let bump = match curve_kind {
                CurveKind::Discount => {
                    market
                        .get_discount(curve_id.as_str())
                        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
                    MarketDataTarget::DiscountCurve(curve_id.clone())
                        .into_bump(BumpSpec::parallel_bp(bp))
                }
                CurveKind::Forward => {
                    market
                        .get_forward(curve_id.as_str())
                        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
                    MarketDataTarget::ForwardCurve(curve_id.clone())
                        .into_bump(BumpSpec::parallel_bp(bp))
                }
                _ => {
                    market
                        .get_inflation_curve(curve_id.as_str())
                        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
                    MarketDataTarget::InflationCurve(curve_id.clone())
                        .into_bump(BumpSpec::parallel_bp(bp))
                }
            };
            Ok(vec![ScenarioEffect::MarketBump(bump)])
        }
        CurveKind::HazardIntensity => {
            let hazard = market
                .get_hazard(curve_id)
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            Ok(update_effects(
                hazard.with_parallel_hazard_rate_bump_bp(bp)?,
                Vec::new(),
            ))
        }
        CurveKind::ParCDS => par_cds_effects(
            curve_id,
            discount_curve_id,
            HazardRecalibrationAction::SpreadBump(bump_req),
            market,
            Vec::new(),
            env,
        ),
        CurveKind::Commodity => Err(Error::Validation(
            "Commodity price curves require a percentage shock".into(),
        )),
    }
}

/// Generate effects for a node-specific curve bump.
pub(crate) fn curve_node_effects(
    curve_kind: CurveKind,
    curve_id: &CurveId,
    discount_curve_id: Option<&CurveId>,
    nodes: &[(String, f64)],
    match_mode: TenorMatchMode,
    ctx: &CurveApplyCtx<'_>,
) -> Result<Vec<ScenarioEffect>> {
    let market = ctx.market;
    let env = ctx.env;
    struct DirectNodeTarget {
        knots: Vec<f64>,
        clock: NodeClock<'static>,
        pillars: PillarSet,
        target_ctor: fn(CurveId) -> MarketDataTarget,
    }

    let target = match curve_kind {
        CurveKind::Discount => {
            let base = market
                .get_discount(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            DirectNodeTarget {
                knots: base.bucket_times()?,
                clock: NodeClock::Anniversary {
                    source: base.source_base_date(),
                    as_of: base.base_date(),
                    day_count: base.day_count(),
                    context: base.day_count_context(),
                },
                pillars: if match_mode == TenorMatchMode::Exact {
                    PillarSet::NonZero
                } else {
                    PillarSet::All
                },
                target_ctor: MarketDataTarget::DiscountCurve,
            }
        }
        CurveKind::Forward => {
            let base = market
                .get_forward(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            DirectNodeTarget {
                knots: base.bucket_times()?,
                clock: NodeClock::Anniversary {
                    source: base.source_base_date(),
                    as_of: base.base_date(),
                    day_count: base.day_count(),
                    context: base.day_count_context(),
                },
                pillars: if match_mode == TenorMatchMode::Exact {
                    PillarSet::NonZero
                } else {
                    PillarSet::All
                },
                target_ctor: MarketDataTarget::ForwardCurve,
            }
        }
        CurveKind::Inflation => {
            let base = market
                .get_inflation_curve(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            let result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                base.knots(),
                match_mode,
                NodeClock::Anniversary {
                    source: base.base_date(),
                    as_of: base.base_date(),
                    day_count: base.day_count(),
                    context: base.day_count_context(),
                },
                PillarSet::Positive,
            )?;
            return Ok(update_effects(
                base.with_pillar_bumps_bp(&result.targets)?,
                result.warnings,
            ));
        }
        CurveKind::HazardIntensity => {
            let curve = market
                .get_hazard(curve_id)
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            // A conditioned flat tail retains a reporting coordinate at
            // one year, even when no original segment end survives.
            let offset = curve.day_count().year_fraction(
                curve.source_base_date(),
                curve.base_date(),
                curve.day_count_context(),
            )?;
            if !curve.iter_source_knots().any(|(end, _)| end > offset) {
                return Err(Error::Validation(format!(
                    "Hazard '{curve_id}' has no surviving intensity segment ends"
                )));
            }
            let result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                curve.knots(),
                match_mode,
                NodeClock::HazardIntensity { curve: &curve },
                PillarSet::Positive,
            )?;
            return Ok(update_effects(
                curve.with_tenor_hazard_rate_bumps_bp(&result.targets)?,
                result.warnings,
            ));
        }
        CurveKind::ParCDS => {
            let base_curve = market
                .get_hazard(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;

            let (action, warnings) = par_node_action(&base_curve, nodes, match_mode)?;
            return par_cds_effects(curve_id, discount_curve_id, action, market, warnings, env);
        }
        CurveKind::Commodity => {
            return Err(Error::Validation(
                "Commodity price curves require a percentage shock".into(),
            ));
        }
    };
    let result = resolve_bump_targets(
        curve_id.as_str(),
        nodes,
        &target.knots,
        match_mode,
        target.clock,
        target.pillars,
    )?;
    node_market_bump_effects(
        target.target_ctor,
        curve_id,
        &target.knots,
        &result.indexed_targets,
        result.warnings,
    )
}

pub(crate) fn commodity_curve_parallel_pct_effects(
    curve_id: &CurveId,
    pct: f64,
    market: &MarketContext,
) -> Result<Vec<ScenarioEffect>> {
    market
        .get_price_curve(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
    Ok(vec![ScenarioEffect::MarketBump(
        MarketDataTarget::PriceCurve(curve_id.clone()).into_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: pct,
            bump_type: BumpType::Parallel,
        }),
    )])
}

pub(crate) fn commodity_curve_node_pct_effects(
    curve_id: &CurveId,
    nodes: &[(String, f64)],
    match_mode: TenorMatchMode,
    market: &MarketContext,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = market
        .get_price_curve(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;

    let knots: Vec<f64> = base_curve.knots().to_vec();
    let result = resolve_bump_targets(
        curve_id.as_str(),
        nodes,
        &knots,
        match_mode,
        NodeClock::Price(&base_curve),
        PillarSet::All,
    )?;

    let mut prices: Vec<f64> = base_curve.prices().to_vec();
    for &(idx, pct) in &result.indexed_targets {
        let price = prices
            .get_mut(idx)
            .ok_or_else(|| Error::Internal(format!("curve knot index {idx} out of bounds")))?;
        *price = checked_scale_pct(*price, pct).map_err(|_| {
            Error::Validation(format!(
                "Commodity price {price} cannot be represented after a {pct}% shock"
            ))
        })?;
    }
    let new_curve = rebuild_price_levels(&base_curve, prices)?;

    Ok(update_effects(new_curve, result.warnings))
}

/// Generate effects for a parallel vol-index curve shock (absolute index points).
pub(crate) fn vol_index_parallel_effects(
    curve_id: &CurveId,
    points: f64,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = ctx
        .market
        .get_vol_index_curve(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;

    let new_curve = base_curve.apply_bump(BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value: points,
        bump_type: BumpType::Parallel,
    })?;
    Ok(vec![ScenarioEffect::UpdateCurve(CurveStorage::from(
        new_curve,
    ))])
}

/// Generate effects for a node-specific vol-index curve shock (absolute index points).
pub(crate) fn vol_index_node_effects(
    curve_id: &CurveId,
    nodes: &[(String, f64)],
    match_mode: TenorMatchMode,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = ctx
        .market
        .get_vol_index_curve(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;

    let knots: Vec<f64> = base_curve.knots().to_vec();
    let result = resolve_bump_targets(
        curve_id.as_str(),
        nodes,
        &knots,
        match_mode,
        NodeClock::Price(&base_curve),
        PillarSet::All,
    )?;

    let mut levels: Vec<f64> = base_curve.prices().to_vec();

    for &(idx, pts) in &result.indexed_targets {
        let level = levels
            .get_mut(idx)
            .ok_or_else(|| Error::Internal(format!("curve knot index {idx} out of bounds")))?;
        *level += pts;
    }

    let new_curve = rebuild_price_levels(&base_curve, levels)?;

    Ok(update_effects(new_curve, result.warnings))
}

#[cfg(test)]
#[path = "tests/curves.rs"]
mod tests;

#[cfg(test)]
mod shock_curve_node_tests {
    use super::*;
    use crate::spec::OperationSpec;
    use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    /// Inspect the adapter's complete effect list, then execute the
    /// request through the engine. Targets are native continuous zeros.
    fn check_nodes(nodes: &[(&str, f64)], effects_expected: &[(f64, f64)], rates: &[(f64, f64)]) {
        let as_of = date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .interp(InterpStyle::LogLinear)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (3.0, 0.95), (5.0, 0.90)])
            .day_count(DayCount::Thirty360)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve should build");
        let mut market = MarketContext::new().insert(curve).expect("insert curve");
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let provider = CachedRecalibrationProvider::default();
        let env = HazardApplyEnv {
            provider: &provider,
            source_market: None,
        };
        let spec: Vec<(String, f64)> = nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect();
        let effects = curve_node_effects(
            CurveKind::Discount,
            &CurveId::from("USD-OIS"),
            None,
            &spec,
            TenorMatchMode::Interpolate,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect("interpolated discount node bumps should apply");
        assert_eq!(effects.len(), effects_expected.len());
        for (effect, &(time, bp)) in effects.iter().zip(effects_expected) {
            let ScenarioEffect::MarketBump(bump) = effect else {
                panic!("unexpected effect {effect:?}");
            };
            let (target, bump) = bump.target_and_spec().expect("curve bump");
            assert_eq!(target, &MarketDataTarget::DiscountCurve("USD-OIS".into()));
            assert!(
                matches!(bump.bump_type,BumpType::TriangularKeyRate{target_bucket,..} if target_bucket==time)
            );
            assert!((bump.value - bp).abs() < 1e-9);
        }
        let scenario = crate::ScenarioSpec {
            id: "discount-nodes".into(),
            operations: vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                nodes: spec,
                match_mode: TenorMatchMode::Interpolate,
            }],
            ..Default::default()
        };
        crate::ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .expect("apply discount shocks");
        let curve = market.get_discount("USD-OIS").expect("discount");
        for &(time, expected) in rates {
            let actual = curve
                .zero_rate(time, Compounding::Continuous)
                .expect("zero");
            assert!(
                (actual - expected).abs() < 1e-12,
                "{time}: {actual} vs {expected}"
            );
        }
    }

    // 30/360 log-linear pillars (1, 0.98), (3, 0.95), (5, 0.90). Base
    // continuous zeros: z(2) = -(ln .98 + ½(ln .95 - ln .98))/2 =
    // 0.017874000426267512 and z(4) = -(ln .95 + ½(ln .90 - ln .95))/4 =
    // 0.01958172625567211. Two equal nodes are a flat shock curve, so every
    // pillar and both requested tenors move +10bp.
    #[test]
    fn equal_nodes_are_a_flat_shock_curve() {
        check_nodes(
            &[("2Y", 10.), ("4Y", 10.)],
            &[(0., 10.), (1., 10.), (3., 10.), (5., 10.)],
            &[(2., 0.018874000426267512), (4., 0.02058172625567211)],
        );
    }

    // Shock curve 10 up to 2Y, falling linearly to 5 at 30M, 5 beyond:
    // pillars 0 and 1 take 10, pillars 3 and 5 take 5. Between pillars the
    // zero-rate shift is the chord of the pillar shifts (10 at 1Y, 5 at 3Y),
    // not the shock curve's kink: +7.5bp at 2Y and 10 − 5·1.5/2 = +6.25bp
    // at 2.5Y. Base z(2.5) = -(ln .98 + ¾(ln .95 - ln .98))/2.5 =
    // 0.01740825904801712.
    #[test]
    fn off_pillar_tenors_follow_the_pillar_chord() {
        check_nodes(
            &[("2Y", 10.), ("30M", 5.)],
            &[(0., 10.), (1., 10.), (3., 5.), (5., 5.)],
            &[(2., 0.018624000426267512), (2.5, 0.01803325904801712)],
        );
    }

    #[test]
    fn direct_zero_node_request_is_a_no_op() {
        check_nodes(&[("2Y", 0.)], &[], &[(2., 0.017874000426267512)]);
    }
}
