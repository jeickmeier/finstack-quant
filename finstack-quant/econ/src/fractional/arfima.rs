//! Gaussian fitting of stationary fractional ARMA processes.
//! The supplied history convention determines both the likelihood rows and
//! the forecast variance. A fixed zero fractional order takes the ordinary
//! ARMA path after validating the same dimensions and truncation bounds.

use super::prediction::{Dynamics, Prediction};
use crate::{
    MAX_WORK, SarimaCriterion, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaSpec,
    SarimaTerm, check_finite, check_work, check_workspace, ensure_finite_computation,
    frequency::regular_grid,
    map_core_numeric,
    optimize::{MAX_PARAMETERS, minimize},
    sarima,
    scale::{Standardized, scaled_levels},
    seasonal_arima::pacf,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cbrt, log, tanh},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, f64::consts::TAU};

/// History assumption for fractional differencing and prediction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArfimaMethod {
    /// Truncated fractional differences, zero centered prehistory and zero initial shocks.
    Conditional,
    /// Stationary Gaussian innovations with a finite short-memory impulse response.
    DurbinLevinson,
}

/// Known ARFIMA parameters for evaluating a likelihood without fitting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArfimaFixed {
    /// Stationary AR coefficients starting at lag one.
    pub ar: Vec<f64>,
    /// Invertible MA coefficients starting at lag one with positive signs.
    pub ma: Vec<f64>,
    /// Unconditional level mean, zero when mean estimation is disabled.
    pub mean: f64,
    /// Strictly positive innovation variance in squared level units.
    pub variance: f64,
}

/// A stationary ARFIMA(p,d,q) on equally spaced observations.
///
/// The AR and MA orders plus the mean if included and the fractional
/// order if estimated must total at most 32. For estimation, more scored
/// observations than those parameters are required. Conditional fits lose
/// the first `p` rows, while stationary likelihood uses all rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArfimaSpec {
    /// Finite levels on a regular chronological grid, in consistent units.
    pub y: Vec<f64>,
    /// Optional consecutive integer dates in observation order.
    pub periods: Option<Vec<i32>>,
    /// Number of ordinary AR lags, zero to omit autoregression.
    pub p: usize,
    /// Number of MA lags using positive innovation signs, zero to omit.
    pub q: usize,
    /// Fractional order strictly between -0.5 and 0.5. Omit to estimate.
    pub d: Option<f64>,
    /// Include an unconditional level mean. Otherwise assume zero.
    pub mean: bool,
    /// History convention selecting the scored rows and how the cutoff is applied.
    pub method: ArfimaMethod,
    /// Positive maximum difference lag for conditional estimation, or maximum
    /// short-memory impulse lag for stationary prediction. Must cover q and,
    /// for stationary prediction, p. Fixed d zero bypasses both approximations.
    pub truncation: usize,
    /// Number of future observations to predict, at least one.
    pub horizon: usize,
    /// Omit to estimate parameters. A fixed point requires an explicit `d`,
    /// exactly `p` AR slopes, `q` MA slopes and positive innovation variance.
    pub fixed: Option<ArfimaFixed>,
}

/// ARFIMA likelihood, innovation paths and forecasts, conditional on parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArfimaFit {
    /// History convention used for the likelihood.
    pub method: ArfimaMethod,
    /// Validated lag cutoff. A supplied `d` of zero bypasses the truncation approximation.
    pub truncation: usize,
    /// True when the fractional order was optimized.
    pub estimated_d: bool,
    /// Fitted or supplied fractional order in the open stationary range (−0.5, 0.5).
    pub d: f64,
    /// AR slopes in increasing lag order.
    pub ar: Vec<f64>,
    /// Positive-sign MA slopes in increasing lag order.
    pub ma: Vec<f64>,
    /// Unconditional level mean before differencing, zero when excluded.
    pub mean: f64,
    /// Innovation variance in squared input units.
    pub variance: f64,
    /// Zero-based position of the first scored observation.
    pub start: usize,
    /// Length of the aligned innovation, variance and fitted level paths.
    pub n_obs: usize,
    /// One-step errors from the first scored observation onward.
    pub innovations: Vec<f64>,
    /// Conditional one-step error variances from the first scored observation.
    pub innovation_variance: Vec<f64>,
    /// One-step conditional mean levels from the first scored observation.
    pub fitted: Vec<f64>,
    /// Gaussian log likelihood on the scored observations.
    pub log_likelihood: f64,
    /// Akaike criterion counting AR, MA, mean if included, scale and estimated d.
    pub aic: f64,
    /// Bayesian criterion on the same sample and parameter count.
    pub bic: f64,
    /// Accepted optimizer iterations, zero for fixed or analytic solutions.
    pub iterations: usize,
    /// Predicted levels from one observation ahead onward.
    pub forecasts: Vec<f64>,
    /// Forecast error variances in squared level units excluding parameter uncertainty.
    pub forecast_variance: Vec<f64>,
}

