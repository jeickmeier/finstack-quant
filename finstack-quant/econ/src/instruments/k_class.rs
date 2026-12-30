//! Structural estimation with one or more jointly endogenous columns.
//!
//! Use a fixed kappa to compare OLS and 2SLS on one design. LIML and
//! Fuller require a supported generalized root. Distinguish the per-column
//! first-stage tests from joint identification and check covariance
//! assumptions before using the classical diagnostics.

use crate::causal::iv::{Sample, first_stage};
use crate::regression::covariance::{self, Scaling};
use crate::{Covariance, InstrumentTest, LinearSpec, ensure_finite_computation, panel};
use finstack_quant_core::math::{
    elementary,
    linalg::{BoundedSvd, RankCutoff, SvdOptions, whitened_derivative_solve},
    special_functions::chi_squared_survival,
    stats::LeastSquares,
    summation::neumaier_sum,
};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Weight applied to the structural regressors' full-instrument residuals.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum KClassMethod {
    /// Choose kappa directly instead of estimating a generalized root.
    Fixed {
        /// Finite weight, zero for OLS and one for two-stage least squares.
        kappa: f64,
    },
    /// Use the smallest generalized root for the joint outcome and endogenous columns.
    Liml,
    /// Subtract a positive finite-sample correction from the LIML root.
    Fuller {
        /// Positive numerator of the correction, divided by first-stage residual degrees of freedom.
        alpha: f64,
    },
}

/// One structural equation, with controls included in every first stage.
///
/// Include at least one endogenous column and at least as many excluded
/// instruments as endogenous columns. Each matrix has `y.len()` rows.
/// The instrument space also includes every control and any intercept.
/// Retain more observations than columns in that complete instrument space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KClassSpec {
    /// Finite structural outcomes in observation order.
    pub y: Vec<f64>,
    /// Flat observation-major matrix of included exogenous regressors. Empty for no controls.
    pub controls: Vec<f64>,
    /// Flat observation-major matrix of endogenous regressors.
    pub treatments: Vec<f64>,
    /// Flat observation-major matrix of excluded instruments only.
    pub instruments: Vec<f64>,
    /// Distinct control labels in input column order.
    pub control_names: Vec<String>,
    /// Distinct treatment labels in input column order.
    pub treatment_names: Vec<String>,
    /// Distinct instrument labels in input column order.
    pub instrument_names: Vec<String>,
    /// Include an additional constant in the first and structural stages.
    pub intercept: bool,
    /// Fixed, limited-information maximum likelihood or Fuller rule.
    pub method: KClassMethod,
    /// Classical or HC1 for independent observations, CR0 or CR1 with clusters.
    pub covariance: Covariance,
    /// One integer group per row, required for cluster covariance only.
    pub clusters: Option<Vec<i32>>,
}

/// Relevance of excluded instruments for one endogenous variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IvRelevance {
    /// Treatment column whose first-stage relevance is being tested.
    pub treatment: String,
    /// Fraction of variation after controls explained by excluded instruments.
    pub partial_r_squared: f64,
    /// Joint test of excluded instruments with the requested sampling covariance.
    pub test: InstrumentTest,
}

/// Auxiliary 2SLS overidentification test under independent homoskedastic errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarganTest {
    /// Sample size times explained fraction of structural residual variation.
    pub statistic: f64,
    /// Overidentifying degrees of freedom, the excluded instrument count less the endogenous column count.
    pub df: usize,
    /// Asymptotic chi-square upper-tail probability for valid instruments.
    pub p_value: f64,
}

