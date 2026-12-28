//! Curve shock adapters (discount, forward, hazard, inflation, commodity, vol-index).
//!
//! Functions here translate curve-oriented [`OperationSpec`]
//! variants into [`ScenarioEffect`]s. Curves are rebuilt rather than mutated
//! in place to preserve determinism and metadata such as identifiers and base
//! dates.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::spec::{CurveKind, OperationSpec, TenorMatchMode};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::hazard_tenor_pillar_time;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable, MarketDataTarget,
};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::term_structures::{HazardCurve, PriceCurve};
use finstack_quant_core::math::units::checked_scale_pct;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use indexmap::IndexMap;
use std::sync::Arc;

/// Read-only ParCDS delivery settings threaded through effect generation.
pub(crate) struct HazardApplyEnv<'a> {
    /// Quote-recalibration service shared by this immutable scenario batch.
    pub provider: &'a dyn RecalibrationProvider,
    /// Dependency snapshots against which each current hazard recipe was calibrated.
    pub source_markets: Option<&'a IndexMap<CurveId, Arc<MarketContext>>>,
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

/// Build the core triangular key-rate bump centered on one native knot.
fn key_rate_spec(knots: &[f64], index: usize, bump_bp: f64) -> Option<BumpSpec> {
    let &target = knots.get(index)?;
    Some(BumpSpec::triangular_key_rate_bucket_bp(
        knots[..index].last().copied(),
        target,
        knots.get(index + 1).copied(),
        bump_bp,
    ))
}

/// Convert resolved curve-node shocks into core triangular key-rate bumps.
fn node_market_bump_effects(
    target_ctor: fn(CurveId) -> MarketDataTarget,
    curve_id: &CurveId,
    knots: &[f64],
    indexed_targets: &[(usize, f64)],
    warnings: Vec<Warning>,
) -> Vec<ScenarioEffect> {
    let mut effects = Vec::with_capacity(indexed_targets.len() + warnings.len());
    for &(index, bump_bp) in indexed_targets {
        let Some(spec) = key_rate_spec(knots, index, bump_bp) else {
            continue;
        };
        effects.push(ScenarioEffect::MarketBump(
            target_ctor(curve_id.clone()).into_bump(spec),
        ));
    }
    effects.extend(warnings.into_iter().map(ScenarioEffect::Warning));
    effects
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
    /// Only knots at `t > 0`: a CPI curve's base level and a hazard curve's
    /// calibration quotes have no origin pillar to move.
    Positive,
}

/// How a node tenor label maps to a time on the curve's knot axis.
#[derive(Clone, Copy)]
enum NodeClock<'a> {
    /// Anniversary of `as_of`, the curve's own base date, measured in
    /// `day_count`. Knots are times from the base date, so a node tenor is
    /// too: after a time roll a curve that keeps its old base date is still
    /// addressed on its own axis.
    Anniversary { as_of: Date, day_count: DayCount },
    /// A quote-calibrated hazard curve: tenors follow the curve's own quoting
    /// rule ([`hazard_tenor_pillar_time`]), so `"5Y"` on a tenor-quoted curve
    /// is its CDS roll-date pillar. A curve calibrated from date pillars has
    /// no tenor rule and uses the anniversary clock.
    Hazard {
        curve: &'a HazardCurve,
        as_of: Date,
        day_count: DayCount,
    },
}

