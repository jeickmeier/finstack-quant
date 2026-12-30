//! Simultaneous linear equations with one lag and exogenous shocks.
//! Eliminate contemporaneous coefficients once for the steady state,
//! unit responses and simulation. Response dates start at impact.

use crate::{check_names, check_workspace};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::{DMatrix, DVector, DVectorView, linalg::Schur};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Structural equations `A x(t) = c + B x(t−1) + D e(t)` in levels.
///
/// All matrices are flat and row-major. Rows of A, B, c and D share one
/// equation order. Every input number must be finite. The user chooses one
/// common time step and consistent units for levels and innovations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EconomySpec {
    /// Nonempty, unique names for the n endogenous variables in column order.
    pub variables: Vec<String>,
    /// Nonempty, unique names for the k exogenous shocks in column order.
    pub shocks: Vec<String>,
    /// Invertible n × n matrix A of current coefficients on the left side.
    pub current: Vec<f64>,
    /// Matrix B of n × n lag coefficients on the right side.
    pub lagged: Vec<f64>,
    /// Constant c in equation units, one value per equation.
    pub constant: Vec<f64>,
    /// Matrix D of n × k innovation coefficients on the right side.
    pub loadings: Vec<f64>,
    /// Levels of the n variables immediately before period zero. Omit to start at steady state.
    pub initial: Option<Vec<f64>>,
    /// Supplied shocks in chronological T × k order. An empty path skips simulation.
    pub innovations: Vec<f64>,
    /// Positive number H of response periods, counting the impact period as the first.
    pub horizon: usize,
}

/// Stable solution and paths of a backward-looking linear economy.
///
/// Matrices are flat and row-major. A shock of one means one unit in the
/// declared innovation scale. No statistical normalization is applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumFit {
    /// Variable labels in level, transition, impact and path order.
    pub variables: Vec<String>,
    /// Shock labels in impact and response column order.
    pub shocks: Vec<String>,
    /// Levels that reproduce themselves with zero innovation, in variable order.
    pub steady_state: Vec<f64>,
    /// Reduced-form n × n transition matrix from lagged to current variables.
    pub transition: Vec<f64>,
    /// Reduced-form n × k effects of contemporaneous unit shocks.
    pub impact: Vec<f64>,
    /// Deviations from baseline in H × n × k order, starting on impact.
    pub responses: Vec<f64>,
    /// Simulated levels in chronological T × n order, excluding the initial state.
    pub simulation: Vec<f64>,
    /// Number H of response periods including impact.
    pub horizon: usize,
    /// Number of simulation dates in the returned path, independent of the response horizon.
    pub periods: usize,
    /// Largest modulus among eigenvalues of the reduced-form transition matrix.
    pub spectral_radius: f64,
    /// Largest equation error relative to the largest absolute term in that equation.
    /// An equation with all terms equal to zero contributes zero.
    pub max_relative_residual: f64,
}

