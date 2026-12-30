//! One endogenous regressor, excluded-instrument diagnostics and Anderson–Rubin tests.
//!
//! The instrument space contains all included controls. The second solve replaces the
//! treatment by its projection and retains the controls. Its covariance
//! uses structural errors on the original treatment.
//! See [IV estimation and covariance](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).

use crate::regression::linear::{self, residual_tolerance};
use crate::{Covariance, LinearFit, LinearSpec, PanelIndex, PanelSummary, panel};
use finstack_quant_core::math::{
    elementary,
    special_functions::{chi_squared_survival, f_survival},
    stats::LeastSquares,
    summation::neumaier_sum,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Common design for a single endogenous treatment and one or more instruments.
///
/// Use this design with [`crate::iv()`] for a point estimate or
/// [`crate::anderson_rubin()`] for a test at a specified effect.
/// Keep the included controls separate from excluded instruments.
/// Panel keys trigger common absorption and singleton pruning across
/// the outcome, treatment and both predictor blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IvSpec {
    /// Exogenous columns included in both stages, in input order. May be empty.
    pub controls: Vec<String>,
    /// Excluded instrument names in input order, disjoint from controls and treatment.
    pub instruments: Vec<String>,
    /// Name of the single endogenous regressor, reported last in the structural fit.
    pub treatment: String,
    /// Include a constant in both stages. Fixed effects require `false`.
    pub intercept: bool,
    /// Classical or HC1 for cross sections, entity-clustered CR0 or CR1 for panels.
    pub covariance: Covariance,
    /// Two-sided coefficient interval coverage as a fraction strictly between zero and one.
    pub level: f64,
    /// Unit and period identifiers for fixed effects. Omit for cross sections.
    pub panel: Option<PanelIndex>,
}

/// Reference distribution of a joint excluded-instrument test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TestLaw {
    /// Classical finite-sample F statistic under homoskedastic normal errors.
    F,
    /// Asymptotic Wald chi-square under robust or clustered covariance.
    ChiSquared,
}

/// Joint test on the excluded instruments in a reduced-form regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstrumentTest {
    /// Hypothesized outcome change per treatment unit. Absent for first-stage relevance.
    pub null: Option<f64>,
    /// Reference law for the reported statistic.
    pub law: TestLaw,
    /// Number of excluded instruments, also the F numerator or chi-square degrees of freedom.
    pub df: usize,
    /// Reduced-form residual degrees of freedom for a classical F test only.
    pub denominator_df: Option<usize>,
    /// Retained observations after any singleton pruning.
    pub n_obs: usize,
    /// F or Wald statistic, absent when its covariance cannot support the restrictions.
    pub statistic: Option<f64>,
    /// Upper-tail probability under the stated law, absent when the test is unavailable.
    pub p_value: Option<f64>,
    /// Reason a valid design has no estimable test statistic or p-value.
    pub unavailable: Option<String>,
}

/// Two-stage least squares estimates and first-stage relevance diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IvFit {
    /// Structural estimates in intercept, controls and treatment order, with structural errors.
    pub fit: LinearFit,
    /// Absorption and original-row provenance for panel fits only.
    pub panel: Option<PanelSummary>,
    /// Fraction of treatment variation after controls explained by the excluded instruments.
    pub partial_r_squared: f64,
    /// Joint test that the excluded instrument coefficients in the first stage are zero.
    pub first_stage: InstrumentTest,
}

