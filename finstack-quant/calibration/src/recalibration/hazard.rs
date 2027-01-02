//! Hazard-curve replay from stored CDS quotes.

use super::cache::KeyedOnceCache;
use super::ensure_replay_fit_accepted;
use crate::CalibrationConfig;
use crate::api::schema::{HazardCurveParams, StepParams};
use crate::quotes::CdsQuote;
use crate::quotes::MarketQuote;
use crate::quotes::Pillar;
use crate::step_runtime;
use crate::targets::hazard::{HazardCurveTarget, HazardFitCheck, ReplayQuote};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    CalibrationOutcome, HazardCalibrationOrigin, HazardCalibrationRecipe, HazardCurve,
};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations_core::recalibration::{
    DealCdsQuoteOverride, HazardRecalibrationAction, HazardRecalibrationRequest,
    HazardSpreadRiskBucket, QuoteBump,
};
use std::sync::Arc;

#[cfg(test)]
thread_local! {static HAZARD_REPLAY_CALLS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};}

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

impl HazardSourceKey {
    fn new(request: &HazardRecalibrationRequest) -> finstack_quant_core::Result<Self> {
        Ok(Self {
            source: finstack_quant_core::canonical::content_hash(request.hazard.as_ref())?,
            discount_id: request.discount_curve_id.clone(),
            dependencies: hazard_dependencies(request, &request.source_market)?,
            doc_clause: request.doc_clause,
            cds_valuation_convention: request.cds_valuation_convention,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HazardReplayKey {
    source: HazardSourceKey,
    target: HazardDependencies,
    recovery_rate: u64,
    shifts: Option<Vec<u64>>,
}

/// A recipe proved to reproduce its own curve.
struct HazardSource {
    params: HazardCurveParams,
    calibration_inputs: Vec<ReplayQuote>,
    spread_risk_inputs: Vec<ReplayQuote>,
    config: CalibrationConfig,
    par_center: Arc<HazardCurve>,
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
    entries: KeyedOnceCache<HazardReplayKey, HazardCurve>,
    sources: KeyedOnceCache<HazardSourceKey, HazardSource>,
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
    request: &HazardRecalibrationRequest,
    context: &MarketContext,
) -> finstack_quant_core::Result<HazardDependencies> {
    let discount_id = &request.discount_curve_id;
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
            .get_hazard(request.hazard.id())
            .ok()
            .map(|curve| finstack_quant_core::canonical::content_hash(curve.as_ref()))
            .transpose()?,
    })
}

/// Rebuild the curve `request` asks for.
///
/// The stored recipe must first reproduce its curve on the source market. That
/// proof and every finished replay are shared through `cache`.
pub(super) fn rebuild_hazard_curve(
    cache: &HazardRecalibrationCache,
    request: &HazardRecalibrationRequest,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    let is_time_roll = matches!(request.action, HazardRecalibrationAction::TimeRollReplay);
    if let Some(replacement) = request.deal_quote_override {
        if is_time_roll {
            return Err(finstack_quant_core::Error::Validation(
                "hazard horizon replay does not accept deal quote overrides".to_string(),
            ));
        }
        return rebuild_hazard_curve(
            cache,
            &HazardRecalibrationRequest {
                hazard: deal_spread_center(cache, request, replacement)?,
                deal_quote_override: None,
                ..request.clone()
            },
        );
    }

    let source_key = HazardSourceKey::new(request)?;
    let source = cache
        .sources
        .get_or_compute(source_key.clone(), || validate_replay_source(request))?;
    if is_time_roll {
        return replay_at_horizon(request, &source).map(Arc::new);
    }

    let mut params = source.params.clone();
    if let HazardRecalibrationAction::RecoveryRateReplay { recovery_rate } = request.action {
        if !(0.0..1.0).contains(&recovery_rate) {
            return Err(finstack_quant_core::Error::Validation(
                "hazard recovery replay requires a finite recovery rate in [0, 1)".to_string(),
            ));
        }
        params.recovery_rate = recovery_rate;
    }
    let shifts = spread_shifts(&source.spread_risk_inputs, &request.action)?;
    let target = hazard_dependencies(request, &request.target_market)?;
    if matches!(
        request.action,
        HazardRecalibrationAction::RecoveryRateReplay { .. }
    ) && target.discount != source_key.dependencies.discount
    {
        return Err(finstack_quant_core::Error::Validation(
            "hazard recovery replay requires an unchanged discount dependency".into(),
        ));
    }

    // Reuse the verified par-risk fit only on its own market. An original
    // upfront observation and its par-risk quote have different replay bases.
    let is_bump = matches!(
        request.action,
        HazardRecalibrationAction::SpreadBump(_)
            | HazardRecalibrationAction::ExactQuoteIndexBump { .. }
    );
    if is_bump && target == source_key.dependencies && shifts.iter().flatten().all(|bp| *bp == 0.0)
    {
        return Ok(Arc::clone(&source.par_center));
    }

    let key = HazardReplayKey {
        source: source_key,
        target,
        recovery_rate: params.recovery_rate.to_bits(),
        shifts: shifts
            .as_ref()
            .map(|shifts| shifts.iter().map(|bp| bp.to_bits()).collect()),
    };
    cache.entries.get_or_compute(key, || {
        let quotes = requested_quotes(
            &source.calibration_inputs,
            &source.spread_risk_inputs,
            shifts.as_deref(),
        )?;
        refit(
            &request.hazard,
            &request.target_market,
            params,
            &source.config,
            quotes,
            None,
        )
    })
}

pub(super) fn get_hazard_discount_curve_id(
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<CurveId> {
    Ok(recipe_inputs(hazard)?.0.discount_curve_id)
}

fn required_recipe(hazard: &HazardCurve) -> finstack_quant_core::Result<&HazardCalibrationRecipe> {
    hazard.hazard_calibration().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' has no lossless calibration recipe; quote-space spread risk is unavailable",
            hazard.id()
        ))
    })
}

