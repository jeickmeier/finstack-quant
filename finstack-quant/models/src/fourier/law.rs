//! Forward-normalized log laws in cash (put) and reflected share (call) coordinates.

use super::{invalid_input, numerical};
use finstack_quant_core::{Result, math::scaled::ScaledFloat as Scale};
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

fn exact(value: f64) -> Result<BigRational> {
    BigRational::from_float(value).ok_or_else(|| numerical("non-finite variance-gamma input"))
}

fn checked_float(value: &BigRational) -> Result<f64> {
    value
        .to_f64()
        .filter(|x| x.is_finite() && (*x != 0.0 || value.is_zero()))
        .ok_or_else(|| numerical("variance-gamma expression outside binary64 range"))
}

// -log(1-y)-y. For y near one use the original exact distance,
// even when y itself rounds to one.
fn weighted_log_remainder(weight: f64, y: &BigRational) -> Result<f64> {
    let z = checked_float(y)?;
    Ok(if z.abs() < 1e-3 {
        (weight * z)
            * z
            * (0.5 + z * (1.0 / 3.0 + z * (0.25 + z * (0.2 + z * (1.0 / 6.0 + z / 7.0)))))
    } else if z > 0.5 {
        weight * (-checked_float(&(BigRational::one() - y))?.ln() - z)
    } else {
        weight * (-(-z).ln_1p() - z)
    })
}

pub(super) enum Law {
    Gaussian {
        variance: f64,
    },
    Merton {
        variance: f64,
        intensity: f64,
        mean: f64,
        jump_var: f64,
    },
    VarianceGamma {
        shape: f64,
        a: f64,
        b: f64,
        center: f64,
        // Compute exact products once. Neither rounded A and B nor
        // rounded 1-p can decide strict moment membership.
        exact_a: BigRational,
        exact_b: BigRational,
    },
}

fn weighted_exp_remainder(weight: f64, x: f64) -> f64 {
    if x.abs() < 1e-4 {
        (weight * x) * x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x / 120.0)))
    } else if x > 700.0 {
        // Relative to exp(x), (1+x) is below binary64 resolution here.
        (weight.ln() + x).exp()
    } else {
        weight * (x.exp_m1() - x)
    }
}

// Bound the centered Poisson remainder without evaluating an exponential.
// For 0 < x <= 1, terms after x²/2 decrease at least geometrically
// with ratio x/3. For x > 1 use 0.69 < ln(2). Negative x uses the
// integral remainder with exp(t) <= 1 on [x,0].
fn poisson_remainder_bound(weight: f64, x: f64) -> f64 {
    if x < -2.0 {
        return -weight * x;
    }
    if x <= 1.0 {
        return ((weight * x) * x * 0.5) / (1.0 - x.max(0.0) / 3.0);
    }
    // No positive binary64 mass can scale 2^2100 back into range.
    let exponent = (x / 0.69).next_up().ceil().min(2100.0) as i32;
    libm::scalbn(weight, exponent)
}

// For y <= 0, -log(1-y)-y <= y²/2. On (0,1/2] bound the
// power series by y²/[2(1-y)]. Near the pole retain the exact distance
// and use -log(d) <= 0.7 k whenever 2^-k <= d.
fn gamma_remainder_bound(weight: f64, y: &BigRational) -> Result<f64> {
    let z = checked_float(y)?;
    if z <= 0.5 {
        return Ok((weight * z) * z * 0.5 / (1.0 - z.max(0.0)));
    }
    let distance = checked_float(&(BigRational::one() - y))?.next_down();
    if distance <= 0.0 {
        return Err(numerical("VG admitted moment distance unresolved"));
    }
    let (_, e) = libm::frexp(distance);
    Ok(weight * (0.7 * f64::from(1 - e) - z))
}

/// The COS exponent, moment bounds and cumulant center all use half
/// variance. A subnormal is usable only if it preserves the input scale.
pub(super) fn diffusion_variance(sigma: f64, t: f64) -> Result<f64> {
    let sd = sigma * t.sqrt();
    let variance = sd * sd;
    if sigma > 0.0
        && t > 0.0
        && variance < 2.0 * f64::MIN_POSITIVE
        && (sd == 0.0
            || variance.sqrt().to_bits() != sd.to_bits()
            || ((0.5 * variance) * 2.0).to_bits() != variance.to_bits())
    {
        return Err(numerical("COS diffusion variance is unresolved"));
    }
    Ok(variance)
}

