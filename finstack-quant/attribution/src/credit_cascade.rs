//! Per-issuer credit-factor cascade for waterfall and parallel.
//!
//! Builds an ordered cascade `(generic / level_0 / ... / level_{L-1} / adder)`
//! of incremental synthetic spread shifts (in bp) that, applied per-issuer to
//! the instrument's hazard curves, decomposes the credit P&L into hierarchy
//! components.
//!
//! Single-instrument scope mirrors the linear CS01 path: the instrument's
//! issuer is read from `attributes().get_meta("credit::issuer_id")`, and the
//! per-issuer ΔS_i is synthesized by feeding `S_t0=0, S_t1=ΔS_i` to
//! `decompose_levels`, with `Δgeneric=0`.  Because `Σ_step (β·ΔF) + Δadder ≡
//! ΔS_i` by linearity of `decompose_period`, the cascade telescopes back to a
//! parallel ΔS_i shift on every credit curve.
//!
//! To preserve `credit_curves_pnl` *byte-identically* against the no-model
//! single-step in the presence of non-parallel hazard curve moves, a final
//! `CurveShape` step swaps the running hazard curves for the T1 hazard curves
//! wholesale. The `Adder` step is a parallel `Δadder_i` bp bump like the
//! other steps; the residual tenor structure of a non-parallel move lands in
//! `curve_shape_pnl`, not in the adder.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::metrics_based::shifts::{
    measure_par_spread_shift_bp, measure_scalar_native_amount_diff,
};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, IssuerId};
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, IssuerBetaRow};
use finstack_quant_factor::{CREDIT_GENERIC_FACTOR_ID, ISSUER_ID_META_KEY, bucket_factor_id};

use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
    provider_missing,
};
use serde::{Deserialize, Serialize};

/// Options controlling the credit-factor detail emitted by attribution.
///
/// Defaults: per-issuer adder breakdown OFF (large-portfolio payload control);
/// per-bucket breakdown ON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct CreditFactorDetailOptions {
    /// When true, populate `CreditFactorAttribution.adder_pnl_by_issuer`.
    /// Defaults to `false` to keep payload small for big portfolios.
    pub include_per_issuer_adder: bool,
    /// When true, populate `LevelPnl.by_bucket` for every level. When false,
    /// only `LevelPnl.total` is populated. Defaults to `true`.
    pub include_per_bucket_breakdown: bool,
}

impl CreditFactorDetailOptions {
    /// The default options: per-issuer adder breakdown off, per-bucket
    /// breakdown on.
    pub const DEFAULT: Self = Self {
        include_per_issuer_adder: false,
        include_per_bucket_breakdown: true,
    };
}

impl Default for CreditFactorDetailOptions {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Stable, deterministic identifier for a [`CreditFactorModel`].
///
/// Defined as `"{as_of}/{fnv1a64(serde_json::to_string(model))}"` (16-char
/// lowercase hex). The model is serialized via `serde_json` (which uses
/// `BTreeMap`-stable order) so two byte-identical models produce the same id.
///
/// FNV-1a is used to avoid a new external crypto dependency; the id is for
/// traceability, not security.
///
/// # Arguments
///
/// * `model` - Calibrated credit-factor model whose valuation date and stable
///   serialized contents determine the traceability identifier.
///
/// # Errors
///
/// Returns `Error::Internal` if the model fails to serialize.
pub(crate) fn credit_factor_model_id(model: &CreditFactorModel) -> Result<String> {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let json = serde_json::to_string(model).map_err(|error| {
        finstack_quant_core::Error::Internal(format!(
            "credit factor model did not serialize: {error}"
        ))
    })?;
    let mut hash: u64 = FNV_OFFSET;
    for b in json.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    Ok(format!("{}/{:016x}", model.as_of, hash))
}

/// Threshold above which an adder step's absolute P&L is considered large
/// enough to warrant a `tracing::warn!`. Expressed as a fraction of the
/// total credit P&L (sum of |generic| + Σ|level| + |adder|).
///
/// A large adder magnitude indicates issuer-specific spread moves the
/// hierarchy factors could not explain; non-parallel shape lands in the
/// separate `CurveShape` step (see module-level docs).
pub(crate) const ADDER_MAGNITUDE_WARN_RATIO: f64 = 0.05;

/// Minimum factor-series/par-spread scale ratio treated as a unit
/// mismatch. Scalar factor series ([`MarketScalar::unitless`]) are consumed
/// directly as basis points; a percent-quoted series (e.g. `3.25` → `3.50`
/// meaning 25bp) under-reads its move 100× and the idiosyncratic adder
/// silently absorbs the difference. When a nonzero factor move is at least
/// this many times smaller than the nonzero par-spread move it is meant to
/// explain, a loud diagnostic is surfaced.
///
/// This is a warning, not a hard `Error::Validation`: a genuine idiosyncratic
/// blowout on a quiet index day (series Δ ≈ 0.2bp while the issuer gaps 25bp)
/// is numerically indistinguishable from a unit mismatch, so refusing to run
/// would reject correct attributions. The note lands in the attribution's
/// `meta.notes` on every method, alongside a `tracing::warn!`.
///
/// [`MarketScalar::unitless`]: finstack_quant_core::market_data::scalars::MarketScalar::unitless
pub(crate) const FACTOR_UNIT_MISMATCH_RATIO: f64 = 99.0;

/// What kind of cascade step a single bump represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreditStepKind {
    /// Generic / PC factor: bp = β_PC × ΔF_PC.
    Generic,
    /// Hierarchy level k: bp = β_level_k × ΔF_level_k(g_i^k).
    Level(usize),
    /// Per-issuer adder — the **parallel** issuer-idiosyncratic move. The bump
    /// value is `Δadder_i` bp and the step applies a parallel hazard-curve
    /// bump, exactly like Generic / Level.
    Adder,
    /// Curve-shape / term-structure residual. Captures the **non-parallel**
    /// part of the hazard-curve move (steepening, twist) — everything the
    /// parallel Generic / Level / Adder bumps cannot explain. The step snaps
    /// the running hazard curves to their T1 state, so the cascade end-state
    /// matches the no-model single Credit step exactly and `Σ steps ≡ total`
    /// still holds. Absorbed into `Adder` this would mislabel curve-shape
    /// risk as issuer-idiosyncratic.
    CurveShape,
}

