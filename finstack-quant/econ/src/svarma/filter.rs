//! Ordered real Schur systems, two-sided inverse and spectral-factor changes.
//!
//! Keep conjugate pairs together in every root selection. Stable inverse
//! coordinates propagate forward from the left boundary and explosive
//! coordinates backward from the right boundary. Both boundaries affect
//! the recovered shocks before trimming.
use super::model::{System, matrix};
use crate::{check_finite, ensure_finite_computation};
use finstack_quant_core::{Error, Result, math::elementary::log};
use nalgebra::{DMatrix, DVector, linalg::Schur};

#[derive(Clone)]
struct Block {
    id: usize,
    size: usize,
    modulus: f64,
}

#[derive(Clone)]
pub(super) struct Ordered {
    q: DMatrix<f64>,
    t: DMatrix<f64>,
    blocks: Vec<Block>,
}

pub(super) fn companion(matrices: &[DMatrix<f64>], sign: f64) -> DMatrix<f64> {
    let k = matrices[0].nrows();
    let n = k * matrices.len();
    DMatrix::from_fn(n, n, |i, j| {
        if i < k {
            sign * matrices[j / k][(i, j % k)]
        } else {
            f64::from(i == j + k)
        }
    })
}

impl Ordered {
    pub(super) fn new(a: DMatrix<f64>, tol: f64) -> Result<Self> {
        let n = a.nrows();
        check_finite(a.iter())?;
        let (q, t) = Schur::try_new(a.clone(), f64::EPSILON, 1000 * n)
            .ok_or_else(|| Error::Computation("SVARMA real Schur iteration failed".into()))?
            .unpack();
        check_finite(q.iter().chain(t.iter()))?;
        if (&a * &q - &q * &t).amax() > 1e-9 * a.amax().max(1.) {
            return Err(Error::Computation("SVARMA Schur backward error".into()));
        }
        let mut blocks = Vec::new();
        let mut i = 0;
        while i < n {
            let pair = i + 1 < n && t[(i + 1, i)].abs() > 0.;
            let modulus = if pair {
                (t[(i, i)] * t[(i + 1, i + 1)] - t[(i + 1, i)] * t[(i, i + 1)])
                    .abs()
                    .sqrt()
            } else {
                t[(i, i)].abs()
            };
            if !modulus.is_finite() || (1. - modulus).abs() <= tol {
                return Err(Error::Validation(
                    "SVARMA root lies on or too near the unit circle".into(),
                ));
            }
            let size = if pair { 2 } else { 1 };
            blocks.push(Block {
                id: blocks.len(),
                size,
                modulus,
            });
            i += size;
        }
        Ok(Self { q, t, blocks })
    }

