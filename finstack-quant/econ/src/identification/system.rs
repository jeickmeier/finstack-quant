//! Exact A/B restrictions and principal variance directions.
//!
//! An omitted matrix fixes the identity, while a missing cell in a supplied
//! template adds a free coordinate. The share maximizers solve a different
//! problem and only fix the target direction.
use super::{
    IdentificationMethod,
    estimate::{Model, flat, invalid},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{cos, sin},
        linalg::{SvdConditioning, condition_svd, symmetric_eigen},
        solver_multi::{LevenbergMarquardtSolver, LmTerminationReason},
    },
};
use nalgebra::{Complex, DMatrix, DVector};

type Mat = DMatrix<f64>;

fn template(
    m: &Model,
    input: Option<&[Option<f64>]>,
    a: bool,
    free: &mut Vec<(bool, usize, usize)>,
) -> Result<Mat> {
    let k = m.k;
    let Some(cells) = input else {
        return Ok(Mat::identity(k, k));
    };
    if cells.len() != k * k {
        return Err(invalid(
            "A and B templates must each contain k squared cells",
        ));
    }
    check_finite(cells.iter().flatten())?;
    // Anchor free diagonals on the positive branch. Permuted systems
    // can also require off-diagonal anchors. A zero starting row or
    // shock column would give zero variance derivatives.
    let scale = |i: usize, j: usize| {
        if a {
            1. / m.sigma[(j, j)].sqrt()
        } else {
            m.sigma[(i, i)].sqrt()
        }
    };
    let mut result = Mat::from_fn(k, k, |i, j| {
        cells[i * k + j].unwrap_or_else(|| {
            free.push((a, i, j));
            if i == j { scale(i, j) } else { 0. }
        })
    });
    for i in 0..k {
        if result.row(i).amax() == 0.
            && let Some(j) = (0..k).find(|&j| cells[i * k + j].is_none())
        {
            result[(i, j)] = scale(i, j);
        }
    }
    for j in 0..k {
        if result.column(j).amax() == 0.
            && let Some(i) = (0..k).find(|&i| cells[i * k + j].is_none())
        {
            result[(i, j)] = scale(i, j);
        }
    }
    Ok(result)
}

pub(super) fn solve(
    m: &Model,
    a: Option<&[Option<f64>]>,
    b: Option<&[Option<f64>]>,
) -> Result<(Mat, Mat, Mat)> {
    let k = m.k;
    let mut free = Vec::new();
    let mut a = template(m, a, true, &mut free)?;
    let mut b = template(m, b, false, &mut free)?;
    let q = k * (k + 1) / 2;
    let p = free.len();
    if p > q {
        return Err(invalid(
            "structural A/B system violates the order condition",
        ));
    }
    check_workspace(q.saturating_mul(p).saturating_mul(12))?;
    check_work(
        q.saturating_mul(p)
            .saturating_mul(p)
            .saturating_add((k * k * k).saturating_mul(p))
            .saturating_mul(200),
        "A/B estimation",
    )?;
    if p > 0 {
        let start: Vec<_> = free
            .iter()
            .map(|&(left, i, j)| if left { a[(i, j)] } else { b[(i, j)] })
            .collect();
        let set = |a: &mut Mat, b: &mut Mat, theta: &[f64]| {
            for (&(left, i, j), &value) in free.iter().zip(theta) {
                if left {
                    a[(i, j)] = value;
                } else {
                    b[(i, j)] = value;
                }
            }
        };
        // Freeze equation scales at the initial normalization. Exact systems
        // solve the lower triangle of A Sigma A' - B B' = 0.
        let base = &a * &m.chol;
        let scale: Vec<_> = (0..k)
            .map(|i| {
                base.row(i)
                    .norm()
                    .max(b.row(i).norm())
                    .max(f64::MIN_POSITIVE)
            })
            .collect();
        let pairs: Vec<_> = (0..k).flat_map(|i| (0..=i).map(move |j| (i, j))).collect();
        let solver = LevenbergMarquardtSolver::new(1e-12, 1e-12, 200)?;
        let fit = solver.solve_least_squares(
            |theta, residuals| {
                set(&mut a, &mut b, theta);
                let diff = &a * &m.sigma * a.transpose() - &b * b.transpose();
                for (&(i, j), value) in pairs.iter().zip(residuals) {
                    *value = diff[(i, j)] / scale[i] / scale[j];
                }
                Ok(())
            },
            &start,
            q,
        )?;
        if !matches!(
            fit.stats.termination_reason,
            LmTerminationReason::ConvergedResidualNorm | LmTerminationReason::StepTooSmall
        ) || fit.stats.final_residual_norm > 1e-8
        {
            return Err(invalid(
                "structural A/B restrictions cannot reproduce the covariance",
            ));
        }
        set(&mut a, &mut b, &fit.params);
        let left = &a * &m.sigma;
        let derivative = Mat::from_fn(q, p, |r, c| {
            let (ia, row, col) = free[c];
            let (i, j) = pairs[r];
            let term = |i: usize| if ia { left[(i, col)] } else { -b[(i, col)] };
            (f64::from(row == i) * term(j) + f64::from(row == j) * term(i)) / scale[i] / scale[j]
        });
        if !matches!(
            condition_svd(derivative, 1e-10)?,
            SvdConditioning::FullRank { .. }
        ) {
            return Err(invalid(
                "A/B covariance derivatives do not locally identify the free parameters",
            ));
        }
    }
    let impact = a
        .clone()
        .lu()
        .solve(&b)
        .ok_or_else(|| invalid("structural A must be nonsingular"))?;
    Ok((impact, a, b))
}

