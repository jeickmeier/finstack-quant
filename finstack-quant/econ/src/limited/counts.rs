//! Count models with additive offsets and multiplicative exposure.
use super::common::{Design, budget, inverse_information, observed};
use crate::regression::require_score_overlap;
use crate::{check_finite, optimize::minimize_checked, with_intercept_name};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cbrt, exp, log, log1p, powi},
        special_functions::{ln_gamma, norm_cdf_unchecked, softplus},
        summation::scaled_dot,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Count likelihood with a log link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CountModel {
    /// Poisson quasi-likelihood, robust to misspecified variance.
    Poisson,
    /// Negative binomial with variance mu + alpha times mu squared.
    Nb2,
}

/// Count regression data and known contributions to the linear predictor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CountSpec {
    /// Nonnegative integral event counts with at least one positive value.
    pub y: Vec<f64>,
    /// One row per count, excluding the automatic intercept.
    pub x: Vec<Vec<f64>>,
    /// Unique slope labels in design order.
    pub names: Vec<String>,
    /// Known additive log offsets in observation order, default zero.
    pub offset: Option<Vec<f64>>,
    /// Positive exposure times or sizes, default one, entering in logs.
    pub exposure: Option<Vec<f64>>,
    /// Working distribution for the count response.
    pub model: CountModel,
}

/// One-sided test of a Poisson variance against NB2 overdispersion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DispersionTest {
    /// Cameron–Trivedi auxiliary z for Poisson or twice the likelihood gain for NB2.
    pub statistic: f64,
    /// Upper-tail standard normal probability or boundary mixture probability for NB2.
    pub p_value: f64,
}

/// Count estimates and uncertainty in input units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CountFit {
    /// Fitted count distribution.
    pub model: CountModel,
    /// Intercept and slope labels.
    pub names: Vec<String>,
    /// Log-rate coefficients in name order.
    pub coefficients: Vec<f64>,
    /// Model-based covariance for the coefficients.
    pub covariance: Vec<Vec<f64>>,
    /// Independent-row HC0 sandwich covariance for the coefficients.
    pub robust_covariance: Vec<Vec<f64>>,
    /// Rate multipliers for a one-unit increase in each slope regressor.
    pub rate_ratios: Vec<f64>,
    /// Mean derivative of fitted counts in slope order.
    pub effects: Vec<f64>,
    /// Expected counts at the supplied exposure and offset, in row order.
    pub fitted: Vec<f64>,
    /// NB2 quadratic variance coefficient, absent for Poisson.
    pub alpha: Option<f64>,
    /// Overdispersion test, absent if the Poisson auxiliary variance is zero.
    pub dispersion: Option<DispersionTest>,
    /// Total log likelihood including factorial terms.
    pub log_likelihood: f64,
    /// Accepted steps including the initial Poisson fit for NB2.
    pub iterations: usize,
}

fn dispersion(y: &[f64], mu: &[f64]) -> Result<Option<DispersionTest>> {
    // Auxiliary OLS through the origin on mu, AER::dispersiontest(trafo=2).
    let aux: Vec<_> = y
        .iter()
        .zip(mu)
        .map(|(v, m)| (powi(v - m, 2) - v) / m)
        .collect();
    let xx = scaled_dot(mu, mu)?;
    let slope = scaled_dot(&aux, mu)? / xx;
    let rss = aux
        .iter()
        .zip(mu)
        .map(|(v, m)| powi(v - slope * m, 2))
        .sum::<f64>();
    let statistic = slope * (xx * (y.len() - 1) as f64 / rss).sqrt();
    Ok(statistic.is_finite().then(|| DispersionTest {
        statistic,
        p_value: norm_cdf_unchecked(-statistic),
    }))
}

fn nb_log(y: f64, eta: f64, log_alpha: f64) -> Result<f64> {
    let size = exp(-log_alpha);
    if size == 0. || !size.is_finite() {
        return Ok(f64::NEG_INFINITY);
    }
    let log_odds = eta + log_alpha;
    // Subtracting nearly equal log-gammas destroys the profile near
    // alpha=0. For large size, cancel y*log(size) analytically in the
    // Stirling difference. The next term is bounded by 1/(1680*size^7).
    if size >= 128. {
        let correction = |r: f64| {
            let inv = 1. / r;
            let square = inv * inv;
            inv * (1. / 12. + square * (-1. / 360. + square / 1260.))
        };
        let rising =
            (size + y - 0.5) * log1p(y / size) - y + correction(size + y) - correction(size);
        return Ok(rising + y * eta - (size + y) * softplus(log_odds)?);
    }
    Ok(ln_gamma(size + y)?
        - ln_gamma(size)?
        - size * softplus(log_odds)?
        - y * softplus(-log_odds)?)
}