    pub(super) fn unstable(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| b.modulus > 1.)
            .map(|b| b.size)
            .sum()
    }

    pub(super) fn moduli(&self) -> Vec<f64> {
        self.blocks
            .iter()
            .flat_map(|b| std::iter::repeat_n(b.modulus, b.size))
            .collect()
    }

    pub(super) fn flips(&self) -> Vec<usize> {
        self.blocks
            .iter()
            .filter(|b| b.modulus > 0.)
            .map(|b| b.id)
            .collect()
    }

    // Swap adjacent 1x1 / 2x2 blocks. The columns of [X;I] span the
    // trailing block's invariant subspace when AX-XD=-B. A local QR
    // supplies the orthogonal similarity, retaining all real coordinates.
    fn swap(&mut self, index: usize) -> Result<()> {
        let p = self.blocks[index].size;
        let r = self.blocks[index + 1].size;
        let n = p + r;
        let s = self.blocks[..index].iter().map(|b| b.size).sum::<usize>();
        let local = self.t.view((s, s), (n, n));
        let op = DMatrix::from_fn(p * r, p * r, |i, j| {
            let (a, b) = (i % p, i / p);
            let (c, d) = (j % p, j / p);
            f64::from(b == d) * local[(a, c)] - f64::from(a == c) * local[(p + d, p + b)]
        });
        let rhs = DVector::from_fn(p * r, |i, _| -local[(i % p, p + i / p)]);
        let x = op
            .lu()
            .solve(&rhs)
            .ok_or_else(|| Error::Validation("inseparable SVARMA Schur blocks".into()))?;
        let basis = DMatrix::from_fn(n, n, |i, j| {
            if j >= r {
                f64::from(i == j - r)
            } else if i < p {
                x[j * p + i]
            } else {
                f64::from(i == p + j)
            }
        });
        let rot = basis.qr().q();
        let right = self.t.columns(s, n) * &rot;
        self.t.columns_mut(s, n).copy_from(&right);
        let left = rot.transpose() * self.t.rows(s, n);
        self.t.rows_mut(s, n).copy_from(&left);
        let q = self.q.columns(s, n) * rot;
        self.q.columns_mut(s, n).copy_from(&q);
        let mut lower = self.t.view_mut((s + r, s), (p, r));
        if lower.amax() > 1e-9 * left.amax().max(1.) {
            return Err(Error::Computation(
                "SVARMA Schur block reordering failed".into(),
            ));
        }
        lower.fill(0.);
        self.blocks.swap(index, index + 1);
        Ok(())
    }

    fn lead(&mut self, wanted: impl Fn(&Block) -> bool) -> Result<usize> {
        let mut next = 0;
        let mut count = 0;
        for pos in 0..self.blocks.len() {
            if wanted(&self.blocks[pos]) {
                count += self.blocks[pos].size;
                for j in (next..pos).rev() {
                    self.swap(j)?;
                }
                next += 1;
            }
        }
        check_finite(self.t.iter().chain(self.q.iter()))?;
        Ok(count)
    }

    // Forward stable coordinates and backward explosive coordinates. The
    // upper-right coupling contributes to the forward recursion at t−1.
    pub(super) fn shocks(mut self, innovations: &DMatrix<f64>) -> Result<(DMatrix<f64>, f64)> {
        let (k, n) = innovations.shape();
        let d = self.t.nrows();
        let a = self.lead(|b| b.modulus < 1.)?;
        let b = d - a;
        let gain = self.q.rows(0, k).transpose();
        let mut states = DMatrix::<f64>::zeros(d, n + 1);
        if b > 0 {
            let solver = self.t.view((a, a), (b, b)).into_owned().lu();
            for j in (0..n).rev() {
                let rhs = states.column(j + 1).rows(a, b) - gain.rows(a, b) * innovations.column(j);
                let prev = solver
                    .solve(&rhs)
                    .ok_or_else(|| Error::Computation("singular backward SVARMA filter".into()))?;
                states.column_mut(j).rows_mut(a, b).copy_from(&prev);
            }
        }
        if a > 0 {
            for j in 0..n {
                let next =
                    self.t.rows(0, a) * states.column(j) + gain.rows(0, a) * innovations.column(j);
                states.column_mut(j + 1).rows_mut(0, a).copy_from(&next);
            }
        }
        let shocks = self.q.rows(0, k) * states.columns(1, n);
        check_finite(shocks.iter())?;
        let adjustment = self
            .blocks
            .iter()
            .filter(|b| b.modulus > 1.)
            .map(|b| b.size as f64 * log(b.modulus))
            .sum();
        Ok((shocks, adjustment))
    }

    // Real all-pass update. With C = [-B1 ... -Bq], F the nilpotent
    // shift and E the first block column, A=F+EC. In the chosen invariant
    // subspace AQ=QT solve T'WT-W=(CQ)'Sigma^-1(CQ). The spectral
    // factor changes only on this subspace. No complex coefficients, and
    // no rounding of a conjugate pair to two independent real roots.
    pub(super) fn flip(&self, system: &System, selected: &[usize]) -> Result<System> {
        if selected.is_empty() {
            return Ok(system.clone());
        }
        let mut schur = self.clone();
        let m = schur.lead(|block| selected.contains(&block.id))?;
        let k = system.impact.nrows();
        let d = self.t.nrows();
        let q = schur.q.columns(0, m);
        let t = schur.t.view((0, 0), (m, m));
        let c = companion(&system.ma, -1.).rows(0, k).into_owned();
        let cq = &c * q;
        let sigma = &system.impact * system.impact.transpose();
        let chol = sigma
            .clone()
            .cholesky()
            .ok_or_else(|| Error::Validation("singular impact covariance".into()))?;
        let rhs = cq.transpose() * chol.solve(&cq);
        let op = DMatrix::from_fn(m * m, m * m, |i, j| {
            t[(j % m, i % m)] * t[(j / m, i / m)] - f64::from(i == j)
        });
        let w = op
            .lu()
            .solve(&DVector::from_column_slice(rhs.as_slice()))
            .ok_or_else(|| {
                Error::Validation("reciprocal spectrum makes the root flip singular".into())
            })?;
        let gram = DMatrix::from_column_slice(m, m, w.as_slice());
        let pc = q * gram
            .lu()
            .solve(&cq.transpose())
            .ok_or_else(|| Error::Validation("unobservable SVARMA root block".into()))?;
        let omega = &sigma + &c * &pc;
        let chol_new = ((&omega + omega.transpose()) * 0.5)
            .cholesky()
            .ok_or_else(|| {
                Error::Computation("flipped SVARMA covariance is not positive definite".into())
            })?;
        let mut gain = DMatrix::zeros(d, k);
        gain.rows_mut(0, k).copy_from(&sigma);
        if d > k {
            gain.rows_mut(k, d - k).copy_from(&(-pc.rows(0, d - k)));
        }
        let gain = chol_new.solve(&gain.transpose()).transpose();
        let ma = (0..system.ma.len())
            .map(|j| {
                let offset = j * k;
                -c.columns(offset, d - offset) * gain.rows(0, d - offset)
            })
            .collect();
        let rotation = chol
            .l()
            .solve_lower_triangular(&system.impact)
            .ok_or_else(|| Error::Validation("invalid shock normalization".into()))?;
        let flipped = System {
            ar: system.ar.clone(),
            ma,
            impact: chol_new.l() * rotation,
        };
        for (old, new) in autocovariances(system)
            .into_iter()
            .zip(autocovariances(&flipped))
        {
            let error = (&old - new).amax();
            if !error.is_finite() || error > 1e-8 * old.amax().max(sigma.amax()) {
                return Err(Error::Computation(
                    "SVARMA spectral factor failed covariance check".into(),
                ));
            }
        }
        Ok(flipped)
    }
}