// Householder completion. Only the selected column is identified. The other
// columns are deterministic orthogonal nuisance directions for reconstruction.
pub(super) fn complete(mut direction: DVector<f64>, target: usize) -> Result<Mat> {
    let k = direction.len();
    let norm = direction.norm();
    if !norm.is_finite() || norm == 0. {
        return Err(invalid("unresolved structural direction"));
    }
    direction /= norm;
    let sign = if direction[target] >= 0. { 1. } else { -1. };
    direction[target] += sign;
    direction /= direction.norm();
    let mut q = Mat::identity(k, k) - 2. * &direction * direction.transpose();
    q.column_mut(target).scale_mut(-sign);
    Ok(q)
}

fn spectral(m: &Model, target: usize, lower: f64, upper: f64, intervals: usize) -> Result<Mat> {
    if !(lower >= 0. && lower < upper && upper <= std::f64::consts::PI) || intervals < 2 {
        return Err(invalid(
            "use at least two intervals and a positive-width band in [0, pi]",
        ));
    }
    m.stationary()?;
    let k = m.k;
    check_work(
        intervals.saturating_mul(k * k * (k + m.lags.len())),
        "frequency share",
    )?;
    let mut matrix = Mat::zeros(k, k);
    let impact = m.chol.map(|x| Complex::new(x, 0.));
    for t in 0..=intervals {
        let frequency = lower + (upper - lower) * t as f64 / intervals as f64;
        let mut polynomial = DMatrix::<Complex<f64>>::identity(k, k);
        for (lag, slopes) in m.lags.iter().enumerate() {
            let angle = (lag + 1) as f64 * frequency;
            let phase = Complex::new(cos(angle), -sin(angle));
            polynomial -= slopes.map(|v| phase * v);
        }
        let transfer = polynomial
            .lu()
            .solve(&impact)
            .ok_or_else(|| invalid("singular transfer matrix in frequency band"))?;
        let weight = if t == 0 || t == intervals { 0.5 } else { 1. };
        for i in 0..k {
            for j in 0..k {
                matrix[(i, j)] +=
                    weight * (transfer[(target, i)] * transfer[(target, j)].conj()).re;
            }
        }
    }
    let trace = matrix.trace();
    if !trace.is_finite() || trace <= 0. {
        return Err(invalid("zero or nonfinite power in the selected band"));
    }
    Ok(matrix / trace)
}

fn horizon(m: &Model, target: usize, start: usize, end: usize) -> Result<Mat> {
    if start == 0 || end < start || end >= m.ma.len() {
        return Err(invalid("require 1 <= start <= end <= horizon"));
    }
    let mut cumulative = Mat::zeros(m.k, m.k);
    let mut objective = cumulative.clone();
    for (i, ma) in m.ma[..end].iter().enumerate() {
        let row = ma.row(target) * &m.chol;
        cumulative += row.transpose() * row;
        if i + 1 >= start {
            objective += &cumulative / cumulative.trace();
        }
    }
    Ok(objective / (end - start + 1) as f64)
}

pub(super) fn maximize(m: &Model, target: usize, zero: bool) -> Result<(Mat, f64)> {
    let k = m.k;
    if target >= k || zero && k < 2 {
        return Err(invalid(
            "invalid maximum-share target or empty restricted space",
        ));
    }
    let objective = match &m.input.method {
        IdentificationMethod::HorizonShare { start, end, .. } => horizon(m, target, *start, *end)?,
        IdentificationMethod::FrequencyShare {
            lower,
            upper,
            intervals,
            ..
        } => spectral(m, target, *lower, *upper, *intervals)?,
        _ => return Err(invalid("expected a maximum-share criterion")),
    };
    let space = if zero {
        complete(m.chol.row(target).transpose(), target)?.remove_column(target)
    } else {
        Mat::identity(k, k)
    };
    let restricted = space.transpose() * objective * &space;
    check_finite(restricted.iter())?;
    let n = restricted.nrows();
    let (eigen, vectors) = symmetric_eigen(&flat(&restricted), n, f64::EPSILON, 1000)
        .map_err(|_| invalid("maximum-share eigenproblem is unresolved"))?;
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by(|&a, &b| eigen[b].total_cmp(&eigen[a]));
    let best = order[0];
    let share = eigen[best];
    if share <= 1e-12 || n > 1 && share - eigen[order[1]] <= 1e-10 * share {
        return Err(invalid(
            "maximum share has no distinct positive leading direction",
        ));
    }
    let mut direction = space * DVector::from_fn(n, |i, _| vectors[i * n + best]);
    // Positive first resolved target response. A zero-impact constraint
    // moves this normalization to a later response.
    let impact = &m.chol * &direction;
    let first =
        m.ma.iter()
            .map(|ma| (ma * &impact)[target])
            .find(|v| v.abs() > 1e-10 * m.chol.row(target).norm())
            .unwrap_or_else(|| impact[impact.iamax()]);
    if first < 0. {
        direction *= -1.;
    }
    Ok((&m.chol * complete(direction, target)?, share))
}
