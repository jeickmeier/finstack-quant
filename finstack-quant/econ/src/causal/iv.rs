//! One endogenous regressor, excluded-instrument diagnostics and Anderson–Rubin tests.
//!
//! The instrument space contains all included controls. Only the projected
//! treatment enters the second solve. Its covariance uses structural errors.
//! See [IV estimation and covariance](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).

use crate::regression::linear::{self, negligible_residual, residual_tolerance};
use crate::{Covariance, LinearFit, LinearSpec, PanelIndex, PanelSummary, panel};
use finstack_quant_core::math::{
    linalg::{CholeskyError, cholesky_pivoted, solve_lower_triangular},
    special_functions::{chi_squared_survival, f_survival},
    stats::LeastSquares,
    summation::neumaier_sum,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Common design for a single endogenous treatment and one or more instruments.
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
pub struct ArTest {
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
    pub first_stage: ArTest,
}

/// Fit cross-sectional two-stage least squares for a single endogenous treatment.
///
/// # Arguments
///
/// * `controls` - Finite exogenous predictors, observation-major with one column per
///   control label. Supply an empty slice when no controls are included.
/// * `y` - Finite outcomes in observation order.
/// * `treatment` - One finite endogenous regressor per outcome in original units.
/// * `instruments` - Finite excluded instruments in observation-major order with one
///   column per instrument label. Do not repeat controls.
/// * `spec` - Labels, intercept, interval coverage and classical or HC1 covariance.
///   Leave the panel index absent.
///
/// # Errors
///
/// Rejects invalid or mismatched samples, rank loss in either stage and
/// unrepresentable numerical results. A weak but identified first stage
/// remains estimable. Use [`anderson_rubin`] for inference under weak identification.
pub fn iv(
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    spec: &IvSpec,
) -> Result<IvFit> {
    if spec.panel.is_some() {
        return Err(Error::Validation(
            "iv requires a cross section. Use panel_iv for fixed effects".into(),
        ));
    }
    Sample::prepare(controls, y, treatment, instruments, spec)?.estimate(spec)
}

/// Fit fixed-effects two-stage least squares with entity-clustered errors.
///
/// # Arguments
///
/// * `controls` - Finite exogenous controls in observation-major order, or empty
///   for no controls. The width must match the control labels.
/// * `y` - One finite outcome per original unit-period row.
/// * `treatment` - One finite endogenous regressor per original row.
/// * `instruments` - Finite excluded instruments in observation-major order with
///   the same rows as the outcome and one column per instrument label.
/// * `spec` - Panel keys, effects, labels, interval coverage and CR0 or CR1 covariance.
///   Disable the intercept because absorption includes the constant.
///
/// # Errors
///
/// Rejects invalid panels, rank-deficient within designs and unavailable
/// residual degrees of freedom. Propagates absorption and numerical failures.
pub fn panel_iv(
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    spec: &IvSpec,
) -> Result<IvFit> {
    if spec.panel.is_none() {
        return Err(Error::Validation("panel_iv requires a panel index".into()));
    }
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
/// * `controls` - Finite included predictors, observation-major in control-label
///   order. Use an empty slice for no controls.
/// * `y` - One finite outcome per original row in input order.
/// * `treatment` - Finite endogenous treatment values aligned with `y`.
/// * `instruments` - Excluded finite instruments in observation-major order,
///   with one column per instrument label.
/// * `spec` - Design, covariance and level as for [`iv`] or [`panel_iv`].
///   A panel index requests identical fixed-effect absorption on all columns.
/// * `null` - Finite candidate slope in outcome units per treatment unit.
///
/// # Errors
///
/// Rejects invalid inputs, rank-deficient reduced forms and numerical
/// failures. A singular restriction covariance produces an unavailable test.
pub fn anderson_rubin(
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    spec: &IvSpec,
    null: f64,
) -> Result<ArTest> {
    if !null.is_finite() {
        return Err(Error::Validation(
            "Anderson–Rubin null must be finite".into(),
        ));
    }
    let sample = Sample::prepare(controls, y, treatment, instruments, spec)?;
    let adjusted: Vec<_> = sample
        .y
        .iter()
        .zip(&sample.d)
        .map(|(&y, &d)| (-null).mul_add(d, y))
        .collect();
    if adjusted.iter().any(|v| !v.is_finite()) {
        return Err(Error::Internal(
            "Anderson–Rubin adjusted outcome overflowed".into(),
        ));
    }
    let solution = sample.reduced_form(&adjusted)?;
    sample.test(&solution, &adjusted, spec.instruments.len(), Some(null))
}

struct Sample {
    y: Vec<f64>,
    d: Vec<f64>,
    // Controls followed by excluded instruments, in retained observation order.
    design: Vec<f64>,
    reduced: LinearSpec,
    rows: Vec<usize>,
    panel: Option<PanelSummary>,
}

impl Sample {
    fn prepare(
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

    fn partial_r2(&self, first: &LeastSquares, p: usize) -> Result<f64> {
        let intercept = self.reduced.intercept;
        let width = self.reduced.names.len();
        let restricted = if p == 0 && !intercept {
            None
        } else {
            let controls: Vec<_> = self
                .design
                .chunks_exact(width)
                .flat_map(|row| row[..p].iter().copied())
                .collect();
            Some(LeastSquares::fit(&controls, p, &self.d, intercept, None)?)
        };
        let (u, slopes) = match &restricted {
            Some(fit) => (
                fit.residuals(),
                &fit.coefficients()[usize::from(intercept)..],
            ),
            None => (self.d.as_slice(), &[][..]),
        };
        let scale = u.iter().map(|v| v.abs()).fold(0.0, f64::max);
        let mut error = residual_tolerance(&self.d, intercept);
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
            column.extend(self.design.chunks_exact(width).map(|row| row[j]));
            if let Some(slope) = slopes.get(j) {
                error += slope.abs() * residual_tolerance(&column, intercept);
                continue;
            }
            if resolved_moment(&mut column, u, scale, error, intercept)? {
                // Differencing the residuals preserves weak projections that
                // subtraction of nearly equal sums of squares would erase.
                return partial_r2(u, first.residuals(), scale);
            }
        }
        Err(Error::Validation(
            "IV projected treatment loses rank after controls".into(),
        ))
    }

    fn estimate(mut self, spec: &IvSpec) -> Result<IvFit> {
        let first = self.reduced_form(&self.d)?;
        let p = spec.controls.len();
        let width = self.reduced.names.len();
        let partial_r_squared = self.partial_r2(&first, p)?;
        let first_stage = self.test(&first, &self.d, spec.instruments.len(), None)?;

        let mut projected = Vec::with_capacity((p + 1) * self.rows.len());
        for (i, row) in self.design.chunks_exact(width).enumerate() {
            projected.extend_from_slice(&row[..p]);
            projected.push(self.d[i] - first.residuals()[i]);
        }
        if projected.iter().any(|x| !x.is_finite()) {
            return Err(Error::Internal("IV projected treatment overflowed".into()));
        }
        let second = LeastSquares::fit(&projected, p + 1, &self.y, spec.intercept, None)?;
        let beta = second.coefficients()[p + usize::from(spec.intercept)];
        // y - Xb - dθ = (y - Xb - d_hat θ) - (d - d_hat)θ.
        let structural: Vec<_> = second
            .residuals()
            .iter()
            .zip(first.residuals())
            .map(|(&e, &v)| (-beta).mul_add(v, e))
            .collect();
        if structural.iter().any(|e| !e.is_finite()) {
            return Err(Error::Internal("IV structural residual overflowed".into()));
        }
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

    fn test(
        &self,
        solution: &LeastSquares,
        outcome: &[f64],
        q: usize,
        null: Option<f64>,
    ) -> Result<ArTest> {
        let classical = matches!(self.reduced.covariance, Covariance::Classical);
        let n = self.rows.len();
        let residual_df = n - self.absorbed() - solution.coefficients().len();
        let mut test = ArTest {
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
        if negligible_residual(solution.residuals(), outcome, self.reduced.intercept) {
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
    let denominator = neumaier_sum(restricted.iter().map(|x| (x / scale).powi(2)))?;
    let numerator = neumaier_sum(
        restricted
            .iter()
            .zip(full)
            .map(|(r, f)| (r / scale - f / scale).powi(2)),
    )
    .map_err(|_| Error::Internal("IV partial R² cannot be represented".into()))?;
    let ratio = numerator / denominator;
    let tol = 8.0 * f64::EPSILON * restricted.len() as f64;
    if ratio <= tol * tol {
        return Err(Error::Validation(
            "IV projected treatment loses rank after controls".into(),
        ));
    }
    if !ratio.is_finite() || ratio > 1.0 + tol {
        return Err(Error::Internal(
            "IV nested first-stage projections are inconsistent".into(),
        ));
    }
    Ok(ratio.min(1.0))
}

// Standardize the restriction covariance before judging rank, so the
// treatment and instrument units do not determine whether a test exists.
fn joint_wald(fit: &LinearFit, q: usize) -> Result<Option<f64>> {
    let start = fit.coefficients.len() - q;
    let se = &fit.std_errors[start..];
    if fit.statistics[start..].iter().any(Option::is_none) {
        return Ok(None);
    }
    let mut correlation = Vec::with_capacity(q * q);
    for (i, row) in fit.covariance[start..].iter().enumerate() {
        for (j, &value) in row[start..].iter().enumerate() {
            correlation.push(value / se[i] / se[j]);
        }
    }
    let factor = match cholesky_pivoted(&correlation, q) {
        Ok(factor) => factor,
        Err(CholeskyError::NotPositiveDefinite { .. } | CholeskyError::Singular { .. }) => {
            return Ok(None);
        }
        Err(err) => {
            return Err(Error::Internal(format!(
                "IV covariance factorization failed: {err}"
            )));
        }
    };
    if factor.rank < q
        || factor
            .pivots
            .iter()
            .any(|&p| p <= 8.0 * f64::EPSILON * q as f64)
    {
        return Ok(None);
    }
    let ordered: Vec<_> = factor
        .order
        .iter()
        .map(|&i| fit.coefficients[start + i] / se[i])
        .collect();
    let mut standardized = vec![0.0; q];
    solve_lower_triangular(&factor.factor, &ordered, &mut standardized)
        .map_err(|err| Error::Internal(format!("IV joint test failed: {err}")))?;
    let wald = neumaier_sum(standardized.iter().map(|x| x * x))
        .map_err(|_| Error::Internal("IV joint statistic overflowed".into()))?;
    Ok(Some(wald))
}
