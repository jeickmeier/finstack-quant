//! Orthogonal reduction and transmission-zero computation for rectangular systems.
//!
//! Selection preserves the requested measurement order. Reduction removes redundant
//! state coordinates while keeping structural innovations in policy order.

use super::super::dynamics::{Linear, flat, policy_covariance};
use crate::RecoverySpec;
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, linalg::Schur};

pub(super) type Matrix = DMatrix<f64>;
pub(super) const TOL: f64 = 1e-10;

fn error() -> Error {
    Error::Computation(
        "Numerical rank or dynamics of the measurement system could not be resolved".into(),
    )
}

pub(super) fn inverse(m: &Matrix) -> Result<(usize, Matrix)> {
    if m.is_empty() {
        return Ok((0, Matrix::zeros(m.ncols(), m.nrows())));
    }
    if !m.iter().all(|x| x.is_finite()) {
        return Err(error());
    }
    let decomposition = m
        .clone()
        .try_svd(true, true, f64::EPSILON, 10000)
        .ok_or_else(error)?;
    let threshold = decomposition.singular_values.amax() * TOL;
    let rank = decomposition.rank(threshold);
    let inv = decomposition
        .pseudo_inverse(threshold)
        .map_err(|_| error())?;
    if !inv.iter().all(|x| x.is_finite()) {
        return Err(error());
    }
    Ok((rank, inv))
}

// Column space of [B, AB, ...]. Applying this to the dual yields the
// observable subspace. Stop at the first invariant Krylov subspace.
fn span(a: &Matrix, b: &Matrix) -> Result<Matrix> {
    let n = a.nrows();
    let mut space = Matrix::zeros(n, 0);
    if b.is_empty() || b.amax() == 0. {
        return Ok(space);
    }
    let mut next = b / b.amax();
    for _ in 0..n {
        if !next.iter().all(|x| x.is_finite()) {
            return Err(error());
        }
        let svd = next
            .try_svd(true, false, f64::EPSILON, 10000)
            .ok_or_else(error)?;
        let rank = svd.rank(TOL * svd.singular_values.amax().max(1.));
        if rank == space.ncols() {
            break;
        }
        if rank < space.ncols() {
            return Err(error());
        }
        space = svd.u.ok_or_else(error)?.columns(0, rank).into_owned();
        if rank == n {
            return Ok(Matrix::identity(n, n));
        }
        let mut expanded = Matrix::zeros(n, 2 * rank);
        expanded.columns_mut(0, rank).copy_from(&space);
        expanded.columns_mut(rank, rank).copy_from(&(a * &space));
        next = expanded;
    }
    Ok(space)
}

pub(super) struct System {
    pub a: Matrix,
    pub b: Matrix,
    pub c: Matrix,
    pub d: Matrix,
    pub noise: Matrix,
}

impl System {
    /// Restrict a policy to measured rows and remove redundant state coordinates.
    ///
    /// # Arguments
    ///
    /// * `linear` - Solved policy in original variable order.
    /// * `spec` - Validated measurement definitions and optional diagonal noise.
    /// * `indices` - Positions within the observable list in desired output order.
    ///
    /// # Returns
    ///
    /// A reduced system preserving observable and structural shock order.
    ///
    /// # Errors
    ///
    /// Rejects unknown variables and unstable numerical rank reductions.
    pub fn select(linear: &Linear, spec: &RecoverySpec, indices: &[usize]) -> Result<Self> {
        let mut h = Matrix::zeros(indices.len(), linear.a.nrows());
        let mut noise = Matrix::zeros(indices.len(), indices.len());
        for (i, &idx) in indices.iter().enumerate() {
            let col = linear
                .fit
                .variables
                .iter()
                .position(|s| s == &spec.observables[idx])
                .ok_or_else(|| {
                    Error::Validation(format!("Unknown observable {}", spec.observables[idx]))
                })?;
            h[(i, col)] = 1.;
            if let Some(v) = &spec.measurement_variance {
                noise[(i, i)] = v[idx];
            }
        }
        let d = &h * &linear.b;
        let mut c = &h * &linear.a;
        if spec.differences {
            c -= h;
        }
        let basis = span(&linear.a, &linear.b)?;
        let a = basis.transpose() * &linear.a * &basis;
        let c = &c * &basis;
        let observed = span(&a.transpose(), &c.transpose())?;
        let reduced = basis * &observed;
        Ok(Self {
            a: reduced.transpose() * &linear.a * &reduced,
            b: reduced.transpose() * &linear.b,
            c: c * observed,
            d,
            noise,
        })
    }

    /// Compute stationary uncertainty in reduced state coordinates.
    ///
    /// # Returns
    ///
    /// The state covariance, empty for a system with only direct effects.
    ///
    /// # Errors
    ///
    /// Propagates covariance validation and stationary Lyapunov solve failures.
    pub fn covariance(&self) -> Result<Matrix> {
        let n = self.a.nrows();
        if n == 0 {
            return Ok(Matrix::zeros(0, 0));
        }
        Ok(Matrix::from_row_slice(
            n,
            n,
            &policy_covariance(&self.a, &self.b, 1.)?,
        ))
    }

    /// Eliminate the input from `Cx + Du = 0`. With tall D the residual
    /// constraint `(I − DD⁺)Cx = 0` must hold at every date.
    ///
    /// # Arguments
    ///
    /// * `c` - Measurement loading on the preceding reduced state.
    /// * `d` - Direct innovation impact with matching measurement rows.
    ///
    /// # Returns
    ///
    /// Impact rank and ascending zero moduli. A missing list denotes deficient
    /// column rank, while an empty list denotes no finite zeros.
    ///
    /// # Errors
    ///
    /// Rejects unresolved matrix decompositions and nonfinite zero moduli.
    pub fn zeros_for(&self, c: &Matrix, d: &Matrix) -> Result<(usize, Option<Vec<f64>>)> {
        let (rank, left) = inverse(d)?;
        if rank < d.ncols() {
            return Ok((rank, None));
        }
        if self.a.nrows() == 0 {
            return Ok((rank, Some(vec![])));
        }
        let f = &self.a - &self.b * &left * c;
        let remainder = c - d * left * c;
        let hidden = if remainder.amax() <= TOL * c.amax() {
            Matrix::identity(f.nrows(), f.nrows())
        } else {
            let visible = span(&f.transpose(), &remainder.transpose())?;
            let n = f.nrows();
            if visible.ncols() == n {
                return Ok((rank, Some(vec![])));
            }
            let projector = Matrix::identity(n, n) - &visible * visible.transpose();
            span(&Matrix::zeros(n, n), &projector)?
        };
        let z = hidden.transpose() * f * hidden;
        let mut values: Vec<_> = Schur::try_new(z, f64::EPSILON, 10000)
            .ok_or_else(error)?
            .complex_eigenvalues()
            .iter()
            .map(|v| v.norm())
            .collect();
        if !values.iter().all(|v| v.is_finite()) {
            return Err(error());
        }
        values.sort_by(f64::total_cmp);
        Ok((rank, Some(values)))
    }

    /// Propagate each structural innovation through the measurement equation.
    ///
    /// # Arguments
    ///
    /// * `h` - Positive number of dates including impact.
    ///
    /// # Returns
    ///
    /// Exact response blocks flattened by date, measurement and structural shock.
    pub fn responses(&self, h: usize) -> Vec<f64> {
        let mut out = flat(&self.d);
        let mut g = self.b.clone();
        for _ in 1..h {
            out.extend(flat(&(&self.c * &g)));
            g = &self.a * g;
        }
        out
    }
}