impl Law {
    pub(super) fn merton(
        t: f64,
        sigma: f64,
        mu: f64,
        jump_sigma: f64,
        lambda: f64,
        call: bool,
    ) -> Result<Self> {
        if ![sigma, jump_sigma, lambda]
            .iter()
            .all(|x| x.is_finite() && *x >= 0.0)
            || !mu.is_finite()
        {
            return Err(invalid_input(
                "Merton requires nonnegative finite volatilities and lambda (jump intensity) and finite mean",
            ));
        }
        let variance = diffusion_variance(sigma, t)?;
        if lambda == 0.0 || (mu == 0.0 && jump_sigma == 0.0) || t == 0.0 {
            return Ok(Self::Gaussian { variance });
        }
        let jump_var = jump_sigma * jump_sigma;
        if jump_sigma > 0.0 && (jump_var == 0.0 || !jump_var.is_finite()) {
            return Err(numerical("Merton positive jump variance unrepresentable"));
        }
        let mean = if call { -(mu + jump_var) } else { mu };
        let intensity = if call {
            (lambda.ln() + t.ln() + (mu + 0.5 * jump_var)).exp()
        } else {
            lambda * t
        };
        if !intensity.is_finite() || intensity <= 0.0 || !mean.is_finite() {
            return Err(numerical("Merton tilted jump law is unrepresentable"));
        }
        Ok(Self::Merton {
            variance,
            intensity,
            mean,
            jump_var,
        })
    }

    pub(super) fn vg(t: f64, sigma: f64, theta: f64, nu: f64, call: bool) -> Result<Self> {
        if !sigma.is_finite() || sigma <= 0.0 || !nu.is_finite() || nu <= 0.0 || !theta.is_finite()
        {
            return Err(invalid_input(
                "VG requires finite positive sigma and nu and finite theta",
            ));
        }
        let clock = exact(nu)?;
        let vol = exact(sigma)?;
        let theta_clock = &clock * exact(theta)?;
        let half_var = &clock * &vol * &vol * exact(0.5)?;
        let d = BigRational::one() - &theta_clock - &half_var;
        if d <= BigRational::zero() {
            return Err(invalid_input("VG forward moment must exist"));
        }
        if t == 0.0 {
            return Ok(Self::Gaussian { variance: 0.0 });
        }
        let shape = checked_float(&(exact(t)? / &clock))?;
        let (exact_a, exact_b) = if call {
            (-(theta_clock + &half_var + &half_var) / &d, half_var / &d)
        } else {
            (theta_clock, half_var)
        };
        let a = checked_float(&exact_a)?;
        let b = checked_float(&exact_b)?;
        // In each selected law log(1-A-B) = ±log D(1).
        // Keep the compensator after the linear drift cancels.
        let shift = &exact_a + &exact_b;
        let center = if shift.abs() < exact(0.5)? {
            -shape * b - weighted_log_remainder(shape, &shift)?
        } else {
            shape * (a + checked_float(&(BigRational::one() - shift))?.ln())
        };
        Ok(Self::VarianceGamma {
            shape,
            a,
            b,
            center,
            exact_a,
            exact_b,
        })
    }

