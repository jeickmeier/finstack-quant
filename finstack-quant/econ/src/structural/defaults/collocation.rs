//! Damped Newton solution of a stochastic scalar-control Bellman equation.
//!
//! State nodes identify coefficients. Independent probes evaluate approximation error
//! between nodes, so a converged solve may still require a higher order or further
//! refinement.

use super::{
    grid::{Grid, MAX_LEVEL, MAX_NODES, ProjectionGrid, Quadrature},
    polynomial::{self, DEGREE, Envelope},
};
use crate::{check_finite, check_names, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::scaled_dot};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One term of a polynomial reward or transition law in physical coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionTerm {
    /// Finite signed weight applied to the product of powers in physical units.
    pub coefficient: f64,
    /// Integer powers in state, scalar control, then standard normal shock order.
    /// Each entry is between zero and twelve inclusive.
    pub powers: Vec<usize>,
}

/// Paired generalized impulses using identical future standard normal innovations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollocationImpulse {
    /// One starting level per declared state within its approximation bounds, shared
    /// across all path pairs.
    pub initial: Vec<f64>,
    /// Additive shock increment at the first transition, one entry per innovation.
    pub shock: Vec<f64>,
    /// One or more paths of standardized innovations, each with the same positive date
    /// count and one entry per declared shock per date. Both branches reuse these
    /// draws.
    pub paths: Vec<Vec<Vec<f64>>>,
}

/// A discounted stochastic optimization problem on a rectangular state domain.
///
/// Supply reward and transition monomials in physical units. [`crate::collocation()`]
/// returns Chebyshev coefficients on the transformed domain. Use probes away from the
/// fitting nodes to check whether refinement is needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollocationSpec {
    /// One to eight state labels in the order of bounds, transition laws and probes.
    /// All state, control and innovation names must be distinct.
    pub states: Vec<String>,
    /// Bounded scalar control chosen before the new innovations arrive.
    pub control: String,
    /// At most four independent standard normal innovations, in polynomial and impulse
    /// order. Leave empty for deterministic laws.
    pub shocks: Vec<String>,
    /// Finite increasing lower and upper state levels, one pair per state.
    pub bounds: Vec<[f64; 2]>,
    /// Finite increasing lower and upper control levels.
    pub control_bounds: [f64; 2],
    /// Nonempty list of monomials summed into the one-period reward before taking
    /// expectations.
    pub reward: Vec<ProjectionTerm>,
    /// One list of polynomial terms for each next state, in label order.
    pub transition: Vec<Vec<ProjectionTerm>>,
    /// Per-period continuation weight in [0,1). Zero selects the current reward alone.
    pub discount: f64,
    /// Chebyshev extrema or a downward-closed anisotropic Smolyak grid.
    pub grid: ProjectionGrid,
    /// One tensor degree (1–12) or Smolyak directional level (1–5) per state. The
    /// constructed grid may contain at most 256 nodes.
    pub orders: Vec<usize>,
    /// Normal quadrature order per shock, one of 5, 7, 10, 15 or 20. The joint rule
    /// may contain at most 1,024 nodes.
    pub quadrature: usize,
    /// Positive absolute nodal Bellman tolerance and off-grid refinement target.
    pub tolerance: f64,
    /// Positive maximum number of damped Newton steps per grid.
    pub max_iterations: usize,
    /// Nonempty validation sample in physical state order, one point per row.
    pub probes: Vec<Vec<f64>>,
    /// Maximum extra Smolyak index blocks, zero by default and at most sixteen. Use
    /// zero on tensor grids.
    #[serde(default)]
    pub adaptive_refinements: usize,
    /// Optional paired experiment requiring at least one shock. Omit to return just
    /// the fitted policy and approximation diagnostics.
    pub impulse: Option<CollocationImpulse>,
}

