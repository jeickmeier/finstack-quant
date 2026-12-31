//! Bachelier normal option pricing formulas and Greeks.
//!
//! Functions take a forward `F`, strike `K`, normal volatility `sigma_n`, and
//! expiry `t` in years. They return undiscounted values on a unit annuity or
//! unit discount factor; callers multiply by the relevant annuity, discount
//! factor, notional, or PV01 outside this module.
//!
//! Prices at `t == 0` or `sigma_n == 0` are intrinsic value. Unlike Black-76,
//! the forward and strike may be negative because the normal model supports
//! negative rates and prices. The checked entrypoints in `forward` validate
//! the inputs before calling these kernels.
//!
//! # References
//!
//! - Bachelier, L. (1900), "Theorie de la speculation". `docs/REFERENCES.md#bachelier-1900`
//!
//! - Hull, J. C., *Options, Futures, and Other Derivatives*. `docs/REFERENCES.md#hull-options-futures`
//!

use crate::gaussian::{norm_cdf_or_nan, norm_pdf_or_nan};
use crate::types::OptionType;

/// Preserve the spread scale when two opposite-signed levels overflow on subtraction.
pub(super) fn normal_log_distance(forward: f64, strike: f64) -> f64 {
    let spread = forward - strike;
    if spread.is_finite() {
        spread.abs().ln()
    } else {
        (0.5 * forward - 0.5 * strike).abs().ln() + std::f64::consts::LN_2
    }
}

/// Log normal time value, using the complement of the Mills ratio in the tail.
/// Work with log standard deviation so trial prices need not fit binary64.
pub(super) fn normal_log_time_value(log_distance: f64, log_sd: f64) -> f64 {
    let z = (log_distance - log_sd).exp();
    let log_density = -0.5 * (z * z + std::f64::consts::TAU.ln());
    if z >= 4.0 {
        // 1 - z R(z) = r/(z+r) with r = 1/(z+2/(z+3/...)).
        let mut r = 0.0;
        for n in (1..=64).rev() {
            r = f64::from(n) / (z + r);
        }
        log_sd + log_density + r.ln() - (z + r).ln()
    } else {
        log_sd + (norm_pdf_or_nan(z) - z * norm_cdf_or_nan(-z)).ln()
    }
}

/// Standardized spread `d = (F - K) / sd` and deviation `sd = sigma_n sqrt(T)`
/// for positive volatility and expiry.
#[inline]
fn standardize(forward: f64, strike: f64, sigma_n: f64, t: f64) -> (f64, f64) {
    let sd = sigma_n * t.sqrt();
    let spread = forward - strike;
    let d = if sd.is_normal() && spread.is_finite() {
        spread / sd
    } else {
        (normal_log_distance(forward, strike) - sigma_n.ln() - 0.5 * t.ln())
            .exp()
            .copysign(spread)
    };
    (d, sd)
}

/// Undiscounted Bachelier price on a unit annuity: `(F - K) N(d) + sd n(d)`
/// for a call and `(K - F) N(-d) + sd n(d)` for a put.
///
/// Zero expiry or volatility gives the intrinsic value. The caller has checked
/// the inputs, as [`super::bachelier_price`] does.
pub(crate) fn bachelier_unit_price(
    forward: f64,
    strike: f64,
    sigma_n: f64,
    t: f64,
    side: OptionType,
) -> f64 {
    let intrinsic = side.intrinsic(forward, strike);
    if sigma_n == 0.0 || t == 0.0 {
        return intrinsic;
    }
    let (d, sd) = standardize(forward, strike, sigma_n, t);
    if d.abs() >= 4.0 || !sd.is_normal() || !(forward - strike).is_finite() {
        let log_sd = sigma_n.ln() + 0.5 * t.ln();
        return intrinsic
            + normal_log_time_value(normal_log_distance(forward, strike), log_sd).exp();
    }
    let (spread, d_side) = match side {
        OptionType::Call => (forward - strike, d),
        OptionType::Put => (strike - forward, -d),
    };
    spread * norm_cdf_or_nan(d_side) + sd * norm_pdf_or_nan(d)
}

