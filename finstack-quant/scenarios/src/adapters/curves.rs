//! Curve shock adapters (discount, forward, hazard, inflation, commodity, vol-index).
//!
//! Functions here translate curve-oriented [`OperationSpec`]
//! variants into [`ScenarioEffect`]s. Curves are rebuilt rather than mutated
//! in place to preserve determinism and metadata such as identifiers and base
//! dates.

use crate::engine::ScenarioEffect;
use crate::engine::{ExecutionContext, HazardApplyEnv};
use crate::error::{Error, Result};
use crate::spec::{CurveKind, OperationSpec, TenorMatchMode};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::hazard_tenor_pillar_time;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::term_structures::{HazardCurve, PriceCurve};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump,
};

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

/// Construct the `MarketDataNotFound` error for a curve that failed to fetch.
fn missing_market_err(curve_id: &str) -> Error {
    Error::MarketDataNotFound {
        id: curve_id.to_string(),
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
        let years = tenor
            .to_years_with_context(
                as_of,
                None,
                BusinessDayConvention::Unadjusted,
                day_count,
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .map_err(|e| Error::Internal(e.to_string()))?;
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
    // Interpolate: (time, size, tenor) points of the shock curve.
    let mut shock_curve: Vec<(f64, f64, &str)> = Vec::new();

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

        match match_mode {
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

                targets.push((knots[idx], *bp));
                indexed_targets.push((idx, *bp));
            }
            TenorMatchMode::Interpolate => {
                let has_exact_ctx = knots.iter().any(|&t| (t - tenor_years_ctx).abs() < 1e-6);
                let has_exact_simple = knots.iter().any(|&t| (t - tenor_years_simple).abs() < 1e-6);
                let t = if !has_exact_ctx && has_exact_simple {
                    tenor_years_simple
                } else {
                    tenor_years_ctx
                };
                if let Some(&(_, size, first)) = shock_curve
                    .iter()
                    .find(|(seen, _, _)| (seen - t).abs() < 1e-12)
                {
                    if (size - *bp).abs() > 0.0 {
                        return Err(Error::Validation(format!(
                            "Node shocks on '{curve_id}' at tenors '{first}' ({size}) and \
                             '{tenor_str}' ({bp}) resolve to the same time {t:.6}Y with \
                             different sizes"
                        )));
                    }
                    continue;
                }
                shock_curve.push((t, *bp, tenor_str));
            }
        }
    }

    if shock_curve.is_empty() {
        return Ok(BumpTargetResult {
            targets,
            indexed_targets,
            warnings,
        });
    }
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
        (Some((t0, s0, _)), Some(&(t1, s1, _))) => s0 + (s1 - s0) * (t - t0) / (t1 - t0),
        (Some((_, s0, _)), None) => s0,
        (None, Some(&(_, s1, _))) => s1,
        (None, None) => 0.0,
    }
}

/// Rebuild every native level on the original grid.
fn rebuild_price_levels(base: &PriceCurve, levels: Vec<f64>) -> Result<PriceCurve> {
    Ok(base.rebuild_with_knots(base.knots().iter().copied().zip(levels))?)
}

fn checked_commodity_level(price: f64, pct: f64) -> Result<f64> {
    let fraction = pct / 100.0;
    let multiplier = (100.0 + pct) / 100.0;
    let result = if fraction.abs() < 0.5 {
        price.mul_add(fraction, price)
    } else {
        price * multiplier
    };
    if !result.is_finite()
        || (fraction == 0.0 && pct != 0.0)
        || (result == 0.0 && price != 0.0 && multiplier != 0.0)
    {
        return Err(Error::Validation(format!(
            "Commodity price {price} cannot be represented after a {pct}% shock"
        )));
    }
    Ok(result)
}