/// One step in the credit cascade.
#[derive(Debug, Clone)]
pub(crate) struct CreditCascadeStep {
    /// Step kind.
    pub kind: CreditStepKind,
    /// Human-readable label, e.g. `"credit::generic"`, `"credit::rating"`,
    /// `"credit::adder"`.
    pub label: String,
    /// Per-issuer synthetic spread shift in basis points to apply at this step.
    /// For the `Adder` step this is the Δadder bp; the running market is also
    /// snapped to T1 hazard at the end of that step.
    pub delta_bp: f64,
}

/// Planned cascade for a single instrument's credit P&L.
#[derive(Debug, Clone)]
pub(crate) struct CreditCascade {
    /// Resolved issuer id (from instrument attributes).
    pub issuer_id: IssuerId,
    /// The issuer's row in the model's `issuer_betas`.
    pub issuer_row: IssuerBetaRow,
    /// Hazard curve ids the instrument depends on.
    pub hazard_curve_ids: Vec<CurveId>,
    /// Discount curve id used to re-bootstrap the hazard curves when applying a
    /// par-spread cascade step (`shift_credit_curves_par_spread`). `None` when
    /// the instrument declares no discount curve — the par-spread bump then
    /// degrades to a direct hazard-rate shift.
    pub discount_curve_id: Option<CurveId>,
    /// Ordered cascade steps: generic, then one per hierarchy level, then adder.
    pub steps: Vec<CreditCascadeStep>,
    /// Level names (one per hierarchy dimension), used to build
    /// `LevelPnl.level_name` and as parallel-factor labels.
    pub level_names: Vec<String>,
}

impl CreditCascade {
    /// Each step paired with the cumulative parallel bp applied through it.
    ///
    /// Par-spread re-bootstrap bumps do not compose under chaining, so every
    /// step's market is one bump of the cumulative bp from a fixed credit base.
    /// The curve-shape step adds no bp of its own.
    pub(crate) fn steps_with_cumulative_bp(&self) -> Vec<(&CreditCascadeStep, f64)> {
        let mut running_bp = 0.0_f64;
        self.steps
            .iter()
            .map(|step| {
                if !matches!(step.kind, CreditStepKind::CurveShape) {
                    running_bp += step.delta_bp;
                }
                (step, running_bp)
            })
            .collect()
    }

    /// Where the spread steps start: `credit_base` with the opening quotes
    /// replayed on its (closing) dependency curves and no spread move.
    ///
    /// The replay alone moves the hazard curves when rates moved. Telescoping
    /// the steps from this market keeps that effect out of the first step;
    /// callers add it to the curve-shape step, so the steps still sum to
    /// `credit_curves_pnl`.
    pub(crate) fn replay_base_market(
        &self,
        source_market: &MarketContext,
        credit_base: &MarketContext,
        provider: &dyn RecalibrationProvider,
    ) -> Result<MarketContext> {
        shift_credit_curves_par_spread(
            source_market,
            credit_base,
            &self.hazard_curve_ids,
            self.discount_curve_id.as_ref(),
            0.0,
            provider,
        )
    }

    /// Position of the curve-shape step, which absorbs the residual between
    /// the parallel steps and the closing curves.
    pub(crate) fn curve_shape_index(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|step| matches!(step.kind, CreditStepKind::CurveShape))
    }

    /// End-state market of one step, built from `credit_base` (T₀ hazard).
    ///
    /// Generic, level and adder steps apply one parallel par-spread bump of
    /// `cumulative_bp`. The curve-shape step snaps the hazard curves to T₁,
    /// absorbing the non-parallel residual so `Σ steps ≡ credit_curves_pnl`.
    pub(crate) fn step_market(
        &self,
        step: &CreditCascadeStep,
        cumulative_bp: f64,
        source_market: &MarketContext,
        credit_base: &MarketContext,
        market_t1: &MarketContext,
        provider: &dyn RecalibrationProvider,
    ) -> Result<MarketContext> {
        match step.kind {
            CreditStepKind::CurveShape => {
                snap_hazard_to_t1(credit_base, market_t1, &self.hazard_curve_ids)
            }
            CreditStepKind::Generic | CreditStepKind::Level(_) | CreditStepKind::Adder => {
                shift_credit_curves_par_spread(
                    source_market,
                    credit_base,
                    &self.hazard_curve_ids,
                    self.discount_curve_id.as_ref(),
                    cumulative_bp,
                    provider,
                )
            }
        }
    }
}

/// Record why a supplied credit-factor model produced no cascade.
fn not_planned(
    notes: &mut Vec<String>,
    instrument_id: &str,
    reason: &str,
) -> Result<Option<CreditCascade>> {
    tracing::warn!(instrument_id, reason, "credit cascade could not be planned");
    notes.push(format!(
        "credit_factor_model supplied but {instrument_id} {reason}; credit_factor_detail omitted"
    ));
    Ok(None)
}