fn invalid(reason: &str) -> Error {
    Error::Validation(format!("ARFIMA {reason}"))
}

fn validate(spec: &ArfimaSpec) -> Result<()> {
    regular_grid(&spec.y, spec.periods.as_deref())?;
    let params = spec
        .p
        .saturating_add(spec.q)
        .saturating_add(usize::from(spec.d.is_none()) + usize::from(spec.mean));
    let start = if spec.method == ArfimaMethod::Conditional {
        spec.p
    } else {
        0
    };
    if spec.horizon == 0
        || spec.truncation == 0
        || spec.truncation < spec.q
        || (spec.method == ArfimaMethod::DurbinLevinson && spec.truncation < spec.p)
        || params > MAX_PARAMETERS
        || spec.y.len() <= start
        || (spec.fixed.is_none() && spec.y.len() - start <= params)
        || spec.d.is_some_and(|v| !v.is_finite() || v.abs() >= 0.5)
    {
        return Err(invalid(
            "requires stationary d, adequate sample and lag coverage, positive horizon and at most 32 model coefficients",
        ));
    }
    if let Some(f) = &spec.fixed {
        if spec.d.is_none()
            || f.ar.len() != spec.p
            || f.ma.len() != spec.q
            || (!spec.mean && f.mean != 0.)
            || !f.mean.is_finite()
            || !f.variance.is_finite()
            || f.variance <= 0.
        {
            return Err(invalid(
                "fixed coefficients must match the orders, mean flag and positive variance, with supplied d",
            ));
        }
        check_finite(f.ar.iter().chain(&f.ma))?;
    }
    let len = spec.y.len().saturating_add(spec.horizon);
    let triangular = if spec.method == ArfimaMethod::DurbinLevinson && spec.d != Some(0.) {
        spec.horizon.saturating_pow(2)
    } else {
        0
    };
    check_workspace(
        len.saturating_add(spec.truncation)
            .saturating_mul(16)
            .saturating_add(triangular),
    )
}

fn work(spec: &ArfimaSpec, horizon: usize) -> usize {
    let len = spec.y.len().saturating_add(horizon);
    let k = spec.truncation;
    match spec.method {
        ArfimaMethod::Conditional => len
            .saturating_mul(k + spec.p + spec.q + 1)
            .saturating_mul(2),
        ArfimaMethod::DurbinLevinson => len
            .saturating_add(k)
            .saturating_pow(2)
            .saturating_mul(3)
            .saturating_add(horizon.saturating_pow(3)),
    }
}

// Reuse the ordinary likelihood including its exact stationary initialization
// and common conditional burn-in when the caller fixes d to zero.
fn ordinary(spec: &ArfimaSpec) -> Result<ArfimaFit> {
    let fixed = if let Some(f) = &spec.fixed {
        Some(SarimaFixed {
            ar: f.ar.clone(),
            ma: f.ma.clone(),
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: f.mean * (1. - neumaier_sum(f.ar.iter().copied())?),
            variance: f.variance,
        })
    } else {
        None
    };
    let model = sarima(&SarimaSpec {
        differencing: None,
        y: spec.y.clone(),
        x: vec![],
        future_x: vec![],
        orders: vec![SarimaOrder {
            p: spec.p,
            d: 0,
            q: spec.q,
            seasonal_p: 0,
            seasonal_d: 0,
            seasonal_q: 0,
        }],
        period: 1,
        method: match spec.method {
            ArfimaMethod::Conditional => SarimaMethod::Css,
            ArfimaMethod::DurbinLevinson => SarimaMethod::Exact,
        },
        term: if spec.mean {
            SarimaTerm::Intercept
        } else {
            SarimaTerm::None
        },
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        horizon: spec.horizon,
        level: 0.95,
        fixed,
    })?;
    Ok(ArfimaFit {
        method: spec.method,
        truncation: spec.truncation,
        estimated_d: false,
        d: 0.,
        ar: model.ar,
        ma: model.ma,
        mean: model.mean,
        variance: model.variance,
        start: model.start,
        n_obs: model.n_obs,
        innovations: model.innovations,
        innovation_variance: model.innovation_variance,
        fitted: model.fitted,
        log_likelihood: model.log_likelihood,
        aic: model.aic,
        bic: model.bic,
        iterations: model.iterations,
        forecasts: model.forecasts,
        forecast_variance: model.forecast_variance,
    })
}

struct Likelihood {
    log_likelihood: f64,
    variance: f64,
}

fn positive(value: f64) -> Result<f64> {
    if value > 0. && value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Computation("Unresolved ARFIMA variance".into()))
    }
}