/// Fit two-stage least squares for a single endogenous treatment (cross-sectional or fixed effects).
///
/// Supply `spec.panel` with `intercept: false` and CR0 or CR1 covariance to absorb entity
/// (and optional period) fixed effects identically in both stages.
///
/// # Arguments
///
/// * `controls` - Included exogenous predictors in both stages. Flatten the finite
///   matrix by observation, one row per outcome and one column per `spec.controls`
///   label. Use an empty slice if there are no controls and omit the automatic
///   intercept.
/// * `y` - One finite structural outcome in common units per original observation.
///   Keep the same order as the designs and any panel keys, including rows that
///   fixed-effect absorption may later drop.
/// * `treatment` - Observed endogenous regressor in its original units, one finite
///   value per outcome. Supply observed values directly so the estimator can project
///   them and recover structural residuals.
/// * `instruments` - Finite excluded instruments only, flattened by observation in
///   `spec.instruments` order. Supply at least one instrument per row. Controls and
///   any intercept enter the instrument space automatically.
/// * `spec` - [`crate::IvSpec`] names each regressor and instrument and sets
///   fractional coverage in (0, 1). For cross sections choose classical or HC1
///   covariance. For fixed effects give one entity and period key per row, turn off
///   the intercept and choose entity-clustered CR0 or CR1.
///
/// # Returns
///
/// The structural [`crate::LinearFit`], partial first-stage R², joint
/// excluded-instrument test and optional panel sample provenance.
/// A singular test covariance can leave the structural fit available.
/// For several endogenous regressors see [`crate::k_class()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{iv, Covariance, IvSpec};
///
/// let design = IvSpec {
///     controls: vec![], instruments: vec!["offer".into()], treatment: "dose".into(),
///     intercept: true, covariance: Covariance::Hc1, level: 0.95, panel: None,
/// };
/// let fit = iv(
///     &[], &[5., 9., 17., 19., -6., 6., 11., 7.],
///     &[2., 3., 5., 7., -2., 1., 4., 3.], &[1., 1., 3., 5., -3., 0., 4., 2.],
///     &design,
/// )?;
/// assert_eq!(fit.first_stage.n_obs, 8);
/// assert!(fit.panel.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid or mismatched samples, rank loss in either stage and
/// unrepresentable numerical results. A weak but identified first stage
/// remains estimable. Use [`anderson_rubin`] for inference under weak identification.
///
/// # References
///
/// Basmann (1957), [A Generalized Classical Method of Linear Estimation
/// of Coefficients in a Structural Equation](https://www.jstor.org/stable/i332608)
/// describes the structural estimation problem. For the distinction between
/// projected regressors and structural errors, see the [linear IV covariance
/// formulas](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).
pub fn iv(
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    spec: &IvSpec,
) -> Result<IvFit> {
    Sample::prepare(controls, y, treatment, instruments, spec)?.estimate(spec)
}

/// Test a treatment effect without estimating the structural coefficient.
///
/// Regress the null-adjusted outcome on the full instrument space. Test
/// only the excluded instruments. This remains defined when their
/// projection of treatment contributes no additional identifying variation.
///
/// # Arguments
///
/// * `controls` - Exogenous predictors in the reduced form. Flatten the finite
///   matrix by observation, one row per outcome and one column per `spec.controls`
///   label. Use an empty slice if there are no controls and omit the automatic
///   intercept.
/// * `y` - Observed structural outcomes before imposing the null. Supply one finite
///   value per row of the common design, aligned to any original panel keys.
/// * `treatment` - Observed endogenous regressor, one finite value per outcome. Use
///   the same treatment unit as in `null`. The reduced-form test adjusts the outcome
///   using this observed series even if the first stage is weak.
/// * `instruments` - Finite excluded instruments only, flattened by observation in
///   `spec.instruments` order. Supply at least one instrument per row. Controls and
///   any intercept enter the instrument space automatically.
/// * `spec` - [`crate::IvSpec`] names each regressor and instrument and sets
///   fractional coverage in (0, 1). For cross sections choose classical or HC1
///   covariance. For fixed effects give one entity and period key per row, turn off
///   the intercept and choose entity-clustered CR0 or CR1.
/// * `null` - Finite hypothesized effect in outcome units per treatment unit. The
///   reduced form regresses `y - null * treatment` on the included and excluded
///   instruments and tests the excluded coefficients jointly.
///
/// # Returns
///
/// An imposed-null test with sample size, reference law and degrees of
/// freedom. Check `unavailable` when the covariance cannot support the
/// restrictions. To invert a family of tests use [`crate::anderson_rubin_set()`].
///
/// # Errors
///
/// Rejects invalid inputs, rank-deficient reduced forms and numerical
/// failures. A singular restriction covariance produces an unavailable test.
///
/// # References
///
/// Anderson and Rubin (1949), [Estimation of the Parameters of a Single
/// Equation in a Complete System of Stochastic Equations](https://www.jstor.org/stable/2236803)
/// gives the classical null test. Robust and clustered variants here use
/// an asymptotic Wald reference instead of the classical F law.
pub fn anderson_rubin(
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    spec: &IvSpec,
    null: f64,
) -> Result<InstrumentTest> {
    Sample::prepare(controls, y, treatment, instruments, spec)?.test_null(spec, null)
}

pub(crate) struct Sample {
    pub(crate) y: Vec<f64>,
    pub(crate) d: Vec<f64>,
    // Controls followed by excluded instruments, in retained observation order.
    pub(crate) design: Vec<f64>,
    pub(crate) reduced: LinearSpec,
    pub(crate) rows: Vec<usize>,
    pub(crate) panel: Option<PanelSummary>,
}

