//! Match coefficients of the conditional residual under Gaussian innovations.
//! In ordinary monomials with z=(lag, innovation) and innovation scale s,
//! y = Az + Q(z) + s²q + C(z) + s²rz. The residual tensors use raw
//! derivatives. Every repeated index factorial is applied exactly once.

use super::algebra::{Budget, Matrix, Sylvester, check, inverse, pair, pairs, power, triples};
use crate::{ModelSpec, steady_state, structural::model::tensors};
use finstack_quant_core::Result;

pub(super) struct Coefficients {
    pub pairs: Vec<Vec<usize>>,
    pub triples: Vec<Vec<usize>>,
    pub quadratic: Matrix,
    pub cubic: Matrix,
    pub risk: Matrix,
    pub slope: Matrix,
    pub residual: f64,
}

struct Directions {
    system: Sylvester,
    // Derivatives of (lag, current, lead, innovation) with respect to
    // current z followed by the independent *next* innovation.
    first: Matrix,
    hessian: Vec<Matrix>,
    trace: Matrix,
}

pub(super) fn solve(
    model: &ModelSpec,
    levels: &[f64],
    p: &Matrix,
    b: &Matrix,
    order: usize,
    budget: &mut Budget,
) -> Result<Coefficients> {
    let n = p.nrows();
    let k = b.ncols();
    let d = n + k;
    let l = 3 * n + k;
    let mut out = Coefficients {
        pairs: vec![],
        triples: vec![],
        quadratic: Matrix::zeros(n, 0),
        cubic: Matrix::zeros(n, 0),
        risk: Matrix::zeros(n, 1),
        slope: Matrix::zeros(n, d),
        residual: 0.,
    };
    if order == 1 {
        return Ok(out);
    }
    budget.charge(n.saturating_mul(l.saturating_pow(3)).saturating_mul(4))?;
    let state = steady_state(model)?;
    let (h, g) = tensors(model, levels, order)?;
    let lead = Matrix::from_row_slice(n, n, &state.lead);
    let current = Matrix::from_row_slice(n, n, &state.current) + &lead * p;
    let mut t = Matrix::zeros(d, d);
    t.view_mut((0, 0), (n, n)).copy_from(p);
    t.view_mut((0, n), (n, k)).copy_from(b);
    let mut first = Matrix::zeros(l, d + k);
    first.view_mut((0, 0), (n, n)).fill_with_identity();
    first.view_mut((n, 0), (n, d)).copy_from(&t.rows(0, n));
    first
        .view_mut((2 * n, 0), (n, d))
        .copy_from(&(p * t.rows(0, n)));
    first.view_mut((2 * n, d), (n, k)).copy_from(b);
    first.view_mut((3 * n, n), (k, k)).fill_with_identity();
    let system = Sylvester { current, lead, t };
    out.pairs = pairs(d);
    let mut rhs = Matrix::zeros(n, out.pairs.len());
    let mut risk = Matrix::zeros(n, 1);
    let mut hessian = Vec::with_capacity(n);
    for (e, block) in h.chunks_exact(l * l).enumerate() {
        let left = first.transpose() * Matrix::from_row_slice(l, l, block);
        let pullback = &left * &first;
        for (j, axes) in out.pairs.iter().enumerate() {
            rhs[(e, j)] = -pullback[(axes[0], axes[1])] / if axes[0] == axes[1] { 2. } else { 1. };
        }
        for s in d..d + k {
            risk[(e, 0)] -= 0.5 * pullback[(s, s)];
        }
        hessian.push(left);
    }
    (out.quadratic, out.residual) = system.solve(&out.pairs, &rhs, budget)?;
    let mut trace = Matrix::zeros(n, 1);
    for s in n..d {
        trace += out.quadratic.column(pair(d, s, s));
    }
    risk -= &system.lead * &trace;
    let constant = &system.current + &system.lead;
    out.risk = inverse(&constant)? * &risk;
    out.residual = out
        .residual
        .max(check(&(constant * &out.risk - &risk), risk.amax())?);
    if order == 3 {
        Directions {
            system,
            first,
            hessian,
            trace,
        }
        .third(p, &g, &mut out, budget)?;
    }
    Ok(out)
}

impl Directions {
    // Split a second-order residual argument into deterministic monomials
    // and the variance term after averaging the future shock.
    fn second(&self, p: &Matrix, out: &Coefficients) -> (Matrix, Matrix) {
        let n = p.nrows();
        let l = self.first.nrows();
        let q = &out.quadratic;
        let mut z = Matrix::zeros(l, out.pairs.len());
        let mut risk = Matrix::zeros(l, 1);
        z.rows_mut(n, n).copy_from(q);
        z.rows_mut(2 * n, n)
            .copy_from(&(p * q + q * power(&self.system.t, &out.pairs)));
        risk.rows_mut(n, n).copy_from(&out.risk);
        risk.rows_mut(2 * n, n)
            .copy_from(&(p * &out.risk + &out.risk + &self.trace));
        (z, risk)
    }

