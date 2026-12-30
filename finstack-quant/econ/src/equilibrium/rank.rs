//! Canonical correlations of residualized changes and lagged equilibrium terms.
//! The deterministic case selects the critical values. Normalization sets
//! coordinates on the chosen space without changing the rank evidence.

use super::types::*;
use crate::{
    AdfRegression,
    cointegration::{critical_values, decompose, normalize_columns_l2},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::{ColumnScaledDesign, RankCutoff, SvdOptions},
        special_functions::chi_squared_survival,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;

pub(super) type Matrix = DMatrix<f64>;

pub(super) fn rows(a: &Matrix) -> Vec<Vec<f64>> {
    a.row_iter().map(|r| r.iter().copied().collect()).collect()
}

pub(super) fn solve(x: &Matrix, y: &Matrix) -> Result<Matrix> {
    if x.ncols() == 0 {
        return Ok(Matrix::zeros(0, y.ncols()));
    }
    let design = ColumnScaledDesign::new(
        x.clone(),
        SvdOptions::thin(),
        RankCutoff::MaxDimEps { factor: 8. },
    )?;
    design.solve(y)
}

pub(super) fn orthogonal(x: &Matrix) -> Result<Matrix> {
    if x.ncols() == 0 {
        return Ok(x.clone());
    }
    let mut x = x.clone();
    normalize_columns_l2(&mut x)?;
    decompose(x, true)?
        .u()
        .cloned()
        .ok_or_else(|| Error::Computation("Missing orthogonal basis".into()))
}

pub(super) fn residualize(x: &Matrix, z: &Matrix) -> Matrix {
    let mut residual = x.clone();
    if z.ncols() > 0 {
        for _ in 0..2 {
            residual -= z * z.tr_mul(&residual);
        }
    }
    residual
}

// Ordered orthonormal columns for a row space. Reorthogonalization preserves
// the requested row order even with redundant anchors and repeated roots.
pub(super) fn anchors(x: &Matrix, count: usize) -> Result<(Matrix, Vec<usize>)> {
    let mut out = Matrix::zeros(x.ncols(), count);
    let mut indices = vec![];
    for (i, row) in x.row_iter().enumerate() {
        if indices.len() == count {
            break;
        }
        let mut v = row.transpose();
        let norm = v.norm();
        if norm <= 0. {
            continue;
        }
        v /= norm;
        for _ in 0..2 {
            for col in out.column_iter().take(indices.len()) {
                let product = col.dot(&v);
                v.axpy(-product, &col, 1.);
            }
        }
        let size = v.norm();
        if size > 128. * f64::EPSILON * x.ncols() as f64 {
            out.set_column(indices.len(), &(v / size));
            indices.push(i);
        }
    }
    if indices.len() != count {
        return Err(Error::Validation(
            "Insufficient independent equilibrium anchors".into(),
        ));
    }
    Ok((out, indices))
}

pub(super) fn complement(x: &Matrix) -> Result<Matrix> {
    if x.ncols() > x.nrows() {
        return Err(Error::Validation("Basis wider than its space".into()));
    }
    let q = orthogonal(x)?;
    let mut projector = Matrix::identity(x.nrows(), x.nrows()) - &q * q.transpose();
    // A numerically zero row cannot identify a direction.
    for mut row in projector.row_iter_mut() {
        if row.norm() <= 128. * f64::EPSILON * x.nrows() as f64 {
            row.fill(0.);
        }
    }
    Ok(anchors(&projector, x.nrows() - x.ncols())?.0)
}

pub(super) fn basis(input: Option<&[Vec<f64>]>, dim: usize, rank: usize) -> Result<Matrix> {
    let Some(input) = input else {
        return Ok(Matrix::identity(dim, dim));
    };
    let width = input.first().map_or(0, Vec::len);
    if rank == 0
        || input.len() != dim
        || width < rank
        || width > dim
        || input.iter().any(|row| row.len() != width)
    {
        return Err(Error::Validation("Restriction basis needs the specified rows and at least the selected rank in independent columns".into()));
    }
    crate::check_finite(input.iter().flatten())?;
    orthogonal(&Matrix::from_row_slice(dim, width, &input.concat()))
}

pub(super) struct Canonical {
    pub eigenvalues: Vec<f64>,
    pub vectors: Matrix,
}

impl Canonical {
    pub(super) fn fit(d: &Matrix, l: &Matrix) -> Result<Self> {
        let mut d = d.clone();
        let mut l = l.clone();
        normalize_columns_l2(&mut d)?;
        let scales = normalize_columns_l2(&mut l)?;
        let changes = decompose(d, true)?;
        let levels = decompose(l, true)?;
        let missing = || Error::Computation("Johansen canonical directions unavailable".into());
        let cross = changes
            .u()
            .ok_or_else(missing)?
            .tr_mul(levels.u().ok_or_else(missing)?);
        let canonical = decompose(cross, false)?;
        let eigenvalues: Vec<_> = canonical.singular_values().iter().map(|s| s * s).collect();
        if eigenvalues[0] >= 1. - 64. * f64::EPSILON {
            return Err(Error::Validation("Singular Gaussian innovations".into()));
        }
        let mut rotation = canonical.v_t().ok_or_else(missing)?.transpose();
        for (mut row, &s) in rotation.row_iter_mut().zip(levels.singular_values()) {
            row /= s;
        }
        let mut vectors = levels.v_t().ok_or_else(missing)?.transpose() * rotation;
        for (mut row, s) in vectors.row_iter_mut().zip(scales) {
            row /= s;
        }
        crate::check_finite(vectors.iter())?;
        Ok(Self {
            eigenvalues,
            vectors,
        })
    }

    pub(super) fn leading(&self, rank: usize, n: usize) -> Result<Matrix> {
        let roots = &self.eigenvalues;
        if rank > roots.len()
            || (rank > 0
                && rank < roots.len()
                && roots[rank - 1] - roots[rank] <= 64. * f64::EPSILON * n as f64)
        {
            return Err(Error::Validation(
                "Selected rank is unidentified at a canonical tie".into(),
            ));
        }
        Ok(self.vectors.columns(0, rank).into_owned())
    }

    fn gain(&self, n: usize, rank: usize) -> Result<f64> {
        Ok(-(n as f64)
            * neumaier_sum(
                self.eigenvalues
                    .iter()
                    .take(rank)
                    .map(|&x| elementary::log1p(-x)),
            )?)
    }

    pub(super) fn lr(
        &self,
        other: &Self,
        n: usize,
        rank: usize,
        df: usize,
    ) -> Result<VecmRestrictionTest> {
        let unrestricted = self.gain(n, rank)?;
        let loss = unrestricted - other.gain(n, rank)?;
        if loss < -256. * f64::EPSILON * n as f64 * unrestricted.max(1.) {
            return Err(Error::Computation(
                "Restricted likelihood exceeds unrestricted likelihood".into(),
            ));
        }
        let statistic = loss.max(0.);
        Ok(VecmRestrictionTest {
            statistic,
            df,
            p_value: chi_squared_survival(statistic, df)?,
        })
    }

    pub(super) fn evidence(&self, case: JohansenCase, n: usize) -> Result<Vec<VecmRankTest>> {
        let roots = &self.eigenvalues;
        roots
            .iter()
            .enumerate()
            .map(|(rank, &x)| {
                let trace = -(n as f64)
                    * neumaier_sum(roots[rank..].iter().map(|&v| elementary::log1p(-v)))?;
                let max_eigen = -(n as f64) * elementary::log1p(-x);
                let [trace_critical, max_eigen_critical] = thresholds(case, roots.len() - rank);
                Ok(VecmRankTest {
                    rank,
                    trace,
                    max_eigen,
                    trace_critical,
                    max_eigen_critical,
                })
            })
            .collect()
    }
}

// Osterwald–Lenum (1992), tables 1* and 2*. Published 95th percentiles
// for the trace and largest-root tests, in increasing null trend count.
fn thresholds(case: JohansenCase, trends: usize) -> [f64; 2] {
    let regression = match case {
        JohansenCase::RestrictedConstant => {
            return [
                [9.24, 9.24],
                [19.96, 15.67],
                [34.91, 22.],
                [53.12, 28.14],
                [76.07, 34.40],
                [102.14, 40.30],
                [131.70, 46.45],
                [165.58, 52.],
                [202.92, 57.42],
                [244.15, 63.57],
                [291.40, 69.74],
            ][trends - 1];
        }
        JohansenCase::RestrictedTrend => {
            return [
                [12.25, 12.25],
                [25.32, 18.96],
                [42.44, 25.54],
                [62.99, 31.46],
                [87.31, 37.52],
                [114.90, 43.97],
                [146.76, 49.42],
                [182.82, 55.50],
                [222.21, 61.29],
                [263.42, 66.23],
                [310.81, 72.72],
            ][trends - 1];
        }
        JohansenCase::None => AdfRegression::None,
        JohansenCase::Constant => AdfRegression::Constant,
        JohansenCase::Trend => AdfRegression::Trend,
    };
    let (trace, max) = critical_values(regression, trends);
    [trace[1], max[1]]
}
