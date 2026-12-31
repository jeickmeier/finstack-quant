//! FX delta-quoted volatility smile conversion and evaluation.
//!
//! Market FX volatility surfaces quote implied volatility in delta space using:
//! - `ATM` (at-the-money delta-neutral straddle volatility)
//! - `25D` (and optionally `10D`) risk reversal (`RR = sigma_call - sigma_put`)
//! - `25D` (and optionally `10D`) smile butterfly (`BF = 0.5 * (sigma_call + sigma_put) - sigma_ATM`)
//!
//! Given these quotes and a forward FX rate `F`, this module delegates wing
//! recovery, delta-to-strike inversion, and smile monotonicity checks to the
//! checked kernels in [`finstack_quant_core::market_data::surfaces`], interpolates
//! quote-space curves linearly in expiry, and interpolates linearly in strike across
//! the recovered pillar smile with an explicit strike boundary policy.

use super::VolBoundary;
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, VolConstruction, VolGridOpts, VolInterpolationMode, VolQuoteType,
    VolSurface, VolSurfaceAxis, checked_ln_ratio, fx_option_delta_to_strike,
    fx_smile_pillars_checked, interpolate_fx_wing_vols, recover_fx_wing_vols,
};
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::{InputError, Result};

use finstack_quant_core::{dates::VolatilityClock, money::fx::CurrencyPair, types::CurveId};

/// Annual decimal Black sigmas for one stored FX row. Ten-delta labels occur together.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct FxDeltaPillarVols {
    /// Delta-neutral-straddle volatility.
    pub atm: f64,
    /// Absolute 25-delta put volatility.
    pub put_25d: f64,
    /// Absolute 25-delta call volatility.
    pub call_25d: f64,
    /// Absolute 10-delta put volatility when quoted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_10d: Option<f64>,
    /// Absolute 10-delta call volatility when quoted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_10d: Option<f64>,
}

/// Direct FX smile observation with the source's clock and delivery forward.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct FxDeltaQuote {
    /// Annualized decimal Black volatility on the source expiry clock.
    pub sigma: f64,
    /// Identity of the delta-quoted surface.
    pub source_id: CurveId,
    /// Ordered base and quote currencies for the forward and strikes.
    pub pair: CurrencyPair,
    /// Unshifted Black quote convention.
    pub quote_type: VolQuoteType,
    /// Optional date basis of the input expiry grid.
    pub expiry_clock: Option<VolatilityClock>,
    /// Requested and effective positive expiry in source years.
    pub expiry: f64,
    /// Delivery forward in quote currency per base unit.
    pub forward: f64,
    /// Requested strike in forward units.
    pub requested_strike: f64,
    /// Strike used after applying the chosen wing policy.
    pub effective_strike: f64,
    /// Wing policy applied to the requested strike.
    pub boundary: VolBoundary,
    /// Relative tolerance applied to each represented pillar's smaller delta tail.
    pub delta_rel_tol: f64,
}

type SmileQuoteRow = (f64, (f64, f64), Option<(f64, f64)>);

fn recover_row(surface: &FxDeltaVolSurface, index: usize) -> Result<SmileQuoteRow> {
    let atm = surface.atm_vols()[index];
    let wings_25d = recover_fx_wing_vols(atm, surface.rr_25d()[index], surface.bf_25d()[index])?;
    let wings_10d = match (surface.rr_10d(), surface.bf_10d()) {
        (Some(rr10), Some(bf10)) => Some(recover_fx_wing_vols(atm, rr10[index], bf10[index])?),
        _ => None,
    };
    Ok((atm, wings_25d, wings_10d))
}

