//! Curve shock adapters (discount, forward, hazard, inflation, commodity, vol-index).
//!
//! Functions here translate curve-oriented [`OperationSpec`](crate::spec::OperationSpec)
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
        let deltas = min_norm_pillar_bumps(curve_id, &rows, knots.len())?;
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

/// Minimum-norm pillar bumps `x` with `W x = r` for all interpolated nodes at
/// once, `x = Wᵀ(WWᵀ)⁺ r`. Solving jointly sends each pillar once and keeps
/// every node's interpolated delivery exact; summing per-node splits would
/// over-deliver on shared pillars. A single node reduces to the `w·r/Σw²`
/// split. Requests no pillar bump can deliver together (e.g. two different
/// shocks flat-extrapolated onto the same end pillar) are rejected.
fn min_norm_pillar_bumps(curve_id: &str, rows: &[NodeRow], n_knots: usize) -> Result<Vec<f64>> {
    let w = nalgebra::DMatrix::from_fn(rows.len(), n_knots, |i, j| {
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
    let residual = &w * &x - &r;
    let scale = r.amax().max(1.0);
    if residual.amax() > 1e-9 * scale {
        return Err(Error::Validation(format!(
            "Interpolated node shocks on '{curve_id}' at tenors [{}] cannot be delivered \
             together: they resolve onto the same pillars with conflicting sizes",
            rows.iter()
                .map(|row| format!("{:.2}Y", row.t))
                .collect::<Vec<_>>()
                .join(", ")
        )));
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
mod tests {
    use super::*;
    use crate::engine::ScenarioEngine;
    use crate::spec::{OperationSpec, ScenarioSpec};
    use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, PriceCurve, PriceCurveKind,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_statements::types::FinancialModelSpec;
    use time::macros::date;

    fn solve_env(provider: &CachedRecalibrationProvider) -> HazardApplyEnv<'_> {
        HazardApplyEnv {
            provider,
            source_markets: None,
        }
    }

    #[test]
    fn vol_index_parallel_uses_absolute_index_points() {
        let as_of = date!(2025 - 01 - 01);
        let vol_curve = PriceCurve::builder("VIX")
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.5)])
            .build()
            .expect("vol index curve should build");
        let mut market = MarketContext::new()
            .insert(vol_curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "demo",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );

        let scenario = ScenarioSpec {
            id: "vol".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::VolIndexParallelPts {
                curve_id: "VIX".into(),
                points: 1.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        engine.apply(&scenario, &mut ctx).expect("should apply");

        let updated = market
            .get_vol_index_curve("VIX")
            .expect("vol index should exist");
        assert!((updated.price(0.0).unwrap() - 19.5).abs() < 1.0e-12);
        assert!((updated.price(0.25).unwrap() - 21.0).abs() < 1.0e-12);
    }

    #[test]
    fn vol_index_node_updates_explicit_origin() {
        let as_of = date!(2025 - 01 - 01);
        let vol_curve = PriceCurve::builder("VIX")
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.5)])
            .build()
            .expect("vol index curve should build");
        let mut market = MarketContext::new()
            .insert(vol_curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "demo",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };

        let effects = vol_index_node_effects(
            &CurveId::from("VIX"),
            &[("0Y".into(), 1.0)],
            TenorMatchMode::Exact,
            &ctx,
        )
        .expect("front-knot vol-index shock should apply");
        let bumped = effects
            .iter()
            .find_map(|e| match e {
                ScenarioEffect::UpdateCurve(storage) => storage
                    .price()
                    .filter(|curve| curve.kind() == PriceCurveKind::VolIndex)
                    .map(|curve| (**curve).clone()),
                _ => None,
            })
            .expect("vol-index update");
        assert!(
            (bumped.price(0.0).unwrap() - 19.5).abs() < 1e-12,
            "front-knot +1.0 should move spot 18.5 → 19.5, got {}",
            bumped.price(0.0).unwrap()
        );
        assert!((bumped.price(0.0).unwrap() - 19.5).abs() < 1e-12);
    }

    #[test]
    fn curve_shocks_preserve_forward_and_vol_index_metadata() {
        use finstack_quant_core::market_data::term_structures::ForwardCurve;

        let as_of = date!(2025 - 01 - 01);
        let forward = ForwardCurve::builder("USD-SOFR")
            .base_date(as_of)
            .index_tenor(Tenor::quarterly())
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::CubicHermite)
            .extrapolation(ExtrapolationPolicy::Error)
            .fx_policy("preserve-me")
            .knots([
                (0.0, 1.0),
                (0.25, (-0.02_f64 * 0.25).exp()),
                (0.5, (-0.021_f64 * 0.5).exp()),
            ])
            .build()
            .expect("forward curve should build");
        let vol = PriceCurve::builder("VIX")
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots([(0.0, 18.0), (0.25, 20.0), (0.5, 22.0)])
            .build()
            .expect("vol-index curve should build");
        let mut market = MarketContext::new()
            .insert(forward)
            .expect("insert market curve")
            .insert(vol)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "demo",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let scenario = ScenarioSpec {
            id: "metadata".into(),
            name: None,
            description: None,
            operations: vec![
                OperationSpec::CurveNodeBp {
                    curve_kind: CurveKind::Forward,
                    curve_id: "USD-SOFR".into(),
                    discount_curve_id: None,
                    nodes: vec![("3M".into(), 1.0)],
                    match_mode: TenorMatchMode::Exact,
                },
                OperationSpec::VolIndexNodePts {
                    curve_id: "VIX".into(),
                    nodes: vec![("3M".into(), 1.0)],
                    match_mode: TenorMatchMode::Exact,
                },
            ],
            priority: 0,
            resolution_mode: Default::default(),
        };
        let engine = ScenarioEngine::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        engine.apply(&scenario, &mut ctx).expect("should apply");

        let updated_forward = market.get_forward("USD-SOFR").expect("forward exists");
        assert_eq!(updated_forward.index_tenor(), Some(Tenor::quarterly()));
        assert_eq!(updated_forward.day_count(), DayCount::Act365F);
        assert_eq!(updated_forward.interp_style(), InterpStyle::CubicHermite);
        assert_eq!(updated_forward.extrapolation(), ExtrapolationPolicy::Error);
        assert_eq!(updated_forward.fx_policy(), Some("preserve-me"));

        let updated_vol = market.get_vol_index_curve("VIX").expect("vol exists");
        assert_eq!(updated_vol.day_count(), DayCount::Act360);
        assert_eq!(updated_vol.interp_style(), InterpStyle::LogLinear);
        assert_eq!(updated_vol.extrapolation(), ExtrapolationPolicy::Extend);
    }

    #[test]
    fn vol_index_parallel_allows_zero_and_rejects_negative_levels() {
        let as_of = date!(2025 - 01 - 01);
        let vol_curve = PriceCurve::builder("VIX")
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .knots([(0.0, 15.0), (0.25, 16.0), (0.5, 18.0)])
            .build()
            .expect("vol index curve should build");
        let mut market = MarketContext::new()
            .insert(vol_curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "demo",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };

        let curve_id = CurveId::from("VIX");
        assert!(vol_index_parallel_effects(&curve_id, -15.0, &ctx).is_ok());
        assert!(vol_index_parallel_effects(&curve_id, -15.1, &ctx).is_err());
    }

    /// Off-pillar interpolated node bump on a log-linear discount curve
    /// delivers the requested zero shift at the request tenor under the
    /// native interpolant, with no first-order warning.
    #[test]
    fn interpolated_node_bump_on_discount_curve_hits_native_interpolant() {
        let as_of = date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .interp(InterpStyle::LogLinear)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve should build");
        let base_zero = curve
            .zero_rate(3.0, finstack_quant_core::math::Compounding::Continuous)
            .expect("zero_rate");
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };

        let curve_id = CurveId::from("USD-OIS");
        let provider = CachedRecalibrationProvider::default();
        let env = solve_env(&provider);
        let effects = curve_node_effects(
            CurveKind::Discount,
            &curve_id,
            None,
            &[("3Y".into(), 25.0)],
            TenorMatchMode::Interpolate,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect("interpolated discount node bump should apply");

        assert!(
            !effects.iter().any(|e| matches!(
                e,
                ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
            )),
            "direct-shift interpolated discount bump must not warn first-order, got {effects:?}"
        );

        let bumps = effects
            .iter()
            .filter_map(|effect| match effect {
                ScenarioEffect::MarketBump(bump) => Some(bump.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut bumped_market = market.clone();
        for bump in bumps {
            bumped_market = bumped_market
                .bump([bump])
                .expect("apply discount curve bump");
        }
        let bumped = bumped_market
            .get_discount("USD-OIS")
            .expect("discount curve update");
        let delta = bumped
            .zero_rate(3.0, finstack_quant_core::math::Compounding::Continuous)
            .expect("zero_rate")
            - base_zero;
        assert!(
            (delta - 0.0025).abs() < 1e-10,
            "native interpolant should deliver +25 bp at 3Y: got {delta}"
        );
    }

    /// Par-CDS solve-to-par rejects curves that do not carry a lossless replay
    /// recipe; stored display spreads are not sufficient quote provenance.
    #[test]
    fn interpolated_node_bump_on_par_cds_requires_lossless_recipe() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;

        let as_of = date!(2025 - 01 - 01);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
            .build()
            .expect("discount curve should build");
        let hazard = HazardCurve::builder("USD-CDS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots(vec![(1.0, 0.01), (5.0, 0.02)])
            .build()
            .expect("hazard curve should build");
        let mut market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };

        let provider = CachedRecalibrationProvider::default();
        let env = solve_env(&provider);
        let error = curve_node_effects(
            CurveKind::ParCDS,
            &CurveId::from("USD-CDS"),
            None,
            &[("3Y".into(), 10.0)],
            TenorMatchMode::Interpolate,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect_err("display par spreads must not substitute for a replay recipe");

        assert!(error.to_string().contains("no lossless calibration recipe"));
    }

    /// The first-order warning must not fire when no approximation is in
    /// play: exact pillar matches (Σw² = 1) and direct-shift curve kinds
    /// (forward) deliver the shock exactly.
    #[test]
    fn exact_and_direct_shift_node_bumps_do_not_warn_first_order() {
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

        let as_of = date!(2025 - 01 - 01);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve should build");
        let forward = ForwardCurve::builder("USD-SOFR")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.021_f64).exp()),
                (5.0, (-0.022_f64 * 5.0).exp()),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve should build");
        let mut market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };

        let provider = CachedRecalibrationProvider::default();
        let env = solve_env(&provider);
        // Exact pillar hit on a direct-shift discount curve: no approximation.
        let effects = curve_node_effects(
            CurveKind::Discount,
            &CurveId::from("USD-OIS"),
            None,
            &[("5Y".into(), 25.0)],
            TenorMatchMode::Exact,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect("exact discount node bump should apply");
        assert!(
            !effects.iter().any(|e| matches!(
                e,
                ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
            )),
            "exact pillar bump must not warn first-order"
        );

        // Off-pillar interpolated bump on a direct-shift (forward) curve: the
        // 1/Σw² correction is exact there, so no warning either.
        let effects = curve_node_effects(
            CurveKind::Forward,
            &CurveId::from("USD-SOFR"),
            None,
            &[("3Y".into(), 25.0)],
            TenorMatchMode::Interpolate,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect("interpolated forward node bump should apply");
        assert!(
            !effects.iter().any(|e| matches!(
                e,
                ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
            )),
            "direct-shift interpolated bump must not warn first-order"
        );
    }

    fn wti_price_curve(as_of: finstack_quant_core::dates::Date) -> PriceCurve {
        PriceCurve::builder("WTI")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, 70.0), (1.0, 72.0), (5.0, 75.0)])
            .build()
            .expect("WTI price curve should build")
    }

    #[test]
    fn commodity_parallel_percent_moves_every_knot_and_spot() {
        let as_of = date!(2025 - 01 - 01);
        let mut market = MarketContext::new()
            .insert(wti_price_curve(as_of))
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let engine = ScenarioEngine::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        engine
            .apply(
                &ScenarioSpec {
                    id: "commodity_parallel".into(),
                    name: None,
                    description: None,
                    operations: vec![OperationSpec::CommodityCurveParallelPct {
                        curve_id: "WTI".into(),
                        pct: 10.0,
                    }],
                    priority: 0,
                    resolution_mode: Default::default(),
                },
                &mut ctx,
            )
            .expect("parallel applies");

        let bumped = market.get_price_curve("WTI").expect("price curve");
        assert!((bumped.price(0.0).unwrap() - 77.0).abs() < 1e-12);
        for (t, expected) in [(0.0, 77.0), (1.0, 79.2), (5.0, 82.5)] {
            assert!(
                (bumped.price(t).unwrap() - expected).abs() < 1e-12,
                "price({t}) should be {expected}, got {}",
                bumped.price(t).unwrap()
            );
        }
    }

    #[test]
    fn commodity_exact_node_percent_moves_only_that_pillar() {
        let as_of = date!(2025 - 01 - 01);
        let mut market = MarketContext::new()
            .insert(wti_price_curve(as_of))
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        let effects = commodity_curve_node_pct_effects(
            &CurveId::from("WTI"),
            &[("1Y".into(), -120.0)],
            TenorMatchMode::Exact,
            ctx.market,
        )
        .expect("exact commodity node bump should apply");
        let bumped = effects
            .iter()
            .find_map(|e| match e {
                ScenarioEffect::UpdateCurve(storage) => storage.price().map(|c| (**c).clone()),
                _ => None,
            })
            .expect("price curve update");
        assert!((bumped.price(1.0).unwrap() + 14.4).abs() < 1e-12);
        assert!((bumped.price(0.0).unwrap() - 70.0).abs() < 1e-12);
        assert!((bumped.price(5.0).unwrap() - 75.0).abs() < 1e-12);
    }

    #[test]
    fn commodity_interpolated_node_hits_native_price_percent() {
        let as_of = date!(2025 - 01 - 01);
        let curve = wti_price_curve(as_of);
        let base_px = curve.price(3.0).unwrap();
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        let effects = commodity_curve_node_pct_effects(
            &CurveId::from("WTI"),
            &[("3Y".into(), 10.0)],
            TenorMatchMode::Interpolate,
            ctx.market,
        )
        .expect("interpolated commodity node bump should apply");
        let bumped = effects
            .iter()
            .find_map(|e| match e {
                ScenarioEffect::UpdateCurve(storage) => storage.price().map(|c| (**c).clone()),
                _ => None,
            })
            .expect("price curve update");
        let expected = base_px * 1.10;
        assert!(
            (bumped.price(3.0).unwrap() - expected).abs() < 1e-10,
            "price(3Y) should move +10%: got {} expected {expected}",
            bumped.price(3.0).unwrap()
        );
    }

    #[test]
    fn commodity_relative_shock_handles_exact_zero_and_underflow() {
        assert_eq!(checked_commodity_level(70.0, -100.0).unwrap(), 0.0);
        assert!(checked_commodity_level(f64::from_bits(1), -99.0).is_err());
        assert!(checked_commodity_level(70.0, f64::from_bits(1)).is_err());
        assert!(checked_commodity_level(f64::MAX, 100.0).is_err());
    }

    /// Solve-to-par quote-space pillar bumps for 30/360 pillars 1Y/3Y/5Y.
    fn par_cds_pillar_bumps(nodes: &[(&str, f64)]) -> (Vec<(f64, f64)>, usize) {
        let nodes: Vec<(String, f64)> = nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect();
        let result = resolve_bump_targets(
            "USD-CDS",
            &nodes,
            &[1.0, 3.0, 5.0],
            TenorMatchMode::Interpolate,
            NodeClock::Anniversary {
                as_of: date!(2025 - 01 - 01),
                day_count: DayCount::Thirty360,
            },
            BumpDelivery::SolveToPar,
        )
        .expect("targets resolve");
        let first_order = result
            .warnings
            .iter()
            .filter(|w| matches!(w, Warning::InterpolatedNodeBumpFirstOrder { .. }))
            .count();
        (result.targets, first_order)
    }

    fn assert_pillar_bumps(seen: &[(f64, f64)], expected: &[(f64, f64)]) {
        assert_eq!(
            seen.len(),
            expected.len(),
            "seen {seen:?}, expected {expected:?}"
        );
        for ((t, bp), (et, ebp)) in seen.iter().zip(expected) {
            assert!(
                (t - et).abs() < 1e-12 && (bp - ebp).abs() < 1e-9,
                "seen {seen:?}, expected {expected:?}"
            );
        }
    }

    /// Two off-pillar nodes sharing the 3Y pillar: minimise a²+b²+c² subject
    /// to (a+b)/2 = 10 and (b+c)/2 = 10 → a = c = 20/3, b = 40/3. Each pillar
    /// is sent once (the hazard replay rejects duplicate quote targets).
    #[test]
    fn par_cds_interpolated_nodes_share_pillars_by_joint_min_norm_solve() {
        let (seen, first_order) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", 10.0)]);
        assert_pillar_bumps(
            &seen,
            &[(1.0, 20.0 / 3.0), (3.0, 40.0 / 3.0), (5.0, 20.0 / 3.0)],
        );
        assert_eq!(
            first_order, 2,
            "one first-order warning per off-pillar node"
        );
    }

    /// On-pillar nodes bump only their own pillars; the zero 1Y bump is dropped.
    #[test]
    fn par_cds_on_pillar_interpolated_nodes_send_only_their_pillars() {
        let (seen, first_order) = par_cds_pillar_bumps(&[("3Y", 10.0), ("5Y", 10.0)]);
        assert_pillar_bumps(&seen, &[(3.0, 10.0), (5.0, 10.0)]);
        assert_eq!(first_order, 0, "on-pillar nodes are not interpolated");
    }

    /// A single off-pillar node keeps the 1/Σw² split: 2Y at weights ½/½
    /// puts the full 10 bp on both 1Y and 3Y.
    #[test]
    fn par_cds_single_interpolated_node_keeps_min_norm_split() {
        let (seen, first_order) = par_cds_pillar_bumps(&[("2Y", 10.0)]);
        assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0)]);
        assert_eq!(first_order, 1);

        // Weights ¾/¼ at 1.5Y: x = w·r/Σw² = (0.75, 0.25)·10/0.625.
        let (seen, _) = par_cds_pillar_bumps(&[("18M", 10.0)]);
        assert_pillar_bumps(&seen, &[(1.0, 12.0), (3.0, 4.0)]);
    }

    /// A twist through the shared 3Y pillar leaves it untouched:
    /// (a+b)/2 = 10, (b+c)/2 = -10 → a = 20, b = 0 (dropped), c = -20.
    #[test]
    fn par_cds_interpolated_twist_drops_the_shared_pillar() {
        let (seen, _) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", -10.0)]);
        assert_pillar_bumps(&seen, &[(1.0, 20.0), (5.0, -20.0)]);
    }

    /// Flat-extrapolated nodes beyond 5Y all land on the 5Y pillar: equal
    /// sizes are delivered once, conflicting sizes cannot be and are rejected.
    #[test]
    fn par_cds_extrapolated_nodes_on_one_pillar_must_agree() {
        let (seen, _) = par_cds_pillar_bumps(&[("6Y", 10.0), ("7Y", 10.0)]);
        assert_pillar_bumps(&seen, &[(5.0, 10.0)]);

        let nodes = vec![("6Y".to_string(), 10.0), ("7Y".to_string(), 20.0)];
        let err = resolve_bump_targets(
            "USD-CDS",
            &nodes,
            &[1.0, 3.0, 5.0],
            TenorMatchMode::Interpolate,
            NodeClock::Anniversary {
                as_of: date!(2025 - 01 - 01),
                day_count: DayCount::Thirty360,
            },
            BumpDelivery::SolveToPar,
        )
        .err()
        .expect("conflicting shocks on one pillar must be rejected");
        assert!(
            err.to_string().contains("cannot be delivered together"),
            "{err}"
        );
    }
}