fn recipe_inputs(
    hazard: &HazardCurve,
) -> finstack_quant_core::Result<(
    HazardCurveParams,
    Vec<ReplayQuote>,
    Vec<ReplayQuote>,
    CalibrationConfig,
)> {
    let recipe = required_recipe(hazard)?;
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
    crate::targets::curve_record::require_complete(
        recipe.calibration_config(),
        &config,
        "hazard calibration configuration",
    )?;
    crate::targets::curve_record::require_complete(
        recipe.hazard_params(),
        &params,
        "hazard calibration parameters",
    )?;
    if spread_risk_inputs
        .iter()
        .any(|input| !matches!(input.quote, CdsQuote::CdsParSpread { .. }))
    {
        return Err(finstack_quant_core::Error::Validation(
            "hazard spread-risk inputs must contain par quotes".to_string(),
        ));
    }
    for input in &calibration_inputs {
        input.quote.validate()?;
        if matches!(input.quote, CdsQuote::CdsQuotedSpread { .. })
            && !config.hazard_curve.index_settlement
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard replay requires index settlement for conventional spread '{}'",
                input.quote.id()
            )));
        }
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

/// Rebuild each spread-risk quote as its own dated contract traded on `as_of`,
/// quoted at its par spread on `market`. `None` marks a contract that has matured.
fn par_quotes_at(
    params: &HazardCurveParams,
    config: &CalibrationConfig,
    quotes: &[ReplayQuote],
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<Vec<Option<CdsQuote>>> {
    let build_ctx = crate::build::CreditBuildCtx::new(
        as_of,
        params.notional,
        params.discount_curve_id.clone(),
        params.curve_id.clone(),
    )
    .with_cds_valuation_convention(params.cds_valuation_convention);
    quotes
        .iter()
        .map(|input| {
            if input.pillar_date <= as_of {
                return Ok(None);
            }
            let dated = |spread_bp| {
                input
                    .quote
                    .to_par_spread_quote(Pillar::Date(input.pillar_date), spread_bp)
            };
            let par = crate::targets::hazard::pillar_par_spread(
                &dated(input.quote.coupon_bp()),
                &build_ctx,
                market,
                params.recovery_rate,
                config.hazard_curve.index_settlement,
            )?;
            Ok(Some(dated(par)))
        })
        .collect()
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
    let (params, _, quotes, config) = recipe_inputs(hazard)?;
    if as_of < params.base_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "pillar par spreads of '{}' requested at {as_of}, before its calibration date {}",
            hazard.id(),
            params.base_date
        )));
    }
    Ok(par_quotes_at(&params, &config, &quotes, market, as_of)?
        .iter()
        .map(|quote| quote.as_ref().map(CdsQuote::coupon_bp))
        .collect())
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
    let maturity = finstack_quant_valuations_credit::CdsDateRegime::Standard.maturity(
        params.base_date,
        finstack_quant_valuations_credit::cds::CdsMaturity::Tenor(*tenor),
    )?;
    Ok(Some(hazard.day_count().year_fraction(
        params.base_date,
        maturity,
        finstack_quant_core::dates::DayCountContext::default(),
    )?))
}

