//! Unit-variance symmetric densities and moments for the recursion and prediction.
//!
//! The same scaling must apply to the likelihood, simulated innovations and
//! power moments. For log variance, distinguish a divergent exponential
//! moment from a finite one that needs simulation.

use super::VarianceLaw;
use crate::ensure_finite_computation;
use finstack_quant_core::{
    Error, Result,
    math::{
        distributions::chi_squared_quantile,
        elementary::{exp, log, log1p, pow},
        random::Pcg64Rng,
        special_functions::{
            ln_gamma, log_norm_cdf, student_t_inv_cdf, student_t_unit_variance_abs_moment,
            student_t_unit_variance_log_normalizer,
        },
        summation::log_add_exp,
    },
};
use std::f64::consts::{PI, TAU};

pub(super) struct Density {
    pub(super) law: VarianceLaw,
    pub(super) abs_mean: f64,
    normalizer: f64,
    pub(super) scale: f64,
}

impl Density {
    pub(super) fn new(law: VarianceLaw) -> Result<Self> {
        let (normalizer, scale, abs_mean) = match law {
            VarianceLaw::Normal => (-0.5 * log(TAU), 1., (2. / PI).sqrt()),
            VarianceLaw::StudentT { nu } if nu.is_finite() && nu > 2. => (
                student_t_unit_variance_log_normalizer(nu)?,
                ((nu - 2.) / nu).sqrt(),
                student_t_unit_variance_abs_moment(nu)?,
            ),
            VarianceLaw::GeneralizedError { shape } if shape.is_finite() && shape > 0. => {
                let g = ln_gamma(1. / shape)?;
                let log_scale = 0.5 * (g - ln_gamma(3. / shape)?);
                (
                    log(shape) - log(2.) - log_scale - g,
                    exp(log_scale),
                    exp(log_scale + ln_gamma(2. / shape)? - g),
                )
            }
            _ => {
                return Err(Error::Validation(
                    "Student degrees of freedom must exceed two and GED shape must be positive"
                        .into(),
                ));
            }
        };
        if !normalizer.is_finite()
            || !scale.is_finite()
            || scale <= 0.
            || !abs_mean.is_finite()
            || abs_mean <= 0.
        {
            return Err(Error::Validation(
                "unresolved standardized innovation density".into(),
            ));
        }
        Ok(Self {
            law,
            abs_mean,
            normalizer,
            scale,
        })
    }
    pub(super) fn log_pdf(&self, z: f64) -> Result<f64> {
        let loss = match self.law {
            VarianceLaw::Normal => 0.5 * z * z,
            VarianceLaw::StudentT { nu } => {
                let u = z.abs() / (nu - 2.).sqrt();
                if u > 1e140 {
                    (nu + 1.) * log(u)
                } else {
                    0.5 * (nu + 1.) * log1p(u * u)
                }
            }
            VarianceLaw::GeneralizedError { shape } => pow(z.abs() / self.scale, shape),
        };
        ensure_finite_computation(self.normalizer - loss, "nonfinite volatility density")
    }
    pub(super) fn power_moment(&self, p: f64) -> Result<f64> {
        let value = match self.law {
            VarianceLaw::Normal => 0.5 * p * log(2.) + ln_gamma(0.5 * (p + 1.))? - 0.5 * log(PI),
            VarianceLaw::StudentT { nu } => {
                if p >= nu {
                    return Err(Error::Validation(
                        "APARCH power must be lower than Student degrees of freedom".into(),
                    ));
                }
                0.5 * p * log(nu - 2.) + ln_gamma(0.5 * (p + 1.))? + ln_gamma(0.5 * (nu - p))?
                    - ln_gamma(0.5 * nu)?
                    - 0.5 * log(PI)
            }
            VarianceLaw::GeneralizedError { shape } => {
                p * log(self.scale) + ln_gamma((p + 1.) / shape)? - ln_gamma(1. / shape)?
            }
        };
        ensure_finite_computation(exp(value), "nonfinite APARCH absolute moment")
    }
    pub(super) fn draw(&self, rng: &mut Pcg64Rng) -> Result<f64> {
        let quantile = |rng: &mut Pcg64Rng| rng.uniform().clamp(f64::EPSILON, 1. - f64::EPSILON);
        match self.law {
            VarianceLaw::Normal => rng.normal(0., 1.),
            VarianceLaw::StudentT { nu } => Ok(self.scale * student_t_inv_cdf(quantile(rng), nu)?),
            VarianceLaw::GeneralizedError { shape } => {
                let value = self.scale
                    * pow(
                        0.5 * chi_squared_quantile(quantile(rng), 2. / shape)?,
                        1. / shape,
                    );
                Ok(if rng.uniform() < 0.5 { -value } else { value })
            }
        }
    }
    // Log E exp(a(|z|-E|z|)+g z). Existence must be checked before any
    // simulation, since finite draws can conceal a divergent expectation.
    pub(super) fn exponential_moment(&self, a: f64, g: f64) -> Result<Moment> {
        let top = a + g.abs();
        let bottom = a - g.abs();
        let moment = match self.law {
            VarianceLaw::Normal => {
                let upper = 0.5 * top * top + log_norm_cdf(top)?;
                let lower = 0.5 * bottom * bottom + log_norm_cdf(bottom)?;
                log_add_exp(upper, lower) - a * self.abs_mean
            }
            VarianceLaw::GeneralizedError { shape } if shape.to_bits() == 1_f64.to_bits() => {
                if top * self.scale >= 1. {
                    return Ok(Moment::Divergent);
                }
                log(0.5 / (1. - top * self.scale) + 0.5 / (1. - bottom * self.scale))
                    - a * self.abs_mean
            }
            VarianceLaw::StudentT { .. } if top > 0. => return Ok(Moment::Divergent),
            VarianceLaw::GeneralizedError { shape } if shape < 1. && top > 0. => {
                return Ok(Moment::Divergent);
            }
            _ => return Ok(Moment::Simulate),
        };
        Ok(Moment::Analytic(ensure_finite_computation(
            moment,
            "nonfinite exponential shock moment",
        )?))
    }
}

pub(super) enum Moment {
    Analytic(f64),
    Simulate,
    Divergent,
}
