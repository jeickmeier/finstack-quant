//! Bounded annual volatility inversion in original premium units.

use super::bachelier::{normal_log_distance, normal_log_time_value};
use super::black::{
    black_log_time_value, deterministic_log_moneyness, discounted_leg, shifted_log_moneyness,
};
use super::calculation::{OptionModel, price_at};
use super::forward::{validate_bachelier, validate_black_shifted, validate_black76};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::{norm_cdf_unchecked, norm_pdf_unchecked};
use finstack_quant_core::validation::{validate_f64_non_negative, validate_f64_positive};
use finstack_quant_core::{Error, InputError, Result};

/// Search interval and paired premium replay tolerances. No defaults are inferred.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawIvControls")]
pub struct IvControls {
    max_vol: f64,
    vol_tol: f64,
    max_iterations: usize,
    price_abs_tol: f64,
    price_rel_tol: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawIvControls {
    /// Inclusive upper bound on annual volatility in model units.
    #[schemars(extend("exclusiveMinimum" = 0))]
    max_vol: f64,
    /// Positive absolute stopping tolerance in annual volatility units.
    #[schemars(extend("exclusiveMinimum" = 0))]
    vol_tol: f64,
    /// Positive budget of Brent updates after endpoint evaluation.
    #[schemars(range(min = 1))]
    max_iterations: usize,
    /// Absolute premium tolerance in the original price units.
    #[schemars(range(min = 0.0))]
    price_abs_tol: f64,
    /// Relative tolerance as a fraction of each target premium.
    #[schemars(range(min = 0.0))]
    price_rel_tol: f64,
}

impl TryFrom<RawIvControls> for IvControls {
    type Error = Error;
    fn try_from(raw: RawIvControls) -> Result<Self> {
        Self::new(
            raw.max_vol,
            raw.vol_tol,
            raw.max_iterations,
            raw.price_abs_tol,
            raw.price_rel_tol,
        )
    }
}

impl IvControls {
    /// Validate the search budget and both price acceptance gates.
    ///
    /// # Arguments
    ///
    /// * `max_vol` - Positive upper endpoint in annual model volatility units.
    /// * `vol_tol` - Positive absolute coordinate tolerance in the same units.
    /// * `max_iterations` - Maximum number of Brent updates, at least one.
    /// * `price_abs_tol` - Nonnegative absolute error allowance in premium units.
    /// * `price_rel_tol` - Nonnegative fractional error allowance applied separately
    ///   to the total premium and to the out-of-the-money premium.
    ///
    /// # Errors
    ///
    /// Rejects non-finite values, invalid bounds and two zero price tolerances.
    pub fn new(
        max_vol: f64,
        vol_tol: f64,
        max_iterations: usize,
        price_abs_tol: f64,
        price_rel_tol: f64,
    ) -> Result<Self> {
        validate_f64_positive(max_vol, "max_vol")?;
        BrentSolver::new(vol_tol, max_iterations)?;
        validate_f64_non_negative(price_abs_tol, "price_abs_tol")?;
        validate_f64_non_negative(price_rel_tol, "price_rel_tol")?;
        if price_abs_tol == 0.0 && price_rel_tol == 0.0 {
            return Err(Error::Validation(
                "at least one price tolerance must be positive".into(),
            ));
        }
        Ok(Self {
            max_vol,
            vol_tol,
            max_iterations,
            price_abs_tol,
            price_rel_tol,
        })
    }

    /// Inclusive upper endpoint in annual model volatility units.
    #[must_use]
    pub fn get_max_vol(&self) -> f64 {
        self.max_vol
    }
    /// Absolute Brent coordinate tolerance in annual model volatility units.
    #[must_use]
    pub fn get_vol_tol(&self) -> f64 {
        self.vol_tol
    }
    /// Maximum Brent updates after endpoint evaluation.
    #[must_use]
    pub fn get_max_iterations(&self) -> usize {
        self.max_iterations
    }
    /// Absolute acceptance tolerance in original premium units.
    #[must_use]
    pub fn get_price_abs_tol(&self) -> f64 {
        self.price_abs_tol
    }
    /// Fractional premium tolerance.
    #[must_use]
    pub fn get_price_rel_tol(&self) -> f64 {
        self.price_rel_tol
    }