/// Residuals and cost of one solved grid, including the initial grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refinement {
    /// Smolyak index admitted this round. Absent on the initial grid.
    pub added: Option<Vec<usize>>,
    /// Total basis size after adding the reported block, including previous blocks.
    pub nodes: usize,
    /// Number of accepted damped Newton steps on this grid.
    pub iterations: usize,
    /// Maximum nodal Bellman equation error.
    pub residual: f64,
    /// Largest absolute off-grid Bellman residual across the probes.
    pub bellman_error: f64,
    /// Largest projected control first-order residual on the probes.
    pub euler_error: f64,
}

/// Mean paired response at each date immediately after the transition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollocationResponse {
    /// Shocked minus baseline state means, by transition date then state.
    pub states: Vec<Vec<f64>>,
    /// Shocked minus baseline control means in action units.
    pub control: Vec<f64>,
    /// Number of simulated states outside bounds, counting both branches.
    pub escapes: usize,
}

/// Global value and control interpolants with equation diagnostics.
///
/// Pair each coefficient with the corresponding row of `powers`. The validation arrays
/// follow the original probe order. The separate `domain_escapes` count records
/// extrapolation even if the reported probe residuals are small.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollocationFit {
    /// State labels shared by nodes and polynomial powers.
    pub states: Vec<String>,
    /// Label of the scalar control evaluated by the policy interpolant.
    pub control: String,
    /// Independent standard normal innovations in the order used for impulse paths.
    pub shocks: Vec<String>,
    /// Physical support used to map each state to the unit Chebyshev interval.
    pub bounds: Vec<[f64; 2]>,
    /// Physical collocation nodes in evaluation order.
    pub nodes: Vec<Vec<f64>>,
    /// One row of Chebyshev degrees per coefficient, one column per state.
    pub powers: Vec<Vec<usize>>,
    /// Value function coefficients on the tensor-product Chebyshev basis.
    pub value_coefficients: Vec<f64>,
    /// Control interpolant coefficients in the same order.
    pub policy_coefficients: Vec<f64>,
    /// One interpolated value per validation point in the order of the supplied
    /// probes.
    pub probe_values: Vec<f64>,
    /// Raw interpolated controls at the probes, before any clipping.
    pub probe_policy: Vec<f64>,
    /// Variance of a one-dimensional standard normal under the selected rule.
    pub quadrature_variance: f64,
    /// Number of joint normal nodes per state.
    pub quadrature_nodes: usize,
    /// Maximum absolute Bellman residual on the final grid.
    pub residual: f64,
    /// Maximum absolute Bellman residual on the validation sample.
    pub bellman_error: f64,
    /// Maximum projected first-order residual on the validation sample.
    pub euler_error: f64,
    /// Whether both validation residuals satisfy the requested tolerance.
    pub accurate: bool,
    /// Final-grid and probe quadrature transitions outside the approximation domain.
    /// The next-state value polynomial was extrapolated at these points.
    pub domain_escapes: usize,
    /// Convergence diagnostics for the initial grid followed by one record per
    /// accepted refinement.
    pub history: Vec<Refinement>,
    /// Common-path impulse averages if requested.
    pub impulse: Option<CollocationResponse>,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}
fn singular() -> Error {
    Error::Computation("Singular or unresolved Chebyshev collocation system".into())
}