/// Qualify the market curve first, then fit the spread-risk quotes with the deal's
/// own spread in place of the one at its contractual end date.
fn deal_spread_center(
    cache: &HazardRecalibrationCache,
    request: &HazardRecalibrationRequest,
    replacement: DealCdsQuoteOverride,
) -> finstack_quant_core::Result<Arc<HazardCurve>> {
    let key = HazardSourceKey::new(request)?;
    let DealCdsQuoteOverride {
        contract_end,
        spread_bp,
    } = replacement;
    cache
        .deal_centers
        .get_or_compute((key.clone(), contract_end, spread_bp.to_bits()), || {
            let source = cache
                .sources
                .get_or_compute(key, || validate_replay_source(request))?;
            let invalid = |problem| {
                Err(finstack_quant_core::Error::Validation(format!(
                    "CDS quote override for '{}' {problem} contractual date {contract_end}",
                    request.hazard.id()
                )))
            };
            let mut quotes = original_quotes(&source.spread_risk_inputs);
            let mut matches = source
                .spread_risk_inputs
                .iter()
                .zip(&mut quotes)
                .filter(|(input, _)| input.pillar_date == contract_end);
            let Some((_, quote)) = matches.next() else {
                return invalid("has no exact spread-risk replay pillar for");
            };
            if matches.next().is_some() {
                return invalid("matches several spread-risk replay pillars for");
            }
            *quote = quote.to_par_spread_quote(quote.pillar().clone(), spread_bp);
            quote.validate()?;
            refit(
                &request.hazard,
                &request.source_market,
                source.params.clone(),
                &source.config,
                quotes,
                None,
            )
        })
}

/// Return the exact, deterministically ordered spread-risk replay bindings.
///
/// # Arguments
///
/// * `hazard` - Curve retaining the original CDS recipe. Each bucket
///   identifies a quote and its resolved date and time in curve years.
///
/// # Errors
///
/// Rejects missing recipes or observations inconsistent with their resolved terms.
pub fn hazard_spread_risk_buckets(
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
            quote_tenor: match input.quote.pillar() {
                Pillar::Tenor(tenor) => Some(*tenor),
                Pillar::Date(_) => None,
            },
        })
        .collect())
}

/// Basis-point shift of each spread-risk quote, or `None` for an action that
/// replays the original quotes.
fn spread_shifts(
    quotes: &[ReplayQuote],
    action: &HazardRecalibrationAction,
) -> finstack_quant_core::Result<Option<Vec<f64>>> {
    let invalid = |message| Err(finstack_quant_core::Error::Validation(message));
    let mut shifts = vec![0.0; quotes.len()];
    match action {
        HazardRecalibrationAction::TimeRollReplay
        | HazardRecalibrationAction::DependencyMarketReplay
        | HazardRecalibrationAction::RecoveryRateReplay { .. } => return Ok(None),
        HazardRecalibrationAction::SpreadRiskCenterReplay => {}
        HazardRecalibrationAction::ExactQuoteIndexBump {
            quote_index,
            bump_bp,
        } => {
            if !bump_bp.is_finite() {
                return invalid("exact quote bump must be finite".to_string());
            }
            let Some(shift) = shifts.get_mut(*quote_index) else {
                return invalid(format!(
                    "hazard spread-risk quote index {quote_index} is out of range ({} quotes)",
                    quotes.len()
                ));
            };
            *shift = *bump_bp;
        }
        HazardRecalibrationAction::SpreadBump(bump) => {
            bump.validate()?;
            match bump {
                QuoteBump::ParallelBp(bp) => shifts.fill(*bp),
                QuoteBump::TenorsBp(targets) => {
                    if targets.is_empty() {
                        return invalid(
                            "hazard quote bump requires at least one exact pillar".into(),
                        );
                    }
                    for (position, (tenor, bp)) in targets.iter().enumerate() {
                        if targets[..position].iter().any(|(seen, _)| seen == tenor) {
                            return invalid(format!(
                                "duplicate hazard tenor quote bump target {tenor}"
                            ));
                        }
                        let mut matched = false;
                        for (shift, input) in shifts.iter_mut().zip(quotes) {
                            if input.pillar_time == *tenor {
                                if matched {
                                    return invalid(format!(
                                        "ambiguous hazard tenor quote bump target {tenor}"
                                    ));
                                }
                                *shift = *bp;
                                matched = true;
                            }
                        }
                        if !matched {
                            return invalid(format!(
                                "hazard tenor quote bump target {tenor} did not match any exact calibration pillar"
                            ));
                        }
                    }
                }
                QuoteBump::RateQuoteBp { .. } => {
                    return invalid(
                        "hazard spread replay requires a hazard quote target".to_string(),
                    );
                }
            }
        }
    }
    Ok(Some(shifts))
}

