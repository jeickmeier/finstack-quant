//! Shared hazard curve bumping logic.

use super::cache::KeyedOnceCache;
use super::ensure_replay_fit_accepted;
use crate::CalibrationConfig;
use crate::api::schema::{HazardCurveParams, StepParams};
use crate::quotes::CdsQuote;
use crate::quotes::MarketQuote;
use crate::quotes::Pillar;
use crate::step_runtime;
use crate::targets::hazard::ReplayQuote;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations_core::recalibration::{
    DealCdsQuoteOverride, HazardSpreadRiskBucket, QuoteBump,
};
use std::sync::Arc;

#[cfg(test)]
thread_local! {static HAZARD_REPLAY_CALLS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};}

#[derive(Clone, Copy)]
struct HazardParRecalibration<'a> {
    hazard: &'a HazardCurve,
    context: &'a MarketContext,
    identity_context: Option<&'a MarketContext>,
    discount_id: &'a CurveId,
    recovery_rate: f64,
    doc_clause: Option<CdsDocClause>,
    cds_valuation_convention: Option<CdsValuationConvention>,
    spread_bump: Option<&'a QuoteBump>,
    exact_spread_bump: Option<(usize, f64)>,
    replay_spread_risk_center: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HazardBumpKey {
    None,
    Parallel(u64),
    Tenors(Vec<(u64, u64)>),
    ExactQuote { index: usize, bump_bp: u64 },
}

impl From<Option<&QuoteBump>> for HazardBumpKey {
    fn from(bump: Option<&QuoteBump>) -> Self {
        match bump {
            None | Some(QuoteBump::RateQuoteBp { .. }) => Self::None,
            Some(QuoteBump::ParallelBp(bp)) => Self::Parallel(bp.to_bits()),
            Some(QuoteBump::TenorsBp(tenors)) => Self::Tenors(
                tenors
                    .iter()
                    .map(|(tenor, bp)| (tenor.to_bits(), bp.to_bits()))
                    .collect(),
            ),
        }
    }
}

fn hazard_bump_key(request: &HazardParRecalibration<'_>) -> HazardBumpKey {
    request
        .exact_spread_bump
        .map(|(index, bump_bp)| HazardBumpKey::ExactQuote {
            index,
            bump_bp: bump_bp.to_bits(),
        })
        .unwrap_or_else(|| request.spread_bump.into())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HazardDependencies {
    discount: String,
    // Global calibration uses this market curve for initial guesses. Bootstrap
    // does not, but a conservative dependency keeps recipe dispatch explicit.
    seed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HazardSourceKey {
    source: String,
    discount_id: CurveId,
    dependencies: HazardDependencies,
    doc_clause: Option<CdsDocClause>,
    cds_valuation_convention: Option<CdsValuationConvention>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HazardRecalibrationKey {
    source: HazardSourceKey,
    target: HazardDependencies,
    distinct_identity_context: bool,
    recovery_rate: u64,
    bump: HazardBumpKey,
    replay_spread_risk_center: bool,
}

struct ValidatedHazardSource {
    params: HazardCurveParams,
    calibration_inputs: Vec<ReplayQuote>,
    spread_risk_inputs: Vec<ReplayQuote>,
    config: CalibrationConfig,
    replayed_base: HazardCurve,
}

/// Batch-local cache for hazard-curve recalibrations used by spread risk and
/// scenario ParCDS delivery.
///
/// A cache instance may be shared across independent applies that start from
/// the same unstressed market snapshot. Each key uses its own mutex so
/// concurrent callers requesting the same curve bump share the in-flight
/// calibration while different bumps can proceed in parallel. Failed
/// calibrations are not cached, preserving the original error.
///
/// Keys include the complete source curve's canonical hash, so changed quotes,
/// knots, conventions, or FX policy cannot reuse a stale result.
#[derive(Default)]
pub(crate) struct HazardRecalibrationCache {
    entries: KeyedOnceCache<HazardRecalibrationKey, HazardCurve>,
    sources: KeyedOnceCache<HazardSourceKey, ValidatedHazardSource>,
    deal_centers:
        KeyedOnceCache<(HazardSourceKey, finstack_quant_core::dates::Date, u64), HazardCurve>,
}

impl std::fmt::Debug for HazardRecalibrationCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HazardRecalibrationCache")
            .field("entries", &self.entries.len())
            .field("sources", &self.sources.len())
            .finish()
    }
}

fn hazard_dependencies(
    context: &MarketContext,
    discount_id: &CurveId,
    hazard_id: &CurveId,
) -> finstack_quant_core::Result<HazardDependencies> {
    Ok(HazardDependencies {
        discount: match context.curve(discount_id) {
            Some(finstack_quant_core::market_data::context::CurveStorage::Parametric(curve)) => {
                finstack_quant_core::canonical::content_hash(curve.as_ref())?
            }
            _ => finstack_quant_core::canonical::content_hash(
                context.get_discount(discount_id)?.as_ref(),
            )?,
        },
        seed: context
            .get_hazard(hazard_id)
            .ok()
            .map(|curve| finstack_quant_core::canonical::content_hash(curve.as_ref()))
            .transpose()?,
    })
}

/// Recalibrate `request`, sharing validated source replay across distinct bumps.
fn recalibrate_from_par_spreads_cached(
    cache: &HazardRecalibrationCache,
    request: HazardParRecalibration<'_>,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    if matches!(request.spread_bump, Some(QuoteBump::RateQuoteBp { .. })) {
        return Err(finstack_quant_core::Error::Validation(
            "hazard spread replay requires a hazard quote target".into(),
        ));
    }
    let target = hazard_dependencies(request.context, request.discount_id, request.hazard.id())?;
    let dependencies = match request.identity_context {
        Some(context) => hazard_dependencies(context, request.discount_id, request.hazard.id())?,
        None => target.clone(),
    };
    let source = HazardSourceKey {
        source: finstack_quant_core::canonical::content_hash(request.hazard)?,
        discount_id: request.discount_id.clone(),
        dependencies,
        doc_clause: request.doc_clause,
        cds_valuation_convention: request.cds_valuation_convention,
    };
    let key = HazardRecalibrationKey {
        source: source.clone(),
        target,
        distinct_identity_context: request.identity_context.is_some(),
        recovery_rate: request.recovery_rate.to_bits(),
        bump: hazard_bump_key(&request),
        replay_spread_risk_center: request.replay_spread_risk_center,
    };
    cache.entries.get_or_compute(key, || {
        let validated = cache
            .sources
            .get_or_compute(source, || validate_replay_source(request))?;
        replay_from_source(request, &validated)
    })
}

pub(super) fn get_hazard_discount_curve_id(
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<CurveId> {
    Ok(recipe_inputs(hazard)?.0.discount_curve_id)
}

fn recipe_inputs(
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<(
    HazardCurveParams,
    Vec<ReplayQuote>,
    Vec<ReplayQuote>,
    CalibrationConfig,
)> {
    let recipe = hazard.hazard_calibration().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' has no lossless calibration recipe; quote-space spread risk is unavailable",
            hazard.id()
        ))
    })?;
    let params = serde_json::from_value(recipe.hazard_params().clone()).map_err(|error| {
        finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' contains invalid replay parameters: {error}",
            hazard.id()
        ))
    })?;
    let (calibration_inputs, spread_risk_inputs) =
        crate::targets::hazard::validate_hazard_recipe_bindings(&params, recipe)?;
    let config: CalibrationConfig = serde_json::from_value(recipe.calibration_config().clone())
        .map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "hazard curve '{}' contains an invalid replay policy: {error}",
                hazard.id()
            ))
        })?;
    config.validate()?;
    for input in &calibration_inputs {
        input.quote.validate()?;
        if input.quote.entity() != params.entity
            || (input.quote.recovery_rate() - params.recovery_rate).abs()
                > config.validation.recovery_rate_abs_tolerance
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Hazard replay quote '{}' does not match original entity or recovery",
                input.quote.id()
            )));
        }
    }
    Ok((params, calibration_inputs, spread_risk_inputs, config))
}

