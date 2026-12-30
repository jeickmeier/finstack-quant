//! First-order equilibrium classification and construction of a policy graph. State
//! reduction acts on lag coordinates internally. The returned matrices restore
//! declared variable order for propagation.

use super::{
    PolicyFit, PolicyMethod, PolicySpec, PolicyStatus,
    schur::{C, Matrix, Pencil, backward, decompose, rank, resolution},
};
use crate::{SteadyStateFit, check_work, check_workspace, structural::model::linearize};
use finstack_quant_core::{Error, Result};

fn state_indices(ss: &SteadyStateFit, order: Option<&[String]>) -> Result<Vec<usize>> {
    let n = ss.variables.len();
    let active: Vec<_> = (0..n)
        .filter(|&i| ss.lag.iter().skip(i).step_by(n).any(|&v| v != 0.))
        .collect();
    let Some(order) = order else {
        return Ok(active);
    };
    if order.len() != active.len() {
        return Err(Error::Validation(
            "policy state_order must include every lag variable once".into(),
        ));
    }
    let mut indices = Vec::with_capacity(order.len());
    for name in order {
        let index = active
            .iter()
            .find(|&&i| ss.variables[i] == *name && !indices.contains(&i))
            .ok_or_else(|| {
                Error::Validation(format!("unknown, inactive or repeated policy state {name}"))
            })?;
        indices.push(*index);
    }
    Ok(indices)
}

fn real(x: &Matrix, tol: f64) -> Result<Vec<f64>> {
    let mut out = Vec::with_capacity(x.len());
    for row in x.row_iter() {
        for entry in row.iter() {
            if !entry.is_finite() || entry.im.abs() > tol * entry.re.abs().max(1.) {
                return Err(Error::Computation(
                    "non-real or non-finite policy result".into(),
                ));
            }
            out.push(entry.re);
        }
    }
    Ok(out)
}

fn solve(a: Matrix, b: &Matrix) -> Result<Matrix> {
    if b.is_empty() {
        return Ok(b.clone());
    }
    a.full_piv_lu()
        .solve(b)
        .ok_or_else(|| Error::Computation("singular policy restrictions".into()))
}

// Linearized equation L x(-1) + C x + F E x(+1) + N e = 0.
struct System {
    l: Matrix,
    c: Matrix,
    f: Matrix,
    noise: Matrix,
    select: Matrix,
    a: Matrix,
    b: Matrix,
    psi: Matrix,
}

impl System {
    fn new(ss: &SteadyStateFit, indices: &[usize]) -> Result<Self> {
        let (n, m, k) = (ss.variables.len(), indices.len(), ss.shocks.len());
        let d = m + n;
        check_work(
            128usize.saturating_mul(d.saturating_pow(3)).saturating_add(
                16usize
                    .saturating_mul(d.saturating_pow(2))
                    .saturating_mul(k),
            ),
            "policy solve",
        )?;
        check_workspace(64 * d * d + 24 * d * k + ss.workspace_bytes.div_ceil(size_of::<f64>()))?;
        let block = |values: &[f64], cols| {
            Matrix::from_fn(n, cols, |i, j| C::new(values[i * cols + j], 0.))
        };
        let mut l = block(&ss.lag, n);
        let mut c = block(&ss.current, n);
        let mut f = block(&ss.lead, n);
        let mut noise = block(&ss.innovation, k);
        for i in 0..n {
            let scale = [&l, &c, &f]
                .into_iter()
                .map(|mat| mat.row(i).iter().map(|v| v.re.abs()).fold(0., f64::max))
                .fold(0., f64::max);
            if scale > 0. {
                for mat in [&mut l, &mut c, &mut f, &mut noise] {
                    for entry in mat.row_mut(i).iter_mut() {
                        entry.re /= scale;
                        if !entry.re.is_finite() {
                            return Err(Error::Computation("policy scaling overflow".into()));
                        }
                    }
                }
            }
        }
        // For y_t = [S x_t, E_t x_(t+1)] and forecast error η_t,
        // B y_t = A y_(t−1) + Ψ e_t + A[:,m..] η_t.
        let mut select = Matrix::zeros(m, n);
        let mut a = Matrix::zeros(d, d);
        let mut b = Matrix::identity(d, d);
        let mut psi = Matrix::zeros(d, k);
        for (j, &idx) in indices.iter().enumerate() {
            select[(j, idx)] = C::new(1., 0.);
            a.view_mut((m, j), (n, 1)).copy_from(&(-l.column(idx)));
        }
        a.view_mut((0, m), (m, n)).copy_from(&select);
        a.view_mut((m, m), (n, n)).copy_from(&(-&c));
        b.view_mut((m, m), (n, n)).copy_from(&f);
        psi.rows_mut(m, n).copy_from(&(-&noise));
        Ok(Self {
            l,
            c,
            f,
            noise,
            select,
            a,
            b,
            psi,
        })
    }

