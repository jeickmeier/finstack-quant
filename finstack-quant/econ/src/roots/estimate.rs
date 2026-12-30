//! Fit one observed or simulated path under the requested root-test specification.
//!
//! Lag candidates share an estimation sample. The chosen fit records its first usable
//! observation separately so output dates reflect the selected order and any seasonal
//! differencing.

use super::spec::*;
use crate::{
    AdfRegression, AdfSpec, HacKernel, KpssRegression, KpssSpec, adf, kpss,
    regression::linear::negligible_residual, scale::scaled_levels, series::correlogram::long_run,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cos, log, powi, sin},
        stats::LeastSquares,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use std::f64::consts::TAU;
use std::ops::Range;

pub(super) struct Estimate {
    pub stats: Vec<(String, f64, RootTail)>,
    pub first: usize,
    pub lags: usize,
    pub lag_scores: Vec<f64>,
    pub breaks: Vec<usize>,
    pub frequency: Option<usize>,
}

impl Estimate {
    fn add(&mut self, name: &str, value: f64, tail: RootTail) -> Result<()> {
        crate::ensure_finite_computation(value, "unresolved unit-root statistic")?;
        self.stats.push((name.to_string(), value, tail));
        Ok(())
    }
}

fn squares(y: &[f64]) -> Result<f64> {
    neumaier_sum(y.iter().map(|x| x * x))
}

fn differences(y: &[f64], lag: usize) -> Vec<f64> {
    y[lag..].iter().zip(y).map(|(a, b)| a - b).collect()
}

fn solve(y: &[f64], columns: &[Vec<f64>], intercept: bool) -> Result<LeastSquares> {
    let mut x = Vec::with_capacity(columns.len() * y.len());
    for t in 0..y.len() {
        x.extend(columns.iter().map(|c| c[t]));
    }
    let fit = LeastSquares::fit(&x, columns.len(), y, intercept, None)
        .map_err(|err| crate::map_core_numeric("unit-root regression", err))?;
    if negligible_residual(fit.residuals(), y, intercept) {
        return Err(Error::Validation(
            "unit-root regression needs resolved innovation variance".into(),
        ));
    }
    Ok(fit)
}

fn diagonal(fit: &LeastSquares, index: usize) -> Result<f64> {
    squares(&fit.coefficient_weight_column(index)?)
}

fn t_ratio(fit: &LeastSquares, index: usize) -> Result<f64> {
    let variance = fit.rss()? / fit.residual_dof() as f64;
    crate::ensure_finite_computation(
        fit.coefficients()[index] / (variance * diagonal(fit, index)?).sqrt(),
        "unresolved lagged-level t statistic",
    )
}

// Unaugmented response, level filters and deterministics on aligned rows.
// Lag selection drops the same prefix for every candidate before refitting.
struct Equation {
    response: Vec<f64>,
    columns: Vec<Vec<f64>>,
    intercept: bool,
}

impl Equation {
    fn ordinary(y: &[f64], regression: AdfRegression) -> Self {
        let n = y.len();
        let mut columns = vec![y[..n - 1].to_vec()];
        if regression == AdfRegression::Trend {
            columns.push((1..n).map(|t| t as f64).collect());
        }
        Self {
            response: differences(y, 1),
            columns,
            intercept: regression != AdfRegression::None,
        }
    }

    fn aligned(&self, p: usize, skip: usize, omit: Range<usize>, lagged: &[f64]) -> Vec<Vec<f64>> {
        let mut x: Vec<_> = self
            .columns
            .iter()
            .enumerate()
            .filter(|(j, _)| !omit.contains(j))
            .map(|(_, c)| c[skip..].to_vec())
            .collect();
        for lag in 1..=p {
            x.push(lagged[skip - lag..lagged.len() - lag].to_vec());
        }
        x
    }

    fn fit(&self, p: usize, skip: usize) -> Result<LeastSquares> {
        solve(
            &self.response[skip..],
            &self.aligned(p, skip, 0..0, &self.response),
            self.intercept,
        )
    }

    /// Hold the first response fixed at the maximum lag for all candidates.
    /// Ascending search and strict improvement retain the smallest tied order.
    fn select(&self, spec: &RootSpec) -> Result<(usize, Vec<f64>)> {
        let Some(search) = spec.lag_search else {
            return Ok((spec.lags, Vec::new()));
        };
        let n = (self.response.len() - spec.lags) as f64;
        let penalty = if search == RootLagSearch::Aic {
            2.
        } else {
            log(n)
        };
        let mut scores = Vec::with_capacity(spec.lags + 1);
        let mut best = 0;
        for p in 0..=spec.lags {
            let fit = self.fit(p, spec.lags)?;
            let cost = n * log(fit.rss()? / n) + penalty * fit.n_terms() as f64;
            crate::ensure_finite_computation(cost, "invalid root lag score")?;
            scores.push(cost);
            if cost < scores[best] {
                best = p;
            }
        }
        // Remove the common likelihood offset, including the response scale.
        let minimum = scores[best];
        for score in &mut scores {
            *score -= minimum;
        }
        Ok((best, scores))
    }
}

