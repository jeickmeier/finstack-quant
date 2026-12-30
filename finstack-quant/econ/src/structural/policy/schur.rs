//! Ordered generalized complex Schur factors for a regular pencil A − λB.
//!
//! For M = A − sB invertible, triangularize the solution of M K = B
//! as K = Z T Z*. Then M Z = Q R gives Q* A Z = R (I + s T) and
//! Q* B Z = R T, even if B itself is singular. Unitary adjacent swaps
//! put the admissible roots first before forming Q. Check both original
//! identities and orthogonality to qualify the shift and the reordering.

use super::PolicyRoot;
use finstack_quant_core::{Error, Result};
use nalgebra::{Complex, DMatrix, linalg::Schur};

pub(super) type C = Complex<f64>;
pub(super) type Matrix = DMatrix<C>;

pub(super) struct Pair {
    pub z: Matrix,
    pub q: Matrix,
    pub residual: f64,
    pub roots: Vec<PolicyRoot>,
}

pub(super) enum Pencil {
    Regular(Pair),
    Singular(usize),
}

pub(super) fn resolution(d: usize) -> f64 {
    128. * f64::EPSILON * d as f64
}

pub(super) fn rank(x: &Matrix) -> usize {
    if x.is_empty() {
        return 0;
    }
    let threshold = resolution(x.nrows().max(x.ncols()));
    let u = x.clone().full_piv_lu().u();
    (0..u.nrows().min(u.ncols()))
        .filter(|&i| u[(i, i)].norm_sqr() > threshold * threshold)
        .count()
}

const INFINITE: PolicyRoot = PolicyRoot {
    real: None,
    imaginary: None,
    modulus: None,
};

fn root(t: C, shift: Option<f64>, eps: f64) -> PolicyRoot {
    let value = match shift {
        Some(_) if t.norm_sqr() <= eps * eps => return INFINITE,
        Some(s) => C::new(s, 0.) + C::new(1., 0.) / t,
        None => t,
    };
    PolicyRoot {
        real: Some(value.re),
        imaginary: Some(value.im),
        modulus: Some(value.norm_sqr().sqrt()),
    }
}

fn rotate_columns(mat: &mut Matrix, j: usize, x: C, y: C) {
    for i in 0..mat.nrows() {
        let (a, b) = (mat[(i, j)], mat[(i, j + 1)]);
        mat[(i, j)] = a * x + b * y;
        mat[(i, j + 1)] = b * x.conj() - a * y.conj();
    }
}

fn ordered(
    mut t: Matrix,
    mut z: Matrix,
    shift: Option<f64>,
) -> Result<(Matrix, Matrix, Vec<PolicyRoot>)> {
    let d = t.nrows();
    let mut roots: Vec<_> = (0..d)
        .map(|i| root(t[(i, i)], shift, resolution(d)))
        .collect();
    // A two-by-two upper triangular block with diagonal a,d and coupling
    // b has eigenvector (b,d−a) for d. Complete it to a unitary basis.
    for i in 1..d {
        for j in (0..i).rev() {
            let left = roots[j].modulus.unwrap_or(f64::INFINITY);
            let right = roots[j + 1].modulus.unwrap_or(f64::INFINITY);
            if left <= right {
                break;
            }
            let (u, v) = (t[(j, j + 1)], t[(j + 1, j + 1)] - t[(j, j)]);
            let norm = (u.norm_sqr() + v.norm_sqr()).sqrt();
            if !norm.is_finite() || norm == 0. {
                return Err(Error::Computation(
                    "generalized Schur reordering failed".into(),
                ));
            }
            let (x, y) = (u / norm, v / norm);
            rotate_columns(&mut t, j, x, y);
            rotate_columns(&mut z, j, x, y);
            for col in 0..d {
                let (a, b) = (t[(j, col)], t[(j + 1, col)]);
                t[(j, col)] = x.conj() * a + y.conj() * b;
                t[(j + 1, col)] = x * b - y * a;
            }
            t[(j + 1, j)] = C::default();
            roots.swap(j, j + 1);
        }
    }
    Ok((t, z, roots))
}

// The zero eigenvalues of K are the infinite roots of the pencil. A Jordan
// chain at zero can split into spurious small nonzero eigenvalues under QR
// iteration. Restrict K to its range until the active block is invertible.
// Each discarded orthogonal complement contributes a zero diagonal block.
fn triangularize(k: &Matrix, mut work: usize) -> Result<(Matrix, Matrix)> {
    let d = k.nrows();
    let mut z = Matrix::identity(d, d);
    let mut block = k.clone();
    let mut active = d;
    while active > 0 {
        let qr = block.clone().col_piv_qr();
        let retained = qr
            .r()
            .diagonal()
            .iter()
            .take_while(|v| v.re > resolution(d))
            .count();
        if retained == 0 {
            active = 0;
            break;
        }
        if retained == active {
            let (q, _) = Schur::try_new(block, 8. * f64::EPSILON, 100 * d)
                .ok_or_else(|| {
                    Error::Computation("policy Schur iteration failed to converge".into())
                })?
                .unpack();
            let basis = z.columns(0, active) * q;
            z.columns_mut(0, active).copy_from(&basis);
            break;
        }
        work = work.saturating_add(8 * d * active * active);
        crate::check_work(work, "policy pencil deflation")?;
        let q = qr.q();
        let basis = z.columns(0, active) * &q;
        z.columns_mut(0, active).copy_from(&basis);
        let range = q.columns(0, retained);
        block = range.adjoint() * block * range;
        active = retained;
    }
    // Validate against the original pencil after projecting out subdiagonal
    // round-off. A failed triangularization must fail the residual test.
    let mut t = (z.adjoint() * k * &z).upper_triangle();
    for i in active..d {
        t[(i, i)] = C::default();
    }
    Ok((t, z))
}