/// Resolve the discount curve ID used by recalibration-based curve bumps.
///
/// Walks the live `MarketContext` instead of materialising a serializable
/// snapshot, so this is cheap to call repeatedly.
///
/// # Naming assumption
///
/// The currency heuristic matches on the **first three characters of the hint
/// curve id, uppercase** (e.g. `USD_SOFR` → discount curves starting with
/// `USD`). Curve ids that do not lead with an uppercase ISO currency code
/// (e.g. `sofr-usd`, `OIS-USD`) bypass the heuristic and fall through to the
/// single-curve fallback or an explicit-resolution error. Pass
/// `discount_curve_id` explicitly when curve naming does not follow the
/// `CCY...` convention.
pub(crate) fn resolve_discount_curve_id(
    market: &finstack_quant_core::market_data::context::MarketContext,
    explicit_discount_curve_id: Option<&CurveId>,
    hint_curve_id: Option<&CurveId>,
) -> Result<(CurveId, Option<Warning>)> {
    if let Some(explicit) = explicit_discount_curve_id {
        market
            .get_discount(explicit.as_str())
            .map_err(|_| missing_market_err(explicit.as_str()))?;
        return Ok((explicit.clone(), None));
    }

    let discount_curves: Vec<(CurveId, _)> = market
        .iter_discount_curves()
        .map(|(id, curve)| (id.clone(), curve))
        .collect();

    if discount_curves.is_empty() {
        return Err(Error::Validation(
            "No discount curves are available for recalibration-based scenario bump".into(),
        ));
    }

    if let Some(hint) = hint_curve_id {
        let hint_str = hint.as_str();
        let ccy_prefix = hint_str.get(..3).unwrap_or("");
        if ccy_prefix.len() == 3 && ccy_prefix.chars().all(|c| c.is_ascii_uppercase()) {
            let prefix_matches: Vec<&CurveId> = discount_curves
                .iter()
                .filter_map(|(id, _)| id.as_str().starts_with(ccy_prefix).then_some(id))
                .collect();

            if prefix_matches.len() > 1 {
                return Err(Error::Validation(format!(
                    "Ambiguous discount curve resolution for '{hint}': multiple '{ccy_prefix}' discount curves found",
                )));
            }

            if let Some(discount_id) = prefix_matches.first() {
                let chosen = (*discount_id).clone();
                let reason = format!(
                    "Using heuristic discount curve '{chosen}' for '{hint}'",
                    chosen = chosen.as_str()
                );
                return Ok((
                    chosen.clone(),
                    Some(Warning::DiscountCurveHeuristic {
                        for_curve: hint_str.to_string(),
                        chosen_discount: chosen.as_str().to_string(),
                        reason,
                    }),
                ));
            }
        }
    }

    if discount_curves.len() == 1 {
        let chosen = discount_curves[0].0.clone();
        let reason = format!(
            "Using only available discount curve '{chosen}' as fallback",
            chosen = chosen.as_str()
        );
        let for_curve = hint_curve_id
            .map(|h| h.as_str().to_string())
            .unwrap_or_default();
        return Ok((
            chosen.clone(),
            Some(Warning::DiscountCurveHeuristic {
                for_curve,
                chosen_discount: chosen.as_str().to_string(),
                reason,
            }),
        ));
    }

    let hint_str = hint_curve_id.map(|h| h.as_str()).unwrap_or("curve bump");
    Err(Error::Validation(format!(
        "Unable to resolve discount curve for '{hint_str}' without an explicit discount_curve_id",
    )))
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
        .map_err(|_| missing_market_err(curve_id.as_str()))?;
    let provider = env.provider;
    let (discount_id, warning) =
        resolve_discount_curve_id(market, discount_curve_id, Some(curve_id))?;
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
    let mut effects = vec![ScenarioEffect::UpdateCurve(CurveStorage::from(
        new_curve.as_ref().clone(),
    ))];
    effects.extend(extra_warnings.into_iter().map(ScenarioEffect::Warning));
    if let Some(w) = warning {
        effects.push(ScenarioEffect::Warning(w));
    }
    Ok(effects)
}

