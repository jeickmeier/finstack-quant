//! Mean-field Gaussian loading and score blocks for asymmetric Laplace measurements.
//! The exponential mixing variables have generalized inverse-Gaussian updates.
//! Their expected precision is 1 / (2 scale sqrt(E residual²)).
use super::{
    common::*,
    regression::{combined, partial},
};
use finstack_quant_core::Result;

pub(super) struct Signal {
    pub factors: Mat,
    pub loadings: Mat,
    pub observed: Mat,
    pub errors: Mat,
    pub iterations: usize,
    pub converged: bool,
}

struct Block {
    mean: Mat,
    covariance: Vec<Mat>,
}

impl Block {
    fn second(&self, i: usize) -> Mat {
        self.mean.row(i).transpose() * self.mean.row(i) + &self.covariance[i]
    }
    fn update(&mut self, i: usize, precision: Mat, rhs: &Vector) -> Result<()> {
        let chol = precision.cholesky().ok_or_else(failed)?;
        let mean = chol.solve(rhs);
        crate::check_finite(mean.iter())?;
        self.mean.row_mut(i).copy_from(&mean.transpose());
        self.covariance[i] = chol.inverse();
        Ok(())
    }
}

// Law of total variance with q(f_t) independent of q(lambda_i).
fn variances(f: &Block, b: &Block) -> Result<Mat> {
    let mut out = Mat::zeros(f.mean.nrows(), b.mean.nrows());
    for (j, cov) in b.covariance.iter().enumerate() {
        let second = b.second(j);
        for (i, v) in f.covariance.iter().enumerate() {
            let mean = f.mean.row(i);
            out[(i, j)] =
                finite((mean * cov * mean.transpose())[(0, 0)] + v.component_mul(&second).sum())?
                    .max(0.);
        }
    }
    Ok(out)
}

pub(super) fn fit(
    x: &Mat,
    start: &Mat,
    z: &Mat,
    probability: f64,
    iterations: usize,
    tolerance: f64,
    scale: f64,
) -> Result<Signal> {
    let (t, n) = x.shape();
    let r = start.ncols();
    let k = r + z.ncols();
    let mut initial_cov = Mat::zeros(k, k);
    initial_cov
        .view_mut((0, 0), (r, r))
        .copy_from(&Mat::identity(r, r));
    let mut f = Block {
        mean: combined(start, z),
        covariance: vec![initial_cov; t],
    };
    let (_, initial) = partial(x, &f.mean)?;
    let mut b = Block {
        mean: initial,
        covariance: vec![Mat::identity(k, k); n],
    };
    let mut signal = &f.mean * b.mean.transpose();
    let mut variance = variances(&f, &b)?;
    let tilt = (1. - 2. * probability) / (2. * scale);
    let mut sweeps = 0;
    let mut converged = false;
    for iteration in 1..=iterations {
        let weights = Mat::from_fn(t, n, |i, j| {
            let e = x[(i, j)] - signal[(i, j)];
            0.5 / scale / e.mul_add(e, variance[(i, j)]).sqrt()
        });
        crate::check_finite(weights.iter())?;
        let moments: Vec<_> = (0..t).map(|i| f.second(i)).collect();
        for j in 0..n {
            let mut a = Mat::identity(k, k);
            let mut rhs = Vector::zeros(k);
            for i in 0..t {
                let w = weights[(i, j)];
                a += w * &moments[i];
                rhs += f.mean.row(i).transpose() * (w * x[(i, j)] - tilt);
            }
            b.update(j, a, &rhs)?;
        }
        let moments: Vec<_> = (0..n).map(|j| b.second(j)).collect();
        for i in 0..t {
            let mut a = Mat::identity(r, r);
            let mut rhs = Vector::zeros(r);
            for j in 0..n {
                let w = weights[(i, j)];
                a += w * moments[j].view((0, 0), (r, r));
                rhs += b.mean.row(j).columns(0, r).transpose() * (w * x[(i, j)] - tilt)
                    - w * moments[j].view((0, r), (r, z.ncols())) * z.row(i).transpose();
            }
            let chol = a.cholesky().ok_or_else(failed)?;
            f.mean
                .view_mut((i, 0), (1, r))
                .copy_from(&chol.solve(&rhs).transpose());
            f.covariance[i]
                .view_mut((0, 0), (r, r))
                .copy_from(&chol.inverse());
        }
        let next = &f.mean * b.mean.transpose();
        let change = finite((&next - &signal).norm() / (1. + signal.norm()))?;
        signal = next;
        variance = variances(&f, &b)?;
        sweeps = iteration;
        if change <= tolerance {
            converged = true;
            break;
        }
    }
    let (latent, observed) = partial(&signal, z)?;
    let (factors, loadings) = normalized(&latent, r)?;
    Ok(Signal {
        factors,
        loadings,
        observed,
        errors: variance.map(f64::sqrt),
        iterations: sweeps,
        converged,
    })
}
