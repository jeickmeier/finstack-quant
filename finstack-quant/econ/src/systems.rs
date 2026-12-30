//! Feasible generalized least squares on a common observation axis.
//!
//! The common observation axis allows residuals to covary across
//! equations within a date. Regressors may differ by equation. Stacking
//! is equation-major for both restrictions and coefficient covariance.

use crate::{
    check_finite, check_names, check_work, check_workspace, ensure_finite_computation,
    map_core_numeric,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::{BoundedSvd, RankCutoff, SvdOptions, rows_of},
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Estimation procedure for an aligned equation system.
///
/// Choose SUR for exogenous regressors with correlated equation errors.
/// Iterated SUR re-estimates the error weights. ThreeStage uses instruments
/// for endogenous regressors and does not accept SUR restrictions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SystemMethod {
    /// One feasible GLS update after equation-wise ordinary least squares.
    #[default]
    Sur,
    /// Repeat SUR updates until the relative coefficient change meets tolerance.
    IteratedSur,
    /// Projected-design GLS with equation-wise 2SLS structural residual weights.
    ThreeStage,
}

/// A structural regression in the system's common row order.
///
/// The row labels come from [`crate::SystemSpec`]. Match both the ordering
/// and the sample before fitting. Equations may have different term counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemEquation {
    /// Unique equation label used to interpret the corresponding coefficient block.
    pub name: String,
    /// Unique regressor labels in the order of columns of `x`.
    pub names: Vec<String>,
    /// Full-column-rank N × p design, with at least one term and p below N.
    /// Supply one row per common identifier and include any constant explicitly.
    pub x: Vec<Vec<f64>>,
    /// Dependent variable in the supplied measurement units, one value per row.
    pub y: Vec<f64>,
}

/// A single linear equality imposed on the joint SUR solve.
///
/// Supply one weight per stacked coefficient, including zeros for terms
/// outside this restriction. Equal coefficients across two equations use
/// opposite unit weights and a zero target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemRestriction {
    /// Linear combination in equation order, then term order, in original coefficient units.
    pub weights: Vec<f64>,
    /// Finite right-hand side in the units of the weighted coefficient sum.
    pub target: f64,
}

fn default_tolerance() -> f64 {
    1e-8
}

fn default_iterations() -> usize {
    100
}

/// Inputs and iteration policy for [`systems()`].
///
/// Rows label already aligned observations. No sorting or joining occurs.
/// Supply instruments only for three-stage least squares, and include
/// any intercept explicitly in each relevant design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemSpec {
    /// Unique observation identifiers shared by every equation and instrument block.
    pub rows: Vec<String>,
    /// At least two regressions. Order determines every stacked coefficient index.
    pub equations: Vec<SystemEquation>,
    /// Equation weighting and instrument policy, defaulting to one SUR update.
    #[serde(default)]
    pub method: SystemMethod,
    /// Independent equalities for either SUR method. Default is unrestricted.
    #[serde(default)]
    pub restrictions: Vec<SystemRestriction>,
    /// For 3SLS only, one shared matrix or one per equation, observation by instrument.
    /// For N rows and p terms, provide between p and N instrument columns for the
    /// corresponding equation. Include all exogenous terms and any constant.
    /// A shared block must cover the widest equation. Leave empty for SUR.
    #[serde(default)]
    pub instruments: Vec<Vec<Vec<f64>>>,
    /// Relative coefficient tolerance for iterated SUR in (0, 1), default 1e-8.
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// Positive budget for iterated SUR updates after the OLS pilot, default 100.
    #[serde(default = "default_iterations")]
    pub max_iterations: usize,
}