fn original_quotes(inputs: &[ReplayQuote]) -> Vec<CdsQuote> {
    inputs.iter().map(|input| input.quote.clone()).collect()
}

fn requested_quotes(
    original: &[ReplayQuote],
    par: &[ReplayQuote],
    shifts: Option<&[f64]>,
) -> finstack_quant_core::Result<Vec<CdsQuote>> {
    match shifts {
        None => Ok(original_quotes(original)),
        Some(shifts) => par
            .iter()
            .zip(shifts)
            .map(|(input, bp)| input.quote.bump_spread_bp(*bp))
            .collect(),
    }
}

fn verify_discounted_fit(
    hazard: &HazardCurve,
    outcome: &CalibrationOutcome,
    discount_id: &CurveId,
    market: &MarketContext,
    config: &CalibrationConfig,
) -> finstack_quant_core::Result<()> {
    use crate::targets::curve_record;
    let dependency = curve_record::discount(market, discount_id)?;
    curve_record::verify(
        hazard,
        outcome,
        &std::collections::BTreeMap::from([(discount_id.to_string(), dependency)]),
        config.hazard_curve.validation_tolerance,
        "hazard",
    )
}

/// Bind a recorded hazard fit to its own source market without rerunning
/// calibration. A price shock may have changed discounting since this fit.
///
/// # Arguments
///
/// * `before` - Hazard evaluator and fitted CDS recipe entering this action.
/// * `discount_id` - Discount dependency explicitly selected for the refit.
/// * `source_market` - Snapshot at the fit supplying the discount evaluator,
///   captured before any subsequent shocks to that dependency.
///
/// # Errors
///
/// Rejects missing or stale fit evidence and any discount mismatch.
pub fn verify_hazard_source(
    before: &HazardCurve,
    discount_id: &CurveId,
    source_market: &MarketContext,
) -> finstack_quant_core::Result<()> {
    let (params, original, _, config) = recipe_inputs(before)?;
    if before.id() != &params.curve_id
        || before.base_date() != params.base_date
        || discount_id != &params.discount_curve_id
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard source '{}' differs from its declared curve, date or discount",
            before.id()
        )));
    }
    let HazardCalibrationOrigin::Fit(outcome) = required_recipe(before)?.execution() else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard source '{}' requires original execution evidence",
            before.id()
        )));
    };
    verify_discounted_fit(before, outcome, discount_id, source_market, &config)?;
    let source = source_market.get_hazard(before.id())?;
    if finstack_quant_core::canonical::to_canonical_bytes(source.as_ref())?
        != finstack_quant_core::canonical::to_canonical_bytes(before)?
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "zero-shock hazard replay differs from the retained source for '{}'",
            before.id()
        )));
    }
    HazardCurveTarget::verify_fit_observations(
        before,
        outcome,
        &params,
        &config,
        &original,
        HazardFitCheck::ReportEvidence,
    )?;
    Ok(())
}