/// The instrument's `credit::issuer_id` tag with its row in `model`.
///
/// `None` when the instrument carries no issuer tag; the row is `None` when
/// the tagged issuer is not mapped in the model.
pub(crate) fn resolve_issuer<'m>(
    model: &'m CreditFactorModel,
    instrument: &dyn Instrument,
) -> Option<(IssuerId, Option<&'m IssuerBetaRow>)> {
    let issuer_id = IssuerId::new(instrument.attributes().get_meta(ISSUER_ID_META_KEY)?);
    let row = model
        .issuer_betas
        .binary_search_by(|row| row.issuer_id.cmp(&issuer_id))
        .map(|i| &model.issuer_betas[i])
        .ok();
    Some((issuer_id, row))
}

fn cascade_step(kind: CreditStepKind, name: &str, delta_bp: f64) -> CreditCascadeStep {
    CreditCascadeStep {
        kind,
        label: format!("credit::{name}"),
        delta_bp,
    }
}

/// Single-instrument bucket map for one issuer/level.
pub(crate) fn single_issuer_by_bucket(
    model: &CreditFactorModel,
    row: &IssuerBetaRow,
    level_index: usize,
    total: Money,
    include: bool,
) -> BTreeMap<String, Money> {
    if !include {
        return BTreeMap::new();
    }
    model
        .hierarchy
        .bucket_path(&row.tags, level_index)
        .map(|bucket| BTreeMap::from([(bucket, total)]))
        .unwrap_or_default()
}

/// Fill the `CurveShape` step with the residual needed for exact reconciliation.
pub(crate) fn apply_curve_shape_residual(
    step_pnls: &mut [Money],
    steps: &[CreditCascadeStep],
    credit_total: Money,
) -> Result<()> {
    debug_assert_eq!(step_pnls.len(), steps.len());
    let parallel_sum: f64 = step_pnls
        .iter()
        .zip(steps.iter())
        .filter(|(_, step)| !matches!(step.kind, CreditStepKind::CurveShape))
        .map(|(pnl, _)| pnl.amount())
        .sum();
    let curve_shape = Money::new(
        credit_total.amount() - parallel_sum,
        credit_total.currency(),
    )?;
    for (pnl, step) in step_pnls.iter_mut().zip(steps.iter()) {
        if matches!(step.kind, CreditStepKind::CurveShape) {
            *pnl = curve_shape;
        }
    }
    Ok(())
}

