//! Forward-curve and linked single-curve OIS quote-space recalibration.

use super::discount::*;
use crate::CalibrationConfig;
use crate::api::schema::{ForwardCurveParams, StepParams};
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::step_runtime;
use crate::targets::rate_recipe::{original_execution, rate_quotes_from_recipe};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, RateCalibrationCurveRole, RateCalibrationRecipe,
};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::recalibration::QuoteBump;
use std::sync::Arc;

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
/// * `curve` - Stored forward curve whose recorded recipe must reproduce its factors.
/// * `source_context` - Unshocked dependency market belonging to the stored curve.
/// * `target_context` - Dependency market to use after the quote shock, including
///   the bumped linked discount curve when both curves change.
/// * `bump` - Quote shock in basis points. A shock of another curve's quote
///   refits this curve against the target market only.
pub(super) fn bump_forward_curve(
    curve: &ForwardCurve,
    source_context: &MarketContext,
    target_context: &MarketContext,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<ForwardCurve> {
    bump.validate()?;
    let calibration = required_forward_rate_calibration(curve)?;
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
    let reconstructed = required_forward_rate_calibration(&unbumped)?;
    verify_replayed_bindings(calibration, reconstructed)?;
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
    crate::targets::curve_record::verify(
        curve,
        &original_execution(calibration)?.outcome,
        &original_execution(reconstructed)?.outcome.dependencies,
        cfg.forward_curve.validation_tolerance,
        "forward",
    )?;
    let quotes = shock_rate_quotes(
        curve.id(),
        quotes,
        &original_execution(calibration)?.bindings,
        bump,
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
fn bump_market_via_rate_quote_shock(
    cache: &RateRecalibrationCache,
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

    let mut target = market.clone();
    if linked_single_curve
        || !matches!(bump, QuoteBump::RateQuoteBp { curve_id, .. } if curve_id == forward_curve_id)
    {
        target.insert_mut(bump_discount_curve(cache, &discount, market, bump)?)?;
    }
    if !linked_single_curve {
        let bumped = bump_forward_curve(&forward, market, &target, bump)?;
        target.insert_mut(bumped)?;
    }
    Ok(target)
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
        bump_market_via_rate_quote_shock(cache, market, discount_curve_id, forward_curve_id, bump)
    })
}

/// Re-bootstrap a single OIS discount curve under a market-quote shock.
///
/// This path is used when discounting and compounded-overnight projection are
/// two views of the same curve and no separate [`ForwardCurve`] is stored.
/// Pricing derives overnight forwards directly from discount-factor ratios.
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
        market
            .clone()
            .insert(bump_discount_curve(cache, &discount, market, bump)?)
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