impl CollocationSpec {
    fn validate(&self) -> Result<()> {
        let d = self.states.len();
        let k = self.shocks.len();
        let valid = |[l, h]: [f64; 2]| l < h && (h - l).is_finite();
        let max_order = match self.grid {
            ProjectionGrid::Tensor => 12,
            ProjectionGrid::Smolyak => MAX_LEVEL,
        };
        if !(1..=8).contains(&d)
            || k > 4
            || !valid(self.control_bounds)
            || self.bounds.len() != d
            || !self.bounds.iter().copied().all(valid)
            || self.orders.len() != d
            || !self.orders.iter().all(|o| (1..=max_order).contains(o))
            || self.transition.len() != d
            || self.reward.is_empty()
            || self.probes.is_empty()
            || self.max_iterations == 0
            || !(self.tolerance > 0. && self.tolerance.is_finite())
            || !(0.0..1.).contains(&self.discount)
            || self.adaptive_refinements > 16
            || (self.grid == ProjectionGrid::Tensor && self.adaptive_refinements > 0)
        {
            return Err(invalid(
                "Invalid projection dimensions, domains, approximation orders or solver controls",
            ));
        }
        let names: Vec<_> = self
            .states
            .iter()
            .chain(&self.shocks)
            .chain([&self.control])
            .cloned()
            .collect();
        check_names(&names, false)?;
        for term in self.reward.iter().chain(self.transition.iter().flatten()) {
            if !term.coefficient.is_finite()
                || term.powers.len() != d + 1 + k
                || term.powers.iter().any(|&p| p > 12)
            {
                return Err(invalid(
                    "Expected a finite coefficient and one power in 0..12 per state, control and shock",
                ));
            }
        }
        for probe in &self.probes {
            if probe.len() != d || polynomial::escaped(self, probe) {
                return Err(invalid("Probe outside projection domain"));
            }
            check_finite(probe)?;
        }
        if let Some(i) = &self.impulse {
            let h = i.paths.first().map_or(0, Vec::len);
            if h == 0
                || k == 0
                || i.initial.len() != d
                || polynomial::escaped(self, &i.initial)
                || i.shock.len() != k
                || i.paths
                    .iter()
                    .any(|p| p.len() != h || p.iter().any(|row| row.len() != k))
            {
                return Err(invalid(
                    "Impulse needs common positive horizons, an interior start and matching innovation rows",
                ));
            }
            check_finite(
                i.initial
                    .iter()
                    .chain(&i.shock)
                    .chain(i.paths.iter().flatten().flatten()),
            )?;
            check_workspace(h.saturating_mul(d + 2).saturating_mul(12))?;
            let laws = self.transition.iter().map(Vec::len).sum::<usize>();
            let per_date = (MAX_NODES * d * 4).saturating_add(laws.saturating_mul(2 * (d + k + 1)));
            check_work(
                h.saturating_mul(i.paths.len()).saturating_mul(per_date),
                "Projection impulse",
            )?;
        }
        Ok(())
    }
}

// Bound all input-dependent work before constructing polynomial tables.
// The action degree also bounds storage for each expectation coefficient.
fn budget(
    spec: &CollocationSpec,
    grid: &Grid,
    quad: &Quadrature,
    candidate_nodes: Option<usize>,
    spent: &mut usize,
) -> Result<()> {
    let n = grid.nodes.len();
    let d = spec.states.len();
    let transition_degree: Vec<_> = spec
        .transition
        .iter()
        .map(|row| row.iter().map(|t| t.powers[d]).max().unwrap_or_default())
        .collect();
    let degree = grid
        .powers
        .iter()
        .map(|index| {
            index
                .iter()
                .zip(&transition_degree)
                .map(|(a, b)| a * b)
                .sum::<usize>()
        })
        .max()
        .unwrap_or_default()
        .max(
            spec.reward
                .iter()
                .map(|t| t.powers[d])
                .max()
                .unwrap_or_default(),
        );
    if degree > DEGREE {
        return Err(invalid(
            "Composite projection exceeds degree 24 in the control",
        ));
    }
    let terms = spec
        .reward
        .len()
        .saturating_add(spec.transition.iter().map(Vec::len).sum::<usize>());
    let q = quad.nodes.len();
    let width = degree + 1;
    let memory = (n + 1)
        .saturating_mul(n * (width + 16) + q * d * (width + 6))
        .saturating_add(spec.probes.len().saturating_mul(d + 6))
        .saturating_add(10000);
    check_workspace(memory)?;
    let points = candidate_nodes.unwrap_or_else(|| n.saturating_add(spec.probes.len()));
    let assembly = q
        .saturating_mul(points)
        .saturating_mul((n * d * width * width).saturating_add(terms.saturating_mul(d + width)));
    // Each validation point also isolates extrema of the action polynomial.
    let probes = candidate_nodes.unwrap_or(spec.probes.len());
    let diagnostics = probes.saturating_mul(width * width * width * 16 + n * width);
    let newton = if candidate_nodes.is_none() {
        spec.max_iterations
            .saturating_mul(n)
            .saturating_mul(n * n + width * width * width * 16 + n * width)
    } else {
        0
    };
    *spent = spent
        .saturating_add(assembly)
        .saturating_add(newton)
        .saturating_add(diagnostics);
    check_work(*spent, "Chebyshev collocation")
}

