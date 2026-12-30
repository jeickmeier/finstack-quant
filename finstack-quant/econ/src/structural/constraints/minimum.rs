//! Sequential quadratic programming with nonlinear feasibility and
//! stationarity tests on the original equations. Each sparse quadratic
//! subproblem uses Clarabel's primal-dual interior-point method.

use super::types::{controls, failure, invalid, iterations, limits, tolerance};
use crate::{
    ModelOp, check_finite, check_names, check_work, check_workspace, max_abs,
    structural::model::evaluate_objective,
};
use clarabel::{
    algebra::CscMatrix,
    solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT},
};
use finstack_quant_core::{
    Error, Result,
    math::summation::{neumaier_sum, scaled_dot},
};
use nalgebra::{DMatrix, DVector, SymmetricEigen};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A closed interval on a single decision variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinimumBound {
    /// Exact decision variable name, at most once per problem.
    pub variable: String,
    /// Inclusive floor in decision units. Omit for a ceiling alone. Supply at least
    /// one finite endpoint per interval.
    pub lower: Option<f64>,
    /// Inclusive upper limit in variable units. Omit for no ceiling.
    pub upper: Option<f64>,
}

/// A closed interval or equality on a scalar nonlinear function.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinimumConstraint {
    /// Unique label indexing this constraint's value and multipliers.
    pub label: String,
    /// Scalar postfix expression in the optimization variables.
    pub formula: Vec<ModelOp>,
    /// Inclusive lower limit in expression units. Omit for no floor.
    pub lower: Option<f64>,
    /// Upper endpoint in expression units. Omit for a lower bound only. Equal
    /// endpoints impose equality.
    pub upper: Option<f64>,
}

/// Smooth finite-dimensional minimization in the supplied physical units.
///
/// Expressions support constants, current variables and scalar arithmetic
/// from the structural model language. They must be twice differentiable
/// in a neighborhood of the solution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinimumSpec {
    /// Nonempty distinct names fixing variable order.
    pub variables: Vec<String>,
    /// One finite starting value per decision in declaration order. Every objective
    /// and constraint expression must be defined at this point.
    pub initial: Vec<f64>,
    /// Scalar expression to minimize in postfix order. The final stack must contain
    /// one value.
    pub objective: Vec<ModelOp>,
    /// Variable intervals keyed by name. An omitted decision has no explicit bounds.
    #[serde(default)]
    pub bounds: Vec<MinimumBound>,
    /// Scalar expression intervals in multiplier order. Leave empty for a problem with
    /// only variable limits.
    #[serde(default)]
    pub constraints: Vec<MinimumConstraint>,
    /// Absolute tolerance in (0, 1) for first-order feasibility, stationarity and
    /// complementary slackness. Defaults to 1e-8.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Maximum sequential quadratic subproblems, default 100.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}

impl Default for MinimumSpec {
    fn default() -> Self {
        Self {
            variables: vec![],
            initial: vec![],
            objective: vec![],
            bounds: vec![],
            constraints: vec![],
            tolerance: tolerance(),
            max_iterations: iterations(),
        }
    }
}

/// Local first-order solution checked against the original nonlinear expressions.
///
/// Lower multipliers enter the Lagrangian with a minus sign, upper with a
/// plus sign. Equalities report the positive and negative parts of their
/// signed multiplier using the same convention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinimumFit {
    /// Decision names indexing levels and both variable multiplier vectors.
    pub variables: Vec<String>,
    /// Locally optimal decision levels in the order of `variables`.
    pub levels: Vec<f64>,
    /// Value of the original objective at the reported levels, excluding multiplier
    /// terms.
    pub objective: f64,
    /// Lower-bound multipliers in variable order, zero for unbounded variables.
    pub lower_multipliers: Vec<f64>,
    /// One ceiling multiplier per decision in variable order, zero for decisions
    /// without an upper limit.
    pub upper_multipliers: Vec<f64>,
    /// Nonlinear constraint labels in declaration order.
    pub constraints: Vec<String>,
    /// Values of the original nonlinear expressions in the order of `constraints`.
    pub values: Vec<f64>,
    /// Multipliers on lower nonlinear limits, in constraint order.
    pub constraint_lower: Vec<f64>,
    /// Multipliers on upper nonlinear limits, in constraint order.
    pub constraint_upper: Vec<f64>,
    /// Gradient of the Lagrangian in variable order.
    pub stationarity: Vec<f64>,
    /// Maximum violation of original bounds or constraints.
    pub feasibility: f64,
    /// Maximum multiplier-times-gap error.
    pub complementarity: f64,
    /// Maximum first-order error in the supplied units.
    pub max_error: f64,
    /// Number of quadratic subproblems solved.
    pub iterations: usize,
    /// Total interior-point iterations of the quadratic subproblems.
    pub interior_iterations: usize,
}

