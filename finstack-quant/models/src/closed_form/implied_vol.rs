//! Bounded annual volatility inversion in original premium units.

use super::bachelier::{normal_log_distance, normal_log_time_value};
use super::black::{
    black_log_time_value, deterministic_log_moneyness, discounted_leg, shifted_log_moneyness,
};
use super::calculation::{OptionModel, price_at};
use super::forward::{validate_bachelier, validate_black_shifted, validate_black76};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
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
    ///   Brent stops on this coordinate width, then the premium replay checks
    ///   `|price(sigma) - target| <= price_abs_tol + price_rel_tol × target`.
    ///   The replay error is roughly `vega × volatility error`, so `vol_tol`
    ///   must be small enough that `vega × vol_tol` fits inside the premium
    ///   tolerance; otherwise the replay rejects a converged search.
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
                    let q = norm_pdf(z)? - z * norm_cdf(-z)?;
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
                let gap = leg_ratio * norm_cdf(z - 0.5 * sd)? + norm_cdf(-z - 0.5 * sd)?;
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
                let q = leg_ratio * norm_cdf(0.5 * sd - z)? - norm_cdf(-0.5 * sd - z)?;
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
        } => {
            let _ = price_at(model, 0.0)?;
            let a = discounted_leg(spot, div_yield, expiry, (-div_yield * expiry).exp());
            let b = discounted_leg(strike, rate, expiry, (-rate * expiry).exp());
            let m = deterministic_log_moneyness(spot, strike, rate, div_yield, expiry)
                .ok_or_else(|| Error::Internal("unresolved spot inversion coordinates".into()))?;
            let scale = a.max(b);
            let (cap, level, yield_rate) = if is_call {
                (a, spot, div_yield)
            } else {
                (b, strike, rate)
            };
            // The represented quote can equal a rounded discounted cap even
            // when the original mathematical cap is strictly higher. Resolve
            // a close comparison in the original price/rate coordinates.
            let cap_gap = if price > 0.0
                && yield_rate != 0.0
                && (cap - price).abs() <= 4.0 * f64::EPSILON * cap
            {
                let log_ratio = deterministic_log_moneyness(level, price, 0.0, yield_rate, expiry)
                    .ok_or_else(|| {
                        Error::Internal("unresolved discounted cap comparison".into())
                    })?;
                if log_ratio < 0.0 {
                    return Err(Error::Validation(
                        "premium exceeds discounted Black cap".into(),
                    ));
                }
                let gap = price * log_ratio.exp_m1();
                if gap <= 0.0 {
                    return Err(Error::Internal(
                        "unresolved positive discounted cap gap".into(),
                    ));
                }
                gap
            } else {
                cap - price
            };
            if cap_gap <= 0.0 {
                return Err(Error::Validation(
                    "premium must be below the discounted Black cap".into(),
                ));
            }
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
                if (price - intrinsic).abs() <= scale * (4.0 * f64::EPSILON) {
                    return Err(Error::Internal(
                        "cannot resolve discounted intrinsic boundary at the supplied precision"
                            .into(),
                    ));
                }
                (intrinsic, 0.0)
            } else {
                (0.0, 0.0)
            };
            (Law::black(m.abs(), scale, cap_gap), expiry, lower, None)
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
/// Every candidate must reprice both the supplied option and its OTM time value
/// within `price_abs_tol + price_rel_tol × premium`; a `vol_tol` coarser than
/// that premium tolerance divided by vega fails this replay (see
/// [`IvControls::new`]).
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
                // Normalization can round a small positive endpoint residual
                // through zero. Check the sign in the OTM leg's original
                // units. The rounded ITM premium can hide a bracket miss.
                if sigma.to_bits() == controls.max_vol.to_bits() && residual < 0.0 {
                    let mut leg = *model;
                    if otm < price {
                        let (OptionModel::BlackScholes { is_call, .. }
                        | OptionModel::Black76 { is_call, .. }
                        | OptionModel::ShiftedBlack { is_call, .. }
                        | OptionModel::Bachelier { is_call, .. }) = &mut leg;
                        *is_call = !*is_call;
                    }
                    let premium = price_at(&leg, sigma)?;
                    if premium >= otm {
                        // Same (q-p)/(q+p) objective. Subtract before scaling
                        // to retain adjacent premiums and avoid q+p overflow.
                        return Ok(((premium - otm) / premium) / (1.0 + otm / premium));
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
#[path = "tests/implied_vol.rs"]
mod tests;
