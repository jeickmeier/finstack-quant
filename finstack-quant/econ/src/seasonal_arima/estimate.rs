//! Profile the regression and variance analytically at each dynamics point.
//!
//! The optimizer works in reflection coefficients. Convert each candidate to
//! expanded polynomial coefficients before whitening both the response and
//! regressors, so least squares sees the same filter on every column.
use super::{
    filter::{Data, Filtered, forecast, whiten},
    types::*,
};
use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation,
    optimize::minimize,
    regression::linear::negligible_residual,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};
use std::cell::Cell;

/// Reflection coefficients yield stationary AR slopes. Negate for the
/// positive-sign MA factor.
///
/// # Arguments
///
/// * `point` - Unconstrained coordinates, one per partial autocorrelation.
pub(crate) fn pacf(point: &[f64]) -> Vec<f64> {
    let mut slopes = Vec::with_capacity(point.len());
    for &x in point {
        let reflection = elementary::tanh(x);
        let old = slopes.clone();
        for (v, b) in slopes.iter_mut().zip(old.iter().rev()) {
            *v -= reflection * b;
        }
        slopes.push(reflection);
    }
    slopes
}

/// Expand the nonconstant lag coefficients of two seasonal factors.
///
/// # Arguments
///
/// * `ordinary` - Slopes beginning at lag one.
/// * `seasonal` - Slopes beginning at one seasonal period.
/// * `period` - Positive seasonal length. Caller preflights expanded sizes.
/// * `sign` - Minus one for feedback or plus one for moving averages.
pub(crate) fn multiply(ordinary: &[f64], seasonal: &[f64], period: usize, sign: f64) -> Vec<f64> {
    let mut out = ordinary.to_vec();
    out.resize(ordinary.len() + period * seasonal.len(), 0.);
    for (i, &a) in seasonal.iter().enumerate() {
        let lag = (i + 1) * period;
        out[lag - 1] += a;
        for (j, &b) in ordinary.iter().enumerate() {
            out[lag + j] += sign * a * b;
        }
    }
    out
}

pub(super) struct Dynamics {
    ar: Vec<f64>,
    ma: Vec<f64>,
    seasonal_ar: Vec<f64>,
    seasonal_ma: Vec<f64>,
    pub phi: Vec<f64>,
    theta: Vec<f64>,
    pub shock: Vec<f64>,
    pub denominator: f64,
}

impl Dynamics {
    fn new(factors: [Vec<f64>; 4], period: usize) -> Result<Self> {
        let [ar, ma, seasonal_ar, seasonal_ma] = factors;
        let phi = multiply(&ar, &seasonal_ar, period, -1.);
        let theta = multiply(&ma, &seasonal_ma, period, 1.);
        let denominator = 1. - neumaier_sum(phi.iter().copied())?;
        if denominator <= f64::EPSILON {
            return Err(Error::Validation("SARIMA unresolved AR mean".into()));
        }
        let mut shock = vec![1.];
        shock.extend(&theta);
        shock.resize(phi.len().max(shock.len()), 0.);
        Ok(Self {
            ar,
            ma,
            seasonal_ar,
            seasonal_ma,
            phi,
            theta,
            shock,
            denominator,
        })
    }

    fn transformed(point: &[f64], order: SarimaOrder, period: usize) -> Result<Self> {
        let mut from = 0;
        let mut factors = order.degrees().map(|n| {
            let v = pacf(&point[from..from + n]);
            from += n;
            v
        });
        for i in [1, 3] {
            for v in &mut factors[i] {
                *v = -*v;
            }
        }
        Self::new(factors, period)
    }

    fn roots(&self, period: usize) -> Result<(f64, f64)> {
        let radius = |regular: &[f64], seasonal: &[f64]| -> Result<f64> {
            let r =
                ar_radius(regular)?.max(elementary::pow(ar_radius(seasonal)?, 1. / period as f64));
            if r >= ROOT_LIMIT {
                return Err(Error::Validation(
                    "SARIMA requires stationary AR and invertible MA factors".into(),
                ));
            }
            Ok(r)
        };
        Ok((
            radius(&self.ar, &self.seasonal_ar)?,
            radius(
                &self.ma.iter().map(|v| -v).collect::<Vec<_>>(),
                &self.seasonal_ma.iter().map(|v| -v).collect::<Vec<_>>(),
            )?,
        ))
    }
}

struct Profile {
    filtered: Filtered,
    linear: Vec<f64>,
    residuals: Vec<f64>,
    variance: f64,
    likelihood: f64,
    covariance: Vec<Vec<f64>>,
}