/// Par spread of each of a calibrated curve's spread-risk quotes, held at its
/// own dated pillar, on another market and date.
///
/// Each stored quote is rebuilt as a CDS maturing on its recipe pillar date
/// (the contract it named when the curve was calibrated) and traded on
/// `as_of`, then priced for its zero-upfront running spread on `market`, the
/// same coordinate [`TimeRollReplay`](finstack_quant_valuations_core::recalibration::HazardRecalibrationAction::TimeRollReplay)
/// requotes a rolled curve in. Measuring two markets this way compares the
/// same contracts, so a move is free of tenor rolls such as the 20 March and
/// 20 September CDS maturity roll.
///
/// # Arguments
///
/// * `hazard` - Curve carrying the lossless calibration recipe whose
///   spread-risk quotes, pillar dates, discount curve and CDS conventions are
///   used.
/// * `market` - Market holding the hazard curve under the recipe's curve id
///   and its discount curve; its curves price the rebuilt contracts.
/// * `as_of` - Trade and valuation date of the rebuilt contracts; must be on
///   or after the recipe's base date.
///
/// # Returns
///
/// One entry per spread-risk quote, in recipe order: the par spread in basis
/// points, or `None` for a pillar on or before `as_of` (the contract has
/// matured).
///
/// # Errors
///
/// Returns a validation error when the curve has no valid recipe or `as_of`
/// precedes its base date, and propagates contract-building and par-spread
/// pricing errors (missing curves, recovery mismatch).
pub fn hazard_pillar_par_spreads(
    hazard: &HazardCurve,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<Vec<Option<f64>>> {
    let (params, _, quotes, _) = recipe_inputs(hazard)?;
    if as_of < params.base_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "pillar par spreads of '{}' requested at {as_of}, before its calibration date {}",
            hazard.id(),
            params.base_date
        )));
    }
    let mut curve_ids = finstack_quant_core::FxHashMap::default();
    curve_ids.insert("discount".to_string(), params.discount_curve_id.to_string());
    curve_ids.insert("credit".to_string(), params.curve_id.to_string());
    let build_ctx = crate::build::BuildCtx::new(as_of, params.notional, curve_ids)
        .with_cds_valuation_convention(params.cds_valuation_convention);
    quotes
        .into_iter()
        .map(|input| {
            if input.pillar_date <= as_of {
                return Ok(None);
            }
            let CdsQuote::CdsParSpread { spread_bp, .. } = &input.quote else {
                return Err(finstack_quant_core::Error::Validation(
                    "hazard spread-risk inputs must contain par quotes".to_string(),
                ));
            };
            let dated = input
                .quote
                .to_par_spread_quote(Pillar::Date(input.pillar_date), *spread_bp);
            let cds = crate::build::cds::build_cds_instrument(&dated, &build_ctx)?;
            cds.zero_upfront_spread(market, as_of).map(Some)
        })
        .collect()
}

/// Curve time of a CDS tenor on a quote-calibrated hazard curve, under the
/// maturity rule its calibration quotes used.
///
/// A curve calibrated from `Pillar::Tenor` quotes has pillars on CDS roll
/// dates (post-2015 single-name regime): on 2025-02-14 a 5Y quote matures
/// 20-Dec-2029, not on the anniversary. For such a curve every tenor, on or
/// between pillars, resolves through that same rule from the recipe's base
/// date and is measured in the curve's day count. A curve whose quotes are all
/// `Pillar::Date` has no tenor rule and returns `None`: its callers measure
/// the tenor as an anniversary of the valuation date. These are the two
/// quoting rules, one per quote kind, not a fallback.
///
/// # Arguments
///
/// * `hazard` - Quote-calibrated hazard curve carrying a lossless calibration
///   recipe; its stored spread-risk quotes decide the rule and its day count
///   measures the returned time from the recipe's base date.
/// * `tenor` - Node tenor to resolve, e.g. `5Y`. Under the CDS rule it must be
///   a positive whole number of quarters.
///
/// # Errors
///
/// Returns a validation error when the curve has no calibration recipe, when
/// the recipe is invalid, or when the CDS rule rejects `tenor` (days, weeks or
/// a month count that is not a multiple of three).
pub fn hazard_tenor_pillar_time(
    hazard: &HazardCurve,
    tenor: &finstack_quant_core::dates::Tenor,
) -> finstack_quant_core::Result<Option<f64>> {
    let (params, _, spread_risk_inputs, _) = recipe_inputs(hazard)?;
    if !spread_risk_inputs
        .iter()
        .any(|input| matches!(input.quote.pillar(), Pillar::Tenor(_)))
    {
        return Ok(None);
    }
    let maturity = crate::build::cds::resolve_cds_tenor_maturity(params.base_date, tenor)?;
    Ok(Some(hazard.day_count().year_fraction(
        params.base_date,
        maturity,
        finstack_quant_core::dates::DayCountContext::default(),
    )?))
}

/// Qualify the market curve first, then price explicit deal shocks around a
/// separately calibrated replacement spread. Both histories retain their own inputs.
pub(super) fn deal_spread_center(
    cache: &HazardRecalibrationCache,
    request: &finstack_quant_valuations_core::recalibration::HazardRecalibrationRequest,
    replacement: DealCdsQuoteOverride,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    let base = HazardParRecalibration {
        hazard: &request.hazard,
        context: &request.source_market,
        identity_context: None,
        discount_id: &request.discount_curve_id,
        recovery_rate: request.hazard.recovery_rate(),
        doc_clause: request.doc_clause,
        cds_valuation_convention: request.cds_valuation_convention,
        spread_bump: None,
        exact_spread_bump: None,
        replay_spread_risk_center: false,
    };
    let key = HazardSourceKey {
        source: finstack_quant_core::canonical::content_hash(base.hazard)?,
        discount_id: base.discount_id.clone(),
        dependencies: hazard_dependencies(base.context, base.discount_id, base.hazard.id())?,
        doc_clause: base.doc_clause,
        cds_valuation_convention: base.cds_valuation_convention,
    };
    cache.deal_centers.get_or_compute(
        (
            key.clone(),
            replacement.contract_end,
            replacement.spread_bp.to_bits(),
        ),
        || {
            let source = cache
                .sources
                .get_or_compute(key, || validate_replay_source(base))?;
            let mut quotes = source.spread_risk_inputs.clone();
            let mut matches = quotes.iter_mut().filter(|input| input.pillar_date == replacement.contract_end);
            let input = matches.next().ok_or_else(|| finstack_quant_core::Error::Validation(format!(
                "CDS quote override for '{}' has no exact spread-risk replay pillar for contractual date {}",
                base.hazard.id(), replacement.contract_end
            )))?;
            if matches.next().is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Ambiguous CDS quote override for '{}' at {}", base.hazard.id(), replacement.contract_end
                )));
            }
            input.quote = input.quote.to_par_spread_quote(input.quote.pillar().clone(), replacement.spread_bp);
            input.quote.validate()?;
            replay_once(
                &base,
                source.params.clone(),
                &quotes,
                &source.config,
                None,
                None,
            )
        },
    )
}