    fn replay(&self, actual: f64, target: f64) -> Result<()> {
        if target > 0.0 && actual <= 0.0 {
            return Err(Error::Internal(
                "positive option premium lost in final repricing".into(),
            ));
        }
        let residual = (actual - target).abs();
        // Divide only the positive remainder. This avoids forming an
        // overflowing relative budget, or rounding it to zero on tiny quotes.
        if actual.is_finite()
            && (residual <= self.price_abs_tol
                || (target > 0.0
                    && self.price_rel_tol > 0.0
                    && (residual - self.price_abs_tol) / target <= self.price_rel_tol))
        {
            return Ok(());
        }
        Err(InputError::VolatilityConversionFailed {
            tolerance: self.price_rel_tol.mul_add(target, self.price_abs_tol),
            residual,
        }
        .into())
    }
}

/// Error-free addition of finite represented values when the high part fits.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let hi = a + b;
    let z = hi - a;
    (hi, (a - (hi - z)) + (b - z))
}

enum Law {
    Normal {
        distance: f64,
        log_distance: f64,
    },
    Black {
        distance: f64,
        scale: f64,
        leg_ratio: f64,
        cap_gap: f64,
    },
}

impl Law {
    fn black(distance: f64, scale: f64, cap_gap: f64) -> Self {
        Self::Black {
            distance,
            scale,
            leg_ratio: (-distance).exp(),
            cap_gap,
        }
    }

    /// In the central region compute (q - p)/(q + p) in units of the
    /// normal standard deviation or the larger Black leg. Use the log-domain
    /// kernel for the tails and whenever the scaling would lose a premium.
    #[inline]
    fn objective(&self, sigma: f64, h: f64, otm: f64, log_target: f64) -> Result<f64> {
        if sigma == 0.0 {
            return Ok(-1.0);
        }
        let sd = sigma * h;
        match *self {
            Self::Normal { distance, .. } if sd.is_normal() => {
                let z = distance / sd;
                if z < 4.0 {
                    let q = norm_pdf_unchecked(z) - z * norm_cdf_unchecked(-z);
                    let p = otm / sd;
                    if p.is_normal() && q.is_normal() && q > 0.0 {
                        return Ok((q - p) / (q + p));
                    }
                }
            }
            Self::Black {
                distance,
                scale,
                leg_ratio,
                cap_gap,
            } if sd > 1.0 && leg_ratio.is_normal() && otm / scale > 0.5 * leg_ratio => {
                // Near the cap, ln(p) can round to ln(cap) before the solver
                // sees the supplied gap. Evaluate the same bounded residual
                // via the two complementary Gaussian tails in units of scale.
                let z = distance / sd;
                let gap = leg_ratio * norm_cdf_unchecked(z - 0.5 * sd)
                    + norm_cdf_unchecked(-z - 0.5 * sd);
                let target_gap = cap_gap / scale;
                if target_gap == 0.0 {
                    return Err(Error::Internal("unresolved Black cap gap".into()));
                }
                return Ok((target_gap - gap) / (leg_ratio - gap + otm / scale));
            }
            Self::Black {
                distance,
                scale,
                leg_ratio,
                ..
            } if (0.01..=8.0).contains(&sd) && distance <= 1.0 && distance < 4.0 * sd => {
                let z = distance / sd;
                let q = leg_ratio * norm_cdf_unchecked(0.5 * sd - z)
                    - norm_cdf_unchecked(-0.5 * sd - z);
                let p = otm / scale;
                if p.is_normal() && q > 0.0 {
                    return Ok((q - p) / (q + p));
                }
            }
            _ => {}
        }
        Ok(((self.log_otm(sigma, h)? - log_target) * 0.5).tanh())
    }

    fn log_otm(&self, sigma: f64, h: f64) -> Result<f64> {
        let result = match *self {
            Self::Normal { log_distance, .. } => {
                normal_log_time_value(log_distance, sigma.ln() + h.ln())
            }
            Self::Black {
                distance, scale, ..
            } => {
                let log_scale = scale.ln();
                let sd = sigma * h;
                if sd.is_infinite() {
                    // The finite log-price limit at infinite total deviation.
                    log_scale - distance
                } else if distance == 0.0 && sd > 1.0 {
                    // Keep the small complement when erf rounds to the upper bound.
                    log_scale + (-libm::erfc(sd / (2.0 * std::f64::consts::SQRT_2))).ln_1p()
                } else if sd == 0.0 && distance == 0.0 {
                    log_scale + sigma.ln() + h.ln() - 0.5 * std::f64::consts::TAU.ln()
                } else if sd == 0.0 {
                    return Err(Error::Internal("unresolved Black total deviation".into()));
                } else {
                    log_scale + black_log_time_value(distance, sd)?
                }
            }
        };
        if result.is_nan() {
            return Err(Error::Internal("unresolved OTM log premium".into()));
        }
        Ok(result)
    }
}

