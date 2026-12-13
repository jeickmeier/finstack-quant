//! Bachelier normal option pricing formulas and Greeks.
//!
//! Functions take a forward `F`, strike `K`, normal volatility `sigma_n`, and
//! expiry `t` in years. They return undiscounted values on a unit annuity or
//! unit discount factor; callers multiply by the relevant annuity, discount
//! factor, notional, or PV01 outside this module.
//!
//! Boundary inputs with `t == 0` or `sigma_n == 0` return intrinsic value for
//! prices and zero or digital-limit values for Greeks. Unlike Black-76, the
//! forward and strike may be negative because the normal model supports
//! negative rates and prices. Non-finite inputs, negative volatility, or
//! negative expiry return `NaN`; checked entrypoints return validation errors.
//!
//! # References
//!
//! - Bachelier, L. (1900), "Theorie de la speculation". `docs/REFERENCES.md#bachelier-1900`
//!
//! - Hull, J. C., *Options, Futures, and Other Derivatives*. `docs/REFERENCES.md#hull-options-futures`
//!

use crate::gaussian::{norm_cdf_or_nan, norm_pdf_or_nan};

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

#[derive(Clone, Copy, Debug)]
struct BachelierState {
    st: f64,
    d: f64,
}

#[inline]
fn valid_bachelier_inputs(forward: f64, strike: f64, sigma_n: f64, t: f64) -> bool {
    [forward, strike, sigma_n, t].iter().all(|x| x.is_finite()) && sigma_n >= 0.0 && t >= 0.0
}

#[inline]
fn bachelier_state(forward: f64, strike: f64, sigma_n: f64, t: f64) -> Option<BachelierState> {
    if t <= 0.0 || sigma_n <= 0.0 {
        return None;
    }

    let st = sigma_n * t.sqrt();
    let spread = forward - strike;
    let d = if st.is_normal() && spread.is_finite() {
        spread / st
    } else {
        (normal_log_distance(forward, strike) - sigma_n.ln() - 0.5 * t.ln())
            .exp()
            .copysign(spread)
    };
    Some(BachelierState { st, d })
}

/// Bachelier normal call price with unit annuity.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price `F`; may be negative.
/// - `strike`: Strike `K`; may be negative.
/// - `sigma_n`: Normal volatility in price or rate units per square-root year.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `(F - K) N(d) + sigma_n sqrt(T) n(d)` before multiplying by any
/// annuity, discount factor, or notional. At zero expiry or volatility returns
/// intrinsic value `(forward - strike).max(0.0)`. Invalid inputs return `NaN`.
///
pub(crate) fn bachelier_call(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) => {
            if state.d.abs() >= 4.0 || !state.st.is_normal() || !(forward - strike).is_finite() {
                return (forward - strike).max(0.0)
                    + normal_log_time_value(
                        normal_log_distance(forward, strike),
                        sigma_n.ln() + 0.5 * t.ln(),
                    )
                    .exp();
            }
            (forward - strike) * norm_cdf_or_nan(state.d) + state.st * norm_pdf_or_nan(state.d)
        }
        None => (forward - strike).max(0.0),
    }
}

/// Bachelier normal put price with unit annuity.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price `F`; may be negative.
/// - `strike`: Strike `K`; may be negative.
/// - `sigma_n`: Normal volatility in price or rate units per square-root year.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `(K - F) N(-d) + sigma_n sqrt(T) n(d)` before multiplying by any
/// annuity, discount factor, or notional. At zero expiry or volatility returns
/// intrinsic value `(strike - forward).max(0.0)`. Invalid inputs return `NaN`.
pub(crate) fn bachelier_put(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) => {
            if state.d.abs() >= 4.0 || !state.st.is_normal() || !(forward - strike).is_finite() {
                return (strike - forward).max(0.0)
                    + normal_log_time_value(
                        normal_log_distance(forward, strike),
                        sigma_n.ln() + 0.5 * t.ln(),
                    )
                    .exp();
            }
            (strike - forward) * norm_cdf_or_nan(-state.d) + state.st * norm_pdf_or_nan(state.d)
        }
        None => (strike - forward).max(0.0),
    }
}