fn bartlett(y: &[f64], bandwidth: usize) -> Result<f64> {
    let dates: Vec<_> = (0..y.len() as i64).collect();
    let variance = long_run(&dates, &[y], bandwidth, HacKernel::Bartlett, false)?[0][0];
    if variance <= 0. {
        return Err(Error::Validation(
            "a positive Bartlett long-run variance is required".into(),
        ));
    }
    Ok(variance)
}

fn pp(out: &mut Estimate, y: &[f64], spec: &RootSpec) -> Result<()> {
    let equation = Equation::ordinary(y, spec.regression);
    let fit = equation.fit(0, 0)?;
    let index = usize::from(equation.intercept);
    let n = fit.n_obs() as f64;
    let short = fit.rss()? / n;
    let long = bartlett(fit.residuals(), spec.bandwidth.unwrap_or(0))?;
    let scale = n * diagonal(&fit, index)?.sqrt();
    let correction = (long - short) * scale / 2.;
    let tau = (short / long).sqrt() * t_ratio(&fit, index)? - correction / long.sqrt();
    let rho = n * fit.coefficients()[index] - scale * correction;
    out.add("z_tau", tau, RootTail::Left)?;
    out.add("z_rho", rho, RootTail::Left)
}

// Elliott, Rothenberg and Stock (1996). Preserve the first observation
// in the quasi-differenced regression at both local and unit persistence.
fn gls(y: &[f64], trend: bool, rho: f64) -> Result<(Vec<f64>, f64)> {
    let quasi = |x: &[f64]| {
        let mut z = Vec::with_capacity(x.len());
        z.push(x[0]);
        z.extend(x.windows(2).map(|w| w[1] - rho * w[0]));
        z
    };
    let mut z = vec![quasi(&vec![1.; y.len()])];
    if trend {
        z.push(quasi(&(1..=y.len()).map(|t| t as f64).collect::<Vec<_>>()));
    }
    let fit = solve(&quasi(y), &z, false)?;
    let beta = fit.coefficients();
    let slope = beta.get(1).copied().unwrap_or(0.);
    let levels = y
        .iter()
        .enumerate()
        .map(|(t, v)| v - beta[0] - slope * (t + 1) as f64)
        .collect();
    Ok((levels, fit.rss()?))
}

fn efficient(out: &mut Estimate, y: &[f64], spec: &RootSpec) -> Result<()> {
    let trend = spec.regression == AdfRegression::Trend;
    let c = if trend { -13.5 } else { -7. };
    let n = y.len() as f64;
    let rho = 1. + c / n;
    let (z, local_ss) = gls(y, trend, rho)?;
    let equation = Equation::ordinary(&z, AdfRegression::None);
    (out.lags, out.lag_scores) = equation.select(spec)?;
    out.first = out.lags + 1;
    let fit = equation.fit(out.lags, out.lags)?;
    if spec.method == RootMethod::DfGls {
        return out.add("df_gls", t_ratio(&fit, 0)?, RootTail::Left);
    }
    // AR spectral estimate with the effective row count as divisor.
    let persistence = neumaier_sum(fit.coefficients()[1..].iter().copied())?;
    if (1. - persistence).abs() <= 64. * f64::EPSILON {
        return Err(Error::Validation(
            "unresolved AR spectral density at zero".into(),
        ));
    }
    let f0 = fit.rss()? / (fit.n_obs() as f64 * powi(1. - persistence, 2));
    if spec.method == RootMethod::Ers {
        let (_, unit_ss) = gls(y, trend, 1.)?;
        return out.add(
            "point_optimal",
            (local_ss - rho * unit_ss) / f0,
            RootTail::Left,
        );
    }
    let k = squares(&z[..z.len() - 1])? / (n * n);
    let endpoint = powi(z[z.len() - 1], 2) / n;
    let alpha = (endpoint - f0) / (2. * k);
    let msb = (k / f0).sqrt();
    let mpt = (c * c * k + (f64::from(trend) - c) * endpoint) / f0;
    out.add("mz_alpha", alpha, RootTail::Left)?;
    out.add("mz_t", alpha * msb, RootTail::Left)?;
    out.add("msb", msb, RootTail::Left)?;
    out.add("mpt", mpt, RootTail::Left)
}