impl Prediction {
    fn likelihood(&self, fixed_variance: Option<f64>) -> Result<Likelihood> {
        let n = self.errors.len() as f64;
        let quadratic = neumaier_sum(
            self.errors
                .iter()
                .zip(&self.factors)
                .map(|(e, v)| e * e / v),
        )?;
        let variance = positive(fixed_variance.unwrap_or(quadratic / n))?;
        let log_det = neumaier_sum(self.factors.iter().map(|v| log(*v)))?;
        let ll = -0.5 * (n * (log(TAU) + log(variance)) + log_det + quadratic / variance);
        Ok(Likelihood {
            variance,
            log_likelihood: ensure_finite_computation(ll, "ARFIMA likelihood overflow")?,
        })
    }
}

fn at_point(spec: &ArfimaSpec, point: &[f64]) -> Result<Dynamics> {
    let first = spec.p + spec.q;
    let d = spec.d.unwrap_or_else(|| 0.5 * tanh(point[first]));
    if d.abs() >= 0.5 {
        return Err(invalid("fractional order at an inadmissible boundary"));
    }
    let mean = if spec.mean {
        point[first + usize::from(spec.d.is_none())]
    } else {
        0.
    };
    let ar = pacf(&point[..spec.p]);
    let mut ma = pacf(&point[spec.p..first]);
    for b in &mut ma {
        *b = -*b;
    }
    Ok(Dynamics { ar, ma, d, mean })
}

fn estimate(spec: &ArfimaSpec, y: &[f64], scale: f64) -> Result<(Dynamics, usize)> {
    if let Some(f) = &spec.fixed {
        return Ok((
            Dynamics {
                ar: f.ar.clone(),
                ma: f.ma.clone(),
                d: spec.d.ok_or_else(|| invalid("needs a fixed order"))?,
                mean: f.mean / scale,
            },
            0,
        ));
    }
    let mut start = vec![0.; spec.p + spec.q];
    // At the all-zero ARMA point the AR and MA scores coincide. Move the
    // initial lag slightly into the interior before optimizing both factors.
    if spec.p > 0 && spec.q > 0 {
        start[0] = 0.15;
    }
    if spec.d.is_none() {
        start.push(0.);
    }
    if spec.mean {
        start.push(0.);
    }
    if start.is_empty() {
        return Ok((at_point(spec, &start)?, 0));
    }
    let per_eval = work(spec, 0);
    let used = Cell::new(work(spec, spec.horizon));
    let score = |candidate: &Dynamics| {
        let next = used.get().saturating_add(per_eval);
        used.set(next);
        if next > MAX_WORK {
            return f64::INFINITY;
        }
        candidate
            .predict(spec, y, 0)
            .and_then(|p| p.likelihood(None))
            .map_or(f64::INFINITY, |fit| -fit.log_likelihood / y.len() as f64)
    };
    let optimum = minimize(&start, |point| {
        at_point(spec, point).map_or(f64::INFINITY, |candidate| score(&candidate))
    });
    check_work(used.get(), "ARFIMA likelihood optimization")?;
    let optimum = optimum?;
    let mut model = at_point(spec, &optimum.point)?;
    // BFGS checks the transformed gradient at its final iterate. Verify
    // the physical d score separately because tanh can saturate and make
    // a boundary solution appear to have a small transformed gradient.
    if spec.d.is_none() {
        let d = model.d;
        let step = cbrt(f64::EPSILON);
        if d.abs() + step >= 0.5 {
            return Err(Error::Computation(
                "ARFIMA fractional order too near the boundary to verify".into(),
            ));
        }
        model.d = d + step;
        let above = score(&model);
        model.d = d - step;
        let below = score(&model);
        model.d = d;
        check_work(used.get(), "ARFIMA fractional score verification")?;
        let slope = (above - below) / (2. * step);
        if !slope.is_finite() || slope.abs() > 1e-5 {
            return Err(Error::Computation(
                "ARFIMA fractional score failed to converge".into(),
            ));
        }
    }
    Ok((model, optimum.iterations))
}