struct System {
    errors: DVector<f64>,
    jacobian: DMatrix<f64>,
    actions: DVector<f64>,
    escapes: usize,
}

fn equations(
    spec: &CollocationSpec,
    rows: &[Vec<f64>],
    envelopes: &[Envelope],
    values: &[f64],
) -> Result<System> {
    let n = rows.len();
    let mut errors = DVector::zeros(n);
    let mut jacobian = DMatrix::zeros(n, n);
    let mut actions = DVector::zeros(n);
    let mut escapes = 0;
    for (i, (basis, env)) in rows.iter().zip(envelopes).enumerate() {
        let (t, best) = polynomial::maximize(&env.objective(values)?)?;
        actions[i] = polynomial::transform(spec, t);
        errors[i] = scaled_dot(values, basis)? - best;
        escapes += env.escapes(spec, t);
        for (j, v) in env.jacobian(t, basis).into_iter().enumerate() {
            jacobian[(i, j)] = v;
        }
    }
    check_finite(errors.iter().chain(jacobian.iter()))?;
    Ok(System {
        errors,
        jacobian,
        actions,
        escapes,
    })
}

struct Solution {
    values: Vec<f64>,
    policy: Vec<f64>,
    iterations: usize,
    residual: f64,
    escapes: usize,
}

fn solve(
    spec: &CollocationSpec,
    grid: &Grid,
    quad: &Quadrature,
    mut values: Vec<f64>,
) -> Result<Solution> {
    let n = grid.nodes.len();
    values.resize(n, 0.);
    let basis = grid
        .nodes
        .iter()
        .map(|x| grid.basis(spec, x))
        .collect::<Result<Vec<_>>>()?;
    let matrix = DMatrix::from_fn(n, n, |i, j| basis[i][j]);
    let lu = matrix.clone().lu();
    if lu
        .u()
        .diagonal()
        .iter()
        .any(|v| v.abs() < 64. * n as f64 * f64::EPSILON)
    {
        return Err(singular());
    }
    let envelopes = grid
        .nodes
        .iter()
        .map(|x| Envelope::new(spec, grid, quad, x))
        .collect::<Result<Vec<_>>>()?;
    let mut system = equations(spec, &basis, &envelopes, &values)?;
    for iterations in 0..=spec.max_iterations {
        let residual = system.errors.amax();
        if residual <= spec.tolerance {
            let coefficients = lu.solve(&system.actions).ok_or_else(singular)?;
            if (&matrix * &coefficients - &system.actions).amax() > spec.tolerance {
                return Err(singular());
            }
            return Ok(Solution {
                values,
                policy: coefficients.as_slice().to_vec(),
                iterations,
                residual,
                escapes: system.escapes,
            });
        }
        if iterations == spec.max_iterations {
            break;
        }
        let delta = system
            .jacobian
            .lu()
            .solve(&system.errors)
            .ok_or_else(singular)?;
        let mut step = 1.;
        let mut accepted = None;
        for _ in 0..20 {
            let trial: Vec<_> = values
                .iter()
                .zip(&delta)
                .map(|(v, d)| v - step * d)
                .collect();
            if let Ok(new) = equations(spec, &basis, &envelopes, &trial)
                && new.errors.amax() < residual * (1. - 1e-4 * step)
            {
                accepted = Some((trial, new));
                break;
            }
            step *= 0.5;
        }
        (values, system) = accepted
            .ok_or_else(|| Error::Computation("Projection Newton line search stalled".into()))?;
    }
    Err(Error::Computation(
        "Projection exhausted the Newton iteration budget".into(),
    ))
}

#[derive(Default)]
struct Diagnostics {
    values: Vec<f64>,
    policy: Vec<f64>,
    bellman: f64,
    euler: f64,
    escapes: usize,
}

