//! Forward-curve and linked single-curve OIS quote-space recalibration.

use super::discount::*;
use crate::CalibrationConfig;
use crate::api::schema::{ForwardCurveParams, StepParams};
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::step_runtime;
use crate::targets::rate_recipe::{original_execution, rate_quotes_from_recipe};
#[cfg(test)]
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, RateCalibrationCurveRole, RateCalibrationRecipe, RateQuoteBinding,
};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::recalibration::QuoteBump;
use std::sync::Arc;
#[cfg(test)]
use time::Duration;

/// Bump a forward curve by shocking its stored market-rate calibration quotes
/// and globally recalibrating against source and target dependency markets.
///
/// Both contexts must contain the discount curve referenced by the calibration
/// recipe. The unbumped solve uses `source_context`; the bumped solve uses
/// `target_context`, including any simultaneous discount-curve shock. Supply
/// the same context for both when only projection quotes change. Basis-tenor
/// calibrations use their dedicated forward rebuild.
///
/// An accepted unshocked solve must reproduce the source factors before the
/// accepted target-market calibration can supply the shocked curve.
///
/// # Arguments
///
/// * `curve` - Stored forward curve whose factors must reproduce the unshocked fit.
/// * `calibration` - Exact typed recipe retained when the curve was calibrated.
/// * `source_context` - Unshocked dependency market belonging to the stored curve.
/// * `target_context` - Dependency market to use after the quote shock, including
///   the bumped linked discount curve when both curves change.
/// * `bump` - Parallel or tenor-specific quote shock in basis points.
pub(crate) fn bump_forward_curve_from_rate_calibration(
    curve: &ForwardCurve,
    calibration: &RateCalibrationRecipe,
    source_context: &MarketContext,
    target_context: &MarketContext,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<ForwardCurve> {
    bump.validate()?;
    bump_forward_curve_with_shock(
        curve,
        calibration,
        source_context,
        target_context,
        RateQuoteShock::Bucket(bump),
    )
}

/// Rebuild a term projection curve after repricing one exact recorded rate quote.
///
/// # Arguments
/// * `curve` - Original calibrated projection curve.
/// * `context` - Immutable center market, including the linked discount curve and fixings.
/// * `target` - Stable quote ID and executed contractual maturity.
/// * `bp` - Additive basis-point shock to the selected rate.
///
/// # Errors
/// Rejects a mismatched quote identity, an unqualified source solve, or failed
/// repricing. A linked single-curve OIS projection requires one joint replay.
pub fn bump_forward_rate_quote(
    curve: &ForwardCurve,
    context: &MarketContext,
    target: &CalibrationQuoteCoordinate,
    bp: f64,
) -> finstack_quant_core::Result<ForwardCurve> {
    let calibration = required_forward_rate_calibration(curve)?;
    if matches!(
        calibration.role,
        RateCalibrationCurveRole::LinkedOvernight { .. }
    ) {
        return Err(finstack_quant_core::Error::Validation(
            "linked single-curve OIS projection requires a joint rate quote replay".into(),
        ));
    }
    bump_forward_curve_with_shock(
        curve,
        calibration,
        context,
        context,
        RateQuoteShock::Exact { target, bp },
    )
}

pub(super) fn bump_forward_curve_with_shock(
    curve: &ForwardCurve,
    calibration: &RateCalibrationRecipe,
    source_context: &MarketContext,
    target_context: &MarketContext,
    bump: RateQuoteShock<'_>,
) -> finstack_quant_core::Result<ForwardCurve> {
    ensure_recipe_has_quotes(curve.id(), calibration)?;
    let quotes = rate_quotes_from_recipe(calibration, curve.id())?;

    let StepParams::Forward(params) = replay_step(calibration)? else {
        return Err(finstack_quant_core::Error::Validation(
            "projection curve requires its original projection evaluator".into(),
        ));
    };
    if params.curve_id != *curve.id()
        || params.base_date != curve.base_date()
        || params.index_tenor != curve.index_tenor()
        || params.interpolation != curve.interp_style()
        || params.extrapolation != curve.extrapolation()
        || calibration.curve_day_count != curve.day_count()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "projection curve {} differs from its recorded evaluator",
            curve.id()
        )));
    }
    let cfg = replay_config(calibration)?;
    let unbumped = rebootstrap_forward_curve(quotes.clone(), &params, source_context, &cfg)?;
    verify_replayed_bindings(calibration, required_forward_rate_calibration(&unbumped)?)?;
    let tolerance = cfg.forward_curve.validation_tolerance;
    for &time in curve.knots().iter().chain(unbumped.knots()) {
        verify_source_factor(
            curve.id(),
            time,
            curve.df(time)?,
            unbumped.df(time)?,
            tolerance,
        )?;
    }
    let quotes = bump.apply(
        curve.id(),
        quotes,
        &original_execution(calibration)?.bindings,
    )?;
    let bumped = rebootstrap_forward_curve(quotes, &params, target_context, &cfg)?;
    if let Some(policy) = curve.fx_policy() {
        return bumped
            .to_builder_with_id(curve.id().clone())
            .fx_policy(policy)
            .build();
    }
    Ok(bumped)
}

