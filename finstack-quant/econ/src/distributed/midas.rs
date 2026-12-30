//! Explicit-release mixed-frequency regression. Nonlinear weights use
//! variable projection over all linear coefficients at each BFGS evaluation.
//!
//! Period ordinals identify observations, while publication days govern
//! eligibility. Use the latest visible vintage at each required lag for the
//! entire request. Run a separate request for each historical forecast origin.

use crate::{
    check_names, check_work, check_workspace, ensure_finite_computation, map_core_numeric,
    optimize::{MAX_PARAMETERS, minimize},
    regression::linear::negligible_residual,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        stats::{DesignOptions, LeastSquares, PreparedDesign},
        summation::{neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One low-frequency outcome and the high-frequency lag zero for that row.
///
/// The low-frequency ordinal, high-frequency anchor and publication day need
/// different interpretations. Only the publication day is compared directly
/// with the cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasPeriod {
    /// Consecutive low-frequency ordinal in chronological order.
    pub period: i32,
    /// Latest high-frequency period used for this outcome, specified even for a forecast.
    pub anchor: i32,
    /// Low-frequency outcome level. Omit together with available for a future target.
    #[serde(default)]
    pub y: Option<f64>,
    /// First publication day in the cutoff calendar. Supply exactly when `y`
    /// is present. A day after the cutoff makes this a forecast row.
    #[serde(default)]
    pub available: Option<i32>,
}

/// A high-frequency observation or revision.
///
/// A driver may have several releases for the same period on distinct days.
/// Only the last release on or before the request cutoff enters that lag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasRelease {
    /// High-frequency period ordinal on the same calendar as the anchors.
    pub period: i32,
    /// Inclusive publication day of this vintage, in the cutoff calendar.
    pub available: i32,
    /// Finite level in the driver's units.
    pub value: f64,
}

/// Lag-weight restrictions, applied independently to each driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MidasWeight {
    /// One unconstrained slope per lag position, common across target rows.
    Unrestricted,
    /// Polynomial in lag divided by last lag, including degree zero.
    Almon,
    /// Unit-sum exponential of a polynomial without a constant.
    ExponentialAlmon,
    /// Unit-sum beta kernel at interior grid points (lag+1)/(lags+1).
    Beta,
    /// Beta kernel with a common additive shift and unit-sum renormalization.
    Beta3,
}

/// A complete release archive for one high-frequency driver.
///
/// For an anchor a and L lags, supply a visible release for every ordinal from
/// a − L + 1 through a. The weight restriction applies to this same window for
/// each target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasDriver {
    /// Unique nonblank label identifying this driver throughout the fit.
    pub name: String,
    /// Number of consecutive high-frequency levels ending at each anchor.
    /// Require at least one lag, three for Beta and four for Beta3.
    pub lags: usize,
    /// Weight family determining lag support and whether nonlinear fitting is needed.
    pub weight: MidasWeight,
    /// Degree below the lag count for either Almon family. Exponential Almon
    /// requires positive degree. Defaults to two. Omit for other families.
    #[serde(default)]
    pub degree: Option<usize>,
    /// Revisions are allowed on distinct publication days for the same period.
    pub releases: Vec<MidasRelease>,
}

/// Mixed-frequency regression and a contiguous conditional forecast path.
///
/// Supply strictly increasing anchors and at least one driver. Outcomes
/// visible at the cutoff must form a contiguous prefix. Each estimation and
/// forecast row requires a complete visible driver window, even if the
/// corresponding target has yet to be published.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasSpec {
    /// Low-frequency history followed by zero or more forecast rows.
    pub periods: Vec<MidasPeriod>,
    /// High-frequency series with individual lag counts and weight families.
    pub drivers: Vec<MidasDriver>,
    /// Number of consecutive low-frequency outcome lags starting at `lead`.
    /// Positive orders reserve the first `lead + ar − 1` outcomes as history.
    /// Zero fits static MIDAS without reserving rows.
    pub ar: usize,
    /// First included outcome lag for direct projections, from one through the row count.
    /// Defaults to one. Set each high-frequency anchor explicitly at the intended lead.
    #[serde(default = "one")]
    pub lead: usize,
    /// Pointwise Gaussian prediction coverage strictly between zero and one, default 0.95.
    #[serde(default = "coverage")]
    pub level: f64,
    /// Inclusive information day for historical estimation and all forecasts.
    pub cutoff: i32,
}