/// Structural fit and identification diagnostics on a common sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KClassFit {
    /// Intercept if requested, then included controls, then endogenous regressors.
    pub names: Vec<String>,
    /// Structural outcome change per regressor unit in label order.
    pub coefficients: Vec<f64>,
    /// Observed outcome less the structural prediction, in input order.
    pub residuals: Vec<f64>,
    /// Covariance of the coefficients, conditional on kappa, in label order.
    pub covariance: Vec<Vec<f64>>,
    /// Sampling assumption for coefficient covariance and first-stage relevance tests.
    pub covariance_method: Covariance,
    /// Fitted k-class weight after any Fuller adjustment.
    pub kappa: f64,
    /// Structural residual degrees of freedom after all fitted regressors and any intercept.
    pub residual_df: usize,
    /// Rank of the full instrument space including controls and any intercept.
    pub instrument_rank: usize,
    /// Joint rank of projected treatments after partialling out included controls.
    pub first_stage_rank: usize,
    /// Individual relevance diagnostics in treatment order.
    pub first_stage: Vec<IvRelevance>,
    /// Cragg–Donald minimum-eigenvalue Wald F under independent homoskedastic
    /// errors. Compare with design-specific weak-instrument critical values.
    /// Absent for a singular first-stage error block or nonclassical covariance.
    pub cragg_donald: Option<f64>,
    /// Classical auxiliary 2SLS test. Absent for exact identification,
    /// zero structural residual variation or nonclassical covariance.
    pub sargan: Option<SarganTest>,
}

pub(super) const RANK: RankCutoff = RankCutoff::RowsEps {
    factor: 8.,
    floor: 1.,
};

pub(super) fn svd(data: DMatrix<f64>) -> Result<BoundedSvd> {
    BoundedSvd::compute(data, SvdOptions::thin())
        .map_err(|e| crate::map_core_numeric("IV decomposition", e))
}

pub(super) fn partial(controls: &[f64], p: usize, intercept: bool, y: &[f64]) -> Result<Vec<f64>> {
    if p == 0 && !intercept {
        return Ok(y.to_vec());
    }
    Ok(LeastSquares::fit(controls, p, y, intercept, None)?
        .residuals()
        .to_vec())
}

// Each pair of columns gets the same scale, preserving generalized roots.
// A contains residuals after controls, B after the full instrument space.
struct Blocks {
    a: DMatrix<f64>,
    b: DMatrix<f64>,
}
impl Blocks {
    fn new(n: usize, m: usize) -> Self {
        Self {
            a: DMatrix::zeros(n, m),
            b: DMatrix::zeros(n, m),
        }
    }
    fn insert(&mut self, j: usize, a: &[f64], b: &[f64]) {
        let scale = crate::max_abs(a).max(crate::max_abs(b));
        if scale > 0. {
            for i in 0..a.len() {
                self.a[(i, j)] = a[i] / scale;
                self.b[(i, j)] = b[i] / scale;
            }
        }
    }
}

// Minimize ||A x||² / ||B x||² by whitening B with its thin SVD.
// Avoid forming either Gram matrix or a sample-sized projector.
fn smallest_root(a: DMatrix<f64>, b: DMatrix<f64>) -> Result<Option<f64>> {
    let width = b.ncols();
    let decomp = svd(b)?;
    if decomp.rank(RANK) < width {
        return Ok(None);
    }
    let vt = decomp
        .v_t()
        .ok_or_else(|| Error::Computation("Missing IV right singular vectors".into()))?;
    let mut white = a * vt.transpose();
    for (j, sigma) in decomp.singular_values().iter().enumerate() {
        white.column_mut(j).unscale_mut(*sigma);
    }
    let singular = svd(white)?;
    let min = singular
        .singular_values()
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    ensure_finite_computation(min * min, "IV generalized root overflowed").map(Some)
}

