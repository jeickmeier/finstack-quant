//! Hazard-curve replay from stored CDS quotes.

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
use finstack_quant_core::market_data::term_structures::{
    HazardCalibrationOrigin, HazardCalibrationRecipe, HazardCurve,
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
    base: Arc<HazardCurve>,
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

    // A zero bump on the inputs the curve was fitted to is the source proof itself.
    let is_bump = matches!(
        request.action,
        HazardRecalibrationAction::SpreadBump(_)
            | HazardRecalibrationAction::ExactQuoteIndexBump { .. }
    );
    if is_bump && target == source_key.dependencies && shifts.iter().flatten().all(|bp| *bp == 0.0)
    {
        return Ok(Arc::clone(&source.base));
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
        let quotes = match &shifts {
            None => original_quotes(&source.calibration_inputs),
            Some(shifts) => source
                .spread_risk_inputs
                .iter()
                .zip(shifts)
                .map(|(input, bp)| input.quote.bump_spread_bp(*bp))
                .collect::<finstack_quant_core::Result<Vec<_>>>()?,
        };
        refit(
            &request.hazard,
            &request.target_market,
            params,
            &source.config,
            quotes,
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
    let (params, _, quotes, _) = recipe_inputs(hazard)?;
    if as_of < params.base_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "pillar par spreads of '{}' requested at {as_of}, before its calibration date {}",
            hazard.id(),
            params.base_date
        )));
    }
    Ok(par_quotes_at(&params, &quotes, market, as_of)?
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
            )
        })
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
                    for (position, (tenor, bp)) in targets.iter().enumerate() {
                        if targets[..position].iter().any(|(seen, _)| seen == tenor) {
                            return invalid(format!(
                                "duplicate hazard tenor quote bump target {tenor}"
                            ));
                        }
                        let mut matched = false;
                        for (shift, input) in shifts.iter_mut().zip(quotes) {
                            if input.pillar_time == *tenor {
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

/// Calibrate `quotes` on `market` under `params`, keeping the FX policy of `hazard`.
fn refit(
    hazard: &HazardCurve,
    market: &MarketContext,
    params: HazardCurveParams,
    config: &CalibrationConfig,
    quotes: Vec<CdsQuote>,
) -> finstack_quant_core::Result<HazardCurve> {
    #[cfg(test)]
    HAZARD_REPLAY_CALLS.set(HAZARD_REPLAY_CALLS.get() + 1);
    let quotes: Vec<_> = quotes
        .iter()
        .map(|quote| MarketQuote::Cds(quote.with_recovery_rate(params.recovery_rate)))
        .collect();
    let curve_id = params.curve_id.clone();
    let (context, report) = step_runtime::execute_params_and_apply(
        &StepParams::Hazard(params),
        &quotes,
        market,
        config,
    )?;
    ensure_replay_fit_accepted(curve_id.as_str(), &report)?;
    let refitted = context.get_hazard(curve_id.as_str())?;
    refitted
        .to_builder_with_id(curve_id)
        .hazard_calibration_opt(refitted.hazard_calibration().cloned())
        .fx_policy_opt(hazard.fx_policy().map(ToOwned::to_owned))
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

    let replay = |inputs: &[ReplayQuote]| {
        let replayed = refit(
            &request.hazard,
            &request.source_market,
            params.clone(),
            &config,
            original_quotes(inputs),
        )?;
        require_zero_shock_identity(&request.hazard, &replayed)?;
        Ok::<_, finstack_quant_core::Error>(replayed)
    };
    let base = Arc::new(replay(&calibration_inputs)?);
    let dependency =
        crate::targets::curve_record::discount(&request.source_market, &params.discount_curve_id)?;
    crate::targets::curve_record::verify(
        request.hazard.as_ref(),
        outcome,
        &std::collections::BTreeMap::from([(params.discount_curve_id.to_string(), dependency)]),
        config.hazard_curve.validation_tolerance,
        "hazard",
    )?;

    if calibration_inputs
        .iter()
        .any(|input| !matches!(input.quote, CdsQuote::CdsParSpread { .. }))
    {
        replay(&spread_risk_inputs)?;
    } else if calibration_inputs
        .iter()
        .zip(&spread_risk_inputs)
        .any(|(original, risk)| original.quote.coupon_bp() != risk.quote.coupon_bp())
    {
        return Err(finstack_quant_core::Error::Validation(
            "unshocked hazard spread-risk quotes differ from their original par quotes".into(),
        ));
    }

    Ok(HazardSource {
        params,
        calibration_inputs,
        spread_risk_inputs,
        config,
        base,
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
    let mut params = source.params.clone();
    params.base_date = rolled.base_date();
    let quotes: Vec<_> = par_quotes_at(
        &params,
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
    let rebuilt = refit(
        hazard,
        &request.target_market,
        params,
        &source.config,
        quotes,
    )?;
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
                hazard.id()
            )));
        }
    }
    Ok(rebuilt)
}

#[cfg(test)]
#[path = "tests/hazard.rs"]
mod tests;
