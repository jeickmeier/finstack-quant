//! Exact short-time CEV distance with the Hagan midpoint time correction.
//! Use portable elementary operations throughout the quote, including the
//! skew transform. Saved residuals must replay across native and WASM.

use super::parameters::SabrParameters;
use crate::volatility::VolatilityConvention;
use finstack_quant_core::math::elementary::{exp, expm1, hypot, log, log1p, pow};
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::{Error, Result};

impl SabrParameters {
    pub(super) fn check_convention(&self, convention: VolatilityConvention) -> Result<()> {
        match (convention, self.shift()) {
            (VolatilityConvention::Normal, _) | (VolatilityConvention::Lognormal, None) => Ok(()),
            (VolatilityConvention::ShiftedLognormal { shift }, Some(stored))
                if crate::volatility::same_number(shift, stored) =>
            {
                Ok(())
            }
            _ => Err(Error::Validation(
                "SABR quote convention disagrees with the model displacement".into(),
            )),
        }
    }

    /// Evaluate the SABR asymptotic quote with exact CEV distance and a Hagan midpoint time correction.
    ///
    /// # Arguments
    ///
    /// * `forward` - Finite forward, in the same price or decimal-rate units as the strike.
    /// * `strike` - Finite option strike before application of the model displacement.
    /// * `time_to_expiry` - Finite positive option expiry, in model years.
    /// * `convention` - Normal in underlying units or Black in relative decimal units per
    ///   square root of a model year; the Black type must match displacement presence.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid parameters, levels, expiry, or quote type.
    /// Returns a computation error if the time correction cannot be resolved as positive
    /// or the result is outside the strictly positive finite binary64 range.
    pub fn implied_vol(
        &self,
        forward: f64,
        strike: f64,
        time_to_expiry: f64,
        convention: VolatilityConvention,
    ) -> Result<f64> {
        PreparedSabrStrike::new(self, forward, strike, time_to_expiry, convention)?
            .factors(self.alpha(), self.nu(), self.rho())?
            .quote()
    }

    /// Validate unshifted inputs and the SABR backbone domain.
    ///
    /// # Arguments
    ///
    /// * `forward` - Finite unshifted forward rate or price to be expanded.
    /// * `strike` - Finite unshifted strike in the same units as `forward`.
    /// * `time_to_expiry` - Expiry in model years; must be strictly positive.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid parameters, levels, or expiry.
    /// Black evaluation additionally requires positive effective levels at beta zero.
    pub fn validate_inputs(&self, forward: f64, strike: f64, time_to_expiry: f64) -> Result<()> {
        self.checked_levels(forward, strike, time_to_expiry, true)?;
        Ok(())
    }

    pub(super) fn checked_levels(
        &self,
        forward: f64,
        strike: f64,
        time: f64,
        normal: bool,
    ) -> Result<Option<(f64, f64)>> {
        if !forward.is_finite() || !strike.is_finite() {
            return Err(Error::Validation(format!(
                "SABR forward and strike must be finite, got: forward={forward}, strike={strike}"
            )));
        }
        if !time.is_finite() || time <= 0.0 {
            return Err(Error::Validation(format!(
                "SABR time_to_expiry must be positive, got: {time:.6}"
            )));
        }
        if normal && self.beta() == 0.0 {
            return Ok(None);
        }
        let shift = self.shift().unwrap_or(0.0);
        Ok(Some((
            positive_level(forward, shift, "forward")?,
            positive_level(strike, shift, "strike")?,
        )))
    }
}

fn scaled(value: f64) -> Scale {
    Scale::new(value)
}

fn positive_level(level: f64, shift: f64, name: &str) -> Result<f64> {
    let sum = level + shift;
    let virtual_shift = sum - level;
    // At MAX the rounded sum alone cannot distinguish an exact boundary from overflow.
    let above_max = sum.to_bits() == f64::MAX.to_bits()
        && (level - (sum - virtual_shift)) + (shift - virtual_shift) > 0.0;
    if !sum.is_finite() || sum <= 0.0 || above_max {
        return Err(Error::Validation(format!(
            "SABR backbone domain: effective {name} must be positive and at most f64::MAX: {name}={level}, shift={shift}"
        )));
    }
    Ok(sum)
}

