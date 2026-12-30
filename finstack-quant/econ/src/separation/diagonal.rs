//! Joint orthogonal diagonalization and fixed-point ICA on whitened series.
//!
//! JADE supplies fourth-cumulant slices and SOBI supplies symmetric lag
//! moments to the common rotation solver. A converged rotation can still
//! leave shock signs and permutations unresolved.
use super::common::{Matrix, check_lags, failure, invalid, rotate};
use crate::{check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{atan2, tanh},
        linalg::symmetric_eigen,
    },
};
use nalgebra::DVector;

pub(super) struct Rotation {
    pub c: Matrix,
    pub objective: f64,
    pub iterations: usize,
}

// Maximize the sum of squared diagonal differences in each coordinate
// plane. The difference rotates by twice the angle of the components.
pub(super) fn joint(matrices: &[Matrix], start: &Matrix) -> Result<Rotation> {
    let k = start.nrows();
    check_workspace(matrices.len().saturating_mul(k * k * 8))?;
    check_work(
        matrices.len().saturating_mul(k * k * k * 400),
        "joint shock diagonalization",
    )?;
    let mut rotated: Vec<_> = matrices.iter().map(|a| start.tr_mul(a) * start).collect();
    let mut c = start.clone();
    for iterations in 1..=100 {
        let mut largest = 0_f64;
        for i in 0..k {
            for j in i + 1..k {
                let (mut cross, mut diff) = (0., 0.);
                for a in &rotated {
                    let d = a[(i, i)] - a[(j, j)];
                    let t = a[(i, j)] + a[(j, i)];
                    cross += 2. * d * t;
                    diff += d * d - t * t;
                }
                if cross == 0. && diff == 0. {
                    continue;
                }
                let angle = 0.25 * atan2(cross, diff);
                largest = largest.max(angle.abs());
                rotate(&mut c, i, j, angle);
                for a in &mut rotated {
                    rotate(a, i, j, angle);
                    a.transpose_mut();
                    rotate(a, i, j, angle);
                    a.transpose_mut();
                }
            }
        }
        if largest < 1e-10 {
            let objective = rotated
                .iter()
                .map(|a| {
                    a.iter()
                        .enumerate()
                        .filter(|(i, _)| i % k != i / k)
                        .map(|(_, v)| v * v)
                        .sum::<f64>()
                })
                .sum();
            return Ok(Rotation {
                c,
                objective,
                iterations,
            });
        }
    }
    Err(failure("joint diagonalization did not converge"))
}

pub(super) fn jade(x: &Matrix) -> Result<Vec<Matrix>> {
    let (n, k) = x.shape();
    check_work(n.saturating_mul(k * k * k * k), "JADE cumulants")?;
    // A complete symmetric basis with sqrt(2) multiplicity on off-diagonal
    // cumulant slices. Unit covariance has three Gaussian pair contractions.
    let mut slices = Vec::new();
    for i in 0..k {
        for j in i..k {
            let mut a = Matrix::zeros(k, k);
            for row in x.row_iter() {
                let scale = row[i] * row[j] / n as f64;
                a.ger(scale, &row.transpose(), &row.transpose(), 1.);
            }
            if i == j {
                a -= Matrix::identity(k, k);
            }
            a[(i, j)] -= 1.;
            a[(j, i)] -= 1.;
            if i != j {
                a *= std::f64::consts::SQRT_2;
            }
            slices.push(a);
        }
    }
    Ok(slices)
}

pub(super) fn sobi(x: &Matrix, lags: &[usize]) -> Result<Vec<Matrix>> {
    let (n, k) = x.shape();
    check_lags(lags, n)?;
    check_workspace(lags.len().saturating_mul(k * k * 8))?;
    check_work(
        n.saturating_mul(k * k).saturating_mul(lags.len()),
        "SOBI lagged covariance",
    )?;
    Ok(lags
        .iter()
        .map(|&h| {
            let a = x.rows(h, n - h).tr_mul(&x.rows(0, n - h));
            (&a + a.transpose()) / (2. * (n - h) as f64)
        })
        .collect())
}

// Symmetric FastICA, tanh contrast and polar orthogonalization.
pub(super) fn fast(x: &Matrix, start: &Matrix) -> Result<Rotation> {
    let (n, k) = x.shape();
    let mut c = start.clone();
    for iterations in 1..=400 {
        let g = (x * &c).map(tanh);
        let mut f = x.tr_mul(&g) / n as f64;
        for (j, col) in g.column_iter().enumerate() {
            let d = 1. - col.norm_squared() / n as f64;
            f.column_mut(j).axpy(-d, &c.column(j), 1.);
        }
        let (vals, vectors) = symmetric_eigen(f.tr_mul(&f).as_slice(), k, f64::EPSILON, 1000)?;
        if vals.iter().any(|v| *v <= 1e-20) {
            return Err(invalid("FastICA contrast has unresolved directions"));
        }
        let v = Matrix::from_row_slice(k, k, &vectors);
        let scales = DVector::from_iterator(k, vals.iter().map(|x| 1. / x.sqrt()));
        let mut next = f * &v * Matrix::from_diagonal(&scales) * v.transpose();
        let mut change = 0_f64;
        for (j, mut col) in next.column_iter_mut().enumerate() {
            if col.dot(&c.column(j)) < 0. {
                col *= -1.;
            }
            change = change.max((col - c.column(j)).norm());
        }
        c = next;
        if change < 1e-8 {
            let objective = -(x * &c)
                .column_iter()
                .map(|col| {
                    let excess = col.iter().map(|s| s * s * s * s).sum::<f64>() / n as f64 - 3.;
                    excess * excess
                })
                .sum::<f64>();
            return Ok(Rotation {
                c,
                objective,
                iterations,
            });
        }
    }
    Err(failure("FastICA fixed point did not converge"))
}