fn interpolate_row(
    surface: &FxDeltaVolSurface,
    i0: usize,
    i1: usize,
    expiry: f64,
) -> Result<SmileQuoteRow> {
    if i0 == i1 {
        return recover_row(surface, i0);
    }
    let expiries = surface.expiries();
    let t0 = expiries[i0];
    let t1 = expiries[i1];
    if expiry.total_cmp(&t0).is_eq() {
        return recover_row(surface, i0);
    }
    if expiry.total_cmp(&t1).is_eq() {
        return recover_row(surface, i1);
    }
    let dt = t1 - t0;
    if !dt.is_finite() || dt <= 0.0 {
        return Err(crate::invalid_input(
            "FX delta volatility surface expiries must be strictly increasing across brackets",
        ));
    }
    // Form both weights directly from the endpoints to avoid `1 - u` rounding cancellation.
    let w0 = (t1 - expiry) / dt;
    let w1 = (expiry - t0) / dt;
    let atm0 = surface.atm_vols()[i0];
    let atm1 = surface.atm_vols()[i1];
    let (atm, sp25, sc25) = interpolate_fx_wing_vols(
        w0,
        (atm0, surface.rr_25d()[i0], surface.bf_25d()[i0]),
        w1,
        (atm1, surface.rr_25d()[i1], surface.bf_25d()[i1]),
    )?;
    let wings_10d = match (surface.rr_10d(), surface.bf_10d()) {
        (Some(rr10), Some(bf10)) => {
            let (_, sp10, sc10) = interpolate_fx_wing_vols(
                w0,
                (atm0, rr10[i0], bf10[i0]),
                w1,
                (atm1, rr10[i1], bf10[i1]),
            )?;
            Some((sp10, sc10))
        }
        _ => None,
    };
    Ok((atm, (sp25, sc25), wings_10d))
}

/// Convert an unsigned Garman-Kohlhagen forward delta into a domestic-per-foreign FX strike.
///
/// Uses the premium-unadjusted forward delta convention:
/// - For calls (`is_call = true`), `Delta_call = N(d1) = delta_abs`.
/// - For puts (`is_call = false`), `|Delta_put| = N(-d1) = delta_abs`.
///
/// # Arguments
///
/// * `is_call` - Selects call delta (`true`) or put delta magnitude (`false`).
/// * `delta_abs` - Unsigned forward delta magnitude strictly inside `(0, 1)` (for example `0.25` for a 25-delta call or 25-delta put).
/// * `forward` - Strictly positive finite FX forward rate (domestic per unit foreign).
/// * `vol` - Strictly positive finite Black implied volatility as an annualized decimal (for example `0.10` for 10%).
/// * `expiry` - Strictly positive finite time to expiry in years.
/// * `delta_rel_tol` - Finite relative tolerance in (0,1) on the smaller represented forward delta tail.
///
/// # Returns
///
/// Returns the strictly positive strike `K` satisfying the forward delta convention within `delta_rel_tol`.
///
/// # Errors
///
/// Returns an error if any numerical input is non-finite or outside its positive/`(0, 1)` domain,
/// or if extreme `vol * sqrt(expiry)` / tail inputs cause the inverted strike to overflow,
/// underflow to zero, or lose delta-roundtrip accuracy beyond `delta_rel_tol`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::volatility::{delta_to_strike, strike_to_delta};
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let strike = delta_to_strike(true, 0.25, 1.10, 0.12, 1.0, 1e-3)?;
/// let delta = strike_to_delta(true, strike, 1.10, 0.12, 1.0)?;
/// assert!((delta - 0.25).abs() < 1e-6);
/// # Ok(())
/// # }
/// ```
pub fn delta_to_strike(
    is_call: bool,
    delta_abs: f64,
    forward: f64,
    vol: f64,
    expiry: f64,
    delta_rel_tol: f64,
) -> Result<f64> {
    fx_option_delta_to_strike(is_call, delta_abs, forward, vol, expiry, delta_rel_tol)
}

