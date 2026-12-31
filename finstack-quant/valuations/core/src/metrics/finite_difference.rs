//! Generic finite difference utilities for risk metric calculations.
//!
//! Provides helper functions for bump-and-reprice
//! sensitivity calculations. Each metric calculator implements its own
//! bumping and revaluation logic based on the instrument type.
//!
//! # Bump sizes
//!
//! Spot, volatility and rate bump sizes are resolved per request from the
//! `valuations.sensitivities.v1` config extension and
//! `metric_pricing_overrides.bump_config` (see
//! `metrics::sensitivities::bump_config`); calculators never hard-code them.
//! Interest-rate and credit bumps are expressed in bp (**1.0 = 1bp**) when
//! passed to `BumpSpec::parallel_bp`.

/// Correlation bump for Correlation01: an absolute shift of 0.01.
///
/// It is both the central-difference half-width (shrunk near ±1 where the
/// correlation bound binds) and the reporting unit: Correlation01 is the PV
/// change per 0.01 of correlation.
pub const CORRELATION_BUMP: f64 = 0.01;

/// Number of vol points in one unit (1.00) of absolute implied volatility.
///
/// The valuation vega metric is quoted per volatility point (0.01).
/// Second-order volatility Greeks use the same axis: volga (`∂²V/∂σ²`) is reported per **vol point squared**, so a
/// finite difference taken in absolute-vol units must be multiplied by
/// `(1 vol point)² = (0.01)²` — equivalently divided by
/// `(bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL)²`.
pub const VOL_POINTS_PER_ABSOLUTE_VOL: f64 = finstack_quant_core::math::units::DECIMAL_TO_PERCENT;

/// Effective scalar implied volatility, when supplied by the instrument.
///
/// # Arguments
///
/// * `instrument` - Instrument whose `instrument_pricing_overrides` market
///   quotes are inspected for a decimal implied-volatility override.
pub fn volatility_override(instrument: &dyn crate::instruments::Instrument) -> Option<f64> {
    instrument
        .get_instrument_pricing_overrides()?
        .market_quotes
        .implied_volatility
}

fn set_bumped_volatility_override(
    instrument: &mut dyn crate::instruments::Instrument,
    bump_abs: f64,
    allow_zero: bool,
) -> finstack_quant_core::Result<()> {
    let Some(volatility) = volatility_override(instrument) else {
        return Ok(());
    };
    let bumped_volatility = volatility + bump_abs;
    let valid = bumped_volatility.is_finite()
        && if allow_zero {
            bumped_volatility >= 0.0
        } else {
            bumped_volatility > 0.0
        };
    if !valid {
        return Err(finstack_quant_core::Error::Validation(
            "Bumped implied volatility must be positive and finite".into(),
        ));
    }
    instrument
        .get_instrument_pricing_overrides_mut()
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument's active volatility quote is not mutable".into(),
            )
        })?
        .market_quotes
        .implied_volatility = Some(bumped_volatility);
    Ok(())
}

/// Clone and bump the active scalar quote; absent overrides leave surface risk active.
fn bumped_volatility_override<I: crate::instruments::Instrument + Clone>(
    instrument: &I,
    bump_abs: f64,
) -> finstack_quant_core::Result<Option<I>> {
    if volatility_override(instrument).is_none() {
        return Ok(None);
    }
    let mut bumped = instrument.clone();
    set_bumped_volatility_override(&mut bumped, bump_abs, false)?;
    Ok(Some(bumped))
}

/// Clone and bump a dynamically dispatched instrument's active scalar quote;
/// absent overrides leave surface risk active.
///
/// # Arguments
///
/// * `instrument` - Instrument whose active volatility quote override is copied and shifted.
/// * `bump_abs` - Absolute volatility shift as a decimal (`0.01` for one volatility point).
/// * `allow_zero` - When `true`, allows the shifted override to land on `0.0` (used by forward
///   one-sided differences); otherwise requires strictly positive shifted volatility.
pub fn bumped_volatility_override_dyn(
    instrument: &dyn crate::instruments::Instrument,
    bump_abs: f64,
    allow_zero: bool,
) -> finstack_quant_core::Result<Option<Box<dyn crate::instruments::Instrument>>> {
    if volatility_override(instrument).is_none() {
        return Ok(None);
    }
    let mut bumped = instrument.clone_box();
    set_bumped_volatility_override(bumped.as_mut(), bump_abs, allow_zero)?;
    Ok(Some(bumped))
}

