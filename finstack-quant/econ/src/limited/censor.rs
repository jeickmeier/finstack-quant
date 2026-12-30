//! Censored and truncated linear regression.
//!
//! A boundary observation contributes tail mass to a censored likelihood.
//! A truncated sample instead conditions each density on the open interval.
//! The distinction carries through to fitted means and slope derivatives.

use super::common::{Design, budget, log_phi, observed};
use crate::regression::require_score_overlap;
use crate::{check_finite, optimize::minimize_checked, scale::Standardized, with_intercept_name};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1, log},
        integration::gauss_legendre_integrate_composite,
        special_functions::{log_norm_cdf, softplus},
        summation::scaled_dot,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Error distribution and observation scheme for a location-scale regression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CensoredModel {
    /// Gaussian Tobit with probability mass at each observed censoring limit.
    Normal,
    /// Logistic errors with unit logistic scale before multiplication by scale.
    Logistic,
    /// Minimum type-I extreme-value errors with CDF 1 − exp(−exp(z)).
    ExtremeValue,
    /// Normal regression conditional on sampling inside the open interval.
    TruncatedNormal,
}

/// Sample and observation limits for a censored or truncated regression.
///
/// Choose the model according to what happens outside the observation
/// limits. For censoring, record the limit in place of the latent outcome.
/// For truncation, supply only retained interior rows. The intercept and
/// error scale count toward the limit of 32 fitted parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CensoredSpec {
    /// Observed outcomes in original units, including any censored endpoints.
    pub y: Vec<f64>,
    /// Rows of finite regressors, excluding the automatic intercept.
    pub x: Vec<Vec<f64>>,
    /// Unique slope labels in column order.
    pub names: Vec<String>,
    /// Lower limit in outcome units, absent for an unbounded left tail.
    pub lower: Option<f64>,
    /// Upper limit in outcome units, absent for an unbounded right tail.
    pub upper: Option<f64>,
    /// Error distribution and rule for interpreting outcomes at the supplied limits.
    pub model: CensoredModel,
}

/// Sample averages of continuous derivatives for one slope, holding other regressors fixed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CensoredEffect {
    /// Slope label in the original predictor design, excluding the intercept.
    pub name: String,
    /// Change in probability of an interior observation per regressor unit.
    pub probability: f64,
    /// Change in conditional interior mean per unit.
    pub conditional: f64,
    /// Interior-probability-weighted change in conditional mean for a clipped outcome.
    pub intensive: f64,
    /// Change in clipped mean from movements across either limit.
    pub extensive: f64,
    /// Change in observed mean, conditional for truncation and intensive plus extensive for censoring.
    pub observed: f64,
}

/// Maximum-likelihood estimates for interval-limited outcomes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CensoredFit {
    /// Fitted error distribution and censoring or truncation convention.
    pub model: CensoredModel,
    /// Intercept followed by slope labels indexing coefficients and both covariance axes.
    pub names: Vec<String>,
    /// Latent location coefficients in input units.
    pub coefficients: Vec<f64>,
    /// Observed-information covariance of location coefficients, excluding the error scale.
    pub covariance: Vec<Vec<f64>>,
    /// Error scale in outcome units, equal to standard deviation for Gaussian errors.
    pub scale: f64,
    /// Number of outcomes at the lower limit.
    pub left_censored: usize,
    /// Number of outcomes at the upper limit.
    pub right_censored: usize,
    /// Expected observed outcomes in input row order.
    pub fitted: Vec<f64>,
    /// McDonald–Moffitt effects averaged over input rows in slope order.
    pub effects: Vec<CensoredEffect>,
    /// Total maximized log likelihood in input units.
    pub log_likelihood: f64,
    /// Number of accepted quasi-Newton steps before convergence.
    pub iterations: usize,
}

// log CDF, log survival and log density. Handle absent limits exactly.
impl CensoredModel {
    fn law(self, z: f64) -> Result<(f64, f64, f64)> {
        if z == f64::NEG_INFINITY {
            return Ok((z, 0., z));
        }
        if z == f64::INFINITY {
            return Ok((0., -z, -z));
        }
        Ok(match self {
            Self::Normal | Self::TruncatedNormal => {
                (log_norm_cdf(z)?, log_norm_cdf(-z)?, log_phi(z))
            }
            Self::Logistic => {
                let l = -softplus(-z)?;
                let r = -softplus(z)?;
                (l, r, l + r)
            }
            Self::ExtremeValue => {
                let r = -exp(z);
                let l = if z < -36. { z } else { log(-expm1(r)) };
                (l, r, z + r)
            }
        })
    }