/// System estimates in original units. Coefficient arrays use equation then term order.
///
/// The weighting covariance comes from the preceding residual fit and
/// can differ from the final residual covariance. The joint coefficient
/// covariance uses the same stacking order as the restriction vectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemFit {
    /// Estimator applied to the supplied equations.
    pub method: SystemMethod,
    /// Common row identifiers in estimation order.
    pub rows: Vec<String>,
    /// Equation labels in coefficient-block order, also indexing residual rows.
    pub equations: Vec<String>,
    /// Regressor labels for each equation in stacking order.
    pub terms: Vec<Vec<String>>,
    /// Equality constraints imposed during every GLS solve.
    pub restrictions: Vec<SystemRestriction>,
    /// Structural coefficients in original outcome units per unit of regressor.
    pub coefficients: Vec<f64>,
    /// Model-based standard errors accounting for any linear constraints.
    pub std_errors: Vec<f64>,
    /// Joint model-based coefficient covariance including cross-equation blocks.
    pub covariance: Vec<Vec<f64>>,
    /// Structural predictions by equation then observation, using the original regressors.
    pub fitted: Vec<Vec<f64>>,
    /// Outcome minus structural prediction by equation then observation.
    pub residuals: Vec<Vec<f64>>,
    /// Structural error covariance used to weight the last GLS solve, with divisor N.
    pub weight_covariance: Vec<Vec<f64>>,
    /// Final error covariance across equations, uncentered with divisor N.
    pub error_covariance: Vec<Vec<f64>>,
    /// McElroy system R² with final error weights. Absent if all outcomes are constant.
    pub mcelroy_r_squared: Option<f64>,
    /// Gaussian log likelihood at the final SUR estimates. Absent for 3SLS.
    pub log_likelihood: Option<f64>,
    /// Completed GLS updates excluding the equation-wise pilot.
    pub iterations: usize,
    /// Infinity norm of the last coefficient step divided by max(1, previous infinity norm).
    pub relative_change: f64,
}

type Matrix = DMatrix<f64>;

fn validate(spec: &SystemSpec) -> Result<usize> {
    let n = spec.rows.len();
    let m = spec.equations.len();
    if m < 2 || n < m || !(0.0 < spec.tolerance && spec.tolerance < 1.0) || spec.max_iterations == 0
    {
        return Err(Error::Validation(
            "systems need at least two equations, at least as many rows, tolerance in (0,1) and a positive iteration limit".into(),
        ));
    }
    let three_stage = spec.method == SystemMethod::ThreeStage;
    if three_stage {
        if !spec.restrictions.is_empty() || ![1, m].contains(&spec.instruments.len()) {
            return Err(Error::Validation(
                "3SLS needs one shared or one instrument matrix per equation and no restrictions"
                    .into(),
            ));
        }
    } else if !spec.instruments.is_empty() {
        return Err(Error::Validation("SUR takes no instrument matrices".into()));
    }
    check_names(&spec.rows, false)?;
    check_names(
        &spec
            .equations
            .iter()
            .map(|eq| eq.name.clone())
            .collect::<Vec<_>>(),
        false,
    )?;
    let mut k = 0usize;
    let mut q = 0;
    let mut projection_work = 0usize;
    for z in &spec.instruments {
        let width = z.first().map_or(0, Vec::len);
        if width == 0 || width > n || z.len() != n || z.iter().any(|row| row.len() != width) {
            return Err(Error::Validation("instrument blocks must be rectangular, aligned and no wider than the common sample".into()));
        }
        q = q.max(width);
        projection_work =
            projection_work.saturating_add(n.saturating_mul(width).saturating_mul(width));
        check_finite(z.iter().flatten())?;
    }
    for (i, eq) in spec.equations.iter().enumerate() {
        let p = eq.names.len();
        if p == 0
            || p >= n
            || eq.y.len() != n
            || eq.x.len() != n
            || eq.x.iter().any(|row| row.len() != p)
        {
            return Err(Error::Validation(format!(
                "{} needs aligned x and y with 0 < columns < rows",
                eq.name
            )));
        }
        check_names(&eq.names, false)?;
        check_finite(&eq.y)?;
        check_finite(eq.x.iter().flatten())?;
        k = k.saturating_add(p);
        if three_stage {
            let z = &spec.instruments[if spec.instruments.len() == 1 { 0 } else { i }];
            if z[0].len() < p {
                return Err(Error::Validation(format!(
                    "{} needs at least {p} instruments",
                    eq.name
                )));
            }
        }
    }
    if spec.restrictions.len() > k
        || spec
            .restrictions
            .iter()
            .any(|r| r.weights.len() != k || !r.target.is_finite())
    {
        return Err(Error::Validation(format!(
            "expected at most {k} restrictions with {k} weights each and finite targets"
        )));
    }
    check_finite(spec.restrictions.iter().flat_map(|r| &r.weights))?;
    let updates = if spec.method == SystemMethod::IteratedSur {
        spec.max_iterations
    } else {
        1
    };
    let stacked = n.saturating_mul(m);
    let work = stacked
        .saturating_mul(k)
        .saturating_mul(k)
        .saturating_mul(updates)
        .saturating_add(projection_work);
    check_work(work, "system estimation")?;
    check_workspace(stacked.saturating_mul(k.max(q)).saturating_mul(12))?;
    Ok(k)
}

fn matrix(rows: &[Vec<f64>]) -> Matrix {
    Matrix::from_fn(rows.len(), rows[0].len(), |i, j| rows[i][j])
}