/// Smallest active implied volatility across the instrument's override or surface grid.
///
/// # Arguments
///
/// * `instrument` - Instrument checked first for a scalar implied-volatility override.
/// * `market` - Market context queried when no scalar override is present.
/// * `volatility_surface_ids` - Grid surface identifiers to scan when no override is set.
pub fn active_minimum_vol(
    instrument: &dyn crate::instruments::Instrument,
    market: &finstack_quant_core::market_data::context::MarketContext,
    volatility_surface_ids: &[finstack_quant_core::types::CurveId],
) -> finstack_quant_core::Result<Option<f64>> {
    if let Some(volatility) = volatility_override(instrument) {
        return Ok(Some(volatility));
    }
    let mut minimum: Option<f64> = None;
    for id in volatility_surface_ids {
        let surface = market.get_surface(id.as_str())?;
        let vol = min_grid_vol(&surface)?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!("volatility grid '{id}' has no values"))
        })?;
        minimum = Some(minimum.map_or(vol, |current| current.min(vol)));
    }
    Ok(minimum)
}

/// Prepare one volatility scenario using the same quote source as pricing.
///
/// An instrument carrying an implied-volatility override is bumped on that
/// quote and the market is returned unchanged; otherwise the instrument is
/// returned unchanged with the named surface bumped in the market.
///
/// # Arguments
///
/// * `instrument` - Instrument whose active volatility quote is bumped when it
///   carries one in its pricing overrides.
/// * `market` - Market context whose surface is bumped when the instrument
///   prices off the surface.
/// * `surface_id` - Identifier of the volatility surface the instrument reads
///   when it has no quote override.
/// * `bump_abs` - Absolute volatility shift as a decimal (`0.01` for one
///   volatility point), applied to the quote or to every surface node.
pub fn bump_active_volatility<I: crate::instruments::Instrument + Clone>(
    instrument: &I,
    market: &finstack_quant_core::market_data::context::MarketContext,
    surface_id: &str,
    bump_abs: f64,
) -> finstack_quant_core::Result<(I, finstack_quant_core::market_data::context::MarketContext)> {
    match bumped_volatility_override(instrument, bump_abs)? {
        Some(bumped) => Ok((bumped, market.clone())),
        _ => Ok((
            instrument.clone(),
            bump_surface_vol_absolute(market, surface_id, bump_abs)?,
        )),
    }
}

/// Smallest implied vol on a surface's `(expiry, strike)` grid.
///
/// An additive parallel vol bump of size `-h` fails closed whenever any grid
/// point has `σ < h` (see `VolSurface`'s `Bumpable` impl), and hits the zero
/// boundary when `σ == h`. Callers use this minimum to detect when a down-bump
/// would leave the positive-volatility domain and fall back to a one-sided
/// difference.
///
/// # Arguments
///
/// * `surface` - Volatility surface whose `(expiry, strike)` grid is scanned.
///
/// Returns `Ok(None)` for an empty grid, or propagates any surface evaluation error.
pub fn min_grid_vol(
    surface: &finstack_quant_core::market_data::surfaces::VolSurface,
) -> finstack_quant_core::Result<Option<f64>> {
    let expiries = surface.expiries();
    let strikes = surface.secondary_values();
    if expiries.is_empty() || strikes.is_empty() {
        return Ok(None);
    }
    let vols = surface.vols();
    if vols.len() == expiries.len().saturating_mul(strikes.len()) {
        let mut min_vol = f64::INFINITY;
        let mut all_valid = true;
        for &vol in vols {
            if !vol.is_finite() || vol < 0.0 {
                all_valid = false;
                break;
            }
            if vol < min_vol {
                min_vol = vol;
            }
        }
        if all_valid {
            return Ok(Some(min_vol));
        }
    }
    let mut min_vol: Option<f64> = None;
    for &expiry in expiries {
        for &strike in strikes {
            // Exact grid points evaluate to the stored vol with no interpolation.
            let vol = finstack_quant_models::volatility::get_surface_vol(surface, expiry, strike)?;
            min_vol = Some(min_vol.map_or(vol, |m: f64| m.min(vol)));
        }
    }
    Ok(min_vol)
}