fn one() -> usize {
    1
}
fn coverage() -> f64 {
    0.95
}

impl MidasSpec {
    fn start(&self) -> usize {
        if self.ar == 0 {
            0
        } else {
            self.ar.saturating_add(self.lead.saturating_sub(1))
        }
    }
}

/// Estimated shape and lag response for one named driver.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasLagFit {
    /// Input label associated with these high-frequency lag estimates.
    pub name: String,
    /// Requested restriction defining the order and meaning of `parameters`.
    pub weight: MidasWeight,
    /// Polynomial coefficients by increasing power, beta shape pair with
    /// optional additive shift, or empty for unrestricted weights.
    pub parameters: Vec<f64>,
    /// Fitted scale multiplying normalized weights, absent for linear families.
    pub scale: Option<f64>,
    /// Unit-sum weight vector for nonlinear families, absent otherwise.
    pub weights: Option<Vec<f64>>,
    /// Outcome response per driver unit at each lag, newest first.
    pub coefficients: Vec<f64>,
    /// Classical local-linear standard errors of those lag responses.
    pub std_errors: Vec<f64>,
    /// Selected publication days for estimation rows followed by forecast rows,
    /// with the anchor first and older lags following in each row.
    pub publication_days: Vec<Vec<i32>>,
}

/// Estimated mixed-frequency dynamics and point-in-time forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MidasFit {
    /// Estimation rows after conditioning on the initial outcome history.
    pub n_obs: usize,
    /// Number of estimated parameters, including all nonlinear shape parameters.
    pub rank: usize,
    /// Fitted intercept in the original low-frequency outcome units.
    pub intercept: f64,
    /// Coefficients on past low-frequency outcomes, most recent first.
    pub autoregressive: Vec<f64>,
    /// Fitted high-frequency responses in requested series order.
    pub drivers: Vec<MidasLagFit>,
    /// Low-frequency estimation ordinals in residual order, excluding initial history.
    pub periods: Vec<i32>,
    /// Observed minus fitted levels on the estimation rows.
    pub residuals: Vec<f64>,
    /// Residual sum of squares in squared outcome units.
    pub rss: f64,
    /// Accepted BFGS iterations, zero for a linear model.
    pub iterations: usize,
    /// Future or unpublished low-frequency period ordinals.
    pub forecast_periods: Vec<i32>,
    /// Conditional means in outcome units, recursively using previous forecasts.
    pub forecasts: Vec<f64>,
    /// First outcome lag in `autoregressive`, echoed even when the vector is empty.
    pub lead: usize,
    /// Coverage probability of each individual Gaussian prediction interval.
    pub level: f64,
    /// Prediction standard errors including independent innovations and local parameter uncertainty.
    pub forecast_std_errors: Vec<f64>,
    /// Lower Gaussian prediction limits in forecast-period order.
    pub lower: Vec<f64>,
    /// Upper Gaussian prediction limits in forecast-period order.
    pub upper: Vec<f64>,
}

struct DriverRows {
    x: Vec<Vec<f64>>,
    days: Vec<Vec<i32>>,
}

fn invalid(message: &str) -> Error {
    Error::Validation(format!("MIDAS {message}"))
}

impl MidasDriver {
    fn dimensions(&self) -> Result<(usize, usize)> {
        let degree = self.degree.unwrap_or(2);
        if self.degree.is_some()
            && !matches!(
                self.weight,
                MidasWeight::Almon | MidasWeight::ExponentialAlmon
            )
        {
            return Err(invalid("degree only applies to Almon weights"));
        }
        let (linear, shape) = match self.weight {
            MidasWeight::Unrestricted => (self.lags, 0),
            MidasWeight::Almon => (degree.saturating_add(1), 0),
            MidasWeight::ExponentialAlmon if degree > 0 => (1, degree),
            MidasWeight::ExponentialAlmon => {
                return Err(invalid("exponential Almon needs positive degree"));
            }
            MidasWeight::Beta => (1, 2),
            MidasWeight::Beta3 => (1, 3),
        };
        if self.lags == 0
            || self.lags > i32::MAX as usize
            || linear.saturating_add(shape) > self.lags
        {
            return Err(invalid(
                "lag count must support the weight family and degree",
            ));
        }
        Ok((linear, shape))
    }