    fn location_score(self, z: f64) -> Result<f64> {
        Ok(match self {
            Self::Normal | Self::TruncatedNormal => z,
            Self::Logistic => 2. * exp(-softplus(-z)?) - 1.,
            Self::ExtremeValue => expm1(z),
        })
    }

    fn interval(self, a: f64, b: f64) -> Result<f64> {
        let (la, ra, _) = self.law(a)?;
        let (lb, rb, _) = self.law(b)?;
        let (hi, lo) = if la > -std::f64::consts::LN_2 {
            (ra, rb)
        } else {
            (lb, la)
        };
        Ok(hi + log(-expm1(lo - hi)))
    }

    fn interior_mean(self, a: f64, b: f64, lp: f64) -> Result<f64> {
        match self {
            Self::Normal | Self::TruncatedNormal => Ok(exp(log_phi(a) - lp) - exp(log_phi(b) - lp)),
            Self::Logistic => {
                // Primitive z F(z) - log(1+exp(z)), symmetric about zero.
                let moment = |z: f64| -> Result<f64> {
                    Ok(if z.is_infinite() {
                        0.
                    } else if z.abs() > 36. {
                        -(z.abs() + 1.) * exp(-z.abs() - lp)
                    } else {
                        (-z.abs() * exp(-softplus(z.abs())?) - softplus(-z.abs())?) / exp(lp)
                    })
                };
                Ok(moment(b)? - moment(a)?)
            }
            Self::ExtremeValue => {
                // Integrate the normalized first moment only where the omitted
                // conditional tail mass is below exp(-44).
                let left = a.max(lp - 44.);
                let right = b.min(log(44. - lp));
                gauss_legendre_integrate_composite(
                    |z| Ok(z * exp(z - exp(z) - lp)),
                    left,
                    right,
                    16,
                    16,
                )
            }
        }
    }
}