/// Apply the same absolute parallel bump to each unique volatility surface.
///
/// The returned tokens restore the scratch context in reverse application
/// order. If any surface bump fails, already-applied bumps are reverted before
/// the error is returned.
///
/// # Arguments
///
/// * `context` - Mutable scratch market context whose volatility surfaces are
///   bumped in place.
/// * `vol_surface_ids` - Unique identifiers of the volatility surfaces in
///   `context` to shift together.
/// * `bump_abs` - Signed additive shift in decimal volatility units (for
///   example `0.01` for +1 vol point).
pub fn apply_parallel_surface_bumps_in_place(
    context: &mut finstack_quant_core::market_data::context::MarketContext,
    vol_surface_ids: &[finstack_quant_core::types::CurveId],
    bump_abs: f64,
) -> finstack_quant_core::Result<Vec<finstack_quant_core::market_data::context::ContextScratchBump>>
{
    use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits};

    let spec = BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value: bump_abs,
        bump_type: BumpType::Parallel,
    };
    let mut tokens = Vec::with_capacity(vol_surface_ids.len());
    for vol_surface_id in vol_surface_ids {
        match context.apply_surface_bump_in_place(vol_surface_id.as_str(), spec) {
            Ok(token) => tokens.push(token),
            Err(error) => {
                revert_scratch_bumps(context, tokens)?;
                return Err(error);
            }
        }
    }
    Ok(tokens)
}

/// Restore a sequence of scratch bumps in reverse application order.
///
/// # Arguments
///
/// * `context` - Mutable scratch market context to restore to its pre-bump
///   state.
/// * `tokens` - Scratch bump tokens returned by prior in-place bump calls,
///   reverted in LIFO order.
pub fn revert_scratch_bumps(
    context: &mut finstack_quant_core::market_data::context::MarketContext,
    tokens: Vec<finstack_quant_core::market_data::context::ContextScratchBump>,
) -> finstack_quant_core::Result<()> {
    for token in tokens.into_iter().rev() {
        context.revert_scratch_bump(token)?;
    }
    Ok(())
}

/// Extract the numeric value from a scalar quote.
///
/// # Arguments
///
/// * `scalar` - Market scalar whose unitless value or price amount is read.
#[inline]
pub fn scalar_numeric_value(
    scalar: &finstack_quant_core::market_data::scalars::MarketScalar,
) -> f64 {
    scalar
        .get_unitless()
        .or_else(|| scalar.get_price().map(|money| money.amount()))
        .unwrap_or_default()
}

/// Rebuild a scalar quote using the same variant and currency as `template`.
#[inline]
fn scalar_with_numeric_value(
    template: &finstack_quant_core::market_data::scalars::MarketScalar,
    value: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::scalars::MarketScalar> {
    if let Some(money) = template.get_price() {
        Ok(
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                finstack_quant_core::money::Money::from_model_value(value, money.currency())?,
            ),
        )
    } else {
        finstack_quant_core::market_data::scalars::MarketScalar::unitless(value)
    }
}

/// Clone a market context and replace a scalar quote with a new numeric value.
///
/// # Arguments
///
/// * `context` - Market context to copy; it is left untouched.
/// * `scalar_id` - Identifier of the scalar quote replaced in the copy.
/// * `template` - Existing scalar whose kind (unitless or price in its
///   currency) the replacement keeps.
/// * `value` - Numeric value the replacement carries.
pub fn replace_scalar_value(
    context: &finstack_quant_core::market_data::context::MarketContext,
    scalar_id: &str,
    template: &finstack_quant_core::market_data::scalars::MarketScalar,
    value: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    Ok(context
        .clone()
        .insert_price(scalar_id, scalar_with_numeric_value(template, value)?))
}