// All rows use g(x) <= 0 or g(x) = 0. A lower limit negates g.
struct Row {
    axis: usize,
    sign: f64,
    equality: bool,
    value: f64,
    gradient: DVector<f64>,
}

struct Point {
    objective: f64,
    gradient: DVector<f64>,
    hessian: DMatrix<f64>,
    values: Vec<f64>,
    curvatures: Vec<DMatrix<f64>>,
    rows: Vec<Row>,
}

fn interval(
    rows: &mut Vec<Row>,
    axis: usize,
    value: f64,
    gradient: &DVector<f64>,
    lower: Option<f64>,
    upper: Option<f64>,
) -> Result<()> {
    let equality = lower == upper;
    for (limit, sign) in [(upper, 1.), (lower, -1.)] {
        if let Some(bound) = limit {
            let gap = sign * (value - bound);
            if !gap.is_finite() {
                return Err(failure("nonfinite constraint gap"));
            }
            rows.push(Row {
                axis,
                sign,
                equality,
                value: gap,
                gradient: gradient * sign,
            });
            if equality {
                break;
            }
        }
    }
    Ok(())
}

struct Search<'a> {
    spec: &'a MinimumSpec,
    indices: Vec<usize>,
    work: usize,
    evaluation_cost: usize,
    solve_cost: usize,
    interior: usize,
}

impl<'a> Search<'a> {
    fn new(spec: &'a MinimumSpec) -> Result<Self> {
        controls(spec.tolerance, spec.max_iterations)?;
        let n = spec.variables.len();
        let m = spec.constraints.len();
        if n == 0 || n != spec.initial.len() || spec.bounds.len() > n {
            return Err(invalid(
                "minimum needs one initial level per decision variable",
            ));
        }
        let size = n.saturating_add(m.saturating_add(spec.bounds.len()).saturating_mul(2));
        let operations = spec
            .constraints
            .iter()
            .map(|c| c.formula.len())
            .fold(spec.objective.len(), usize::saturating_add);
        let labels = spec
            .variables
            .iter()
            .map(String::len)
            .chain(spec.constraints.iter().map(|c| c.label.len()))
            .fold(0usize, usize::saturating_add);
        // Dense worst case for sparse KKT fill, live Hessians, derivatives,
        // trial points, storage for host copies and projected curvature checks.
        check_workspace(
            size.saturating_pow(2)
                .saturating_mul(64)
                .saturating_add(
                    n.saturating_pow(2)
                        .saturating_mul(m.saturating_add(1))
                        .saturating_mul(3),
                )
                .saturating_add(operations.saturating_mul(128))
                .saturating_add(labels),
        )?;
        check_work(size.saturating_pow(3), "minimum curvature and fill")?;
        check_names(&spec.variables, false)?;
        check_names(
            &spec
                .constraints
                .iter()
                .map(|c| c.label.clone())
                .collect::<Vec<_>>(),
            false,
        )?;
        check_finite(&spec.initial)?;
        let mut seen = BTreeSet::new();
        let mut indices = vec![];
        for b in &spec.bounds {
            limits(b.lower, b.upper)?;
            let i = spec
                .variables
                .iter()
                .position(|s| s == &b.variable)
                .ok_or_else(|| invalid("bound on an unknown decision variable"))?;
            if !seen.insert(i) {
                return Err(invalid("duplicate minimum bound"));
            }
            indices.push(i);
        }
        for c in &spec.constraints {
            limits(c.lower, c.upper)?;
        }
        Ok(Self {
            spec,
            indices,
            work: 0,
            evaluation_cost: operations
                .saturating_mul(n.saturating_pow(2))
                .saturating_add(size.saturating_pow(2)),
            solve_cost: size.saturating_pow(3),
            interior: 0,
        })
    }