/// Check the recorded terms and observations of a delivered refit against
/// its requested action and staged discount state. For horizon requoting
/// this checks the surviving dated contracts and par basis. The caller
/// must also apply [`qualify_horizon_replay`] to verify the dated errors.
/// A captured opening market also requires [`verify_hazard_source`].
/// This checks publication evidence without authorizing a future replay.
///
/// # Arguments
///
/// * `before` - Hazard immediately before the action, including original
///   observations and resolved par-risk coordinates.
/// * `after` - Delivered hazard and the target fit's construction record.
/// * `discount_id` - Explicit identifier required in both fit records.
/// * `market` - Snapshot supplying the discount evaluator at this action.
/// * `action` - Original-form refit, recovery fraction, par spread bp moves
///   or an explicit horizon requote.
///
/// # Errors
///
/// Rejects a mismatched fit, dependency, quote list, recovery or policy.
pub fn verify_hazard_refit(
    before: &HazardCurve,
    after: &HazardCurve,
    discount_id: &CurveId,
    market: &MarketContext,
    action: &HazardRecalibrationAction,
) -> finstack_quant_core::Result<()> {
    verify_hazard_transition(before, after, discount_id, action)?;
    verify_hazard_discount(after, discount_id, market)
}

/// Bind a hazard fit's retained discount dependency to a staged market.
/// Use after [`verify_hazard_transition`] when an application envelope
/// supplies the market separately from the admitted standalone report.
///
/// # Arguments
///
/// * `after` - Delivered hazard curve retaining the fitted dependency.
/// * `discount_id` - Explicit discount identifier in the replay request.
/// * `market` - Discount evaluator snapshot at this step of the application.
///
/// # Errors
///
/// Rejects missing fit evidence or a different discount evaluator.
pub fn verify_hazard_discount(
    after: &HazardCurve,
    discount_id: &CurveId,
    market: &MarketContext,
) -> finstack_quant_core::Result<()> {
    use crate::targets::curve_record;
    let HazardCalibrationOrigin::Fit(closing) = required_recipe(after)?.execution() else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard '{}' requires target fit evidence",
            after.id()
        )));
    };
    let dependency = curve_record::discount(market, discount_id)?;
    curve_record::verify_dependencies(
        closing,
        &std::collections::BTreeMap::from([(discount_id.to_string(), dependency)]),
        "hazard",
    )
}