/// Recalibrate a forward curve from the supplied quotes under the original evaluator.
pub(super) fn rebootstrap_forward_curve(
    quotes: Vec<RateQuote>,
    params: &ForwardCurveParams,
    context: &MarketContext,
    cfg: &CalibrationConfig,
) -> finstack_quant_core::Result<ForwardCurve> {
    let market_quotes: Vec<MarketQuote> = quotes.into_iter().map(MarketQuote::Rates).collect();
    let step = StepParams::Forward(params.clone());
    let (ctx, report) =
        step_runtime::execute_params_and_apply(&step, &market_quotes, context, cfg)?;
    super::super::ensure_replay_fit_accepted(params.curve_id.as_str(), &report)?;
    Ok(ctx.get_forward(params.curve_id.as_str())?.as_ref().clone())
}

pub(super) fn has_linked_single_curve_ois_recipes(
    discount: &DiscountCurve,
    forward: &ForwardCurve,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
) -> finstack_quant_core::Result<bool> {
    let Some(forward_recipe) = forward.rate_calibration() else {
        return Ok(false);
    };
    let RateCalibrationCurveRole::LinkedOvernight {
        discount_curve_id: source,
        projection_curve_id: alias,
        ..
    } = &forward_recipe.role
    else {
        return Ok(false);
    };
    if source != discount_curve_id
        || alias != forward_curve_id
        || discount.rate_calibration() != Some(forward_recipe)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "linked overnight projection {forward_curve_id} does not belong to discount source {discount_curve_id}"
        )));
    }
    Ok(true)
}

/// Re-bootstrap both a discount curve and its dependent forward curve from
/// stored typed rate-calibration recipes under a quote-space shock.
///
/// Both solves use the source market's observed fixings. A quote shock must
/// not synthesize historical or valuation-date fixings from market quotes.
#[cfg(test)]
pub(crate) fn bump_market_via_rate_quote_shock(
    market: &MarketContext,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<MarketContext> {
    bump_market_via_rate_quote_shock_with_cache(
        None,
        market,
        discount_curve_id,
        forward_curve_id,
        bump,
    )
}

fn bump_market_via_rate_quote_shock_with_cache(
    cache: Option<&RateRecalibrationCache>,
    market: &MarketContext,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<MarketContext> {
    bump.validate()?;
    let discount = market.get_discount(discount_curve_id.as_str())?;
    let forward = market.get_forward(forward_curve_id.as_str())?;
    let linked_single_curve = has_linked_single_curve_ois_recipes(
        discount.as_ref(),
        forward.as_ref(),
        discount_curve_id,
        forward_curve_id,
    )?;
    if let QuoteBump::RateQuoteBp { curve_id, .. } = bump
        && curve_id != discount_curve_id
        && (linked_single_curve || curve_id != forward_curve_id)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "rate quote bump targets {curve_id}, which is not an independent source of this replay"
        )));
    }
    let discount_cal = required_discount_rate_calibration(discount.as_ref())?;
    let forward_cal = required_forward_rate_calibration(forward.as_ref())?;

    let bump_discount = || -> finstack_quant_core::Result<DiscountCurve> {
        if let Some(cache) = cache {
            Ok(
                super::discount::bump_discount_curve_from_rate_calibration_cached(
                    cache,
                    &discount,
                    discount_cal,
                    market,
                    bump,
                )?
                .as_ref()
                .clone(),
            )
        } else {
            bump_discount_curve_from_rate_calibration(&discount, discount_cal, market, bump)
        }
    };

    if linked_single_curve {
        return market.clone().insert(bump_discount()?);
    }
    let bumped_discount = if matches!(bump, QuoteBump::RateQuoteBp { curve_id, .. } if curve_id == forward_curve_id)
    {
        discount.as_ref().clone()
    } else {
        bump_discount()?
    };
    let target_market = market.clone().insert(bumped_discount)?;
    let bumped_forward = bump_forward_curve_from_rate_calibration(
        &forward,
        forward_cal,
        market,
        &target_market,
        bump,
    )?;
    target_market.insert(bumped_forward)
}