/// Fit a Tobit or truncated normal model by maximum likelihood.
///
/// # Arguments
///
/// * `spec` - Pair each finite observed response in [`crate::CensoredSpec`] with one
///   row of finite predictors in label order, excluding the automatic intercept. Give
///   at least one finite bound in response units, with the lower strictly below the
///   upper if both are set. Censored observations equal the relevant limit. Truncated
///   observations must all lie strictly inside. The interior sample must exceed the
///   number of slopes plus one.
///
/// # Returns
///
/// Location estimates, scale and fitted observed means in row order.
/// Each slope has an average derivative decomposition. For censoring,
/// `observed` includes movements onto or off the limits. For truncation
/// it measures the derivative of the mean conditional on inclusion.
///
/// # Errors
/// Rejects inconsistent support, insufficient interior data, rank deficiency
/// and nonfinite or unidentified likelihood estimates.
///
/// # References
///
/// Tobin (1958), [Estimation of Relationships for Limited Dependent
/// Variables](https://doi.org/10.2307/1907382) describes the Gaussian
/// censoring model. Logistic and extreme-value errors and the conditional
/// truncated-normal likelihood are separate choices here.
pub fn censored(spec: &CensoredSpec) -> Result<CensoredFit> {
    let n = spec.y.len();
    let k = spec.names.len() + 1;
    budget(n, k + 1)?;
    let x = Design::new(&spec.x, &spec.names, n)?;
    let y = Standardized::new(&spec.y)?;
    let model = spec.model;
    let truncated = model == CensoredModel::TruncatedNormal;
    let lower = spec.lower.unwrap_or(f64::NEG_INFINITY);
    let upper = spec.upper.unwrap_or(f64::INFINITY);
    check_finite(spec.lower.iter().chain(spec.upper.iter()))?;
    if lower >= upper
        || (spec.lower.is_none() && spec.upper.is_none())
        || spec.y.iter().any(|v| *v < lower || *v > upper)
    {
        return Err(Error::Validation(
            "supply ordered limits containing all observations".into(),
        ));
    }
    let left_censored = spec.y.iter().filter(|v| **v <= lower).count();
    let right_censored = spec.y.iter().filter(|v| **v >= upper).count();
    let interior = n - left_censored - right_censored;
    if interior <= k || (truncated && interior != n) {
        return Err(Error::Validation(
            "insufficient interior observations or a truncated observation lies at a limit".into(),
        ));
    }
    let l = spec.lower.map(|v| y.apply(v)).transpose()?.unwrap_or(lower);
    let u = spec.upper.map(|v| y.apply(v)).transpose()?.unwrap_or(upper);
    let objective = |theta: &[f64]| {
        let sigma = exp(theta[k]);
        if sigma == 0. || !sigma.is_finite() {
            return Ok(f64::INFINITY);
        }
        let mut ll = 0.;
        for (i, row) in x.rows.iter().enumerate() {
            let mu = scaled_dot(row, &theta[..k])?;
            let a = (l - mu) / sigma;
            let b = (u - mu) / sigma;
            ll += if spec.y[i] <= lower {
                model.law(a)?.0
            } else if spec.y[i] >= upper {
                model.law(b)?.1
            } else {
                let density = model.law((y.values[i] - mu) / sigma)?.2 - theta[k];
                if truncated {
                    density - model.interval(a, b)?
                } else {
                    density
                }
            };
        }
        Ok(-ll)
    };
    let fit = minimize_checked(&vec![0.; k + 1], objective)?;
    let sigma = exp(fit.point[k]);
    let scale = y.scale * sigma;
    if !(scale.is_finite() && scale > 0.) {
        return Err(Error::Computation("invalid fitted error scale".into()));
    }
    if left_censored + right_censored > 0 {
        // A separating direction must be zero on each interior row and
        // point outward at every endpoint. Split each interior location
        // score into two positive weights on opposite design directions.
        let mut terms = Vec::with_capacity(2 * n * k);
        for (i, row) in x.rows.iter().enumerate() {
            let z = (y.values[i] - scaled_dot(row, &fit.point[..k])?) / sigma;
            let (lc, ls, lf) = model.law(z)?;
            if spec.y[i] <= lower {
                terms.extend(row.iter().map(|v| -exp(lf - lc) * v));
            } else if spec.y[i] >= upper {
                terms.extend(row.iter().map(|v| exp(lf - ls) * v));
            } else {
                let score = model.location_score(z)?;
                terms.extend(row.iter().map(|v| (score.max(0.) + 1.) * v));
                terms.extend(row.iter().map(|v| (score.min(0.) - 1.) * v));
            }
        }
        require_score_overlap(&terms, k, "separated censoring limits")?;
    }
    let coefficients = x.coefficients(&fit.point, y.scale, y.location)?;
    let covariance = x.covariance(&observed(&fit.point, objective)?, 0, y.scale)?;
    let log_likelihood = -fit.value - interior as f64 * y.log_scale();
    let mut fitted = Vec::with_capacity(n);
    let (mut prob, mut deriv, mut extensive, mut conditional) = (0., 0., 0., 0.);
    for row in &x.rows {
        let mu = scaled_dot(row, &fit.point[..k])?;
        let a = (l - mu) / sigma;
        let b = (u - mu) / sigma;
        let lp = model.interval(a, b)?;
        let p = exp(lp);
        let m = model.interior_mean(a, b, lp)?;
        let (la, _, fa) = model.law(a)?;
        let (_, rb, fb) = model.law(b)?;
        let left = if a.is_finite() {
            (m - a) * exp(fa - lp)
        } else {
            0.
        };
        let right = if b.is_finite() {
            (b - m) * exp(fb - lp)
        } else {
            0.
        };
        prob += p;
        deriv += (exp(fa) - exp(fb)) / scale;
        extensive += p * (left + right);
        conditional += 1. - left - right;
        let mean = y.inverse(mu + sigma * m)?;
        fitted.push(if truncated {
            mean
        } else {
            p * mean + spec.lower.unwrap_or(0.) * exp(la) + spec.upper.unwrap_or(0.) * exp(rb)
        });
    }
    check_finite(&fitted)?;
    check_finite(&[prob, deriv, extensive, conditional, log_likelihood, scale])?;
    let mut effects = Vec::new();
    for (name, &slope) in spec.names.iter().zip(&coefficients[1..]) {
        let factor = slope / n as f64;
        let effect = CensoredEffect {
            name: name.clone(),
            probability: factor * deriv,
            conditional: factor * conditional,
            intensive: factor * (prob - extensive),
            extensive: factor * extensive,
            observed: factor * if truncated { conditional } else { prob },
        };
        check_finite(&[
            effect.probability,
            effect.conditional,
            effect.intensive,
            effect.extensive,
            effect.observed,
        ])?;
        effects.push(effect);
    }
    Ok(CensoredFit {
        model,
        names: with_intercept_name(&spec.names, true),
        coefficients,
        covariance,
        scale,
        left_censored,
        right_censored,
        fitted,
        effects,
        log_likelihood,
        iterations: fit.iterations,
    })
}