pub(super) fn autocovariances(model: &System) -> Vec<DMatrix<f64>> {
    let mut factors = vec![model.impact.clone()];
    factors.extend(model.ma.iter().map(|b| b * &model.impact));
    (0..factors.len())
        .map(|h| {
            let mut result = DMatrix::zeros(model.impact.nrows(), model.impact.nrows());
            for j in h..factors.len() {
                result += &factors[j] * factors[j - h].transpose();
            }
            result
        })
        .collect()
}

pub(super) fn score(
    system: &System,
    y: &DMatrix<f64>,
    spec: &super::SvarmaSpec,
    logistic: bool,
) -> Result<super::SvarmaRegime> {
    use finstack_quant_core::math::special_functions::student_t_log_pdf;
    let k = y.nrows();
    let p = system.ar.len();
    let n = y.ncols() - p;
    if p > 0 && Ordered::new(companion(&system.ar, 1.), spec.root_tolerance)?.unstable() > 0 {
        return Err(Error::Validation(
            "SVARMA needs a stable AR polynomial".into(),
        ));
    }
    let mut innovations = y.columns(p, n).into_owned();
    for (j, a) in system.ar.iter().enumerate() {
        innovations -= a * y.columns(p - 1 - j, n);
    }
    let ordered = Ordered::new(companion(&system.ma, -1.), spec.root_tolerance)?;
    let unstable = ordered.unstable();
    let roots = ordered.moduli();
    let (reduced, adjustment) = ordered.shocks(&innovations)?;
    let solver = system.impact.clone().lu();
    let det = solver.determinant().abs();
    if !det.is_finite() || det <= 0. {
        return Err(Error::Validation(
            "SVARMA needs a nonsingular impact".into(),
        ));
    }
    let n_obs = n - 2 * spec.trim;
    let shocks = solver
        .solve(&reduced.columns(spec.trim, n_obs))
        .ok_or_else(|| Error::Validation("singular SVARMA impact".into()))?;
    let df = spec.degrees_of_freedom;
    let scale = ((df - 2.) / df).sqrt();
    let mut ll = -(n_obs as f64) * (log(det) + adjustment);
    for &v in shocks.iter() {
        ll += if logistic {
            let c = std::f64::consts::PI / 3_f64.sqrt();
            let z = c * v.abs();
            log(c)
                - z
                - 2. * finstack_quant_core::math::elementary::log1p(
                    finstack_quant_core::math::elementary::exp(-z),
                )
        } else {
            student_t_log_pdf(v / scale, df)? - log(scale)
        };
    }
    let covariance = &system.impact * system.impact.transpose();
    let ac = autocovariances(system);
    check_finite(
        ac.iter()
            .flat_map(|a| a.iter())
            .chain(covariance.iter())
            .chain(shocks.iter()),
    )?;
    Ok(super::SvarmaRegime {
        ar: system.ar.iter().map(matrix).collect(),
        ma: system.ma.iter().map(matrix).collect(),
        impact: matrix(&system.impact),
        covariance: matrix(&covariance),
        autocovariances: ac.iter().map(matrix).collect(),
        shocks: matrix(&shocks.transpose()),
        companion_moduli: roots,
        unstable,
        regime: if unstable == 0 {
            super::SvarmaClass::Fundamental
        } else if unstable == k * system.ma.len() {
            super::SvarmaClass::NonFundamental
        } else {
            super::SvarmaClass::Mixed
        },
        log_likelihood: ensure_finite_computation(ll, "SVARMA likelihood overflow")?,
        objective: -ll / n_obs as f64,
        iterations: 0,
        flipped_blocks: vec![],
    })
}