/// Return the exact, deterministically ordered spread-risk replay bindings.
pub(crate) fn hazard_spread_risk_buckets(
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<Vec<HazardSpreadRiskBucket>> {
    let (_, _, spread_risk_inputs, _) = recipe_inputs(hazard)?;
    Ok(spread_risk_inputs
        .into_iter()
        .enumerate()
        .map(|(index, input)| HazardSpreadRiskBucket {
            quote_index: index,
            quote_id: input.quote.id().as_str().to_string(),
            pillar_date: input.pillar_date,
            pillar_time: input.pillar_time,
        })
        .collect())
}

fn validate_tenor_bump_targets(
    quotes: &[ReplayQuote],
    bump: Option<&QuoteBump>,
) -> finstack_quant_core::Result<()> {
    if matches!(bump, Some(QuoteBump::RateQuoteBp { .. })) {
        return Err(finstack_quant_core::Error::Validation(
            "hazard spread replay requires a hazard quote target".into(),
        ));
    }
    let Some(QuoteBump::TenorsBp(targets)) = bump else {
        return Ok(());
    };
    let mut matched_targets: Vec<f64> = Vec::with_capacity(targets.len());
    for &(target, bp) in targets {
        if !target.is_finite() || target <= 0.0 || !bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard tenor quote bump must have finite positive tenor and finite bp, got ({target}, {bp})"
            )));
        }
        if matched_targets
            .iter()
            .any(|&seen| seen.to_bits() == target.to_bits())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "duplicate hazard tenor quote bump target {target}"
            )));
        }
        let has_exact_match = quotes
            .iter()
            .any(|input| input.pillar_time.to_bits() == target.to_bits());
        if !has_exact_match {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard tenor quote bump target {target} did not match any exact calibration pillar"
            )));
        }
        matched_targets.push(target);
    }
    Ok(())
}

fn bump_for_pillar(tenor_years: f64, bump: Option<&QuoteBump>) -> f64 {
    match bump {
        Some(QuoteBump::ParallelBp(bp)) => *bp,
        Some(QuoteBump::TenorsBp(targets)) => targets
            .iter()
            .find(|(target, _)| {
                tenor_years.to_bits() == target.to_bits() || (tenor_years == 0.0 && *target == 0.0)
            })
            .map_or(0.0, |(_, bp)| *bp),
        None | Some(QuoteBump::RateQuoteBp { .. }) => 0.0,
    }
}

fn replay_once(
    request: &HazardParRecalibration<'_>,
    mut params: HazardCurveParams,
    quotes: &[ReplayQuote],
    config: &CalibrationConfig,
    spread_bump: Option<&QuoteBump>,
    exact_spread_bump: Option<(usize, f64)>,
) -> finstack_quant_core::Result<HazardCurve> {
    if exact_spread_bump.is_none() {
        validate_tenor_bump_targets(quotes, spread_bump)?;
    }
    params.recovery_rate = request.recovery_rate;
    let market_quotes = quotes
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let bump_bp = exact_spread_bump
                .filter(|(target_index, _)| *target_index == index)
                .map_or_else(
                    || bump_for_pillar(input.pillar_time, spread_bump),
                    |(_, bump_bp)| bump_bp,
                );
            let quote = input.quote.with_recovery_rate(request.recovery_rate);
            // The identity replay feeds the original (possibly upfront)
            // calibration inputs unbumped; bumped replays use par-spread
            // `spread_risk_inputs`, the only quotes with a spread to shift.
            if bump_bp == 0.0 {
                Ok(MarketQuote::Cds(quote))
            } else {
                Ok(MarketQuote::Cds(quote.bump_spread_bp(bump_bp)?))
            }
        })
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    let step = StepParams::Hazard(params.clone());
    #[cfg(test)]
    HAZARD_REPLAY_CALLS.set(HAZARD_REPLAY_CALLS.get() + 1);
    let (context, report) =
        step_runtime::execute_params_and_apply(&step, &market_quotes, request.context, config)?;
    ensure_replay_fit_accepted(params.curve_id.as_str(), &report)?;
    let replayed = context.get_hazard(params.curve_id.as_str())?;
    replayed
        .to_builder_with_id(replayed.id().clone())
        .hazard_calibration_opt(replayed.hazard_calibration().cloned())
        .fx_policy_opt(request.hazard.fx_policy().map(ToOwned::to_owned))
        .build()
}

fn require_zero_shock_identity(
    expected: &HazardCurve,
    replayed: &HazardCurve,
) -> finstack_quant_core::Result<()> {
    let expected_knots: Vec<_> = expected.iter_knots().collect();
    let replayed_knots: Vec<_> = replayed.iter_knots().collect();
    let same_knots = expected_knots.len() == replayed_knots.len()
        && expected_knots.iter().zip(&replayed_knots).all(
            |((expected_t, expected_h), (replayed_t, replayed_h))| {
                let t_scale = expected_t.abs().max(replayed_t.abs()).max(1.0);
                let h_scale = expected_h.abs().max(replayed_h.abs()).max(1.0);
                (expected_t - replayed_t).abs() <= 1e-12 * t_scale
                    && (expected_h - replayed_h).abs() <= 1e-10 * h_scale
            },
        );
    if !same_knots
        || expected.id() != replayed.id()
        || expected.base_date() != replayed.base_date()
        || expected.source_base_date() != replayed.source_base_date()
        || expected.day_count() != replayed.day_count()
        || expected.calendar_id() != replayed.calendar_id()
        || expected.recovery_rate() != replayed.recovery_rate()
        || expected.currency() != replayed.currency()
        || expected.issuer() != replayed.issuer()
        || expected.seniority() != replayed.seniority()
    {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "zero-shock hazard replay for '{}' does not reproduce the stored curve",
                expected.id()
            ),
            category: "hazard_replay_identity".to_string(),
        });
    }
    Ok(())
}

fn validate_replay_source(
    request: HazardParRecalibration<'_>,
) -> finstack_quant_core::Result<ValidatedHazardSource> {
    let (params, calibration_inputs, spread_risk_inputs, config) = recipe_inputs(request.hazard)?;
    if &params.curve_id != request.hazard.id() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard replay recipe curve ID '{}' does not match stored curve '{}'",
            params.curve_id,
            request.hazard.id()
        )));
    }
    if &params.discount_curve_id != request.discount_id {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard replay requires discount curve '{}', not '{}'",
            params.discount_curve_id, request.discount_id
        )));
    }
    if let Some(requested) = request.doc_clause {
        let stored = calibration_inputs
            .first()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("empty hazard calibration recipe".into())
            })?
            .quote
            .convention()
            .doc_clause;
        if requested.effective() != stored.effective() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard replay documentation clause {requested:?} conflicts with stored clause {stored:?}"
            )));
        }
    }
    let stored = params.cds_valuation_convention.unwrap_or_default();
    if let Some(requested) = request.cds_valuation_convention
        && stored != requested
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard replay valuation convention {requested:?} conflicts with stored convention {stored:?}"
        )));
    }

    let base_request = HazardParRecalibration {
        context: request.identity_context.unwrap_or(request.context),
        identity_context: None,
        recovery_rate: params.recovery_rate,
        spread_bump: None,
        exact_spread_bump: None,
        replay_spread_risk_center: false,
        ..request
    };
    let replayed_base = replay_once(
        &base_request,
        params.clone(),
        &calibration_inputs,
        &config,
        None,
        None,
    )?;
    require_zero_shock_identity(request.hazard, &replayed_base)?;
    if calibration_inputs
        .iter()
        .any(|input| matches!(input.quote, CdsQuote::CdsUpfront { .. }))
    {
        let par_center = replay_once(
            &base_request,
            params.clone(),
            &spread_risk_inputs,
            &config,
            None,
            None,
        )?;
        require_zero_shock_identity(request.hazard, &par_center)?;
    } else if calibration_inputs
        .iter()
        .zip(&spread_risk_inputs)
        .any(|(original, risk)| original.quote.coupon_bp() != risk.quote.coupon_bp())
    {
        return Err(finstack_quant_core::Error::Validation(
            "unshocked hazard spread-risk quotes differ from their original par quotes".into(),
        ));
    }

    Ok(ValidatedHazardSource {
        params,
        calibration_inputs,
        spread_risk_inputs,
        config,
        replayed_base,
    })
}