fn qualify(
    a: &Matrix,
    b: &Matrix,
    q: &Matrix,
    z: &Matrix,
    ra: Matrix,
    rb: Matrix,
    tol: f64,
) -> Result<f64> {
    let eye = Matrix::identity(a.nrows(), a.nrows());
    let residuals = [
        (q * ra * z.adjoint() - a).norm() / a.norm().max(1.),
        (q * rb * z.adjoint() - b).norm() / b.norm().max(1.),
        (q.adjoint() * q - &eye).norm(),
        (z.adjoint() * z - eye).norm(),
    ];
    if residuals.iter().any(|v| !v.is_finite() || *v > tol) {
        return Err(Error::Computation(
            "policy Schur residual exceeds tolerance".into(),
        ));
    }
    Ok(residuals.into_iter().fold(0., f64::max))
}

// Preserve a triangular transition under arbitrary state permutations.
// Orthogonal reductions of dense representations of a defective Jordan
// block can split a repeated root by orders of magnitude more than epsilon.
fn finite_schur(state: Matrix) -> Result<(Matrix, Matrix)> {
    let m = state.nrows();
    let mut remaining = vec![true; m];
    let mut basis = Matrix::zeros(m, m);
    for j in 0..m {
        let next = (0..m).find(|&i| {
            remaining[i] && (0..m).all(|r| r == i || !remaining[r] || state[(r, i)] == C::default())
        });
        let Some(i) = next else {
            return Schur::try_new(state, 8. * f64::EPSILON, 100 * m)
                .map(|s| s.unpack())
                .ok_or_else(|| {
                    Error::Computation("policy state Schur iteration failed to converge".into())
                });
        };
        basis[(i, j)] = C::new(1., 0.);
        remaining[i] = false;
    }
    let t = basis.adjoint() * state * &basis;
    Ok((basis, t))
}

// For a purely backward law x = G S x(-1), reduce S G directly before
// completing the graph [I; G] to an orthogonal basis. The left basis
// consists of the state Schur vectors and a QR of the static block.
pub(super) fn backward(
    a: &Matrix,
    b: &Matrix,
    select: &Matrix,
    graph: &Matrix,
    tol: f64,
) -> Result<Pair> {
    let (m, n) = select.shape();
    let (basis, t) = finite_schur(select * graph)?;
    let (_, basis, mut roots) = ordered(t, basis, None)?;
    roots.resize(m + n, INFINITE);
    let mut lift = Matrix::identity(m + n, m + n);
    lift.view_mut((0, 0), (m, m)).copy_from(&basis);
    lift.view_mut((m, 0), (n, m)).copy_from(&(graph * &basis));
    let z = lift.qr().q();
    let az = a * &z;
    let mut q = Matrix::zeros(m + n, m + n);
    q.view_mut((0, 0), (m, m)).copy_from(&basis);
    q.view_mut((m, m), (n, n))
        .copy_from(&az.view((m, m), (n, n)).into_owned().qr().q());
    let ra = (q.adjoint() * az).upper_triangle();
    let rb = (q.adjoint() * b * &z).upper_triangle();
    let residual = qualify(a, b, &q, &z, ra, rb, tol)?;
    Ok(Pair {
        q,
        z,
        roots,
        residual,
    })
}

// A regular d-dimensional pencil cannot be singular at d+1 distinct shifts.
// Return the largest rank observed when no nonsingular shift is available.
pub(super) fn decompose(a: &Matrix, b: &Matrix, tol: f64) -> Result<Pencil> {
    let d = a.nrows();
    let mut best = 0;
    for j in 0..=d {
        let work = (128 + 4 * j) * d.saturating_pow(3);
        crate::check_work(work, "policy pencil")?;
        let s = (1.5 + (j / 2) as f64) * if j % 2 == 0 { -1. } else { 1. };
        let shift = C::new(s, 0.);
        let m = a - b * shift;
        let factor = m.clone().full_piv_lu();
        let threshold = resolution(d) * s.abs();
        let r = factor
            .u()
            .diagonal()
            .iter()
            .filter(|p| p.norm_sqr() > threshold * threshold)
            .count();
        best = best.max(r);
        if r < d {
            continue;
        }
        let k = factor
            .solve(b)
            .ok_or_else(|| Error::Computation("singular shift in policy pencil".into()))?;
        let (t, z) = triangularize(&k, work)?;
        let (t, z, roots) = ordered(t, z, Some(s))?;
        let (q, r) = (m * &z).qr().unpack();
        let rb = &r * t;
        let ra = &rb * shift + r;
        let residual = qualify(a, b, &q, &z, ra, rb, tol)?;
        return Ok(Pencil::Regular(Pair {
            q,
            z,
            residual,
            roots,
        }));
    }
    Ok(Pencil::Singular(d - best))
}