/// Generate ParCDS / inflation replacement effects from a shared market snapshot.
pub(crate) fn generate_replace_curve_effects(
    op: &OperationSpec,
    market: &MarketContext,
    env: &HazardApplyEnv<'_>,
) -> Result<Vec<ScenarioEffect>> {
    match op {
        OperationSpec::CurveParallelBp {
            curve_kind,
            curve_id,
            discount_curve_id,
            bp,
        } => curve_parallel_effects(
            *curve_kind,
            curve_id,
            discount_curve_id.as_ref(),
            *bp,
            &CurveApplyCtx { market, env },
        ),
        OperationSpec::CurveNodeBp {
            curve_kind,
            curve_id,
            discount_curve_id,
            nodes,
            match_mode,
        } => curve_node_effects(
            *curve_kind,
            curve_id,
            discount_curve_id.as_ref(),
            nodes,
            *match_mode,
            &CurveApplyCtx { market, env },
        ),
        _ => Err(Error::Internal(format!(
            "parallel replace-curve dispatch received a non-replace op: {op:?}"
        ))),
    }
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
            let (exists, bump) = match curve_kind {
                CurveKind::Discount => (
                    market.get_discount(curve_id.as_str()).is_ok(),
                    MarketBump::DiscountCurve {
                        id: curve_id.clone(),
                        spec: BumpSpec::parallel_bp(bp),
                    },
                ),
                CurveKind::Forward => (
                    market.get_forward(curve_id.as_str()).is_ok(),
                    MarketBump::ForwardCurve {
                        id: curve_id.clone(),
                        spec: BumpSpec::parallel_bp(bp),
                    },
                ),
                _ => (
                    market.get_inflation_curve(curve_id.as_str()).is_ok(),
                    MarketBump::InflationCurve {
                        id: curve_id.clone(),
                        spec: BumpSpec::parallel_bp(bp),
                    },
                ),
            };
            if !exists {
                return Err(missing_market_err(curve_id.as_str()));
            }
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
    match curve_kind {
        CurveKind::Discount => {
            let base_curve = market
                .get_discount(curve_id.as_str())
                .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
            Ok(node_market_bump_effects(
                MarketDataTarget::DiscountCurve,
                curve_id,
                &knots,
                &result.indexed_targets,
                result.warnings,
            ))
        }
        CurveKind::Forward => {
            let base_curve = market
                .get_forward(curve_id.as_str())
                .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
            Ok(node_market_bump_effects(
                MarketDataTarget::ForwardCurve,
                curve_id,
                &knots,
                &result.indexed_targets,
                result.warnings,
            ))
        }
        CurveKind::ParCDS => {
            let base_curve = market
                .get_hazard(curve_id.as_str())
                .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
            par_cds_effects(
                curve_id,
                discount_curve_id,
                &bump_req,
                market,
                result.warnings,
                env,
            )
        }
        CurveKind::Inflation => {
            let base_curve = market
                .get_inflation_curve(curve_id.as_str())
                .map_err(|_| missing_market_err(curve_id.as_str()))?;

            let knots: Vec<f64> = base_curve.knots().to_vec();
            let clock = NodeClock::Anniversary {
                as_of: base_curve.base_date(),
                day_count: base_curve.day_count(),
            };
            let result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                &knots,
                match_mode,
                clock,
                // The base CPI at t = 0 is fixed.
                PillarSet::Positive,
            )?;
            Ok(node_market_bump_effects(
                MarketDataTarget::InflationCurve,
                curve_id,
                &knots,
                &result.indexed_targets,
                result.warnings,
            ))
        }
        CurveKind::Commodity => Err(Error::Validation(
            "Commodity price curves require a percentage shock".into(),
        )),
    }
}

pub(crate) fn commodity_curve_parallel_pct_effects(
    curve_id: &CurveId,
    pct: f64,
    market: &MarketContext,
) -> Result<Vec<ScenarioEffect>> {
    market
        .get_price_curve(curve_id.as_str())
        .map_err(|_| missing_market_err(curve_id.as_str()))?;
    Ok(vec![ScenarioEffect::MarketBump(MarketBump::PriceCurve {
        id: curve_id.clone(),
        spec: BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: pct,
            bump_type: BumpType::Parallel,
        },
    })])
}

pub(crate) fn commodity_curve_node_pct_effects(
    curve_id: &CurveId,
    nodes: &[(String, f64)],
    match_mode: TenorMatchMode,
    market: &MarketContext,
) -> Result<Vec<ScenarioEffect>> {
    let base_curve = market
        .get_price_curve(curve_id.as_str())
        .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
        prices[idx] = checked_commodity_level(prices[idx], pct)?;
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
        .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
        .map_err(|_| missing_market_err(curve_id.as_str()))?;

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
        levels[idx] += pts;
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
            assert_eq!(target, MarketDataTarget::DiscountCurve("USD-OIS".into()));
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