fn recalibrate_from_par_spreads(
    request: HazardParRecalibration<'_>,
) -> finstack_quant_core::Result<HazardCurve> {
    if matches!(request.spread_bump, Some(QuoteBump::RateQuoteBp { .. })) {
        return Err(finstack_quant_core::Error::Validation(
            "hazard spread replay requires a hazard quote target".into(),
        ));
    }
    let source = validate_replay_source(request)?;
    replay_from_source(request, &source)
}

fn replay_from_source(
    request: HazardParRecalibration<'_>,
    source: &ValidatedHazardSource,
) -> finstack_quant_core::Result<HazardCurve> {
    let ValidatedHazardSource {
        params,
        calibration_inputs,
        spread_risk_inputs,
        config,
        replayed_base,
    } = source;
    if let Some((index, _)) = request.exact_spread_bump
        && index >= spread_risk_inputs.len()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard spread-risk quote index {index} is out of range for '{}' ({})",
            request.hazard.id(),
            spread_risk_inputs.len()
        )));
    }
    validate_tenor_bump_targets(spread_risk_inputs, request.spread_bump)?;
    if request.recovery_rate.to_bits() == params.recovery_rate.to_bits()
        && request.spread_bump.is_none_or(QuoteBump::is_zero)
        && request
            .exact_spread_bump
            .is_none_or(|(_, bump_bp)| bump_bp == 0.0)
        && !request.replay_spread_risk_center
        && request.identity_context.is_none()
    {
        return Ok(replayed_base.clone());
    }
    let replay_inputs = if request.replay_spread_risk_center
        || request.spread_bump.is_some()
        || request.exact_spread_bump.is_some()
    {
        spread_risk_inputs
    } else {
        calibration_inputs
    };
    replay_once(
        &request,
        params.clone(),
        replay_inputs,
        config,
        request.spread_bump,
        request.exact_spread_bump,
    )
}

/// Replay a scenario spread shock while verifying against its source dependencies.
pub(super) fn replay_spread_on_target_market(
    cache: &HazardRecalibrationCache,
    request: &finstack_quant_valuations_core::recalibration::HazardRecalibrationRequest,
    hazard: &HazardCurve,
    spread_bump: Option<&QuoteBump>,
    exact_spread_bump: Option<(usize, f64)>,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    let source_dependencies = hazard_dependencies(
        &request.source_market,
        &request.discount_curve_id,
        hazard.id(),
    )?;
    let target_dependencies = hazard_dependencies(
        &request.target_market,
        &request.discount_curve_id,
        hazard.id(),
    )?;
    let identity_context =
        (source_dependencies != target_dependencies).then_some(request.source_market.as_ref());
    recalibrate_from_par_spreads_cached(
        cache,
        HazardParRecalibration {
            hazard,
            context: &request.target_market,
            identity_context,
            discount_id: &request.discount_curve_id,
            recovery_rate: hazard.recovery_rate(),
            doc_clause: request.doc_clause,
            cds_valuation_convention: request.cds_valuation_convention,
            spread_bump,
            exact_spread_bump,
            replay_spread_risk_center: spread_bump.is_none() && exact_spread_bump.is_none(),
        },
    )
}

/// Bump hazard curve by shocking par spreads and re-calibrating.
///
/// The source curve's lossless calibration recipe supplies the original typed
/// CDS quotes, pillars, conventions, and solver policy. A zero-shock replay must
/// reproduce the source curve before any nonzero shock is accepted.
///
/// # Arguments
///
/// * `hazard` - Existing hazard curve carrying its lossless calibration recipe.
/// * `context` - Market context supplying the original calibration dependencies.
/// * `bump` - Parallel or tenor-specific CDS spread shock in [`QuoteBump`]
///   basis point units.
/// * `discount_id` - Discount curve ID, which must match the stored recipe.
/// * `doc_clause` - Optional ISDA restructuring election. Regional standard
///   labels resolve to their effective legal clause for comparison with the
///   original quotes. `None` uses the stored quote terms.
/// * `cds_valuation_convention` - Optional valuation-convention assertion.
///   When supplied, it must match the stored recipe; `None` uses the stored value.
pub fn bump_hazard_spreads(
    hazard: &HazardCurve,
    context: &MarketContext,
    bump: &QuoteBump,
    discount_id: &CurveId,
    doc_clause: Option<CdsDocClause>,
    cds_valuation_convention: Option<CdsValuationConvention>,
) -> finstack_quant_core::Result<HazardCurve> {
    bump.validate()?;
    let request = HazardParRecalibration {
        hazard,
        context,
        identity_context: None,
        discount_id,
        recovery_rate: hazard.recovery_rate(),
        doc_clause,
        cds_valuation_convention,
        spread_bump: Some(bump),
        exact_spread_bump: None,
        replay_spread_risk_center: false,
    };
    recalibrate_from_par_spreads(request)
}

