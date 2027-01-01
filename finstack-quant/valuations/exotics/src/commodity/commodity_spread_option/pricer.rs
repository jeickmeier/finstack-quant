//! Commodity spread option pricer using Kirk's approximation.
//!
//! Kirk's approximation (1995) prices spread options on two correlated
//! commodities by reducing the problem to a single-asset Black-76 formula
//! with adjusted volatility.
//!
//! # Algorithm
//!
//! Given forward prices F1, F2, strike K, vols sigma1, sigma2, and
//! correlation rho:
//!
//! 1. Adjusted strike: K_adj = F2 + K
//! 2. Weight: w = F2 / (F2 + K)
//! 3. Kirk's vol: `sigma_kirk = hypot(a - rho * b, b * sqrt((1 - rho)(1 + rho)))`
//!    where `a = sigma1`, `b = sigma2 * w`, `w = F2 / (F2 + K)`
//! 4. Call price = Black76(F1, K_adj, sigma_kirk, T, DF)
//! 5. Put price (direct Black-76 put): P = DF * (K_adj * N(-d2) - F1 * N(-d1))
//!
//! # Guard Conditions
//!
//! - Kirk's approximation requires a finite positive adjusted strike `F2 + K > 0`.
//!   The pricer fails closed with a validation error rather than returning
//!   intrinsic value.
//! - Correlation must be in [-1, 1].
//!
//! # References
//!
//! - Kirk, E. (1995). "Correlation in the Energy Markets." `docs/REFERENCES.md#kirk-1995`

use crate::commodity::commodity_spread_option::CommoditySpreadOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::types::OptionType;

/// Compute the present value of a commodity spread option using Kirk's approximation.
pub(crate) fn compute_pv(
    inst: &CommoditySpreadOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    let raw = compute_pv_raw(inst, market, as_of)?;
    Money::from_model_value(raw, inst.currency)
}

/// Compute the raw full-precision present value of a commodity spread option using Kirk's approximation.
pub(crate) fn compute_pv_raw(
    inst: &CommoditySpreadOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    inst.validate()?;

    // Post-expiry: option is fully settled
    if as_of > inst.expiry {
        return Ok(0.0);
    }

    let t = inst.time_to_expiry(as_of)?;

    let f1 = inst.leg_forward(market, &inst.leg1_forward_curve_id)?;
    let f2 = inst.leg_forward(market, &inst.leg2_forward_curve_id)?;

    let disc = market.get_discount(inst.discount_curve_id.as_str())?;
    let df = disc.df_between_dates(as_of, inst.expiry)?;

    // At expiry or zero time: return intrinsic value
    if t <= 0.0 {
        let intrinsic = match inst.option_type {
            OptionType::Call => (f1 - f2 - inst.strike).max(0.0),
            OptionType::Put => (inst.strike - (f1 - f2)).max(0.0),
        };
        return Ok(intrinsic * inst.quantity * df);
    }

    let unit_price = kirk_price(inst, market, f1, f2, t, df)?;

    Ok(unit_price * inst.quantity)
}

/// Kirk's approximation for spread option pricing.
///
/// Returns the per-unit option price (already discounted).
fn kirk_price(
    inst: &CommoditySpreadOption,
    market: &MarketContext,
    f1: f64,
    f2: f64,
    t: f64,
    df: f64,
) -> finstack_quant_core::Result<f64> {
    if !f1.is_finite() || f1 <= 0.0 || !f2.is_finite() || f2 <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySpreadOption '{}' requires finite positive forwards for Kirk's lognormal model, got F1={f1}, F2={f2}",
            inst.id
        )));
    }
    let surface1 = market.get_surface(inst.leg1_vol_surface_id.as_str())?;
    surface1.require_quote_type(VolQuoteType::BlackLognormal)?;
    surface1.require_secondary_axis(VolSurfaceAxis::Strike)?;
    let sigma1 = finstack_quant_models::volatility::get_surface_vol_clamped(&surface1, t, f1)?;

    let surface2 = market.get_surface(inst.leg2_vol_surface_id.as_str())?;
    surface2.require_quote_type(VolQuoteType::BlackLognormal)?;
    surface2.require_secondary_axis(VolSurfaceAxis::Strike)?;
    let sigma2 = finstack_quant_models::volatility::get_surface_vol_clamped(&surface2, t, f2)?;

    let rho = inst.correlation;

    // Kirk's adjusted strike
    let k_adj = f2 + inst.strike;

    // A non-positive adjusted strike is outside Kirk's lognormal domain.
    // Returning intrinsic here discards stochastic spread optionality and can
    // report a plausible but materially wrong zero for puts, so fail closed.
    if !k_adj.is_finite() || k_adj <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySpreadOption '{}' is outside Kirk's domain: F2 + strike = {k_adj}; use a bivariate-normal or Monte Carlo spread model",
            inst.id
        )));
    }

    // Numerically stable, cancellation-free Kirk volatility (accepted
    // COMMODITY-SPREAD Clause 3):
    //   a = σ_1, b = w * σ_2, σ_kirk = hypot(a - ρ * b, b * sqrt((1 - ρ)(1 + ρ)))
    let w = f2 / k_adj;
    let a = sigma1;
    let b = sigma2 * w;
    let one_minus_rho_sq = ((1.0 - rho) * (1.0 + rho)).max(0.0);
    let sigma_kirk = (a - rho * b).hypot(b * one_minus_rho_sq.sqrt());
    if !sigma_kirk.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySpreadOption '{}' produced non-finite Kirk volatility",
            inst.id
        )));
    }

    // Zero vol case: return intrinsic
    if sigma_kirk <= 0.0 {
        let intrinsic = match inst.option_type {
            OptionType::Call => (f1 - k_adj).max(0.0),
            OptionType::Put => (k_adj - f1).max(0.0),
        };
        return Ok(intrinsic * df);
    }

    // Price the requested Kirk leg directly to avoid a parity subtraction.
    Ok(df * black76_price(f1, k_adj, sigma_kirk, t, inst.option_type)?)
}