    fn select(&self, s: &MidasSpec) -> Result<DriverRows> {
        let mut latest = BTreeMap::<i32, &MidasRelease>::new();
        let mut seen = BTreeSet::new();
        for r in &self.releases {
            if !r.value.is_finite() || !seen.insert((r.period, r.available)) {
                return Err(invalid(
                    "requires finite high-frequency values and unique release dates per period",
                ));
            }
            if r.available <= s.cutoff
                && latest
                    .get(&r.period)
                    .is_none_or(|prior| prior.available < r.available)
            {
                latest.insert(r.period, r);
            }
        }
        let mut x = Vec::new();
        let mut days = Vec::new();
        for p in &s.periods[s.start()..] {
            let mut row = Vec::new();
            let mut dates = Vec::new();
            for lag in 0..self.lags {
                let r = p
                    .anchor
                    .checked_sub(lag as i32)
                    .and_then(|i| latest.get(&i))
                    .ok_or_else(|| invalid("missing a visible lag at the requested anchor"))?;
                row.push(r.value);
                dates.push(r.available);
            }
            x.push(row);
            days.push(dates);
        }
        Ok(DriverRows { x, days })
    }
}

struct Data {
    y: Vec<f64>,
    drivers: Vec<DriverRows>,
    linear: usize,
    shape: Vec<f64>,
    work: usize,
}

fn data(s: &MidasSpec) -> Result<Data> {
    crate::check_level(s.level)?;
    if s.lead == 0
        || s.lead > s.periods.len()
        || s.start() >= s.periods.len()
        || s.drivers.is_empty()
        || s.periods
            .windows(2)
            .any(|p| p[0].period.checked_add(1) != Some(p[1].period) || p[0].anchor >= p[1].anchor)
    {
        return Err(invalid(
            "requires consecutive periods, increasing anchors, drivers and sufficient outcome history",
        ));
    }
    let mut y = Vec::new();
    for (i, p) in s.periods.iter().enumerate() {
        match (p.y, p.available) {
            (Some(value), Some(day)) if value.is_finite() => {
                if day <= s.cutoff {
                    if i != y.len() {
                        return Err(invalid("visible outcomes must form a contiguous prefix"));
                    }
                    y.push(value);
                }
            }
            (None, None) => {}
            _ => {
                return Err(invalid(
                    "supply each finite outcome with its publication date",
                ));
            }
        }
    }
    check_names(
        &s.drivers.iter().map(|d| d.name.clone()).collect::<Vec<_>>(),
        true,
    )?;
    let mut linear = s.ar;
    let mut shape = Vec::new();
    let mut elements = 0usize;
    let mut lags = 0usize;
    for driver in &s.drivers {
        let (columns, params) = driver.dimensions()?;
        linear = linear.saturating_add(columns);
        lags = lags.saturating_add(driver.lags);
        elements = elements.saturating_add(driver.releases.len().saturating_mul(12));
        if shape.len().saturating_add(params) > MAX_PARAMETERS {
            return Err(invalid("too many nonlinear shape terms"));
        }
        if driver.weight == MidasWeight::Beta3 {
            shape.extend([0., elementary::log(2.), 0.]);
        } else {
            shape.extend(std::iter::repeat_n(0., params));
        }
    }
    let rank = linear.saturating_add(shape.len()).saturating_add(1);
    if y.len() <= s.start().saturating_add(rank) {
        return Err(invalid("needs positive residual degrees of freedom"));
    }
    let size = s.periods.len().saturating_mul(rank.saturating_add(lags));
    check_workspace(elements.saturating_add(size.saturating_mul(20)))?;
    let work = size.saturating_mul(rank);
    check_work(
        work.saturating_add(
            y.len()
                .saturating_mul(rank)
                .saturating_mul(s.periods.len() - y.len()),
        ),
        "MIDAS design and forecast inference",
    )?;
    let drivers = s
        .drivers
        .iter()
        .map(|d| d.select(s))
        .collect::<Result<_>>()?;
    Ok(Data {
        y,
        drivers,
        linear,
        shape,
        work,
    })
}