    // For independent exogenous lag laws, S G is diagonal with entries
    // given by the equations themselves. Solve (C + rho_j F) G_j = -L_j
    // after the Schur existence and uniqueness tests. This avoids feeding
    // eigenvector roundoff into likelihood differences at nearby parameters.
    fn refine(&self, graph: &mut Matrix, states: &[usize], tol: f64) -> Result<()> {
        let n = self.c.nrows();
        if states.is_empty() || self.f.iter().all(|v| v.re == 0.) {
            return Ok(());
        }
        let persistence = |&s: &usize| {
            let row = (0..n).find(|&i| {
                self.c[(i, s)].re != 0.
                    && self.l[(i, s)].re != 0.
                    && (0..n).all(|j| {
                        self.f[(i, j)].re == 0.
                            && (j == s || (self.c[(i, j)].re == 0. && self.l[(i, j)].re == 0.))
                    })
            })?;
            Some(-self.l[(row, s)].re / self.c[(row, s)].re)
        };
        let Some(rates) = states.iter().map(persistence).collect::<Option<Vec<_>>>() else {
            return Ok(());
        };
        check_work(8 * rates.len() * n.pow(3), "exogenous policy refinement")?;
        for (j, rho) in rates.into_iter().enumerate() {
            let lhs = &self.c + self.f.scale(rho);
            let column = solve(lhs, &(-self.l.columns(states[j], 1)))?;
            let mut original = graph.column_mut(j);
            let gap = (&original - &column).norm() / (1. + column.norm());
            if !gap.is_finite() || gap > tol {
                return Err(Error::Computation(
                    "policy graph disagrees with exogenous state laws".into(),
                ));
            }
            original.copy_from(&column);
        }
        Ok(())
    }

    fn solve(&self, out: &mut PolicyFit, spec: &PolicySpec) -> Result<()> {
        let (m, n) = self.select.shape();
        let d = n + m;
        // A purely backward system can contain nontrivial repeated-root
        // chains when there are at least two lag coordinates. Solving
        // directly preserves triangular structure in these transitions.
        let direct = if m > 1 && self.f.iter().all(|v| *v == C::default()) && rank(&self.c) == n {
            Some(solve(
                self.c.clone(),
                &self.a.view((m, 0), (n, m)).into_owned(),
            )?)
        } else {
            None
        };
        let pair = if let Some(graph) = &direct {
            backward(&self.a, &self.b, &self.select, graph, spec.tolerance)?
        } else {
            match decompose(&self.a, &self.b, spec.tolerance)? {
                Pencil::Regular(pair) => pair,
                Pencil::Singular(defect) => {
                    out.coincident_zero = defect;
                    return Ok(());
                }
            }
        };
        out.schur_residual = Some(pair.residual);
        out.roots = pair.roots;
        for root in &out.roots {
            let Some(r) = root.modulus else {
                out.infinite += 1;
                continue;
            };
            if (r - 1.).abs() <= spec.boundary {
                out.near_boundary += 1;
            }
            if (r - 1.).abs() <= resolution(d) {
                out.unit += 1;
            } else if r < 1. {
                out.stable += 1;
            } else {
                out.unstable += 1;
            }
        }
        let r = out.stable + out.unit;
        let z = pair.z.columns(0, r);
        let state = z.rows(0, m).into_owned();
        let left = pair.q.columns(r, d - r).adjoint();
        let restrictions = &left * &self.a;
        let pi = restrictions.columns(m, n).into_owned();
        let shocks = &left * &self.psi;
        let mut augmented = Matrix::zeros(d - r, n + shocks.ncols());
        augmented.columns_mut(0, n).copy_from(&pi);
        augmented.columns_mut(n, shocks.ncols()).copy_from(&shocks);
        out.rank = rank(&state);
        out.expectational_rank = rank(&pi);
        out.stable_projector = Some(real(&(z * z.adjoint()), spec.tolerance)?);
        if out.rank < m
            || rank(&augmented) > out.expectational_rank
            || out.expectational_rank < d - r
        {
            out.status = PolicyStatus::NoSolution;
            return Ok(());
        }
        out.exists = true;
        if r > m {
            out.status = PolicyStatus::Indeterminate;
            return Ok(());
        }
        let mut graph = if let Some(graph) = direct {
            graph
        } else {
            match spec.method {
                PolicyMethod::Klein if m == 0 => Matrix::zeros(n, 0),
                PolicyMethod::Klein => {
                    solve(state.transpose(), &z.rows(m, n).transpose())?.transpose()
                }
                PolicyMethod::Sims => solve(pi.clone(), &(-restrictions.columns(0, m)))?,
                PolicyMethod::BlanchardKahn => {
                    let jump = pair.z.columns(r, n).adjoint();
                    solve(jump.columns(m, n).into_owned(), &(-jump.columns(0, m)))?
                }
            }
        };
        self.refine(&mut graph, &out.states, spec.tolerance)?;
        let p = graph * &self.select;
        let lhs = &self.c + &self.f * &p;
        let h = if spec.method == PolicyMethod::Sims {
            solve(pi, &(-shocks))?
        } else {
            solve(lhs.clone(), &(-&self.noise))?
        };
        let news = solve(lhs.clone(), &(-&self.f))?;
        let errors = [(&p, &self.l), (&h, &self.noise), (&news, &self.f)]
            .map(|(x, b)| (&lhs * x + b).norm() / (1. + lhs.norm() * x.norm() + b.norm()));
        if errors.iter().any(|v| !v.is_finite() || *v > spec.tolerance) {
            return Err(Error::Computation(
                "policy equation residual exceeds tolerance".into(),
            ));
        }
        out.unique = true;
        out.stationary = out.unit == 0;
        out.status = if out.stationary {
            PolicyStatus::Unique
        } else {
            PolicyStatus::Marginal
        };
        out.residual = Some(errors.into_iter().fold(0., f64::max));
        out.transition = Some(real(&p, spec.tolerance)?);
        out.impact = Some(real(&h, spec.tolerance)?);
        out.anticipation = Some(real(&news, spec.tolerance)?);
        Ok(())
    }
}

