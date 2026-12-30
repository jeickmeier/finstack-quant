//! Generalized one-sided recovery and finite two-sided filters.
//!
//! One-sided recovery fills missing coordinates first. The two-sided filter
//! then clips its summation to available rows, equivalent to padding with zero
//! in centered coordinates.
use super::spectral::{Filters, tolerance};
use crate::ensure_finite_computation;
use finstack_quant_core::{Error, Result, math::linalg::symmetric_eigen};
use nalgebra::{DMatrix, DVector};

type Matrix = DMatrix<f64>;
type Vector = DVector<f64>;

pub(super) fn eig(a: Matrix) -> Result<(Vec<f64>, Matrix)> {
    let p = a.nrows();
    let symmetric = &a * 0.5 + a.transpose() * 0.5;
    let (values, vectors) = symmetric_eigen(symmetric.as_slice(), p, f64::EPSILON, 1000)
        .map_err(|e| Error::Computation(format!("factor whitening failed: {e}")))?;
    let mut order: Vec<_> = (0..p).collect();
    order.sort_by(|&i, &j| values[j].total_cmp(&values[i]));
    let basis = Matrix::from_row_slice(p, p, &vectors).select_columns(&order);
    Ok((order.iter().map(|&i| values[i]).collect(), basis))
}

// The state stacks x(t), x(t−1), ... . For lag indices i and j the
// cross covariance is Gamma(j−i). Remove unavailable rows before solving.
pub(super) fn block(lags: &[Matrix], active: &[usize]) -> Matrix {
    let p = lags[0].ncols();
    Matrix::from_fn(active.len(), active.len(), |i, j| {
        let a = active[i];
        let b = active[j];
        let (u, v) = if a / p <= b / p { (a, b) } else { (b, a) };
        lags[v / p - u / p][(u % p, v % p)]
    })
}

fn project(lags: &[Matrix], score: &Vector) -> Vector {
    let p = lags[0].ncols();
    let mut fit = Vector::zeros(p);
    for (lag, covariance) in lags.iter().enumerate() {
        fit += covariance * score.rows(lag * p, p);
    }
    fit
}

// Solve C z = lambda (C+E) z. This gives the same ordering as the
// signal-to-noise generalized eigenproblem and includes noise-free directions.
// Singular total covariance is restricted to its numerical range.
fn precision(filters: &Filters, active: &[usize], rank: Option<usize>) -> Result<Matrix> {
    if active.is_empty() {
        return Err(Error::Validation(
            "one-sided recovery requires an observed series in each history block".into(),
        ));
    }
    let (v, basis) = eig(block(&filters.total, active))?;
    let dim = v
        .iter()
        .take_while(|&&x| x > tolerance(v[0], v.len()))
        .count();
    if dim == 0 || rank.is_some_and(|r| r > dim) {
        return Err(Error::Validation(
            "insufficient one-sided projection rank".into(),
        ));
    }
    let mut white = basis.columns(0, dim).into_owned();
    for (i, &s) in v.iter().take(dim).enumerate() {
        white.column_mut(i).unscale_mut(s.sqrt());
    }
    if let Some(r) = rank {
        let c = block(&filters.common, active);
        let (strength, directions) = eig(white.transpose() * c * &white)?;
        if strength[r - 1] - strength.get(r).copied().unwrap_or(0.) <= tolerance(1., dim) {
            return Err(Error::Validation(
                "unidentified static factor boundary".into(),
            ));
        }
        white = &white * directions.columns(0, r);
    }
    let map = &white * white.transpose();
    if map.iter().any(|x| !x.is_finite()) {
        return Err(Error::Computation(
            "nonfinite generalized projection".into(),
        ));
    }
    Ok(map)
}

pub(super) struct Recovery {
    pub nowcasts: Vec<Vector>,
    pub forecasts: Vec<Vector>,
    pub band: Vec<Vector>,
    pub filled: Vec<Vector>,
}

impl Recovery {
    /// Recover one-sided projections, refreshing weights when the observed mask changes.
    ///
    /// # Arguments
    ///
    /// * `filters` - Full and band covariance sequences on the window's series axes.
    /// * `x` - Transformed date-by-series observations, with absent entries masked.
    /// * `rank` - Number of generalized directions, or all supported directions if absent.
    /// * `horizon` - Future steps supported by the covariance sequence after lag stacking.
    ///
    /// # Returns
    ///
    /// Projections and a completed panel plus forecasts from the final score.
    ///
    /// # Errors
    ///
    /// Rejects empty information sets, unresolved precision or unsupported rank.
    pub fn estimate(
        filters: &Filters,
        x: &[Vec<Option<f64>>],
        rank: Option<usize>,
        horizon: usize,
    ) -> Result<Self> {
        let p = x[0].len();
        let mut nowcasts = Vec::with_capacity(x.len());
        let mut filled = Vec::with_capacity(x.len());
        let depth = filters.total.len();
        let mut score = Vector::zeros(depth * p);
        let mut band = Vec::with_capacity(x.len());
        let mut previous = Vec::new();
        let mut weights = Matrix::zeros(0, 0);
        for (t, row) in x.iter().enumerate() {
            let history = x[(t + 1).saturating_sub(depth)..=t].iter().rev().flatten();
            let active: Vec<_> = history
                .clone()
                .enumerate()
                .filter_map(|(i, y)| y.map(|_| i))
                .collect();
            if active.is_empty() || active != previous {
                weights = precision(filters, &active, rank)?;
                previous = active;
            }
            let y = Vector::from_iterator(previous.len(), history.flatten().copied());
            let projected = &weights * y;
            score.fill(0.);
            for (&i, &z) in previous.iter().zip(&projected) {
                score[i] = z;
            }
            let fit = project(&filters.common[..depth], &score);
            band.push(project(&filters.band, &score));
            filled.push(Vector::from_fn(p, |i, _| row[i].unwrap_or(fit[i])));
            nowcasts.push(fit);
        }
        let forecasts = filters.common[1..]
            .windows(depth)
            .take(horizon)
            .map(|a| project(a, &score))
            .collect();
        Ok(Self {
            band,
            nowcasts,
            forecasts,
            filled,
        })
    }

    /// Apply a centered filter at a single date.
    ///
    /// # Arguments
    ///
    /// * `weights` - Odd-length matrix sequence with lag zero at the midpoint.
    /// * `t` - Zero-based row within the completed estimation window.
    ///
    /// # Returns
    ///
    /// One contribution per series, using centered zero padding at both edges.
    ///
    /// # Errors
    ///
    /// Returns a computation error for nonfinite filtered values.
    pub fn filter(&self, weights: &[Matrix], t: usize) -> Result<Vector> {
        let b = weights.len() / 2;
        let mut y = Vector::zeros(self.filled[0].len());
        for j in t.saturating_sub(b)..=(t + b).min(self.filled.len() - 1) {
            y += &weights[t + b - j] * &self.filled[j];
        }
        for &v in &y {
            ensure_finite_computation(v, "factor filter overflow")?;
        }
        Ok(y)
    }
}