fn target(model: &OptionModel, price: f64) -> Result<(Law, f64, f64)> {
    let (law, expiry, lower, upper) = match *model {
        OptionModel::BlackScholes {
            spot,
            strike,
            rate,
            div_yield,
            expiry,
            is_call,
            theta_days_per_year,
        } => {
            if let Some(days) = theta_days_per_year {
                validate_f64_positive(days, "theta_days_per_year")?;
            }
            let _ = price_at(model, 0.0)?;
            let a = discounted_leg(spot, div_yield, expiry, (-div_yield * expiry).exp());
            let b = discounted_leg(strike, rate, expiry, (-rate * expiry).exp());
            let m = deterministic_log_moneyness(spot, strike, rate, div_yield, expiry)
                .ok_or_else(|| Error::Internal("unresolved spot inversion coordinates".into()))?;
            let scale = a.max(b);
            let lower = if rate == 0.0 && div_yield == 0.0 {
                if is_call {
                    two_sum(spot, -strike)
                } else {
                    two_sum(strike, -spot)
                }
            } else if (is_call && m > 0.0) || (!is_call && m < 0.0) {
                if price == 0.0 {
                    return Err(Error::Validation(
                        "zero option premium falls below positive discounted intrinsic value"
                            .into(),
                    ));
                }
                let intrinsic = scale * -(-m.abs()).exp_m1();
                if price < (if is_call { a } else { b })
                    && (price - intrinsic).abs() <= scale * (4.0 * f64::EPSILON)
                {
                    return Err(Error::Internal(
                        "cannot resolve discounted intrinsic boundary at the supplied precision"
                            .into(),
                    ));
                }
                (intrinsic, 0.0)
            } else {
                (0.0, 0.0)
            };
            let cap = if is_call { a } else { b };
            (
                Law::black(m.abs(), scale, cap - price),
                expiry,
                lower,
                Some((cap, 0.0)),
            )
        }
        OptionModel::Bachelier {
            forward,
            strike,
            expiry,
            is_call,
        } => {
            validate_bachelier(forward, strike, 0.0, expiry)?;
            let diff = if is_call {
                two_sum(forward, -strike)
            } else {
                two_sum(strike, -forward)
            };
            (
                Law::Normal {
                    distance: diff.0.abs(),
                    log_distance: normal_log_distance(forward, strike),
                },
                expiry,
                diff,
                None,
            )
        }
        OptionModel::Black76 {
            forward,
            strike,
            expiry,
            is_call,
        }
        | OptionModel::ShiftedBlack {
            forward,
            strike,
            expiry,
            is_call,
            ..
        } => {
            let shift = if let OptionModel::ShiftedBlack { shift, .. } = *model {
                validate_black_shifted(forward, strike, 0.0, expiry, shift)?;
                shift
            } else {
                validate_black76(forward, strike, 0.0, expiry)?;
                0.0
            };
            let distance = shifted_log_moneyness(forward, strike, shift).abs();
            let lower = if is_call {
                two_sum(forward, -strike)
            } else {
                two_sum(strike, -forward)
            };
            let (cap, tail) = two_sum(if is_call { forward } else { strike }, shift);
            (
                Law::black(distance, forward.max(strike) + shift, (cap - price) + tail),
                expiry,
                lower,
                Some((cap, tail)),
            )
        }
    };
    validate_f64_positive(expiry, "implied volatility expiry")?;
    if let Some((cap, tail)) = upper
        && (price > cap
            || (price.partial_cmp(&cap) == Some(std::cmp::Ordering::Equal) && tail <= 0.0))
    {
        return Err(Error::Validation(format!(
            "option premium {price} must be below the exclusive upper bound {cap}"
        )));
    }
    let otm = if lower.0 > 0.0 {
        (price - lower.0) - lower.1
    } else {
        price
    };
    if !otm.is_finite() || otm < 0.0 {
        return Err(Error::Validation(format!(
            "option premium {price} falls below intrinsic value {}",
            lower.0
        )));
    }
    Ok((law, expiry.sqrt(), otm))
}