impl Sample {
    pub(crate) fn test_null(&self, spec: &IvSpec, null: f64) -> Result<InstrumentTest> {
        if !null.is_finite() {
            return Err(Error::Validation(
                "Anderson–Rubin null must be finite".into(),
            ));
        }
        let adjusted: Vec<_> = self
            .y
            .iter()
            .zip(&self.d)
            .map(|(&y, &d)| (-null).mul_add(d, y))
            .collect();
        if adjusted.iter().any(|v| !v.is_finite()) {
            return Err(Error::Computation(
                "Anderson–Rubin adjusted outcome overflowed".into(),
            ));
        }
        let solution = self.reduced_form(&adjusted)?;
        let floor = residual_tolerance(&self.y, spec.intercept)
            + null.abs() * residual_tolerance(&self.d, spec.intercept);
        self.test(
            &solution,
            &adjusted,
            spec.instruments.len(),
            Some(null),
            floor,
        )
    }

    pub(crate) fn prepare(
        controls: &[f64],
        y: &[f64],
        treatment: &[f64],
        instruments: &[f64],
        spec: &IvSpec,
    ) -> Result<Self> {
        let n = y.len();
        let p = spec.controls.len();
        let q = spec.instruments.len();
        let width = p.saturating_add(q);
        if q == 0
            || n <= width.saturating_add(usize::from(spec.intercept))
            || n != treatment.len()
            || n.checked_mul(p) != Some(controls.len())
            || n.checked_mul(q) != Some(instruments.len())
        {
            return Err(Error::Validation(format!(
                "IV requires aligned rows, excluded instruments and positive residual degrees of freedom ({n} outcomes, {p} controls, {q} instruments)"
            )));
        }
        // Budget for the full and restricted solves, retained inputs, score
        // rows and the small restriction covariance, with k² bounded by nk.
        let k = width + usize::from(spec.intercept);
        crate::check_workspace(n.saturating_mul(k.saturating_mul(16).saturating_add(32)))?;
        crate::check_level(spec.level)?;
        let mut names = spec.controls.clone();
        names.extend_from_slice(&spec.instruments);
        names.push(spec.treatment.clone());
        crate::check_names(&names, spec.intercept)?;
        names.truncate(width);
        match (&spec.panel, spec.covariance) {
            (None, Covariance::Classical | Covariance::Hc1) => {}
            (Some(_), Covariance::Cr0 | Covariance::Cr1) if !spec.intercept => {}
            (None, _) => {
                return Err(Error::Validation(
                    "IV requires classical or HC1 covariance".into(),
                ));
            }
            (Some(_), _) => {
                return Err(Error::Validation(
                    "Panel IV requires CR0 or CR1 covariance and no intercept".into(),
                ));
            }
        }
        if y.iter()
            .chain(treatment)
            .chain(controls)
            .chain(instruments)
            .any(|v| !v.is_finite())
        {
            return Err(Error::Validation(
                "IV requires finite outcomes, treatments, controls and instruments".into(),
            ));
        }
        let mut columns = vec![y.to_vec(), treatment.to_vec()];
        for (matrix, count) in [(controls, p), (instruments, q)] {
            columns.extend(panel::columns_of(matrix, count));
        }
        let panel = spec
            .panel
            .as_ref()
            .map(|index| panel::absorb(&mut columns, index))
            .transpose()?;
        if panel.as_ref().is_some_and(|summary| summary.entities < 2) {
            return Err(Error::Validation(
                "Panel IV requires at least two retained entity clusters".into(),
            ));
        }
        let rows = panel
            .as_ref()
            .map_or_else(|| (0..n).collect(), |s| s.rows.clone());
        let absorbed = panel.as_ref().map_or(0, |s| s.absorbed_rank);
        if rows.len() <= width + usize::from(spec.intercept) + absorbed {
            return Err(Error::Validation(format!(
                "IV reduced form has no residual degrees of freedom after absorbing {absorbed} effects on {} rows",
                rows.len()
            )));
        }
        let clusters = spec
            .panel
            .as_ref()
            .map(|index| rows.iter().map(|&i| index.entities[i]).collect());
        let reduced = LinearSpec {
            periods: None,
            names,
            intercept: spec.intercept,
            covariance: spec.covariance,
            level: spec.level,
            weights: None,
            clusters,
            other_clusters: None,
        };
        let design = panel::row_major(&columns[2..]);
        Ok(Self {
            y: std::mem::take(&mut columns[0]),
            d: std::mem::take(&mut columns[1]),
            design,
            reduced,
            rows,
            panel,
        })
    }