fn normalize_columns(a: &mut Matrix) -> Result<Vec<f64>> {
    a.column_iter_mut()
        .map(|mut column| {
            let scale = column.amax();
            if !scale.is_finite() || scale == 0. {
                return Err(Error::Validation(
                    "system contains a zero or nonfinite column".into(),
                ));
            }
            column /= scale;
            Ok(scale)
        })
        .collect()
}

fn decompose(a: Matrix) -> Result<(BoundedSvd, f64)> {
    let svd = BoundedSvd::compute(a, SvdOptions::thin())
        .map_err(|e| map_core_numeric("system decomposition", e))?;
    let cutoff = svd.check_full_column_rank(RankCutoff::RowsEps {
        factor: 8.,
        floor: 1.,
    })?;
    Ok((svd, cutoff))
}

fn left(svd: &BoundedSvd) -> Result<&Matrix> {
    svd.u()
        .ok_or_else(|| Error::Computation("system SVD missing left vectors".into()))
}

fn right_t(svd: &BoundedSvd) -> Result<&Matrix> {
    svd.v_t()
        .ok_or_else(|| Error::Computation("system SVD missing right vectors".into()))
}

fn least_squares(svd: &BoundedSvd, cutoff: f64, y: &Matrix) -> Result<Matrix> {
    svd.solve(y, cutoff)
        .map_err(|e| map_core_numeric("system solve", e))
}

struct Design {
    // Original regressors for structural residuals and projected regressors for GLS.
    x: Vec<Matrix>,
    h: Vec<Matrix>,
    y: Matrix,
    pilot: Matrix,
}

