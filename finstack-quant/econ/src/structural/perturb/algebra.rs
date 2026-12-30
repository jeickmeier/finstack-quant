//! Symmetric powers and generalized Sylvester solves without Kronecker matrices.
//!
//! Index each unordered monomial once. Preserve that ordering when moving between
//! coefficient systems and the evaluated policy.

use crate::{check_work, check_workspace};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

pub(super) type Matrix = DMatrix<f64>;

pub(super) fn invalid() -> Error {
    Error::Validation(
        "Perturbation needs a unique first-order policy and resolved derivative recursions".into(),
    )
}

pub(super) fn finite(x: &Matrix) -> Result<()> {
    if x.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Error::Computation(
            "Nonfinite perturbation coefficient".into(),
        ))
    }
}

pub(super) struct Budget {
    work: usize,
}

impl Budget {
    pub(super) fn start(n: usize, k: usize, order: usize) -> Result<Self> {
        if n == 0 || !(1..=3).contains(&order) {
            return Err(invalid());
        }
        let d = n.saturating_add(k);
        let l = n.saturating_mul(3).saturating_add(k);
        let terms = match order {
            1 => d,
            2 => d.saturating_mul(d.saturating_add(1)) / 2,
            _ => {
                d.saturating_mul(d.saturating_add(1))
                    .saturating_mul(d.saturating_add(2))
                    / 6
            }
        };
        let tensor = n.saturating_mul(l.saturating_pow(order as u32));
        check_workspace(
            tensor
                .saturating_mul(6)
                .saturating_add(terms.saturating_pow(2).saturating_mul(4))
                .saturating_add(terms.saturating_mul(l).saturating_mul(32))
                .saturating_add(n.saturating_mul(l.saturating_pow(2)).saturating_mul(6)),
        )?;
        let mut budget = Self { work: 0 };
        budget.charge(tensor)?;
        Ok(budget)
    }
    pub(super) fn charge(&mut self, work: usize) -> Result<()> {
        self.work = self.work.saturating_add(work);
        check_work(self.work, "Stochastic policy derivatives")
    }
}

pub(super) fn pairs(d: usize) -> Vec<Vec<usize>> {
    (0..d)
        .flat_map(|i| (i..d).map(move |j| vec![i, j]))
        .collect()
}

pub(super) fn triples(d: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for i in 0..d {
        for j in i..d {
            for k in j..d {
                out.push(vec![i, j, k])
            }
        }
    }
    out
}

pub(super) fn pair(d: usize, i: usize, j: usize) -> usize {
    i * d - i * (i + 1) / 2 + j
}

// Row u, column v gives the coefficient on monomial v in monomial u(Tx).
// Split out the first distinct factor in v to count each permutation once.
fn coefficient(t: &Matrix, u: &[usize], v: &[usize]) -> f64 {
    let two = |a: usize, b: usize, i: usize, j: usize| {
        let mut x = t[(a, i)] * t[(b, j)];
        if i != j {
            x += t[(a, j)] * t[(b, i)]
        }
        x
    };
    match (u, v) {
        (&[a], &[i]) => t[(a, i)],
        (&[a, b], &[i, j]) => two(a, b, i, j),
        (&[a, b, c], &[i, j, k]) => {
            let mut x = t[(a, i)] * two(b, c, j, k);
            if i != j {
                x += t[(a, j)] * two(b, c, i, k)
            }
            if j != k {
                x += t[(a, k)] * two(b, c, i, j)
            }
            x
        }
        _ => 0.,
    }
}

pub(super) fn power(t: &Matrix, terms: &[Vec<usize>]) -> Matrix {
    Matrix::from_fn(terms.len(), terms.len(), |i, j| {
        coefficient(t, &terms[i], &terms[j])
    })
}

// Coefficients are ordinary polynomial multipliers, including the factorial
// divisors. The symmetric power, rather than T itself, acts on their columns.
pub(super) fn inverse(a: &Matrix) -> Result<Matrix> {
    finite(a)?;
    let eye = Matrix::identity(a.nrows(), a.nrows());
    let inv = a.clone().full_piv_lu().solve(&eye).ok_or_else(invalid)?;
    finite(&inv)?;
    let discrepancy = a * &inv - eye;
    finite(&discrepancy)?;
    if a.amax() * inv.amax() * a.nrows() as f64 > 1e12 || discrepancy.amax() > 1e-9 {
        return Err(invalid());
    }
    Ok(inv)
}

pub(super) fn check(e: &Matrix, scale: f64) -> Result<f64> {
    finite(e)?;
    let error = e.amax() / scale.max(1.);
    if !scale.is_finite() || error > 1e-9 {
        return Err(Error::Computation(
            "Unresolved perturbation equation residual".into(),
        ));
    }
    Ok(error)
}

pub(super) struct Sylvester {
    pub current: Matrix,
    pub lead: Matrix,
    pub t: Matrix,
}

impl Sylvester {
    /// Solve M X + L X Sym(T) = rhs by doubling in the small factors.
    pub(super) fn solve(
        &self,
        terms: &[Vec<usize>],
        rhs: &Matrix,
        budget: &mut Budget,
    ) -> Result<(Matrix, f64)> {
        let inv = inverse(&self.current)?;
        let mut a = -&inv * &self.lead;
        let mut t = self.t.clone();
        let mut x = &inv * rhs;
        let m = terms.len();
        let n = a.nrows();
        let d = t.nrows();
        let degree = terms[0].len() as i32;
        let iteration = m
            .saturating_pow(2)
            .saturating_mul(n + 12)
            .saturating_add(n.saturating_pow(2).saturating_mul(m))
            .saturating_add(d.saturating_pow(3).saturating_mul(2));
        for _ in 0..64 {
            budget.charge(iteration)?;
            finite(&a)?;
            finite(&t)?;
            finite(&x)?;
            // Test contraction independently of the right-hand side. A zero
            // forcing term does not establish uniqueness.
            let bound = a.amax()
                * n as f64
                * finstack_quant_core::math::elementary::powi(t.amax() * d as f64, degree);
            if bound <= 1e-14 {
                let next = &x * power(&self.t, terms);
                let error = check(&(&self.current * &x + &self.lead * next - rhs), rhs.amax())?;
                return Ok((x, error));
            }
            x += &a * &x * power(&t, terms);
            a = &a * &a;
            t = &t * &t;
        }
        Err(invalid())
    }
}