fn scaled_ln(value: Scale) -> f64 {
    f64::from(value.exponent()).mul_add(std::f64::consts::LN_2, log(value.significand()))
}

#[cfg(test)]
#[path = "../tests/sabr_expansion.rs"]
mod tests;

// The ratio may be below the smallest subnormal or above f64::MAX; the
// resulting log, if large, is bounded by the binary64 input exponents.
pub(super) fn scaled_ln_1p(value: Scale) -> Result<Scale> {
    if value.exponent() < -54 {
        Ok(value)
    } else if value.exponent() > 1024 {
        Ok(scaled(scaled_ln(value)))
    } else {
        Ok(scaled(log1p(value.to_f64()?)))
    }
}

// Split the exponential across a significand and a binary exponent. The
// difference between the smallest and largest possible input levels has
// absolute log below 1500, including subnormals.
pub(super) fn scaled_exp(value: f64) -> Result<Scale> {
    if !value.is_finite() || value.abs() > 1600. {
        return Err(Error::Internal(
            "SABR exponential outside restorable range".into(),
        ));
    }
    let e = (value * std::f64::consts::LOG2_E).round();
    let fraction = exp((-e).mul_add(std::f64::consts::LN_2, value));
    Ok(Scale::normalize(fraction, e as i32))
}

fn power(base: Scale, exponent: f64) -> Scale {
    let base_exp = f64::from(base.exponent());
    let whole = (base_exp * exponent).floor();
    let fraction = base_exp.mul_add(exponent, -whole);
    Scale::normalize(
        pow(base.significand(), exponent) * libm::exp2(fraction),
        whole as i32,
    )
}

fn inverse_cev_power(level: Scale, beta: f64) -> Scale {
    if beta < 0.5 {
        // Keep the supplied beta when 1 - beta rounds to one.
        power(level, beta).div_scaled(level)
    } else {
        power(level, beta - 1.0)
    }
}

fn exponential_difference(u: f64) -> f64 {
    if u == 0.0 { 1.0 } else { -expm1(-u) / u }
}

#[derive(Clone, Debug)]
pub(super) struct PreparedSabrStrike {
    beta: f64,
    shift: Option<f64>,
    distance: Scale,
    leading_per_alpha: Scale,
    time_alpha_per_alpha: Scale,
    sqrt_time: Scale,
    alpha_coefficient: Scale,
}

impl PreparedSabrStrike {
    pub(super) fn new(
        parameters: &SabrParameters,
        forward: f64,
        strike: f64,
        time: f64,
        convention: VolatilityConvention,
    ) -> Result<Self> {
        parameters.check_convention(convention)?;
        let normal = convention == VolatilityConvention::Normal;
        let levels = parameters.checked_levels(forward, strike, time, normal)?;
        let beta = parameters.beta();
        let sqrt_time = scaled(time.sqrt());
        let delta = scaled(forward).add_scaled(scaled(-strike));
        let (distance, leading_per_alpha, time_alpha_per_alpha, alpha_coefficient) =
            if let Some((x, y)) = levels {
                let d = 1.0 - beta;
                let maximum = scaled(x.max(y));
                let minimum = scaled(x.min(y));
                let ell = scaled_ln_1p(delta.abs().div_scaled(minimum))?;
                let ell_value = ell.to_f64()?;
                let d_ell = (-beta).mul_add(ell_value, ell_value);
                let e_d = scaled(exponential_difference(d_ell));
                let signed_log = if delta.significand() < 0.0 {
                    ell.neg_scaled()
                } else {
                    ell
                };
                let inverse_max = inverse_cev_power(maximum, beta);
                let distance = match beta {
                    0.0 => delta,
                    1.0 => signed_log,
                    _ => signed_log.mul_scaled(e_d).div_scaled(inverse_max),
                };
                let leading = if normal {
                    power(maximum, beta)
                        .mul_scaled(scaled(exponential_difference(ell_value)))
                        .div_scaled(e_d)
                } else {
                    inverse_max.div_scaled(e_d)
                };
                let midpoint = maximum.mul_scaled(minimum).sqrt()?;
                let time_alpha = inverse_cev_power(midpoint, beta).mul_scaled(sqrt_time);
                let coefficient = if normal {
                    scaled(-beta).mul_scaled(scaled(2.0 - beta))
                } else {
                    scaled(d).mul_scaled(scaled(d))
                };
                (distance, leading, time_alpha, coefficient)
            } else {
                (delta, scaled(1.0), scaled(0.0), scaled(0.0))
            };
        Ok(Self {
            beta,
            shift: parameters.shift(),
            distance,
            leading_per_alpha,
            time_alpha_per_alpha,
            sqrt_time,
            alpha_coefficient,
        })
    }