/// Compute a central difference normalized by the full bump width.
///
/// # Arguments
///
/// * `pv_up` - Present value at the up-bumped input.
/// * `pv_down` - Present value at the down-bumped input.
/// * `width` - Distance between the up and down inputs, in the input's own
///   unit; the result is per unit of that input.
///
/// # Errors
///
/// Returns [`InputError::NonPositiveValue`](finstack_quant_core::InputError::NonPositiveValue)
/// if `width` is non-finite or zero, or if the resulting ratio is non-finite.
#[inline]
pub fn central_diff_by_width(
    pv_up: f64,
    pv_down: f64,
    width: f64,
) -> finstack_quant_core::Result<f64> {
    if !width.is_finite() || width == 0.0 {
        tracing::warn!(
            width,
            "finite-difference bump width is degenerate; cannot normalize sensitivity"
        );
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let result = (pv_up - pv_down) / width;
    if !result.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference quotient is not finite (pv_up={pv_up}, pv_down={pv_down}, width={width})"
        )));
    }
    Ok(result)
}

/// First derivative at the base node from a three-node interpolant over
/// represented nodes `x - c`, `x`, `x + a` with `a > 0`, `c > 0`.
///
/// Formula: `(c * d+ + a * d-) / (a + c)`, where `d+ = (v_up - v_base) / a`
/// and `d- = (v_base - v_down) / c`.
///
/// # Arguments
///
/// * `v_down` - Present value at the lower represented node `x - c`.
/// * `v_base` - Present value at the base node `x`.
/// * `v_up` - Present value at the upper represented node `x + a`.
/// * `down_width` - Positive distance `c = x - (x - c)`.
/// * `up_width` - Positive distance `a = (x + a) - x`.
///
/// # Errors
///
/// Returns an error if either width is non-positive/non-finite or the result
/// is non-finite.
pub fn unequal_three_node_derivative(
    v_down: f64,
    v_base: f64,
    v_up: f64,
    down_width: f64,
    up_width: f64,
) -> finstack_quant_core::Result<f64> {
    if !down_width.is_finite() || down_width <= 0.0 || !up_width.is_finite() || up_width <= 0.0 {
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let d_plus = (v_up - v_base) / up_width;
    let d_minus = (v_base - v_down) / down_width;
    let result = (down_width * d_plus + up_width * d_minus) / (up_width + down_width);
    if !result.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "unequal three-node derivative is not finite".into(),
        ));
    }
    Ok(result)
}

/// Second derivative (curvature) from a three-node interpolant over
/// represented nodes `x - c`, `x`, `x + a` with `a > 0`, `c > 0`.
///
/// Formula: `2 * (d+ - d-) / (a + c)`, where `d+ = (v_up - v_base) / a`
/// and `d- = (v_base - v_down) / c`.
///
/// # Arguments
///
/// * `v_down` - Present value at the lower represented node `x - c`.
/// * `v_base` - Present value at the base node `x`.
/// * `v_up` - Present value at the upper represented node `x + a`.
/// * `down_width` - Positive distance `c = x - (x - c)`.
/// * `up_width` - Positive distance `a = (x + a) - x`.
///
/// # Errors
///
/// Returns an error if either width is non-positive/non-finite or the result
/// is non-finite.
pub fn unequal_three_node_curvature(
    v_down: f64,
    v_base: f64,
    v_up: f64,
    down_width: f64,
    up_width: f64,
) -> finstack_quant_core::Result<f64> {
    if !down_width.is_finite() || down_width <= 0.0 || !up_width.is_finite() || up_width <= 0.0 {
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let d_plus = (v_up - v_base) / up_width;
    let d_minus = (v_base - v_down) / down_width;
    let result = 2.0 * (d_plus - d_minus) / (up_width + down_width);
    if !result.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "unequal three-node curvature is not finite".into(),
        ));
    }
    Ok(result)
}

