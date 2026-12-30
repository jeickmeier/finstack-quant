//! A weighted linear projection. The constrained path uses the same design as the SVD.
//!
//! Stack one design per support point with square-root probability weights.
//! Solve once for a common policy, then evaluate rule feasibility separately
//! at every point so averaging cannot conceal an unattainable restriction.
use super::types::*;
use crate::{check_finite, check_names, check_work, check_workspace};
use clarabel::{
    algebra::CscMatrix,
    solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT},
};
use finstack_quant_core::{Error, Result, math::elementary::powi};
use nalgebra::{
    DMatrix, DVector,
    linalg::{SVD, SymmetricEigen},
};

pub(super) type Mat = DMatrix<f64>;
pub(super) type Vector = DVector<f64>;
pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("counterfactual: {message}"))
}
pub(super) fn failed() -> Error {
    Error::Computation("counterfactual projection unresolved or nonfinite".into())
}

pub(super) fn guard(size: usize, runs: usize) -> Result<()> {
    // Stacked designs, draw-specific paths, SVD and conic workspace. Charge
    // for per-draw vector headers and host copies even in the scalar case.
    check_workspace(
        size.saturating_pow(2)
            .saturating_mul(runs.saturating_mul(8).saturating_add(32))
            .saturating_add(runs.saturating_mul(48)),
    )?;
    check_work(
        size.saturating_pow(3).saturating_mul(runs),
        "policy projection",
    )
}

pub(super) fn vector(x: &[f64], n: usize) -> Result<Vector> {
    if x.len() != n {
        return Err(invalid("wrong vector length"));
    }
    check_finite(x)?;
    Ok(Vector::from_column_slice(x))
}
pub(super) fn matrix(x: &[Vec<f64>], n: usize, k: usize) -> Result<Mat> {
    if x.len() != n || k == 0 || x.iter().any(|r| r.len() != k) {
        return Err(invalid("wrong matrix dimensions"));
    }
    check_finite(x.iter().flatten())?;
    Ok(Mat::from_fn(n, k, |i, j| x[i][j]))
}
pub(super) fn rows(x: &Mat) -> Vec<Vec<f64>> {
    x.row_iter().map(|v| v.iter().copied().collect()).collect()
}

pub(super) fn root(a: &Mat) -> Result<Mat> {
    let tol = 64. * f64::EPSILON * a.nrows() as f64 * a.amax();
    if (a - a.transpose()).amax() > tol {
        return Err(invalid("asymmetric weights or covariance"));
    }
    let eig = SymmetricEigen::try_new(a.clone(), f64::EPSILON, 1000).ok_or_else(failed)?;
    if eig.eigenvalues.iter().any(|x| !x.is_finite() || *x < -tol) {
        return Err(invalid("indefinite weights or covariance"));
    }
    Ok(
        Mat::from_diagonal(&eig.eigenvalues.map(|v| v.max(0.).sqrt()))
            * eig.eigenvectors.transpose(),
    )
}

pub(super) fn projection(a: &Mat, b: &Mat) -> Result<(Mat, usize)> {
    check_finite(a.iter().chain(b.iter()))?;
    let svd = SVD::try_new(a.clone(), true, true, f64::EPSILON, 1000).ok_or_else(failed)?;
    let cutoff = svd.singular_values.amax() * f64::EPSILON * a.nrows().max(a.ncols()) as f64;
    let rank = svd.singular_values.iter().filter(|v| **v > cutoff).count();
    let x = svd.solve(b, cutoff).map_err(|_| failed())?;
    if !x.iter().all(|v| v.is_finite()) {
        return Err(failed());
    }
    Ok((x, rank))
}

