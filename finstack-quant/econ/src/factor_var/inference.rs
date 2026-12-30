//! Conditional kernel sandwiches and rotation-invariant diagnostics.
//!
//! Loading uncertainty conditions on scores and score uncertainty conditions
//! on loadings. A singular density Jacobian can leave an error row unavailable
//! even when the corresponding point estimates are defined.
use super::{
    common::*,
    model::*,
    regression::{Measurement, Regression, alternating},
};
use crate::{HacKernel, series::correlogram::long_run_sum};
use finstack_quant_core::{
    Result,
    math::{
        linalg::{BoundedSvd, SvdOptions},
        random::{Pcg64Rng, path_stream},
    },
};

pub(super) fn errors(
    x: &Mat,
    residuals: &Mat,
    method: Regression,
    lags: usize,
) -> Result<Vec<Option<Vec<f64>>>> {
    let k = x.ncols();
    let dates: Vec<_> = (0..x.nrows() as i64).collect();
    let mut estimates = Vec::new();
    for residual in residuals.column_iter() {
        let mut bread = Mat::zeros(k, k);
        let mut scores = x.clone();
        for (i, &e) in residual.iter().enumerate() {
            let (_, s, d) = method.kernel(e)?;
            let a = x.row(i);
            bread += a.transpose() * a * d;
            let slope = if method.solver == FactorQuantileSolver::Exact {
                if e < 0. {
                    method.probability - 1.
                } else {
                    method.probability
                }
            } else {
                s
            };
            scores.row_mut(i).scale_mut(slope);
        }
        let Some(chol) = bread.cholesky() else {
            estimates.push(None);
            continue;
        };
        let influences = chol.solve(&scores.transpose()).transpose();
        let columns: Vec<&[f64]> = influences.as_slice().chunks_exact(x.nrows()).collect();
        let v = long_run_sum(&dates, &columns, lags, HacKernel::Bartlett, false)?;
        estimates.push(Some(
            (0..k)
                .map(|j| finite(v[j][j].sqrt()))
                .collect::<Result<_>>()?,
        ));
    }
    Ok(estimates)
}

pub(super) fn spanning(scores: &Mat, principal: &Mat) -> Result<(Vec<Option<f64>>, Vec<f64>)> {
    let mut axes = principal.clone();
    for mut column in axes.column_iter_mut() {
        let norm = column.norm();
        column.unscale_mut(norm);
    }
    let cross = axes.transpose() * scores;
    let mut r2 = Vec::new();
    for (j, col) in scores.column_iter().enumerate() {
        let total = col.variance() * col.len() as f64;
        r2.push(if total > f64::EPSILON * col.norm_squared() {
            Some(finite(cross.column(j).norm_squared() / total)?.clamp(0., 1.))
        } else {
            None
        });
    }
    let svd = BoundedSvd::compute(cross / (scores.nrows() as f64).sqrt(), SvdOptions::thin())?;
    Ok((r2, svd.singular_values().to_vec()))
}

fn projector(loadings: &Mat) -> Result<Mat> {
    let gram = loadings.transpose() * loadings;
    Ok(loadings
        * gram
            .cholesky()
            .ok_or_else(failed)?
            .solve(&loadings.transpose()))
}

pub(super) fn block(
    spec: &QuantileFactorsSpec,
    x: &Mat,
    shared: &Mat,
    original: &[QuantileFactorSlice],
    settings: &FactorBlockTest,
) -> Result<LoadingSubspaceTest> {
    let n = x.nrows();
    let contrast = projector(&matrix(&original[0].loadings))?
        - projector(&matrix(&original[original.len() - 1].loadings))?;
    let statistic = finite(contrast.norm_squared())?;
    let mut bootstrap = Vec::with_capacity(settings.replications);
    for b in 0..settings.replications {
        let mut rng = Pcg64Rng::new(u64::from(settings.seed), path_stream(b as u64));
        let mut selected = Vec::with_capacity(n);
        while selected.len() < n {
            let start = rng.index(n);
            for j in 0..settings.block_length.min(n - selected.len()) {
                selected.push((start + j) % n);
            }
        }
        let sample = x.select_rows(&selected);
        let controls = Mat::from_fn(shared.nrows(), shared.ncols(), |i, j| {
            shared[(i / n * n + selected[i % n], j)]
        });
        let start = principal(&sample, spec.panel.rank)?;
        let z = Mat::zeros(n, 0);
        let refit = |probability| -> Result<Mat> {
            let settings = Regression {
                probability,
                solver: spec.solver,
                bandwidth: spec.bandwidth,
                iterations: spec.iterations,
                tolerance: spec.tolerance,
            };
            let Measurement { l, converged, .. } =
                alternating(&sample, &start, &z, &controls, settings)?;
            if !converged {
                return Err(invalid("a loading test bootstrap fit did not converge"));
            }
            projector(&l)
        };
        let delta = refit(spec.quantiles[0])?
            - refit(spec.quantiles[spec.quantiles.len() - 1])?
            - &contrast;
        bootstrap.push(finite(delta.norm_squared())?);
    }
    let hits = bootstrap.iter().filter(|&&s| s >= statistic).count();
    Ok(LoadingSubspaceTest {
        statistic,
        p_value: (hits + 1) as f64 / (bootstrap.len() + 1) as f64,
        bootstrap,
    })
}