/// Estimate a Poisson quasi-likelihood or NB2 count model.
///
/// # Arguments
/// * `spec` - Nonnegative integral counts and matching rows of finite regressors,
///   optional known log offsets and positive exposures. The model adds an intercept.
///
/// # Errors
/// Rejects fractional, negative or all-zero counts, invalid exposures, incompatible
/// dimensions, nonfinite estimates and NB2 fits at the Poisson boundary.
pub fn count_regression(spec: &CountSpec) -> Result<CountFit> {
    let n = spec.y.len();
    let k = spec.names.len() + 1;
    let nb = spec.model == CountModel::Nb2;
    let p = k + usize::from(nb);
    budget(n, p)?;
    let x = Design::new(&spec.x, &spec.names, n)?;
    check_finite(&spec.y)?;
    if spec
        .y
        .iter()
        .any(|v| *v < 0. || v.fract() != 0. || *v >= 9_007_199_254_740_992.)
        || spec.y.iter().all(|v| *v == 0.)
    {
        return Err(Error::Validation(
            "counts must be nonnegative integers below 2^53 with a positive total".into(),
        ));
    }
    if spec
        .exposure
        .as_ref()
        .is_some_and(|e| e.len() != n || e.iter().any(|v| *v <= 0.))
        || spec.offset.as_ref().is_some_and(|o| o.len() != n)
    {
        return Err(Error::Validation(
            "provide matching offsets and strictly positive exposure per count".into(),
        ));
    }
    let offset: Vec<_> = (0..n)
        .map(|i| {
            spec.offset.as_ref().map_or(0., |o| o[i])
                + spec.exposure.as_ref().map_or(0., |e| log(e[i]))
        })
        .collect();
    check_finite(&offset)?;
    let constant = spec
        .y
        .iter()
        .map(|v| ln_gamma(v + 1.))
        .sum::<Result<f64>>()?;
    let objective = |theta: &[f64]| {
        let (beta, dispersion) = theta.split_at(k);
        let mut ll = 0.;
        for (i, row) in x.rows.iter().enumerate() {
            let eta = scaled_dot(row, beta)? + offset[i];
            let y = spec.y[i];
            ll += if let Some(&log_alpha) = dispersion.first() {
                nb_log(y, eta, log_alpha)?
            } else {
                y * eta - exp(eta)
            };
        }
        Ok(constant - ll)
    };
    let mut start = vec![0.; k];
    let max_offset = offset.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    start[0] = log(spec.y.iter().sum::<f64>())
        - max_offset
        - log(offset.iter().map(|o| exp(o - max_offset)).sum());
    let poisson = minimize_checked(&start, objective)?;
    // In every recession direction a positive count imposes equality on
    // its index and a zero count imposes a nonpositive index. Splitting
    // the score into event and exposure terms encodes both restrictions,
    // even for an exactly fitted positive observation.
    if spec.y.contains(&0.) {
        let mut terms = Vec::with_capacity(2 * n * k);
        for (i, row) in x.rows.iter().enumerate() {
            let mu = exp(scaled_dot(row, &poisson.point)? + offset[i]);
            terms.extend(row.iter().map(|v| -mu * v));
            if spec.y[i] > 0. {
                terms.extend(row.iter().map(|v| spec.y[i] * v));
            }
        }
        require_score_overlap(&terms, k, "count regression has separated zero outcomes")?;
    }
    let poisson_cost = poisson.value;
    let mut iterations = poisson.iterations;
    let fit = if nb {
        let mut initial = poisson.point;
        initial.push(0.);
        let fit = minimize_checked(&initial, objective)?;
        if fit.value >= poisson_cost || exp(fit.point[k]) <= f64::EPSILON.sqrt() {
            return Err(Error::Computation(
                "NB2 dispersion is unidentified at the Poisson boundary".into(),
            ));
        }
        iterations += fit.iterations;
        fit
    } else {
        poisson
    };
    let alpha = nb.then(|| exp(fit.point[k]));
    let mut fitted = Vec::with_capacity(n);
    let mut information = DMatrix::zeros(p, p);
    let mut meat = DMatrix::<f64>::zeros(p, p);
    for (i, row) in x.rows.iter().enumerate() {
        let eta = scaled_dot(row, &fit.point[..k])? + offset[i];
        let mu = exp(eta);
        if !mu.is_finite() || mu <= 0. {
            return Err(Error::Computation("invalid count mean".into()));
        }
        fitted.push(mu);
        let resid = (spec.y[i] - mu) / (1. + alpha.unwrap_or(0.) * mu);
        let mut score: Vec<_> = row.iter().map(|v| v * resid).collect();
        if nb {
            let h = cbrt(f64::EPSILON);
            let at = |step: f64| nb_log(spec.y[i], eta, fit.point[k] + step);
            score.push((at(h)? - at(-h)?) / (2. * h));
        }
        for j in 0..p {
            for h in 0..p {
                meat[(j, h)] += score[j] * score[h];
                if !nb {
                    information[(j, h)] += mu * row[j] * row[h];
                }
            }
        }
    }
    let inverse = if nb {
        observed(&fit.point, objective)?
    } else {
        inverse_information(information)?
    };
    let robust = &inverse * meat * &inverse;
    let coefficients = x.coefficients(&fit.point, 1., 0.)?;
    let mean = fitted.iter().sum::<f64>() / n as f64;
    let rate_ratios: Vec<_> = coefficients[1..].iter().map(|v| exp(*v)).collect();
    let effects: Vec<_> = coefficients[1..].iter().map(|v| v * mean).collect();
    check_finite(rate_ratios.iter().chain(&effects).chain(alpha.iter()))?;
    let dispersion = if nb {
        let statistic = 2. * (poisson_cost - fit.value);
        Some(DispersionTest {
            statistic,
            p_value: norm_cdf_unchecked(-statistic.sqrt()),
        })
    } else {
        dispersion(&spec.y, &fitted)?
    };
    Ok(CountFit {
        model: spec.model,
        names: with_intercept_name(&spec.names, true),
        coefficients,
        covariance: x.covariance(&inverse, 0, 1.)?,
        robust_covariance: x.covariance(&robust, 0, 1.)?,
        rate_ratios,
        effects,
        fitted,
        alpha,
        dispersion,
        log_likelihood: -fit.value,
        iterations,
    })
}