pub(super) fn validate(s: &CounterfactualSpec) -> Result<()> {
    let (h, o, k) = (s.dates.len(), s.outcomes.len(), s.instruments.len());
    let n = h.saturating_mul(o);
    let m = s.rule.as_ref().map_or(n, |r| r.rhs.len());
    if n == 0
        || k == 0
        || m == 0
        || s.vintage > s.decision
        || s.units.len() != k
        || s.units.iter().any(|u| u.trim().is_empty())
    {
        return Err(invalid("empty axes, invalid units or future information"));
    }
    let draws = s.bank.as_ref().map_or(s.draws.len(), |b| {
        b.models
            .iter()
            .fold(0usize, |a, x| a.saturating_add(x.draws.len()))
    });
    let runs = draws.max(1).saturating_add(s.revisions.len());
    guard(n.max(k).max(m), runs)?;
    check_names(&s.outcomes, false)?;
    check_names(&s.instruments, false)?;
    let mut sorted = s.dates.clone();
    sorted.sort_unstable();
    if sorted
        .iter()
        .enumerate()
        .any(|(i, d)| s.decision.checked_add(i as i32 + 1) != Some(*d))
    {
        return Err(invalid(
            "forecast dates must follow the decision without gaps or duplicates",
        ));
    }
    if let Some(t) = &s.implementation
        && (t.len() != k || t.iter().any(|d| !s.dates.contains(d)))
    {
        return Err(invalid("implementation outside forecast grid"));
    }
    vector(&s.baseline, n)?;
    for bound in [&s.lower, &s.upper].into_iter().flatten() {
        vector(bound, k)?;
    }
    if let (Some(lo), Some(hi)) = (&s.lower, &s.upper)
        && lo.iter().zip(hi).any(|(a, b)| a > b)
    {
        return Err(invalid("crossed policy bounds"));
    }
    if s.bank.is_some() && !s.draws.is_empty() {
        return Err(invalid("choose either posterior draws or a bank"));
    }
    Ok(())
}

pub(super) struct Kernel {
    weight: Mat,
    target: Vector,
    rule: Option<(Mat, Mat, Vector)>,
    strict: bool,
}
impl Kernel {
    pub(super) fn new(s: &CounterfactualSpec) -> Result<Self> {
        let n = s.baseline.len();
        let k = s.instruments.len();
        let mut weight = Mat::identity(n, n);
        let mut target = Vector::zeros(n);
        if let Some(loss) = &s.loss {
            if !(0. < loss.discount && loss.discount <= 1.) {
                return Err(invalid("discount must lie in (0,1]"));
            }
            if let Some(w) = &loss.weights {
                weight = root(&matrix(w, n, n)?)?;
            }
            if let Some(t) = &loss.target {
                target = vector(t, n)?;
            }
            for (i, mut col) in weight.column_iter_mut().enumerate() {
                let lag = s.dates[i / s.outcomes.len()] - s.decision - 1;
                col.scale_mut(powi(loss.discount.sqrt(), lag));
            }
        }
        let rule = if let Some(r) = &s.rule {
            let m = r.rhs.len();
            let direct = match &r.direct {
                Some(x) => matrix(x, m, k)?,
                None => Mat::zeros(m, k),
            };
            Some((matrix(&r.outcomes, m, n)?, direct, vector(&r.rhs, m)?))
        } else {
            None
        };
        Ok(Self {
            weight,
            target,
            rule,
            strict: s.rule.as_ref().is_some_and(|r| r.exact),
        })
    }
    pub(super) fn loss(&self, y: &Vector) -> f64 {
        (&self.weight * (y - &self.target)).norm_squared()
    }
    // Innovation responses are derivatives, so intercepts and fixed targets drop out.
    pub(super) fn innovation(&self, r: &Mat, w: &Mat) -> Result<Mat> {
        let (a, b) = match &self.rule {
            Some((c, d, _)) => (c * r + d, -(c * w)),
            None => (&self.weight * r, -(&self.weight * w)),
        };
        let (x, _) = projection(&a, &b)?;
        if self.strict && (&a * &x - &b).amax() > 1e-9 * (1. + b.amax()) {
            return Err(invalid("innovation outside policy span"));
        }
        Ok(x)
    }
    pub(super) fn solve(&self, points: &[Point], bounds: &Bounds) -> Result<Choice> {
        let k = points[0].r.ncols();
        let m = self
            .rule
            .as_ref()
            .map_or(self.weight.nrows(), |(_, _, rhs)| rhs.len());
        let mut a = Mat::zeros(m * points.len(), k);
        let mut b = Vector::zeros(a.nrows());
        for (i, p) in points.iter().enumerate() {
            let (design, rhs) = match &self.rule {
                Some((c, d, v)) => (c * &p.r + d, v - c * &p.base),
                None => (&self.weight * &p.r, &self.weight * (&self.target - &p.base)),
            };
            let scale = p.weight.sqrt();
            a.rows_mut(i * m, m).copy_from(&(design * scale));
            b.rows_mut(i * m, m).copy_from(&(rhs * scale));
        }
        let (solution, rank) = projection(&a, &Mat::from_column_slice(b.len(), 1, b.as_slice()))?;
        let mut x = solution.column(0).into_owned();
        if (0..k).any(|j| x[j] < bounds.lo[j] || x[j] > bounds.hi[j]) {
            x = bounded(&a, &b, bounds)?;
        }
        let mut exact = true;
        let mut errors = Vec::with_capacity(b.len());
        for p in points {
            let y = &p.base + &p.r * &x;
            let (value, target) = match &self.rule {
                Some((c, d, v)) => (c * y + d * &x, v.clone()),
                None => (&self.weight * y, &self.weight * &self.target),
            };
            let residual = value - &target;
            check_finite(residual.iter())?;
            exact &= residual.amax() <= 1e-9 * (1. + target.amax());
            errors.extend_from_slice(residual.as_slice());
        }
        if self.strict && !exact {
            return Err(invalid("requested policy cannot be implemented exactly"));
        }
        Ok(Choice {
            x,
            rank,
            errors,
            exact,
        })
    }
}
pub(super) struct Choice {
    pub x: Vector,
    pub rank: usize,
    pub errors: Vec<f64>,
    pub exact: bool,
}
pub(super) struct Point {
    pub weight: f64,
    pub base: Vector,
    pub r: Mat,
    pub group: usize,
}
pub(super) struct Bounds {
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
}
impl Bounds {
    pub(super) fn new(s: &CounterfactualSpec) -> Self {
        let k = s.instruments.len();
        Self {
            lo: s
                .lower
                .clone()
                .unwrap_or_else(|| vec![f64::NEG_INFINITY; k]),
            hi: s.upper.clone().unwrap_or_else(|| vec![f64::INFINITY; k]),
        }
    }
    pub(super) fn active(bound: &[f64], x: &Vector) -> Vec<usize> {
        bound
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                (v.is_finite() && (x[i] - v).abs() <= 1e-8 * (1. + v.abs())).then_some(i)
            })
            .collect()
    }
}