struct Basis {
    // Each linear coefficient multiplies one basis vector over the lag window.
    terms: Vec<Vec<f64>>,
    derivatives: Vec<Vec<f64>>,
    parameters: Vec<f64>,
}

fn basis(driver: &MidasDriver, shape: &[f64]) -> Result<Basis> {
    let n = driver.lags;
    let mut powers = vec![vec![1.; n]];
    if driver.weight == MidasWeight::Unrestricted {
        let mut terms = vec![vec![0.; n]; n];
        for (i, row) in terms.iter_mut().enumerate() {
            row[i] = 1.;
        }
        return Ok(Basis {
            terms,
            derivatives: Vec::new(),
            parameters: Vec::new(),
        });
    }
    let mut parameters = shape.to_vec();
    let (logs, mut features) = if matches!(
        driver.weight,
        MidasWeight::Almon | MidasWeight::ExponentialAlmon
    ) {
        for degree in 1..=driver.degree.unwrap_or(2) {
            let term = powers[degree - 1]
                .iter()
                .enumerate()
                .map(|(i, p)| p * i as f64 / (n - 1) as f64)
                .collect();
            powers.push(term);
        }
        if driver.weight == MidasWeight::Almon {
            return Ok(Basis {
                terms: powers,
                derivatives: Vec::new(),
                parameters: Vec::new(),
            });
        }
        powers.remove(0);
        let logs = (0..n)
            .map(|j| neumaier_sum(shape.iter().zip(&powers).map(|(v, row)| v * row[j])))
            .collect::<Result<Vec<_>>>()?;
        (logs, powers)
    } else {
        let a = elementary::exp(shape[0]);
        let b = elementary::exp(shape[1]);
        if !(a > 0. && b > 0. && a.is_finite() && b.is_finite()) {
            return Err(invalid("invalid beta shape"));
        }
        parameters[0] = a;
        parameters[1] = b;
        let mut logs = Vec::new();
        let mut left = Vec::new();
        let mut right = Vec::new();
        for lag in 0..n {
            let u = (lag + 1) as f64 / (n + 1) as f64;
            let l = elementary::log(u);
            let r = elementary::log(1. - u);
            logs.push((a - 1.) * l + (b - 1.) * r);
            left.push(a * l);
            right.push(b * r);
        }
        (logs, vec![left, right])
    };
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut w: Vec<_> = logs.iter().map(|z| elementary::exp(z - max)).collect();
    let total = neumaier_sum(w.iter().copied())?;
    for v in &mut w {
        *v /= total;
    }
    let scale = if shape.len() == 3 && driver.weight == MidasWeight::Beta3 {
        elementary::exp(shape[2])
    } else {
        1.
    };
    if !(scale > 0. && scale.is_finite()) {
        return Err(invalid("nonfinite beta normalization"));
    }
    for feature in &mut features {
        let center = scaled_dot(feature, &w)?;
        for (g, v) in feature.iter_mut().zip(&w) {
            *g = (*g - center) * v / scale;
        }
    }
    if driver.weight == MidasWeight::Beta3 {
        let uniform = 1. / n as f64;
        parameters[2] = (scale - 1.) * uniform;
        for v in &mut w {
            *v = uniform + (*v - uniform) / scale;
        }
        features.push(w.iter().map(|v| uniform - v).collect());
    }
    Ok(Basis {
        terms: vec![w],
        derivatives: features,
        parameters,
    })
}

struct Equation {
    bases: Vec<Basis>,
    design: Vec<f64>,
    fit: LeastSquares,
}