    fn absorbed(&self) -> usize {
        self.panel.as_ref().map_or(0, |s| s.absorbed_rank)
    }

    fn reduced_form(&self, outcome: &[f64]) -> Result<LeastSquares> {
        LeastSquares::fit(
            &self.design,
            self.reduced.names.len(),
            outcome,
            self.reduced.intercept,
            None,
        )
    }

    fn estimate(mut self, spec: &IvSpec) -> Result<IvFit> {
        let p = spec.controls.len();
        let width = self.reduced.names.len();
        let (first, partial_r_squared) =
            first_stage(&self.design, width, p, &self.d, spec.intercept)?;
        let first_stage = self.test(&first, &self.d, spec.instruments.len(), None, 0.0)?;
        let (second, structural) = structural_fit(
            &self.design,
            width,
            p,
            &self.d,
            &self.y,
            spec.intercept,
            &first,
        )?;
        self.reduced.names.truncate(p);
        self.reduced.names.push(spec.treatment.clone());
        let fit = linear::inference(
            &second,
            &self.reduced,
            self.absorbed(),
            &self.rows,
            &structural,
            &self.y,
        )?;
        Ok(IvFit {
            fit,
            panel: self.panel,
            partial_r_squared,
            first_stage,
        })
    }

    pub(crate) fn test(
        &self,
        solution: &LeastSquares,
        outcome: &[f64],
        q: usize,
        null: Option<f64>,
        tolerance_floor: f64,
    ) -> Result<InstrumentTest> {
        let classical = matches!(self.reduced.covariance, Covariance::Classical);
        let n = self.rows.len();
        let residual_df = n - self.absorbed() - solution.coefficients().len();
        let mut test = InstrumentTest {
            null,
            law: if classical {
                TestLaw::F
            } else {
                TestLaw::ChiSquared
            },
            df: q,
            denominator_df: classical.then_some(residual_df),
            n_obs: n,
            statistic: None,
            p_value: None,
            unavailable: None,
        };
        let tol = residual_tolerance(outcome, self.reduced.intercept).max(tolerance_floor);
        if solution.residuals().iter().all(|v| v.abs() <= tol) {
            test.unavailable = Some("Reduced form has no residual variation".into());
            return Ok(test);
        }
        let fit = linear::inference(
            solution,
            &self.reduced,
            self.absorbed(),
            &self.rows,
            solution.residuals(),
            outcome,
        )?;
        let Some(wald) = joint_wald(&fit, q)? else {
            test.unavailable =
                Some("Excluded-instrument covariance is singular or numerically unresolved".into());
            return Ok(test);
        };
        let (statistic, p_value) = if classical {
            let f = wald / q as f64;
            (f, f_survival(f, q, residual_df)?)
        } else {
            (wald, chi_squared_survival(wald, q)?)
        };
        test.statistic = Some(statistic);
        test.p_value = Some(p_value);
        Ok(test)
    }
}

// Keep identification separate from covariance. Local projections need
// the same rank checks and structural errors, but use date-level inference.
pub(crate) fn first_stage(
    design: &[f64],
    width: usize,
    p: usize,
    d: &[f64],
    intercept: bool,
) -> Result<(LeastSquares, f64)> {
    let first = LeastSquares::fit(design, width, d, intercept, None)?;
    let restricted = if p == 0 && !intercept {
        None
    } else {
        let controls: Vec<_> = design
            .chunks_exact(width)
            .flat_map(|row| row[..p].iter().copied())
            .collect();
        Some(LeastSquares::fit(&controls, p, d, intercept, None)?)
    };
    let (u, slopes) = match &restricted {
        Some(fit) => (
            fit.residuals(),
            &fit.coefficients()[usize::from(intercept)..],
        ),
        None => (d, &[][..]),
    };
    let scale = u.iter().map(|v| v.abs()).fold(0.0, f64::max);
    let mut error = residual_tolerance(d, intercept);
    if scale <= error {
        return Err(Error::Validation(
            "IV treatment has no variation after controls".into(),
        ));
    }

    // For u = M_X d, (M_X Z)'u = Z'u. Check these moments directly,
    // before a noisy difference of fitted values can be rescaled into
    // a full-rank treatment. The bound includes cancellation in Xγ.
    let mut column = Vec::with_capacity(u.len());
    for j in 0..width {
        column.clear();
        column.extend(design.chunks_exact(width).map(|row| row[j]));
        if let Some(slope) = slopes.get(j) {
            error += slope.abs() * residual_tolerance(&column, intercept);
            continue;
        }
        if resolved_moment(&mut column, u, scale, error, intercept)? {
            // Differencing the residuals preserves weak projections that
            // subtraction of nearly equal sums of squares would erase.
            let partial = partial_r2(u, first.residuals(), scale)?;
            return Ok((first, partial));
        }
    }
    Err(Error::Validation(
        "IV projected treatment loses rank after controls".into(),
    ))
}