/// Four-corner mixed secant using actual represented axis spans and
/// exponent-scaled division so tiny widths (e.g. `1e-200`) do not underflow.
///
/// Formula: `[(v_pp - v_pm) - (v_mp - v_mm)] / (span_x * span_y)`.
///
/// # Arguments
///
/// * `v_pp` - Value at `(x_up, y_up)`.
/// * `v_pm` - Value at `(x_up, y_down)`.
/// * `v_mp` - Value at `(x_down, y_up)`.
/// * `v_mm` - Value at `(x_down, y_down)`.
/// * `span_x` - Actual represented positive span `x_up - x_down`.
/// * `span_y` - Actual represented positive span `y_up - y_down`.
///
/// # Errors
///
/// Returns an error if either span is non-positive/non-finite or the scaled
/// result is outside finite binary64 range.
pub fn central_mixed_spans(
    v_pp: f64,
    v_pm: f64,
    v_mp: f64,
    v_mm: f64,
    span_x: f64,
    span_y: f64,
) -> finstack_quant_core::Result<f64> {
    use finstack_quant_core::math::scaled::ScaledFloat;
    if !span_x.is_finite() || span_x <= 0.0 || !span_y.is_finite() || span_y <= 0.0 {
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let numerator = (v_pp - v_pm) - (v_mp - v_mm);
    if !numerator.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "central mixed numerator is not finite".into(),
        ));
    }
    ScaledFloat::new(numerator)
        .div_scaled(ScaledFloat::new(span_x))
        .div_scaled(ScaledFloat::new(span_y))
        .checked_value()
}

/// Compute a central sensitivity per basis point: `(pv_up - pv_down) / (2 * bump_bp)`.
///
/// Routes through [`central_diff_by_width`] so non-finite or degenerate bump
/// widths fail loudly with [`InputError::NonPositiveValue`](finstack_quant_core::InputError::NonPositiveValue)
/// instead of returning a silent `0.0`.
///
/// # Arguments
///
/// * `pv_up` - Instrument present value at `+bump_bp`.
/// * `pv_down` - Instrument present value at `-bump_bp`.
/// * `bump_bp` - One-sided rate or spread bump in basis points.
#[inline]
pub fn sensitivity_central_diff(
    pv_up: f64,
    pv_down: f64,
    bump_bp: f64,
) -> finstack_quant_core::Result<f64> {
    central_diff_by_width(pv_up, pv_down, 2.0 * bump_bp)
}

/// Compute a scaled central difference using the actual bump width.
///
/// # Arguments
///
/// * `pv_up` - Present value at the up-bumped input.
/// * `pv_down` - Present value at the down-bumped input.
/// * `width` - Distance between the up and down inputs, in the input's own
///   unit.
/// * `scale` - Factor applied to the per-unit difference (for example the
///   reporting unit of the sensitivity).
///
/// # Errors
///
/// Propagates the degenerate-width error from [`central_diff_by_width`] when
/// `width` is non-finite or negligibly small.
#[inline]
pub fn scaled_central_diff_by_width(
    pv_up: f64,
    pv_down: f64,
    width: f64,
    scale: f64,
) -> finstack_quant_core::Result<f64> {
    Ok(central_diff_by_width(pv_up, pv_down, width)? * scale)
}

/// Helper to bump a scalar price in MarketContext.
///
/// Creates a new MarketContext with the bumped price, leaving other data unchanged.
/// Used for computing delta and other price sensitivities via finite differences.
///
/// # Arguments
///
/// * `context` - Original market context containing the price to bump
/// * `price_id` - ID of the price scalar to bump (e.g., equity spot price)
/// * `bump_fraction` - Relative bump size as decimal (e.g., 0.01 for 1%)
///
/// # Returns
///
/// New MarketContext with the specified price bumped by the given percentage.
/// All other market data remains unchanged.
///
/// # Errors
///
/// Returns an error if:
/// - The price ID is not found in the market context
/// - The price data is invalid or corrupted
pub fn bump_scalar_price(
    context: &finstack_quant_core::market_data::context::MarketContext,
    price_id: &str,
    bump_fraction: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    let mut bumped = context.clone();
    bumped.apply_price_bump_fraction_in_place(price_id, bump_fraction)?;
    Ok(bumped)
}

