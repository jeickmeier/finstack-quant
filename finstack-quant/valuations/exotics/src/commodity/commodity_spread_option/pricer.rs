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
//! 3. Kirk's vol: sigma_kirk = sqrt(sigma1^2 - 2*rho*sigma1*sigma2*w + (sigma2*w)^2)
//! 4. Call price = Black76(F1, K_adj, sigma_kirk, T, DF)
//! 5. Put price (direct Black-76 put): P = DF * (K_adj * N(-d2) - F1 * N(-d1))
//!
//! # Guard Conditions
//!
//! - Kirk's approximation breaks down when F2 + K ~ 0 (division by near-zero).
//!   A guard returns intrinsic value when |F2 + K| < epsilon.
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

/// Minimum denominator for Kirk's approximation (F2 + K).
/// When `k_adj = F2 + K <= KIRK_DENOM_EPSILON` (zero or negative), the
/// Black-76 mapping `ln(F1/k_adj)` is undefined and Kirk's formula breaks
/// down entirely. In that region we fall back to the discounted intrinsic
/// value `df*(F1-F2-K)` for the call; the put is worthless by put-call
/// parity. This guard covers both the near-zero and strictly negative cases.
const KIRK_DENOM_EPSILON: f64 = 1e-10;

/// Compute the present value of a commodity spread option using Kirk's approximation.
pub(crate) fn compute_pv(
    inst: &CommoditySpreadOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    inst.validate()?;

    // Post-expiry: option is fully settled
    if as_of > inst.expiry {
        return Ok(Money::from((0_i64, inst.currency)));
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
        return Money::from_model_value(intrinsic * inst.quantity * df, inst.currency);
    }

    let unit_price = kirk_price(inst, market, f1, f2, t, df)?;

    Money::from_model_value(unit_price * inst.quantity, inst.currency)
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
    if k_adj <= KIRK_DENOM_EPSILON {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySpreadOption '{}' is outside Kirk's domain: F2 + strike = {k_adj}; use a bivariate-normal or Monte Carlo spread model",
            inst.id
        )));
    }

    // Kirk's vol: sigma_kirk = sqrt(sigma1^2 - 2*rho*sigma1*sigma2*w + (sigma2*w)^2)
    // where w = F2 / (F2 + K)
    let w = f2 / k_adj;
    let sigma_kirk_sq = sigma1 * sigma1 - 2.0 * rho * sigma1 * sigma2 * w + (sigma2 * w).powi(2);

    // Guard against numerical issues (negative variance from extreme inputs)
    let sigma_kirk = if sigma_kirk_sq <= 0.0 {
        0.0
    } else {
        sigma_kirk_sq.sqrt()
    };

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