/// Requote the conditional-survival curve at the horizon, then persist a fresh
/// calibrated recipe. Old quote payloads are provenance, never horizon quotes.
pub(crate) fn replay_hazard_at_horizon(
    request: &finstack_quant_valuations_core::recalibration::HazardRecalibrationRequest,
) -> finstack_quant_core::Result<HazardCurve> {
    if request.deal_quote_override.is_some() {
        return Err(finstack_quant_core::Error::Validation(
            "hazard horizon replay does not accept deal quote overrides".to_string(),
        ));
    }
    let source = &request.hazard;
    // Verify the source recipe and all caller-supplied convention assertions.
    bump_hazard_spreads(
        source,
        &request.source_market,
        &QuoteBump::ParallelBp(0.0),
        &request.discount_curve_id,
        request.doc_clause,
        request.cds_valuation_convention,
    )?;
    let (mut params, _, quotes, config) = recipe_inputs(source)?;
    let rolled = request.target_market.get_hazard(source.id())?;
    if rolled.base_date() <= source.base_date() {
        return Err(finstack_quant_core::Error::Validation(
            "hazard horizon replay requires a later target base date".to_string(),
        ));
    }
    params.base_date = rolled.base_date();
    let mut curve_ids = finstack_quant_core::FxHashMap::default();
    curve_ids.insert("discount".to_string(), params.discount_curve_id.to_string());
    curve_ids.insert("credit".to_string(), params.curve_id.to_string());
    let build_ctx = crate::build::BuildCtx::new(params.base_date, params.notional, curve_ids)
        .with_cds_valuation_convention(params.cds_valuation_convention);
    let mut horizon_quotes = Vec::new();
    for input in quotes
        .into_iter()
        .filter(|input| input.pillar_date > params.base_date)
    {
        let CdsQuote::CdsParSpread { spread_bp, .. } = &input.quote else {
            return Err(finstack_quant_core::Error::Validation(
                "hazard spread-risk inputs must contain par quotes".to_string(),
            ));
        };
        let initial_quote = input
            .quote
            .to_par_spread_quote(Pillar::Date(input.pillar_date), *spread_bp);
        let cds = crate::build::cds::build_cds_instrument(&initial_quote, &build_ctx)?;
        let par = cds.zero_upfront_spread(&request.target_market, params.base_date)?;
        horizon_quotes.push(MarketQuote::Cds(
            initial_quote.to_par_spread_quote(Pillar::Date(input.pillar_date), par),
        ));
    }
    if horizon_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' has no surviving calibration pillars at {}",
            source.id(),
            params.base_date
        )));
    }
    let step = StepParams::Hazard(params.clone());
    let (context, report) = step_runtime::execute_params_and_apply(
        &step,
        &horizon_quotes,
        &request.target_market,
        &config,
    )?;
    ensure_replay_fit_accepted(params.curve_id.as_str(), &report)?;
    let rebuilt = context.get_hazard(params.curve_id.as_str())?;
    // Requoting must retain the conditional survival economics, including the
    // intervals between pillars. Reject any material projection drift.
    let times: Vec<f64> = rolled.knots().to_vec();
    for t in times
        .iter()
        .copied()
        .chain(times.windows(2).map(|w| (w[0] + w[1]) * 0.5))
    {
        if (rebuilt.sp(t)? - rolled.sp(t)?).abs() > 1e-8 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "horizon hazard replay for '{}' changed conditional survival at t={t}",
                source.id()
            )));
        }
    }
    rebuilt
        .to_builder_with_id(rebuilt.id().clone())
        .hazard_calibration_opt(rebuilt.hazard_calibration().cloned())
        .fx_policy_opt(source.fx_policy().map(ToOwned::to_owned))
        .build()
}

/// Replay the original quotes once per target, sharing source validation
/// across discount shocks and positions in this pricing batch.
///
/// # Arguments
///
/// * `cache` - Provider-local source proofs and completed target fits.
/// * `request` - Opening and shocked markets, discount curve ID and CDS conventions.
/// * `hazard` - Effective source recipe after any deal-level quote replacement.
pub(super) fn replay_hazard_on_dependency_market(
    cache: &HazardRecalibrationCache,
    request: &finstack_quant_valuations_core::recalibration::HazardRecalibrationRequest,
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    recalibrate_from_par_spreads_cached(
        cache,
        HazardParRecalibration {
            hazard,
            context: &request.target_market,
            // Explicit dependency replay requires a target fit even when its
            // discount factors happen to match those of the original market.
            identity_context: Some(&request.source_market),
            discount_id: &request.discount_curve_id,
            recovery_rate: hazard.recovery_rate(),
            doc_clause: request.doc_clause,
            cds_valuation_convention: request.cds_valuation_convention,
            spread_bump: None,
            exact_spread_bump: None,
            replay_spread_risk_center: false,
        },
    )
}

