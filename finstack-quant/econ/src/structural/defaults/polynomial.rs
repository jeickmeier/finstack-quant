//! Polynomial Bellman envelope on one bounded scalar control. Composition
//! with Chebyshev polynomials leaves a polynomial in the normalized action.
use super::{
    collocation::{CollocationSpec, ProjectionTerm, invalid},
    grid::{Grid, Quadrature},
};
use finstack_quant_core::{Error, Result, math::elementary::powi};

type Poly = Vec<f64>;
pub(super) const DEGREE: usize = 24;

fn add(out: &mut Poly, p: &[f64], scale: f64) {
    if out.len() < p.len() {
        out.resize(p.len(), 0.);
    }
    for (a, b) in out.iter_mut().zip(p) {
        *a += scale * b;
    }
}

fn product(a: &[f64], b: &[f64]) -> Poly {
    let mut p = vec![0.; a.len() + b.len() - 1];
    for (j, &w) in a.iter().enumerate() {
        for (v, x) in p[j..].iter_mut().zip(b) {
            *v += w * x;
        }
    }
    p
}

fn eval(p: &[f64], x: f64) -> f64 {
    p.iter().rev().fold(0., |y, b| x.mul_add(y, *b))
}
fn derivative(p: &[f64]) -> Poly {
    p.iter()
        .enumerate()
        .skip(1)
        .map(|(i, &b)| i as f64 * b)
        .collect()
}

fn roots(p: &[f64]) -> Vec<f64> {
    let Some(n) = p.iter().rposition(|x| *x != 0.) else {
        return vec![];
    };
    if n == 0 {
        return vec![];
    }
    if n == 1 {
        let r = -p[0] / p[1];
        return if (-1.0..1.).contains(&r) {
            vec![r]
        } else {
            vec![]
        };
    }
    // Critical points partition the interval into monotone pieces.
    let mut cuts = vec![-1.];
    cuts.extend(roots(&derivative(&p[..=n])));
    cuts.push(1.);
    let mut out = vec![];
    for pair in cuts.windows(2) {
        let (mut l, mut h) = (pair[0], pair[1]);
        let (fl, fh) = (eval(p, l), eval(p, h));
        if fl == 0. {
            out.push(l);
            continue;
        }
        if (fl < 0.) == (fh < 0.) || fh == 0. {
            continue;
        }
        for _ in 0..60 {
            let mid = (l + h) * 0.5;
            if (eval(p, mid) < 0.) == (fl < 0.) {
                l = mid;
            } else {
                h = mid;
            }
        }
        out.push((l + h) * 0.5);
    }
    out
}

// Translate the input polynomial from physical control into t ∈ [-1,1].
fn physical(
    terms: &[ProjectionTerm],
    states: &[f64],
    shocks: &[f64],
    bounds: [f64; 2],
) -> Result<Poly> {
    let mut raw = vec![0.];
    for term in terms {
        let mut k = term.coefficient;
        for (x, &degree) in states
            .iter()
            .zip(&term.powers)
            .chain(shocks.iter().zip(&term.powers[states.len() + 1..]))
        {
            k *= powi(*x, degree as i32);
        }
        let action = term.powers[states.len()];
        if raw.len() <= action {
            raw.resize(action + 1, 0.);
        }
        raw[action] += k;
    }
    let radius = (bounds[1] - bounds[0]) * 0.5;
    let mut poly = vec![0.];
    for &k in raw.iter().rev() {
        if poly.len() > 1 || poly[0] != 0. {
            poly = product(&poly, &[bounds[0] + radius, radius]);
        }
        poly[0] += k;
    }
    crate::check_finite(&poly)?;
    Ok(poly)
}

fn laws(spec: &CollocationSpec, x: &[f64], shock: &[f64]) -> Result<Vec<Poly>> {
    spec.transition
        .iter()
        .map(|terms| physical(terms, x, shock, spec.control_bounds))
        .collect()
}

pub(super) fn transform(spec: &CollocationSpec, t: f64) -> f64 {
    let [l, h] = spec.control_bounds;
    l + (h - l) * 0.5 * (1. + t)
}

pub(super) fn normalized(spec: &CollocationSpec, control: f64) -> f64 {
    let [l, h] = spec.control_bounds;
    2. * (control - l) / (h - l) - 1.
}