    fn spend(&mut self, work: usize) -> Result<()> {
        self.work = self.work.saturating_add(work);
        check_work(self.work, "nonlinear optimization")
    }

    fn evaluate(&self, x: &[f64]) -> Result<Point> {
        check_finite(x)?;
        let n = x.len();
        let spec = self.spec;
        let (objective, g, h) = evaluate_objective(&spec.variables, x, &spec.objective)?;
        let mut p = Point {
            objective,
            gradient: DVector::from_vec(g),
            hessian: DMatrix::from_row_slice(n, n, &h),
            values: vec![],
            curvatures: vec![],
            rows: vec![],
        };
        for (b, &i) in spec.bounds.iter().zip(&self.indices) {
            let mut e = DVector::zeros(n);
            e[i] = 1.;
            interval(&mut p.rows, i, x[i], &e, b.lower, b.upper)?;
        }
        for (i, c) in spec.constraints.iter().enumerate() {
            let (value, gradient, curvature) = evaluate_objective(&spec.variables, x, &c.formula)?;
            p.values.push(value);
            p.curvatures.push(DMatrix::from_row_slice(n, n, &curvature));
            interval(
                &mut p.rows,
                n + i,
                value,
                &DVector::from_vec(gradient),
                c.lower,
                c.upper,
            )?;
        }
        p.rows.sort_by_key(|r| !r.equality);
        Ok(p)
    }
}

fn symmetric_eigen(matrix: DMatrix<f64>) -> Result<SymmetricEigen<f64, nalgebra::Dyn>> {
    check_finite(matrix.as_slice())?;
    SymmetricEigen::try_new(matrix, 1e-14, 4096)
        .ok_or_else(|| failure("optimization curvature decomposition failed"))
}

impl Point {
    fn hessian(&self, z: &[f64]) -> Result<DMatrix<f64>> {
        let n = self.gradient.len();
        let mut h = self.hessian.clone();
        for (row, &multiplier) in self.rows.iter().zip(z) {
            if row.axis >= n {
                h += &self.curvatures[row.axis - n] * (row.sign * multiplier);
            }
        }
        check_finite(h.as_slice())?;
        Ok(h.zip_map(&h.transpose(), f64::midpoint))
    }

    fn violation(&self) -> Result<f64> {
        neumaier_sum(self.rows.iter().map(|r| {
            if r.equality {
                r.value.abs()
            } else {
                r.value.max(0.)
            }
        }))
    }

    // At a KKT point, check the Hessian on the null space of equality
    // normals and strictly active inequalities. This is conservative at
    // degenerate corners, where the true critical cone may be smaller.
    fn check_curvature(&self, z: &[f64], tol: f64) -> Result<()> {
        let n = self.gradient.len();
        let h = self.hessian(z)?;
        let mut projector = DMatrix::identity(n, n);
        for (row, &dual) in self.rows.iter().zip(z) {
            if row.equality || dual > tol {
                let scale = row.gradient.amax();
                if scale == 0. {
                    continue;
                }
                let scaled = &row.gradient / scale;
                let v = &projector * &scaled;
                if v.norm() > 1e-10 * scaled.norm() {
                    let normal = v.normalize();
                    projector -= &normal * normal.transpose();
                }
            }
        }
        let minimum = symmetric_eigen(&projector * &h * &projector)?
            .eigenvalues
            .min();
        if minimum < -1e-9 * (1. + h.amax()) {
            return Err(failure(
                "negative Lagrangian curvature at a stationary candidate",
            ));
        }
        Ok(())
    }
}

// Store only structural nonzeros in the CSC matrices sent to Clarabel.
fn sparse(m: usize, n: usize, entry: impl Fn(usize, usize) -> f64) -> CscMatrix<f64> {
    let mut pointers = vec![0];
    let mut rows = vec![];
    let mut values = vec![];
    for j in 0..n {
        for i in 0..m {
            let v = entry(i, j);
            if v != 0. {
                rows.push(i);
                values.push(v);
            }
        }
        pointers.push(rows.len());
    }
    CscMatrix::new(m, n, pointers, rows, values)
}

struct Step {
    delta: Vec<f64>,
    dual: Vec<f64>,
}