/// Helper to bump a discount curve with parallel shift.
///
/// Creates a new MarketContext with a bumped discount curve using a parallel shift.
/// Used for computing DV01 (interest rate sensitivity) via finite differences.
///
/// # Arguments
///
/// * `context` - Original market context containing the discount curve
/// * `curve_id` - ID of the discount curve to bump (e.g., "USD-OIS")
/// * `bump_bp` - Bump size in basis points (e.g., 1.0 for 1bp)
///
/// # Returns
///
/// New MarketContext with the specified discount curve shifted in parallel by
/// the given amount. All other market data remains unchanged.
///
/// # Errors
///
/// Returns an error if:
/// - The curve ID is not found in the market context
/// - The bump operation fails due to invalid curve data
pub fn bump_discount_curve_parallel(
    context: &finstack_quant_core::market_data::context::MarketContext,
    curve_id: &finstack_quant_core::types::CurveId,
    bump_bp: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    use finstack_quant_core::market_data::bumps::BumpSpec;

    let target = context.curve_target(curve_id)?;
    context.bump([target.into_bump(BumpSpec::parallel_bp(bump_bp))])
}

/// Helper to bump a volatility surface by an **absolute** volatility amount (vol points).
///
/// This applies an additive parallel bump to the surface:
/// \[
/// \sigma'(t, k) = \max(0, \sigma(t, k) + \Delta\sigma)
/// \]
///
/// where `bump_abs` is expressed in *absolute* volatility units (e.g., `0.01` for +1 vol point).
///
/// # Non-Negativity Guarantee
///
/// The underlying `VolSurface` bump implementation ensures that bumped volatilities
/// are floored at zero. This means:
/// - For negative bumps (e.g., `bump_abs = -0.15` on a 10% vol surface), vols are clamped to 0.0
/// - This prevents mathematically invalid negative volatilities
/// - Vega calculations near zero vol may exhibit non-linearity due to this floor
///
/// Prefer this helper for market-standard vega/volga/vanna definitions (derivatives w.r.t. σ).
///
/// # Arguments
///
/// * `context` - Original market context cloned with one surface replaced by
///   its bumped copy.
/// * `vol_surface_id` - Identifier of the volatility surface to shock.
/// * `bump_abs` - Additive annualized-volatility shift in absolute decimal
///   units, such as `0.01` for one volatility point.
pub fn bump_surface_vol_absolute(
    context: &finstack_quant_core::market_data::context::MarketContext,
    vol_surface_id: &str,
    bump_abs: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    bump_surfaces_vol_absolute(
        context,
        std::slice::from_ref(&finstack_quant_core::types::CurveId::from(vol_surface_id)),
        bump_abs,
    )
}

/// Apply the same absolute parallel volatility bump to several surfaces.
pub(crate) fn bump_surfaces_vol_absolute(
    context: &finstack_quant_core::market_data::context::MarketContext,
    vol_surface_ids: &[finstack_quant_core::types::CurveId],
    bump_abs: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    use finstack_quant_core::market_data::bumps::{
        BumpMode, BumpSpec, BumpType, BumpUnits, MarketDataTarget,
    };

    if !bump_abs.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "absolute bump must be finite".to_string(),
        ));
    }
    if bump_abs == 0.0 {
        return Ok(context.clone());
    }

    context.bump(vol_surface_ids.iter().cloned().map(|id| {
        MarketDataTarget::VolSurface(id).into_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: bump_abs,
            bump_type: BumpType::Parallel,
        })
    }))
}