/// Re-bootstrap a hazard curve with a new recovery assumption while holding
/// the original par-spread or upfront observations constant.
pub(super) fn recalibrate_hazard_with_recovery(
    hazard: &HazardCurve,
    new_recovery: f64,
    context: &MarketContext,
    discount_id: &CurveId,
    doc_clause: Option<CdsDocClause>,
    cds_valuation_convention: Option<CdsValuationConvention>,
) -> finstack_quant_core::Result<HazardCurve> {
    if !new_recovery.is_finite() || !(0.0..1.0).contains(&new_recovery) {
        return Err(finstack_quant_core::Error::Validation(
            "hazard recovery replay requires a finite recovery rate in [0, 1)".to_string(),
        ));
    }
    recalibrate_from_par_spreads(HazardParRecalibration {
        hazard,
        context,
        identity_context: None,
        discount_id,
        recovery_rate: new_recovery,
        doc_clause,
        cds_valuation_convention,
        spread_bump: None,
        exact_spread_bump: None,
        replay_spread_risk_center: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CalibrationReport;
    use crate::recalibration::CachedRecalibrationProvider;
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe;
    use finstack_quant_valuations_core::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
    };
    use std::collections::BTreeMap;

    fn failed_report() -> CalibrationReport {
        CalibrationReport::new(
            BTreeMap::from([("CDS-1Y".to_string(), 2e-7), ("CDS-5Y".to_string(), -3e-5)]),
            12,
            false,
            "residual tolerance exceeded",
        )
        .with_success_tolerance(1e-8)
    }

    #[test]
    fn hazard_replay_strict_bad_fit_is_rejected_with_worst_quote() {
        let error = ensure_replay_fit_accepted("ACME-HZD", &failed_report())
            .expect_err("strict replay must reject a failed fit");
        let message = error.to_string();
        assert!(message.contains("1.000e-8"), "{message}");
        assert!(message.contains("CDS-5Y"), "{message}");
        assert!(message.contains("-3.000e-5"), "{message}");
    }

    #[test]
    fn recovery_replay_preserves_accepted_values_and_rejects_invalid_inputs() {
        let original: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/market_bootstrap/03_single_name_hazard.json"
        ))
        .expect("source document");
        for small_spreads in [false, true] {
            let mut document = original.clone();
            if small_spreads {
                for datum in document["market_data"].as_array_mut().expect("market data") {
                    if datum["kind"] == "cds_quote" {
                        datum["spread_bp"] = serde_json::json!(0.001);
                    }
                }
            }
            let envelope = crate::api::validate::parse_envelope(&document.to_string())
                .expect("source envelope");
            let result = crate::api::engine::calibrate(&envelope).expect("source calibration");
            let market = Arc::new(
                MarketContext::try_from(result.result.final_market).expect("source market"),
            );
            let source = market.get_hazard("ISSUER-A-CDS").expect("source hazard");
            let discount_id = CurveId::new("USD-OIS");
            let provider = crate::recalibration::CachedRecalibrationProvider::default();
            let direct = |recovery| {
                recalibrate_hazard_with_recovery(
                    &source,
                    recovery,
                    &market,
                    &discount_id,
                    None,
                    None,
                )
            };
            let provided = |recovery| {
                provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
                    hazard: Arc::clone(&source),
                    source_market: Arc::clone(&market),
                    target_market: Arc::clone(&market),
                    discount_curve_id: discount_id.clone(),
                    doc_clause: None,
                    cds_valuation_convention: None,
                    deal_quote_override: None,
                    action: HazardRecalibrationAction::RecoveryRateReplay {
                        recovery_rate: recovery,
                    },
                })
            };
            if !small_spreads {
                for invalid in [-0.01, 1.0, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                    let error = direct(invalid).expect_err("invalid recovery");
                    assert!(error.to_string().contains("finite recovery rate in [0, 1)"));
                    assert_eq!(
                        error.to_string(),
                        provided(invalid)
                            .expect_err("invalid provider recovery")
                            .to_string()
                    );
                }
                // These recoveries are valid inputs, but the observed spreads cannot
                // be fitted inside the existing hazard bounds. Do not clamp or fall back.
                for recovery in [0.999_999_5, f64::from_bits(1.0_f64.to_bits() - 1)] {
                    let error = direct(recovery).expect_err("unattainable hazard fit");
                    assert_eq!(
                        error.to_string(),
                        provided(recovery)
                            .expect_err("unattainable provider fit")
                            .to_string()
                    );
                    assert!(!error.to_string().contains("finite recovery rate in [0, 1)"));
                }
            }
            let recoveries = if small_spreads {
                vec![0.999_999_5]
            } else {
                vec![0.0, 0.25]
            };
            for recovery in recoveries {
                let rebuilt = direct(recovery).expect("accepted recovery replay");
                let host = provided(recovery).expect("accepted provider replay");
                assert_eq!(rebuilt.recovery_rate().to_bits(), recovery.to_bits());
                assert_eq!(host.recovery_rate().to_bits(), recovery.to_bits());
                assert_eq!(
                    rebuilt.iter_knots().collect::<Vec<_>>(),
                    host.iter_knots().collect::<Vec<_>>()
                );
                let recipe = rebuilt.hazard_calibration().expect("rebuilt recipe");
                assert_eq!(
                    recipe.hazard_params()["recovery_rate"]
                        .as_f64()
                        .expect("recipe recovery")
                        .to_bits(),
                    recovery.to_bits()
                );
                for quote in recipe
                    .calibration_inputs()
                    .iter()
                    .chain(recipe.spread_risk_inputs())
                {
                    assert_eq!(
                        quote.quote["recovery_rate"]
                            .as_f64()
                            .expect("quote recovery")
                            .to_bits(),
                        recovery.to_bits()
                    );
                }
            }
        }
    }

    #[test]
    fn hazard_cache_preserves_distinct_source_fx_policies() {
        let envelope = crate::api::validate::parse_envelope(include_str!(
            "../../examples/market_bootstrap/03_single_name_hazard.json"
        ))
        .expect("source envelope");
        let params = envelope
            .plan
            .steps
            .iter()
            .find_map(|step| {
                if let StepParams::Hazard(params) = &step.params {
                    Some(params)
                } else {
                    None
                }
            })
            .expect("hazard step");
        let result = crate::api::engine::calibrate(&envelope).expect("source calibration");
        let market = MarketContext::try_from(result.result.final_market).expect("source market");
        let source = market.get_hazard(&params.curve_id).expect("source hazard");
        let recipe = source.hazard_calibration().expect("source recipe");
        let first = source
            .to_builder_with_id(source.id().clone())
            .hazard_calibration(recipe.clone())
            .fx_policy("policy-a")
            .build()
            .expect("first policy");
        let second = source
            .to_builder_with_id(source.id().clone())
            .hazard_calibration(recipe.clone())
            .fx_policy("policy-b")
            .build()
            .expect("second policy");
        let cache = HazardRecalibrationCache::default();
        let replay = |hazard| {
            recalibrate_from_par_spreads_cached(
                &cache,
                HazardParRecalibration {
                    hazard,
                    context: &market,
                    identity_context: None,
                    discount_id: &params.discount_curve_id,
                    recovery_rate: params.recovery_rate,
                    doc_clause: None,
                    cds_valuation_convention: None,
                    spread_bump: None,
                    exact_spread_bump: None,
                    replay_spread_risk_center: false,
                },
            )
            .expect("cached replay")
        };
        let a = replay(&first);
        let b = replay(&second);
        assert_eq!(a.fx_policy(), Some("policy-a"));
        assert_eq!(b.fx_policy(), Some("policy-b"));
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(Arc::ptr_eq(&a, &replay(&first)));
    }

    #[test]
    fn hazard_cache_identity_distinguishes_deal_quote_replay_inputs() {
        let (market, hazard, discount_id) = source_cache_fixture();
        let market = Arc::new(market);
        let cache = HazardRecalibrationCache::default();
        let request = HazardRecalibrationRequest {
            hazard: Arc::clone(&hazard),
            source_market: Arc::clone(&market),
            target_market: market,
            discount_curve_id: discount_id,
            doc_clause: None,
            cds_valuation_convention: None,
            action: HazardRecalibrationAction::SpreadRiskCenterReplay,
            deal_quote_override: None,
        };
        let first = &hazard
            .hazard_calibration()
            .expect("recipe")
            .spread_risk_inputs()[0];
        let base_bp = first.quote["spread_bp"].as_f64().expect("par quote");
        let center = |change| {
            deal_spread_center(
                &cache,
                &request,
                DealCdsQuoteOverride {
                    contract_end: first.pillar_date,
                    spread_bp: base_bp + change,
                },
            )
            .expect("accepted independent center")
        };
        let higher = center(5.0);
        let lower = center(-5.0);
        assert!(Arc::ptr_eq(&higher, &center(5.0)));
        assert!(
            higher.sp(first.pillar_time).expect("survival")
                < lower.sp(first.pillar_time).expect("survival")
        );
        let (_, original, par, _) = recipe_inputs(&higher).expect("updated provenance");
        assert_eq!(original[0].quote.coupon_bp(), base_bp + 5.0);
        assert_eq!(par[0].quote.coupon_bp(), base_bp + 5.0);
    }

    fn source_cache_fixture() -> (MarketContext, Arc<HazardCurve>, CurveId) {
        dependency_fixture(false)
    }

    fn dependency_fixture(upfront: bool) -> (MarketContext, Arc<HazardCurve>, CurveId) {
        let mut document: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/market_bootstrap/03_single_name_hazard.json"
        ))
        .expect("fixture");
        if upfront {
            let quote = document["market_data"]
                .as_array_mut()
                .expect("quotes")
                .iter_mut()
                .find(|quote| quote["id"] == "ISSUER-A-CDS-3Y")
                .expect("3Y quote")
                .as_object_mut()
                .expect("CDS quote");
            quote.remove("spread_bp");
            quote.insert("type".into(), "cds_upfront".into());
            quote.insert("coupon_bp".into(), 100.0.into());
            quote.insert("upfront_basis".into(), "clean".into());
            quote.insert("upfront_fraction".into(), 0.003.into());
        }
        let envelope =
            crate::api::validate::parse_envelope(&document.to_string()).expect("envelope");
        let output = crate::api::engine::calibrate(&envelope).expect("fit");
        assert!(output.result.report.success);
        let market = MarketContext::try_from(output.result.final_market).expect("market");
        let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
        (market, hazard, CurveId::new("USD-OIS"))
    }

    fn dependency_request(upfront: bool) -> HazardRecalibrationRequest {
        let (market, hazard, discount_curve_id) = dependency_fixture(upfront);
        let source_market = Arc::new(market);
        HazardRecalibrationRequest {
            hazard,
            target_market: Arc::clone(&source_market),
            source_market,
            discount_curve_id,
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::DependencyMarketReplay,
        }
    }

    fn shocked_request(
        base: &HazardRecalibrationRequest,
        spec: BumpSpec,
    ) -> HazardRecalibrationRequest {
        let target = base
            .source_market
            .bump([MarketBump::DiscountCurve {
                id: base.discount_curve_id.clone(),
                spec,
            }])
            .expect("bumped discount market");
        HazardRecalibrationRequest {
            target_market: Arc::new(target),
            ..base.clone()
        }
    }

    #[test]
    fn dependency_replay_shares_one_source_and_twenty_four_targets_across_positions() {
        let grid = [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.];
        for upfront in [false, true] {
            let base = dependency_request(upfront);
            let mut requests = Vec::new();
            for bp in [-1.0, 1.0] {
                let buckets = grid.iter().enumerate().map(|(i, &tenor)| {
                    BumpSpec::triangular_key_rate_bucket_bp(
                        grid[..i].last().copied(),
                        tenor,
                        grid.get(i + 1).copied(),
                        bp,
                    )
                });
                for spec in std::iter::once(BumpSpec::parallel_bp(bp)).chain(buckets) {
                    requests.push(shocked_request(&base, spec));
                }
            }
            // Independent cold fits qualify each target, including the original upfront
            // inputs, without consulting the provider's source or target caches.
            HAZARD_REPLAY_CALLS.set(0);
            let reference: Vec<_> = requests
                .iter()
                .map(|request| {
                    recalibrate_from_par_spreads(HazardParRecalibration {
                        hazard: &request.hazard,
                        context: &request.target_market,
                        identity_context: Some(&request.source_market),
                        discount_id: &request.discount_curve_id,
                        recovery_rate: request.hazard.recovery_rate(),
                        doc_clause: None,
                        cds_valuation_convention: None,
                        spread_bump: None,
                        exact_spread_bump: None,
                        replay_spread_risk_center: false,
                    })
                    .expect("independent fit")
                    .iter_knots()
                    .collect::<Vec<_>>()
                })
                .collect();
            assert_eq!(HAZARD_REPLAY_CALLS.get(), if upfront { 72 } else { 48 });
            assert_ne!(
                reference[0], reference[12],
                "parallel shock must move hazard"
            );
            let provider = CachedRecalibrationProvider::default();
            HAZARD_REPLAY_CALLS.set(0);
            for position in 1..=2 {
                for (request, expected) in requests.iter().zip(&reference) {
                    let curve = provider
                        .rebuild_hazard_curve(request)
                        .expect("dependency replay");
                    assert_eq!(&curve.iter_knots().collect::<Vec<_>>(), expected);
                }
                assert_eq!(
                    HAZARD_REPLAY_CALLS.get(),
                    if upfront { 26 } else { 25 },
                    "after position {position}, upfront = {upfront}"
                );
            }
        }
    }

    #[test]
    fn dependency_replay_separates_override_conventions_and_batch_lifetime() {
        let mut request = dependency_request(false);
        let provider = CachedRecalibrationProvider::default();
        HAZARD_REPLAY_CALLS.set(0);
        let first = provider
            .rebuild_hazard_curve(&request)
            .expect("first batch");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            2,
            "equal dependency states still require a target fit"
        );
        let duplicate = provider
            .rebuild_hazard_curve(&request)
            .expect("same request");
        assert!(Arc::ptr_eq(&first, &duplicate));
        let other = CachedRecalibrationProvider::default()
            .rebuild_hazard_curve(&request)
            .expect("second batch");
        assert!(!Arc::ptr_eq(&first, &other));
        assert_eq!(HAZARD_REPLAY_CALLS.get(), 4);

        request.cds_valuation_convention = Some(CdsValuationConvention::IsdaDirty);
        assert!(provider.rebuild_hazard_curve(&request).is_err());
        request.cds_valuation_convention = None;
        request.doc_clause = Some(CdsDocClause::Cr14);
        assert!(provider.rebuild_hazard_curve(&request).is_err());
        request.doc_clause = None;
        let bucket = &provider
            .hazard_spread_risk_buckets(&request.hazard)
            .expect("pillars")[0];
        request.deal_quote_override = Some(DealCdsQuoteOverride {
            contract_end: bucket.pillar_date,
            spread_bp: 85.,
        });
        let higher = provider
            .rebuild_hazard_curve(&request)
            .expect("replacement quote");
        assert!(
            higher.sp(bucket.pillar_time).expect("changed survival")
                < first.sp(bucket.pillar_time).expect("original survival")
        );
        assert!(Arc::ptr_eq(
            &higher,
            &provider
                .rebuild_hazard_curve(&request)
                .expect("repeat override")
        ));
    }

    #[test]
    fn dependency_replay_concurrent_targets_share_source_and_retry_failed_identity() {
        let base = dependency_request(false);
        let requests = [-100.0, 100.0].map(|bp| shocked_request(&base, BumpSpec::parallel_bp(bp)));
        let provider = CachedRecalibrationProvider::default();
        let results = std::thread::scope(|scope| {
            let handles = [&requests[0], &requests[1], &requests[0], &requests[1]].map(|request| {
                let provider = &provider;
                scope.spawn(move || {
                    HAZARD_REPLAY_CALLS.set(0);
                    let curve = provider
                        .rebuild_hazard_curve(request)
                        .expect("concurrent replay");
                    (curve, HAZARD_REPLAY_CALLS.get())
                })
            });
            handles.map(|worker| worker.join().expect("worker"))
        });
        assert_eq!(results.iter().map(|(_, count)| count).sum::<usize>(), 3);
        assert!(Arc::ptr_eq(&results[0].0, &results[2].0));
        assert!(Arc::ptr_eq(&results[1].0, &results[3].0));
        assert!(!Arc::ptr_eq(&results[0].0, &results[1].0));

        let stale = HazardRecalibrationRequest {
            source_market: Arc::clone(&requests[1].target_market),
            ..requests[0].clone()
        };
        HAZARD_REPLAY_CALLS.set(0);
        for _ in 0..2 {
            let error = provider
                .rebuild_hazard_curve(&stale)
                .expect_err("unqualified source");
            assert!(error.to_string().contains("zero-shock hazard replay"));
        }
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            2,
            "failed identity checks must retry"
        );
    }

    #[test]
    fn source_replay_rejects_relabelled_clock_clause_and_corrupted_spread_center() {
        use finstack_quant_core::dates::DayCount;
        let (market, hazard, discount_id) = source_cache_fixture();
        let bump = QuoteBump::ParallelBp(0.0);
        let recipe = hazard.hazard_calibration().expect("recipe");
        let stored_clock = hazard.day_count();
        let other_clock = if stored_clock == DayCount::Act365F {
            DayCount::Act360
        } else {
            DayCount::Act365F
        };
        let relabelled = hazard
            .to_builder_with_id(hazard.id().clone())
            .day_count(other_clock)
            .hazard_calibration(recipe.clone())
            .build()
            .expect("relabelled curve");
        let error = bump_hazard_spreads(&relabelled, &market, &bump, &discount_id, None, None)
            .expect_err("zero bump must reproduce date-based survival");
        assert!(error.to_string().contains("zero-shock hazard replay"));
        let error = bump_hazard_spreads(
            &hazard,
            &market,
            &bump,
            &discount_id,
            Some(CdsDocClause::Cr14),
            None,
        )
        .expect_err("economic clause must match exactly");
        assert!(error.to_string().contains("documentation clause"));

        let mut par = recipe.spread_risk_inputs().to_vec();
        par[0].quote["spread_bp"] = serde_json::json!(732.0);
        let stale = HazardCalibrationRecipe::new(
            recipe.hazard_params().clone(),
            recipe.calibration_inputs().to_vec(),
            par,
            recipe.calibration_config().clone(),
        )
        .expect("structural recipe");
        let wrong_center = hazard
            .to_builder_with_id(hazard.id().clone())
            .hazard_calibration(stale)
            .build()
            .expect("stale spread center");
        assert!(
            bump_hazard_spreads(&wrong_center, &market, &bump, &discount_id, None, None).is_err()
        );
    }

    #[test]
    fn source_cache_shares_identity_across_bucket_order_and_zero_bumps() {
        let (market, hazard, discount_id) = source_cache_fixture();
        let request = HazardParRecalibration {
            hazard: &hazard,
            context: &market,
            identity_context: None,
            discount_id: &discount_id,
            recovery_rate: hazard.recovery_rate(),
            doc_clause: None,
            cds_valuation_convention: None,
            spread_bump: None,
            exact_spread_bump: None,
            replay_spread_risk_center: false,
        };
        let expected: Vec<_> = (0..5)
            .map(|index| {
                recalibrate_from_par_spreads(HazardParRecalibration {
                    exact_spread_bump: Some((index, 1.0)),
                    ..request
                })
                .expect("uncached")
            })
            .collect();
        HAZARD_REPLAY_CALLS.set(0);
        let cache = HazardRecalibrationCache::default();
        let actual: Vec<_> = (0..5)
            .map(|index| {
                recalibrate_from_par_spreads_cached(
                    &cache,
                    HazardParRecalibration {
                        exact_spread_bump: Some((index, 1.0)),
                        ..request
                    },
                )
                .expect("cached")
            })
            .collect();
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            6,
            "B+1 actual full replay solves"
        );
        for index in (0..5).rev() {
            let again = recalibrate_from_par_spreads_cached(
                &cache,
                HazardParRecalibration {
                    exact_spread_bump: Some((index, 1.0)),
                    ..request
                },
            )
            .expect("repeat");
            assert!(Arc::ptr_eq(&again, &actual[index]));
            assert_eq!(
                finstack_quant_core::canonical::content_hash(actual[index].as_ref()).expect("hash"),
                finstack_quant_core::canonical::content_hash(&expected[index]).expect("hash")
            );
        }
        let zero = recalibrate_from_par_spreads_cached(&cache, request).expect("zero");
        require_zero_shock_identity(&hazard, &zero).expect("identity");
        assert_eq!(HAZARD_REPLAY_CALLS.get(), 6, "zero and hits do not replay");
        assert_eq!(cache.sources.len(), 1);
        let invalid = HazardParRecalibration {
            exact_spread_bump: Some((100, 1.0)),
            ..request
        };
        let first = recalibrate_from_par_spreads_cached(&cache, invalid)
            .expect_err("bad index")
            .to_string();
        let second = recalibrate_from_par_spreads_cached(&cache, invalid)
            .expect_err("retry bad index")
            .to_string();
        assert_eq!(first, second);
        assert_eq!(HAZARD_REPLAY_CALLS.get(), 6);
    }

    #[test]
    fn source_cache_concurrent_distinct_and_duplicate_bumps_solve_b_plus_one() {
        let (market, hazard, discount_id) = source_cache_fixture();
        let cache = HazardRecalibrationCache::default();
        let results = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..10)
                .map(|i| {
                    let (market, hazard, discount_id, cache) =
                        (&market, &hazard, &discount_id, &cache);
                    scope.spawn(move || {
                        HAZARD_REPLAY_CALLS.set(0);
                        let curve = recalibrate_from_par_spreads_cached(
                            cache,
                            HazardParRecalibration {
                                hazard,
                                context: market,
                                identity_context: None,
                                discount_id,
                                recovery_rate: hazard.recovery_rate(),
                                doc_clause: None,
                                cds_valuation_convention: None,
                                spread_bump: None,
                                exact_spread_bump: Some((i % 5, 1.0)),
                                replay_spread_risk_center: false,
                            },
                        )
                        .expect("concurrent fit");
                        (curve, HAZARD_REPLAY_CALLS.get())
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|w| w.join().expect("worker"))
                .collect::<Vec<_>>()
        });
        assert_eq!(results.iter().map(|(_, calls)| calls).sum::<usize>(), 6);
        assert_eq!(cache.sources.len(), 1);
        for i in 0..5 {
            assert!(Arc::ptr_eq(&results[i].0, &results[i + 5].0));
        }
    }

    #[test]
    fn source_cache_separates_identity_and_target_dependencies_and_retries_failures() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        let (market, hazard, discount_id) = source_cache_fixture();
        let cache = HazardRecalibrationCache::default();
        let request = HazardParRecalibration {
            hazard: &hazard,
            context: &market,
            identity_context: None,
            discount_id: &discount_id,
            recovery_rate: hazard.recovery_rate(),
            doc_clause: None,
            cds_valuation_convention: None,
            spread_bump: None,
            exact_spread_bump: Some((0, 1.0)),
            replay_spread_risk_center: false,
        };
        let base = recalibrate_from_par_spreads_cached(&cache, request).expect("warm");
        let replacement = DiscountCurve::builder(discount_id.clone())
            .base_date(hazard.base_date())
            .knots([(0.0, 1.0), (20.0, 0.7)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let changed = market
            .clone()
            .insert(replacement)
            .expect("insert market curve");
        HAZARD_REPLAY_CALLS.set(0);
        let shocked = recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                context: &changed,
                identity_context: Some(&market),
                ..request
            },
        )
        .expect("target discount");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            1,
            "identity uses original market and is reused"
        );
        assert_eq!(cache.sources.len(), 1);
        assert_ne!(
            base.iter_knots().collect::<Vec<_>>(),
            shocked.iter_knots().collect::<Vec<_>>()
        );
        let wrong_identity = HazardParRecalibration {
            identity_context: Some(&changed),
            ..request
        };
        HAZARD_REPLAY_CALLS.set(0);
        let first = recalibrate_from_par_spreads_cached(&cache, wrong_identity)
            .expect_err("identity changed")
            .to_string();
        let second = recalibrate_from_par_spreads_cached(&cache, wrong_identity)
            .expect_err("failed identity retries")
            .to_string();
        assert_eq!(first, second);
        assert!(first.contains("zero-shock hazard replay"));
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            2,
            "failed computations are not cached"
        );
        assert!(Arc::ptr_eq(
            &base,
            &recalibrate_from_par_spreads_cached(&cache, request).expect("healthy key")
        ));

        let different_seed = market
            .clone()
            .insert(hazard.with_parallel_hazard_rate_bump_bp(1.0).expect("seed"))
            .expect("insert market curve");
        HAZARD_REPLAY_CALLS.set(0);
        recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                context: &different_seed,
                identity_context: Some(&market),
                ..request
            },
        )
        .expect("target seed");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            1,
            "target seed invalidates only target result"
        );
        HAZARD_REPLAY_CALLS.set(0);
        recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                context: &different_seed,
                ..request
            },
        )
        .expect("identity seed");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            2,
            "identity seed invalidates source proof"
        );
        HAZARD_REPLAY_CALLS.set(0);
        let recovery = recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                recovery_rate: 0.3,
                ..request
            },
        )
        .expect("recovery target");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            1,
            "target recovery shares source proof"
        );
        assert_eq!(recovery.recovery_rate(), 0.3);

        HAZARD_REPLAY_CALLS.set(0);
        recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                exact_spread_bump: None,
                ..request
            },
        )
        .expect("zero");
        assert_eq!(HAZARD_REPLAY_CALLS.get(), 0);
        recalibrate_from_par_spreads_cached(
            &cache,
            HazardParRecalibration {
                exact_spread_bump: None,
                replay_spread_risk_center: true,
                ..request
            },
        )
        .expect("risk center");
        assert_eq!(
            HAZARD_REPLAY_CALLS.get(),
            1,
            "risk-center mode has a distinct result key"
        );
    }
}