/// Invert a European option premium on an explicit annual-volatility bracket.
/// The coordinate stopping tolerance does not certify volatility accuracy.
/// Every candidate must reprice both the supplied option and its OTM time value.
///
/// # Arguments
///
/// * `model` - Original option terms. Expiry must be positive in model years.
/// * `price` - Nonnegative spot premium for Black-Scholes or undiscounted
///   unit premium for Black-76, shifted Black and Bachelier.
/// * `controls` - Annual-volatility bracket and paired premium tolerances.
///   Normal volatility uses underlying units, other models use decimal volatility.
///
/// # Errors
///
/// Rejects unidentified or inadmissible quotes. Propagates insufficient bracket,
/// exhausted solver budget, numerical range errors and failed premium checks.
pub fn implied_vol(model: &OptionModel, price: f64, controls: &IvControls) -> Result<f64> {
    validate_f64_non_negative(price, "option premium")?;
    let (law, h, otm) = target(model, price)?;
    let sigma = if otm == 0.0 {
        0.0
    } else {
        let log_target = otm.ln();
        let root = BrentSolver::new(controls.vol_tol, controls.max_iterations)?.solve_in_bracket(
            |sigma| {
                let residual = law.objective(sigma, h, otm, log_target)?;
                // Normalizing the premium can flip the sign of a rounded
                // endpoint zero. Require equality of the OTM leg in original
                // units, since equality of rounded ITM premiums can hide an
                // out-of-bracket target. Both replay gates still apply.
                if sigma.to_bits() == controls.max_vol.to_bits() && residual < 0.0 {
                    let mut leg = *model;
                    if otm < price {
                        let (OptionModel::BlackScholes { is_call, .. }
                        | OptionModel::Black76 { is_call, .. }
                        | OptionModel::ShiftedBlack { is_call, .. }
                        | OptionModel::Bachelier { is_call, .. }) = &mut leg;
                        *is_call = !*is_call;
                    }
                    if price_at(&leg, sigma)?.to_bits() == otm.to_bits() {
                        return Ok(0.0);
                    }
                }
                Ok(residual)
            },
            0.0,
            controls.max_vol,
        )?;
        if !root.is_finite() || root <= 0.0 || root > controls.max_vol {
            return Err(Error::Internal(format!(
                "interior premium {price} produced invalid implied volatility {root}"
            )));
        }
        root
    };
    controls.replay(price_at(model, sigma)?, price)?;
    let replay = if sigma == 0.0 {
        0.0
    } else {
        law.log_otm(sigma, h)?.exp()
    };
    controls.replay(replay, otm)?;
    Ok(sigma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::closed_form::{bachelier_call, bachelier_put, black_call, black_put, black_vega};

    fn invert_black(
        price: f64,
        forward: f64,
        strike: f64,
        expiry: f64,
        is_call: bool,
    ) -> Result<f64> {
        implied_vol(
            &OptionModel::Black76 {
                forward,
                strike,
                expiry,
                is_call,
            },
            price,
            &IvControls::new(20.0, 1e-15, 200, 0.0, 1e-8)?,
        )
    }
    fn invert_normal(
        price: f64,
        forward: f64,
        strike: f64,
        expiry: f64,
        is_call: bool,
    ) -> Result<f64> {
        implied_vol(
            &OptionModel::Bachelier {
                forward,
                strike,
                expiry,
                is_call,
            },
            price,
            &IvControls::new(1e3, 1e-17, 200, 0.0, 1e-8)?,
        )
    }

    /// Base round-trip tolerance on implied volatility (σ_implied vs σ_true).
    const VOL_TOL: f64 = 1e-12;

    /// Compute a dynamic tolerance that accounts for the fundamental
    /// floating-point precision limit of the OTM conversion.
    ///
    /// For deep ITM options, `otm_price = price - intrinsic` loses
    /// significant digits. The resulting vol error is bounded by
    /// `ε × intrinsic / vega`, which exceeds 1e-12 for extreme cases.
    fn rt_tolerance_black(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) -> f64 {
        let intrinsic = if is_call {
            (forward - strike).max(0.0)
        } else {
            (strike - forward).max(0.0)
        };
        let vega = black_vega(forward, strike, sigma, t);
        let precision_limit = if vega > f64::MIN_POSITIVE {
            f64::EPSILON * intrinsic / vega
        } else {
            0.0
        };
        // Use base tolerance or the cancellation-limited precision (with 4× safety factor)
        VOL_TOL.max(precision_limit * 4.0)
    }

    /// Compute price from vol, then recover vol, assert round-trip accuracy.
    fn assert_rt_black(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) {
        let price = if is_call {
            black_call(forward, strike, sigma, t)
        } else {
            black_put(forward, strike, sigma, t)
        };

        let implied = invert_black(price, forward, strike, t, is_call).unwrap_or_else(|_| {
            panic!(
                "invert_black failed: F={forward}, K={strike}, σ={sigma}, T={t}, \
                 call={is_call}, price={price:.6e}"
            )
        });

        let err = (implied - sigma).abs();
        let tol = rt_tolerance_black(forward, strike, sigma, t, is_call);
        assert!(
            err < tol,
            "Black round-trip |{implied:.15e} - {sigma:.15e}| = {err:.2e} > {tol:.2e} \
             (F={forward}, K={strike}, T={t}, call={is_call})"
        );
    }

    fn assert_rt_bach(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) {
        let price = if is_call {
            bachelier_call(forward, strike, sigma, t)
        } else {
            bachelier_put(forward, strike, sigma, t)
        };

        let implied = invert_normal(price, forward, strike, t, is_call).unwrap_or_else(|_| {
            panic!(
                "invert_normal failed: F={forward}, K={strike}, σ_n={sigma}, T={t}, \
                     call={is_call}, price={price:.6e}"
            )
        });

        let err = (implied - sigma).abs();
        assert!(
            err < VOL_TOL,
            "Bachelier round-trip |{implied:.15e} - {sigma:.15e}| = {err:.2e} > {VOL_TOL:.2e} \
             (F={forward}, K={strike}, T={t}, call={is_call})"
        );
    }

    #[test]
    fn black_rt_atm_various_expiries() {
        let f = 0.05;
        let k = 0.05;
        let sigma = 0.20;
        for &t in &[0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
            assert_rt_black(f, k, sigma, t, true);
            assert_rt_black(f, k, sigma, t, false);
        }
    }

    #[test]
    fn black_rt_various_vols() {
        let f = 0.05;
        let k = 0.05;
        let t = 1.0;
        for &sigma in &[0.01, 0.05, 0.10, 0.20, 0.50, 1.0, 2.0] {
            assert_rt_black(f, k, sigma, t, true);
            assert_rt_black(f, k, sigma, t, false);
        }
    }

    #[test]
    fn black_rt_otm_calls() {
        let f = 0.05;
        let sigma = 0.20;
        let t = 1.0;
        for &k in &[0.055, 0.06, 0.07, 0.08, 0.10] {
            assert_rt_black(f, k, sigma, t, true);
        }
    }

    #[test]
    fn black_rt_otm_puts() {
        let f = 0.05;
        let sigma = 0.20;
        let t = 1.0;
        for &k in &[0.045, 0.04, 0.03, 0.02] {
            assert_rt_black(f, k, sigma, t, false);
        }
    }

    #[test]
    fn black_rt_itm_calls() {
        let f = 0.05;
        let sigma = 0.20;
        let t = 1.0;
        for &k in &[0.045, 0.04, 0.03, 0.02] {
            assert_rt_black(f, k, sigma, t, true);
        }
    }

    #[test]
    fn black_rt_itm_puts() {
        let f = 0.05;
        let sigma = 0.20;
        let t = 1.0;
        for &k in &[0.055, 0.06, 0.07, 0.08] {
            assert_rt_black(f, k, sigma, t, false);
        }
    }

    #[test]
    fn black_rt_deep_otm() {
        let f = 0.05;
        let sigma = 0.20;
        let t = 1.0;
        // Call K = 2F, Put K = F/2
        assert_rt_black(f, 0.10, sigma, t, true);
        assert_rt_black(f, 0.025, sigma, t, false);
    }

    #[test]
    fn black_rt_near_zero_vol() {
        let f = 0.05;
        let k = 0.05;
        let t = 1.0;
        assert_rt_black(f, k, 0.001, t, true);
        assert_rt_black(f, k, 0.001, t, false);
    }

    #[test]
    fn black_rt_high_vol() {
        let f = 0.05;
        let k = 0.05;
        let t = 1.0;
        assert_rt_black(f, k, 3.0, t, true);
        assert_rt_black(f, k, 3.0, t, false);
    }

    #[test]
    fn black_rt_short_expiry() {
        let f = 0.05;
        let sigma = 0.20;
        for &k in &[0.05, 0.055, 0.045] {
            assert_rt_black(f, k, sigma, 0.01, true);
            assert_rt_black(f, k, sigma, 0.01, false);
        }
    }

    #[test]
    fn black_rt_long_expiry() {
        let f = 0.05;
        let k = 0.05;
        let sigma = 0.20;
        assert_rt_black(f, k, sigma, 30.0, true);
        assert_rt_black(f, k, sigma, 30.0, false);
    }

    #[test]
    fn black_rt_equity_like() {
        // Typical equity parameters: S=100, K=100, σ=30%, T=0.5
        let f = 100.0;
        let sigma = 0.30;
        let t = 0.5;
        for &k in &[80.0, 90.0, 100.0, 110.0, 120.0] {
            assert_rt_black(f, k, sigma, t, true);
            assert_rt_black(f, k, sigma, t, false);
        }
    }

    #[test]
    fn black_put_call_parity_consistency() {
        let f = 0.05;
        let k = 0.06;
        let sigma = 0.25;
        let t = 1.0;

        let call_price = black_call(f, k, sigma, t);
        let put_price = black_put(f, k, sigma, t);

        let vol_from_call = invert_black(call_price, f, k, t, true).expect("call should succeed");
        let vol_from_put = invert_black(put_price, f, k, t, false).expect("put should succeed");

        assert!(
            (vol_from_call - vol_from_put).abs() < VOL_TOL,
            "Put-call parity: vol_call={vol_from_call:.15e} != vol_put={vol_from_put:.15e}"
        );
    }

    #[test]
    fn black_put_call_parity_itm() {
        let f = 0.05;
        let k = 0.04; // call is ITM
        let sigma = 0.25;
        let t = 1.0;

        let call_price = black_call(f, k, sigma, t);
        let put_price = black_put(f, k, sigma, t);

        let vol_from_call =
            invert_black(call_price, f, k, t, true).expect("ITM call should succeed");
        let vol_from_put = invert_black(put_price, f, k, t, false).expect("OTM put should succeed");

        assert!(
            (vol_from_call - vol_from_put).abs() < VOL_TOL,
            "ITM put-call: vol_call={vol_from_call:.15e} != vol_put={vol_from_put:.15e}"
        );
    }

    #[test]
    fn black_known_atm_100() {
        // F = K = 100, σ = 20%, T = 1 → well-known ATM price
        let f = 100.0;
        let k = 100.0;
        let t = 1.0;
        let price = black_call(f, k, 0.20, t);
        let implied = invert_black(price, f, k, t, true).expect("known ATM should succeed");
        assert!(
            (implied - 0.20).abs() < 1e-13,
            "Known ATM: expected 0.20, got {implied}"
        );
    }

    #[test]
    fn black_known_otm_100() {
        let f = 100.0;
        let k = 110.0;
        let sigma = 0.25;
        let t = 0.5;
        let price = black_call(f, k, sigma, t);
        let implied = invert_black(price, f, k, t, true).expect("known OTM should succeed");
        assert!(
            (implied - sigma).abs() < 1e-13,
            "Known OTM: expected {sigma}, got {implied}"
        );
    }

    #[test]
    fn black_near_cap_iv_is_invariant_under_exact_rescaling() {
        // Q/scale = erf(sigma / sqrt(8)). The same target gap 2^-53
        // must survive even when ln(price) rounds to ln(scale).
        for level in [1.0, 2.0_f64.powi(100), 2.0_f64.powi(500)] {
            let vol = invert_black(level.next_down(), level, level, 1.0, true).unwrap();
            assert!(
                (vol - 16.584_722_151_627_19).abs() < 1e-10,
                "{level}: {vol}"
            );
        }
    }

    #[test]
    fn black_intrinsic_only() {
        let f = 0.05;
        let k = 0.04;
        let t = 1.0;
        let intrinsic = f - k;
        let vol = invert_black(intrinsic, f, k, t, true).expect("intrinsic should succeed");
        assert_eq!(vol, 0.0, "Intrinsic price should give vol = 0");
    }

    #[test]
    fn black_zero_price_otm() {
        let f = 0.05;
        let k = 0.06;
        let t = 1.0;
        let vol = invert_black(0.0, f, k, t, true).expect("zero OTM should succeed");
        assert_eq!(vol, 0.0);
    }

    #[test]
    fn black_err_negative_price() {
        assert!(invert_black(-0.001, 0.05, 0.05, 1.0, true).is_err());
    }

    #[test]
    fn black_err_nan_price() {
        assert!(invert_black(f64::NAN, 0.05, 0.05, 1.0, true).is_err());
    }

    #[test]
    fn black_err_non_positive_forward() {
        assert!(invert_black(0.001, 0.0, 0.05, 1.0, true).is_err());
        assert!(invert_black(0.001, -0.01, 0.05, 1.0, true).is_err());
    }

    #[test]
    fn black_err_non_positive_strike() {
        assert!(invert_black(0.001, 0.05, 0.0, 1.0, true).is_err());
    }

    #[test]
    fn black_err_non_positive_time() {
        assert!(invert_black(0.001, 0.05, 0.05, 0.0, true).is_err());
        assert!(invert_black(0.001, 0.05, 0.05, -1.0, true).is_err());
    }

    #[test]
    fn black_err_arbitrage_below_intrinsic() {
        let f = 0.05;
        let k = 0.04;
        let intrinsic = f - k;
        assert!(invert_black(intrinsic - 0.001, f, k, 1.0, true).is_err());
    }

    #[test]
    fn black_err_price_at_upper_bound() {
        // Call price = forward → vol = ∞ (not representable)
        assert!(invert_black(0.05, 0.05, 0.05, 1.0, true).is_err());
        // Put price = strike → vol = ∞
        assert!(invert_black(0.05, 0.05, 0.05, 1.0, false).is_err());
    }

    #[test]
    fn black_err_infinite_inputs() {
        assert!(invert_black(0.001, f64::INFINITY, 0.05, 1.0, true).is_err());
        assert!(invert_black(0.001, 0.05, f64::INFINITY, 1.0, true).is_err());
        assert!(invert_black(0.001, 0.05, 0.05, f64::INFINITY, true).is_err());
    }

    #[test]
    fn bach_rt_atm_various_expiries() {
        let f = 0.03;
        let k = 0.03;
        let sigma = 0.005;
        for &t in &[0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
            assert_rt_bach(f, k, sigma, t, true);
            assert_rt_bach(f, k, sigma, t, false);
        }
    }

    #[test]
    fn bach_rt_various_vols() {
        let f = 0.03;
        let k = 0.03;
        let t = 1.0;
        for &sigma in &[0.001, 0.002, 0.005, 0.010, 0.020] {
            assert_rt_bach(f, k, sigma, t, true);
            assert_rt_bach(f, k, sigma, t, false);
        }
    }

    #[test]
    fn bach_rt_otm() {
        let f = 0.03;
        let sigma = 0.005;
        let t = 1.0;
        for &k in &[0.035, 0.04, 0.05] {
            assert_rt_bach(f, k, sigma, t, true);
        }
        for &k in &[0.025, 0.02, 0.01] {
            assert_rt_bach(f, k, sigma, t, false);
        }
    }

    #[test]
    fn bach_rt_itm() {
        let f = 0.03;
        let sigma = 0.005;
        let t = 1.0;
        for &k in &[0.025, 0.02] {
            assert_rt_bach(f, k, sigma, t, true);
        }
        for &k in &[0.035, 0.04] {
            assert_rt_bach(f, k, sigma, t, false);
        }
    }

    #[test]
    fn bach_rt_price_quoted_underlying() {
        // Normal vol in price units: F = K = 100 with σ_n = 20 (20% of spot).
        // The pre-fix absolute ceiling VOL_CEIL_BACH = 10.0 made this fail.
        assert_rt_bach(100.0, 100.0, 20.0, 1.0, true);
        assert_rt_bach(100.0, 100.0, 20.0, 1.0, false);
        // OTM/ITM variants at price scale
        assert_rt_bach(100.0, 110.0, 15.0, 0.5, true);
        assert_rt_bach(100.0, 90.0, 15.0, 0.5, false);
    }

    #[test]
    fn bach_rt_negative_rates() {
        // Bachelier is designed for negative rate environments
        let f = -0.005; // −50bp
        let k = 0.0;
        let sigma = 0.006; // 60bp normal vol
        let t = 1.0;
        // Call is OTM (F < K)
        assert_rt_bach(f, k, sigma, t, true);
        // Put is ITM → converted to OTM call internally
        assert_rt_bach(f, k, sigma, t, false);
    }

    #[test]
    fn bach_rt_deep_negative_rates() {
        let f = -0.02;
        let k = -0.01;
        let sigma = 0.008;
        let t = 2.0;
        assert_rt_bach(f, k, sigma, t, true);
        assert_rt_bach(f, k, sigma, t, false);
    }

    #[test]
    fn bach_put_call_parity() {
        let f = 0.03;
        let k = 0.04;
        let sigma = 0.005;
        let t = 1.0;

        let call_price = bachelier_call(f, k, sigma, t);
        let put_price = bachelier_put(f, k, sigma, t);

        let vol_call = invert_normal(call_price, f, k, t, true).expect("call should succeed");
        let vol_put = invert_normal(put_price, f, k, t, false).expect("put should succeed");

        assert!(
            (vol_call - vol_put).abs() < VOL_TOL,
            "Bachelier parity: vol_call={vol_call:.15e} != vol_put={vol_put:.15e}"
        );
    }

    #[test]
    fn bach_intrinsic_only() {
        let f = 0.03;
        let k = 0.02;
        let intrinsic = f - k;
        let vol = invert_normal(intrinsic, f, k, 1.0, true).expect("intrinsic should succeed");
        assert_eq!(vol, 0.0);
    }

    #[test]
    fn bach_zero_price_otm() {
        let vol = invert_normal(0.0, 0.03, 0.04, 1.0, true).expect("zero OTM should succeed");
        assert_eq!(vol, 0.0);
    }

    #[test]
    fn bach_err_negative_price() {
        assert!(invert_normal(-0.001, 0.03, 0.03, 1.0, true).is_err());
    }

    #[test]
    fn bach_err_non_positive_time() {
        assert!(invert_normal(0.001, 0.03, 0.03, 0.0, true).is_err());
        assert!(invert_normal(0.001, 0.03, 0.03, -1.0, true).is_err());
    }

    #[test]
    fn bach_err_nan_inputs() {
        assert!(invert_normal(f64::NAN, 0.03, 0.03, 1.0, true).is_err());
        assert!(invert_normal(0.001, f64::NAN, 0.03, 1.0, true).is_err());
        assert!(invert_normal(0.001, 0.03, f64::NAN, 1.0, true).is_err());
        assert!(invert_normal(0.001, 0.03, 0.03, f64::NAN, true).is_err());
    }

    #[test]
    fn bach_err_infinite_inputs() {
        assert!(invert_normal(0.001, f64::INFINITY, 0.03, 1.0, true).is_err());
        assert!(invert_normal(0.001, 0.03, f64::INFINITY, 1.0, true).is_err());
    }

    #[test]
    fn bach_err_arbitrage_below_intrinsic() {
        let f = 0.03;
        let k = 0.02;
        let intrinsic = f - k;
        assert!(invert_normal(intrinsic - 0.001, f, k, 1.0, true).is_err());
    }

    #[test]
    fn black_vs_bachelier_atm_approx() {
        // For ATM options: σ_normal ≈ σ_lognormal × F (first-order)
        let f = 0.05;
        let k = 0.05;
        let sigma_ln = 0.20;
        let t = 1.0;

        let price = black_call(f, k, sigma_ln, t);
        let sigma_n = invert_normal(price, f, k, t, true).expect("bachelier should succeed");

        // First-order ATM relationship: σ_n ≈ σ_ln × F
        let expected_sigma_n = sigma_ln * f;
        let rel_err = (sigma_n - expected_sigma_n).abs() / expected_sigma_n;
        assert!(
            rel_err < 0.05,
            "ATM normal ≈ lognormal × F: got σ_n={sigma_n:.6}, expected ≈{expected_sigma_n:.6}, \
             rel_err={rel_err:.4}"
        );
    }
}