/// Plan a credit cascade for one instrument.
///
/// Returns `Ok(None)`, with the reason in `notes`, when no cascade can be
/// planned: instrument has no
/// `credit::issuer_id` attribute, the issuer is not in the model's
/// `issuer_betas`, the instrument has no hazard curve dependencies, or none of
/// the hazard curves can be measured (missing curves on either side).
///
/// # Multi-curve averaging
///
/// When the instrument has multiple hazard curves for the same issuer, the
/// cascade uses the simple average ΔS across curves (in bp). This is exact for
/// single-curve issuers and an approximation otherwise; all curves are shifted
/// by the same bp at each step. The final `CurveShape` step's snap-to-T1
/// absorbs any residual curve-shape differences so reconciliation remains
/// exact, but the split between level-k and Adder for multi-curve divergent
/// moves is approximate.
pub(crate) fn plan_credit_cascade(
    model: &CreditFactorModel,
    instrument: &Arc<dyn Instrument>,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    notes: &mut Vec<String>,
) -> Result<Option<CreditCascade>> {
    let Some((issuer_id, issuer_row)) = resolve_issuer(model, instrument.as_ref()) else {
        return not_planned(notes, instrument.id(), "carries no credit::issuer_id tag");
    };
    let Some(issuer_row) = issuer_row else {
        return not_planned(
            notes,
            instrument.id(),
            &format!("has issuer {issuer_id}, which is not in CreditFactorModel.issuer_betas"),
        );
    };

    // Resolve hazard + discount curves from the instrument's market dependencies.
    let market_deps = crate::pnl_support::attribution_dependencies(instrument.as_ref(), market_t0)?;
    let credit_curves: Vec<CurveId> = market_deps.curves.credit_curves.to_vec();
    if credit_curves.is_empty() {
        return not_planned(notes, instrument.id(), "declares no hazard curves");
    }
    let discount_curve_id: Option<CurveId> = market_deps.curves.discount_curves.first().cloned();

    // Measure the average **par CDS spread** ΔS_i across the issuer's hazard
    // curves (in bp). The cascade is par-spread-consistent: this
    // `measure_par_spread_shift` pairs with `shift_credit_curves_par_spread`,
    // which the cascade reprice path and the credit-detail CS01 both apply — so
    // step `delta_bp` and CS01 share units (par CDS spread bp) and reconcile to
    // the par-spread `credit_curves_pnl`.
    let mut total_shift_bp = 0.0;
    let mut count = 0usize;
    for curve_id in &credit_curves {
        if let Some(shift) = crate::pnl_support::measured_unless_missing(
            measure_par_spread_shift_bp(curve_id.as_str(), market_t0, market_t1),
        )? {
            total_shift_bp += shift;
            count += 1;
        }
    }
    if count == 0 {
        return not_planned(
            notes,
            instrument.id(),
            "has no hazard curve measurable in both markets",
        );
    }
    let ds_i = total_shift_bp / count as f64;

    let level_names = model.level_names();
    let mut scalar_level_moves: Vec<(String, Option<f64>)> =
        Vec::with_capacity(model.hierarchy.levels.len());
    for k in 0..model.hierarchy.levels.len() {
        let factor_id = bucket_factor_id(&model.hierarchy, &issuer_row.tags, k)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "issuer {issuer_id} has no credit factor at level {k}"
                ))
            })?
            .to_string();
        let move_bp = factor_move_bp(&factor_id, market_t0, market_t1);
        scalar_level_moves.push((factor_id, move_bp));
    }

    let generic_move = factor_move_bp(&model.generic_factor.series_id, market_t0, market_t1)
        .or_else(|| factor_move_bp(CREDIT_GENERIC_FACTOR_ID, market_t0, market_t1));
    let has_scalar_factor_moves =
        generic_move.is_some() || scalar_level_moves.iter().any(|(_, m)| m.is_some());

    // Unit-coherence guard: scalar series are consumed as bp with
    // no unit tag, so a percent-quoted series silently under-reads its factor
    // move ~100× and the adder absorbs the residual. Flag any observed
    // nonzero factor move that is ≥ FACTOR_UNIT_MISMATCH_RATIO× smaller than
    // the nonzero par-spread move it should explain. Surfaced as a loud note
    // + tracing::warn rather than a hard error — see the constant's docs for
    // why refusing outright would reject genuine idiosyncratic blowouts.
    {
        let mut check_unit_coherence = |factor_id: &str, move_bp: Option<f64>| {
            let Some(mv) = move_bp else { return };
            if mv != 0.0 && ds_i != 0.0 && mv.abs() * FACTOR_UNIT_MISMATCH_RATIO <= ds_i.abs() {
                let msg = format!(
                    "credit factor series '{factor_id}' moved {mv:.6} while issuer \
                     '{issuer_id}' par spread moved {ds_i:.4}bp — a ≥{FACTOR_UNIT_MISMATCH_RATIO:.0}× \
                     scale mismatch. Factor series are consumed as basis points; a percent- \
                     or decimal-quoted series under-reads its move and the idiosyncratic \
                     adder silently absorbs the difference. Verify the series' units \
                     (or accept if the issuer move is genuinely idiosyncratic)."
                );
                tracing::warn!(
                    factor_id,
                    factor_move = mv,
                    par_spread_move_bp = ds_i,
                    threshold = FACTOR_UNIT_MISMATCH_RATIO,
                    "credit cascade factor-series/par-spread unit scale mismatch"
                );
                notes.push(msg);
            }
        };
        check_unit_coherence(&model.generic_factor.series_id, generic_move);
        for (factor_id, move_bp) in &scalar_level_moves {
            check_unit_coherence(factor_id, *move_bp);
        }
    }
    let (mut steps, explained_bp) = if has_scalar_factor_moves {
        let mut steps: Vec<CreditCascadeStep> =
            Vec::with_capacity(model.hierarchy.levels.len() + 2);
        let mut explained_bp = 0.0;
        // `S_i = β_PC·F_PC + Σ_k β_k·F_level_k + adder_i`, so each scalar
        // factor move is scaled by the issuer's beta (matching
        // `CreditStepKind`'s `bp = β × ΔF`).
        let beta_pc = issuer_row.betas.pc;
        let level_betas = &issuer_row.betas.levels;
        let mut append_factor = |factor_id: &str, steps: &mut Vec<CreditCascadeStep>| {
            if factor_id == model.generic_factor.series_id || factor_id == CREDIT_GENERIC_FACTOR_ID
            {
                let generic_bp = beta_pc * generic_move.unwrap_or(0.0);
                explained_bp += generic_bp;
                steps.push(cascade_step(CreditStepKind::Generic, "generic", generic_bp));
                return true;
            }
            for (k, (level_factor_id, move_bp)) in scalar_level_moves.iter().enumerate() {
                if factor_id == level_factor_id {
                    let beta_k = level_betas[k];
                    let level_bp = beta_k * move_bp.unwrap_or(0.0);
                    explained_bp += level_bp;
                    steps.push(cascade_step(
                        CreditStepKind::Level(k),
                        &level_names[k],
                        level_bp,
                    ));
                    return true;
                }
            }
            false
        };

        let mut matched_config_factor = false;
        // Model validation establishes a unique, ordered covariance axis.
        for factor in &model.config.factors {
            matched_config_factor |= append_factor(factor.id.as_str(), &mut steps);
        }
        if !matched_config_factor {
            append_factor(CREDIT_GENERIC_FACTOR_ID, &mut steps);
            for (factor_id, _) in &scalar_level_moves {
                append_factor(factor_id, &mut steps);
            }
        }
        (steps, explained_bp)
    } else {
        // No observed factor-series moves: none of ΔS_i is identifiably
        // systematic, so the entire move is the idiosyncratic adder.
        let mut steps = vec![cascade_step(CreditStepKind::Generic, "generic", 0.0)];
        steps.extend(
            level_names
                .iter()
                .enumerate()
                .map(|(k, name)| cascade_step(CreditStepKind::Level(k), name, 0.0)),
        );
        (steps, 0.0)
    };
    steps.push(cascade_step(
        CreditStepKind::Adder,
        "adder",
        ds_i - explained_bp,
    ));
    steps.push(cascade_step(CreditStepKind::CurveShape, "curve_shape", 0.0));

    Ok(Some(CreditCascade {
        issuer_id,
        issuer_row: issuer_row.clone(),
        hazard_curve_ids: credit_curves,
        discount_curve_id,
        steps,
        level_names,
    }))
}