fn profile(
    s: &SarimaSpec,
    data: &Data,
    model: &Dynamics,
    exact: bool,
    retain: bool,
) -> Result<Profile> {
    let filtered = whiten(data, model, exact, retain)?;
    let n = filtered.y.len();
    let width = data.columns.len() - 1;
    let regressors = s.x.first().map_or(0, Vec::len);
    let mut covariance = Vec::new();
    let (linear, residuals) = if let Some(f) = &s.fixed {
        let mut slopes = f.regression.clone();
        match s.term {
            SarimaTerm::Intercept => slopes.push(f.constant / model.denominator),
            SarimaTerm::Drift => slopes.push(f.constant),
            SarimaTerm::None => {}
        }
        let mut residuals = filtered.y.clone();
        if width > 0 {
            for (v, row) in residuals.iter_mut().zip(filtered.x.chunks_exact(width)) {
                *v -= scaled_dot(row, &slopes)?;
            }
        }
        (slopes, residuals)
    } else if width == 0 {
        (vec![], filtered.y.clone())
    } else {
        let ls = LeastSquares::fit(&filtered.x, width, &filtered.y, false, None)?;
        if retain && regressors > 0 {
            let w = ls.coefficient_weights()?;
            let rows: Vec<_> = w.chunks_exact(n).take(regressors).collect();
            for a in &rows {
                covariance.push(
                    rows.iter()
                        .map(|b| scaled_dot(a, b))
                        .collect::<Result<Vec<_>>>()?,
                );
            }
        }
        (ls.coefficients().to_vec(), ls.residuals().to_vec())
    };
    let rss = scaled_dot(&residuals, &residuals)?;
    let variance = s.fixed.as_ref().map_or(rss / n as f64, |f| f.variance);
    if variance <= 0. || (s.fixed.is_none() && negligible_residual(&residuals, &filtered.y, false))
    {
        return Err(Error::Validation(
            "SARIMA innovation variance is unresolved".into(),
        ));
    }
    for v in covariance.iter_mut().flatten() {
        *v *= variance;
    }
    check_finite(covariance.iter().flatten())?;
    let likelihood = ensure_finite_computation(
        -0.5 * (n as f64 * (elementary::log(std::f64::consts::TAU) + elementary::log(variance))
            + filtered.log_det
            + rss / variance),
        "SARIMA nonfinite likelihood",
    )?;
    Ok(Profile {
        filtered,
        linear,
        residuals,
        variance,
        likelihood,
        covariance,
    })
}

pub(super) struct Problem<'a> {
    pub spec: &'a SarimaSpec,
    pub data: &'a Data,
    pub order: SarimaOrder,
    pub work: &'a Cell<usize>,
}