impl NodeClock<'_> {
    /// Curve time of `tenor` and its `to_years_approx` alias for knot matching.
    fn years(&self, tenor: &Tenor) -> Result<(f64, f64)> {
        let (as_of, day_count) = match *self {
            Self::Anniversary { as_of, day_count } => (as_of, day_count),
            Self::Hazard {
                curve,
                as_of,
                day_count,
            } => {
                if let Some(t) = hazard_tenor_pillar_time(curve, tenor)? {
                    return Ok((t, t));
                }
                (as_of, day_count)
            }
        };
        let years = tenor.to_years_with_context(
            as_of,
            None,
            BusinessDayConvention::Unadjusted,
            day_count,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        Ok((years, tenor.to_years_approx()))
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
/// In both modes, tenors that resolve to the same time are one request when
/// their sizes agree and an error when they differ.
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
        .filter(|&i| pillars == PillarSet::All || knots[i] > 0.0)
        .collect();

    for (tenor_str, bp) in nodes {
        // `Tenor::parse` rejects a zero count, but node shocks need a way to
        // address the t=0 front knot (vol-index / commodity spot sync).
        let (tenor_years_ctx, tenor_years_simple) = if tenor_str == "0Y" {
            (0.0, 0.0)
        } else {
            let tenor = Tenor::parse(tenor_str).map_err(|e| Error::InvalidTenor(e.to_string()))?;
            clock.years(&tenor)?
        };

        let (t, pillar) = match match_mode {
            TenorMatchMode::Exact => {
                let match_ctx = knots
                    .iter()
                    .enumerate()
                    .find(|(_, t)| (**t - tenor_years_ctx).abs() < 1e-6);
                let match_simple = knots
                    .iter()
                    .enumerate()
                    .find(|(_, t)| (**t - tenor_years_simple).abs() < 1e-6);

                let Some((idx, _)) = match_ctx.or(match_simple) else {
                    return Err(Error::TenorNotFound {
                        tenor: tenor_str.clone(),
                        curve_id: curve_id.to_string(),
                    });
                };

                (knots[idx], Some(idx))
            }
            TenorMatchMode::Interpolate => {
                let has_exact_ctx = knots.iter().any(|&t| (t - tenor_years_ctx).abs() < 1e-6);
                let has_exact_simple = knots.iter().any(|&t| (t - tenor_years_simple).abs() < 1e-6);
                let t = if !has_exact_ctx && has_exact_simple {
                    tenor_years_simple
                } else {
                    tenor_years_ctx
                };
                (t, None)
            }
        };

        if let Some(&(_, size, first)) = requests
            .iter()
            .find(|(seen, _, _)| (seen - t).abs() < 1e-12)
        {
            if size.is_nan() || bp.is_nan() || (size - *bp).abs() > 0.0 {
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
            if t < min_knot - 1e-10 || t > max_knot + 1e-10 {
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
        let bp = shock_curve_value(&shock_curve, knots[idx]);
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
fn shock_curve_value(points: &[(f64, f64, &str)], t: f64) -> f64 {
    let after = points.partition_point(|&(time, _, _)| time <= t);
    match (after.checked_sub(1).map(|i| points[i]), points.get(after)) {
        (Some((t0, s0, _)), Some(&(t1, s1, _))) => {
            let w = (t - t0) / (t1 - t0);
            (1.0 - w) * s0 + w * s1
        }
        (Some((_, s0, _)), None) => s0,
        (None, Some(&(_, s1, _))) => s1,
        (None, None) => 0.0,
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

/// Hazard curve and explicit discount curve of a par-CDS curve shock.
///
/// `None` for every other operation.
pub(crate) fn par_cds_ids(op: &OperationSpec) -> Option<(&CurveId, Option<&CurveId>)> {
    match op {
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id,
            discount_curve_id,
            ..
        }
        | OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id,
            discount_curve_id,
            ..
        } => Some((curve_id, discount_curve_id.as_ref())),
        _ => None,
    }
}

/// Hazard curves the par-CDS shocks in `ops` rebuild, each with the discount
/// curve it re-bootstraps against, in first-use order.
pub(crate) fn par_cds_hazard_rolls(
    ops: &[OperationSpec],
    market: &MarketContext,
) -> Result<Vec<(CurveId, CurveId)>> {
    let mut hazard_rolls = Vec::new();
    for op in ops {
        let Some((curve_id, discount_curve_id)) = par_cds_ids(op) else {
            continue;
        };
        if hazard_rolls.iter().any(|(id, _)| id == curve_id) {
            continue;
        }
        let discount_id = resolve_discount_curve_id(market, discount_curve_id, curve_id)?;
        hazard_rolls.push((curve_id.clone(), discount_id));
    }
    Ok(hazard_rolls)
}

fn par_cds_effects(
    curve_id: &CurveId,
    discount_curve_id: Option<&CurveId>,
    bump_req: &QuoteBump,
    market: &MarketContext,
    extra_warnings: Vec<Warning>,
    env: &HazardApplyEnv<'_>,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = market
        .get_hazard(curve_id.as_str())
        .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
    let provider = env.provider;
    let discount_id = resolve_discount_curve_id(market, discount_curve_id, curve_id)?;
    let target_market = std::sync::Arc::new(market.clone());
    let source_market = env
        .source_markets
        .and_then(|markets| markets.get(curve_id))
        .cloned()
        .unwrap_or_else(|| std::sync::Arc::clone(&target_market));
    let new_curve = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
        hazard: base_curve,
        source_market: std::sync::Arc::clone(&source_market),
        target_market,
        discount_curve_id: discount_id,
        doc_clause: None,
        cds_valuation_convention: None,
        deal_quote_override: None,
        action: HazardRecalibrationAction::SpreadBump(bump_req.clone()),
    })?;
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
        CurveKind::ParCDS => par_cds_effects(
            curve_id,
            discount_curve_id,
            &bump_req,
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
        as_of: Date,
        day_count: DayCount,
        pillars: PillarSet,
        target_ctor: fn(CurveId) -> MarketDataTarget,
    }

    let target = match curve_kind {
        CurveKind::Discount => {
            let base = market
                .get_discount(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            DirectNodeTarget {
                knots: base.knots().to_vec(),
                as_of: base.base_date(),
                day_count: base.day_count(),
                pillars: PillarSet::All,
                target_ctor: MarketDataTarget::DiscountCurve,
            }
        }
        CurveKind::Forward => {
            let base = market
                .get_forward(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            DirectNodeTarget {
                knots: base.knots().to_vec(),
                as_of: base.base_date(),
                day_count: base.day_count(),
                pillars: PillarSet::All,
                target_ctor: MarketDataTarget::ForwardCurve,
            }
        }
        CurveKind::Inflation => {
            let base = market
                .get_inflation_curve(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;
            DirectNodeTarget {
                knots: base.knots().to_vec(),
                as_of: base.base_date(),
                day_count: base.day_count(),
                // The base CPI at t = 0 is fixed.
                pillars: PillarSet::Positive,
                target_ctor: MarketDataTarget::InflationCurve,
            }
        }
        CurveKind::ParCDS => {
            let base_curve = market
                .get_hazard(curve_id.as_str())
                .map_err(|e| map_curve_lookup_err(curve_id.as_str(), e))?;

            let knots: Vec<f64> = base_curve.knots().to_vec();
            let result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                &knots,
                match_mode,
                NodeClock::Hazard {
                    curve: base_curve.as_ref(),
                    as_of: base_curve.base_date(),
                    day_count: base_curve.day_count(),
                },
                PillarSet::Positive,
            )?;
            let bump_req = QuoteBump::TenorsBp(result.targets);
            return par_cds_effects(
                curve_id,
                discount_curve_id,
                &bump_req,
                market,
                result.warnings,
                env,
            );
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
        NodeClock::Anniversary {
            as_of: target.as_of,
            day_count: target.day_count,
        },
        target.pillars,
    )?;
    Ok(node_market_bump_effects(
        target.target_ctor,
        curve_id,
        &target.knots,
        &result.indexed_targets,
        result.warnings,
    ))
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
        NodeClock::Anniversary {
            as_of: base_curve.base_date(),
            day_count: base_curve.day_count(),
        },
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
        NodeClock::Anniversary {
            as_of: base_curve.base_date(),
            day_count: base_curve.day_count(),
        },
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
            source_markets: None,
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