/// Absolute move of a factor series between the two markets, read as bp.
///
/// `None` when the series is absent from either market or the two values
/// are not comparable (a unitless value against a price, or prices in
/// different currencies).
fn factor_move_bp(
    factor_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Option<f64> {
    measure_scalar_native_amount_diff(factor_id, market_t0, market_t1).ok()
}

/// Apply a parallel **par CDS spread** shift (in bp) to every hazard curve in
/// `curve_ids` from `source_market` into `target_market`, returning a new
/// market with the shifted curves.
///
/// Every curve is first replayed unchanged against the target dependency
/// market and then bumped from that replayed center. Direct hazard-intensity
/// shifts are intentionally not a fallback for this quote-space attribution
/// operation.
///
/// Used by the credit-factor cascade so the per-issuer step `delta_bp`, the
/// credit-detail CS01, and `credit_curves_pnl` are all expressed in the same
/// par CDS spread basis.
pub(crate) fn shift_credit_curves_par_spread(
    source_market: &MarketContext,
    target_market: &MarketContext,
    curve_ids: &[CurveId],
    discount_id: Option<&CurveId>,
    delta_bp: f64,
    provider: &dyn RecalibrationProvider,
) -> Result<MarketContext> {
    let mut new_market = target_market.clone();
    let discount_id = discount_id
        .cloned()
        .ok_or_else(|| provider_missing("attribution credit replay"))?;
    let source_market = Arc::new(source_market.clone());
    for curve_id in curve_ids {
        let Ok(source_hazard) = source_market.get_hazard(curve_id.as_str()) else {
            continue;
        };
        let target = Arc::new(new_market.clone());
        let replayed = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: source_hazard,
            source_market: Arc::clone(&source_market),
            target_market: Arc::clone(&target),
            discount_curve_id: discount_id.clone(),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::DependencyMarketReplay,
        })?;
        new_market.insert_mut(replayed.as_ref().clone())?;
        if delta_bp == 0.0 {
            continue;
        }
        let replay_market = Arc::new(new_market.clone());
        let bumped = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: replayed,
            source_market: Arc::clone(&replay_market),
            target_market: replay_market,
            discount_curve_id: discount_id.clone(),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(delta_bp)),
        })?;
        new_market.insert_mut(bumped.as_ref().clone())?;
    }
    Ok(new_market)
}

/// Replace the running market's hazard curves (for `curve_ids`) with the T1
/// hazard curves from `market_t1`. Used at the Adder step so end-state matches
/// the no-model single-Credit-step result.
pub(crate) fn snap_hazard_to_t1(
    base_market: &MarketContext,
    market_t1: &MarketContext,
    curve_ids: &[CurveId],
) -> Result<MarketContext> {
    let mut new_market = base_market.clone();
    for curve_id in curve_ids {
        if let Ok(curve_t1) = market_t1.get_hazard(curve_id.as_str()) {
            new_market.insert_mut((*curve_t1).clone())?;
        }
    }
    Ok(new_market)
}