impl EconomySpec {
    fn validate(&self) -> Result<()> {
        let n = self.variables.len();
        let k = self.shocks.len();
        if n == 0 || k == 0 || self.horizon == 0 {
            return Err(Error::Validation(
                "Equilibrium requires variables, shocks and a positive response horizon".into(),
            ));
        }
        if n.checked_mul(n) != Some(self.current.len())
            || self.lagged.len() != self.current.len()
            || self.constant.len() != n
            || n.checked_mul(k) != Some(self.loadings.len())
            || self.initial.as_ref().is_some_and(|x| x.len() != n)
            || !self.innovations.len().is_multiple_of(k)
        {
            return Err(Error::Validation(
                "Expected square current and lagged matrices, one constant and initial level per variable, and one loading or innovation column per shock".into(),
            ));
        }
        // Charge both output paths and concurrent dense factors, right-hand
        // sides, Schur workspace, label containers and state vectors.
        let scratch = self
            .current
            .len()
            .saturating_mul(16)
            .saturating_add(self.loadings.len().saturating_mul(8))
            .saturating_add(n.saturating_mul(16))
            .saturating_add(k.saturating_mul(8));
        let output = self
            .horizon
            .saturating_mul(self.loadings.len())
            .saturating_add((self.innovations.len() / k).saturating_mul(n));
        let label_bytes = self
            .variables
            .iter()
            .chain(&self.shocks)
            .map(String::len)
            .fold(0usize, usize::saturating_add);
        check_workspace(
            scratch
                .saturating_add(output)
                .saturating_add(label_bytes.div_ceil(size_of::<f64>())),
        )?;
        let periods = self.innovations.len() / k;
        crate::check_work(
            self.horizon
                .saturating_mul(k)
                .saturating_add(periods)
                .saturating_add(n)
                .saturating_add(1)
                .saturating_mul(n)
                .saturating_mul(n),
            "Equilibrium",
        )?;
        check_names(&self.variables, false)?;
        check_names(&self.shocks, false)?;
        if self
            .current
            .iter()
            .chain(&self.lagged)
            .chain(&self.constant)
            .chain(&self.loadings)
            .chain(self.initial.iter().flatten())
            .chain(&self.innovations)
            .any(|x| !x.is_finite())
        {
            return Err(Error::Validation(
                "Equilibrium inputs must be finite".into(),
            ));
        }
        Ok(())
    }

    // Check the original equations independently of the scaled factorization.
    // A column of B or D supplies the forcing when verifying a reduced-form
    // coefficient. Keep innovation terms separate during simulation so
    // cancellation with the constant does not obscure the equation scale.
    fn check_equations(
        &self,
        state: &[f64],
        lag: Option<&[f64]>,
        shocks: Option<&[f64]>,
        forcing: impl Fn(usize) -> f64,
        stage: &str,
    ) -> Result<f64> {
        let n = state.len();
        let k = self.shocks.len();
        let mut worst = 0.0_f64;
        for (i, row) in self.current.chunks_exact(n).enumerate() {
            let lagged = &self.lagged[i * n..(i + 1) * n];
            let terms = row
                .iter()
                .zip(state)
                .map(|(a, x)| a * x)
                .chain(
                    lagged
                        .iter()
                        .zip(lag.unwrap_or_default())
                        .map(|(b, x)| -b * x),
                )
                .chain(
                    self.loadings[i * k..(i + 1) * k]
                        .iter()
                        .zip(shocks.unwrap_or_default())
                        .map(|(d, e)| -d * e),
                )
                .chain(std::iter::once(-forcing(i)));
            let mut scale = 0.0_f64;
            let residual = neumaier_sum(terms.inspect(|term| scale = scale.max(term.abs())))
                .map_err(|_| {
                    Error::Computation(format!("Nonfinite {stage} equation {} arithmetic", i + 1))
                })?;
            if scale > 0.0 {
                let error = residual.abs() / scale;
                if error > 1e-10 {
                    return Err(Error::Computation(format!(
                        "{stage} equation {} relative residual {error} exceeds 1e-10",
                        i + 1
                    )));
                }
                worst = worst.max(error);
            }
        }
        Ok(worst)
    }
}