impl Design {
    fn prepare(spec: &SystemSpec, k: usize) -> Result<Self> {
        let n = spec.rows.len();
        let y = Matrix::from_fn(spec.equations.len(), n, |i, j| spec.equations[i].y[j]);
        let mut x = Vec::new();
        let mut h = Vec::new();
        let mut pilot = Matrix::zeros(k, 1);
        // Factor a shared instrument block only once, even with many equations.
        let instruments = spec
            .instruments
            .iter()
            .map(|z| {
                let mut block = matrix(z);
                normalize_columns(&mut block)?;
                decompose(block).map(|(svd, _)| svd)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut offset = 0;
        for (i, eq) in spec.equations.iter().enumerate() {
            let original = matrix(&eq.x);
            let mut design = original.clone();
            let scales = normalize_columns(&mut design)?;
            if !instruments.is_empty() {
                let u = left(&instruments[if instruments.len() == 1 { 0 } else { i }])?;
                design = u * (u.transpose() * design);
            }
            // Test rank in units of the original X, before rescaling the projection.
            let (svd, cutoff) = decompose(design.clone())?;
            let b = least_squares(&svd, cutoff, &Matrix::from_column_slice(n, 1, &eq.y))?;
            for (j, scale) in scales.iter().enumerate() {
                pilot[(offset + j, 0)] = b[(j, 0)] / scale;
                design.column_mut(j).scale_mut(*scale);
            }
            offset += scales.len();
            x.push(original);
            h.push(design);
        }
        Ok(Self { x, h, y, pilot })
    }

    fn fitted(&self, beta: &Matrix) -> Matrix {
        let mut offset = 0;
        let mut fitted = Matrix::zeros(self.y.nrows(), self.y.ncols());
        for (mut row, x) in fitted.row_iter_mut().zip(&self.x) {
            row.copy_from(&(x * beta.rows(offset, x.ncols())).transpose());
            offset += x.ncols();
        }
        fitted
    }

    fn solve(
        &self,
        whitening: &Matrix,
        restrictions: &[SystemRestriction],
    ) -> Result<(Matrix, Matrix)> {
        let (m, n) = self.y.shape();
        let mut stack = Matrix::zeros(n * m, self.pilot.nrows());
        let mut offset = 0;
        for (j, h) in self.h.iter().enumerate() {
            for i in j..m {
                stack
                    .view_mut((i * n, offset), (n, h.ncols()))
                    .copy_from(&(h * whitening[(i, j)]));
            }
            offset += h.ncols();
        }
        let scales = normalize_columns(&mut stack)?;
        let (svd, cutoff) = decompose(stack)?;
        let y = (whitening * &self.y)
            .transpose()
            .reshape_generic(nalgebra::Dyn(n * m), nalgebra::Dyn(1));
        let mut beta = least_squares(&svd, cutoff, &y)?;
        // L L' is the unrestricted GLS covariance. Keep the root for restriction projection.
        let mut root = right_t(&svd)?.transpose();
        for (mut column, s) in root.column_iter_mut().zip(svd.singular_values()) {
            column /= *s;
        }
        for (i, scale) in scales.iter().enumerate() {
            beta[(i, 0)] /= scale;
            root.row_mut(i).unscale_mut(*scale);
        }
        if !restrictions.is_empty() {
            restrict(&mut beta, &mut root, restrictions)?;
        }
        let covariance = &root * root.transpose();
        check_finite(beta.iter().chain(covariance.iter()))?;
        Ok((beta, covariance))
    }
}

// Project the unconstrained fit in covariance-root coordinates. Using the SVD
// of (R L)' avoids squaring the condition number in R L L' R'.
fn restrict(
    beta: &mut Matrix,
    root: &mut Matrix,
    restrictions: &[SystemRestriction],
) -> Result<()> {
    let r = Matrix::from_fn(restrictions.len(), beta.nrows(), |i, j| {
        restrictions[i].weights[j]
    });
    let target = Matrix::from_fn(restrictions.len(), 1, |i, _| restrictions[i].target);
    let mut t = (&r * &*root).transpose();
    let scales = normalize_columns(&mut t)?;
    let (svd, _) = decompose(t)?;
    let u = left(&svd)?;
    let mut rhs = &target - &r * &*beta;
    for (v, scale) in rhs.iter_mut().zip(scales) {
        *v /= scale;
    }
    let mut z = right_t(&svd)? * rhs;
    for (v, s) in z.iter_mut().zip(svd.singular_values()) {
        *v /= s;
    }
    let direction = &*root * u;
    *beta += &direction * z;
    *root -= direction * u.transpose();
    let errors = &r * &*beta - &target;
    let sizes = r.abs() * beta.abs() + target.abs();
    for (error, size) in errors.iter().zip(sizes.iter()) {
        if !error.is_finite()
            || !size.is_finite()
            || error.abs() > 128. * f64::EPSILON * beta.nrows() as f64 * size.max(1.)
        {
            return Err(Error::Computation(
                "system restrictions are numerically unresolved".into(),
            ));
        }
    }
    Ok(())
}

struct Weights {
    covariance: Matrix,
    whitening: Matrix,
    log_det: f64,
}

impl Weights {
    fn from_residuals(y: &Matrix, e: &Matrix) -> Result<Self> {
        let (m, n) = y.shape();
        check_finite(e.iter())?;
        let covariance = (e * e.transpose()) / n as f64;
        check_finite(covariance.iter())?;
        let singular = || Error::Validation("singular system residual covariance".into());
        let l = covariance.clone().cholesky().ok_or_else(singular)?.l();
        for i in 0..m {
            if e.row(i).amax() <= 8. * f64::EPSILON * n as f64 * y.row(i).amax()
                || l[(i, i)] * l[(i, i)] <= 8. * f64::EPSILON * n as f64 * covariance[(i, i)]
            {
                return Err(singular());
            }
        }
        let whitening = l
            .solve_lower_triangular(&Matrix::identity(m, m))
            .ok_or_else(singular)?;
        check_finite(whitening.iter())?;
        let log_det = 2. * neumaier_sum(l.diagonal().iter().map(|v| elementary::log(*v)))?;
        Ok(Self {
            covariance,
            whitening,
            log_det,
        })
    }
}

/// Estimate SUR, linearly restricted SUR, iterated SUR or three-stage least squares.
///
/// All updates use structural residual cross-products divided by the common
/// observation count. The unrestricted pilot is equation-wise OLS for SUR or
/// 2SLS for 3SLS. GLS uses actual regressors for SUR and instrument projections
/// for 3SLS. Model covariance assumes independent observations with a common
/// cross-equation covariance. With distinct instruments this projected-design
/// convention requires orthogonality to the other equations' structural and
/// projection errors. It does not implement general system GMM.
///
/// # Arguments
///
/// * `spec` - [`crate::SystemSpec`] groups at least two equations sharing N
///   ordered row identifiers, with N at least the equation count. Give each
///   equation N outcomes and a finite N-row full-rank design with fewer
///   terms than rows. Include any intercept as an explicit column. For SUR,
///   leave instruments empty and stack any equality weights by equation
///   then term. For three-stage least squares, omit restrictions and supply
///   one common instrument matrix or one per equation. Iterated SUR stops
///   on the requested relative coefficient tolerance or fails at the update
///   limit.
///
/// # Returns
///
/// [`crate::SystemFit`] contains a stacked coefficient vector and its
/// square joint covariance, with fitted values and residuals in separate
/// equation rows. The Gaussian log likelihood is available for SUR only.
/// The iteration count excludes the unrestricted pilot.
///
/// # References
///
/// - Zellner (1962), [An Efficient Method of Estimating Seemingly Unrelated Regressions and Tests for Aggregation Bias](https://doi.org/10.1080/01621459.1962.10480664),
///   for feasible GLS with correlated equation errors.
/// - Zellner and Theil (1962), [Three-Stage Least Squares: Simultaneous Estimation of Simultaneous Equations](https://doi.org/10.2307/1911287),
///   for instrument projection followed by system weighting.
///
/// # Examples
///
/// Estimate two intercept equations using the same four dates. The
/// columns of ones explicitly request equation-specific means.
///
/// ```
/// use finstack_quant_econ::{SystemEquation, SystemMethod, SystemSpec, systems};
///
/// let equation = |name: &str, y| SystemEquation {
///     name: name.to_owned(), names: vec!["mean".into()], x: vec![vec![1.]; 4], y,
/// };
/// let fit = systems(&SystemSpec {
///     rows: ["Q1", "Q2", "Q3", "Q4"].map(String::from).to_vec(),
///     equations: vec![
///         equation("demand", vec![1., 2., 3., 4.]),
///         equation("supply", vec![2., 4., 1., 3.]),
///     ],
///     method: SystemMethod::Sur, restrictions: vec![], instruments: vec![],
///     tolerance: 1e-8, max_iterations: 100,
/// })?;
/// assert_eq!(fit.equations, ["demand", "supply"]);
/// assert_eq!(fit.coefficients.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dimensions, nonfinite data, deficient identification,
/// dependent restrictions, singular error weights, excess work and failed
/// convergence. A successful iterated fit always meets the requested tolerance.
pub fn systems(spec: &SystemSpec) -> Result<SystemFit> {
    let k = validate(spec)?;
    let design = Design::prepare(spec, k)?;
    let mut previous = design.pilot.clone();
    let mut weights = Weights::from_residuals(&design.y, &(&design.y - design.fitted(&previous)))?;
    for iterations in 1..=spec.max_iterations {
        let (beta, covariance) = design.solve(&weights.whitening, &spec.restrictions)?;
        let relative_change = ensure_finite_computation(
            (&beta - &previous).amax() / previous.amax().max(1.),
            "nonfinite system step",
        )?;
        let fitted = design.fitted(&beta);
        let residuals = &design.y - &fitted;
        let next = Weights::from_residuals(&design.y, &residuals)?;
        if spec.method == SystemMethod::IteratedSur && relative_change > spec.tolerance {
            weights = next;
            previous = beta;
            continue;
        }
        let (m, n) = design.y.shape();
        let mut centered = design.y;
        for mut row in centered.row_iter_mut() {
            // Shift first so a constant decimal outcome centers to exactly zero.
            let origin = row[0];
            row.add_scalar_mut(-origin);
            let mean = neumaier_sum(row.iter().copied())? / n as f64;
            row.add_scalar_mut(-mean);
        }
        let total = ensure_finite_computation(
            (&next.whitening * centered).norm_squared(),
            "nonfinite weighted total",
        )?;
        let mcelroy_r_squared = if total == 0. {
            None
        } else {
            Some(ensure_finite_computation(
                1. - (&next.whitening * &residuals).norm_squared() / total,
                "nonfinite system R squared",
            )?)
        };
        let log_likelihood = (spec.method != SystemMethod::ThreeStage).then(|| {
            -0.5 * n as f64
                * (m as f64 * (1. + elementary::log(std::f64::consts::TAU)) + next.log_det)
        });
        return Ok(SystemFit {
            method: spec.method,
            rows: spec.rows.clone(),
            equations: spec.equations.iter().map(|eq| eq.name.clone()).collect(),
            terms: spec.equations.iter().map(|eq| eq.names.clone()).collect(),
            restrictions: spec.restrictions.clone(),
            coefficients: beta.as_slice().to_vec(),
            std_errors: covariance.diagonal().iter().map(|v| v.sqrt()).collect(),
            covariance: rows_of(&covariance),
            fitted: rows_of(&fitted),
            residuals: rows_of(&residuals),
            weight_covariance: rows_of(&weights.covariance),
            error_covariance: rows_of(&next.covariance),
            mcelroy_r_squared,
            log_likelihood,
            iterations,
            relative_change,
        });
    }
    Err(Error::Computation(
        "iterated SUR exhausted the iteration budget".into(),
    ))
}