/// Build a `CreditFactorAttribution` from per-step P&L amounts captured during
/// the cascade. `step_pnls` must align with `cascade.steps`.
pub(crate) fn build_credit_factor_attribution(
    model: &CreditFactorModel,
    cascade: &CreditCascade,
    options: &CreditFactorDetailOptions,
    step_pnls: &[Money],
) -> Result<crate::CreditFactorAttribution> {
    use crate::{CreditFactorAttribution, LevelPnl};

    let ccy = match step_pnls.first() {
        Some(first) if step_pnls.len() == cascade.steps.len() => first.currency(),
        _ => {
            return Err(finstack_quant_core::Error::Internal(format!(
                "credit cascade for issuer '{}' produced {} step P&Ls for {} planned steps",
                cascade.issuer_id,
                step_pnls.len(),
                cascade.steps.len()
            )));
        }
    };

    let mut generic_pnl = Money::from((0_i64, ccy));
    let mut adder_pnl = Money::from((0_i64, ccy));
    let mut curve_shape_pnl = Money::from((0_i64, ccy));
    let mut level_pnls: BTreeMap<usize, Money> = BTreeMap::new();

    for (step, pnl) in cascade.steps.iter().zip(step_pnls.iter()) {
        match step.kind {
            CreditStepKind::Generic => generic_pnl = *pnl,
            CreditStepKind::Adder => adder_pnl = *pnl,
            CreditStepKind::CurveShape => curve_shape_pnl = *pnl,
            CreditStepKind::Level(k) => {
                level_pnls.insert(k, *pnl);
            }
        }
    }

    let mut levels: Vec<LevelPnl> = Vec::with_capacity(cascade.level_names.len());
    for (k, level_name) in cascade.level_names.iter().enumerate() {
        let total = level_pnls
            .get(&k)
            .copied()
            .unwrap_or_else(|| Money::from((0_i64, ccy)));
        let by_bucket = single_issuer_by_bucket(
            model,
            &cascade.issuer_row,
            k,
            total,
            options.include_per_bucket_breakdown,
        );
        levels.push(LevelPnl {
            level_name: level_name.clone(),
            total,
            by_bucket,
        });
    }

    let adder_pnl_by_issuer = options
        .include_per_issuer_adder
        .then(|| BTreeMap::from([(cascade.issuer_id.clone(), adder_pnl)]));

    let adder_abs = adder_pnl.amount().abs();
    let curve_shape_abs = curve_shape_pnl.amount().abs();
    let total_credit_abs = generic_pnl.amount().abs()
        + levels.iter().map(|l| l.total.amount().abs()).sum::<f64>()
        + adder_abs
        + curve_shape_abs;
    if total_credit_abs > 0.0 && adder_abs > ADDER_MAGNITUDE_WARN_RATIO * total_credit_abs {
        tracing::warn!(
            issuer_id = %cascade.issuer_id,
            adder_pnl = adder_pnl.amount(),
            adder_abs = adder_abs,
            total_credit_abs = total_credit_abs,
            ratio = adder_abs / total_credit_abs,
            threshold = ADDER_MAGNITUDE_WARN_RATIO,
            "credit cascade per-issuer adder magnitude exceeds {:.0}% of total \
             credit P&L — the issuer's idiosyncratic parallel spread move is large",
            ADDER_MAGNITUDE_WARN_RATIO * 100.0
        );
    }
    if total_credit_abs > 0.0 && curve_shape_abs > ADDER_MAGNITUDE_WARN_RATIO * total_credit_abs {
        tracing::warn!(
            issuer_id = %cascade.issuer_id,
            curve_shape_pnl = curve_shape_pnl.amount(),
            curve_shape_abs = curve_shape_abs,
            total_credit_abs = total_credit_abs,
            ratio = curve_shape_abs / total_credit_abs,
            threshold = ADDER_MAGNITUDE_WARN_RATIO,
            "credit cascade curve-shape magnitude exceeds {:.0}% of total credit \
             P&L — non-parallel hazard move and/or higher-order (spread \
             convexity) effects the parallel CS01 steps cannot capture; on the \
             linear (metrics-based / Taylor) wire this fires for large parallel \
             moves too",
            ADDER_MAGNITUDE_WARN_RATIO * 100.0
        );
    }

    Ok(CreditFactorAttribution {
        model_id: credit_factor_model_id(model)?,
        generic_pnl,
        levels,
        adder_pnl_total: adder_pnl,
        curve_shape_pnl,
        adder_pnl_by_issuer,
        adder_magnitude: Some(Money::new(adder_abs, ccy)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::create_date;
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_factor::MatchingConfig;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditCalibrationDiagnostics, CreditFactorModel, CreditHierarchySpec,
        DateRange, FactorCorrelationMatrix, GenericFactorSpec, HierarchyDimension, IssuerBetaMode,
        IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerTags, LevelsAtAnchor, VolState,
    };
    use finstack_quant_factor::{
        FactorCovarianceMatrix, FactorDefinition, FactorId, FactorModelConfig, FactorType,
        MarketMapping,
    };
    use finstack_quant_valuations::instruments::Instrument;

    use time::Month;

    fn empty_factor_config() -> FactorModelConfig {
        FactorModelConfig {
            factors: vec![],
            covariance: FactorCovarianceMatrix::new(vec![], vec![]).unwrap(),
            matching: MatchingConfig::MappingTable(vec![]),

            risk_measure: Default::default(),
            bump_config: None,
            unmatched_policy: None,
        }
    }

    fn make_model() -> CreditFactorModel {
        let mut tags = std::collections::BTreeMap::new();
        tags.insert("rating".to_string(), "B".to_string());
        tags.insert("region".to_string(), "US".to_string());

        CreditFactorModel::try_from(finstack_quant_factor::credit::hierarchy::CreditModelData {
            schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
            source: finstack_quant_factor::credit::hierarchy::CreditModelSource::Supplied,
            as_of: create_date(2024, Month::March, 29).unwrap(),
            calibration_window: DateRange {
                start: create_date(2022, Month::March, 29).unwrap(),
                end: create_date(2024, Month::March, 29).unwrap(),
            },
            policy: IssuerBetaPolicy::GloballyOff,
            generic_factor: GenericFactorSpec {
                name: "CDX HY".into(),
                series_id: "cdx.hy.5y".into(),
            },
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating, HierarchyDimension::Region],
            },
            panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
            use_returns_or_levels: finstack_quant_factor::credit::calibration::PanelSpace::Returns,
            bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
            config: empty_factor_config(),
            issuer_betas: vec![{
                let betas = IssuerBetas {
                    pc: 2.0,
                    levels: vec![3.0, 4.0],
                };
                IssuerBetaRow {
                    issuer_id: IssuerId::new("ISSUER-B"),
                    tags: IssuerTags(tags),
                    mode: IssuerBetaMode::IssuerBeta,
                    loadings: betas.supplied_loadings(),
                    betas,
                    adder_at_anchor: 0.0,
                    adder_vol_annualized: 0.0,
                    adder_vol_source: AdderVolSource::CallerSupplied,
                    fit_quality: None,
                    level_fit_quality: vec![],
                    spread_duration: 1.0,
                }
            }],
            anchor_state: LevelsAtAnchor {
                pc: 0.0,
                by_level: vec![],
            },
            static_correlation: FactorCorrelationMatrix::identity(vec![]),
            vol_state: VolState {
                factors: std::collections::BTreeMap::new(),
                idiosyncratic: std::collections::BTreeMap::from([(
                    IssuerId::new("ISSUER-B"),
                    finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0 },
                )]),
            },
            factor_histories: None,
            diagnostics: CreditCalibrationDiagnostics {
                mode_counts: std::collections::BTreeMap::new(),
                bucket_sizes_per_level: vec![],
                fold_ups: vec![],
                r_squared_histogram: None,
                tag_taxonomy: std::collections::BTreeMap::new(),
                covariance: None,
            },
        })
        .expect("valid supplied credit model")
    }

    fn with_factor_order(mut model: CreditFactorModel, ids: &[&str]) -> CreditFactorModel {
        model.config.factors = ids
            .iter()
            .map(|id| FactorDefinition {
                id: FactorId::new(*id),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
                description: None,
            })
            .collect();
        model.config.covariance = FactorCovarianceMatrix::new(
            model.config.factors.iter().map(|f| f.id.clone()).collect(),
            vec![0.0; ids.len() * ids.len()],
        )
        .unwrap();
        model.static_correlation = FactorCorrelationMatrix::new(
            ids.iter().map(|id| FactorId::new(*id)).collect(),
            vec![vec![None; ids.len()]; ids.len()],
        )
        .unwrap();
        model.vol_state.factors = ids
            .iter()
            .map(|id| {
                (
                    FactorId::new(*id),
                    finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0 },
                )
            })
            .collect();
        model.validate().unwrap();
        model
    }

    fn canonical_credit_bond(curve_id: CurveId) -> Arc<dyn Instrument> {
        let mut bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2030, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-ISSUER-B".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond construction");
        bond.credit_curve_id = Some(curve_id);
        bond.attributes = Attributes::new().with_meta(ISSUER_ID_META_KEY, "ISSUER-B");
        Arc::new(bond)
    }

    // Recovery 0 → LGD = 1, so the par CDS spread move (`measure_par_spread_shift`)
    // equals the hazard-rate move. These tests assert on the cascade's bp
    // arithmetic (factor ordering, adder reconciliation), so keeping par-spread
    // and hazard units coincident isolates that structure from the LGD scaling.
    fn hazard(
        id: &str,
        as_of: finstack_quant_core::dates::Date,
        rate: f64,
        spread_bp: f64,
    ) -> HazardCurve {
        use finstack_quant_calibration::CalibrationMethod;
        use finstack_quant_calibration::api::schema::HazardCurveParams;
        use finstack_quant_calibration::quotes::{CdsQuote, Pillar, QuoteId};
        use finstack_quant_core::dates::DayCountContext;
        use finstack_quant_core::market_data::term_structures::{
            HazardCalibrationInput, HazardCalibrationRecipe, Seniority,
        };
        use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};

        let day_count = finstack_quant_core::dates::DayCount::Act360;
        let convention = CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        };
        let inputs: Vec<HazardCalibrationInput> = [1_u32, 5_u32]
            .into_iter()
            .map(|years| {
                let pillar_date = create_date(2025 + years as i32, Month::January, 1)
                    .expect("contractual CDS pillar date");
                let quote = CdsQuote::CdsParSpread {
                    id: QuoteId::new(format!("{id}-{years}Y")),
                    entity: "ISSUER-B".to_string(),
                    convention: convention.clone(),
                    pillar: Pillar::Date(pillar_date),
                    spread_bp,
                    recovery_rate: 0.0,
                };
                HazardCalibrationInput {
                    quote: serde_json::to_value(quote).expect("quote json"),
                    pillar_date,
                    pillar_time: day_count
                        .year_fraction(as_of, pillar_date, DayCountContext::default())
                        .expect("pillar time"),
                }
            })
            .collect();
        let params = HazardCurveParams {
            curve_id: CurveId::new(id),
            entity: "ISSUER-B".to_string(),
            seniority: Seniority::Senior,
            currency: Currency::USD,
            base_date: as_of,
            discount_curve_id: CurveId::new("USD-OIS"),
            recovery_rate: 0.0,
            notional: 1.0,
            method: CalibrationMethod::Bootstrap,
            doc_clause: Some("isda_na".to_string()),
            cds_valuation_convention: None,
        };
        let recipe = HazardCalibrationRecipe::new(
            finstack_quant_core::market_data::term_structures::HazardCalibrationOrigin::Benchmark,
            serde_json::to_value(params).expect("params json"),
            inputs.clone(),
            inputs,
            serde_json::json!({"fail_on_bad_fit": true}),
        )
        .expect("recipe");

        HazardCurve::builder(id)
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .recovery_rate(0.0)
            .knots([(1.0, rate), (5.0, rate)])
            .hazard_calibration(recipe)
            .build()
            .unwrap()
    }

    #[test]
    fn credit_cascade_scales_market_scalar_factor_moves_by_issuer_betas() {
        let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 2).unwrap();
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let model = make_model();
        let instrument = canonical_credit_bond(curve_id.clone());
        let market_t0 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t0, 0.0100, 100.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level0::Rating::B",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level1::Rating.Region::B.US",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );
        let market_t1 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t1, 0.0130, 130.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(125.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level0::Rating::B",
                MarketScalar::unitless(7.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level1::Rating.Region::B.US",
                MarketScalar::unitless(-2.0).expect("valid scalar"),
            );

        let mut notes = Vec::new();
        let cascade = plan_credit_cascade(&model, &instrument, &market_t0, &market_t1, &mut notes)
            .unwrap()
            .expect("cascade");

        // Cascade: generic, rating, region, adder, curve_shape
        // (for a flat hazard move, curve_shape is a 0bp snap).
        let labels: Vec<&str> = cascade.steps.iter().map(|s| s.label.as_str()).collect();
        let deltas: Vec<f64> = cascade.steps.iter().map(|step| step.delta_bp).collect();
        assert_eq!(
            labels,
            vec![
                "credit::generic",
                "credit::rating",
                "credit::region",
                "credit::adder",
                "credit::curve_shape",
            ]
        );
        assert_eq!(deltas.len(), 5);
        // Each factor step is β_issuer × ΔF : the calibrated
        // identity is S_i = β_PC·F_PC + Σ β_k·L_k + adder_i, so with
        // β_pc = 2, β_levels = [3, 4]:
        //   generic = 2 × 25bp = 50bp; rating = 3 × 7bp = 21bp;
        //   region = 4 × (−2bp) = −8bp; explained = 63bp.
        // ΔS_i = 30bp hazard move (recovery 0 ⇒ par spread ≡ hazard), so the
        // idiosyncratic adder reconciles to 30 − 63 = −33bp.
        assert!(
            (deltas[0] - 50.0).abs() < 1e-10,
            "generic should be β_pc×25bp"
        );
        assert!((deltas[1] - 21.0).abs() < 1e-10, "rating should be β_0×7bp");
        assert!(
            (deltas[2] - (-8.0)).abs() < 1e-10,
            "region should be β_1×(−2bp)"
        );
        assert!(
            (deltas[3] - (-33.0)).abs() < 1e-9,
            "adder should reconcile ΔS − Σβ·ΔF, got {}",
            deltas[3]
        );
        assert!(
            (deltas[4]).abs() < 1e-10,
            "curve_shape carries no bp value (it is a snap step)"
        );
    }

    /// A percent-quoted factor series (3.25 → 3.50, i.e. Δ = 0.25
    /// "percent" intended as 25bp) consumed as bp explains only 0.25bp of a
    /// 25bp spread move — a 100× unit under-read the adder silently absorbs.
    /// The cascade must surface a loud diagnostic when the factor series'
    /// scale is ≥ ~100× smaller than the par-spread move it explains.
    #[test]
    fn credit_cascade_flags_unit_scale_mismatch_for_percent_quoted_factor() {
        let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 2).unwrap();
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let model = make_model();
        let instrument = canonical_credit_bond(curve_id.clone());
        // Hazard 1.00% → 1.25% at recovery 0 → ΔS = 25bp par spread.
        let market_t0 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t0, 0.0100, 100.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(3.25).expect("valid scalar"),
            );
        let market_t1 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t1, 0.0125, 125.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(3.50).expect("valid scalar"),
            );

        let mut notes = Vec::new();
        plan_credit_cascade(&model, &instrument, &market_t0, &market_t1, &mut notes)
            .unwrap()
            .expect("cascade");

        assert!(
            notes.iter().any(|w| w.contains("scale mismatch")),
            "a ≥100× factor-series/spread scale mismatch must produce a loud \
             warning, got warnings = {:?}",
            notes
        );
    }

    /// The unit guard must NOT fire when the factor series is genuinely
    /// bp-quoted and of comparable magnitude to the spread move.
    #[test]
    fn credit_cascade_does_not_flag_bp_quoted_factor_series() {
        let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 2).unwrap();
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let model = make_model();
        let instrument = canonical_credit_bond(curve_id.clone());
        let market_t0 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t0, 0.0100, 100.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        let market_t1 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t1, 0.0125, 125.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(125.0).expect("valid scalar"),
            );

        let mut notes = Vec::new();
        plan_credit_cascade(&model, &instrument, &market_t0, &market_t1, &mut notes)
            .unwrap()
            .expect("cascade");

        assert!(
            notes.is_empty(),
            "bp-quoted series of comparable magnitude must not be flagged, \
             got warnings = {:?}",
            notes
        );
    }

    /// A factor series stored unitless at T0 and as a price at T1 has no
    /// comparable move: it is treated as unobserved, so the whole par-spread
    /// move lands in the adder instead of a meaningless difference.
    #[test]
    fn credit_cascade_ignores_a_factor_series_whose_units_change() {
        let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 2).unwrap();
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let model = make_model();
        let instrument = canonical_credit_bond(curve_id.clone());
        let market_t0 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t0, 0.0100, 100.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        let market_t1 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t1, 0.0125, 125.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::price(Money::from((125_i64, Currency::USD))),
            );

        let mut notes = Vec::new();
        let cascade = plan_credit_cascade(&model, &instrument, &market_t0, &market_t1, &mut notes)
            .unwrap()
            .expect("cascade");

        // All 25 bp belong to the adder because the two observations have different units.
        let adder = cascade
            .steps
            .iter()
            .find(|step| matches!(step.kind, CreditStepKind::Adder))
            .unwrap();
        assert!((adder.delta_bp - 25.0).abs() < 1e-8, "{:?}", cascade.steps);
        for step in &cascade.steps {
            if matches!(
                step.kind,
                CreditStepKind::Generic | CreditStepKind::Level(_)
            ) {
                assert_eq!(step.delta_bp, 0.0, "{step:?}");
            }
        }
    }

    #[test]
    fn credit_cascade_applies_fixed_bp_factors_in_config_order_then_residual() {
        let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 2).unwrap();
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let model = with_factor_order(
            make_model(),
            &[
                "credit::level0::Rating::B",
                "cdx.hy.5y",
                "credit::level1::Rating.Region::B.US",
            ],
        );
        let instrument = canonical_credit_bond(curve_id.clone());
        let market_t0 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t0, 0.0100, 100.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level0::Rating::B",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level1::Rating.Region::B.US",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );
        let market_t1 = MarketContext::new()
            .insert(hazard(curve_id.as_str(), as_of_t1, 0.0130, 130.0))
            .expect("insert market curve")
            .insert_price(
                "cdx.hy.5y",
                MarketScalar::unitless(105.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level0::Rating::B",
                MarketScalar::unitless(25.0).expect("valid scalar"),
            )
            .insert_price(
                "credit::level1::Rating.Region::B.US",
                MarketScalar::unitless(-2.0).expect("valid scalar"),
            );

        let mut notes = Vec::new();
        let cascade = plan_credit_cascade(&model, &instrument, &market_t0, &market_t1, &mut notes)
            .unwrap()
            .expect("cascade");

        let labels: Vec<&str> = cascade.steps.iter().map(|s| s.label.as_str()).collect();
        let deltas: Vec<f64> = cascade.steps.iter().map(|s| s.delta_bp).collect();
        // Config-ordered factors, then adder, then the curve-shape snap step.
        assert_eq!(
            labels,
            vec![
                "credit::rating",
                "credit::generic",
                "credit::region",
                "credit::adder",
                "credit::curve_shape",
            ]
        );
        assert_eq!(deltas.len(), 5);
        // β-scaled steps  with β_pc = 2, β_levels = [3, 4]:
        // rating = 3 × 25 = 75bp, generic = 2 × 5 = 10bp,
        // region = 4 × (−2) = −8bp; adder = 30 − 77 = −47bp.
        assert!((deltas[0] - 75.0).abs() < 1e-10);
        assert!((deltas[1] - 10.0).abs() < 1e-10);
        assert!((deltas[2] - (-8.0)).abs() < 1e-10);
        assert!(
            (deltas[3] - (-47.0)).abs() < 1e-9,
            "adder should reconcile ΔS − Σβ·ΔF, got {}",
            deltas[3]
        );
        assert!(
            (deltas[4]).abs() < 1e-10,
            "curve_shape carries no bp value (it is a snap step)"
        );
    }
}