pub(super) fn step(spec: &CollocationSpec, x: &[f64], t: f64, shock: &[f64]) -> Result<Vec<f64>> {
    let next: Vec<_> = laws(spec, x, shock)?.iter().map(|p| eval(p, t)).collect();
    crate::check_finite(&next)?;
    Ok(next)
}

pub(super) fn escaped(spec: &CollocationSpec, x: &[f64]) -> bool {
    x.iter()
        .zip(&spec.bounds)
        .any(|(&v, &[l, h])| v < l || v > h)
}

pub(super) struct Envelope {
    immediate: Poly,
    expected: Vec<Poly>,
    transitions: Vec<Vec<Poly>>,
}

impl Envelope {
    pub(super) fn new(
        spec: &CollocationSpec,
        grid: &Grid,
        quad: &Quadrature,
        x: &[f64],
    ) -> Result<Self> {
        let mut immediate = vec![0.];
        let mut expected = vec![vec![0.]; grid.nodes.len()];
        let mut transitions = vec![];
        for (shock, w) in &quad.nodes {
            add(
                &mut immediate,
                &physical(&spec.reward, x, shock, spec.control_bounds)?,
                *w,
            );
            let next = laws(spec, x, shock)?;
            let mut tables = vec![];
            for (j, (p, &[lo, hi])) in next.iter().zip(&spec.bounds).enumerate() {
                let mut index = vec![-1. - 2. * lo / (hi - lo)];
                add(&mut index, p, 2. / (hi - lo));
                let largest = grid
                    .powers
                    .iter()
                    .map(|powers| powers[j])
                    .max()
                    .unwrap_or_default();
                let mut basis = vec![vec![1.], index];
                for degree in 2..=largest {
                    let mut v = product(&basis[degree - 1], &basis[1]);
                    for a in &mut v {
                        *a *= 2.;
                    }
                    add(&mut v, &basis[degree - 2], -1.);
                    basis.push(v);
                }
                tables.push(basis);
            }
            for (col, powers) in expected.iter_mut().zip(&grid.powers) {
                let mut v = vec![spec.discount * w];
                for (table, &power) in tables.iter().zip(powers) {
                    v = product(&v, &table[power]);
                    if v.len() > DEGREE + 1 {
                        return Err(invalid(
                            "Composite projection exceeds degree 24 in the control",
                        ));
                    }
                }
                add(col, &v, 1.);
            }
            transitions.push(next);
        }
        crate::check_finite(immediate.iter().chain(expected.iter().flatten()))?;
        Ok(Self {
            immediate,
            expected,
            transitions,
        })
    }

    pub(super) fn objective(&self, coefficients: &[f64]) -> Result<Poly> {
        let mut p = self.immediate.clone();
        for (v, &weight) in self.expected.iter().zip(coefficients) {
            add(&mut p, v, weight);
        }
        crate::check_finite(&p)?;
        Ok(p)
    }

    pub(super) fn jacobian(&self, t: f64, basis: &[f64]) -> Vec<f64> {
        basis
            .iter()
            .zip(&self.expected)
            .map(|(a, b)| a - eval(b, t))
            .collect()
    }

    pub(super) fn escapes(&self, spec: &CollocationSpec, t: f64) -> usize {
        self.transitions
            .iter()
            .filter(|law| {
                law.iter().zip(&spec.bounds).any(|(p, &[l, h])| {
                    let z = eval(p, t);
                    z < l || z > h
                })
            })
            .count()
    }
}

pub(super) fn maximize(p: &[f64]) -> Result<(f64, f64)> {
    let mut best = f64::NEG_INFINITY;
    let mut t = -1.;
    for x in std::iter::once(-1.)
        .chain(roots(&derivative(p)))
        .chain([1.])
    {
        let value = eval(p, x);
        if !value.is_finite() {
            return Err(Error::Computation("Projection objective overflow".into()));
        }
        if value > best {
            t = x;
            best = value;
        }
    }
    Ok((t, best))
}

pub(super) fn euler(spec: &CollocationSpec, p: &[f64], action: f64) -> Result<f64> {
    let [l, h] = spec.control_bounds;
    let t = normalized(spec, action.clamp(l, h));
    let slope = eval(&derivative(p), t) * 2. / (h - l);
    let residual = action - (action + slope).clamp(l, h);
    crate::ensure_finite_computation(residual.abs(), "Euler residual overflow")
}