fn regress(s: &MidasSpec, data: &Data, point: &[f64]) -> Result<Equation> {
    let mut bases = Vec::new();
    let mut offset = 0;
    for driver in &s.drivers {
        let (_, k) = driver.dimensions()?;
        bases.push(basis(driver, &point[offset..offset + k])?);
        offset += k;
    }
    let mut design = Vec::new();
    for t in s.start()..data.y.len() {
        design.extend((0..s.ar).map(|j| data.y[t - s.lead - j]));
        for (d, b) in data.drivers.iter().zip(&bases) {
            for term in &b.terms {
                design.push(scaled_dot(&d.x[t - s.start()], term)?);
            }
        }
    }
    let fit = LeastSquares::fit(&design, data.linear, &data.y[s.start()..], true, None)?;
    Ok(Equation { bases, design, fit })
}

struct Estimates {
    drivers: Vec<MidasLagFit>,
    weights: Vec<f64>,
    mse: f64,
}

// All lag errors include nonlinear shape uncertainty through the complete
// regression Jacobian, including the initial constant and outcome lags.
fn estimates(s: &MidasSpec, data: &Data, eq: &Equation) -> Result<Estimates> {
    let n = eq.fit.n_obs();
    let rank = data.linear + 1 + data.shape.len();
    let mut jacobian = Vec::with_capacity(n * (rank - 1));
    let beta = eq.fit.coefficients();
    for (i, row) in eq.design.chunks_exact(data.linear).enumerate() {
        jacobian.extend_from_slice(row);
        let mut col = 1 + s.ar;
        for (d, b) in data.drivers.iter().zip(&eq.bases) {
            for derivative in &b.derivatives {
                jacobian.push(beta[col] * scaled_dot(&d.x[i], derivative)?);
            }
            col += b.terms.len();
        }
    }
    let prepared =
        PreparedDesign::new(&jacobian, n, rank - 1, None, DesignOptions::core_ols(true))?;
    let weights = prepared.coefficient_weights()?;
    let mse = eq.fit.rss()? / (n - rank) as f64;
    let mut result = Vec::new();
    let mut col = 1 + s.ar;
    let mut nonlinear = data.linear + 1;
    for ((driver, d), b) in s.drivers.iter().zip(&data.drivers).zip(&eq.bases) {
        let mut coefficients = Vec::new();
        let mut std_errors = Vec::new();
        let slopes = &beta[col..col + b.terms.len()];
        for lag in 0..driver.lags {
            coefficients.push(neumaier_sum(
                b.terms.iter().zip(slopes).map(|(row, v)| row[lag] * v),
            )?);
            let mut sensitivity = vec![0.; n];
            for (j, basis) in b.terms.iter().enumerate() {
                for (v, w) in sensitivity.iter_mut().zip(&weights[(col + j) * n..]) {
                    *v += basis[lag] * w;
                }
            }
            for (j, gradient) in b.derivatives.iter().enumerate() {
                for (v, w) in sensitivity.iter_mut().zip(&weights[(nonlinear + j) * n..]) {
                    *v += beta[col] * gradient[lag] * w;
                }
            }
            std_errors.push(ensure_finite_computation(
                (mse * scaled_dot(&sensitivity, &sensitivity)?).sqrt(),
                "MIDAS standard error overflow",
            )?);
        }
        let normalized = !b.derivatives.is_empty();
        result.push(MidasLagFit {
            name: driver.name.clone(),
            weight: driver.weight,
            parameters: if driver.weight == MidasWeight::Almon {
                slopes.to_vec()
            } else {
                b.parameters.clone()
            },
            scale: normalized.then_some(beta[col]),
            weights: normalized.then(|| b.terms[0].clone()),
            coefficients,
            std_errors,
            publication_days: d.days.clone(),
        });
        col += b.terms.len();
        nonlinear += b.derivatives.len();
    }
    Ok(Estimates {
        drivers: result,
        weights,
        mse,
    })
}

struct Projection {
    means: Vec<f64>,
    se: Vec<f64>,
    lower: Vec<f64>,
    upper: Vec<f64>,
}

