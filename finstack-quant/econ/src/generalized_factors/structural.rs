//! Common-level Johansen analysis and fixed-order FHLZ singular block VAR.
//!
//! Keep the column order chosen for the cointegration system separate from
//! the full panel order used to report common dynamics.
use super::{
    GeneralizedFactorsSpec, SingularBlockVar,
    projection::{block, eig},
    spectral::tolerance,
};
use crate::{
    JohansenTest, PcaSpec, VarSpec, check_work, check_workspace, ensure_finite_computation,
    johansen, pca,
    series::var::{companion_eigenvalues, responses},
};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::{DMatrix, DVector};

pub(super) fn cointegration(
    spec: &GeneralizedFactorsSpec,
    common: &[Vec<f64>],
) -> Result<Option<JohansenTest>> {
    let Some(system) = &spec.cointegration else {
        return Ok(None);
    };
    let columns = system
        .names
        .iter()
        .map(|label| {
            spec.names
                .iter()
                .position(|name| name == label)
                .ok_or_else(|| Error::Validation(format!("unknown common series {label}")))
        })
        .collect::<Result<Vec<_>>>()?;
    let panel = common
        .iter()
        .flat_map(|row| columns.iter().map(move |&j| row[j]))
        .collect::<Vec<_>>();
    johansen(&panel, system).map(Some)
}

pub(super) fn preflight(spec: &GeneralizedFactorsSpec, lags: usize) -> Result<()> {
    if lags == 0 || lags > spec.bandwidth {
        return Err(Error::Validation(
            "block VAR needs positive lags up to the spectral bandwidth".into(),
        ));
    }
    let n = spec
        .local_window
        .unwrap_or(spec.values.len() - usize::from(spec.integrated));
    if n.saturating_sub(lags) <= spec.rank {
        return Err(Error::Validation(
            "insufficient filtered observations for structural shocks".into(),
        ));
    }
    let p = spec.names.len();
    let width = p.saturating_mul(lags);
    let pp = p.saturating_mul(p);
    let response = (spec.horizon + 1).saturating_mul(pp);
    check_work(
        width
            .saturating_pow(3)
            .saturating_add(response.saturating_mul(width))
            .saturating_add(n.saturating_mul(width).saturating_mul(p)),
        "singular block VAR",
    )?;
    check_workspace(
        width
            .saturating_pow(2)
            .saturating_mul(16)
            .saturating_add(response.saturating_mul(4))
            .saturating_add(n.saturating_mul(p).saturating_mul(24)),
    )
}

// Each block uses q+1 series in input order. The final short block borrows
// columns cyclically from the first block but assigns only its own equations.
fn dynamics(
    spec: &GeneralizedFactorsSpec,
    lags: usize,
    common: &[DMatrix<f64>],
) -> Result<(Vec<Vec<usize>>, DMatrix<f64>)> {
    let p = spec.names.len();
    let width = spec.rank + 1;
    let mut blocks = Vec::new();
    let mut beta = DMatrix::zeros(p, p * lags);
    for first in (0..p).step_by(width) {
        let columns = (0..width).map(|j| (first + j) % p).collect::<Vec<_>>();
        let active = (0..lags)
            .flat_map(|lag| columns.iter().map(move |&j| lag * p + j))
            .collect::<Vec<_>>();
        let (values, basis) = eig(block(common, &active))?;
        if values[active.len() - 1] <= tolerance(values[0], active.len()) {
            return Err(Error::Validation(
                "singular block Yule-Walker design".into(),
            ));
        }
        let cross = DMatrix::from_fn((p - first).min(width), active.len(), |i, k| {
            let j = active[k];
            common[j / p + 1][(first + i, j % p)]
        });
        let mut rotated = cross * &basis;
        for (k, &eigenvalue) in values.iter().enumerate() {
            rotated.column_mut(k).unscale_mut(eigenvalue);
        }
        let slopes = rotated * basis.transpose();
        for (i, row) in slopes.row_iter().enumerate() {
            for (j, &index) in active.iter().enumerate() {
                beta[(first + i, index)] =
                    ensure_finite_computation(row[j], "block VAR coefficient overflow")?;
            }
        }
        blocks.push(columns);
    }
    Ok((blocks, beta))
}

pub(super) fn block_var(
    spec: &GeneralizedFactorsSpec,
    lags: usize,
    common: &[DMatrix<f64>],
    scales: &[f64],
    x: &[DVector<f64>],
) -> Result<SingularBlockVar> {
    let p = spec.names.len();
    let q = spec.rank;
    let (blocks, beta) = dynamics(spec, lags, common)?;
    let mut companion = DMatrix::zeros(p * lags, p * lags);
    companion.rows_mut(0, p).copy_from(&beta);
    let spectral_radius = companion_eigenvalues(companion, p)?;

    // Apply the common autoregression to actual observations, substituting
    // one-sided estimates only for unreleased values. Estimate a single
    // shock rotation jointly across blocks, preserving cross-block dependence.
    let mut filtered = Vec::with_capacity((x.len() - lags) * p);
    for t in lags..x.len() {
        for i in 0..p {
            let innovations = (0..p * lags).map(|k| -beta[(i, k)] * x[t - 1 - k / p][k % p]);
            filtered.push(neumaier_sum(std::iter::once(x[t][i]).chain(innovations))?);
        }
    }
    let factors = pca(
        &filtered,
        &PcaSpec {
            names: spec.names.clone(),
            standardize: false,
            components: Some(q),
            threshold: None,
        },
    )?;
    let retained_share = neumaier_sum(factors.explained_variance.iter().copied())?;
    let mut shocks = factors.scores;
    let mut impact = DMatrix::zeros(p, p);
    for j in 0..q {
        let sd = factors.eigenvalues[j].sqrt();
        if sd <= 0. {
            return Err(Error::Validation(
                "structural shock variance vanished".into(),
            ));
        }
        for row in &mut shocks {
            row[j] = ensure_finite_computation(row[j] / sd, "invalid principal shock")?;
        }
        for i in 0..p {
            impact[(i, j)] = factors.loadings[i][j] * sd;
        }
    }
    let order = VarSpec {
        names: spec.names.clone(),
        lags,
        intercept: false,
        horizon: spec.horizon,
    };
    let slopes = beta
        .row_iter()
        .flat_map(|row| row.iter().copied().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    // The stage 9 response kernel takes a square impact matrix. The final
    // p−q columns are exactly zero and do not represent additional shocks.
    let path = responses(&slopes, &impact, &order)?;
    let mut responses = Vec::with_capacity(spec.horizon + 1);
    for h in path.chunks_exact(p * p) {
        responses.push(
            h.chunks_exact(p)
                .enumerate()
                .map(|(i, row)| {
                    row[..q]
                        .iter()
                        .map(|x| {
                            ensure_finite_computation(*x * scales[i], "block response overflow")
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?,
        );
    }
    let coefficients = slopes
        .chunks_exact(p * lags)
        .enumerate()
        .map(|(i, row)| {
            row.iter()
                .enumerate()
                .map(|(j, &x)| {
                    ensure_finite_computation(
                        x * (scales[i] / scales[j % p]),
                        "block slope overflow",
                    )
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(SingularBlockVar {
        blocks,
        coefficients,
        shocks,
        responses,
        spectral_radius,
        retained_share,
    })
}