/// Compute a mixed partial derivative using central differences for two
/// variables with absolute bump sizes `h` (first variable) and `k` (second).
///
/// Uses exponent-scaled division so tiny widths (such as `1e-200`) do not
/// underflow the `4 * h * k` product in binary64.
///
/// Returns `[f(+h,+k) - f(+h,-k) - f(-h,+k) + f(-h,-k)] / (4 h k)`.
pub(crate) fn central_mixed<EEpp, EEpm, EEmp, Eemm>(
    eval_pp: EEpp,
    eval_pm: EEpm,
    eval_mp: EEmp,
    eval_mm: Eemm,
    h_abs: f64,
    k_abs: f64,
) -> finstack_quant_core::Result<f64>
where
    EEpp: FnOnce() -> finstack_quant_core::Result<f64>,
    EEpm: FnOnce() -> finstack_quant_core::Result<f64>,
    EEmp: FnOnce() -> finstack_quant_core::Result<f64>,
    Eemm: FnOnce() -> finstack_quant_core::Result<f64>,
{
    use finstack_quant_core::math::scaled::ScaledFloat;
    // Guard against invalid bump sizes
    if !h_abs.is_finite() || h_abs <= 0.0 {
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    if !k_abs.is_finite() || k_abs <= 0.0 {
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let v_pp = eval_pp()?;
    let v_pm = eval_pm()?;
    let v_mp = eval_mp()?;
    let v_mm = eval_mm()?;
    let numerator = (v_pp - v_pm) - (v_mp - v_mm);
    if !numerator.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "central mixed numerator is not finite".into(),
        ));
    }
    ScaledFloat::new(numerator)
        .div_scaled(ScaledFloat::new(4.0))
        .div_scaled(ScaledFloat::new(h_abs))
        .div_scaled(ScaledFloat::new(k_abs))
        .checked_value()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;

    #[test]
    fn central_mixed_rejects_nonpositive_or_invalid_hk() {
        let err_h = central_mixed(
            || Ok(0.0f64),
            || Ok(0.0f64),
            || Ok(0.0f64),
            || Ok(0.0f64),
            0.0,
            1.0,
        )
        .expect_err("should fail with non-positive h or k");
        match err_h {
            finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NonPositiveValue,
            ) => {}
            e => panic!("unexpected error: {e:?}"),
        }
        let err_k = central_mixed(
            || Ok(0.0f64),
            || Ok(0.0f64),
            || Ok(0.0f64),
            || Ok(0.0f64),
            1.0,
            0.0,
        )
        .expect_err("should fail with non-positive h or k");
        match err_k {
            finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NonPositiveValue,
            ) => {}
            e => panic!("unexpected error: {e:?}"),
        }
    }

    #[test]
    fn central_mixed_computes_known_cross_derivative() {
        // Tabulated x*y at the four corners around (1, 1), each axis ±0.01.
        let result = central_mixed(
            || Ok(1.0201),
            || Ok(0.9999),
            || Ok(0.9999),
            || Ok(0.9801),
            0.01,
            0.01,
        )
        .expect("central mixed derivative should succeed");

        assert!(
            (result - 1.0).abs() < 1e-10,
            "cross derivative of x*y should be 1.0, got {result}"
        );
    }

    #[test]
    fn scalar_helpers_preserve_variant_and_currency() {
        let price_scalar = MarketScalar::price(Money::from((99_i64, Currency::USD)));
        let rebuilt = scalar_with_numeric_value(&price_scalar, 101.0)
            .expect("valid scalar_with_numeric_value fixture");
        let money = rebuilt.get_price().expect("expected price scalar");
        assert_eq!(money.currency(), Currency::USD);
        assert_eq!(money.amount(), 101.0);

        let unitless = MarketScalar::unitless(0.02).expect("valid unitless scalar");
        let rebuilt = scalar_with_numeric_value(&unitless, 0.03)
            .expect("valid scalar_with_numeric_value fixture");
        assert_eq!(scalar_numeric_value(&rebuilt), 0.03);
    }

    #[test]
    fn replace_scalar_value_updates_only_requested_quote() {
        let market = MarketContext::new()
            .insert_price("A", MarketScalar::unitless(1.0).expect("valid scalar"))
            .insert_price(
                "B",
                MarketScalar::price(Money::from((2_i64, Currency::USD))),
            );
        let current = market.get_price("B").expect("quote should exist");
        let bumped = replace_scalar_value(&market, "B", current, 3.5)
            .expect("valid replace_scalar_value fixture");

        assert_eq!(
            scalar_numeric_value(bumped.get_price("A").expect("quote should exist")),
            1.0
        );
        assert_eq!(
            scalar_numeric_value(bumped.get_price("B").expect("quote should exist")),
            3.5
        );
    }

    #[test]
    fn scalar_price_bump_preserves_exact_money_and_reports_overflow() {
        let exact =
            Money::from_decimal_str("1.0000000000000001", Currency::USD).expect("exact money");
        let market = MarketContext::new().insert_price("P", MarketScalar::price(exact));
        let unchanged = bump_scalar_price(&market, "P", 0.0).expect("zero bump");
        assert_eq!(
            unchanged.get_price("P").expect("quote").get_price(),
            Some(exact)
        );
        let large = Money::from_decimal_str("1e28", Currency::USD).expect("large money");
        let market = MarketContext::new().insert_price("P", MarketScalar::price(large));
        assert!(bump_scalar_price(&market, "P", 900.0).is_err());
        assert_eq!(
            market.get_price("P").expect("original quote").get_price(),
            Some(large)
        );
    }

    #[test]
    fn central_difference_helpers_error_on_degenerate_width() {
        // A degenerate bump width must surface as an `Err`, never a silent
        // `0.0` (which is indistinguishable from a true zero Greek).
        for err in [
            central_diff_by_width(2.0, 1.0, 0.0).expect_err("zero width must error"),
            central_diff_by_width(2.0, 1.0, f64::NAN).expect_err("non-finite width must error"),
            sensitivity_central_diff(2.0, 1.0, 0.0).expect_err("zero bump_bp must error"),
            scaled_central_diff_by_width(2.0, 1.0, 0.0, 1e-4).expect_err("zero width must error"),
        ] {
            match err {
                finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NonPositiveValue,
                ) => {}
                e => panic!("unexpected error variant for degenerate width: {e:?}"),
            }
        }
        // Record 09 Cl. 2: no absolute width floor (1e-13 is representable and valid).
        assert!(
            (central_diff_by_width(2.0e-13, 1.0e-13, 1e-13).expect("valid tiny width") - 1.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn central_mixed_handles_1e_200_widths_without_underflow() {
        // Record 09 independent review evidence:
        // numerator = 1e-300, h = k = 1e-200 -> 1e-300 / (4 * 1e-200 * 1e-200) = 2.5e99.
        let result = central_mixed(
            || Ok(1e-300),
            || Ok(0.0),
            || Ok(0.0),
            || Ok(0.0),
            1e-200,
            1e-200,
        )
        .expect("scaled central mixed must not underflow 4*h*k");
        assert!(
            ((result - 2.5e99) / 2.5e99).abs() < 1e-12,
            "got {result}, expected 2.5e99"
        );
    }

    #[test]
    fn unequal_three_node_stencils_match_independent_examples() {
        // Record 09 independent review evidence:
        // V(x) = x^2 at -1, 0, +2 (c = 1, a = 2):
        // endpoint secant = 1, 3-node derivative at base = 0, curvature = 2.
        let deriv = unequal_three_node_derivative(1.0, 0.0, 4.0, 1.0, 2.0).expect("deriv");
        let curv = unequal_three_node_curvature(1.0, 0.0, 4.0, 1.0, 2.0).expect("curv");
        assert!((deriv - 0.0).abs() < 1e-15);
        assert!((curv - 2.0).abs() < 1e-15);
        assert!((central_diff_by_width(4.0, 1.0, 3.0).expect("secant") - 1.0).abs() < 1e-15);
    }

    #[test]
    fn central_difference_helpers_compute_known_values() {
        assert_eq!(
            central_diff_by_width(3.0, 1.0, 4.0).expect("non-degenerate width"),
            0.5
        );
        assert_eq!(
            sensitivity_central_diff(3.0, 1.0, 0.5).expect("non-degenerate bump_bp"),
            2.0
        );
        assert_eq!(
            scaled_central_diff_by_width(3.0, 1.0, 4.0, 0.5).expect("non-degenerate width"),
            0.25
        );
    }
}
