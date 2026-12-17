//! Short-end quote shocks. The linked term projection is refitted even when
//! only the underlying overnight strip moves.

use super::discount::{
    RateBumpKey, RateMarketRecalibrationKey, RateMarketRecalibrationKind, RateRecalibrationCache,
    verify_source_factor,
};
use super::short_strip::strip;
use finstack_quant_core::dates::{
    BusinessDayConvention, DateExt, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, ShortRateQuotes, TermBasisQuotes,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::validation::require_with;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::recalibration::ShortRateAxis;
use finstack_quant_valuations_rates::{FloatLegSpec, basis_swap::BasisSwap};
use std::sync::Arc;

/// Rebuild a pair of short-end curves for one parallel quote shift.
///
/// # Arguments
///
/// * `cache` - Batch cache shared by instruments using the same source market.
/// * `market` - Immutable source snapshot with dated quotes on the projection curve.
/// * `discount_id` - Primary curve supplying discount factors.
/// * `forward_id` - Linked term or single-curve projection.
/// * `axis` - Primary strip or dependent cash and basis quotes.
/// * `bump_bp` - Signed additive shift in basis points on the selected quotes.
pub(crate) fn bump_short_rate_market(
    cache: &RateRecalibrationCache,
    market: &MarketContext,
    discount_id: &CurveId,
    forward_id: &CurveId,
    axis: ShortRateAxis,
    bump_bp: f64,
) -> Result<Arc<MarketContext>> {
    require_with(bump_bp.is_finite(), || {
        "short rate bump must be finite".into()
    })?;
    let discount = market.get_discount(discount_id)?;
    let forward = market.get_forward(forward_id)?;
    let quotes = forward
        .short_rate_quotes()
        .ok_or_else(|| Error::Validation(format!("{forward_id} has no short rate quotes")))?;
    require_with(&quotes.discount_curve_id == discount_id, || {
        format!(
            "{forward_id} short rate quotes require discount curve {}",
            quotes.discount_curve_id
        )
    })?;
    require_with(
        axis != ShortRateAxis::Basis || quotes.basis.is_some(),
        || format!("{forward_id} has no independent term basis"),
    )?;

    let hash = finstack_quant_core::canonical::content_hash(market)?;
    let key = |axis, bp: f64| RateMarketRecalibrationKey {
        source_market_hash: hash.clone(),
        kind: RateMarketRecalibrationKind::ShortRate {
            discount_curve_id: discount_id.clone(),
            forward_curve_id: forward_id.clone(),
            axis,
        },
        bump: RateBumpKey::Parallel(bp.to_bits()),
    };

    // Share one verified zero-shock replay between both axes and all bump
    // widths. Using this center for gamma cancels roundoff in stored factors.
    let center = cache
        .market
        .get_or_compute(key(ShortRateAxis::Primary, 0.0), || {
            let primary = strip(&discount, &quotes.periods, 0.0)?;
            let projection = project(&primary, &forward, quotes, 0.0)?;
            verify_center(&discount, &forward, &primary, &projection)?;
            market.clone().insert(primary)?.insert(projection)
        })?;
    if bump_bp == 0.0 {
        return Ok(center);
    }
    cache.market.get_or_compute(key(axis, bump_bp), || {
        let shift = bump_bp * 1e-4;
        let (primary, basis_shift) = match axis {
            ShortRateAxis::Primary => (strip(&discount, &quotes.periods, shift)?, 0.0),
            ShortRateAxis::Basis => ((*discount).clone(), shift),
        };
        let projection = project(&primary, &forward, quotes, basis_shift)?;
        market.clone().insert(primary)?.insert(projection)
    })
}

fn verify_center(
    discount: &DiscountCurve,
    forward: &ForwardCurve,
    primary: &DiscountCurve,
    projection: &ForwardCurve,
) -> Result<()> {
    require_with(
        discount.base_date() == forward.base_date()
            && discount.day_count() == primary.day_count()
            && forward.day_count() == projection.day_count()
            && discount.interp_style() == primary.interp_style()
            && forward.interp_style() == projection.interp_style()
            && discount.extrapolation() == primary.extrapolation()
            && forward.extrapolation() == projection.extrapolation()
            && discount.knots() == primary.knots()
            && forward.knots() == projection.knots(),
        || "short rate replay requires matching dates, clocks, interpolation and grids".into(),
    )?;
    for &t in discount.knots() {
        verify_source_factor(discount.id(), t, discount.df(t)?, primary.df(t)?, 1e-12)?;
    }
    for &t in forward.knots() {
        verify_source_factor(forward.id(), t, forward.df(t)?, projection.df(t)?, 1e-12)?;
    }
    Ok(())
}

fn project(
    primary: &DiscountCurve,
    source: &ForwardCurve,
    quotes: &ShortRateQuotes,
    shift: f64,
) -> Result<ForwardCurve> {
    let Some(basis) = &quotes.basis else {
        return Ok(ForwardCurve::from_discount_curve(
            source.id().clone(),
            primary,
            source.index_tenor(),
        ));
    };
    // The calibration swap has two regular, unadjusted quarterly accruals.
    require_with(
        source.index_tenor() == Some(Tenor::quarterly())
            && basis.spot.add_months(3)? == basis.first_end
            && basis.spot.add_months(6)? == basis.end,
        || "term basis requires two regular quarterly accruals".into(),
    )?;
    let clock = |date| {
        DayCount::Act365F.year_fraction(primary.base_date(), date, DayCountContext::default())
    };
    let spot = clock(basis.spot)?;
    let first = clock(basis.first_end)?;
    let end = clock(basis.end)?;
    for t in [spot, first, end] {
        require_with(source.knots().contains(&t), || {
            format!(
                "term projection {} is missing a calibration boundary at {t}",
                source.id()
            )
        })?;
    }
    let accrual =
        DayCount::Act360.year_fraction(basis.spot, basis.first_end, DayCountContext::default())?;
    let cash_df = Compounding::Simple.df_from_rate(basis.cash_rate + shift, accrual)?;
    let first_spread = (primary.df(first)? / primary.df(spot)? / cash_df).ln() / (first - spot);
    let overnight_df = primary.df(end)? / primary.df(first)?;
    // Apply each quarter's constant spread at the source knots, extending the
    // last spread through any roll. Keep log-linear interpolation between knots.
    let projection = |growth: f64| {
        require_with(growth.is_finite() && growth > 0.0, || {
            "non-positive term growth".into()
        })?;
        let second_spread = (growth * overnight_df).ln() / (end - first);
        let points = source
            .knots()
            .iter()
            .map(|&t| {
                let spread = first_spread * t.min(first) + second_spread * (t - first).max(0.0);
                Ok((t, primary.df(t)? * (-spread).exp()))
            })
            .collect::<Result<Vec<_>>>()?;
        ForwardCurve::builder(source.id().clone())
            .base_date(primary.base_date())
            .day_count(DayCount::Act365F)
            .index_tenor(Tenor::quarterly())
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Error)
            .knots(points)
            .build()
    };

    // A simple forward from the overnight discount factors captures the
    // compounded growth over each complete quarter. The swap pricer applies
    // the separate payment dates and the quoted spread.
    let overnight = ForwardCurve::from_discount_curve(
        format!("{}-compounded", source.id()),
        primary,
        Some(Tenor::quarterly()),
    );
    let swap = basis_swap(primary, source, &overnight, quotes.currency, basis, shift)?;
    let market = MarketContext::new()
        .insert(primary.clone())?
        .insert(overnight)?;
    let residual = |curve: &ForwardCurve| {
        swap.value_raw(&market.clone().insert(curve.clone())?, primary.base_date())
    };
    // The last term coupon is affine in its growth factor. One secant step
    // solves the par swap, including when the first coupon rate is zero.
    let low = residual(&projection(1.0)?)?;
    let high = residual(&projection(1.01)?)?;
    let fitted = projection(1.0 - low * 0.01 / (high - low))?;
    require_with(residual(&fitted)?.abs() <= 1e-6, || {
        format!("term basis swap for {} failed to reprice", source.id())
    })?;
    Ok(fitted)
}

fn basis_swap(
    primary: &DiscountCurve,
    source: &ForwardCurve,
    overnight: &ForwardCurve,
    currency: finstack_quant_core::currency::Currency,
    basis: &TermBasisQuotes,
    shift: f64,
) -> Result<BasisSwap> {
    let leg = |curve: &ForwardCurve| FloatLegSpec {
        index_id: curve.id().as_str().into(),
        forward_curve_id: curve.id().clone(),
        discount_curve_id: primary.id().clone(),
        start: basis.spot,
        end: basis.end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: Some(basis.calendar_id.clone()),
        fixing_calendar_id: None,
        end_of_month: false,
        stub: StubKind::None,
        spread_bp: Default::default(),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let mut compounded = leg(overnight);
    compounded.spread_bp = f64_to_decimal((basis.spread + shift) * 1e4)?;
    compounded.payment_lag_days = i32::try_from(basis.overnight_payment_lag)
        .map_err(|_| Error::Validation("invalid overnight payment lag".into()))?;
    BasisSwap::new(
        "term-basis",
        Money::from((1_000_000_i64, currency)),
        compounded,
        leg(source),
    )
}