fn fit(spec: &ArfimaSpec) -> Result<ArfimaFit> {
    check_work(work(spec, spec.horizon), "ARFIMA likelihood and prediction")?;
    let (y, location, scale) = if spec.mean && spec.fixed.is_none() {
        let s = Standardized::new(&spec.y)?;
        (s.values, s.location, s.scale)
    } else {
        let (y, scale) = scaled_levels(&spec.y)?;
        (y, 0., scale)
    };
    let (dynamics, iterations) = estimate(spec, &y, scale)?;
    let negative_ma: Vec<_> = dynamics.ma.iter().map(|v| -v).collect();
    if ar_radius(&dynamics.ar)? >= ROOT_LIMIT || ar_radius(&negative_ma)? >= ROOT_LIMIT {
        return Err(invalid(
            "requires stationary AR and invertible MA coefficients",
        ));
    }
    let prediction = dynamics.predict(spec, &y, spec.horizon)?;
    let likelihood =
        prediction.likelihood(spec.fixed.as_ref().map(|f| f.variance / scale / scale))?;
    let n_obs = prediction.errors.len();
    let start = y.len() - n_obs;
    let variance = positive(likelihood.variance * scale * scale)?;
    let units = |v: f64| ensure_finite_computation(v * scale + location, "ARFIMA level overflow");
    let errors = prediction.errors;
    let fitted = errors
        .iter()
        .zip(&y[start..])
        .map(|(e, v)| units(v - e))
        .collect::<Result<_>>()?;
    let innovations = errors
        .iter()
        .map(|e| ensure_finite_computation(e * scale, "ARFIMA innovation overflow"))
        .collect::<Result<_>>()?;
    let to_variance = |v: f64| positive(v * variance);
    let n = n_obs as f64;
    let estimated_d = spec.d.is_none();
    let k = (1 + spec.p + spec.q + usize::from(estimated_d) + usize::from(spec.mean)) as f64;
    let log_likelihood = ensure_finite_computation(
        likelihood.log_likelihood - n * log(scale),
        "ARFIMA likelihood overflow",
    )?;
    Ok(ArfimaFit {
        method: spec.method,
        truncation: spec.truncation,
        estimated_d,
        d: dynamics.d,
        ar: dynamics.ar,
        ma: dynamics.ma,
        mean: units(dynamics.mean)?,
        variance,
        start,
        n_obs,
        innovations,
        innovation_variance: prediction
            .factors
            .into_iter()
            .map(to_variance)
            .collect::<Result<_>>()?,
        fitted,
        log_likelihood,
        aic: ensure_finite_computation(2. * (k - log_likelihood), "ARFIMA AIC overflow")?,
        bic: ensure_finite_computation(k * log(n) - 2. * log_likelihood, "ARFIMA BIC overflow")?,
        iterations,
        forecasts: prediction
            .forecasts
            .into_iter()
            .map(units)
            .collect::<Result<_>>()?,
        forecast_variance: prediction
            .forecast_factors
            .into_iter()
            .map(to_variance)
            .collect::<Result<_>>()?,
    })
}

/// Estimate or evaluate stationary fractional ARIMA and forecast levels.
///
/// The model is φ(B)(1−B)^d(y−μ) = θ(B)ε, with a positive MA sign.
/// Conditional fitting scores from row p using zero presample shocks.
/// Durbin–Levinson scores every row using the stationary fractional
/// autocovariances convolved with the truncated ARMA impulse response.
/// At a supplied d of zero both methods delegate to ordinary ARMA.
/// Otherwise increase the cutoff to check sensitivity, particularly for
/// slowly decaying autoregressive responses.
///
/// # Arguments
///
/// * `spec` - Use [`crate::ArfimaSpec`] for finite levels at regular intervals. Set
///   the AR and MA orders and a positive forecast horizon. Omit `d` to estimate the
///   fractional order or supply a value strictly between −0.5 and 0.5. Choose a
///   positive truncation covering the MA order and, for stationary prediction, the
///   AR order too. Fixed coefficients require explicit `d`.
///
/// # Returns
///
/// A [`crate::ArfimaFit`] with fitted levels and innovations beginning at
/// the zero-based row `start`. Forecasts begin one period after the final
/// observation. Error variances include future shocks and exclude parameter
/// uncertainty. Compare information criteria only on matching samples.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{arfima, ArfimaFixed, ArfimaMethod, ArfimaSpec};
///
/// let fit = arfima(&ArfimaSpec {
///     y: vec![1., 0., 0., 0., 0., 0.], periods: None,
///     p: 0, q: 0, d: Some(0.25), mean: false, method: ArfimaMethod::Conditional,
///     truncation: 5, horizon: 2,
///     fixed: Some(ArfimaFixed { ar: vec![], ma: vec![], mean: 0., variance: 1. }),
/// })?;
/// assert_eq!(fit.start, 0);
/// assert_eq!(fit.forecasts.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, nonfinite input, unsupported dimensions or orders, root
/// violations, unresolved innovations, optimizer failures and resource overruns.
///
/// # References
///
/// - Hosking (1981),
///   [Fractional differencing](https://doi.org/10.1093/biomet/68.1.165).
pub fn arfima(spec: &ArfimaSpec) -> Result<ArfimaFit> {
    validate(spec)?;
    if spec.d == Some(0.) {
        return ordinary(spec);
    }
    fit(spec).map_err(|e| map_core_numeric("ARFIMA estimation", e))
}
