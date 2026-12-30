//! Common loading spaces, defactored autoregression and PANIC recumulation.
//!
//! Extract common directions from changes. PANIC recumulates the separated
//! components for individual root tests. Moon–Perron uses defactored variation
//! and a Bartlett correction in the pooled statistic.

use super::{
    PanelRootSpec,
    estimation::{Raw, average, invalid},
    statistics::{combine, difference},
};
use crate::{
    AdfRegression, AdfSpec, adf, ensure_finite_computation, map_core_numeric,
    series::correlogram::bartlett_hac,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{BoundedSvd, RankCutoff, SvdOptions},
        summation::scaled_dot,
    },
};
use nalgebra::DMatrix;

const RANK: RankCutoff = RankCutoff::MaxDimEps { factor: 8.0 };

fn decompose(matrix: DMatrix<f64>) -> Result<BoundedSvd> {
    BoundedSvd::compute(
        matrix,
        SvdOptions {
            compute_u: false,
            ..SvdOptions::thin()
        },
    )
    .map_err(|err| map_core_numeric("panel loading decomposition", err))
}

fn right_vectors(svd: &BoundedSvd) -> Result<&DMatrix<f64>> {
    svd.v_t()
        .ok_or_else(|| Error::Internal("missing right loading vectors".into()))
}

// Store the rectangular innovation root transposed so each series has
// one contiguous column of shock loadings for every simulation.
// This permits more units than observations without diagonal perturbations.
pub(super) fn innovation_loadings(levels: &[Vec<f64>], factors: usize) -> Result<DMatrix<f64>> {
    let m = levels[0].len() - 1;
    let mut changes = DMatrix::zeros(m, levels.len());
    for (i, series) in levels.iter().enumerate() {
        let delta = difference(series);
        let drift = average(&delta)?;
        for (entry, v) in changes.column_mut(i).iter_mut().zip(delta) {
            *entry = v - drift;
        }
    }
    let svd = decompose(changes.clone())?;
    let rank = svd.rank(RANK);
    if rank < 2 || rank <= factors {
        return Err(invalid(
            "dependent null requires at least two innovation directions and residual variation",
        ));
    }
    // For wide panels the transposed data already supply a thin root.
    // Otherwise use a symmetric root, invariant to singular-vector signs.
    if levels.len() >= m {
        return Ok(changes / (m as f64).sqrt());
    }
    let vectors = right_vectors(&svd)?.rows(0, rank);
    let weighted = DMatrix::from_fn(levels.len(), rank, |i, j| {
        vectors[(j, i)] * svd.singular_values()[j] / (m as f64).sqrt()
    });
    Ok(weighted * vectors)
}

fn loadings(matrix: &DMatrix<f64>, k: usize) -> Result<DMatrix<f64>> {
    let svd = decompose(matrix.clone())?;
    if svd.rank(RANK) <= k {
        return Err(invalid(
            "panel factor count must leave idiosyncratic variation",
        ));
    }
    let s = svd.singular_values();
    if (0..k).any(|j| s[j] - s[j + 1] <= svd.cutoff(RANK)) {
        return Err(invalid(
            "panel loading directions are unidentified at tied singular values",
        ));
    }
    let mut out = right_vectors(&svd)?.rows(0, k).transpose();
    for mut column in out.column_iter_mut() {
        let index = column.iamax();
        if column[index] < 0.0 {
            column *= -1.0;
        }
    }
    Ok(out)
}

