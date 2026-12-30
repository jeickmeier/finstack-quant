//! Pooled, mean-group, cross-sectionally augmented and stationarity statistics.
//!
//! Use the same transformation for the observed panel and each simulated
//! panel. Individual statistics remain in unit order for combinations and
//! cross-sectional augmentation. Pooled scores have no unit decomposition.

use super::{
    PanelRootMethod, PanelRootSpec,
    estimation::{Raw, average, invalid},
    factors,
};
use crate::{
    AdfRegression, AdfSpec, KpssRegression, KpssSpec, adf, ensure_finite_computation, kpss,
    regression::linear::negligible_residual,
};
use finstack_quant_core::{
    Result,
    math::{
        elementary,
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};

pub(super) fn difference(x: &[f64]) -> Vec<f64> {
    x.windows(2).map(|w| w[1] - w[0]).collect()
}

pub(super) fn compute(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<Raw> {
    use PanelRootMethod::*;
    let out = match spec.method {
        Ips | Fisher => combine(levels, spec.regression, spec.lags, spec.method == Fisher)?,
        Cips => cips(spec, levels)?,
        Hadri => {
            let test = KpssSpec {
                bandwidth: spec.lags,
                regression: if spec.regression == AdfRegression::Trend {
                    KpssRegression::Trend
                } else {
                    KpssRegression::Constant
                },
            };
            let values = levels
                .iter()
                .map(|x| Ok(kpss(x, &test)?.statistic))
                .collect::<Result<Vec<_>>>()?;
            Raw {
                statistic: average(&values)?,
                unit_statistics: values,
                ..Raw::default()
            }
        }
        Llc => Raw {
            statistic: llc(spec, levels)?,
            ..Raw::default()
        },
        Breitung => Raw {
            statistic: breitung(spec, levels)?,
            ..Raw::default()
        },
        MoonPerron => factors::moon_perron(spec, levels)?,
        Panic => factors::panic_panel(spec, levels)?,
    };
    ensure_finite_computation(out.statistic, "panel root statistic is not finite")?;
    Ok(out)
}

pub(super) fn combine(
    levels: &[Vec<f64>],
    regression: AdfRegression,
    lags: usize,
    fisher: bool,
) -> Result<Raw> {
    let mut unit_statistics = Vec::with_capacity(levels.len());
    let mut logs = Vec::new();
    for series in levels {
        let fit = adf(series, &AdfSpec { regression, lags })?;
        unit_statistics.push(fit.statistic);
        if fisher {
            if fit.p_value <= 0.0 {
                return Err(invalid(
                    "unresolved individual MacKinnon probability in Fisher combination",
                ));
            }
            logs.push(elementary::log(fit.p_value));
        }
    }
    let statistic = if fisher {
        -2.0 * neumaier_sum(logs)?
    } else {
        average(&unit_statistics)?
    };
    Ok(Raw {
        statistic,
        unit_statistics,
        ..Raw::default()
    })
}

fn cips(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<Raw> {
    let p = spec.lags;
    let m = spec.periods.len() - p - 1;
    let trend = spec.regression == AdfRegression::Trend;
    let k = 3 + 2 * p + usize::from(trend);
    let means = (0..spec.periods.len())
        .map(|j| Ok(neumaier_sum(levels.iter().map(|x| x[j]))? / levels.len() as f64))
        .collect::<Result<Vec<_>>>()?;
    let common = difference(&means);
    let mut unit_statistics = Vec::with_capacity(levels.len());
    for series in levels {
        let delta = difference(series);
        let mut x = Vec::with_capacity(m * k);
        for j in p..delta.len() {
            x.push(series[j]);
            x.push(means[j]);
            x.extend(common[j - p..=j].iter().rev());
            x.extend(delta[j - p..j].iter().rev());
            if trend {
                x.push((j + 1) as f64);
            }
        }
        let fit = LeastSquares::fit(&x, k, &delta[p..], true, None)?;
        if negligible_residual(fit.residuals(), &delta[p..], true) {
            return Err(invalid(
                "CIPS needs positive residual variance in each unit",
            ));
        }
        let weights = fit.coefficient_weights()?;
        let leverage = &weights[m..2 * m];
        let se = (scaled_dot(leverage, leverage)? * fit.rss()? / (m - k - 1) as f64).sqrt();
        unit_statistics.push(ensure_finite_computation(
            fit.coefficients()[1] / se,
            "unresolved cross-sectionally augmented ADF",
        )?);
    }
    Ok(Raw {
        statistic: average(&unit_statistics)?,
        unit_statistics,
        ..Raw::default()
    })
}

// Frisch–Waugh residuals for two responses with the same augmentation.
// Under the Breitung intercept model the initial observation is removed
// before projection rather than using an unrestricted intercept.
fn partial(
    series: &[f64],
    p: usize,
    regression: AdfRegression,
    breitung: bool,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let delta = difference(series);
    let origin = if breitung && regression == AdfRegression::Constant {
        series[p]
    } else {
        0.0
    };
    let lag: Vec<_> = series[p..delta.len()].iter().map(|x| x - origin).collect();
    let trend = regression == AdfRegression::Trend;
    let intercept = !breitung && regression != AdfRegression::None;
    let k = p + usize::from(trend);
    if k == 0 {
        let residual = |values: &[f64]| -> Result<Vec<f64>> {
            let offset = if intercept { average(values)? } else { 0.0 };
            Ok(values.iter().map(|x| x - offset).collect())
        };
        return Ok((residual(&delta[p..])?, residual(&lag)?));
    }
    let mut design = Vec::with_capacity(k * lag.len());
    for j in p..delta.len() {
        design.extend(delta[j - p..j].iter().rev());
        if trend {
            design.push((j + 1) as f64);
        }
    }
    let residual = |values: &[f64]| -> Result<Vec<f64>> {
        let fit = LeastSquares::fit(&design, k, values, intercept, None)?;
        if negligible_residual(fit.residuals(), values, intercept) {
            return Err(invalid("panel lag regression leaves no variation"));
        }
        Ok(fit.residuals().to_vec())
    };
    Ok((residual(&delta[p..])?, residual(&lag)?))
}

fn llc(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<f64> {
    let mut changes = Vec::new();
    let mut lags = Vec::new();
    for series in levels {
        let (d, x) = partial(series, spec.lags, spec.regression, false)?;
        let fit = LeastSquares::fit(&x, 1, &d, false, None)?;
        if negligible_residual(fit.residuals(), &d, false) {
            return Err(invalid("LLC needs positive unit residual variances"));
        }
        let sd = (fit.rss()? / x.len() as f64).sqrt();
        changes.extend(d.iter().map(|e| e / sd));
        lags.extend(x.iter().map(|e| e / sd));
    }
    let fit = LeastSquares::fit(&lags, 1, &changes, false, None)?;
    // The basic LLC t uses divisor N times the common usable time count.
    let se = (fit.rss()? / lags.len() as f64 / scaled_dot(&lags, &lags)?).sqrt();
    Ok(fit.coefficients()[0] / se)
}

fn trend_transform(series: &[f64], p: usize) -> Result<(Vec<f64>, Vec<f64>, f64)> {
    let changes = difference(series);
    let m = changes.len() - p;
    let mut filtered = changes[p..].to_vec();
    if p > 0 {
        let design: Vec<f64> = (p..changes.len())
            .flat_map(|i| changes[i - p..i].iter().rev().copied())
            .collect();
        let fit = LeastSquares::fit(&design, p, &filtered, true, None)?;
        if negligible_residual(fit.residuals(), &filtered, true) {
            return Err(invalid("Breitung prewhitening leaves no variation"));
        }
        filtered.copy_from_slice(fit.residuals());
    }
    let drift = average(&filtered)?;
    for x in &mut filtered {
        *x -= drift;
    }
    let variance = scaled_dot(&filtered, &filtered)? / (m - 1) as f64;
    // The recumulated, centered prewhitened changes are the filtered
    // levels net of initial value and endpoint-implied linear trend.
    let mut lag = Vec::with_capacity(m - 1);
    let mut level = 0.0;
    for &change in &filtered[..m - 1] {
        lag.push(level);
        level += change;
    }
    let mut future = filtered[m - 1];
    for i in (0..m - 1).rev() {
        let remaining = (m - i - 1) as f64;
        let current = filtered[i];
        filtered[i] = (remaining / (remaining + 1.0)).sqrt() * (current - future / remaining);
        future += current;
    }
    filtered.pop();
    Ok((filtered, lag, variance))
}

fn breitung(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<f64> {
    let mut scores = Vec::new();
    let mut information = Vec::new();
    for series in levels {
        let (d, x, variance) = if spec.regression == AdfRegression::Trend {
            trend_transform(series, spec.lags)?
        } else {
            let (d, x) = partial(series, spec.lags, spec.regression, true)?;
            let variance = scaled_dot(&d, &d)? / (d.len() - 1) as f64;
            (d, x, variance)
        };
        if variance <= 0.0 {
            return Err(invalid("Breitung needs positive innovation variance"));
        }
        scores.push(scaled_dot(&d, &x)? / variance);
        information.push(scaled_dot(&x, &x)? / variance);
    }
    let scale = neumaier_sum(information)?.sqrt();
    if scale <= 0.0 {
        return Err(invalid("Breitung transformed levels have zero information"));
    }
    Ok(neumaier_sum(scores)? / scale)
}