fn bounded(a: &Mat, b: &Vector, bounds: &Bounds) -> Result<Vector> {
    let k = a.ncols();
    // A floor equal to a cap removes a degree of freedom. Eliminate it before
    // solving so later decisions preserve implemented shifts exactly.
    let free: Vec<_> = (0..k).filter(|&j| bounds.lo[j] < bounds.hi[j]).collect();
    if free.len() != k {
        let mut x = Vector::from_fn(k, |j, _| {
            if bounds.lo[j] < bounds.hi[j] {
                0.
            } else {
                bounds.lo[j]
            }
        });
        if free.is_empty() {
            return Ok(x);
        }
        let reduced = a.select_columns(&free);
        let rhs = b - a * &x;
        let (solution, _) = projection(
            &reduced,
            &Mat::from_column_slice(rhs.len(), 1, rhs.as_slice()),
        )?;
        let limits = Bounds {
            lo: free.iter().map(|&j| bounds.lo[j]).collect(),
            hi: free.iter().map(|&j| bounds.hi[j]).collect(),
        };
        let mut values = solution.column(0).into_owned();
        if (0..free.len()).any(|j| values[j] < limits.lo[j] || values[j] > limits.hi[j]) {
            values = bounded(&reduced, &rhs, &limits)?;
        }
        for (i, &j) in free.iter().enumerate() {
            x[j] = values[i];
        }
        return Ok(x);
    }
    let mut rhs = vec![];
    let mut constraints = Vec::new();
    for i in 0..k {
        for (sign, value) in [(-1., -bounds.lo[i]), (1., bounds.hi[i])] {
            if value.is_finite() {
                let mut row = vec![0.; k];
                row[i] = sign;
                constraints.push(row);
                rhs.push(value);
            }
        }
    }
    let scale = a.amax().max(b.amax()).max(f64::MIN_POSITIVE);
    let scaled = a / scale;
    let p = CscMatrix::from(&rows(&scaled.tr_mul(&scaled))).to_triu();
    let q = -scaled.tr_mul(&(b / scale));
    let c = CscMatrix::from(&constraints);
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .tol_gap_abs(1e-11)
        .tol_gap_rel(1e-11)
        .tol_feas(1e-11)
        .build()
        .map_err(|_| failed())?;
    let cones = [SupportedConeT::NonnegativeConeT(rhs.len())];
    let mut solver =
        DefaultSolver::new(&p, q.as_slice(), &c, &rhs, &cones, settings).map_err(|_| failed())?;
    solver.solve();
    if solver.solution.status != SolverStatus::Solved {
        return Err(failed());
    }
    let mut x = Vector::from_column_slice(&solver.solution.x);
    for i in 0..k {
        let projected = x[i].clamp(bounds.lo[i], bounds.hi[i]);
        if !x[i].is_finite() || (x[i] - projected).abs() > 1e-8 * (1. + projected.abs()) {
            return Err(failed());
        }
        x[i] = projected;
    }
    Ok(x)
}