pub(crate) fn structural_fit(
    design: &[f64],
    width: usize,
    p: usize,
    d: &[f64],
    y: &[f64],
    intercept: bool,
    first: &LeastSquares,
) -> Result<(LeastSquares, Vec<f64>)> {
    let mut projected = Vec::with_capacity((p + 1) * d.len());
    for (i, row) in design.chunks_exact(width).enumerate() {
        projected.extend_from_slice(&row[..p]);
        projected.push(d[i] - first.residuals()[i]);
    }
    if projected.iter().any(|x| !x.is_finite()) {
        return Err(Error::Computation(
            "IV projected treatment overflowed".into(),
        ));
    }
    let second = LeastSquares::fit(&projected, p + 1, y, intercept, None)?;
    let beta = second.coefficients()[p + usize::from(intercept)];
    // y - Xb - dθ = (y - Xb - d_hat θ) - (d - d_hat)θ.
    let structural: Vec<_> = second
        .residuals()
        .iter()
        .zip(first.residuals())
        .map(|(&e, &v)| (-beta).mul_add(v, e))
        .collect();
    if structural.iter().any(|e| !e.is_finite()) {
        return Err(Error::Computation(
            "IV structural residual overflowed".into(),
        ));
    }
    Ok((second, structural))
}

// Compare |z'u| to the error bound on each u_i times the column one-norm.
// A shift of z is immaterial when X includes a constant.
fn resolved_moment(
    z: &mut [f64],
    u: &[f64],
    scale: f64,
    error: f64,
    intercept: bool,
) -> Result<bool> {
    if intercept {
        let lo = z.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let origin = lo.midpoint(hi);
        for v in z.iter_mut() {
            *v -= origin;
        }
    }
    let magnitude = z.iter().map(|v| v.abs()).fold(0., f64::max);
    if magnitude == 0.0 {
        return Ok(false);
    }
    let scaled = z.iter().map(|v| v / magnitude);
    let bound = (error / scale) * neumaier_sum(scaled.clone().map(f64::abs))?;
    let product = neumaier_sum(scaled.zip(u).map(|(z, u)| z * (u / scale)))?;
    Ok(product.abs() > bound)
}

fn partial_r2(restricted: &[f64], full: &[f64], scale: f64) -> Result<f64> {
    let denominator = neumaier_sum(restricted.iter().map(|x| elementary::powi(x / scale, 2)))?;
    let numerator = neumaier_sum(
        restricted
            .iter()
            .zip(full)
            .map(|(r, f)| elementary::powi(r / scale - f / scale, 2)),
    )
    .map_err(|_| Error::Computation("IV partial R² cannot be represented".into()))?;
    let ratio = numerator / denominator;
    let tol = 8.0 * f64::EPSILON * restricted.len() as f64;
    if ratio <= tol * tol {
        return Err(Error::Validation(
            "IV projected treatment loses rank after controls".into(),
        ));
    }
    if !ratio.is_finite() || ratio > 1.0 + tol {
        return Err(Error::Computation(
            "IV nested first-stage projections are inconsistent".into(),
        ));
    }
    Ok(ratio.min(1.0))
}

// Standardize the restriction covariance before judging rank, so the
// treatment and instrument units do not determine whether a test exists.
fn joint_wald(fit: &LinearFit, q: usize) -> Result<Option<f64>> {
    let start = fit.coefficients.len() - q;
    if fit.statistics[start..].iter().any(Option::is_none) {
        return Ok(None);
    }
    let covariance: Vec<_> = fit.covariance[start..]
        .iter()
        .map(|row| row[start..].to_vec())
        .collect();
    crate::regression::inference::quadratic(&fit.coefficients[start..], &covariance)
}
