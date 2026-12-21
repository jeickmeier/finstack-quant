//! Curve shock adapters (discount, forward, hazard, inflation, commodity, vol-index).
//!
//! Functions here translate curve-oriented [`OperationSpec`]
//! variants into [`ScenarioEffect`]s. Curves are rebuilt rather than mutated
//! in place to preserve determinism and metadata such as identifiers and base
//! dates.

use crate::engine::ScenarioEffect;
use crate::engine::{ExecutionContext, HazardApplyEnv};
use crate::error::{Error, Result};
use crate::interpolation::calculate_interpolation_weights;
use crate::spec::{CurveKind, OperationSpec, TenorMatchMode};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::hazard_tenor_pillar_time;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::term_structures::{
    ForwardCurve, HazardCurve, InflationCurve, PriceCurve,
};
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

/// Result of resolving bump targets, including any warnings.
struct BumpTargetResult {
    /// Resolved `(time, bump_value)` pairs for direct or quote-space delivery.
    targets: Vec<(f64, f64)>,
    /// Resolved (knot_index, bump_value) pairs for direct curve modification.
    indexed_targets: Vec<(usize, f64)>,
    /// Warnings generated during resolution (e.g., extrapolation).
    warnings: Vec<Warning>,
    /// Off-pillar interpolate requests that need native-interpolant calibration.
    interpolate_hits: Vec<InterpolateHit>,
}

/// One off-pillar interpolate request: target time, requested add, neighbor pillars.
struct InterpolateHit {
    t: f64,
    requested: f64,
}

/// Whether the bumped curve is rebuilt by solve-to-par recalibration
/// (ParCDS only) rather than a direct knot shift. Direct-shift curves
/// calibrate interpolated splits onto the live interpolant. Solve-to-par
/// splits emit a [`Warning::InterpolatedNodeBumpFirstOrder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BumpDelivery {
    /// Curve knots are shifted directly; interpolated splits are calibrated
    /// onto the curve's native interpolant.
    Direct,
    /// Shifted targets are snapped to calibration quotes and re-solved to par.
    SolveToPar,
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