fn solve(mut lhs: DMatrix<f64>, mut rhs: DMatrix<f64>, stage: &str) -> Result<DMatrix<f64>> {
    let singular = || {
        Error::Validation(format!(
            "{stage} system is singular or numerically unresolved"
        ))
    };
    for i in 0..lhs.nrows() {
        let scale = lhs.row(i).amax();
        if scale <= 0.0 || !scale.is_finite() {
            return Err(singular());
        }
        lhs.row_mut(i).unscale_mut(scale);
        rhs.row_mut(i).unscale_mut(scale);
    }
    let mut col_scales = Vec::with_capacity(lhs.ncols());
    for j in 0..lhs.ncols() {
        let scale = lhs.column(j).amax();
        if scale <= 0.0 || !scale.is_finite() {
            return Err(singular());
        }
        lhs.column_mut(j).unscale_mut(scale);
        col_scales.push(scale);
    }
    let tolerance = 64.0 * f64::EPSILON * lhs.nrows() as f64;
    let factor = lhs.full_piv_lu();
    let upper = factor.u();
    if upper
        .diagonal()
        .iter()
        .any(|v| !v.is_finite() || v.abs() <= tolerance)
        || !factor.solve_mut(&mut rhs)
    {
        return Err(singular());
    }
    for (j, scale) in col_scales.into_iter().enumerate() {
        rhs.row_mut(j).unscale_mut(scale);
    }
    if rhs.iter().any(|value| !value.is_finite()) {
        return Err(Error::Computation(format!(
            "Unrepresentable {stage} solution"
        )));
    }
    Ok(rhs)
}

fn stable_radius(transition: &DMatrix<f64>) -> Result<f64> {
    let max_iterations = transition.nrows().saturating_mul(1000).max(10_000);
    let schur =
        Schur::try_new(transition.clone(), f64::EPSILON, max_iterations).ok_or_else(|| {
            Error::Computation("Transition Schur iteration failed to converge".into())
        })?;
    let mut radius = 0.0_f64;
    for root in schur.complex_eigenvalues().iter() {
        let modulus = elementary::hypot(root.re, root.im);
        if !modulus.is_finite() {
            return Err(Error::Computation(
                "Unrepresentable transition eigenvalue".into(),
            ));
        }
        radius = radius.max(modulus);
    }
    if radius >= 1.0 - 1e-10 {
        return Err(Error::Validation(format!(
            "Transition spectral radius {radius} is unstable or too close to one"
        )));
    }
    Ok(radius)
}