impl Search<'_> {
    fn direction(&mut self, p: &Point, z: &[f64]) -> Result<Step> {
        self.spend(self.solve_cost)?;
        let n = p.gradient.len();
        let m = p.rows.len();
        let mut h = p.hessian(z)?;
        let floor = 1e-7 * (1. + h.amax());
        let eigen = symmetric_eigen(h.clone())?;
        let shift = (floor - eigen.eigenvalues.min()).max(0.);
        for j in 0..n {
            h[(j, j)] += shift;
        }
        check_finite(h.as_slice())?;
        let quadratic = sparse(n, n, |i, j| if i <= j { h[(i, j)] } else { 0. });
        let linear = sparse(m, n, |i, j| p.rows[i].gradient[j]);
        let rhs = p.rows.iter().map(|r| -r.value).collect::<Vec<_>>();
        let equal = p.rows.iter().take_while(|r| r.equality).count();
        let mut cones = vec![];
        if equal > 0 {
            cones.push(SupportedConeT::ZeroConeT(equal));
        }
        if m > equal {
            cones.push(SupportedConeT::NonnegativeConeT(m - equal));
        }
        let tol = (self.spec.tolerance * 0.001).clamp(1e-13, 1e-10);
        let settings = DefaultSettingsBuilder::default()
            .verbose(false)
            .tol_gap_abs(tol)
            .tol_gap_rel(tol)
            .tol_feas(tol)
            .build()
            .map_err(|e| Error::Internal(format!("minimum solver settings: {e}")))?;
        let mut solver = DefaultSolver::new(
            &quadratic,
            p.gradient.as_slice(),
            &linear,
            &rhs,
            &cones,
            settings,
        )
        .map_err(|e| Error::Computation(format!("minimum sparse quadratic subproblem: {e}")))?;
        solver.solve();
        let solution = &solver.solution;
        if !matches!(
            solution.status,
            SolverStatus::Solved | SolverStatus::AlmostSolved
        ) {
            return Err(Error::Computation(format!(
                "minimum quadratic subproblem failed: {:?}",
                solution.status
            )));
        }
        self.spend(self.solve_cost.saturating_mul(solution.iterations as usize))?;
        self.interior += solution.iterations as usize;
        check_finite(&solution.x)?;
        check_finite(&solution.z)?;
        let mut dual = solution.z.clone();
        for d in &mut dual[equal..] {
            if *d < -self.spec.tolerance {
                return Err(failure("negative inequality multiplier"));
            }
            *d = d.max(0.);
        }
        Ok(Step {
            delta: solution.x.clone(),
            dual,
        })
    }
}

impl Search<'_> {
    fn certificate(
        &self,
        x: &[f64],
        p: &Point,
        z: &[f64],
        iterations: usize,
    ) -> Result<Option<MinimumFit>> {
        let n = x.len();
        let mut lower = vec![0.; n + p.values.len()];
        let mut upper = lower.clone();
        let mut stationarity = p.gradient.clone();
        let mut feasibility = 0_f64;
        let mut complementarity = 0_f64;
        for (r, &dual) in p.rows.iter().zip(z) {
            stationarity += &r.gradient * dual;
            feasibility = feasibility.max(if r.equality { r.value.abs() } else { r.value });
            complementarity = complementarity.max((dual * r.value).abs());
            let signed = r.sign * dual;
            if signed < 0. {
                lower[r.axis] = -signed;
            } else {
                upper[r.axis] = signed;
            }
        }
        check_finite(stationarity.as_slice())?;
        let max_error = feasibility.max(complementarity).max(stationarity.amax());
        if max_error > self.spec.tolerance {
            return Ok(None);
        }
        p.check_curvature(z, self.spec.tolerance)?;
        let constraint_lower = lower.split_off(n);
        let constraint_upper = upper.split_off(n);
        Ok(Some(MinimumFit {
            variables: self.spec.variables.clone(),
            levels: x.to_vec(),
            objective: p.objective,
            lower_multipliers: lower,
            upper_multipliers: upper,
            constraints: self
                .spec
                .constraints
                .iter()
                .map(|c| c.label.clone())
                .collect(),
            values: p.values.clone(),
            constraint_lower,
            constraint_upper,
            stationarity: stationarity.as_slice().to_vec(),
            feasibility,
            complementarity,
            max_error,
            iterations,
            interior_iterations: self.interior,
        }))
    }

    fn search(&mut self) -> Result<MinimumFit> {
        let mut x = self.spec.initial.clone();
        self.spend(self.evaluation_cost)?;
        let mut p = self.evaluate(&x)?;
        let mut z = vec![0.; p.rows.len()];
        let mut penalty = 1_f64;
        for iteration in 1..=self.spec.max_iterations {
            if let Some(result) = self.certificate(&x, &p, &z, iteration - 1)? {
                return Ok(result);
            }
            let step = self.direction(&p, &z)?;
            if let Some(result) = self.certificate(&x, &p, &step.dual, iteration)? {
                return Ok(result);
            }
            penalty = penalty.max(1. + 1.5 * max_abs(&step.dual));
            let violation = p.violation()?;
            let directional = scaled_dot(p.gradient.as_slice(), &step.delta)?;
            let predicted = directional - penalty * violation;
            if !predicted.is_finite() {
                return Err(failure("nonfinite optimization merit slope"));
            }
            let mut scale = 1.;
            let mut accepted = false;
            for _ in 0..40 {
                self.spend(self.evaluation_cost)?;
                let trial = x
                    .iter()
                    .zip(&step.delta)
                    .map(|(y, d)| y + scale * d)
                    .collect::<Vec<_>>();
                if let Ok(next) = self.evaluate(&trial) {
                    let merit =
                        (next.objective - p.objective) + penalty * (next.violation()? - violation);
                    if merit.is_finite() && merit <= 1e-4 * scale * predicted.min(0.) {
                        x = trial;
                        p = next;
                        for (d, next_dual) in z.iter_mut().zip(&step.dual) {
                            *d += scale * (next_dual - *d);
                        }
                        accepted = true;
                        break;
                    }
                }
                scale *= 0.5;
            }
            if !accepted {
                return Err(failure("nonlinear minimum failed merit descent"));
            }
        }
        self.certificate(&x, &p, &z, self.spec.max_iterations)?
            .ok_or_else(|| failure("minimum failed primal, dual or complementarity tolerance"))
    }
}