/// Shock one executed OIS yield quote in its shared discount and projection representations.
///
/// # Arguments
/// * `market` - Immutable valuation market containing both reciprocal OIS representations and their fixings.
/// * `discount_curve_id` - Identifier of the discount representation of the single economic curve.
/// * `forward_curve_id` - Identifier of the matching projection representation.
/// * `target` - Identifier and executed contractual pillar of the selected quote.
/// * `bp` - Finite shock in quoted-rate basis points.
///
/// # Errors
/// Rejects unqualified or mismatching OIS recipes, missing dependencies or quote,
/// and failed source reconstruction or shocked repricing.
pub fn bump_linked_ois_rate_quote(
    market: &MarketContext,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
    target: &CalibrationQuoteCoordinate,
    bp: f64,
) -> finstack_quant_core::Result<MarketContext> {
    let discount = market.get_discount(discount_curve_id.as_str())?;
    let forward = market.get_forward(forward_curve_id.as_str())?;
    if !has_linked_single_curve_ois_recipes(
        &discount,
        &forward,
        discount_curve_id,
        forward_curve_id,
    )? {
        return Err(finstack_quant_core::Error::Validation(
            "joint exact quote replay requires two qualified views of the same OIS curve".into(),
        ));
    }
    let bumped = bump_discount_rate_quote(&discount, market, target, bp)?;
    market.clone().insert(bumped)
}

pub(crate) fn bump_market_via_rate_quote_shock_cached(
    cache: &RateRecalibrationCache,
    market: &MarketContext,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<Arc<MarketContext>> {
    bump.validate()?;
    let key = RateMarketRecalibrationKey {
        source_market_hash: finstack_quant_core::canonical::content_hash(market)?,
        kind: RateMarketRecalibrationKind::DiscountAndForward {
            discount_curve_id: discount_curve_id.to_string(),
            forward_curve_id: forward_curve_id.to_string(),
        },
        bump: bump.into(),
    };
    cache.market.get_or_compute(key, || {
        bump_market_via_rate_quote_shock_with_cache(
            Some(cache),
            market,
            discount_curve_id,
            forward_curve_id,
            bump,
        )
    })
}

/// Re-bootstrap a single OIS discount curve under a market-quote shock.
///
/// This path is used when discounting and compounded-overnight projection are
/// two views of the same curve and no separate [`ForwardCurve`] is stored.
/// Pricing derives overnight forwards directly from discount-factor ratios.
#[cfg(test)]
pub(crate) fn bump_single_ois_market_via_rate_quote_shock(
    market: &MarketContext,
    curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<MarketContext> {
    bump.validate()?;
    if let QuoteBump::RateQuoteBp {
        curve_id: target, ..
    } = bump
        && target != curve_id
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "rate quote bump targets {target}, but this replay owns {curve_id}"
        )));
    }
    let discount = market.get_discount(curve_id.as_str())?;
    let discount_cal = required_discount_rate_calibration(discount.as_ref())?;

    if !matches!(&discount_cal.role, RateCalibrationCurveRole::LinkedOvernight { discount_curve_id, .. } if discount_curve_id == curve_id)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Single OIS replay requires an explicit overnight projection bound to discount source {curve_id}"
        )));
    }

    let bumped = bump_discount_curve_from_rate_calibration(&discount, discount_cal, market, bump)?;
    market.clone().insert(bumped)
}