/// Check both recorded fits and derive the requested quote vector from the
/// opening observations. Standalone reports have no external discount market.
/// Use [`verify_hazard_refit`] when that market is also available.
///
/// # Arguments
///
/// * `before` - Fitted source hazard including its original and par-risk quotes.
/// * `after` - Delivered hazard and the solved quote vector.
/// * `discount_id` - Explicit identifier required in both fit records.
/// * `action` - Original-form refit, fractional recovery, par spread moves
///   in basis points or an explicitly elected horizon requote.
///
/// # Errors
///
/// Rejects mismatched fit records, quote terms, policies or delivered shocks.
pub fn verify_hazard_transition(
    before: &HazardCurve,
    after: &HazardCurve,
    discount_id: &CurveId,
    action: &HazardRecalibrationAction,
) -> finstack_quant_core::Result<()> {
    use crate::targets::curve_record;
    let invalid = || {
        finstack_quant_core::Error::Validation(format!(
            "hazard replay for '{}' differs from its declared action or fit",
            before.id()
        ))
    };
    let source = required_recipe(before)?;
    let delivered = required_recipe(after)?;
    let (HazardCalibrationOrigin::Fit(opening), HazardCalibrationOrigin::Fit(closing)) =
        (source.execution(), delivered.execution())
    else {
        return Err(invalid());
    };
    let (mut params, original, par, config) = recipe_inputs(before)?;
    if before.id() != after.id()
        || before.id() != &params.curve_id
        || before.base_date() != params.base_date
        || before.fx_policy() != after.fx_policy()
        || discount_id != &params.discount_curve_id
        || !curve_record::same_payload(source.calibration_config(), delivered.calibration_config())
        || opening.dependencies.len() != 1
        || !opening.dependencies.contains_key(discount_id.as_str())
        || closing.dependencies.len() != 1
        || !closing.dependencies.contains_key(discount_id.as_str())
    {
        return Err(invalid());
    }
    curve_record::verify_fit(
        before,
        opening,
        config.hazard_curve.validation_tolerance,
        "hazard",
    )?;
    HazardCurveTarget::verify_fit_observations(
        before,
        opening,
        &params,
        &config,
        &original,
        HazardFitCheck::ReportEvidence,
    )?;
    if let HazardRecalibrationAction::RecoveryRateReplay { recovery_rate } = action {
        if !(0.0..1.0).contains(recovery_rate) {
            return Err(invalid());
        }
        curve_record::verify_dependencies(closing, &opening.dependencies, "hazard")?;
        params.recovery_rate = *recovery_rate;
    }
    let horizon = matches!(action, HazardRecalibrationAction::TimeRollReplay);
    let quotes = if horizon {
        if after.base_date() <= before.base_date() {
            return Err(invalid());
        }
        params.base_date = after.base_date();
        // Rebuild the hypothetical CDSs on the conditioned source and
        // retained horizon discount. The application separately binds the
        // latter to the staged market. Neither delivered quote vector nor
        // the fitted hazard may supply the par spreads being verified.
        let market = curve_record::discount_market(closing, discount_id)?
            .insert(before.condition(params.base_date)?)?;
        let expected: Vec<_> = par_quotes_at(&params, &config, &par, &market, params.base_date)?
            .into_iter()
            .flatten()
            .collect();
        if expected.is_empty() {
            return Err(invalid());
        }
        expected
    } else {
        let shifts = spread_shifts(&par, action)?;
        requested_quotes(&original, &par, shifts.as_deref())?
    };
    curve_record::require_complete(
        delivered.hazard_params(),
        &params,
        "hazard replay parameters",
    )?;
    if after.base_date() != params.base_date || quotes.len() != delivered.calibration_inputs().len()
    {
        return Err(invalid());
    }
    for ((expected, binding), actual) in quotes
        .iter()
        .zip(
            original
                .iter()
                .filter(|q| !horizon || q.pillar_date > params.base_date),
        )
        .zip(delivered.calibration_inputs())
    {
        if binding.pillar_date != actual.pillar_date
            || (!horizon && binding.pillar_time != actual.pillar_time)
        {
            return Err(invalid());
        }
        curve_record::require_complete(
            &actual.quote,
            &expected.with_recovery_rate(params.recovery_rate),
            "hazard replay quote",
        )?;
    }
    curve_record::verify_fit(
        after,
        closing,
        config.hazard_curve.validation_tolerance,
        "hazard",
    )?;
    let (_, fitted, _, _) = recipe_inputs(after)?;
    HazardCurveTarget::verify_fit_observations(
        after,
        closing,
        &params,
        &config,
        &fitted,
        HazardFitCheck::ReportEvidence,
    )?;
    Ok(())
}