fn project(s: &MidasSpec, data: &Data, eq: &Equation, estimates: &Estimates) -> Result<Projection> {
    let beta = eq.fit.coefficients();
    let rank = beta.len() + data.shape.len();
    let n = eq.fit.n_obs();
    let mut path = data.y.clone();
    let mut gradients: Vec<Vec<f64>> = Vec::new();
    let mut impulse: Vec<f64> = Vec::new();
    let mut variance = 0.;
    let mut se = Vec::new();
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    let z = crate::normal_critical(s.level)?;
    for t in data.y.len()..s.periods.len() {
        let h = t - data.y.len();
        let i = t - s.start();
        let mut row = vec![1.];
        row.extend((0..s.ar).map(|j| path[t - s.lead - j]));
        for (d, b) in data.drivers.iter().zip(&eq.bases) {
            for term in &b.terms {
                row.push(scaled_dot(&d.x[i], term)?);
            }
        }
        let mean = scaled_dot(&row, beta)?;
        path.push(mean);
        let mut col = 1 + s.ar;
        for (d, b) in data.drivers.iter().zip(&eq.bases) {
            for derivative in &b.derivatives {
                row.push(beta[col] * scaled_dot(&d.x[i], derivative)?);
            }
            col += b.terms.len();
        }
        // Propagate the previous forecasts' parameter gradients, and the
        // independent innovation response at each impulse horizon.
        let mut innovation = if h == 0 { 1. } else { 0. };
        for j in 0..s.ar {
            if let Some(prior) = h.checked_sub(s.lead + j) {
                innovation += beta[1 + j] * impulse[prior];
                for (value, lag) in row.iter_mut().zip(&gradients[prior]) {
                    *value += beta[1 + j] * lag;
                }
            }
        }
        impulse.push(innovation);
        variance += innovation * innovation;
        let mut sensitivity = vec![0.; n];
        for (v, w) in row.iter().zip(estimates.weights.chunks_exact(n)) {
            for (out, b) in sensitivity.iter_mut().zip(w) {
                *out += v * b;
            }
        }
        debug_assert_eq!(row.len(), rank);
        gradients.push(row);
        let error = ensure_finite_computation(
            (estimates.mse * (variance + scaled_dot(&sensitivity, &sensitivity)?)).sqrt(),
            "MIDAS forecast error overflow",
        )?;
        se.push(error);
        lower.push(ensure_finite_computation(
            mean - z * error,
            "MIDAS lower prediction overflow",
        )?);
        upper.push(ensure_finite_computation(
            mean + z * error,
            "MIDAS upper prediction overflow",
        )?);
    }
    Ok(Projection {
        means: path[data.y.len()..].to_vec(),
        se,
        lower,
        upper,
    })
}

fn optimize_shape(s: &MidasSpec, data: &Data) -> Result<(Vec<f64>, usize)> {
    if data.shape.is_empty() {
        return Ok((Vec::new(), 0));
    }
    // The profiled criterion need not be convex. Search from flat and
    // oppositely tilted shapes and retain the best converged optimum.
    let work = std::cell::Cell::new(0usize);
    let mut best = None;
    let mut best_rss = f64::INFINITY;
    for tilt in [0., -1., 1.] {
        let mut start = data.shape.clone();
        let mut offset = 0;
        for d in &s.drivers {
            let (_, count) = d.dimensions()?;
            if count > 0 {
                start[offset] += tilt;
                if matches!(d.weight, MidasWeight::Beta | MidasWeight::Beta3) {
                    start[offset + 1] -= tilt;
                }
            }
            offset += count;
        }
        let optimum = minimize(&start, |x| {
            work.set(work.get().saturating_add(data.work));
            if work.get() > crate::MAX_WORK {
                return f64::INFINITY;
            }
            regress(s, data, x)
                .and_then(|eq| eq.fit.rss())
                .unwrap_or(f64::INFINITY)
        });
        check_work(work.get(), "MIDAS nonlinear search")?;
        if let Ok(solution) = optimum
            && solution.value < best_rss
        {
            best_rss = solution.value;
            best = Some((solution.point, solution.iterations));
        }
    }
    best.ok_or_else(|| {
        Error::Computation("MIDAS profile failed to converge from any starting shape".into())
    })
}