impl Problem<'_> {
    fn charge(&self, exact: bool) -> Result<()> {
        let r = self.order.dimension(self.spec.period);
        let c = self.data.columns.len();
        let n = self.spec.y.len();
        let score = n.saturating_mul(c.saturating_mul(r + c));
        let kalman = if exact {
            r.saturating_pow(2).saturating_mul(n + 16 * r)
        } else {
            0
        };
        self.work
            .set(self.work.get().saturating_add(score).saturating_add(kalman));
        check_work(self.work.get(), "SARIMA search")
    }

    fn optimize(&self, start: &[f64], exact: bool) -> Result<(Vec<f64>, usize)> {
        let s = self.spec;
        let mut best = None;
        let mut objective = f64::INFINITY;
        let starts = if self.order.q + self.order.seasonal_q == 0
            || s.method == SarimaMethod::CssExact && exact
        {
            1
        } else {
            3
        };
        for direction in [0., 0.35, -0.35].into_iter().take(starts) {
            let mut init = start.to_vec();
            if direction != 0. {
                init[0] += direction;
            }
            let result = minimize(&init, |point| {
                if self.charge(exact).is_err() {
                    return f64::INFINITY;
                }
                Dynamics::transformed(point, self.order, s.period)
                    .and_then(|model| profile(s, self.data, &model, exact, false))
                    .map_or(f64::INFINITY, |p| -p.likelihood)
            });
            check_work(self.work.get(), "SARIMA search")?;
            if let Ok(result) = result
                && result.value < objective
                && Dynamics::transformed(&result.point, self.order, s.period)
                    .and_then(|d| d.roots(s.period))
                    .is_ok()
            {
                objective = result.value;
                best = Some((result.point, result.iterations));
            }
        }
        best.ok_or_else(|| {
            Error::Computation("SARIMA optimization failed to converge to admissible roots".into())
        })
    }

    fn ordinary_ar(&self) -> Result<Vec<f64>> {
        let p = self.order.p;
        let x = &self.data.columns[0];
        let start = self.data.burn;
        let rows = x.len() - start;
        check_workspace(rows.saturating_mul(p + 1).saturating_mul(12))?;
        self.work.set(
            self.work
                .get()
                .saturating_add(rows.saturating_mul((p + 1) * (p + 1))),
        );
        check_work(self.work.get(), "SARIMA conditional AR regression")?;
        let design: Vec<_> = (start..x.len())
            .flat_map(|t| x[t - p..t].iter().rev().copied())
            .collect();
        let intercept = self.spec.term != SarimaTerm::None;
        let ls = LeastSquares::fit(&design, p, &x[start..], intercept, None)?;
        Ok(ls.coefficients()[usize::from(intercept)..].to_vec())
    }

    fn dynamics(&self) -> Result<(Dynamics, usize)> {
        let s = self.spec;
        let o = self.order;
        let m = o.degrees().iter().sum::<usize>();
        if let Some(f) = &s.fixed {
            return Ok((
                Dynamics::new(
                    [
                        f.ar.clone(),
                        f.ma.clone(),
                        f.seasonal_ar.clone(),
                        f.seasonal_ma.clone(),
                    ],
                    s.period,
                )?,
                0,
            ));
        }
        if m == 0 {
            return Ok((Dynamics::new(Default::default(), s.period)?, 0));
        }
        let mut start = vec![0.; m];
        let mut iterations = 0;
        if s.method != SarimaMethod::Exact {
            if m == o.p && s.x.is_empty() {
                let mut slopes = self.ordinary_ar()?;
                if s.method == SarimaMethod::Css {
                    return Ok((
                        Dynamics::new([slopes, vec![], vec![], vec![]], s.period)?,
                        0,
                    ));
                }
                // Inverse Levinson recursion for an admissible CSS start.
                for i in (0..m).rev() {
                    let k = slopes[i];
                    if k.abs() >= 1. {
                        return Err(Error::Validation(
                            "SARIMA unstable CSS initialization".into(),
                        ));
                    }
                    start[i] = 0.5 * (elementary::log1p(k) - elementary::log1p(-k));
                    let previous = slopes.clone();
                    for j in 0..i {
                        slopes[j] = (previous[j] + k * previous[i - j - 1]) / (1. - k * k);
                    }
                }
            } else {
                (start, iterations) = self.optimize(&start, false)?;
            }
        }
        if s.method != SarimaMethod::Css {
            let (point, steps) = self.optimize(&start, true)?;
            start = point;
            iterations += steps;
        }
        Ok((Dynamics::transformed(&start, o, s.period)?, iterations))
    }

    pub(super) fn fit(&self) -> Result<SarimaFit> {
        let s = self.spec;
        let exact = s.method != SarimaMethod::Css;
        let width = self.data.columns.len() - 1;
        let terms = self.order.degrees().iter().sum::<usize>() + width;
        let n = self.data.columns[0].len() - if exact { 0 } else { self.data.burn };
        if n < 2 || (s.fixed.is_none() && n <= terms) {
            return Err(Error::Validation(
                "SARIMA needs more scored rows than coefficients".into(),
            ));
        }
        self.charge(exact)?;
        let (model, iterations) = self.dynamics()?;
        let (ar_radius, ma_radius) = model.roots(s.period)?;
        let p = profile(s, self.data, &model, exact, true)?;
        let regressors = s.x.first().map_or(0, Vec::len);
        let regression = p.linear[..regressors].to_vec();
        let mean = p.linear.get(regressors).copied().unwrap_or(0.) + self.data.origin;
        let intercept = mean * model.denominator;
        let constant = if s.term == SarimaTerm::Drift {
            mean
        } else {
            intercept
        };
        let start = s.y.len() - n;
        let innovations: Vec<_> = p
            .residuals
            .iter()
            .zip(&p.filtered.variance)
            .map(|(e, v)| e * v.sqrt())
            .collect();
        let innovation_variance: Vec<_> =
            p.filtered.variance.iter().map(|v| v * p.variance).collect();
        let fitted: Vec<_> = s.y[start..]
            .iter()
            .zip(&innovations)
            .map(|(y, e)| y - e)
            .collect();
        check_finite(
            innovations
                .iter()
                .chain(&innovation_variance)
                .chain(&fitted)
                .chain(&[mean, intercept]),
        )?;
        let regression_std_errors = p
            .covariance
            .iter()
            .enumerate()
            .map(|(i, row)| row[i].sqrt())
            .collect();
        let k = (terms + 1) as f64;
        let deviance = -2. * p.likelihood;
        let aic = deviance + 2. * k;
        let aicc = (n > terms + 2).then(|| aic + 2. * k * (k + 1.) / (n as f64 - k - 1.));
        let log_n = elementary::log(n as f64);
        let bic = deviance + k * log_n;
        let hq = deviance + 2. * k * elementary::log(log_n);
        check_finite([aic, bic, hq].iter().chain(aicc.iter()))?;
        let mut fit = SarimaFit {
            order: self.order,
            period: s.period,
            method: s.method,
            n_obs: n,
            start,
            ar: model.ar.clone(),
            ma: model.ma.clone(),
            seasonal_ar: model.seasonal_ar.clone(),
            seasonal_ma: model.seasonal_ma.clone(),
            expanded_ar: model.phi.clone(),
            expanded_ma: model.theta.clone(),
            ar_radius,
            ma_radius,
            regression,
            regression_covariance: p.covariance,
            regression_std_errors,
            constant,
            intercept,
            mean,
            variance: p.variance,
            innovations,
            innovation_variance,
            fitted,
            beveridge_nelson: vec![],
            log_likelihood: p.likelihood,
            aic,
            aicc,
            bic,
            hq,
            iterations,
            candidates: vec![],
            seasonal_test: None,
            ordinary_tests: vec![],
            forecasts: vec![],
            forecast_variance: vec![],
            lower: vec![],
            upper: vec![],
        };
        forecast(s, self.data, &model, &p.filtered, &p.linear, &mut fit)?;
        Ok(fit)
    }
}