/// Calibrate `quotes` on `market` under `params`, keeping the FX policy of `hazard`.
fn refit(
    hazard: &HazardCurve,
    market: &MarketContext,
    params: HazardCurveParams,
    config: &CalibrationConfig,
    quotes: Vec<CdsQuote>,
    par_center: Option<&HazardCurve>,
) -> finstack_quant_core::Result<HazardCurve> {
    #[cfg(test)]
    HAZARD_REPLAY_CALLS.set(HAZARD_REPLAY_CALLS.get() + 1);
    let quotes: Vec<_> = quotes
        .iter()
        .map(|quote| MarketQuote::Cds(quote.with_recovery_rate(params.recovery_rate)))
        .collect();
    let curve_id = params.curve_id.clone();
    let discount_id = params.discount_curve_id.clone();
    let (context, report) = step_runtime::execute_replay(
        &StepParams::Hazard(params),
        &quotes,
        market,
        config,
        par_center,
    )?;
    ensure_replay_fit_accepted(curve_id.as_str(), &report)?;
    let refitted = context.get_hazard(curve_id.as_str())?;
    let delivered = refitted
        .to_builder_with_id(curve_id)
        .hazard_calibration_opt(refitted.hazard_calibration().cloned())
        .fx_policy_opt(hazard.fx_policy().map(ToOwned::to_owned))
        .build()?;
    let HazardCalibrationOrigin::Fit(record) = required_recipe(&delivered)?.execution() else {
        return Err(finstack_quant_core::Error::Validation(
            "hazard replay returned no fitted construction record".into(),
        ));
    };
    if record.residuals_per_unit != report.residuals {
        return Err(finstack_quant_core::Error::Validation(
            "hazard replay quote residuals disagree with the delivered fit report".into(),
        ));
    }
    let dependency = crate::targets::curve_record::discount(market, &discount_id)?;
    crate::targets::curve_record::verify(
        &delivered,
        record,
        &std::collections::BTreeMap::from([(discount_id.to_string(), dependency)]),
        config.hazard_curve.validation_tolerance,
        "hazard",
    )?;
    Ok(delivered)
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
                let h_scale = expected_h.abs().max(replayed_h.abs()).max(1.0);
                expected_t.to_bits() == replayed_t.to_bits()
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

/// Prove that the recipe reproduces its curve on the source market, under the
/// conventions the caller asserts.
fn validate_replay_source(
    request: &HazardRecalibrationRequest,
) -> finstack_quant_core::Result<HazardSource> {
    let recipe = required_recipe(&request.hazard)?;
    let HazardCalibrationOrigin::Fit(outcome) = recipe.execution() else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' has only benchmark observations; replay requires original execution evidence",
            request.hazard.id()
        )));
    };
    if !outcome.accepted {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' failed original fit acceptance",
            request.hazard.id()
        )));
    }
    let (params, calibration_inputs, spread_risk_inputs, config) = recipe_inputs(&request.hazard)?;
    if &params.curve_id != request.hazard.id() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard replay recipe curve ID '{}' does not match stored curve '{}'",
            params.curve_id,
            request.hazard.id()
        )));
    }
    if params.discount_curve_id != request.discount_curve_id {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard replay requires discount curve '{}', not '{}'",
            params.discount_curve_id, request.discount_curve_id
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

    let replay = |inputs: &[ReplayQuote], par_center: Option<&HazardCurve>| {
        let replayed = refit(
            &request.hazard,
            &request.source_market,
            params.clone(),
            &config,
            original_quotes(inputs),
            par_center,
        )?;
        require_zero_shock_identity(&request.hazard, &replayed)?;
        Ok::<_, finstack_quant_core::Error>(replayed)
    };
    let original = replay(&calibration_inputs, None)?;
    verify_discounted_fit(
        &request.hazard,
        outcome,
        &params.discount_curve_id,
        &request.source_market,
        &config,
    )?;

    // Construction may have run on a different target. Both the stored
    // and newly priced residuals must pass the original policy, and the
    // fresh solve above must independently reproduce the evaluator.
    let has_derived_par = HazardCurveTarget::verify_fit_observations(
        &request.hazard,
        outcome,
        &params,
        &config,
        &calibration_inputs,
        HazardFitCheck::ReplaySource,
    )?;
    // An already-par source can itself be a previously delivered center.
    // The independent reconstruction above qualifies it, but can terminate
    // at another nearby root approximation. Refit on the qualified grid
    // whenever that matters, including a second zero spread request.
    let seed = matches!(params.method, crate::config::CalibrationMethod::Bootstrap)
        .then_some(request.hazard.as_ref());
    let par_center = if has_derived_par
        || (seed.is_some() && original.hazard_rates() != request.hazard.hazard_rates())
    {
        // This is a first trial only. Bootstrap still prices, solves and
        // certifies each knot and publishes a new par construction record.
        replay(&spread_risk_inputs, seed)?
    } else {
        original
    };

    Ok(HazardSource {
        params,
        calibration_inputs,
        spread_risk_inputs,
        config,
        par_center: Arc::new(par_center),
    })
}

/// Requote the conditional-survival curve at the horizon, then persist a fresh
/// calibrated recipe. Old quote payloads are provenance, never horizon quotes.
fn replay_at_horizon(
    request: &HazardRecalibrationRequest,
    source: &HazardSource,
) -> finstack_quant_core::Result<HazardCurve> {
    let hazard = &request.hazard;
    let rolled = request.target_market.get_hazard(hazard.id())?;
    if rolled.base_date() <= hazard.base_date() {
        return Err(finstack_quant_core::Error::Validation(
            "hazard horizon replay requires a later target base date".to_string(),
        ));
    }
    let expected = hazard.condition(rolled.base_date())?;
    if !crate::targets::curve_record::same_payload(
        &crate::targets::curve_record::evaluator(&expected)?,
        &crate::targets::curve_record::evaluator(rolled.as_ref())?,
    ) || rolled.fx_policy() != hazard.fx_policy()
        || rolled.hazard_calibration() != hazard.hazard_calibration()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "horizon hazard '{}' does not match the conditioned replay source",
            hazard.id()
        )));
    }
    let mut params = source.params.clone();
    params.base_date = rolled.base_date();
    let quotes: Vec<_> = par_quotes_at(
        &params,
        &source.config,
        &source.spread_risk_inputs,
        &request.target_market,
        params.base_date,
    )?
    .into_iter()
    .flatten()
    .collect();
    if quotes.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard curve '{}' has no surviving calibration pillars at {}",
            hazard.id(),
            params.base_date
        )));
    }
    // Publication belongs to the caller after qualifying the requested
    // horizon window. Scenario requests elect their own dated gate.
    refit(
        hazard,
        &request.target_market,
        params,
        &source.config,
        quotes,
        None,
    )
}