fn fit(s: &MidasSpec) -> Result<MidasFit> {
    let data = data(s)?;
    let (point, iterations) = optimize_shape(s, &data)?;
    let eq = regress(s, &data, &point)?;
    if !point.is_empty() && negligible_residual(eq.fit.residuals(), &data.y[s.start()..], true) {
        return Err(invalid(
            "nonlinear inference needs nondegenerate innovations",
        ));
    }
    let estimates = estimates(s, &data, &eq)?;
    let projection = project(s, &data, &eq, &estimates)?;
    let intercept = eq.fit.coefficients()[0];
    let autoregressive = eq.fit.coefficients()[1..1 + s.ar].to_vec();
    let observed = data.y.len();
    Ok(MidasFit {
        n_obs: observed - s.start(),
        rank: data.linear + 1 + point.len(),
        intercept,
        autoregressive,
        drivers: estimates.drivers,
        periods: s.periods[s.start()..observed]
            .iter()
            .map(|p| p.period)
            .collect(),
        residuals: eq.fit.residuals().to_vec(),
        rss: eq.fit.rss()?,
        iterations,
        forecast_periods: s.periods[observed..].iter().map(|p| p.period).collect(),
        forecasts: projection.means,
        lead: s.lead,
        level: s.level,
        forecast_std_errors: projection.se,
        lower: projection.lower,
        upper: projection.upper,
    })
}

/// Fit an autoregressive mixed-frequency regression from releases visible at one cutoff.
///
/// Profiles out linear terms by least squares and estimates nonlinear weight shapes
/// by BFGS. Shape convergence is local. Unrestricted and polynomial weights use OLS.
/// Beta3 permits signed weights with an additive shift above minus one over lag count.
/// The cutoff applies to every estimation and forecast row, including revisions
/// released after the row’s reference period. Refit at each historical cutoff
/// for a real-time evaluation.
///
/// # Arguments
///
/// * `spec` - [`crate::MidasSpec`] pairs each consecutive low-frequency target
///   with a strictly increasing high-frequency anchor. Give publication dates
///   and the inclusive cutoff in the same daily calendar. Visible outcomes must
///   form an initial block. For each driver supply enough releases for every lag
///   window, including forecast rows. Choose the outcome lag count and starting
///   lag separately from the driver weight restrictions.
///
/// # Returns
///
/// One lag profile per driver, estimation periods aligned with residuals and a
/// forecast for each unpublished or future target. Forecast arrays are empty
/// when all outcomes are visible. Each driver records the selected publication
/// days for both parts of the sample.
///
/// # Errors
///
/// Rejects incomplete visible history, duplicate releases, impossible degrees,
/// deficient designs or local Jacobians, optimization failure and excessive work.
///
/// # References
///
/// - Ghysels, Sinko and Valkanov (2007). [MIDAS Regressions: Further Results and
///   New Directions](https://doi.org/10.1080/07474930600972467). The lag
///   restrictions follow the mixed-frequency regression framework. Release
///   cutoffs and anchors are explicit inputs here.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{MidasDriver, MidasPeriod, MidasRelease, MidasSpec, MidasWeight, midas};
///
/// let periods = [
///     (1, 2, Some(3.), Some(12)), (2, 4, Some(4.), Some(22)),
///     (3, 6, Some(2.), Some(32)), (4, 8, Some(6.), Some(42)),
///     (5, 10, None, None),
/// ].into_iter().map(|(period, anchor, y, available)| MidasPeriod {
///     period, anchor, y, available,
/// }).collect();
/// let releases = [(2, 10, 1.), (4, 20, 2.), (6, 30, 3.), (8, 40, 5.),
///                 (10, 50, 4.), (10, 51, 6.)]
///     .into_iter().map(|(period, available, value)| MidasRelease {
///         period, available, value,
///     }).collect();
/// let fit = midas(&MidasSpec {
///     periods, ar: 0, lead: 1, level: 0.95, cutoff: 50,
///     drivers: vec![MidasDriver {
///         name: "orders".into(), lags: 1, weight: MidasWeight::Unrestricted,
///         degree: None, releases,
///     }],
/// })?;
/// assert_eq!(fit.forecast_periods, [5]);
/// assert_eq!(fit.drivers[0].publication_days[4], [50]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn midas(spec: &MidasSpec) -> Result<MidasFit> {
    fit(spec).map_err(|err| map_core_numeric("MIDAS", err))
}