pub(crate) fn bump_single_ois_market_via_rate_quote_shock_cached(
    cache: &RateRecalibrationCache,
    market: &MarketContext,
    curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<Arc<MarketContext>> {
    bump.validate()?;
    let key = RateMarketRecalibrationKey {
        source_market_hash: finstack_quant_core::canonical::content_hash(market)?,
        kind: RateMarketRecalibrationKind::SingleOis {
            curve_id: curve_id.to_string(),
        },
        bump: bump.into(),
    };
    cache.market.get_or_compute(key, || {
        let discount = market.get_discount(curve_id.as_str())?;
        let discount_cal = required_discount_rate_calibration(discount.as_ref())?;
        if !matches!(&discount_cal.role, RateCalibrationCurveRole::LinkedOvernight { discount_curve_id, .. } if discount_curve_id == curve_id)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Single OIS replay requires an explicit overnight projection bound to discount source {curve_id}"
            )));
        }
        let bumped = super::discount::bump_discount_curve_from_rate_calibration_cached(
            cache,
            &discount,
            discount_cal,
            market,
            bump,
        )?;
        market.clone().insert((*bumped).clone())
    })
}

pub(super) fn required_discount_rate_calibration(
    curve: &DiscountCurve,
) -> finstack_quant_core::Result<&RateCalibrationRecipe> {
    let calibration = curve.rate_calibration().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "discount curve {} has no rate calibration; cannot quote-shock DV01",
            curve.id()
        ))
    })?;
    ensure_recipe_has_quotes(curve.id(), calibration)?;
    Ok(calibration)
}

pub(super) fn required_forward_rate_calibration(
    curve: &ForwardCurve,
) -> finstack_quant_core::Result<&RateCalibrationRecipe> {
    let calibration = curve.rate_calibration().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "forward curve {} has no rate calibration; cannot quote-shock DV01",
            curve.id()
        ))
    })?;
    ensure_recipe_has_quotes(curve.id(), calibration)?;
    Ok(calibration)
}

pub(super) fn ensure_recipe_has_quotes(
    curve_id: &CurveId,
    calibration: &RateCalibrationRecipe,
) -> finstack_quant_core::Result<()> {
    if calibration.quotes.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "curve {curve_id} rate calibration has no quotes"
        )));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn fixing_seed(
    id: &str,
    base_date: Date,
    rate: f64,
) -> finstack_quant_core::Result<ScalarTimeSeries> {
    ScalarTimeSeries::new(
        format!("FIXING:{id}"),
        vec![
            (base_date - Duration::days(3), rate),
            (base_date - Duration::days(2), rate),
            (base_date - Duration::days(1), rate),
            (base_date, rate),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
}

/// Apply a parallel quote move or exact, nonambiguous pillar moves.
pub(super) fn apply_bump_to_rate_quotes(
    mut quotes: Vec<RateQuote>,
    bump: &QuoteBump,
    bindings: &[RateQuoteBinding],
) -> finstack_quant_core::Result<Vec<RateQuote>> {
    match bump {
        QuoteBump::ParallelBp(bp) => Ok(quotes
            .into_iter()
            .map(|quote| quote.bump_rate_bp(*bp))
            .collect()),
        QuoteBump::TenorsBp(targets) => {
            for &(time, bp) in targets {
                let mut matches = bindings
                    .iter()
                    .filter(|binding| binding.pillar_time.to_bits() == time.to_bits());
                let target = matches
                    .next()
                    .filter(|_| matches.next().is_none())
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "rate quote bump pillar {time} requires one exact executed binding"
                        ))
                    })?;
                quotes = RateQuoteShock::apply_exact(
                    quotes,
                    bindings,
                    &target.quote_id,
                    target.pillar_date,
                    bp,
                )?;
            }
            Ok(quotes)
        }
        QuoteBump::RateQuoteBp { .. } => Err(finstack_quant_core::Error::Internal(
            "rate quote shock requires the owning curve identity".into(),
        )),
    }
}