    /// Cumulants needed for centering and the initial COS window. Keep
    /// the clock or Poisson mass attached through the high powers, even
    /// if the bare second or fourth moment is outside binary64.
    pub(super) fn cumulants(&self) -> Result<(f64, f64, f64)> {
        Ok(match *self {
            Self::Gaussian { variance } => (-variance / 2.0, variance, 0.0),
            Self::Merton {
                variance,
                intensity,
                mean,
                jump_var,
            } => {
                let mass = Scale::new(intensity);
                let second = Scale::new(mean).mul_scaled(Scale::new(mean));
                let j = Scale::new(jump_var);
                let fourth = second
                    .mul_scaled(second)
                    .add_scaled(second.mul_scaled(j).mul_scaled(Scale::new(6.0)))
                    .add_scaled(j.mul_scaled(j).mul_scaled(Scale::new(3.0)));
                (
                    -0.5 * variance
                        - mass.mul_scaled(j).mul_scaled(Scale::new(0.5)).to_f64()?
                        - weighted_exp_remainder(intensity, mean + 0.5 * jump_var),
                    Scale::new(variance)
                        .add_scaled(mass.mul_scaled(second.add_scaled(j)))
                        .checked_value()?,
                    mass.mul_scaled(fourth).to_f64()?,
                )
            }
            Self::VarianceGamma {
                shape,
                a,
                b,
                center,
                ..
            } => {
                let clock = Scale::new(shape);
                let second = Scale::new(a).mul_scaled(Scale::new(a));
                let b = Scale::new(b);
                let fourth = second
                    .mul_scaled(second)
                    .mul_scaled(Scale::new(6.0))
                    .add_scaled(second.mul_scaled(b).mul_scaled(Scale::new(24.0)))
                    .add_scaled(b.mul_scaled(b).mul_scaled(Scale::new(12.0)));
                (
                    center,
                    clock
                        .mul_scaled(second.add_scaled(b.mul_scaled(Scale::new(2.0))))
                        .checked_value()?,
                    clock.mul_scaled(fourth).to_f64()?,
                )
            }
        })
    }

    pub(super) fn deterministic(&self) -> bool {
        matches!(self, Self::Gaussian { variance } if *variance == 0.0)
    }

    pub(super) fn constant_payoff(&self, kink: f64) -> bool {
        if let Self::Merton {
            variance: 0.0,
            intensity,
            mean,
            jump_var: 0.0,
        } = *self
        {
            let endpoint = if mean > 700.0 {
                -(intensity.ln() + mean).exp()
            } else {
                -intensity * mean.exp_m1()
            };
            return (mean > 0.0 && kink <= endpoint) || (mean < 0.0 && kink >= endpoint);
        }
        false
    }

    /// Upper estimates of both centered log moments. COS applies its
    /// outward arithmetic allowance before using either exponent.
    /// None means at least one side is outside the mathematical domain.
    /// A failed evaluation of an admitted moment is a hard error.
    pub(super) fn centered_moment_bounds(&self, p: f64) -> Result<Option<(f64, f64)>> {
        let pair = match *self {
            Self::Gaussian { variance } => {
                let k = 0.5 * variance * p * p;
                (k, k)
            }
            Self::Merton {
                variance,
                intensity,
                mean,
                jump_var,
            } => {
                let common = 0.5 * (variance + intensity * jump_var) * p * p;
                let quadratic = 0.5 * jump_var * p * p;
                (
                    common + poisson_remainder_bound(intensity, mean.mul_add(p, quadratic)),
                    common + poisson_remainder_bound(intensity, (-mean).mul_add(p, quadratic)),
                )
            }
            Self::VarianceGamma {
                shape,
                ref exact_a,
                ref exact_b,
                ..
            } => {
                let p = exact(p)?;
                let drift = exact_a * &p;
                let quadratic = exact_b * &p * &p;
                if drift.abs() + &quadratic >= BigRational::one() {
                    return Ok(None);
                }
                let b = checked_float(&quadratic)?;
                (
                    shape * b + gamma_remainder_bound(shape, &(&quadratic + &drift))?,
                    shape * b + gamma_remainder_bound(shape, &(quadratic - drift))?,
                )
            }
        };
        if !pair.0.is_finite() || !pair.1.is_finite() || pair.0 < 0.0 || pair.1 < 0.0 {
            return Err(numerical("COS centered log moment is unrepresentable"));
        }
        Ok(Some(pair))
    }