fn assess(
    spec: &CollocationSpec,
    grid: &Grid,
    quad: &Quadrature,
    fit: &Solution,
    points: &[Vec<f64>],
) -> Result<Diagnostics> {
    let mut result = Diagnostics::default();
    for x in points {
        let basis = grid.basis(spec, x)?;
        let value = scaled_dot(&fit.values, &basis)?;
        let action = scaled_dot(&fit.policy, &basis)?;
        let env = Envelope::new(spec, grid, quad, x)?;
        let objective = env.objective(&fit.values)?;
        let (_, best) = polynomial::maximize(&objective)?;
        result.values.push(value);
        result.policy.push(action);
        let error = crate::ensure_finite_computation(
            (value - best).abs(),
            "Projection probe residual overflow",
        )?;
        result.bellman = result.bellman.max(error);
        result.euler = result
            .euler
            .max(polynomial::euler(spec, &objective, action)?);
        result.escapes += env.escapes(
            spec,
            polynomial::normalized(
                spec,
                action.clamp(spec.control_bounds[0], spec.control_bounds[1]),
            ),
        );
    }
    Ok(result)
}

fn responses(
    spec: &CollocationSpec,
    grid: &Grid,
    policy: &[f64],
    request: &CollocationImpulse,
) -> Result<CollocationResponse> {
    let h = request.paths[0].len();
    let mut states = vec![vec![0.; spec.states.len()]; h];
    let mut control = vec![0.; h];
    let mut escapes = 0;
    let action = |x: &[f64]| -> Result<f64> {
        Ok(scaled_dot(policy, &grid.basis(spec, x)?)?
            .clamp(spec.control_bounds[0], spec.control_bounds[1]))
    };
    for path in &request.paths {
        for sign in [-1., 1.] {
            let mut x = request.initial.clone();
            for (i, z) in path.iter().enumerate() {
                let shock: Vec<_> = z
                    .iter()
                    .zip(&request.shock)
                    .map(|(v, s)| if i == 0 && sign > 0. { v + s } else { *v })
                    .collect();
                x = polynomial::step(spec, &x, polynomial::normalized(spec, action(&x)?), &shock)?;
                escapes += usize::from(polynomial::escaped(spec, &x));
                let weight = sign / request.paths.len() as f64;
                control[i] += weight * action(&x)?;
                for (sum, v) in states[i].iter_mut().zip(&x) {
                    *sum += weight * v;
                }
            }
        }
    }
    check_finite(control.iter().chain(states.iter().flatten()))?;
    Ok(CollocationResponse {
        states,
        control,
        escapes,
    })
}