/// Check a horizon refit on every civil date and return the greatest absolute
/// integrated-hazard error and the first date attaining it. Each evaluator
/// uses its own clock and integrates from the horizon.
///
/// # Arguments
///
/// * `source` - Qualified original calibrated hazard before conditioning.
/// * `replayed` - Requoted hazard with the same identifier, based at the horizon.
/// * `horizon` - First civil valuation date, strictly after the source base.
/// * `end_date` - Last civil date, covering the last credit pillar and all
///   additional dates on which the caller intends to use the refit.
/// * `max_abs_error` - Finite nonnegative absolute tolerance in integrated
///   hazard units, independent of survival probability.
/// * `max_days` - Maximum number of civil dates to evaluate, both ends included.
///
/// # Errors
///
/// Rejects invalid controls, incomplete coverage, exhausted work limits,
/// integration failures or a refit outside tolerance.
pub fn qualify_horizon_replay(
    source: &HazardCurve,
    replayed: &HazardCurve,
    horizon: Date,
    end_date: Date,
    max_abs_error: f64,
    max_days: u32,
) -> finstack_quant_core::Result<(f64, Date)> {
    use finstack_quant_core::Error;
    if source.id() != replayed.id()
        || source.base_date() >= horizon
        || replayed.base_date() != horizon
        || !max_abs_error.is_finite()
        || max_abs_error < 0.0
        || end_date < horizon
    {
        return Err(Error::Validation(
            "invalid hazard replay dates, identity or tolerance".into(),
        ));
    }
    let days = (end_date - horizon).whole_days() + 1;
    if days > i64::from(max_days) {
        return Err(Error::Validation(format!(
            "hazard replay requires {days} civil dates, exceeding work limit {max_days}"
        )));
    }
    if required_recipe(source)?
        .spread_risk_inputs()
        .iter()
        .any(|input| input.pillar_date > end_date)
    {
        return Err(Error::Validation(format!(
            "hazard replay window ending {end_date} does not cover the last contractual maturity"
        )));
    }
    let (params, _, quotes, _) = recipe_inputs(replayed)?;
    for input in quotes {
        let last = crate::build::cds::last_pricing_date(
            horizon,
            &input.quote,
            params.cds_valuation_convention.unwrap_or_default(),
        )?;
        if end_date < last {
            return Err(Error::Validation(format!(
                "hazard replay window ending {end_date} omits required pricing date {last} for '{}'",
                input.quote.id()
            )));
        }
    }
    let mut worst = (0.0, horizon);
    let mut date = horizon;
    loop {
        let reference = source.integrated_hazard_between_dates(horizon, date)?;
        let observed = replayed.integrated_hazard_between_dates(horizon, date)?;
        let error = (reference - observed).abs();
        if !error.is_finite() {
            return Err(Error::Validation(format!(
                "nonfinite integrated hazard error on {date}"
            )));
        }
        if error > worst.0 {
            worst = (error, date);
        }
        if date == end_date {
            break;
        }
        date = date
            .next_day()
            .ok_or_else(|| Error::Validation("hazard replay date overflow".into()))?;
    }
    if worst.0 > max_abs_error {
        return Err(Error::Validation(format!(
            "hazard '{}' integrated error {} on {} exceeds {max_abs_error} over {horizon} to {end_date}",
            source.id(),
            worst.0,
            worst.1
        )));
    }
    Ok(worst)
}

#[cfg(test)]
#[path = "tests/hazard.rs"]
mod tests;