    /// Lower bound the negative log modulus on all omitted frequencies.
    /// For VG use (1+x) >= 2^j and ln(1+x) >= x/(1+x) for small x.
    pub(super) fn attenuation_lower(&self, u: f64) -> f64 {
        match *self {
            Self::Gaussian { variance } | Self::Merton { variance, .. } => 0.5 * variance * u * u,
            Self::VarianceGamma { shape, b, .. } => {
                let x = ((b.next_down() * u).next_down() * u).next_down();
                if x <= 0.0 {
                    return 0.0;
                }
                if x < 1.0 {
                    return shape * (x / (1.0 + x));
                }
                let base = (1.0 + x).next_down();
                let (_, e) = libm::frexp(base);
                let j = e - 1;
                // Residual base fraction uses the same log inequality.
                let mantissa = libm::scalbn(base, -j);
                shape * (0.693 * f64::from(j) + (mantissa - 1.0) / mantissa)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variance_gamma_preserves_original_forward_boundary_and_selected_probes() {
        // MODELS-ANALYTIC-11. The first D(1) is exactly 2^-54.
        assert!(Law::vg(1.0, 1.0, 0.5_f64.next_down(), 1.0, false).is_ok());
        for theta in [0.5, 0.5_f64.next_up()] {
            assert!(matches!(
                Law::vg(0.0, 1.0, theta, 1.0, true),
                Err(finstack_quant_core::Error::Validation(_))
            ));
        }
        for (call, limit, variance, fourth) in [
            (false, 2.0_f64, 0.3125, 0.3984375),
            (true, 3.0, 0.2222222222222222, 0.14814814814814814),
        ] {
            // Independent bilateral exponential factorization in record 11.
            let law = Law::vg(1.0, 0.5, -0.25, 1.0, call).unwrap();
            let (_, c2, c4) = law.cumulants().unwrap();
            assert!((c2 - variance).abs() < 1e-15);
            assert!((c4 - fourth).abs() < 1e-15);
            assert!(
                law.centered_moment_bounds(limit.next_down())
                    .unwrap()
                    .is_some()
            );
            assert!(law.centered_moment_bounds(limit).unwrap().is_none());
        }
    }

    #[test]
    fn weighted_jump_moments_survive_an_out_of_range_bare_power() {
        // The jump is -2^260 and the Poisson mass 2^-1020. The cash
        // second and fourth cumulants are exactly 2^-500 and 2^20.
        let law = Law::merton(
            1.,
            0.,
            -1.852_673_427_797_059_1e78,
            0.,
            8.900_295_434_028_806e-308,
            false,
        )
        .unwrap();
        let (_, second, fourth) = law.cumulants().unwrap();
        assert_eq!(second, 3.054_936_363_499_605e-151);
        assert_eq!(fourth, 1_048_576.);
        // With jump 2^-550 and mass 2^1000 the bare square rounds
        // to zero, while the weighted variance equals 2^-100.
        let law = Law::merton(
            1.,
            0.,
            2.713_328_551_617_526_2e-166,
            0.,
            1.071_508_607_186_267_3e301,
            false,
        )
        .unwrap();
        assert_eq!(law.cumulants().unwrap().1, 7.888_609_052_210_118e-31);
    }

    #[test]
    fn centered_laws_preserve_small_compensators_and_scaled_variances() {
        // MODELS-ANALYTIC-11 high-precision cash cumulants and log moment.
        let tiny = Law::merton(1.0, 0.0, 1e-18, 0.0, 1e34, false).unwrap();
        let (c1, c2, _) = tiny.cumulants().unwrap();
        assert!((c1 + 0.005).abs() < 1e-16);
        assert!((c2 - 0.01).abs() < 1e-16);
        let (plus, minus) = tiny.centered_moment_bounds(0.6).unwrap().unwrap();
        assert!((plus - 0.0018).abs() < 1e-16);
        assert!((minus - 0.0018).abs() < 1e-16);
        let rare = Law::merton(1.0, 0.0, 750.0, 0.0, 1e-300, false).unwrap();
        assert!((rare.cumulants().unwrap().0 + 5.25849e25).abs() < 5e19);

        // For gamma-clock nu = 2^-1023 and sigma = 2^512, D(1)=1.
        let mixed = Law::vg(
            1.1125369292536007e-308,
            1.3407807929942597e154,
            -8.98846567431158e307,
            1.1125369292536007e-308,
            false,
        )
        .unwrap();
        assert_eq!(mixed.cumulants().unwrap(), (-1.0, 3.0, 42.0));
    }
}
