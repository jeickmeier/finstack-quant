//! Joint specification tests on the same standardized coordinates as the likelihood.
//!
//! The Brant contrasts compare ordered binary splits. The multinomial
//! comparison keeps only coefficients shared after removing an alternative.
//! A singular contrast covariance can leave the main fit usable.

use super::{
    ChoiceDiagnostic, ChoiceModel,
    likelihood::{Fit, estimate},
};
use crate::regression::inference::quadratic;
use finstack_quant_core::{
    Result,
    math::{linalg::rows_of, special_functions::chi_squared_survival},
};
use nalgebra::{DMatrix, DVector};

fn diagnostic(
    test: &str,
    difference: DVector<f64>,
    covariance: DMatrix<f64>,
) -> Result<ChoiceDiagnostic> {
    let df = difference.len();
    let symmetric = (&covariance + covariance.transpose()) * 0.5;
    let statistic = quadratic(difference.as_slice(), &rows_of(&symmetric))?;
    let p_value = statistic.map(|v| chi_squared_survival(v, df)).transpose()?;
    Ok(ChoiceDiagnostic {
        test: test.into(),
        df,
        statistic,
        p_value,
        unavailable: statistic
            .is_none()
            .then(|| "contrast covariance is singular or indefinite".into()),
    })
}

pub(super) fn brant(c: usize, x: &[Vec<f64>], y: &[usize]) -> Result<ChoiceDiagnostic> {
    let p = x[0].len();
    let width = p + 1;
    let splits = (0..c - 1)
        .map(|cut| {
            let response = y
                .iter()
                .map(|&code| usize::from(code > cut))
                .collect::<Vec<_>>();
            estimate(ChoiceModel::BinaryLogit, 2, x, &response)
        })
        .collect::<Result<Vec<_>>>()?;
    let design = DMatrix::from_fn(x.len(), width, |i, j| if j == 0 { 1. } else { x[i][j - 1] });
    let d = width * splits.len();
    let mut covariance = DMatrix::zeros(d, d);
    let mut beta = DVector::zeros(d);
    for (i, left) in splits.iter().enumerate() {
        beta.rows_mut(i * width, width).copy_from(&left.beta);
        for (j, right) in splits.iter().enumerate().skip(i) {
            // Nested responses imply Cov(1[Y>i], 1[Y>j]) = P(Y>j) P(Y<=i), i<=j.
            let weighted = DMatrix::from_fn(x.len(), width, |k, t| {
                design[(k, t)] * left.probabilities[0][k] * right.probabilities[1][k]
            });
            let block = &left.covariance * (design.transpose() * weighted) * &right.covariance;
            covariance
                .view_mut((i * width, j * width), (width, width))
                .copy_from(&block);
            covariance
                .view_mut((j * width, i * width), (width, width))
                .copy_from(&block.transpose());
        }
    }
    let mut contrast = DMatrix::zeros((c - 2) * p, d);
    for i in 0..contrast.nrows() {
        contrast[(i, i % p + 1)] = -1.;
        contrast[(i, (i / p + 1) * width + i % p + 1)] = 1.;
    }
    diagnostic(
        "brant",
        &contrast * beta,
        &contrast * covariance * contrast.transpose(),
    )
}

pub(super) fn hausman(
    fit: &Fit,
    omit: usize,
    x: &[Vec<f64>],
    y: &[usize],
) -> Result<ChoiceDiagnostic> {
    let c = fit.probabilities.len();
    let width = x[0].len() + 1;
    let mut sub_x = Vec::new();
    let mut sub_y = Vec::new();
    for (row, &code) in x.iter().zip(y) {
        if code != omit {
            sub_x.push(row.clone());
            sub_y.push(code - usize::from(code > omit));
        }
    }
    let model = if c == 3 {
        ChoiceModel::BinaryLogit
    } else {
        ChoiceModel::MultinomialLogit
    };
    let sub = estimate(model, c - 1, &sub_x, &sub_y)?;
    // Rebase both full-model coefficients and covariance when the original
    // reference was dropped. The first surviving alternative becomes code 0.
    let retained = (0..c).filter(|&a| a != omit).collect::<Vec<_>>();
    let mut contrast = DMatrix::zeros(sub.beta.len(), fit.beta.len());
    for (block, &code) in retained.iter().skip(1).enumerate() {
        for j in 0..width {
            contrast[(block * width + j, (code - 1) * width + j)] = 1.;
            if retained[0] > 0 {
                contrast[(block * width + j, j)] = -1.;
            }
        }
    }
    let difference = sub.beta - &contrast * &fit.beta;
    let shared = &contrast * &fit.covariance * contrast.transpose();
    let mut covariance = &sub.covariance - &shared;
    // Identical intercept-only models carry no identifying variation. Do
    // not invert a rounding residue as though it were a supported contrast.
    if width == 1
        || covariance.amax() <= 64. * f64::EPSILON * shared.amax().max(sub.covariance.amax())
    {
        covariance.fill(0.);
    }
    diagnostic("hausman_mcfadden", difference, covariance)
}