    fn check_parameters(&self, parameters: &SabrParameters) -> Result<()> {
        if (self.beta - parameters.beta()).abs() > 0.0 || self.shift != parameters.shift() {
            return Err(Error::Validation(
                "SABR prepared strike requires its original beta and displacement".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn evaluate(&self, parameters: &SabrParameters) -> Result<f64> {
        self.check_parameters(parameters)?;
        self.factors(parameters.alpha(), parameters.nu(), parameters.rho())?
            .quote()
    }

    pub(super) fn leading_alpha(&self, sigma: f64) -> Result<f64> {
        scaled(sigma)
            .div_scaled(self.leading_per_alpha)
            .checked_value()
    }

    // Test the derivative of the ATM cubic after multiplying by 24.
    // Endpoints suffice for a concave quadratic. For positive curvature the
    // internal vertex is the only other possible minimum.
    pub(super) fn check_pin_branch(&self, lo: f64, hi: f64, nu: f64, rho: f64) -> Result<()> {
        let n = self.sqrt_time.mul_scaled(scaled(nu));
        let cross = scaled(6.)
            .mul_scaled(scaled(self.beta))
            .mul_scaled(scaled(rho))
            .mul_scaled(n);
        let curve = scaled(3.).mul_scaled(self.alpha_coefficient);
        let constant = scaled((-3.0_f64).mul_add(
            rho.mul_add(rho, -rho * rho),
            (-3.0_f64).mul_add(rho * rho, 2.),
        ))
        .mul_scaled(n)
        .mul_scaled(n);
        let check = |u: Scale| {
            let terms = [
                scaled(24.),
                constant,
                scaled(2.).mul_scaled(cross).mul_scaled(u),
                curve.mul_scaled(u).mul_scaled(u),
            ];
            let d = scaled_float_sum(terms)?;
            let largest = terms.iter().map(|x| x.exponent()).max().unwrap_or(0);
            if d.significand() <= 0. || d.exponent() < largest - 48 {
                return Err(Error::Validation(
                    "SABR pin requires a resolved strictly increasing ATM branch".into(),
                ));
            }
            Ok(())
        };
        let left = self.time_alpha_per_alpha.mul_scaled(scaled(lo));
        let right = self.time_alpha_per_alpha.mul_scaled(scaled(hi));
        check(left)?;
        check(right)?;
        if curve.significand() > 0. {
            let vertex = cross.neg_scaled().div_scaled(curve);
            if vertex.add_scaled(left.neg_scaled()).significand() > 0.
                && right.add_scaled(vertex.neg_scaled()).significand() > 0.
            {
                check(vertex)?
            }
        }
        Ok(())
    }
    fn factors(&self, alpha: f64, nu: f64, rho: f64) -> Result<QuoteFactors> {
        let alpha = scaled(alpha);
        let nu = scaled(nu);
        let z = self.distance.mul_scaled(nu).div_scaled(alpha);
        let skew = Skew::new(z, rho)?;
        let a = self.time_alpha_per_alpha.mul_scaled(alpha);
        let n = self.sqrt_time.mul_scaled(nu);
        let beta6 = scaled(6.0).mul_scaled(scaled(self.beta));
        let cross = beta6.mul_scaled(scaled(rho));
        // Resolve 2 − 3ρ² without first losing the low bits of ρ².
        let rho_squared = rho * rho;
        let nu_coefficient = scaled((-3.0_f64).mul_add(
            rho.mul_add(rho, -rho_squared),
            (-3.0_f64).mul_add(rho_squared, 2.0),
        ));
        let products = [
            (a, a, self.alpha_coefficient),
            (a, n, cross),
            (n, n, nu_coefficient),
        ];
        let mut max_exponent = scaled(24.0).exponent();
        let mut has_negative = false;
        let terms =
            std::iter::once(scaled(24.0)).chain(products.into_iter().flat_map(|(a, b, c)| {
                if a.is_zero() || b.is_zero() || c.is_zero() {
                    return [scaled(0.0); 4];
                }
                let [rounded, error] = a.mul_exact(b);
                let [hi, lo] = c.mul_exact(rounded);
                let [error_hi, error_lo] = c.mul_exact(error);
                max_exponent = max_exponent.max(hi.exponent());
                has_negative |= hi.significand() < 0.0;
                [hi, lo, error_hi, error_lo]
            }));
        let numerator = scaled_float_sum(terms)?;
        // Compensating products cannot recover the rounding of sqrt(T), powers,
        // or coefficients. Refuse residuals inside that cancellation band.
        if numerator.significand() <= 0.0
            || (has_negative && numerator.at_exponent(max_exponent) <= 8.0 * f64::EPSILON)
        {
            return Err(Error::Internal(
                "SABR time correction is nonpositive or unresolved".into(),
            ));
        }
        Ok(QuoteFactors {
            leading: alpha.mul_scaled(self.leading_per_alpha),
            skew,
            correction: numerator.div_scaled(scaled(24.0)),
            a,
            n,
            beta6,
            cross,
            nu_coefficient,
        })
    }

    // Physical partials in alpha, nu, rho order; the quote geometry is fixed.
    pub(super) fn gradient(&self, parameters: &SabrParameters) -> Result<[f64; 3]> {
        self.check_parameters(parameters)?;
        let q = self.factors(parameters.alpha(), parameters.nu(), parameters.rho())?;
        q.quote()?;
        let skew = q.skew;
        let leading_times_skew = q.leading.mul_scaled(skew.ratio);
        let correction_alpha = scaled_float_sum([
            scaled(2.0)
                .mul_scaled(self.alpha_coefficient)
                .mul_scaled(q.a),
            q.cross.mul_scaled(q.n),
        ])?
        .mul_scaled(self.time_alpha_per_alpha);
        let correction_nu = scaled_float_sum([
            q.cross.mul_scaled(q.a),
            scaled(2.0).mul_scaled(q.nu_coefficient).mul_scaled(q.n),
        ])?
        .mul_scaled(self.sqrt_time);
        let correction_rho = scaled_float_sum([
            q.beta6.mul_scaled(q.a).mul_scaled(q.n),
            scaled(-6.0)
                .mul_scaled(scaled(parameters.rho()))
                .mul_scaled(q.n)
                .mul_scaled(q.n),
        ])?;
        let base_partials = [
            // R - z R_z = R²/S, also when wingtips make the two terms nearly equal.
            self.leading_per_alpha
                .mul_scaled(skew.ratio.mul_scaled(skew.ratio).mul_scaled(skew.chi_z())),
            self.leading_per_alpha
                .mul_scaled(self.distance)
                .mul_scaled(skew.ratio_z(parameters.rho())?),
            q.leading.mul_scaled(skew.ratio_rho()),
        ];
        let corrections = [correction_alpha, correction_nu, correction_rho];
        let mut output = [0.0; 3];
        for ((out, base), derivative) in output.iter_mut().zip(base_partials).zip(corrections) {
            *out = scaled_float_sum([
                base.mul_scaled(q.correction),
                leading_times_skew
                    .mul_scaled(derivative)
                    .div_scaled(scaled(24.0)),
            ])?
            .checked_value()?;
        }
        Ok(output)
    }
}

struct QuoteFactors {
    leading: Scale,
    correction: Scale,
    skew: Skew,
    a: Scale,
    n: Scale,
    beta6: Scale,
    cross: Scale,
    nu_coefficient: Scale,
}

impl QuoteFactors {
    fn quote(&self) -> Result<f64> {
        self.leading
            .mul_scaled(self.skew.ratio)
            .mul_scaled(self.correction)
            .checked_value()
            .map_err(|error| {
                Error::Internal(format!("SABR quote is outside binary64 range: {error}"))
            })
    }
}

#[derive(Clone, Copy)]
struct Skew {
    z: Scale,
    root: Scale,
    width: Scale,
    u: Scale,
    chi: Scale,
    ratio: Scale,
}

impl Skew {
    fn new(z: Scale, rho: f64) -> Result<Self> {
        let s2 = (1.0 - rho) * (1.0 + rho);
        let transverse = scaled(s2.sqrt());
        let centered = z.add_scaled(scaled(-rho));
        let exponent = centered.exponent().max(transverse.exponent());
        let root = Scale::normalize(
            hypot(
                centered.at_exponent(exponent),
                transverse.at_exponent(exponent),
            ),
            exponent,
        );
        let b = if let Ok(z) = z.to_f64() {
            scaled((-rho).mul_add(z, 1.0))
        } else {
            scaled(1.0).add_scaled(scaled(-rho).mul_scaled(z))
        };
        let width = if b.significand() < 0.0 {
            scaled(s2)
                .mul_scaled(z)
                .mul_scaled(z)
                .div_scaled(root.add_scaled(b.neg_scaled()))
        } else {
            root.add_scaled(b)
        };
        let twice_h = scaled(2.0).mul_scaled(width).sqrt()?;
        let u = z.div_scaled(twice_h);
        let (chi, ratio) = if z.is_zero() {
            (scaled(0.0), scaled(1.0))
        } else if u.exponent() < -26 {
            // The relative correction to asinhc is below binary64 precision.
            let h = twice_h.mul_scaled(scaled(0.5));
            (u.mul_scaled(scaled(2.0)), h)
        } else {
            let chi = if u.exponent() > 500 {
                // asinh(u) - sign(u) * ln(2|u|) is below binary64 precision.
                2.0 * (scaled_ln(u.abs()) + std::f64::consts::LN_2).copysign(u.significand())
            } else {
                2.0 * libm::asinh(u.to_f64()?)
            };
            let chi = scaled(chi);
            (chi, z.div_scaled(chi))
        };
        Ok(Self {
            z,
            root,
            width,
            u,
            chi,
            ratio,
        })
    }

    fn ratio_z(self, rho: f64) -> Result<Scale> {
        if self.z.is_zero() {
            return Ok(scaled(-0.5).mul_scaled(scaled(rho)));
        }
        if self.z.exponent() < -6 {
            // Differentiate h/asinhc(u) in the small argument region to avoid
            // subtracting almost equal terms in (1 - R/S)/chi.
            let root = self.root.to_f64()?;
            let h = (0.5 * self.width.to_f64()?).sqrt();
            let u = self.u.to_f64()?;
            let u2 = u * u;
            let c = h / self.ratio.to_f64()?;
            let asinhc_derivative = self.u.mul_scaled(scaled(
                -1.0 / 3.0 + u2 * (3.0 / 10.0 + u2 * (-15.0 / 56.0 + u2 * (35.0 / 144.0))),
            ));
            let dh = self
                .z
                .add_scaled(scaled(-rho).mul_scaled(scaled(1.0 + root)))
                .div_scaled(scaled(4.0 * h * root));
            let du = (0.5 - u * dh.to_f64()?) / h;
            return Ok(dh
                .add_scaled(asinhc_derivative.mul_scaled(scaled(-h * du / c)))
                .div_scaled(scaled(c)));
        }
        Ok(scaled(1.0)
            .add_scaled(self.ratio.mul_scaled(self.chi_z()).neg_scaled())
            .div_scaled(self.chi))
    }

    fn chi_z(self) -> Scale {
        scaled(1.0).div_scaled(self.root)
    }

    fn chi_rho(self) -> Scale {
        self.z
            .mul_scaled(self.z)
            .div_scaled(self.root.mul_scaled(self.width))
    }

    fn ratio_rho(self) -> Scale {
        if self.z.is_zero() {
            return scaled(0.0);
        }
        self.ratio
            .mul_scaled(self.chi_rho())
            .div_scaled(self.chi)
            .neg_scaled()
    }
}

#[cfg(test)]
pub(super) fn skew_values(z: f64, rho: f64) -> Result<(f64, f64)> {
    SabrParameters::new(1.0, 0.0, 1.0, rho, None)?;
    let skew = Skew::new(scaled(z), rho)?;
    Ok((skew.chi.to_f64()?, skew.ratio.to_f64()?))
}