    fn third(
        &self,
        p: &Matrix,
        raw: &[f64],
        out: &mut Coefficients,
        budget: &mut Budget,
    ) -> Result<()> {
        let n = p.nrows();
        let t = &self.system.t;
        let d = t.nrows();
        let l = self.first.nrows();
        let k = d - n;
        out.triples = triples(d);
        let count = out.triples.len();
        let m = out.pairs.len();
        budget.charge(
            m.saturating_pow(2)
                .saturating_mul(n + 4)
                .saturating_add(
                    n.saturating_mul(l.saturating_pow(2))
                        .saturating_mul(m)
                        .saturating_mul(4),
                )
                .saturating_add(n.saturating_mul(count).saturating_mul(8)),
        )?;
        let (z, risk) = self.second(p, out);
        let mut rhs = Matrix::zeros(n, count);
        let mut slope = Matrix::zeros(n, d);
        // DQ(Tz) times the second-order shift in next period's arguments.
        // Its shock columns also enter the expectation of H(U, Z2).
        let mut propagation = Vec::with_capacity(d);
        for i in 0..d {
            let mut cross = Matrix::zeros(n, d);
            for (col, axes) in out.pairs.iter().enumerate() {
                let (a, b) = (axes[0], axes[1]);
                for y in 0..n {
                    let q = out.quadratic[(y, col)];
                    cross[(y, b)] += q * t[(a, i)];
                    cross[(y, a)] += q * t[(b, i)];
                }
            }
            let effect = &self.system.lead * cross.columns(0, n);
            slope.column_mut(i).copy_from(&(&effect * &out.risk));
            propagation.push(effect * &out.quadratic);
            for (e, h) in self.hessian.iter().enumerate() {
                for s in 0..k {
                    for y in 0..n {
                        slope[(e, i)] += h[(d + s, 2 * n + y)] * cross[(y, n + s)];
                    }
                }
            }
        }
        for (e, block) in raw.chunks_exact(l * l * l).enumerate() {
            // Sparse contractions per residual. No expanded cubic change-of-basis tensor.
            let nnz = block.iter().filter(|&&g| g != 0.).count();
            budget.charge(nnz.saturating_mul(count + d * k).saturating_mul(4))?;
            let entries: Vec<_> = block
                .iter()
                .enumerate()
                .filter(|(_, g)| **g != 0.)
                .map(|(a, &g)| (a / (l * l), a / l % l, a % l, g))
                .collect();
            let y = &self.first;
            let third = |i: usize, j: usize, r: usize| -> f64 {
                entries
                    .iter()
                    .map(|&(a, b, c, g)| g * y[(a, i)] * y[(b, j)] * y[(c, r)])
                    .sum()
            };
            let product = &self.hessian[e] * &z;
            let variance = &self.hessian[e] * &risk;
            let split = |i: usize, j: usize, r: usize| {
                let col = pair(d, j, r);
                product[(i, col)] + propagation[i][(e, col)]
            };
            for (col, axes) in out.triples.iter().enumerate() {
                let (i, j, r) = (axes[0], axes[1], axes[2]);
                let factorial = if i == r {
                    6.
                } else if i == j || j == r {
                    2.
                } else {
                    1.
                };
                let mut value = third(i, j, r) / factorial + split(i, j, r);
                if i != j {
                    value += split(j, i, r);
                }
                if j != r {
                    value += split(r, i, j);
                }
                rhs[(e, col)] = -value;
            }
            for i in 0..d {
                slope[(e, i)] += variance[(i, 0)];
                for s in d..d + k {
                    slope[(e, i)] += 0.5 * third(i, s, s);
                }
            }
        }
        let (c, error) = self.system.solve(&out.triples, &rhs, budget)?;
        let mut trace = Matrix::zeros(n, n);
        for (col, axes) in out.triples.iter().enumerate() {
            let (i, j, r) = (axes[0], axes[1], axes[2]);
            if i < n && j >= n && j == r {
                for y in 0..n {
                    trace[(y, i)] += c[(y, col)];
                }
            }
        }
        slope += &self.system.lead * trace * t.rows(0, n);
        let axes: Vec<_> = (0..d).map(|i| vec![i]).collect();
        let (r, linear_error) = self.system.solve(&axes, &(-slope), budget)?;
        out.cubic = c;
        out.slope = r;
        out.residual = out.residual.max(error).max(linear_error);
        Ok(())
    }
}