/// Bachelier vega with respect to normal volatility.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price.
/// - `strike`: Exercise rate or price, expressed in the same units as
///   `forward`.
/// - `sigma_n`: Normal volatility.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `sqrt(T) n(d)` on the same unit-annuity scale as
/// [`bachelier_call`]. At zero volatility, the ATM right derivative is positive for positive time. Off ATM it is zero.
/// Returns zero at expiry and NaN for invalid inputs.
pub(crate) fn bachelier_vega(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) => t.sqrt() * norm_pdf_or_nan(state.d),
        None if forward.partial_cmp(&strike) == Some(std::cmp::Ordering::Equal)
            && sigma_n == 0.0 =>
        {
            t.sqrt() * norm_pdf_or_nan(0.0)
        }
        None => 0.0,
    }
}

/// Bachelier call delta with respect to the forward.
///
/// # Returns
///
/// Returns `N(d)` in the valid normal-model domain. At zero expiry or zero
/// normal volatility, returns the intrinsic digital limit: `1.0` when
/// `forward >= strike`, otherwise `0.0`. Invalid inputs return `NaN`.
///
/// # Arguments
///
/// * `forward` - Forward rate or forward price on the unit-annuity pricing
///   scale.
/// * `strike` - Option strike in the same units as `forward`.
/// * `sigma_n` - Annualized normal volatility in forward-price units, not a
///   lognormal percentage volatility.
/// * `t` - Time to expiry in years.
pub(crate) fn bachelier_delta_call(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) => norm_cdf_or_nan(state.d),
        None => {
            if forward >= strike {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// Bachelier put delta with respect to the forward.
///
/// # Returns
///
/// Returns call delta minus one. This is the forward delta of the undiscounted
/// unit-annuity Bachelier put.
///
/// # Arguments
///
/// * `forward` - Forward rate or forward price on the unit-annuity pricing
///   scale.
/// * `strike` - Option strike in the same units as `forward`.
/// * `sigma_n` - Annualized normal volatility in forward-price units, not a
///   lognormal percentage volatility.
/// * `t` - Time to expiry in years.
pub(crate) fn bachelier_delta_put(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) => -norm_cdf_or_nan(-state.d),
        None => bachelier_delta_call(forward, strike, sigma_n, t) - 1.0,
    }
}

/// Bachelier gamma with respect to the forward.
///
/// # Returns
///
/// Returns `n(d) / (sigma_n sqrt(T))` in the valid normal-model domain and
/// `0.0` at zero expiry or volatility. Invalid inputs return `NaN`.
///
/// # Arguments
///
/// * `forward` - Forward rate or forward price on the unit-annuity pricing
///   scale.
/// * `strike` - Option strike in the same units as `forward`.
/// * `sigma_n` - Annualized normal volatility in forward-price units, not a
///   lognormal percentage volatility.
/// * `t` - Time to expiry in years.
pub(crate) fn bachelier_gamma(forward: f64, strike: f64, sigma_n: f64, t: f64) -> f64 {
    if !valid_bachelier_inputs(forward, strike, sigma_n, t) {
        return f64::NAN;
    }
    match bachelier_state(forward, strike, sigma_n, t) {
        Some(state) if !state.st.is_normal() => {
            (-0.5 * (state.d * state.d + std::f64::consts::TAU.ln()) - sigma_n.ln() - 0.5 * t.ln())
                .exp()
        }
        Some(state) => norm_pdf_or_nan(state.d) / state.st,
        None => 0.0,
    }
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

        let call = bachelier_call(forward, strike, sigma, t);
        let put = bachelier_put(forward, strike, sigma, t);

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

        let call = bachelier_call(forward, strike, sigma, t);
        let put = bachelier_put(forward, strike, sigma, t);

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

        let vega = bachelier_vega(forward, strike, sigma, t);
        assert!(vega > 0.0, "Bachelier vega should be positive");
    }

    #[test]
    fn test_bachelier_delta_bounds() {
        let forward = 0.03;
        let sigma = 0.005;
        let t = 1.0;

        let delta_itm = bachelier_delta_call(forward, 0.01, sigma, t);
        assert!(delta_itm > 0.9, "ITM call delta should be close to 1");

        let delta_otm = bachelier_delta_call(forward, 0.05, sigma, t);
        assert!(delta_otm < 0.1, "OTM call delta should be close to 0");

        let delta_atm = bachelier_delta_call(forward, forward, sigma, t);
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

        let gamma = bachelier_gamma(forward, strike, sigma, t);
        assert!(gamma > 0.0, "Bachelier gamma should be positive");

        let gamma_atm = bachelier_gamma(forward, forward, sigma, t);
        let gamma_otm = bachelier_gamma(forward, forward + 0.02, sigma, t);
        assert!(
            gamma_atm > gamma_otm,
            "ATM gamma should be higher than OTM gamma"
        );
    }
}
