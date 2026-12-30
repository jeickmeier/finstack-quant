//! External instrument identification and Fieller inversion conditional on the lag polynomial.
//! Normalize the instrument covariance direction at the target response.
//! Confidence sets are ratios per unit impact even though the impulse
//! paths themselves use standard-deviation shocks.
//! See Montiel Olea, Stock and Watson (2021), section 4.

use super::{
    ProxyDiagnostics,
    estimate::{Model, invalid},
    system::complete,
};
use crate::{
    AndersonRubinComponent, HacKernel, check_finite, check_work, check_workspace,
    instruments::quadratic, normal_critical, series::correlogram::long_run,
};
use finstack_quant_core::{
    Result,
    math::{special_functions::chi_squared_survival, stats::mean},
};
use nalgebra::{DMatrix, DVector};

fn center(values: &[f64]) -> Result<Vec<f64>> {
    let average = mean(values)?.ok_or_else(|| invalid("empty proxy input"))?;
    Ok(values.iter().map(|v| v - average).collect())
}

pub(super) fn identify_proxy(
    m: &Model,
    instrument: &[f64],
    target: usize,
    level: f64,
) -> Result<(DMatrix<f64>, ProxyDiagnostics)> {
    let k = m.k;
    let critical = normal_critical(level)?;
    let residuals = m
        .input
        .innovations
        .as_deref()
        .ok_or_else(|| invalid("a proxy requires aligned innovations"))?;
    let n = instrument.len();
    if target >= k || n < 3 || n != residuals.len() / k {
        return Err(invalid(
            "need a target series and at least three paired residual and proxy rows",
        ));
    }
    check_work(n.saturating_mul(k * k), "proxy score covariance")?;
    check_workspace(n.saturating_mul(k + 1).saturating_mul(8))?;
    check_finite(instrument)?;
    let mut z = center(instrument)?;
    let scale = crate::max_abs(&z);
    if scale == 0. {
        return Err(invalid("constant proxy instrument"));
    }
    z.iter_mut().for_each(|v| *v /= scale);
    let mut scores = Vec::with_capacity(k);
    let mut gamma = DVector::zeros(k);
    for j in 0..k {
        let series: Vec<_> = residuals.chunks_exact(k).map(|r| r[j]).collect();
        let mut column = center(&series)?;
        for (x, proxy) in column.iter_mut().zip(&z) {
            *x *= proxy;
        }
        gamma[j] = mean(&column)?.ok_or_else(|| invalid("missing proxy score"))?;
        scores.push(column);
    }
    let dates: Vec<_> = (0..n as i64).collect();
    let columns: Vec<_> = scores.iter().map(Vec::as_slice).collect();
    let covariance = long_run(&dates, &columns, 0, HacKernel::Bartlett, true)?;
    let v = DMatrix::from_fn(k, k, |i, j| covariance[i][j] / n as f64);
    let denom = gamma[target];
    if denom.abs() <= 64. * f64::EPSILON * crate::max_abs(&scores[target]) {
        return Err(invalid("zero proxy normalization on the target response"));
    }
    let direction = m
        .chol
        .solve_lower_triangular(&gamma)
        .ok_or_else(|| invalid("unresolved proxy transformation"))?
        * denom.signum();
    let impact = &m.chol * complete(direction, target)?;
    let variance = v[(target, target)];
    let relevance = if variance > 0. {
        Some(crate::ensure_finite_computation(
            denom * denom / variance,
            "nonfinite proxy relevance",
        )?)
    } else {
        None
    };
    let p_value = relevance.map(|t| chi_squared_survival(t, 1)).transpose()?;
    let cut = critical * critical;
    let a = denom * denom - cut * variance;
    let mut sets = Vec::with_capacity(k * m.ma.len());
    for (h, ma) in m.ma.iter().enumerate() {
        let numerators = ma * &gamma;
        let cross = ma * &v;
        let propagated = &cross * ma.transpose();
        for i in 0..k {
            if h == 0 && i == target {
                sets.push(vec![AndersonRubinComponent {
                    lower: Some(1.),
                    upper: Some(1.),
                    lower_truncated: false,
                    upper_truncated: false,
                }]);
                continue;
            }
            let b = cut * cross[(i, target)] - numerators[i] * denom;
            let c = numerators[i] * numerators[i] - cut * propagated[(i, i)];
            let scale = a.abs().max(b.abs()).max(c.abs());
            check_finite(&[a, b, c])?;
            let scale = if scale > 0. { scale } else { 1. };
            sets.push(quadratic(a / scale, b / scale, c / scale, 1.)?);
        }
    }
    Ok((
        impact,
        ProxyDiagnostics {
            target,
            relevance,
            p_value,
            weak: a <= 0.,
            level,
            sets,
        },
    ))
}