#[cfg(test)]
mod direct_joint_node_tests {
    use super::*;
    use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    /// Apply Interpolate node shocks to a 30/360 log-linear discount curve
    /// with pillars 1Y/3Y/5Y and return the realized zero-rate move (bp) at
    /// each node tenor.
    fn delivered_bp(nodes: &[(&str, f64, f64)]) -> Vec<f64> {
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
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of,
        };
        let provider = CachedRecalibrationProvider::default();
        let env = HazardApplyEnv {
            provider: &provider,
            source_markets: None,
        };
        let spec: Vec<(String, f64)> = nodes.iter().map(|(t, bp, _)| ((*t).into(), *bp)).collect();
        let effects = curve_node_effects(
            CurveKind::Discount,
            &CurveId::from("USD-OIS"),
            None,
            &spec,
            TenorMatchMode::Interpolate,
            &CurveApplyCtx::new(&ctx, &env),
        )
        .expect("interpolated discount node bumps should apply");
        let mut bumped = market.clone();
        for effect in effects {
            if let ScenarioEffect::MarketBump(bump) = effect {
                bumped = bumped.bump([bump]).expect("apply bump");
            }
        }
        let base = market.get_discount("USD-OIS").expect("base curve");
        let after = bumped.get_discount("USD-OIS").expect("bumped curve");
        nodes
            .iter()
            .map(|(_, _, t)| {
                (after.zero_rate(*t, Compounding::Continuous).expect("zero")
                    - base.zero_rate(*t, Compounding::Continuous).expect("zero"))
                    * 1e4
            })
            .collect()
    }

    /// Two nodes sharing the 3Y pillar are both delivered on the native interpolant.
    #[test]
    fn direct_nodes_sharing_a_pillar_both_deliver() {
        let seen = delivered_bp(&[("2Y", 10.0, 2.0), ("4Y", 10.0, 4.0)]);
        for bp in seen {
            assert!((bp - 10.0).abs() < 1e-8, "{bp}");
        }
    }

    /// 2Y = 10, 30M = 5 between 1Y and 3Y: the linear min-norm guess is
    /// (20, 0), but the log-linear interpolant still needs the 3Y pillar free.
    #[test]
    fn direct_nodes_keep_zero_guess_pillars_free_for_calibration() {
        let seen = delivered_bp(&[("2Y", 10.0, 2.0), ("30M", 5.0, 2.5)]);
        assert!((seen[0] - 10.0).abs() < 1e-8, "{seen:?}");
        assert!((seen[1] - 5.0).abs() < 1e-8, "{seen:?}");
    }

    /// An all-zero interpolated request is a no-op, not a calibration failure.
    #[test]
    fn direct_zero_node_request_is_a_no_op() {
        let seen = delivered_bp(&[("2Y", 0.0, 2.0)]);
        assert!(seen[0].abs() < 1e-12, "{seen:?}");
    }
}