/// Minimize a smooth objective subject to nonlinear constraints and box limits.
///
/// Exact model derivatives supply the Lagrangian Hessian. Convexified
/// quadratic steps use sparse primal-dual interior-point solves followed by
/// an exact-penalty line search. A result requires first-order conditions
/// and nonnegative projected curvature to numerical precision. These are
/// local tests and cannot certify a global minimum in a nonconvex problem.
///
/// # Arguments
///
/// * `spec` - [`crate::MinimumSpec`]. Choose one finite starting level per named
///   decision, in declaration order and in the domain of all expressions. Encode the
///   scalar objective and each nonlinear constraint as postfix [`crate::ModelOp`]
///   sequences using current decisions. Bounds use the units of the variable or
///   expression they constrain. Supply at least one finite endpoint per interval and
///   equal endpoints for an equality. Choose an absolute optimality tolerance in (0, 1)
///   and a positive subproblem limit.
///
/// # Returns
///
/// A [`crate::MinimumFit`] with a locally qualified decision in variable order.
/// Inspect stationarity, feasibility and complementarity together. Nonlinear problems
/// may have other local optima.
///
/// # Errors
///
/// Rejects malformed expressions, inconsistent bounds, singular or infeasible
/// subproblems, unresolved optimality conditions and negative tangent curvature.
///
/// # References
///
/// - Goulart and Chen (2024), [Clarabel: An interior-point solver for conic programs
///   with quadratic objectives](https://arxiv.org/abs/2405.12762). Clarabel solves
///   each quadratic subproblem. The outer iteration checks the original nonlinear
///   constraints.
///
/// # Examples
///
/// Minimize half the squared distance to −2 subject to a nonnegative decision. The
/// floor binds, so inspect its multiplier.
///
/// ```
/// use finstack_quant_econ::{MinimumBound, MinimumSpec, ModelOp::*, constrained_minimum};
///
/// let fit = constrained_minimum(&MinimumSpec {
///     variables: vec!["x".into()], initial: vec![1.0],
///     objective: vec![Current("x".into()), Constant(2.0), Add, Pow(2.0), Constant(0.5), Mul],
///     bounds: vec![MinimumBound { variable: "x".into(), lower: Some(0.0), upper: None }],
///     ..Default::default()
/// })?;
/// assert!(fit.lower_multipliers[0] > 0.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn constrained_minimum(spec: &MinimumSpec) -> Result<MinimumFit> {
    Search::new(spec)?.search()
}