/// Solve the stochastic Bellman equation by damped spectral collocation.
///
/// The input polynomials are composed with the Chebyshev value basis and
/// integrated by normal quadrature. The solver compares every stationary
/// point and both action bounds. The Newton derivative uses the envelope
/// theorem. Smolyak refinement selects the admissible neighboring block
/// with the largest off-grid Bellman or Euler residual.
///
/// # Arguments
///
/// * `spec` - [`crate::CollocationSpec`]. Declare one to eight bounded states, one
///   bounded control and up to four independent standard normal innovations. Write each
///   reward and transition term with powers in state, control, then innovation order.
///   Supply one transition polynomial and approximation order per state. Tensor orders
///   are degrees 1–12 and Smolyak orders are levels 1–5. Include at least one in-domain
///   probe. Only Smolyak accepts adaptive refinement, and impulse experiments require
///   innovations.
///
/// # Returns
///
/// A [`crate::CollocationFit`] with basis coefficients, node and probe diagnostics,
/// refinement history and any requested paired impulse. Check `accurate` and
/// `domain_escapes` before using the approximation away from its nodes.
///
/// # Errors
///
/// Rejects invalid dimensions, singular or oversized bases, nonfinite
/// evaluations, unresolved Newton steps and failure of nodal convergence.
/// Probe accuracy is reported separately and can remain outside tolerance.
///
/// # References
///
/// - Judd, Maliar, Maliar and Valero (2013), [Smolyak Method for Solving Dynamic
///   Economic Models: Lagrange Interpolation, Anisotropic Grid and Adaptive
///   Domain](https://doi.org/10.3386/w19326). Motivates the sparse grid option. This
///   implementation fits Chebyshev coefficients on fixed physical bounds and can add
///   index blocks.
///
/// # Examples
///
/// Approximate a quadratic reward and evaluate the policy at an interior probe. Each
/// exponent vector follows capital, saving, then innovation.
///
/// ```
/// use finstack_quant_econ::{CollocationSpec, ProjectionGrid, ProjectionTerm, collocation};
///
/// let term = |coefficient, powers| ProjectionTerm { coefficient, powers };
/// let fit = collocation(&CollocationSpec {
///     states: vec!["capital".into()], control: "saving".into(),
///     shocks: vec!["innovation".into()], bounds: vec![[-2.0, 2.0]], control_bounds: [-2.0, 2.0],
///     reward: vec![term(0.75, vec![2, 0, 0]), term(1.0, vec![1, 1, 0]),
///                  term(-1.0, vec![0, 2, 0])],
///     transition: vec![vec![term(0.5, vec![1, 0, 0]), term(0.25, vec![0, 0, 1])]],
///     discount: 0.5, grid: ProjectionGrid::Tensor, orders: vec![2], quadrature: 5,
///     tolerance: 1e-9, max_iterations: 20, probes: vec![vec![0.5]],
///     adaptive_refinements: 0, impulse: None,
/// })?;
/// assert_eq!(fit.probe_policy.len(), 1);
/// assert_eq!(fit.history.len(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn collocation(spec: &CollocationSpec) -> Result<CollocationFit> {
    spec.validate()?;
    let quad = Quadrature::new(spec)?;
    let mut grid = Grid::new(spec)?;
    let mut history = vec![];
    let mut start = vec![];
    let mut added = None;
    let mut spent = 0;
    loop {
        budget(spec, &grid, &quad, None, &mut spent)?;
        let fit = solve(spec, &grid, &quad, start)?;
        let test = assess(spec, &grid, &quad, &fit, &spec.probes)?;
        let accurate = test.euler.max(test.bellman) <= spec.tolerance;
        history.push(Refinement {
            added,
            nodes: grid.nodes.len(),
            iterations: fit.iterations,
            residual: fit.residual,
            bellman_error: test.bellman,
            euler_error: test.euler,
        });
        if !accurate && history.len() <= spec.adaptive_refinements {
            let mut best = None;
            let mut high = -1.;
            for level in grid.neighbors() {
                let block = Grid::block(spec, &level)?;
                if grid.nodes.len() + block.nodes.len() > MAX_NODES {
                    continue;
                }
                budget(spec, &grid, &quad, Some(block.nodes.len()), &mut spent)?;
                let check = assess(spec, &grid, &quad, &fit, &block.nodes)?;
                let score = check.bellman.max(check.euler);
                if score > high {
                    high = score;
                    best = Some(level);
                }
            }
            if let Some(level) = best {
                grid.add(spec, &level)?;
                added = Some(level);
                start = fit.values;
                continue;
            }
        }
        let impulse = spec
            .impulse
            .as_ref()
            .map(|i| responses(spec, &grid, &fit.policy, i))
            .transpose()?;
        return Ok(CollocationFit {
            states: spec.states.clone(),
            control: spec.control.clone(),
            shocks: spec.shocks.clone(),
            bounds: spec.bounds.clone(),
            nodes: grid.nodes,
            powers: grid.powers,
            value_coefficients: fit.values,
            policy_coefficients: fit.policy,
            probe_values: test.values,
            probe_policy: test.policy,
            quadrature_variance: quad.variance,
            quadrature_nodes: quad.nodes.len(),
            residual: fit.residual,
            bellman_error: test.bellman,
            euler_error: test.euler,
            accurate,
            domain_escapes: fit.escapes + test.escapes,
            history,
            impulse,
        });
    }
}