/// Compute unsigned Garman-Kohlhagen forward delta magnitude from an FX strike.
///
/// Uses the premium-unadjusted forward delta convention:
/// - For calls (`is_call = true`), returns `N(d1)`.
/// - For puts (`is_call = false`), returns `|Delta_put| = N(-d1)`.
///
/// # Arguments
///
/// * `is_call` - Selects call delta (`true`) or unsigned put delta magnitude (`false`).
/// * `strike` - Strictly positive finite option strike in domestic-per-foreign units.
/// * `forward` - Strictly positive finite FX forward rate in the same units as `strike`.
/// * `vol` - Strictly positive finite annualized decimal Black volatility.
/// * `expiry` - Strictly positive finite time to expiry in years.
///
/// # Returns
///
/// Returns the unsigned forward delta in `[0, 1]`.
///
/// # Errors
///
/// Returns [`InputError::NonPositiveValue`] when any input is non-finite or non-positive, or a
/// validation error when `vol * sqrt(expiry)` underflows to zero or overflows `f64`.
pub fn strike_to_delta(
    is_call: bool,
    strike: f64,
    forward: f64,
    vol: f64,
    expiry: f64,
) -> Result<f64> {
    if !strike.is_finite()
        || strike <= 0.0
        || !forward.is_finite()
        || forward <= 0.0
        || !vol.is_finite()
        || vol <= 0.0
        || !expiry.is_finite()
        || expiry <= 0.0
    {
        return Err(InputError::NonPositiveValue.into());
    }
    let vol_sqrt_t = vol * expiry.sqrt();
    if !vol_sqrt_t.is_finite() || vol_sqrt_t <= 0.0 {
        return Err(crate::invalid_input(
            "FX volatility * sqrt(expiry) must be positive and finite",
        ));
    }
    let ln_fk = checked_ln_ratio(forward, strike);
    let d1 = ln_fk / vol_sqrt_t + 0.5 * vol_sqrt_t;
    if !d1.is_finite() {
        return Err(crate::invalid_input(
            "FX Black d1 overflowed finite f64 range",
        ));
    }
    let signed_d1 = if is_call { d1 } else { -d1 };
    norm_cdf(signed_d1)
}

/// Evaluate an [`FxDeltaVolSurface`] at `(expiry, strike)` given an explicit FX `forward`.
///
/// Enforces strict expiry bounds `[expiries.first(), expiries.last()]`. At an exact stored expiry
/// knot, only that row's ATM/RR/BF quotes are recovered; between expiries, ATM, risk-reversal,
/// and butterfly quotes are interpolated linearly in expiry before recovering wing volatilities and
/// mapping delta pillars to strikes at `(expiry, forward)`. Strike interpolation is linear between
/// pillar strikes with the selected wing boundary.
///
/// # Arguments
///
/// * `surface` - Validated FX delta volatility surface supplying ATM, RR, and BF term structures.
/// * `expiry` - Strictly positive finite query expiry in years; must fall within the surface's stored `[T_min, T_max]` expiry span.
/// * `strike` - Strictly positive finite query strike in domestic-per-foreign units.
/// * `forward` - Strictly positive finite FX forward rate at `expiry` in the same units as `strike`.
///
/// * `boundary` - Refuse strikes outside the smile or hold the nearest wing sigma flat. Expiry remains strict.
/// * `delta_rel_tol` - Finite relative tolerance in (0,1) on the smaller represented forward delta tail.
///
/// # Returns
///
/// Returns the source identity, annual Black sigma, forward and requested and effective coordinates.
///
/// # Errors
///
/// Returns an error if `expiry`, `strike`, or `forward` is non-positive or non-finite, if
/// `expiry` lies outside `[T_min, T_max]`, if recovered wing volatilities are non-positive, or if
/// inverted pillar strikes are non-monotone or violate `delta_rel_tol`.
pub fn get_fx_delta_vol(
    surface: &FxDeltaVolSurface,
    expiry: f64,
    strike: f64,
    forward: f64,
    boundary: VolBoundary,
    delta_rel_tol: f64,
) -> Result<FxDeltaQuote> {
    if !expiry.is_finite()
        || expiry <= 0.0
        || !strike.is_finite()
        || strike <= 0.0
        || !forward.is_finite()
        || forward <= 0.0
    {
        return Err(InputError::NonPositiveValue.into());
    }
    let (i0, i1) = super::source::segment(surface.expiries(), expiry)?;
    let (atm, wings_25d, wings_10d) = interpolate_row(surface, i0, i1, expiry)?;
    let (strikes, vols) =
        fx_smile_pillars_checked(forward, expiry, atm, wings_25d, wings_10d, delta_rel_tol)?;
    let sigma = super::source::linear(&strikes, &vols, strike, boundary)?;
    Ok(FxDeltaQuote {
        sigma,
        source_id: surface.id().clone(),
        pair: surface.pair(),
        quote_type: surface.quote_type(),
        expiry_clock: surface.expiry_clock().cloned(),
        expiry,
        forward,
        requested_strike: strike,
        effective_strike: strike.clamp(strikes[0], strikes[strikes.len() - 1]),
        boundary,
        delta_rel_tol,
    })
}

