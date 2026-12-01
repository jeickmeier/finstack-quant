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
/// Vega is reported per **vol point** (1% = 0.01) across the library
/// (see `closed_form::greeks::bs_vega`). Second-order vol Greeks must use the
/// same axis: volga (`∂²V/∂σ²`) is reported per **vol point squared**, so a
/// finite difference taken in absolute-vol units must be multiplied by
/// `(1 vol point)² = (0.01)²` — equivalently divided by
/// `(bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL)²`.
pub const VOL_POINTS_PER_ABSOLUTE_VOL: f64 = 100.0;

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
    let mut min_vol: Option<f64> = None;
    for &expiry in surface.expiries() {
        for &strike in surface.secondary_values() {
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

/// Smallest bump width a central difference accepts when normalizing a
/// finite difference; narrower widths are numerically degenerate.
const MIN_FINITE_DIFF_WIDTH: f64 = 1e-12;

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
/// if `width` is non-finite or its magnitude is at or below
/// `MIN_FINITE_DIFF_WIDTH`. A degenerate bump width cannot yield a meaningful
/// sensitivity; returning a silent `0.0` would be indistinguishable from a true
/// zero Greek, so the degenerate case is surfaced as an error instead.
#[inline]
pub fn central_diff_by_width(
    pv_up: f64,
    pv_down: f64,
    width: f64,
) -> finstack_quant_core::Result<f64> {
    if !width.is_finite() || width.abs() <= MIN_FINITE_DIFF_WIDTH {
        tracing::warn!(
            width,
            min_width = MIN_FINITE_DIFF_WIDTH,
            "finite-difference bump width is degenerate; cannot normalize sensitivity"
        );
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    Ok((pv_up - pv_down) / width)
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
/// * `bump_pct` - Relative bump size as decimal (e.g., 0.01 for 1%)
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
    bump_pct: f64,
) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
    let mut bumped = context.clone();
    bumped.apply_price_bump_fraction_in_place(price_id, bump_pct)?;
    Ok(bumped)
}

/// Compute a central finite difference of an instrument's PV with respect to
/// a single scalar price (typically a spot rate / underlying level), using a
/// **relative** bump.
///
/// Returns `(PV(s * (1 + h)) - PV(s * (1 - h))) / (2 * s * h)`.
///
/// Used by FX/equity delta calculators that share the "look up scalar, bump
/// up/down by relative %, central difference" pattern.
///
/// # Arguments
///
/// * `inst` - Instrument repriced in each bumped market.
/// * `market` - Base market context holding the scalar quote.
/// * `as_of` - Valuation date of each reprice.
/// * `scalar_id` - Identifier of the scalar quote (spot or price) bumped
///   relatively up and down.
/// * `bump_pct` - Relative bump as a decimal (`0.01` for 1%); the result is
///   per unit of the scalar.
///
/// # Errors
///
/// Returns [`InputError::NonPositiveValue`](finstack_quant_core::InputError::NonPositiveValue)
/// if the implied bump width `s * h` is non-finite or non-positive (e.g. when
/// the spot `s` is zero). A degenerate bump width cannot yield a meaningful
/// sensitivity, so it is surfaced as an error rather than a silent `0.0`.
pub fn central_diff_scalar_relative<I>(
    inst: &I,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    scalar_id: &str,
    bump_pct: f64,
) -> finstack_quant_core::Result<f64>
where
    I: crate::instruments::Instrument + ?Sized,
{
    let scalar = market.get_price(scalar_id)?;
    let current = scalar_numeric_value(scalar);
    let bump_size = current * bump_pct;
    if !bump_size.is_finite() || bump_size <= 0.0 {
        tracing::warn!(
            scalar_id,
            spot = current,
            bump_pct,
            bump_size,
            "relative finite-difference bump width is degenerate (zero/negative spot?); \
             cannot compute sensitivity"
        );
        return Err(finstack_quant_core::InputError::NonPositiveValue.into());
    }
    let up = bump_scalar_price(market, scalar_id, bump_pct)?;
    let down = bump_scalar_price(market, scalar_id, -bump_pct)?;
    let pv_up = inst.value_raw(&up, as_of)?;
    let pv_dn = inst.value_raw(&down, as_of)?;
    central_diff_by_width(pv_up, pv_dn, 2.0 * bump_size)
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
        BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump,
    };

    if !bump_abs.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "absolute bump must be finite".to_string(),
        ));
    }
    if bump_abs == 0.0 {
        return Ok(context.clone());
    }

    context.bump(
        vol_surface_ids
            .iter()
            .cloned()
            .map(|id| MarketBump::VolSurface {
                id,
                spec: BumpSpec {
                    mode: BumpMode::Additive,
                    units: BumpUnits::Fraction,
                    value: bump_abs,
                    bump_type: BumpType::Parallel,
                },
            }),
    )
}

/// Compute a mixed partial derivative using central differences for two
/// variables with absolute bump sizes `h` (first variable) and `k` (second).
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
    Ok((v_pp - v_pm - v_mp + v_mm) / (4.0 * h_abs * k_abs))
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
        let h = 0.01;
        let k = 0.01;
        let result = central_mixed(
            || Ok((1.0 + h) * (1.0 + k)),
            || Ok((1.0 + h) * (1.0 - k)),
            || Ok((1.0 - h) * (1.0 + k)),
            || Ok((1.0 - h) * (1.0 - k)),
            h,
            k,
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
            central_diff_by_width(2.0, 1.0, 1e-13).expect_err("sub-tolerance width must error"),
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