/// Undiscounted Bachelier forward delta, gamma and vega on a unit annuity.
///
/// The caller has checked the inputs: finite, with positive volatility and
/// expiry.
pub(crate) fn bachelier_unit_greeks(
    forward: f64,
    strike: f64,
    sigma_n: f64,
    t: f64,
    side: OptionType,
) -> (f64, f64, f64) {
    let (d, sd) = standardize(forward, strike, sigma_n, t);
    let delta = match side {
        OptionType::Call => norm_cdf_or_nan(d),
        OptionType::Put => -norm_cdf_or_nan(-d),
    };
    let density = norm_pdf_or_nan(d);
    if sd.is_normal() && density.is_normal() {
        return (delta, density / sd, t.sqrt() * density);
    }
    let log_density = -0.5 * (d * d + std::f64::consts::TAU.ln());
    let log_h = 0.5 * t.ln();
    (
        delta,
        (log_density - sigma_n.ln() - log_h).exp(),
        (log_density + log_h).exp(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f64 = 1e-10;

    #[test]
    fn test_bachelier_put_call_parity() {
        // Put-Call parity: Call - Put = F - K
        let forward = 0.03;
        let strike = 0.025;
        let sigma = 0.005;
        let t = 2.0;

        let call = bachelier_unit_price(forward, strike, sigma, t, OptionType::Call);
        let put = bachelier_unit_price(forward, strike, sigma, t, OptionType::Put);

        let parity_diff = call - put - (forward - strike);
        assert!(
            parity_diff.abs() < EPSILON,
            "Bachelier put-call parity violated: diff = {}",
            parity_diff
        );
    }

    #[test]
    fn test_bachelier_atm_symmetry() {
        // ATM: Call = Put when F = K
        let forward = 0.03;
        let strike = 0.03; // ATM
        let sigma = 0.005;
        let t = 1.0;

        let call = bachelier_unit_price(forward, strike, sigma, t, OptionType::Call);
        let put = bachelier_unit_price(forward, strike, sigma, t, OptionType::Put);

        assert!(
            (call - put).abs() < EPSILON,
            "Bachelier ATM call != put: {} vs {}",
            call,
            put
        );
    }

    #[test]
    fn test_bachelier_vega_positive() {
        let forward = 0.03;
        let strike = 0.025;
        let sigma = 0.005;
        let t = 1.0;

        let vega = bachelier_unit_greeks(forward, strike, sigma, t, OptionType::Call).2;
        assert!(vega > 0.0, "Bachelier vega should be positive");
    }

    #[test]
    fn test_bachelier_delta_bounds() {
        let forward = 0.03;
        let sigma = 0.005;
        let t = 1.0;

        let delta_itm = bachelier_unit_greeks(forward, 0.01, sigma, t, OptionType::Call).0;
        assert!(delta_itm > 0.9, "ITM call delta should be close to 1");

        let delta_otm = bachelier_unit_greeks(forward, 0.05, sigma, t, OptionType::Call).0;
        assert!(delta_otm < 0.1, "OTM call delta should be close to 0");

        let delta_atm = bachelier_unit_greeks(forward, forward, sigma, t, OptionType::Call).0;
        assert!(
            (delta_atm - 0.5).abs() < 0.01,
            "ATM call delta should be ~0.5"
        );
    }

    #[test]
    fn test_bachelier_gamma_positive() {
        let forward = 0.03;
        let strike = 0.025;
        let sigma = 0.005;
        let t = 1.0;

        let gamma = bachelier_unit_greeks(forward, strike, sigma, t, OptionType::Call).1;
        assert!(gamma > 0.0, "Bachelier gamma should be positive");

        let gamma_atm = bachelier_unit_greeks(forward, forward, sigma, t, OptionType::Call).1;
        let gamma_otm =
            bachelier_unit_greeks(forward, forward + 0.02, sigma, t, OptionType::Call).1;
        assert!(
            gamma_atm > gamma_otm,
            "ATM gamma should be higher than OTM gamma"
        );
    }
}