// Real Fourier basis for the roots of 1-L^s. Each conjugate pair spans
// the same space under a phase rotation, so use a joint F restriction.
fn seasonal(out: &mut Estimate, y: &[f64], spec: &RootSpec, s: usize) -> Result<()> {
    let n = y.len();
    let mut columns = Vec::with_capacity(2 * s);
    for k in 0..=s / 2 {
        let pair = k != 0 && 2 * k != s;
        for sine in [false, true].into_iter().take(1 + usize::from(pair)) {
            let mut column = Vec::with_capacity(n - s);
            for t in s..n {
                column.push(neumaier_sum((1..=s).map(|lag| {
                    let angle = TAU * (k * lag) as f64 / s as f64;
                    y[t - lag] * if sine { sin(angle) } else { cos(angle) }
                }))?);
            }
            columns.push(column);
        }
    }
    if spec.regression == AdfRegression::Trend {
        columns.push((s..n).map(|t| t as f64).collect());
    }
    if spec.seasonal_dummies == Some(true) {
        for j in 1..s {
            columns.push((s..n).map(|t| f64::from(t % s == j)).collect());
        }
    }
    let eq = Equation {
        response: differences(y, s),
        columns,
        intercept: spec.regression != AdfRegression::None,
    };
    (out.lags, out.lag_scores) = eq.select(spec)?;
    let p = out.lags;
    out.first = s + p;
    let full = eq.fit(p, p)?;
    let offset = usize::from(eq.intercept);
    let rss = full.rss()?;
    let joint = |omit: Range<usize>| -> Result<f64> {
        let count = omit.len() as f64;
        let x = eq.aligned(p, p, omit, &eq.response);
        let restricted = if x.is_empty() && !eq.intercept {
            squares(&eq.response[p..])?
        } else {
            solve(&eq.response[p..], &x, eq.intercept)?.rss()?
        };
        Ok((restricted - rss).max(0.) * full.residual_dof() as f64 / (rss * count))
    };
    out.add("t_zero", t_ratio(&full, offset)?, RootTail::Left)?;
    for k in 1..=s / 2 {
        if 2 * k == s {
            out.add("t_nyquist", t_ratio(&full, offset + s - 1)?, RootTail::Left)?;
        } else {
            out.add(
                &format!("f_harmonic_{k}"),
                joint(2 * k - 1..2 * k + 1)?,
                RootTail::Right,
            )?;
        }
    }
    out.add("f_seasonal", joint(1..s)?, RootTail::Right)?;
    out.add("f_all", joint(0..s)?, RootTail::Right)
}

fn shift_columns(n: usize, breaks: &[usize], shift: Option<RootShift>) -> Vec<Vec<f64>> {
    let mut columns = Vec::new();
    for &b in breaks {
        if shift != Some(RootShift::Slope) {
            columns.push((0..n).map(|t| f64::from(t >= b)).collect());
        }
        if shift != Some(RootShift::Level) {
            columns.push((0..n).map(|t| (t + 1).saturating_sub(b) as f64).collect());
        }
    }
    columns
}

// Minimum LM detrends under the unit-root null. The lagged state is
// the accumulated innovation from a regression on differenced terms.
fn lm(y: &[f64], shifts: &[Vec<f64>], p: usize) -> Result<f64> {
    let dy = differences(y, 1);
    let mut columns: Vec<_> = shifts.iter().map(|x| differences(x, 1)).collect();
    let detrend = solve(&dy, &columns, true)?;
    let mut state = NeumaierAccumulator::new();
    let mut lagged = Vec::with_capacity(dy.len());
    for &v in detrend.residuals() {
        lagged.push(state.get_total()?);
        state.add(v)?;
    }
    columns.insert(0, lagged);
    let eq = Equation {
        response: dy,
        columns,
        intercept: true,
    };
    let x = eq.aligned(p, p, 0..0, detrend.residuals());
    let fit = solve(&eq.response[p..], &x, true)?;
    t_ratio(&fit, 1)
}

fn breaks(out: &mut Estimate, y: &[f64], spec: &RootSpec) -> Result<()> {
    let n = y.len();
    let count = spec.break_count();
    let p = out.lags;
    let segment = spec.segment();
    let mut min = f64::INFINITY;
    let mut consider = |dates: &[usize]| -> Result<()> {
        let shifts = shift_columns(n, dates, spec.shift);
        let statistic = if spec.method == RootMethod::MinimumLm {
            lm(y, &shifts, p)?
        } else {
            let mut eq = Equation::ordinary(y, AdfRegression::Trend);
            eq.columns.extend(shifts.iter().map(|x| x[1..].to_vec()));
            t_ratio(&eq.fit(p, p)?, 1)?
        };
        if statistic < min {
            min = statistic;
            out.breaks = dates.to_vec();
        }
        Ok(())
    };
    if count == 0 {
        consider(&[])?;
    } else {
        for first in segment..=n - count * segment {
            if count == 1 {
                consider(&[first])?;
            } else {
                for second in first + segment..=n - segment {
                    consider(&[first, second])?;
                }
            }
        }
    }
    let name = match spec.method {
        RootMethod::MinimumLm => "minimum_lm",
        RootMethod::ZivotAndrews => "zivot_andrews",
        _ => "two_break_adf",
    };
    out.add(name, min, RootTail::Left)
}