/// Linearize a checked equilibrium and solve the first-order expectations system.
///
/// # Arguments
///
/// * `spec` - [`crate::PolicySpec`]. Declare dated equations and a steady-state problem
///   in [`crate::ModelSpec`]. The default reduced Klein solve drops unused lag
///   coordinates. An explicit state order must name each variable with a nonzero lag
///   derivative exactly once, even for an unreduced solve. The root sensitivity band
///   flags proximity to unit modulus without changing the stability test. The numerical
///   tolerance controls the residual checks. Innovations enter in declared model units
///   and the graph acts on deviations from steady state.
///
/// # Returns
///
/// A [`crate::PolicyFit`] reporting the equilibrium status, root counts and available
/// diagnostics. Check `unique` before reading transition and impact matrices and
/// `stationary` before requesting unconditional moments.
///
/// # Errors
///
/// Returns a validation error for invalid models, state order, controls or
/// work limits and a computation error for failed numerical qualification.
/// Nonexistence, indeterminacy and singular pencils return diagnostic fits.
///
/// # References
///
/// - Blanchard and Kahn (1980), [The Solution of Linear Difference Models under
///   Rational Expectations](https://doi.org/10.2307/1912186). Relates unstable
///   directions to forward-looking variables.
/// - Klein (2000), [Using the generalized Schur form to solve a multivariate linear
///   rational expectations
///   model](https://www.sciencedirect.com/science/article/abs/pii/S0165188999000457).
///   The default method extracts a graph from the admissible right subspace.
/// - Sims (2002), [Solving Linear Rational Expectations
///   Models](https://doi.org/10.1023/A:1020517101123). Motivates the forecast-error
///   restrictions used by the Sims option.
///
/// # Examples
///
/// Solve a scalar autoregression and check that the graph supports stationary moments.
///
/// ```
/// use finstack_quant_econ::{ModelEquation, ModelOp::*, ModelSpec, ModelVariable,
///     PolicySpec, PolicyStatus, solve_policy};
///
/// let model = ModelSpec::builder()
///     .variable(ModelVariable { name: "x".into(), ..Default::default() })
///     .shock("e")
///     .equation(ModelEquation {
///         label: "law".into(),
///         residual: vec![Current("x".into()), Lag("x".into()), Constant(0.5),
///                        Mul, Sub, Shock("e".into()), Sub],
///         ..Default::default()
///     });
/// let fit = solve_policy(&PolicySpec::new(model))?;
/// assert_eq!(fit.status, PolicyStatus::Unique);
/// assert!(fit.stationary);
/// assert!(fit.transition.is_some());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn solve_policy(spec: &PolicySpec) -> Result<PolicyFit> {
    if !(spec.boundary > 0. && spec.boundary < 1. && spec.tolerance > 0. && spec.tolerance <= 1e-4)
    {
        return Err(Error::Validation(
            "policy boundary must be in (0,1) and tolerance in (0,1e-4]".into(),
        ));
    }
    let ss = linearize(&spec.model)?;
    let states = state_indices(&ss, spec.state_order.as_deref())?;
    let mut indices = states.clone();
    if !spec.reduce {
        indices.extend((0..ss.variables.len()).filter(|i| !states.contains(i)));
    }
    let system = System::new(&ss, &indices)?;
    let reduced_order = system.a.nrows();
    let mut out = PolicyFit {
        variables: ss.variables,
        shocks: ss.shocks,
        levels: ss.levels,
        transition: None,
        impact: None,
        anticipation: None,
        method: spec.method,
        states,
        status: PolicyStatus::SingularPencil,
        exists: false,
        unique: false,
        stationary: false,
        reduced_order,
        roots: Vec::new(),
        stable: 0,
        unstable: 0,
        infinite: 0,
        coincident_zero: 0,
        unit: 0,
        near_boundary: 0,
        rank: 0,
        expectational_rank: 0,
        schur_residual: None,
        stable_projector: None,
        residual: None,
    };
    system.solve(&mut out, spec)?;
    Ok(out)
}