fn rows(matrix: &DMatrix<f64>) -> Vec<Vec<f64>> {
    matrix
        .row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

fn project(matrix: &DMatrix<f64>, directions: &DMatrix<f64>) -> DMatrix<f64> {
    matrix - (matrix * directions) * directions.transpose()
}

fn recumulate(changes: &DMatrix<f64>) -> Vec<Vec<f64>> {
    changes
        .column_iter()
        .map(|column| {
            let mut sum = 0.0;
            column
                .iter()
                .map(|value| {
                    sum += value;
                    sum
                })
                .collect()
        })
        .collect()
}

// Fixed intercepts vanish on differencing. Centering these increments
// would spuriously turn each recumulated idiosyncratic series into a bridge.
pub(super) fn panic_panel(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<Raw> {
    let n = levels.len();
    let m = levels[0].len() - 1;
    let changes = DMatrix::from_fn(m, n, |t, i| levels[i][t + 1] - levels[i][t]);
    let directions = loadings(&changes, spec.factors)?;
    let residuals = project(&changes, &directions);
    for (raw, resid) in changes.column_iter().zip(residuals.column_iter()) {
        if resid.norm() <= 8.0 * f64::EPSILON * m.max(n) as f64 * raw.norm() {
            return Err(invalid("PANIC requires identified residuals for each unit"));
        }
    }
    let mut out = combine(
        &recumulate(&residuals),
        AdfRegression::None,
        spec.lags,
        true,
    )?;
    out.statistic = (out.statistic - 2.0 * n as f64) / (4.0 * n as f64).sqrt();
    let scores = recumulate(&(changes * &directions));
    for factor in scores {
        let terms = AdfSpec {
            lags: spec.lags,
            regression: AdfRegression::Constant,
        };
        out.factor_tests.push(adf(&factor, &terms)?);
    }
    out.loadings = rows(&directions);
    Ok(out)
}

// Moon–Perron model B. The intercept is estimated separately on the
// lagged and contemporaneous blocks. The loading space is estimated from
// pooled regression residuals, not first differences as in PANIC.
pub(super) fn moon_perron(spec: &PanelRootSpec, levels: &[Vec<f64>]) -> Result<Raw> {
    let n = levels.len();
    let m = levels[0].len() - 1;
    let mut lag = DMatrix::zeros(m, n);
    let mut current = DMatrix::zeros(m, n);
    for (i, series) in levels.iter().enumerate() {
        let a = average(&series[..m])?;
        let b = average(&series[1..])?;
        for t in 0..m {
            lag[(t, i)] = series[t] - a;
            current[(t, i)] = series[t + 1] - b;
        }
    }
    let support = scaled_dot(lag.as_slice(), lag.as_slice())?;
    if support <= 0.0 {
        return Err(invalid("Moon–Perron needs varying lagged levels"));
    }
    let rho = scaled_dot(lag.as_slice(), current.as_slice())? / support;
    let pilot = &current - &lag * rho;
    let directions = loadings(&pilot, spec.factors)?;
    let x = project(&lag, &directions);
    let d = scaled_dot(x.as_slice(), x.as_slice())?;
    if d.sqrt() <= 8.0 * f64::EPSILON * m.max(n) as f64 * support.sqrt() {
        return Err(invalid("Moon–Perron lagged levels are absorbed by factors"));
    }
    let residuals = project(&pilot, &directions);
    let dates: Vec<_> = (0..m as i64).collect();
    let mut omega = Vec::with_capacity(n);
    let mut variances = Vec::with_capacity(n);
    for column in residuals.column_iter() {
        let e = column.as_slice();
        variances.push(scaled_dot(e, e)? / m as f64);
        omega.push(bartlett_hac(&dates, spec.lags + 1, e, None, false)?[0][0]);
    }
    let sigma2 = average(&variances)?;
    let omega2 = average(&omega)?;
    let phi4 = scaled_dot(&omega, &omega)? / n as f64;
    if omega2 <= 0.0 || phi4 <= 0.0 {
        return Err(invalid("zero Moon–Perron long-run variance"));
    }
    // For incidental intercepts psi = -sigma^2/2, K_a = 3 and K_b = 2.
    let shift =
        (scaled_dot(x.as_slice(), current.as_slice())? - d + 0.5 * (n * m) as f64 * sigma2) / d;
    let ta = (n as f64).sqrt() * m as f64 * shift * omega2 / (3.0 * phi4).sqrt();
    let tb = shift * (d * 2.0 * omega2 / phi4).sqrt();
    Ok(Raw {
        statistic: tb,
        moon_perron_ta: Some(ensure_finite_computation(ta, "Moon–Perron t-a overflow")?),
        loadings: rows(&directions),
        ..Raw::default()
    })
}