/// Solve a stable backward-looking linear economy and propagate its shocks.
///
/// Factor the simultaneous current equations with full pivoting and solve
/// separately for the zero-shock fixed point. Check the reduced coefficients,
/// fixed point, responses and simulated levels against the original equations.
/// This method does not support expected future variables or determine the
/// uniqueness of a forward-looking rational expectations equilibrium.
///
/// # Arguments
///
/// * `spec` - [`crate::EconomySpec`] specifies `A x(t) = c + B x(t−1) + D e(t)`
///   for n variables and k shocks at a common time step. Supply finite
///   row-major n × n current and lagged matrices, n constants and n × k
///   loadings in equation order. A must be invertible and the resulting
///   transition stable. For simulation, pass chronological blocks of k
///   innovations and optionally n presample levels, defaulting to steady
///   state. An empty path skips simulation. The positive response horizon
///   counts impact as its first date and is independent of the path length.
///
/// # Returns
///
/// An [`EquilibriumFit`] with steady levels and responses to independent
/// unit changes in each supplied shock coordinate. The response path always
/// includes impact. The simulation is empty when no innovations are supplied.
///
/// # References
///
/// Sargent and Stachurski, [Linear State Space Models](https://python.quantecon.org/linear_models.html),
/// for state transitions and innovation propagation after solving the
/// contemporaneous equations.
///
/// # Errors
///
/// Returns a validation error for invalid inputs, oversized workspaces,
/// singular systems or a transition spectral radius at least `1 − 1e−10`.
/// Returns a computation error for nonconvergence, unrepresentable arithmetic
/// or a scaled equation residual greater than `1e−10`.
///
/// # Examples
///
/// With consumption equal to half of current output plus a quarter of
/// previous consumption, one extra unit of public purchases raises output
/// by two on impact. The next period retains half a unit of extra output.
///
/// ```
/// use finstack_quant_econ::{EconomySpec, equilibrium};
/// let economy = EconomySpec {
///     variables: vec!["output".into(), "consumption".into()],
///     shocks: vec!["purchases".into()],
///     current: vec![1.0, -1.0, -0.5, 1.0],
///     lagged: vec![0.0, 0.0, 0.0, 0.25],
///     constant: vec![2.0, 0.0],
///     loadings: vec![1.0, 0.0],
///     initial: None,
///     innovations: vec![1.0, 0.0],
///     horizon: 2,
/// };
/// let fit = equilibrium(&economy)?;
/// assert!((fit.responses[0] - 2.0).abs() < 1e-12);
/// assert!((fit.responses[2] - 0.5).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn equilibrium(spec: &EconomySpec) -> Result<EquilibriumFit> {
    spec.validate()?;
    let n = spec.variables.len();
    let k = spec.shocks.len();
    let periods = spec.innovations.len() / k;
    let current = DMatrix::from_row_slice(n, n, &spec.current);
    let lagged = DMatrix::from_row_slice(n, n, &spec.lagged);
    let rhs = DMatrix::from_fn(n, n + k + 1, |i, j| {
        if j < n {
            lagged[(i, j)]
        } else if j < n + k {
            spec.loadings[i * k + j - n]
        } else {
            spec.constant[i]
        }
    });
    let reduced = solve(current.clone(), rhs, "Current")?;
    let transition = reduced.columns(0, n).into_owned();
    let impact = reduced.columns(n, k).into_owned();
    let intercept = reduced.column(n + k);
    let mut worst = spec.check_equations(
        intercept.as_slice(),
        None,
        None,
        |i| spec.constant[i],
        "Constant",
    )?;
    for j in 0..n {
        worst = worst.max(spec.check_equations(
            transition.column(j).as_slice(),
            None,
            None,
            |i| lagged[(i, j)],
            "Transition",
        )?);
    }
    let spectral_radius = stable_radius(&transition)?;
    let fixed = solve(
        current - lagged,
        DMatrix::from_column_slice(n, 1, &spec.constant),
        "Steady state",
    )?;
    let steady_state = fixed.as_slice();
    worst = worst.max(spec.check_equations(
        steady_state,
        Some(steady_state),
        None,
        |i| spec.constant[i],
        "Steady state",
    )?);

    let mut responses = vec![0.0; spec.horizon * n * k];
    let mut previous = DVector::zeros(n);
    let mut next = DVector::zeros(n);
    for j in 0..k {
        previous.fill(0.0);
        for h in 0..spec.horizon {
            if h == 0 {
                next.copy_from(&impact.column(j));
            } else {
                next.gemv(1.0, &transition, &previous, 0.0);
            }
            worst = worst.max(spec.check_equations(
                next.as_slice(),
                Some(previous.as_slice()),
                None,
                |i| {
                    if h == 0 {
                        spec.loadings[i * k + j]
                    } else {
                        0.0
                    }
                },
                "Response",
            )?);
            for i in 0..n {
                responses[(h * n + i) * k + j] = next[i];
            }
            std::mem::swap(&mut previous, &mut next);
        }
    }

    let mut simulation = Vec::with_capacity(periods * n);
    previous.copy_from_slice(spec.initial.as_deref().unwrap_or(steady_state));
    for shocks in spec.innovations.chunks_exact(k) {
        next.copy_from(&intercept);
        next.gemv(1.0, &transition, &previous, 1.0);
        next.gemv(1.0, &impact, &DVectorView::from_slice(shocks, k), 1.0);
        worst = worst.max(spec.check_equations(
            next.as_slice(),
            Some(previous.as_slice()),
            Some(shocks),
            |i| spec.constant[i],
            "Simulation",
        )?);
        simulation.extend_from_slice(next.as_slice());
        std::mem::swap(&mut previous, &mut next);
    }

    Ok(EquilibriumFit {
        variables: spec.variables.clone(),
        shocks: spec.shocks.clone(),
        steady_state: steady_state.to_vec(),
        transition: transition.transpose().as_slice().to_vec(),
        impact: impact.transpose().as_slice().to_vec(),
        responses,
        simulation,
        horizon: spec.horizon,
        periods,
        spectral_radius,
        max_relative_residual: worst,
    })
}