fn resolve_bump_targets(
    curve_id: &str,
    nodes: &[(String, f64)],
    knots: &[f64],
    match_mode: TenorMatchMode,
    clock: NodeClock<'_>,
    delivery: BumpDelivery,
) -> Result<BumpTargetResult> {
    // Interpolate nodes are split jointly onto pillars by `min_norm_pillar_bumps`
    // after every node is read; Exact nodes map one-to-one.
    let mut targets = Vec::new();
    let mut indexed_targets = Vec::new();
    let mut warnings = Vec::new();
    let mut interpolate_hits = Vec::new();
    let mut rows: Vec<NodeRow> = Vec::new();

    let min_knot = knots.first().copied().unwrap_or(0.0);
    let max_knot = knots.last().copied().unwrap_or(0.0);

    for (tenor_str, bp) in nodes {
        // `Tenor::parse` rejects a zero count, but node shocks need a way to
        // address the t=0 front knot (vol-index / commodity spot sync).
        let (tenor_years_ctx, tenor_years_simple) = if tenor_str == "0Y" {
            (0.0, 0.0)
        } else {
            let tenor = Tenor::parse(tenor_str).map_err(|e| Error::InvalidTenor(e.to_string()))?;
            clock.years(&tenor)?
        };

        let add = *bp;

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

                targets.push((knots[idx], add));
                indexed_targets.push((idx, add));
            }
            TenorMatchMode::Interpolate => {
                let has_exact_ctx = knots.iter().any(|&t| (t - tenor_years_ctx).abs() < 1e-6);
                let has_exact_simple = knots.iter().any(|&t| (t - tenor_years_simple).abs() < 1e-6);

                let use_years = if !has_exact_ctx && has_exact_simple {
                    tenor_years_simple
                } else {
                    tenor_years_ctx
                };

                let result = calculate_interpolation_weights(use_years, knots);

                if result.is_extrapolation {
                    let distance = result.extrapolation_distance.unwrap_or(0.0);
                    warnings.push(Warning::TenorExtrapolated {
                        curve_id: curve_id.to_string(),
                        detail: format!(
                            "Tenor '{tenor_str}' ({use_years:.2}Y) on curve '{curve_id}' extrapolates outside curve range \
                             [{min_knot:.2}Y, {max_knot:.2}Y] by {distance:.2}Y. Using flat extrapolation to nearest pillar."
                        ),
                    });
                }

                let weights: Vec<(usize, f64)> = result
                    .weights
                    .into_iter()
                    .filter(|(_, w)| *w != 0.0)
                    .collect();
                if weights.len() > 1 && delivery == BumpDelivery::SolveToPar {
                    let pillars: Vec<String> = weights
                        .iter()
                        .map(|(idx, _)| format!("{:.2}Y", knots[*idx]))
                        .collect();
                    warnings.push(Warning::InterpolatedNodeBumpFirstOrder {
                        curve_id: curve_id.to_string(),
                        detail: format!(
                            "Tenor '{tenor_str}' on curve '{curve_id}' falls between pillars \
                             [{}] and the curve is rebuilt by par-CDS solve-to-par \
                             recalibration: the interpolated-split delivery correction is only \
                             first-order and the split targets are snapped to the nearest \
                             calibration quotes, so the realized shock at '{tenor_str}' may \
                             differ from the requested size. Use TenorMatchMode::Exact at \
                             pillar tenors for pillar-accurate bucket risk.",
                            pillars.join(", ")
                        ),
                    });
                }
                if delivery == BumpDelivery::Direct {
                    interpolate_hits.push(InterpolateHit {
                        t: use_years,
                        requested: add,
                    });
                }
                // Requests at the same tenor are additive.
                if let Some(row) = rows
                    .iter_mut()
                    .find(|row| (row.t - use_years).abs() < 1e-12)
                {
                    row.requested += add;
                } else {
                    rows.push(NodeRow {
                        t: use_years,
                        weights,
                        requested: add,
                    });
                }
            }
        }
    }
    if !rows.is_empty() {
        let deltas = min_norm_pillar_bumps(curve_id, &rows, knots)?;
        // Solve-to-par sends only nonzero quote bumps. Direct curves keep every
        // weighted pillar as a free parameter of the native-interpolant
        // calibration, even where the linear min-norm guess is zero.
        let mut weighted = vec![false; knots.len()];
        for row in &rows {
            for &(idx, _) in &row.weights {
                weighted[idx] = true;
            }
        }
        for (idx, bp) in deltas.into_iter().enumerate() {
            let keep = match delivery {
                BumpDelivery::SolveToPar => bp != 0.0,
                BumpDelivery::Direct => weighted[idx],
            };
            if keep {
                targets.push((knots[idx], bp));
                indexed_targets.push((idx, bp));
            }
        }
    }
    Ok(BumpTargetResult {
        targets,
        indexed_targets,
        warnings,
        interpolate_hits,
    })
}

/// One interpolated node request: its pillar weights and requested bump.
struct NodeRow {
    t: f64,
    weights: Vec<(usize, f64)>,
    requested: f64,
}

/// Largest bump the joint node split may put on a pillar, as a multiple of
/// the largest shock in the request.
///
/// Legitimate splits stay within it: a single off-pillar node needs at most
/// `(1 + √2)/2 ≈ 1.21×` (the `w·r/Σw²` split at weight `1 − 1/√2`), and a
/// twist through a shared pillar (`+r` and `−r` at the midpoints either side
/// of it) puts exactly `2r` on the outer pillars. Two different shocks
/// resolving onto nearly the same pillars (a tenor a few days short of a
/// pillar together with another node on that pillar or flat-extrapolated onto
/// it) can only be met exactly by moving a neighbouring pillar by the inverse
/// of a tiny interpolation weight, so they are rejected like exact conflicts.
const MAX_PILLAR_AMPLIFICATION: f64 = 2.0;