/// Recover the pillar volatilities stored at `expiry_index` on `surface`.
///
/// # Arguments
///
/// * `surface` - Validated FX delta volatility surface.
/// * `expiry_index` - Zero-based index into `surface.expiries()`.
///
/// # Returns
///
/// Returns named ATM, 25-delta and any paired 10-delta annual decimal volatilities.
///
/// # Errors
///
/// Returns a validation error when `expiry_index` is out of range for the FX delta surface or when
/// the stored quotes fail wing recovery.
pub fn get_fx_delta_pillar_vols(
    surface: &FxDeltaVolSurface,
    expiry_index: usize,
) -> Result<FxDeltaPillarVols> {
    let expiries = surface.expiries();
    if expiry_index >= expiries.len() {
        return Err(crate::invalid_input(format!(
            "expiry_index {expiry_index} out of range for the FX delta surface '{}' (len={})",
            surface.id().as_str(),
            expiries.len()
        )));
    }
    let (atm, (sp25, sc25), wings_10d) = recover_row(surface, expiry_index)?;
    Ok(FxDeltaPillarVols {
        atm,
        put_25d: sp25,
        call_25d: sc25,
        put_10d: wings_10d.map(|w| w.0),
        call_10d: wings_10d.map(|w| w.1),
    })
}