impl KClassSpec {
    fn sample(&self) -> Result<Sample> {
        let n = self.y.len();
        let p = self.control_names.len();
        let q = self.instrument_names.len();
        let m = self.treatment_names.len();
        let z = p
            .saturating_add(q)
            .saturating_add(usize::from(self.intercept));
        if m == 0
            || q < m
            || z >= n
            || n.checked_mul(p) != Some(self.controls.len())
            || n.checked_mul(m) != Some(self.treatments.len())
            || n.checked_mul(q) != Some(self.instruments.len())
        {
            return Err(Error::Validation(
                "K-class requires aligned rows, at least one instrument per endogenous variable \
                 and positive first-stage residual degrees of freedom"
                    .into(),
            ));
        }
        crate::check_workspace(n.saturating_mul(z.saturating_add(1)).saturating_mul(32))?;
        crate::check_work(
            n.saturating_mul(z).saturating_mul(z).saturating_mul(m + 2),
            "K-class",
        )?;
        crate::check_finite(
            self.y
                .iter()
                .chain(&self.controls)
                .chain(&self.treatments)
                .chain(&self.instruments),
        )?;
        match self.method {
            KClassMethod::Fixed { kappa } if !kappa.is_finite() => {
                return Err(Error::Validation("Kappa must be finite".into()));
            }
            KClassMethod::Fuller { alpha } if !alpha.is_finite() || alpha <= 0. => {
                return Err(Error::Validation(
                    "Fuller alpha must be finite and positive".into(),
                ));
            }
            _ => {}
        }
        match (self.covariance, &self.clusters) {
            (Covariance::Classical | Covariance::Hc1, None) => {}
            (Covariance::Cr0 | Covariance::Cr1, Some(groups))
                if groups.len() == n && groups.iter().any(|g| *g != groups[0]) => {}
            _ => {
                return Err(Error::Validation(
                    "K-class requires classical or HC1 covariance, or CR0/CR1 and at least two clusters".into(),
                ));
            }
        }
        let mut names = self.control_names.clone();
        names.extend_from_slice(&self.instrument_names);
        names.extend_from_slice(&self.treatment_names);
        crate::check_names(&names, self.intercept)?;
        names.truncate(p + q);
        let reduced = LinearSpec {
            names,
            intercept: self.intercept,
            covariance: self.covariance,
            level: 0.95,
            clusters: self.clusters.clone(),
            other_clusters: None,
            periods: None,
            weights: None,
        };
        let mut design = Vec::with_capacity(n * (p + q));
        for i in 0..n {
            design.extend_from_slice(&self.controls[i * p..(i + 1) * p]);
            design.extend_from_slice(&self.instruments[i * q..(i + 1) * q]);
        }
        Ok(Sample {
            y: self.y.clone(),
            d: Vec::new(),
            design,
            reduced,
            rows: (0..n).collect(),
            panel: None,
        })
    }
}

struct Structural {
    x: Vec<f64>,
    projected: Vec<f64>,
    width: usize,
    intercept: bool,
}