/// Minimum-norm pillar bumps `x` with `W x = r` for all interpolated nodes at
/// once, `x = Wᵀ(WWᵀ)⁺ r`. Solving jointly sends each pillar once and keeps
/// every node's interpolated delivery exact; summing per-node splits would
/// over-deliver on shared pillars. A single node reduces to the `w·r/Σw²`
/// split. Requests no pillar bump can deliver together (e.g. two different
/// shocks flat-extrapolated onto the same end pillar), or can deliver only by
/// moving a pillar more than [`MAX_PILLAR_AMPLIFICATION`] times the largest
/// requested shock, are rejected.
fn min_norm_pillar_bumps(curve_id: &str, rows: &[NodeRow], knots: &[f64]) -> Result<Vec<f64>> {
    let w = nalgebra::DMatrix::from_fn(rows.len(), knots.len(), |i, j| {
        rows[i]
            .weights
            .iter()
            .find(|(idx, _)| *idx == j)
            .map_or(0.0, |(_, w)| *w)
    });
    let r = nalgebra::DVector::from_iterator(rows.len(), rows.iter().map(|row| row.requested));
    let x = w
        .clone()
        .svd(true, true)
        .solve(&r, 1e-12)
        .map_err(|e| Error::Internal(format!("pillar bump solve on '{curve_id}': {e}")))?;
    let tenors = || {
        rows.iter()
            .map(|row| format!("{:.2}Y", row.t))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let residual = &w * &x - &r;
    let scale = r.amax().max(1.0);
    if residual.amax() > 1e-9 * scale {
        return Err(Error::Validation(format!(
            "Interpolated node shocks on '{curve_id}' at tenors [{}] cannot be delivered \
             together: they resolve onto the same pillars with conflicting sizes",
            tenors()
        )));
    }
    // Bound against the largest requested shock anywhere in the request: a
    // pillar coupled to zero-size nodes may carry a small share of the joint
    // solve, while a blow-up moves a pillar by many times every request.
    let largest_request = r.amax();
    for (pillar, &needed) in x.iter().enumerate() {
        if needed.abs() - MAX_PILLAR_AMPLIFICATION * largest_request > 1e-9 * scale {
            return Err(Error::Validation(format!(
                "Interpolated node shocks on '{curve_id}' at tenors [{}] cannot be delivered \
                 together: they resolve onto nearly the same pillars with conflicting sizes, \
                 so the {:.4}Y pillar would have to move {needed:.2} for requested shocks of \
                 at most {largest_request:.2} (limit {MAX_PILLAR_AMPLIFICATION}x). Request \
                 tenors on distinct pillars or give nearby tenors the same size",
                tenors(),
                knots[pillar]
            )));
        }
    }
    // Exact zeros stay dropped; round solver noise on untouched pillars to zero.
    Ok(x.iter()
        .map(|&v| if v.abs() <= 1e-12 * scale { 0.0 } else { v })
        .collect())
}

const INTERPOLANT_CALIBRATE_TOL: f64 = 1e-12;

fn indexed_to_dense(indexed: &[(usize, f64)], n: usize) -> Vec<f64> {
    let mut deltas = vec![0.0; n];
    for &(idx, bp) in indexed {
        if idx < n {
            deltas[idx] += bp;
        }
    }
    deltas
}

fn write_dense_targets(result: &mut BumpTargetResult, deltas: &[f64], knots: &[f64]) {
    result.indexed_targets.clear();
    result.targets.clear();
    for (idx, &bp) in deltas.iter().enumerate() {
        if bp.abs() > 0.0 {
            result.indexed_targets.push((idx, bp));
            result.targets.push((knots[idx], bp));
        }
    }
}

/// Calibrate Direct interpolate splits so the live interpolant hits each request.
fn calibrate_native_interpolant<Eval, Target>(
    result: &mut BumpTargetResult,
    knots: &[f64],
    curve_id: &str,
    quantity_at: Eval,
    target_at: Target,
) -> Result<()>
where
    Eval: Fn(&[f64], f64) -> Result<f64>,
    Target: Fn(f64, f64) -> Result<f64>,
{
    if result.interpolate_hits.is_empty() {
        return Ok(());
    }

    // Solve all requests together: correcting one shared pillar must not
    // invalidate a previously accepted tenor. Duplicate requests are additive.
    let mut targets: Vec<(f64, f64)> = Vec::new();
    for hit in &result.interpolate_hits {
        if let Some((_, bump)) = targets.iter_mut().find(|(t, _)| (*t - hit.t).abs() < 1e-12) {
            *bump += hit.requested;
        } else {
            targets.push((hit.t, hit.requested));
        }
    }
    let targets = targets
        .into_iter()
        .map(|(t, bump)| Ok((t, target_at(t, bump)?)))
        .collect::<Result<Vec<_>>>()?;
    let initial = indexed_to_dense(&result.indexed_targets, knots.len());
    let mut active: Vec<usize> = result.indexed_targets.iter().map(|(i, _)| *i).collect();
    active.sort_unstable();
    active.dedup();
    let expand = |params: &[f64]| {
        let mut deltas = vec![0.0; knots.len()];
        for (&index, &value) in active.iter().zip(params) {
            deltas[index] = value;
        }
        deltas
    };
    let mut callback_err: Option<Error> = None;
    let residuals = |params: &[f64], out: &mut [f64]| -> finstack_quant_core::Result<()> {
        let deltas = expand(params);
        for ((t, target), residual) in targets.iter().zip(out) {
            match quantity_at(&deltas, *t) {
                Ok(val) => *residual = val - target,
                Err(err) => {
                    let msg = err.to_string();
                    callback_err = Some(err);
                    return Err(finstack_quant_core::Error::Validation(msg));
                }
            }
        }
        Ok(())
    };
    let initial: Vec<f64> = active.iter().map(|&i| initial[i]).collect();
    let solver = finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver::new(
        INTERPOLANT_CALIBRATE_TOL * 0.1,
        1e-12,
        100,
    )?;
    let solution = match solver.solve_least_squares(residuals, &initial, targets.len()) {
        Ok(solution) => solution,
        Err(err) => return Err(callback_err.unwrap_or_else(|| err.into())),
    };
    if matches!(
        solution.stats.termination_reason,
        finstack_quant_core::math::solver_multi::LmTerminationReason::MaxIterations
            | finstack_quant_core::math::solver_multi::LmTerminationReason::DampingLimit
    ) {
        return Err(Error::Validation(format!(
            "Native interpolant calibration on '{curve_id}' did not converge: {:?} (norm {:.6e})",
            solution.stats.termination_reason, solution.stats.final_residual_norm
        )));
    }
    let deltas = expand(&solution.params);
    // Solver termination alone is not acceptance: check every requested point
    // against the final rebuilt native interpolant, including exact pillars.
    for (t, target) in targets {
        let realized = quantity_at(&deltas, t)?;
        if !realized.is_finite() || (realized - target).abs() > INTERPOLANT_CALIBRATE_TOL {
            return Err(Error::Validation(format!(
                "Native interpolant delivery on '{curve_id}' at t={t:.6} did not converge \
                 (target {target:.12}, realized {realized:.12})"
            )));
        }
    }

    write_dense_targets(result, &deltas, knots);
    Ok(())
}

/// Apply dense per-knot key-rate bumps (bp) to a copy of `base`.
fn preview_key_rate_bumps<C: Bumpable + Clone>(
    base: &C,
    knots: &[f64],
    deltas_bp: &[f64],
) -> Result<C> {
    let mut preview = base.clone();
    for (index, bump_bp) in deltas_bp.iter().copied().enumerate() {
        if bump_bp.abs() <= f64::EPSILON {
            continue;
        }
        let Some(spec) = key_rate_spec(knots, index, bump_bp) else {
            continue;
        };
        preview = preview.apply_bump(spec)?;
    }
    Ok(preview)
}

fn implied_inflation_rate(curve: &InflationCurve, t: f64) -> Result<f64> {
    if t <= 0.0 {
        return Ok(0.0);
    }
    Ok(curve.inflation_rate(0.0, t)?)
}

/// Continuously compounded zero rate `-ln(P_x(t)) / t` of a projection factor
/// curve, the coordinate shocked by forward-curve key-rate bumps.
fn projection_zero_rate(curve: &ForwardCurve, t: f64) -> Result<f64> {
    Ok(finstack_quant_core::math::Compounding::Continuous.rate_from_df(curve.df(t)?, t)?)
}

/// Rebuild every native level on the original grid.
fn rebuild_price_levels(base: &PriceCurve, levels: Vec<f64>) -> Result<PriceCurve> {
    Ok(base.rebuild_with_knots(base.knots().iter().copied().zip(levels))?)
}

/// Price-curve value at `t` after combining each knot level with its dense delta.
fn preview_price_level(
    base: &PriceCurve,
    deltas: &[f64],
    t: f64,
    bump: impl Fn(f64, f64) -> Result<f64>,
) -> Result<f64> {
    let levels = base
        .prices()
        .iter()
        .zip(deltas)
        .map(|(&level, &delta)| bump(level, delta))
        .collect::<Result<_>>()?;
    Ok(rebuild_price_levels(base, levels)?.price(t)?)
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
            let mut result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                &knots,
                match_mode,
                NodeClock::Anniversary {
                    as_of: base_curve.base_date(),
                    day_count: base_curve.day_count(),
                },
                BumpDelivery::Direct,
            )?;
            calibrate_native_interpolant(
                &mut result,
                &knots,
                curve_id.as_str(),
                |d, t| {
                    Ok(preview_key_rate_bumps(base_curve.as_ref(), &knots, d)?
                        .zero_rate(t, finstack_quant_core::math::Compounding::Continuous)?)
                },
                |t, bp| {
                    Ok(base_curve
                        .zero_rate(t, finstack_quant_core::math::Compounding::Continuous)?
                        + bp * 1e-4)
                },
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
            let mut result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                &knots,
                match_mode,
                NodeClock::Anniversary {
                    as_of: base_curve.base_date(),
                    day_count: base_curve.day_count(),
                },
                BumpDelivery::Direct,
            )?;
            calibrate_native_interpolant(
                &mut result,
                &knots,
                curve_id.as_str(),
                |d, t| {
                    projection_zero_rate(
                        &preview_key_rate_bumps(base_curve.as_ref(), &knots, d)?,
                        t,
                    )
                },
                |t, bp| Ok(projection_zero_rate(&base_curve, t)? + bp * 1e-4),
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
                BumpDelivery::SolveToPar,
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
            // The base CPI at t = 0 is fixed, so an interpolated node below the
            // first positive pillar has no pillar pair to deliver it.
            if match_mode == TenorMatchMode::Interpolate
                && let Some(&first) = knots.get(1)
            {
                for (tenor, _) in nodes {
                    let t = if tenor == "0Y" {
                        0.0
                    } else {
                        let parsed =
                            Tenor::parse(tenor).map_err(|e| Error::InvalidTenor(e.to_string()))?;
                        clock.years(&parsed)?.0
                    };
                    if t < first - 1e-12 {
                        return Err(Error::Validation(format!(
                            "Inflation node '{tenor}' ({t:.4}Y) on curve '{curve_id}' lies below \
                             the first positive pillar ({first:.4}Y): the base CPI at t = 0 is \
                             fixed, so the shock cannot be delivered. Use a tenor at or beyond \
                             the first pillar."
                        )));
                    }
                }
            }

            let mut result = resolve_bump_targets(
                curve_id.as_str(),
                nodes,
                &knots,
                match_mode,
                clock,
                BumpDelivery::Direct,
            )?;
            calibrate_native_interpolant(
                &mut result,
                &knots,
                curve_id.as_str(),
                |d, t| {
                    implied_inflation_rate(
                        &preview_key_rate_bumps(base_curve.as_ref(), &knots, d)?,
                        t,
                    )
                },
                |t, bp| Ok(implied_inflation_rate(&base_curve, t)? + bp * 1e-4),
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
    let mut result = resolve_bump_targets(
        curve_id.as_str(),
        nodes,
        &knots,
        match_mode,
        NodeClock::Anniversary {
            as_of: base_curve.base_date(),
            day_count: base_curve.day_count(),
        },
        BumpDelivery::Direct,
    )?;
    calibrate_native_interpolant(
        &mut result,
        &knots,
        curve_id.as_str(),
        |d, t| preview_price_level(&base_curve, d, t, checked_commodity_level),
        |t, pct| checked_commodity_level(base_curve.price(t)?, pct),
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
    let mut result = resolve_bump_targets(
        curve_id.as_str(),
        nodes,
        &knots,
        match_mode,
        NodeClock::Anniversary {
            as_of: base_curve.base_date(),
            day_count: base_curve.day_count(),
        },
        BumpDelivery::Direct,
    )?;

    calibrate_native_interpolant(
        &mut result,
        &knots,
        curve_id.as_str(),
        |deltas, t| preview_price_level(&base_curve, deltas, t, |level, pts| Ok(level + pts)),
        |t, points| Ok(base_curve.price(t)? + points),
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
mod direct_joint_node_tests {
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

    // 30/360, log-linear discount interpolation. Two equal midpoint
    // requests imply the minimum-norm pillar vector (20/3,40/3,20/3).
    #[test]
    fn direct_nodes_sharing_a_pillar_both_deliver() {
        check_nodes(
            &[("2Y", 10.), ("4Y", 10.)],
            &[
                (1., 6.666666666666667),
                (3., 13.333333333333334),
                (5., 6.666666666666667),
            ],
            &[(2., 0.01887400042626751), (4., 0.020581726255672107)],
        );
    }

    #[test]
    fn direct_nodes_keep_zero_guess_pillars_free_for_calibration() {
        check_nodes(
            &[("2Y", 10.), ("30M", 5.)],
            &[(1., 20.)],
            &[(2., 0.01887400042626751), (2.5, 0.017908259048017124)],
        );
    }

    #[test]
    fn direct_zero_node_request_is_a_no_op() {
        check_nodes(&[("2Y", 0.)], &[], &[(2., 0.01787400042626751)]);
    }
}