/// Materialize an [`FxDeltaVolSurface`] onto a strike-by-expiry [`VolSurface`] grid.
///
/// Converts each expiry slice's delta pillars into strikes using its explicit delivery forward
/// `delivery_forwards[i]`, takes the exact IEEE-754 union (`f64::total_cmp` + exact dedup without
/// tolerance coalescing) as the strike axis, and samples every expiry row linearly with flat wing
/// clamping. The selected interpolation mode governs subsequent queries of the stored grid.
///
/// # Arguments
///
/// * `output_id` - Nonblank identifier for the sampled strike grid.
/// * `delta_rel_tol` - Relative tolerance strictly inside (0,1) for each represented forward delta.
/// * `surface` - Validated FX delta volatility surface to materialize.
/// * `delivery_forwards` - Positive finite outright FX forward rates (`quote` per `base`), one per expiry in `surface.expiries()`.
/// * `interpolation_mode` - Interpolate the output grid in implied volatility or total variance.
///
/// # Returns
///
/// Returns a strike-indexed [`VolSurface`] storing `VolQuoteType::BlackLognormal` and the selected interpolation mode.
///
/// # Errors
///
/// Returns [`InputError::DimensionMismatch`] when `delivery_forwards.len() != surface.expiries().len()`,
/// [`InputError::NonPositiveValue`] when any delivery forward is non-positive or non-finite, or an
/// error if any expiry row produces invalid wings, non-monotone pillar strikes, or invalid
/// delta-to-strike accuracy.
pub fn materialize_fx_delta_surface(
    surface: &FxDeltaVolSurface,
    delivery_forwards: &[f64],
    interpolation_mode: VolInterpolationMode,
    output_id: &str,
    delta_rel_tol: f64,
) -> Result<VolSurface> {
    let expiries = surface.expiries();
    if delivery_forwards.len() != expiries.len() {
        return Err(InputError::DimensionMismatch.into());
    }
    if delivery_forwards
        .iter()
        .any(|&fwd| !fwd.is_finite() || fwd <= 0.0)
    {
        return Err(InputError::NonPositiveValue.into());
    }

    let mut row_smiles = Vec::new();
    let mut all_strikes = Vec::new();
    let allocation = || crate::invalid_input("FX strike union exceeds allocation limits");
    row_smiles
        .try_reserve_exact(expiries.len())
        .map_err(|_| allocation())?;
    let upper = expiries
        .len()
        .checked_mul(if surface.rr_10d().is_some() { 5 } else { 3 })
        .ok_or_else(allocation)?;
    all_strikes
        .try_reserve_exact(upper)
        .map_err(|_| allocation())?;
    for (idx, (&expiry, &forward)) in expiries.iter().zip(delivery_forwards.iter()).enumerate() {
        let (atm, wings_25d, wings_10d) = recover_row(surface, idx)?;
        let (strikes, vols) =
            fx_smile_pillars_checked(forward, expiry, atm, wings_25d, wings_10d, delta_rel_tol)?;
        all_strikes.extend_from_slice(&strikes);
        row_smiles.push((strikes, vols));
    }

    all_strikes.sort_by(f64::total_cmp);
    all_strikes.dedup_by(|a, b| a.total_cmp(b).is_eq());

    let count = expiries
        .len()
        .checked_mul(all_strikes.len())
        .ok_or(InputError::DimensionMismatch)?;
    let mut flat_vols = Vec::new();
    flat_vols
        .try_reserve_exact(count)
        .map_err(|_| crate::invalid_input("FX strike grid exceeds allocation limits"))?;
    for (row_strikes, row_vols) in &row_smiles {
        for &strike in &all_strikes {
            flat_vols.push(super::source::linear(
                row_strikes,
                row_vols,
                strike,
                VolBoundary::Flat,
            )?);
        }
    }

    let out = VolSurface::from_grid(
        output_id,
        expiries,
        &all_strikes,
        &flat_vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode,
        },
        None,
    )?;
    let out = match surface.expiry_clock() {
        Some(clock) => out.with_expiry_clock(clock.clone()),
        None => out,
    };
    out.with_construction(VolConstruction::FxDelta {
        surface: surface.clone(),
        delivery_forwards: delivery_forwards.to_vec(),
        delta_rel_tol,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::fx::CurrencyPair;

    fn sample_surface() -> FxDeltaVolSurface {
        FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-VOL".into(),
                pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
                expiries: vec![0.5, 1.0],
                atm_vols: vec![0.10, 0.11],
                rr_25d: vec![0.01, 0.015],
                bf_25d: vec![0.002, 0.003],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn materialize_builds_vol_surface_for_valid_quotes() {
        use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
        use time::macros::date;

        let clock = VolatilityClock::new(
            date!(2025 - 01 - 01),
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .unwrap();
        let surface = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-VOL".into(),
                pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
                expiries: vec![0.5, 1.0],
                atm_vols: vec![0.10, 0.11],
                rr_25d: vec![0.01, 0.015],
                bf_25d: vec![0.002, 0.003],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(clock.clone()),
            },
        )
        .unwrap();
        let materialized = materialize_fx_delta_surface(
            &surface,
            &[1.10, 1.12],
            VolInterpolationMode::Vol,
            "FX-STRIKES",
            1e-3,
        )
        .unwrap();
        assert_eq!(materialized.expiries(), &[0.5, 1.0]);
        assert_eq!(materialized.interpolation_mode(), VolInterpolationMode::Vol);
        assert!(materialized.secondary_values().len() >= 3);
        assert_eq!(materialized.expiry_clock(), Some(&clock));
        assert_eq!(materialized.id().as_str(), "FX-STRIKES");
        let mut state = serde_json::to_value(&materialized).unwrap();
        let restored = serde_json::from_value::<VolSurface>(state.clone()).unwrap();
        assert_eq!(
            restored.construction(),
            Some(&VolConstruction::FxDelta {
                surface,
                delivery_forwards: vec![1.10, 1.12],
                delta_rel_tol: 1e-3
            })
        );
        state["construction"]["delivery_forwards"] = serde_json::json!([1.1]);
        assert!(serde_json::from_value::<VolSurface>(state).is_err());
    }

    #[test]
    fn materialize_rejects_mismatched_or_non_positive_forwards() {
        let surface = sample_surface();
        assert!(
            materialize_fx_delta_surface(
                &surface,
                &[1.10],
                VolInterpolationMode::Vol,
                "FX-STRIKES",
                1e-3
            )
            .is_err()
        );
        assert!(
            materialize_fx_delta_surface(
                &surface,
                &[1.10, 0.0],
                VolInterpolationMode::Vol,
                "FX-STRIKES",
                1e-3
            )
            .is_err()
        );
    }
}