struct Solution {
    beta: Vec<f64>,
    errors: Vec<f64>,
    influence: Vec<f64>,
}
impl Structural {
    fn solve(&self, y: &[f64], kappa: f64) -> Result<Solution> {
        let n = y.len();
        let (beta, influence) = match kappa {
            0.0 | 1.0 => {
                let design = if kappa == 0.0 {
                    &self.x
                } else {
                    &self.projected
                };
                let fit = LeastSquares::fit(design, self.width, y, self.intercept, None)?;
                (fit.coefficients().to_vec(), fit.coefficient_weights()?)
            }
            _ => {
                // The moments W' (y-Xb)=0 are unchanged by replacing W
                // with an orthonormal basis for its column space.
                let base = usize::from(self.intercept);
                let width = self.width + base;
                let mut x = DMatrix::from_element(n, width, 1.);
                let mut w = x.clone();
                for i in 0..n {
                    for j in 0..self.width {
                        let ix = i * self.width + j;
                        x[(i, base + j)] = self.x[ix];
                        w[(i, base + j)] =
                            kappa.mul_add(self.projected[ix] - self.x[ix], self.x[ix]);
                    }
                }
                // With a constant, a shift of units must not drive the
                // instrument or structural design to numerical rank loss.
                let mut origins = vec![0.; width];
                let mut scale = Vec::with_capacity(width);
                for (j, column_origin) in origins.iter_mut().enumerate() {
                    if self.intercept && j > 0 {
                        let (origin, _) = crate::scale::origin_span(x.column(j).as_slice())?;
                        *column_origin = origin;
                        x.column_mut(j).add_scalar_mut(-origin);
                        w.column_mut(j).add_scalar_mut(-origin);
                    }
                    let s = x.column(j).amax();
                    if s <= 0. {
                        return Err(Error::Validation("Zero structural column".into()));
                    }
                    scale.push(s);
                    x.column_mut(j).unscale_mut(s);
                    w.column_mut(j).unscale_mut(s);
                }
                let ws = svd(w)?;
                ws.check_full_column_rank(RANK)?;
                let map = ws
                    .u()
                    .ok_or_else(|| Error::Computation("Missing IV left singular vectors".into()))?
                    .transpose();
                let mut weights = whitened_derivative_solve(&map * x, &map, 8., n, 1.)?;
                for (j, s) in scale.into_iter().enumerate() {
                    weights.row_mut(j).unscale_mut(s);
                }
                let y_origin = if self.intercept {
                    crate::scale::origin_span(y)?.0
                } else {
                    0.
                };
                let mut beta = weights
                    .row_iter()
                    .map(|row| neumaier_sum(row.iter().zip(y).map(|(w, v)| w * (v - y_origin))))
                    .collect::<Result<Vec<_>>>()?;
                if self.intercept {
                    beta[0] = neumaier_sum(
                        [beta[0], y_origin]
                            .into_iter()
                            .chain(origins.iter().zip(&beta).skip(1).map(|(x, b)| -x * b)),
                    )?;
                    for i in 0..n {
                        weights[(0, i)] = neumaier_sum(
                            std::iter::once(weights[(0, i)])
                                .chain((1..width).map(|j| -origins[j] * weights[(j, i)])),
                        )?;
                    }
                }
                (beta, weights.transpose().as_slice().to_vec())
            }
        };
        let slopes = &beta[usize::from(self.intercept)..];
        let constant = if self.intercept { beta[0] } else { 0. };
        let errors = self
            .x
            .chunks_exact(self.width)
            .zip(y)
            .map(|(row, v)| {
                neumaier_sum(
                    [*v, -constant]
                        .into_iter()
                        .chain(row.iter().zip(slopes).map(|(x, b)| -x * b)),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Solution {
            beta,
            errors,
            influence,
        })
    }
}

fn overidentification(sample: &Sample, errors: &[f64], df: usize) -> Result<Option<SarganTest>> {
    let scale = crate::max_abs(errors);
    if scale <= crate::regression::linear::residual_tolerance(&sample.y, sample.reduced.intercept) {
        return Ok(None);
    }
    let fit = LeastSquares::fit(
        &sample.design,
        sample.reduced.names.len(),
        errors,
        sample.reduced.intercept,
        None,
    )?;
    let ss = neumaier_sum(errors.iter().map(|e| elementary::powi(e / scale, 2)))?;
    let projected = neumaier_sum(
        errors
            .iter()
            .zip(fit.residuals())
            .map(|(e, r)| elementary::powi((e - r) / scale, 2)),
    )?;
    let statistic = sample.rows.len() as f64 * projected / ss;
    Ok(Some(SarganTest {
        statistic,
        df,
        p_value: chi_squared_survival(statistic, df)?,
    }))
}

/// Fit a k-class structural equation and test first-stage relevance.
///
/// The same controls and constant enter every instrument regression. Fixed
/// zero and one give OLS and 2SLS. LIML and Fuller require a nonsingular
/// reduced-form residual block. Cragg–Donald and Sargan are supplied only
/// under independent classical errors.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::KClassSpec`] with one finite outcome per observation
///   and separate matrices for included controls, endogenous treatments and excluded
///   instruments. Flatten each by observation in its own label order. Omit the
///   automatic intercept and use an empty control matrix when appropriate. Choose
///   fixed kappa, LIML or Fuller. Supply a cluster identifier for every row only with
///   CR0 or CR1 covariance.
///
/// # Returns
///
/// The fitted kappa, structural coefficients and covariance conditional on
/// kappa, residuals and per-treatment relevance tests. Joint Cragg–Donald
/// and Sargan diagnostics may be absent even when estimation succeeds.
/// For inference on a single effect see [`crate::anderson_rubin_set()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{k_class, Covariance, KClassMethod, KClassSpec};
///
/// let fit = k_class(&KClassSpec {
///     y: vec![-4., -2., 0., 2., 4., 6., 8., 10.],
///     controls: vec![], control_names: vec![],
///     treatments: vec![-3., -3., -1., -1., 1., 1., 3., 3.],
///     treatment_names: vec!["dose".into()],
///     instruments: vec![-1., -1., -1., -1., 1., 1., 1., 1.],
///     instrument_names: vec!["offer".into()],
///     intercept: true, method: KClassMethod::Fixed { kappa: 1. },
///     covariance: Covariance::Classical, clusters: None,
/// })?;
/// assert!(fit.sargan.is_none()); // Exactly identified.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid shapes or labels, underidentification, rank-deficient
/// designs, invalid covariance settings and numerically unresolved solves.
///
/// # References
///
/// Fuller (1977), [Some Properties of a Modification of the Limited
/// Information Estimator](https://doi.org/10.2307/1912683) motivates the
/// finite-sample adjustment. See also the [k-class and LIML formulas](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html)
/// for the unadjusted estimator.
pub fn k_class(spec: &KClassSpec) -> Result<KClassFit> {
    let sample = spec.sample()?;
    let p = spec.control_names.len();
    let q = spec.instrument_names.len();
    let m = spec.treatment_names.len();
    let n = spec.y.len();
    let instrument_rank = p + q + usize::from(spec.intercept);
    let residual_df = n - instrument_rank + q - m;
    let mut x: Vec<_> = panel::columns_of(&spec.controls, p).collect();
    let mut projected = x.clone();
    let mut blocks = Blocks::new(n, m + 1);
    let mut stages = Vec::with_capacity(m);
    for (j, d) in panel::columns_of(&spec.treatments, m).enumerate() {
        let (fit, partial_r_squared) = first_stage(&sample.design, p + q, p, &d, spec.intercept)?;
        let test = sample.test(&fit, &d, q, None, 0.)?;
        stages.push(IvRelevance {
            treatment: spec.treatment_names[j].clone(),
            partial_r_squared,
            test,
        });
        blocks.insert(
            j,
            &partial(&spec.controls, p, spec.intercept, &d)?,
            fit.residuals(),
        );
        projected.push(d.iter().zip(fit.residuals()).map(|(d, e)| d - e).collect());
        x.push(d);
    }
    let errors = blocks.b.columns(0, m).into_owned();
    let fitted = blocks.a.columns(0, m) - &errors;
    let first_stage_rank = svd(fitted.clone())?.rank(RANK);
    if first_stage_rank < m {
        return Err(Error::Validation(
            "Joint instrument projection is underidentified".into(),
        ));
    }
    let classical = spec.covariance == Covariance::Classical;
    let cragg_donald = if classical {
        smallest_root(fitted, errors)?
            .map(|v| {
                ensure_finite_computation(
                    v * ((n - instrument_rank) as f64 / q as f64),
                    "Cragg–Donald statistic overflowed",
                )
            })
            .transpose()?
    } else {
        None
    };
    let kappa = match spec.method {
        KClassMethod::Fixed { kappa } => kappa,
        method => {
            let y = LeastSquares::fit(&sample.design, p + q, &spec.y, spec.intercept, None)?;
            blocks.insert(
                m,
                &partial(&spec.controls, p, spec.intercept, &spec.y)?,
                y.residuals(),
            );
            let root = smallest_root(blocks.a, blocks.b)?.ok_or_else(|| {
                Error::Validation("LIML requires a nonsingular reduced-form residual block".into())
            })?;
            if let KClassMethod::Fuller { alpha } = method {
                root - alpha / (n - instrument_rank) as f64
            } else {
                root
            }
        }
    };
    let structural = Structural {
        x: panel::row_major(&x),
        projected: panel::row_major(&projected),
        width: p + m,
        intercept: spec.intercept,
    };
    let solution = structural.solve(&sample.y, kappa)?;
    let sargan = if classical && q > m {
        let auxiliary;
        let errors = match kappa {
            1.0 => &solution.errors,
            _ => {
                auxiliary = structural.solve(&sample.y, 1.)?;
                &auxiliary.errors
            }
        };
        overidentification(&sample, errors, q - m)?
    } else {
        None
    };
    let scaling = if classical {
        let norm = solution
            .errors
            .iter()
            .fold(0_f64, |total, e| elementary::hypot(total, *e));
        Scaling::Classical {
            sigma: norm / (residual_df as f64).sqrt(),
            root_weights: vec![1.; n],
        }
    } else {
        Scaling::RowMultipliers(solution.errors.iter().map(|e| (*e, 0.)).collect())
    };
    let covariance =
        covariance::estimate(solution.influence, &scaling, &sample.reduced, residual_df)?.matrix;
    let mut names = crate::with_intercept_name(&spec.control_names, spec.intercept);
    names.extend_from_slice(&spec.treatment_names);
    Ok(KClassFit {
        names,
        coefficients: solution.beta,
        residuals: solution.errors,
        covariance,
        covariance_method: spec.covariance,
        kappa,
        residual_df,
        instrument_rank,
        first_stage_rank,
        first_stage: stages,
        cragg_donald,
        sargan,
    })
}