fn fourier(out: &mut Estimate, y: &[f64], spec: &RootSpec) -> Result<()> {
    let n = y.len();
    let stationary = spec.method == RootMethod::FourierKpss;
    let low = spec.frequency.unwrap_or(1);
    let mut base = if stationary {
        let mut columns = Vec::new();
        if spec.regression == AdfRegression::Trend {
            columns.push((0..n).map(|t| t as f64).collect());
        }
        Equation {
            response: y.to_vec(),
            columns,
            intercept: true,
        }
    } else {
        Equation::ordinary(y, spec.regression)
    };
    let restricted = base.fit(out.lags, out.lags)?.rss()?;
    let width = base.columns.len();
    let mut best = f64::INFINITY;
    let mut selected = None;
    for k in low..=spec.max_frequency.unwrap_or(low) {
        let start = usize::from(!stationary);
        let angles = (start..n).map(|t| TAU * k as f64 * (t + 1) as f64 / n as f64);
        base.columns.truncate(width);
        base.columns.push(angles.clone().map(sin).collect());
        base.columns.push(angles.map(cos).collect());
        let fit = base.fit(out.lags, out.lags)?;
        let rss = fit.rss()?;
        if rss < best {
            best = rss;
            out.frequency = Some(k);
            selected = Some(fit);
        }
    }
    let fit =
        selected.ok_or_else(|| Error::Computation("no estimable Fourier frequency".into()))?;
    if stationary {
        // The regression already removed all deterministic terms. Reuse the
        // KPSS statistic, calibrating against the complete Fourier search.
        let test = kpss(
            fit.residuals(),
            &KpssSpec {
                regression: KpssRegression::Constant,
                bandwidth: spec.bandwidth.unwrap_or(0),
            },
        )?;
        out.add("fourier_kpss", test.statistic, RootTail::Right)?;
    } else {
        out.add("fourier_adf", t_ratio(&fit, 1)?, RootTail::Left)?;
    }
    let f = (restricted - best).max(0.) * fit.residual_dof() as f64 / (2. * best);
    out.add("f_fourier", f, RootTail::Right)
}

pub(super) fn estimate(levels: &[f64], spec: &RootSpec) -> Result<Estimate> {
    use RootMethod::*;
    let (y, _) = scaled_levels(levels)?;
    let mut out = Estimate {
        stats: Vec::new(),
        first: 1,
        lags: spec.lags,
        lag_scores: Vec::new(),
        breaks: Vec::new(),
        frequency: None,
    };
    if matches!(
        spec.method,
        Adf | ZivotAndrews | TwoBreakAdf | MinimumLm | FourierAdf
    ) {
        if spec.lag_search.is_some() {
            (out.lags, out.lag_scores) = Equation::ordinary(&y, spec.regression).select(spec)?;
        }
        out.first = 1 + out.lags;
    } else if spec.null() == RootNull::Stationarity {
        out.first = 0;
    }
    match spec.method {
        Adf => {
            let test = adf(
                &y,
                &AdfSpec {
                    lags: out.lags,
                    regression: spec.regression,
                },
            )?;
            out.add("adf", test.statistic, RootTail::Left)?;
        }
        Kpss => {
            let regression = if spec.regression == AdfRegression::Trend {
                KpssRegression::Trend
            } else {
                KpssRegression::Constant
            };
            let test = kpss(
                &y,
                &KpssSpec {
                    regression,
                    bandwidth: spec.bandwidth.unwrap_or(0),
                },
            )?;
            out.add("kpss", test.statistic, RootTail::Right)?;
        }
        PhillipsPerron => pp(&mut out, &y, spec)?,
        DfGls | Ers | NgPerron => efficient(&mut out, &y, spec)?,
        Hegy => seasonal(&mut out, &y, spec, spec.season.unwrap_or(1))?,
        ZivotAndrews | TwoBreakAdf | MinimumLm => breaks(&mut out, &y, spec)?,
        FourierAdf | FourierKpss => fourier(&mut out, &y, spec)?,
    }
    Ok(out)
}
