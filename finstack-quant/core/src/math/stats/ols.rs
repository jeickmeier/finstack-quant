//! Ordinary least-squares regression and reusable SVD design projections.

use super::{exact, frexp_exp, ldexp, mean};
use crate::math::linalg::{BoundedSvd, RankCutoff, SvdOptions};
use crate::math::scaled::{ScaledFloat, ScaledSum};
use crate::math::summation::{ScaledSumOfSquares, neumaier_sum};
use crate::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use crate::{Error, Result};
use nalgebra::{DMatrix, DVector};
use num_rational::BigRational;
use num_traits::{One, Zero};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Fit of a full-rank linear regression with one residual per input row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OlsResult {
    /// Fitted slope per input feature, in column order.
    pub coefficients: Vec<f64>,
    /// Fitted constant term when the regression includes one.
    pub intercept: Option<f64>,
    /// Coefficient of determination, centered when a constant is fitted.
    pub r_squared: f64,
    /// Coefficient of determination adjusted for residual degrees of freedom.
    pub adj_r_squared: f64,
    /// Residual standard error in response units.
    pub residual_std_error: f64,
    /// Observed minus fitted response in input row order.
    pub residuals: Vec<f64>,
    /// Number of observations used in the fit.
    pub n_obs: usize,
    /// Number of slope coefficients, excluding the intercept.
    pub n_features: usize,
}

impl OlsResult {
    /// Export one residual in the original response units per input observation.
    ///
    /// The observation index is zero based and the row order matches the input
    /// of the fit. Coefficients stay on the result in feature order.
    ///
    /// # Errors
    ///
    /// Rejects an observation count outside the signed 64-bit table range or
    /// invalid residual table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let count = i64::try_from(self.residuals.len())
            .map_err(|_| Error::Validation("OLS observation count exceeds i64".into()))?;
        TableEnvelope::new(
            vec![
                TableColumn::new("observation", TableColumnData::Int64((0..count).collect()))
                    .with_role(TableColumnRole::Index),
                TableColumn::new("residual", TableColumnData::Float64(self.residuals.clone()))
                    .with_role(TableColumnRole::Measure),
            ],
            Default::default(),
        )
    }
}

/// Rank-admission and scaling policy for [`PreparedDesign`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignRankPolicy {
    /// Centered `ldexp`-scaled slopes only with orthogonal intercept and `8 * EPSILON * n * sigma_max` cutoff.
    CoreOls,
    /// Centered max-deviation column scaling with an explicit intercept column in the SVD and `EPSILON * max(n, p) * sigma_max` cutoff.
    ExplicitInterceptMaxDim,
}

/// Configuration for building a [`PreparedDesign`] from a predictor matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesignOptions {
    /// Estimate a constant term.
    pub intercept: bool,
    /// Scaling and singular-value rank cutoff rule.
    pub rank_policy: DesignRankPolicy,
    /// Allow exact saturated fits (`n_obs == n_terms`) in addition to overdetermined designs.
    pub allow_saturated: bool,
}

impl DesignOptions {
    /// Core OLS design options with `CoreOls` scaling/cutoff and optional intercept.
    ///
    /// # Arguments
    ///
    /// * `intercept` - Whether to include a fitted constant term.
    #[must_use]
    pub const fn core_ols(intercept: bool) -> Self {
        Self {
            intercept,
            rank_policy: DesignRankPolicy::CoreOls,
            allow_saturated: false,
        }
    }
}

impl Default for DesignOptions {
    fn default() -> Self {
        Self::core_ols(true)
    }
}

/// Residual projection on a [`PreparedDesign`] without materializing raw slopes.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedResiduals {
    /// Observed minus fitted response in original input units for
    /// [`PreparedDesign::project_residuals`], or divided by the returned
    /// power of two for [`PreparedDesign::project_scaled_residuals`].
    pub residuals: Vec<f64>,
    /// Euclidean norm of the whitened/centered scaled response.
    pub scaled_target_norm: f64,
    /// Euclidean norm of the projected whitened/centered fitted response.
    pub scaled_fitted_norm: f64,
    /// Euclidean norm of the whitened/centered scaled residuals.
    pub scaled_residual_norm: f64,
}

/// Weights divided by their maximum. The same normalization and centring
/// apply to the design, outcome, coefficient map and leverage.
#[derive(Clone, Debug)]
struct RowWeights {
    relative: Option<Vec<f64>>,
    sum: f64,
}

impl RowWeights {
    fn new(weights: Option<&[f64]>, n: usize) -> Result<Self> {
        let Some(weights) = weights else {
            return Ok(Self {
                relative: None,
                sum: n as f64,
            });
        };
        if weights.len() != n || weights.iter().any(|w| !w.is_finite() || *w <= 0.0) {
            return Err(Error::Validation(
                "Least squares requires one finite positive weight per observation".into(),
            ));
        }
        let max = weights.iter().copied().fold(0.0, f64::max);
        let relative: Vec<_> = weights.iter().map(|w| w / max).collect();
        if relative.contains(&0.0) {
            return Err(Error::Internal(
                "Relative least-squares weights cannot be represented".into(),
            ));
        }
        let sum = neumaier_sum(relative.iter().copied())?;
        Ok(Self {
            relative: Some(relative),
            sum,
        })
    }

    fn share(&self, row: usize) -> f64 {
        self.relative.as_ref().map_or(1.0, |w| w[row]) / self.sum
    }

    fn mean(&self, values: &[f64]) -> Result<f64> {
        if let Some(w) = &self.relative {
            // Preserving a small response can leave no exponent headroom
            // for the weighted sum. Divide the exact totals before rounding
            // if even one product could make the reduction unsafe.
            let limit = f64::MAX / values.len() as f64;
            let pairs = values.iter().copied().zip(w.iter().copied());
            if pairs.clone().any(|(x, weight)| {
                x.abs() >= limit || (x != 0.0 && (x * weight).abs() <= f64::MIN_POSITIVE)
            }) {
                return exact::WeightedTotals::new(pairs.collect())?.mean(None);
            }
            return Ok(neumaier_sum(pairs.map(|(x, weight)| x * weight))? / self.sum);
        }
        Ok(mean(values)?.unwrap_or_default())
    }

    fn whiten_slice(&self, values: &[f64]) -> Result<Vec<f64>> {
        let mut whitened = values.to_vec();
        if let Some(weights) = &self.relative {
            for (v, &w) in whitened.iter_mut().zip(weights) {
                let value = *v * w.sqrt();
                if value == 0.0 && *v != 0.0 {
                    return Err(representation_error());
                }
                *v = value;
            }
        }
        Ok(whitened)
    }

    fn unwhiten_slice(&self, values: &[f64]) -> Vec<f64> {
        match &self.relative {
            Some(w) => values
                .iter()
                .zip(w)
                .map(|(&v, &wt)| v / wt.sqrt())
                .collect(),
            None => values.to_vec(),
        }
    }
}

/// In scaled units the column mean is the sum of these two offsets. Keep
/// them separate so a large level cannot round away the mean displacement.
#[derive(Clone, Copy, Debug)]
struct ColumnScaling {
    exponent: i32,
    scaled_origin: f64,
    mean_displacement: f64,
    divisor: f64,
}

fn scaled_column(
    values: impl Iterator<Item = f64> + Clone,
    center: bool,
    max_dev_normalize: bool,
    weights: &RowWeights,
) -> Result<(Vec<f64>, ColumnScaling)> {
    let (low, high) = values
        .clone()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    // Shifting by the endpoint nearest zero preserves small differences at
    // large levels without overflowing differences on a mixed-sign column.
    let origin = if center {
        0.0_f64.clamp(low, high)
    } else {
        0.0
    };
    let spread = (high - origin).max(origin - low);
    let mut exponent = if spread > 0.0 { frexp_exp(spread) } else { 0 };
    // Preserve small displacements through the subsequent row weighting.
    // The smallest normal has frexp exponent -1021. The largest entry
    // must still fit (frexp exponent at most 1024). A max-deviation
    // normalized predictor, unlike a response, has no free final scale.
    if !max_dev_normalize {
        let lower_bound = exponent - 1024;
        for (row, x) in values.clone().enumerate() {
            let delta = x - origin;
            if delta != 0.0 {
                let shift = weights
                    .relative
                    .as_ref()
                    .map_or(0, |w| frexp_exp(w[row].sqrt()) - 1);
                exponent = exponent.min(frexp_exp(delta.abs()) + shift + 1021);
            }
        }
        exponent = exponent.max(lower_bound);
    }
    let mut scaled = Vec::with_capacity(values.size_hint().0);
    for x in values {
        let value = ldexp(x - origin, -exponent);
        if value == 0.0 && !crate::math::interp::exact_f64_eq(x, origin) {
            return Err(Error::Computation(
                "OLS column scaling underflowed a nonzero observation".into(),
            ));
        }
        scaled.push(value);
    }
    let mean_displacement = if center { weights.mean(&scaled)? } else { 0.0 };
    scaled.iter_mut().for_each(|x| *x -= mean_displacement);
    let divisor = if max_dev_normalize {
        scaled.iter().fold(0.0_f64, |m, v| m.max(v.abs()))
    } else {
        1.0
    };
    if max_dev_normalize && divisor <= 0.0 {
        return Err(Error::Validation("OLS design is rank deficient".into()));
    }
    if max_dev_normalize {
        scaled.iter_mut().for_each(|x| *x /= divisor);
    }
    Ok((
        scaled,
        ColumnScaling {
            exponent,
            scaled_origin: ldexp(origin, -exponent),
            mean_displacement,
            divisor,
        },
    ))
}

/// Thin factors of the scaled and whitened design matrix.
#[derive(Clone, Debug)]
struct Factors {
    u: DMatrix<f64>,
    v_t: DMatrix<f64>,
    singular: DVector<f64>,
    cutoff: f64,
}

impl Factors {
    fn decompose(design: &DMatrix<f64>, weights: &RowWeights, policy: RankCutoff) -> Result<Self> {
        let n = design.nrows();
        let cols = design.ncols();
        if cols == 0 {
            return Ok(Self {
                u: DMatrix::zeros(n, 0),
                v_t: DMatrix::zeros(0, 0),
                singular: DVector::zeros(0),
                cutoff: 0.0,
            });
        }
        let mut x = design.clone();
        if let Some(w) = &weights.relative {
            for (i, &weight) in w.iter().enumerate() {
                let root = weight.sqrt();
                x.row_mut(i).scale_mut(root);
            }
        }
        let svd = BoundedSvd::compute(x, SvdOptions::thin())?;
        let cutoff = svd.check_full_column_rank(policy)?;
        let u = svd.u().cloned().ok_or_else(|| {
            Error::Internal("Least-squares SVD lost left singular vectors".into())
        })?;
        let v_t = svd.v_t().cloned().ok_or_else(|| {
            Error::Internal("Least-squares SVD lost right singular vectors".into())
        })?;
        let singular = DVector::from_vec(svd.singular_values().to_vec());
        Ok(Self {
            u,
            v_t,
            singular,
            cutoff,
        })
    }

    // Uᵀy can exceed the response range even when both the fitted values
    // and slopes are representable. Carry each exponent until the final
    // multiplication by U or V, reusing one scratch buffer per reduction.
    fn project_scaled_coords(&self, y_w: &[f64]) -> Result<Vec<ScaledFloat>> {
        let mut sum = ScaledSum::default();
        let mut coords = Vec::with_capacity(self.singular.len());
        for col in self.u.column_iter() {
            let terms = col
                .iter()
                .zip(y_w)
                .map(|(&u, &y)| ScaledFloat::new(u).mul_scaled(ScaledFloat::new(y)));
            coords.push(sum.sum(terms)?);
        }
        Ok(coords)
    }

    fn fitted_from_coords(&self, u_t_y: &[ScaledFloat]) -> Result<Vec<f64>> {
        let mut sum = ScaledSum::default();
        let mut fitted = Vec::with_capacity(self.u.nrows());
        for row in self.u.row_iter() {
            let terms = row
                .iter()
                .zip(u_t_y)
                .map(|(&u, &c)| c.mul_scaled(ScaledFloat::new(u)));
            fitted.push(sum.sum(terms)?.to_f64()?);
        }
        Ok(fitted)
    }

    fn project(&self, mut errors: Vec<f64>) -> Result<(Vec<f64>, Vec<f64>)> {
        let mut fitted = vec![0.0; errors.len()];
        // Reorthogonalize in the same whitened basis. In exact arithmetic
        // (I - U Uᵀ)² = I - U Uᵀ. One pass can leave errors of order
        // epsilon * ||y|| in the fitted directions. Standardizing a small
        // residual would amplify them into material factor exposures.
        for _ in 0..2 {
            let coords = self.project_scaled_coords(&errors)?;
            let projection = self.fitted_from_coords(&coords)?;
            for ((error, fitted), correction) in errors.iter_mut().zip(&mut fitted).zip(projection)
            {
                *error -= correction;
                *fitted += correction;
            }
        }
        Ok((fitted, errors))
    }

    fn solve_from_coords(&self, u_t_y: &[ScaledFloat]) -> Result<Vec<f64>> {
        let inv_sigma_y: Vec<_> = u_t_y
            .iter()
            .zip(self.singular.iter())
            .map(|(&c, &s)| c.div_scaled(ScaledFloat::new(s)))
            .collect();
        let mut sum = ScaledSum::default();
        let mut solution = Vec::with_capacity(self.v_t.ncols());
        for col in self.v_t.column_iter() {
            let terms = col
                .iter()
                .zip(&inv_sigma_y)
                .map(|(&v, &c)| c.mul_scaled(ScaledFloat::new(v)));
            solution.push(coefficient_value(sum.sum(terms)?)?);
        }
        Ok(solution)
    }
}

fn coordinate_norm(coords: &[ScaledFloat]) -> Result<ScaledFloat> {
    let exponent = coords
        .iter()
        .filter(|x| !x.is_zero())
        .map(|x| x.exponent())
        .max()
        .unwrap_or(0);
    let aligned = coords.iter().map(|x| x.at_exponent(exponent));
    let norm = ScaledSumOfSquares::try_from_iter(aligned)?.norm()?;
    Ok(ScaledFloat::normalize(norm, exponent))
}

fn fit_norm(values: &[f64]) -> Result<ScaledFloat> {
    ScaledSumOfSquares::try_from_iter(values.iter().copied())?.scaled_norm()
}

fn coefficient_value(value: ScaledFloat) -> Result<f64> {
    value.checked_value().map_err(|_| representation_error())
}

fn representation_error() -> Error {
    Error::Internal("Least-squares fit cannot be represented consistently in original units".into())
}

/// Prepared, full-rank scaled design matrix factorized once by bounded thin SVD.
///
/// Supports rank checking without a dummy response, residual-only projections
/// (even when raw slopes would overflow), and multi-response least-squares solves.
#[derive(Clone, Debug)]
pub struct PreparedDesign {
    n_obs: usize,
    n_features: usize,
    options: DesignOptions,
    weights: RowWeights,
    scales: Vec<ColumnScaling>,
    design: DMatrix<f64>,
    // The SVD coordinates round non-dyadic normalized entries. A certificate
    // of exact fit must be checked against the original binary64 predictors.
    predictors: Arc<[f64]>,
    factors: Arc<Factors>,
}

impl PreparedDesign {
    /// Prepare, scale, factorize, and verify full column rank for a predictor matrix.
    ///
    /// # Arguments
    ///
    /// * `x_row_major` - Finite predictors with observations in rows and features in columns, flattened row-major.
    /// * `n_obs` - Number of observations (rows).
    /// * `n_features` - Number of predictor columns (`0` permits an intercept-only design when `options.intercept` is true).
    /// * `weights` - Optional finite positive analytic observation weights in row order.
    /// * `options` - Intercept, rank cutoff policy, and saturated-fit admission settings.
    ///
    /// # Errors
    ///
    /// - Returns [`Error::Validation`] if dimensions are invalid or underdetermined,
    ///   inputs are nonfinite, weights are nonpositive, or the scaled design is rank deficient.
    /// - Returns [`Error::Computation`] if scaling loses a nonzero predictor.
    /// - Returns [`Error::Internal`] if the bounded SVD fails to converge or drops factors.
    pub fn new(
        x_row_major: &[f64],
        n_obs: usize,
        n_features: usize,
        weights: Option<&[f64]>,
        options: DesignOptions,
    ) -> Result<Self> {
        let terms = n_features.saturating_add(usize::from(options.intercept));
        let enough_rows = if options.allow_saturated {
            n_obs >= terms
        } else {
            n_obs > terms
        };
        if terms == 0 || !enough_rows || n_obs.checked_mul(n_features) != Some(x_row_major.len()) {
            return Err(Error::Validation(
                "OLS requires a matching response and a rectangular design with sufficient degrees of freedom"
                    .into(),
            ));
        }
        if x_row_major.iter().any(|value| !value.is_finite()) {
            return Err(Error::Validation("OLS inputs must be finite".into()));
        }
        let weights = RowWeights::new(weights, n_obs)?;
        let (max_dev_norm, rank_policy, explicit_intercept) = match options.rank_policy {
            DesignRankPolicy::CoreOls => (
                false,
                RankCutoff::RowsEps {
                    factor: 8.0,
                    floor: 0.0,
                },
                false,
            ),
            DesignRankPolicy::ExplicitInterceptMaxDim => (
                true,
                RankCutoff::MaxDimEps { factor: 1.0 },
                options.intercept,
            ),
        };
        let design_cols = n_features + usize::from(explicit_intercept);
        let mut design = DMatrix::zeros(n_obs, design_cols);
        let col_offset = usize::from(explicit_intercept);
        if explicit_intercept {
            design.column_mut(0).fill(1.0);
        }
        let mut scales = Vec::with_capacity(n_features);
        for col in 0..n_features {
            let (column, scale) = scaled_column(
                x_row_major.chunks_exact(n_features).map(|row| row[col]),
                options.intercept,
                max_dev_norm,
                &weights,
            )?;
            design.column_mut(col + col_offset).copy_from_slice(&column);
            scales.push(scale);
        }
        let factors = Factors::decompose(&design, &weights, rank_policy)?;
        Ok(Self {
            n_obs,
            n_features,
            options,
            weights,
            scales,
            design,
            predictors: x_row_major.into(),
            factors: Arc::new(factors),
        })
    }

    /// Total number of model terms (`n_features + usize::from(intercept)`).
    const fn n_terms(&self) -> usize {
        self.n_features + if self.options.intercept { 1 } else { 0 }
    }

    /// Project a finite response vector onto the orthogonal complement without reconstructing slopes.
    ///
    /// Preserves small differences at large levels and succeeds on extreme predictor
    /// scales (`±1e-310`) where raw regression slopes would overflow binary64.
    ///
    /// # Arguments
    ///
    /// * `y` - Finite responses, one per observation in the design.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `y` has wrong length or nonfinite entries,
    /// and [`Error::Internal`] if a residual overflows or a nonzero residual
    /// underflows to zero when scaled back to response units.
    pub fn project_residuals(&self, y: &[f64]) -> Result<ProjectedResiduals> {
        let (mut projection, exponent) = self.project_scaled_residuals(y)?;
        let mut lost_residual = false;
        for e in &mut projection.residuals {
            let r = ldexp(*e, exponent);
            if !r.is_finite() {
                return Err(representation_error());
            }
            lost_residual |= r == 0.0 && *e != 0.0;
            *e = r;
        }
        if lost_residual && !self.exact_fit(y)? {
            return Err(representation_error());
        }
        Ok(projection)
    }

    // Only after SVD rank admission and residual underflow, certify whether
    // the original y is exactly in the column span of X. Row reduction of
    // [X | y] over binary rationals tests consistency without reconstructing
    // slopes (which may be unrepresentable) or changing the fitted model.
    // Keep one normalized trailing row per predictor pivot, never n rows.
    #[cold]
    fn exact_fit(&self, y: &[f64]) -> Result<bool> {
        let mut basis: Vec<Option<Vec<BigRational>>> = vec![None; self.n_terms()];
        let mut row = Vec::with_capacity(self.n_terms() + 1);
        'observations: for (i, &value) in y.iter().enumerate() {
            row.clear();
            if self.options.intercept {
                row.push(BigRational::one());
            }
            let start = i * self.n_features;
            for &x in &self.predictors[start..start + self.n_features] {
                row.push(exact::rational(x)?);
            }
            row.push(exact::rational(value)?);
            for (j, pivot) in basis.iter_mut().enumerate() {
                if row[j].is_zero() {
                    continue;
                }
                let factor = &row[j];
                let Some(tail) = pivot else {
                    *pivot = Some(row[j + 1..].iter().map(|v| v / factor).collect());
                    continue 'observations;
                };
                let factor = factor.clone();
                for (entry, reference) in row[j + 1..].iter_mut().zip(tail.iter()) {
                    *entry -= &factor * reference;
                }
            }
            if !row[self.n_terms()].is_zero() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Project in common scaled response units, preserving ratios when the
    /// residuals in original units would overflow or underflow.
    ///
    /// Returns the projection and the binary exponent of its response scale.
    /// Multiplying each residual by two to that exponent restores input units.
    /// All norms use a common power-of-two scale based on the whitened
    /// target norm. It may differ from the scale of the individual residuals.
    ///
    /// # Arguments
    ///
    /// * `y` - Finite responses, one per observation in design order.
    ///
    /// # Errors
    ///
    /// Rejects wrong lengths and nonfinite responses. Reports an internal
    /// error if the scaled projection cannot be represented.
    pub fn project_scaled_residuals(&self, y: &[f64]) -> Result<(ProjectedResiduals, i32)> {
        if y.len() != self.n_obs || y.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "OLS projection requires one finite response per observation".into(),
            ));
        }
        let (y_scaled, y_scale) = scaled_column(
            y.iter().copied(),
            self.options.intercept,
            false,
            &self.weights,
        )?;
        let y_w = self.weights.whiten_slice(&y_scaled)?;
        // Use a common scale for the norm comparison, independently of
        // the response scale needed to keep individual tiny rows intact.
        let target_norm = fit_norm(&y_w)?;
        let norm_exponent = target_norm.exponent().max(0);
        let scaled_target_norm = target_norm.at_exponent(norm_exponent);

        let (fitted_norm, error_norm, residuals) = if self.n_obs == self.n_terms() {
            (scaled_target_norm, 0.0, vec![0.0; self.n_obs])
        } else if self.factors.singular.is_empty() {
            (0.0, scaled_target_norm, y_scaled)
        } else {
            let (fitted, errors) = self.factors.project(y_w)?;
            (
                fit_norm(&fitted)?.at_exponent(norm_exponent),
                fit_norm(&errors)?.at_exponent(norm_exponent),
                self.weights.unwhiten_slice(&errors),
            )
        };
        let projection = ProjectedResiduals {
            residuals,
            scaled_target_norm,
            scaled_fitted_norm: fitted_norm,
            scaled_residual_norm: error_norm,
        };
        Ok((projection, y_scale.exponent))
    }

    /// Solve the least-squares fit against `y`, reconstructing original-unit coefficients.
    ///
    /// # Arguments
    ///
    /// * `y` - Finite responses, one per observation in the design.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `y` has wrong length or nonfinite entries,
    /// and [`Error::Internal`] if coefficients, residuals or the explained
    /// fraction lose material precision in input units.
    pub fn solve(&self, y: &[f64]) -> Result<LeastSquares> {
        if y.len() != self.n_obs || y.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "OLS solve requires one finite response per observation".into(),
            ));
        }
        let (target_vec, y_scale) = scaled_column(
            y.iter().copied(),
            self.options.intercept,
            false,
            &self.weights,
        )?;
        let y_w = self.weights.whiten_slice(&target_vec)?;
        let coords = self.factors.project_scaled_coords(&y_w)?;
        let svd_slopes = self.factors.solve_from_coords(&coords)?;

        let explicit_intercept = matches!(
            self.options.rank_policy,
            DesignRankPolicy::ExplicitInterceptMaxDim
        ) && self.options.intercept;
        let slope_offset = usize::from(explicit_intercept);
        let design_slopes = if svd_slopes.is_empty() {
            Vec::new()
        } else {
            svd_slopes[slope_offset..].to_vec()
        };
        let intercept_shift = if explicit_intercept && !svd_slopes.is_empty() {
            svd_slopes[0]
        } else {
            0.0
        };

        let terms = self.n_terms();
        let mut coefficients = Vec::with_capacity(terms);
        if self.options.intercept {
            let offsets = [
                y_scale.scaled_origin,
                y_scale.mean_displacement,
                intercept_shift,
            ];
            let contributions =
                design_slopes
                    .iter()
                    .zip(&self.scales)
                    .flat_map(|(&slope, scale)| {
                        let s = slope / scale.divisor;
                        [-s * scale.scaled_origin, -s * scale.mean_displacement]
                    });
            let constant = neumaier_sum(offsets.into_iter().chain(contributions))?;
            coefficients.push(coefficient_value(ScaledFloat::normalize(
                constant,
                y_scale.exponent,
            ))?);
        }
        for (&slope, scale) in design_slopes.iter().zip(&self.scales) {
            let scaled = ScaledFloat::normalize(slope, y_scale.exponent - scale.exponent);
            coefficients.push(coefficient_value(
                scaled.div_scaled(ScaledFloat::new(scale.divisor)),
            )?);
        }

        let target = DVector::from_vec(target_vec);
        let svd_slopes_vec = DVector::from_vec(svd_slopes);
        let errors = if self.design.ncols() == 0 {
            target.clone()
        } else {
            &target - &self.design * &svd_slopes_vec
        };
        let residuals: Vec<f64> = errors.iter().map(|&e| ldexp(e, y_scale.exponent)).collect();

        let total_norm = fit_norm(&y_w)?;
        let errors_w = self.weights.whiten_slice(errors.as_slice())?;
        let residual_norm = fit_norm(&errors_w)?;
        let explained_norm = coordinate_norm(&coords)?;

        let fit = LeastSquares {
            coefficients,
            residuals,
            scales: self.scales.clone(),
            weights: self.weights.clone(),
            factors: Arc::clone(&self.factors),
            intercept: self.options.intercept,
            explicit_intercept,
            response_exponent: y_scale.exponent,
            total_norm,
            explained_norm,
            residual_norm,
        };
        fit.check_reconstruction(&self.design, &target, &y_scale)?;
        if !fit.explained_norm.is_zero() && fit.r_squared() == Some(0.0) {
            return Err(representation_error());
        }
        Ok(fit)
    }

    /// Derivatives of each fitted coefficient with respect to original responses.
    ///
    /// Entry `j * n_obs + i` is the derivative of coefficient `j` with respect to
    /// response `i`, incorporating analytic observation weights when present.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if sensitivities cannot be represented in original predictor units.
    pub fn coefficient_weights(&self) -> Result<Vec<f64>> {
        let n = self.n_obs;
        let explicit_intercept = matches!(
            self.options.rank_policy,
            DesignRankPolicy::ExplicitInterceptMaxDim
        ) && self.options.intercept;
        let orth_intercept = self.options.intercept && !explicit_intercept;
        let terms = self.n_terms();
        let mut map = DMatrix::zeros(n, terms);
        if !self.factors.singular.is_empty() {
            let mut transform = self.factors.v_t.clone();
            for (j, &sigma) in self.factors.singular.iter().enumerate() {
                transform.row_mut(j).unscale_mut(sigma);
            }
            let start_col = usize::from(orth_intercept);
            let cols = terms - start_col;
            map.columns_mut(start_col, cols)
                .gemm(1.0, &self.factors.u, &transform, 0.0);
            if let Some(weights) = &self.weights.relative {
                for (i, w) in weights.iter().enumerate() {
                    map.row_mut(i).scale_mut(w.sqrt());
                }
            }
        }
        let slope_start = usize::from(self.options.intercept);
        if self.options.intercept {
            if orth_intercept {
                for mut column in map.column_iter_mut().skip(slope_start) {
                    let sum = neumaier_sum(column.iter().copied())?;
                    for (i, v) in column.iter_mut().enumerate() {
                        *v -= self.weights.share(i) * sum;
                    }
                }
                for i in 0..n {
                    let terms_iter = self.scales.iter().enumerate().flat_map(|(j, scale)| {
                        let slope = map[(i, slope_start + j)] / scale.divisor;
                        [
                            -slope * scale.scaled_origin,
                            -slope * scale.mean_displacement,
                        ]
                    });
                    map[(i, 0)] =
                        neumaier_sum(std::iter::once(self.weights.share(i)).chain(terms_iter))?;
                }
            } else {
                for i in 0..n {
                    let terms_iter = self.scales.iter().enumerate().flat_map(|(j, scale)| {
                        let slope = map[(i, slope_start + j)] / scale.divisor;
                        [
                            -slope * scale.scaled_origin,
                            -slope * scale.mean_displacement,
                        ]
                    });
                    // The constant column already carries the observation share.
                    let base = map[(i, 0)];
                    map[(i, 0)] = neumaier_sum(std::iter::once(base).chain(terms_iter))?;
                }
            }
        }
        for (mut column, scale) in map.column_iter_mut().skip(slope_start).zip(&self.scales) {
            for v in column.iter_mut() {
                let restored = ldexp(*v / scale.divisor, -scale.exponent);
                if !restored.is_finite() || (restored == 0.0 && *v != 0.0) {
                    return Err(representation_error());
                }
                *v = restored;
            }
        }
        Ok(map.data.into())
    }
}

/// A checked full-rank least-squares fit retaining the thin factors needed
/// for inference. The coefficient map and leverages are evaluated on demand.
/// Neither a normal-equation inverse nor an observation-sized projection
/// matrix is formed.
pub struct LeastSquares {
    coefficients: Vec<f64>,
    residuals: Vec<f64>,
    scales: Vec<ColumnScaling>,
    weights: RowWeights,
    factors: Arc<Factors>,
    intercept: bool,
    explicit_intercept: bool,
    response_exponent: i32,
    total_norm: ScaledFloat,
    explained_norm: ScaledFloat,
    residual_norm: ScaledFloat,
}

impl LeastSquares {
    /// Fit a linear model using a single bounded thin SVD. A constant
    /// response is allowed, including when the fitted constant absorbs it.
    ///
    /// # Arguments
    /// * `x_row_major` - Finite predictors in response order, flattened by
    ///   row, excluding any intercept.
    /// * `n_features` - Number of predictor columns. Zero fits an intercept
    ///   alone and requires an empty predictor slice.
    /// * `y` - Finite responses. The number of rows must exceed the total
    ///   number of coefficients.
    /// * `intercept` - Estimate a constant by centring both sides using
    ///   the same observation weights. False fits through the origin.
    /// * `weights` - Optional analytic weights in row order, all finite and
    ///   positive. Their common scale does not affect the fit.
    ///
    /// # Errors
    /// Rejects invalid dimensions, nonfinite observations, invalid weights
    /// and deficient designs. Reports a computation error if the decomposition
    /// fails or the original-unit solution loses material precision.
    pub fn fit(
        x_row_major: &[f64],
        n_features: usize,
        y: &[f64],
        intercept: bool,
        weights: Option<&[f64]>,
    ) -> Result<Self> {
        let design = PreparedDesign::new(
            x_row_major,
            y.len(),
            n_features,
            weights,
            DesignOptions {
                intercept,
                rank_policy: DesignRankPolicy::CoreOls,
                allow_saturated: false,
            },
        )?;
        design.solve(y)
    }

    // Check what callers will actually receive. A nonzero scaled slope
    // can round to a finite zero when converted into the input units.
    // Check the centred equation separately so a large level cannot mask
    // such loss. The offset equation also accounts for cancellation.
    fn check_reconstruction(
        &self,
        design: &DMatrix<f64>,
        target: &DVector<f64>,
        y_scale: &ColumnScaling,
    ) -> Result<()> {
        let tol = 32.0 * f64::EPSILON * self.coefficients.len() as f64;
        // The original row scale can be essential for a subnormal response
        // yet overflow a sum of magnitudes. Use the largest target as the
        // reference for both sides of this relative-error check.
        let shift = ScaledFloat::new(target.amax()).exponent().max(0);
        let exponent = y_scale.exponent + shift;
        let slope_start = usize::from(self.intercept);
        let slopes: Vec<_> = self.coefficients[slope_start..]
            .iter()
            .zip(&self.scales)
            .map(|(&slope, scale)| {
                ScaledFloat::normalize(slope, scale.exponent)
                    .mul_scaled(ScaledFloat::new(scale.divisor))
                    .at_exponent(exponent)
            })
            .collect();
        let col_offset = usize::from(self.explicit_intercept);
        let mut discrepancy = 0.0_f64;
        let mut scale = 0.0_f64;
        for (i, &y) in target.iter().enumerate() {
            let y = ldexp(y, -shift);
            let e = ldexp(self.residuals[i], -exponent);
            let mut diff = e - y;
            let mut magnitude = y.abs() + e.abs();
            for (j, &slope) in slopes.iter().enumerate() {
                let term = slope * design[(i, j + col_offset)];
                diff += term;
                magnitude += term.abs();
            }
            if !magnitude.is_finite() {
                return Err(representation_error());
            }
            discrepancy = discrepancy.max(diff.abs());
            scale = scale.max(magnitude);
        }
        if discrepancy > tol * scale {
            return Err(representation_error());
        }
        if self.intercept {
            let offsets = [
                ldexp(self.coefficients[0], -exponent),
                ldexp(-y_scale.scaled_origin, -shift),
                ldexp(-y_scale.mean_displacement, -shift),
            ];
            let contributions = slopes.iter().zip(&self.scales).flat_map(|(&slope, x)| {
                let s = slope / x.divisor;
                [s * x.scaled_origin, s * x.mean_displacement]
            });
            let terms = offsets.into_iter().chain(contributions);
            let bound = terms.clone().fold(scale, |m, term| m.max(term.abs()));
            if !bound.is_finite() || neumaier_sum(terms)?.abs() > tol * bound {
                return Err(representation_error());
            }
        }
        Ok(())
    }

    /// Number of observations used in the fit.
    #[must_use]
    pub fn n_obs(&self) -> usize {
        self.residuals.len()
    }

    /// Total number of fitted parameters (including intercept if present).
    #[must_use]
    pub fn n_terms(&self) -> usize {
        self.coefficients.len()
    }

    /// Residual degrees of freedom (`n_obs - n_terms`).
    #[must_use]
    pub fn residual_dof(&self) -> usize {
        self.residuals.len().saturating_sub(self.coefficients.len())
    }

    /// Coefficients in original units, with the intercept first when fitted,
    /// then slopes in predictor order.
    #[must_use]
    pub fn coefficients(&self) -> &[f64] {
        &self.coefficients
    }

    /// Observed minus fitted values in original response units and row order.
    #[must_use]
    pub fn residuals(&self) -> &[f64] {
        &self.residuals
    }

    /// Absolute rank cutoff on the scaled, whitened slope singular values.
    /// Zero for an intercept-only fit where no singular values are needed.
    #[must_use]
    pub fn cutoff(&self) -> f64 {
        self.factors.cutoff
    }

    fn relative_norm(&self, norm: ScaledFloat) -> f64 {
        norm.div_scaled(self.total_norm).at_exponent(0)
    }

    /// Coefficient of determination `R²`, centered when an intercept is fitted.
    ///
    /// Uses explained variation when `residual_norm / total_norm > 1 / √2` to avoid
    /// catastrophic cancellation near `R² = 0`, and returns `None` when total response
    /// variation is zero.
    #[must_use]
    pub fn r_squared(&self) -> Option<f64> {
        if self.total_norm.is_zero() {
            return None;
        }
        let rel_resid = self.relative_norm(self.residual_norm);
        let r2 = if rel_resid > std::f64::consts::FRAC_1_SQRT_2 {
            let rel_expl = self.relative_norm(self.explained_norm);
            rel_expl * rel_expl
        } else {
            (-rel_resid).mul_add(rel_resid, 1.0)
        };
        Some(r2.clamp(0.0, 1.0))
    }

    /// Adjusted coefficient of determination accounting for residual degrees of freedom.
    ///
    /// Returns `None` when total variation is zero or residual degrees of freedom are zero.
    #[must_use]
    pub fn adj_r_squared(&self) -> Option<f64> {
        let r2 = self.r_squared()?;
        let dof = self.residual_dof();
        if dof == 0 {
            return None;
        }
        let total_dof = (self.n_obs() - usize::from(self.intercept)) as f64;
        let rel_resid = self.relative_norm(self.residual_norm);
        let one_minus_r2 = if rel_resid > std::f64::consts::FRAC_1_SQRT_2 {
            1.0 - r2
        } else {
            rel_resid * rel_resid
        };
        Some(1.0 - one_minus_r2 * (total_dof / dof as f64))
    }

    /// Residual standard error `sqrt(RSS / residual_dof)` in response units.
    ///
    /// Returns `Ok(None)` when `residual_dof == 0`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if the standard error overflows binary64 in original units.
    pub fn residual_std_error(&self) -> Result<Option<f64>> {
        let dof = self.residual_dof();
        if dof == 0 {
            return Ok(None);
        }
        let se = self
            .residual_norm
            .div_scaled(ScaledFloat::new((dof as f64).sqrt()))
            .at_exponent(-self.response_exponent);
        if !se.is_finite() {
            return Err(representation_error());
        }
        Ok(Some(se))
    }

    /// Unweighted residual sum of squares `Σ e_i²` in original response units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if nonzero residuals overflow or underflow out of
    /// the positive finite binary64 range when squared and summed.
    pub fn rss(&self) -> Result<f64> {
        let mut acc = crate::math::summation::ScaledSumOfSquares::new();
        for &e in &self.residuals {
            acc.add(e)?;
        }
        acc.sum_of_squares()
    }

    /// Derivatives of each fitted coefficient with respect to the original
    /// responses. Entry `j * n + i` is the derivative of coefficient `j`
    /// with respect to response `i`. Includes the analytic weights.
    ///
    /// # Errors
    /// Reports a computation error if these sensitivities cannot be
    /// represented in original predictor units.
    pub fn coefficient_weights(&self) -> Result<Vec<f64>> {
        let n = self.residuals.len();
        let base = usize::from(self.intercept);
        let mut map = DMatrix::zeros(n, self.coefficients.len());
        if !self.factors.singular.is_empty() {
            let mut transform = self.factors.v_t.clone();
            for (j, &sigma) in self.factors.singular.iter().enumerate() {
                transform.row_mut(j).unscale_mut(sigma);
            }
            let start_col = usize::from(self.intercept && !self.explicit_intercept);
            let cols = self.coefficients.len() - start_col;
            map.columns_mut(start_col, cols)
                .gemm(1.0, &self.factors.u, &transform, 0.0);
            if let Some(weights) = &self.weights.relative {
                for (i, w) in weights.iter().enumerate() {
                    map.row_mut(i).scale_mut(w.sqrt());
                }
            }
        }
        if self.intercept {
            if !self.explicit_intercept {
                for mut column in map.column_iter_mut().skip(base) {
                    let sum = neumaier_sum(column.iter().copied())?;
                    for (i, v) in column.iter_mut().enumerate() {
                        *v -= self.weights.share(i) * sum;
                    }
                }
                for i in 0..n {
                    let terms = self.scales.iter().enumerate().flat_map(|(j, scale)| {
                        let slope = map[(i, base + j)] / scale.divisor;
                        [
                            -slope * scale.scaled_origin,
                            -slope * scale.mean_displacement,
                        ]
                    });
                    map[(i, 0)] =
                        neumaier_sum(std::iter::once(self.weights.share(i)).chain(terms))?;
                }
            } else {
                for i in 0..n {
                    let terms = self.scales.iter().enumerate().flat_map(|(j, scale)| {
                        let slope = map[(i, base + j)] / scale.divisor;
                        [
                            -slope * scale.scaled_origin,
                            -slope * scale.mean_displacement,
                        ]
                    });
                    // The constant column already carries the observation share.
                    let base_val = map[(i, 0)];
                    map[(i, 0)] = neumaier_sum(std::iter::once(base_val).chain(terms))?;
                }
            }
        }
        for (mut column, scale) in map.column_iter_mut().skip(base).zip(&self.scales) {
            for v in column.iter_mut() {
                let restored = ldexp(*v / scale.divisor, -scale.exponent);
                if !restored.is_finite() || (restored == 0.0 && *v != 0.0) {
                    return Err(representation_error());
                }
                *v = restored;
            }
        }
        Ok(map.data.into())
    }

    /// Return sensitivity weights for one coefficient `col` in original predictor units.
    ///
    /// Identical to slicing column `col` from [`Self::coefficient_weights`],
    /// while skipping the `O(n * k)` projection for all other columns when
    /// `col` is a slope (or non-intercept term).
    ///
    /// # Arguments
    ///
    /// * `col` - Zero-based coefficient column index (`0..self.coefficients.len()`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `col >= self.coefficients.len()`, or
    /// [`Error::Internal`] if sensitivities cannot be represented in original
    /// predictor units.
    pub fn coefficient_weight_column(&self, col: usize) -> Result<Vec<f64>> {
        let terms = self.coefficients.len();
        if col >= terms {
            return Err(Error::Validation(format!(
                "coefficient column {col} out of bounds for {terms} terms"
            )));
        }
        let orth_intercept = self.intercept && !self.explicit_intercept;
        if col == 0 && self.intercept {
            let full = self.coefficient_weights()?;
            return Ok(full[..self.residuals.len()].to_vec());
        }
        let n = self.residuals.len();
        let start_col = usize::from(orth_intercept);
        let factor_col = col - start_col;
        let mut column = vec![0.0_f64; n];
        if !self.factors.singular.is_empty() {
            let r = self.factors.singular.len();
            let mut weights_r = vec![0.0_f64; r];
            for (j, &sigma) in self.factors.singular.iter().enumerate() {
                weights_r[j] = self.factors.v_t[(j, factor_col)] / sigma;
            }
            for i in 0..n {
                let mut sum = 0.0_f64;
                for (j, &wj) in weights_r.iter().enumerate() {
                    sum += self.factors.u[(i, j)] * wj;
                }
                column[i] = sum;
            }
            if let Some(weights) = &self.weights.relative {
                for (v, w) in column.iter_mut().zip(weights) {
                    *v *= w.sqrt();
                }
            }
        }
        if orth_intercept {
            let sum = neumaier_sum(column.iter().copied())?;
            for (i, v) in column.iter_mut().enumerate() {
                *v -= self.weights.share(i) * sum;
            }
        }
        let slope_idx = col - usize::from(self.intercept);
        let scale = &self.scales[slope_idx];
        for v in &mut column {
            let restored = ldexp(*v / scale.divisor, -scale.exponent);
            if !restored.is_finite() || (restored == 0.0 && *v != 0.0) {
                return Err(representation_error());
            }
            *v = restored;
        }
        Ok(column)
    }

    /// Diagonal of the weighted projection in observation order, including
    /// the intercept contribution where applicable. Uses only the thin left
    /// singular vectors and the normalized observation weights.
    #[must_use]
    pub fn leverage(&self) -> Vec<f64> {
        let add_orth_constant = self.intercept && !self.explicit_intercept;
        self.factors
            .u
            .row_iter()
            .enumerate()
            .map(|(i, row)| {
                let constant = if add_orth_constant {
                    self.weights.share(i)
                } else {
                    0.0
                };
                row.norm_squared() + constant
            })
            .collect()
    }
}

/// Fit slopes and an optional intercept by singular value decomposition.
///
/// Both features and response are scaled internally. Output slopes,
/// intercept and residuals use the original input units.
///
/// # Arguments
/// * `x_row_major` - Finite predictors with observations in rows and
///   features in columns, flattened in row-major order.
/// * `n_obs` - Number of rows. Must exceed the total number of fitted coefficients.
/// * `n_features` - Positive number of predictor columns.
/// * `y` - One finite response for each row, in matching order.
/// * `add_intercept` - Fit an intercept and use centered total variation
///   for R². Otherwise fit through zero and use uncentered total variation.
///
/// # Errors
/// Rejects invalid dimensions, non-finite input, a rank-deficient design,
/// zero total response variation, or a fit that cannot be represented.
pub fn ols(
    x_row_major: &[f64],
    n_obs: usize,
    n_features: usize,
    y: &[f64],
    add_intercept: bool,
) -> Result<OlsResult> {
    if n_obs != y.len() || n_features == 0 {
        return Err(Error::Validation("OLS requires a matching response and a rectangular design with positive residual degrees of freedom".into()));
    }
    let fit = LeastSquares::fit(x_row_major, n_features, y, add_intercept, None)?;
    let r_squared = fit
        .r_squared()
        .ok_or_else(|| Error::Validation("OLS response total variation must be positive".into()))?;
    let adj_r_squared = fit.adj_r_squared().ok_or_else(representation_error)?;
    let residual_std_error = fit.residual_std_error()?.ok_or_else(representation_error)?;
    if !r_squared.is_finite() || !adj_r_squared.is_finite() || !residual_std_error.is_finite() {
        return Err(representation_error());
    }
    let mut coefficients = fit.coefficients;
    let intercept = add_intercept.then(|| coefficients.remove(0));
    Ok(OlsResult {
        coefficients,
        intercept,
        r_squared,
        adj_r_squared,
        residual_std_error,
        residuals: fit.residuals,
        n_obs,
        n_features,
    })
}

#[cfg(test)]
mod tests {
    use super::{DesignOptions, DesignRankPolicy, LeastSquares, PreparedDesign, ols};
    use crate::math::linalg::{BoundedSvd, RankCutoff, SvdOptions};
    use nalgebra::DMatrix;

    fn close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (x, y) in actual.iter().zip(expected) {
            assert!((x - y).abs() < 1e-13, "{x} != {y}");
        }
    }

    #[test]
    fn unrepresentable_perfect_fit_is_a_computation_error() {
        // Exact powers of two, with exponents 600 and -600.
        for (x, y) in [
            (4.149515568880993e180, 2.409919865102884e-181),
            (2.409919865102884e-181, 4.149515568880993e180),
        ] {
            let error = ols(&[x, -x], 2, 1, &[y, -y], false).unwrap_err();
            assert_eq!(error.kind(), crate::ErrorKind::Computation);
            assert!(error.to_string().contains("cannot be represented"));
        }
    }

    #[test]
    fn scaled_reconstruction_distinguishes_subnormal_slopes_and_roundoff() {
        // 2^600 and 2^-474 give the smallest positive binary64 slope.
        let x = 4.149515568880993e180;
        let y = 2.0501330894674953e-143;
        let fit = ols(&[x, -x], 2, 1, &[y, -y], false).unwrap();
        assert_eq!(fit.coefficients[0].to_bits(), 1);
        // A nonzero rounded slope is just as misleading when it loses a third
        // of the signal. A genuinely orthogonal outcome is admissible.
        assert!(
            ols(
                &[x, -x],
                2,
                1,
                &[3.075199634201243e-143, -3.075199634201243e-143],
                false
            )
            .is_err()
        );
        let zero = ols(&[x, -x], 2, 1, &[y, y], false).unwrap();
        assert_eq!(zero.coefficients, [0.0]);
        for residual in zero.residuals {
            assert!((residual - y).abs() <= 1.8208839675781755e-158);
        }
        let tiny = f64::from_bits(1);
        assert!(LeastSquares::fit(&[], 0, &[0.0, tiny], true, None).is_err());
    }

    #[test]
    fn slope_can_be_finite_even_if_its_sensitivity_overflows() {
        let tiny = f64::from_bits(1);
        let x = [tiny, -tiny];
        let fit = LeastSquares::fit(&x, 1, &x, false, None).unwrap();
        close(fit.coefficients(), &[1.0]);
        assert!(fit.coefficient_weights().is_err());
        assert!(ols(&x, 2, 1, &x, false).is_ok());
    }

    #[test]
    fn constant_response_and_intercept_only_fit_do_not_require_r_squared() {
        let x = [0.0, 1.0, 2.0];
        for y in [[0.0; 3], [5.0; 3]] {
            let fit = LeastSquares::fit(&x, 1, &y, true, None).unwrap();
            close(fit.coefficients(), &[y[0], 0.0]);
            close(fit.residuals(), &[0.0; 3]);
            assert!(fit.r_squared().is_none());
            assert!(ols(&x, 3, 1, &y, true).is_err());
        }
        let fit = LeastSquares::fit(&[], 0, &x, true, Some(&[1.0, 1.0, 2.0])).unwrap();
        close(fit.coefficients(), &[1.25]);
        close(fit.residuals(), &[-1.25, -0.25, 0.75]);
        close(&fit.leverage(), &[0.25, 0.25, 0.5]);
        close(&fit.coefficient_weights().unwrap(), &[0.25, 0.25, 0.5]);
        assert!(LeastSquares::fit(&[], 0, &x, false, None).is_err());
        assert!(ols(&[], 3, 0, &x, true).is_err());
    }

    #[test]
    fn analytic_weights_cover_the_intercept_residuals_and_derivatives() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let y = [1.0, 2.0, 3.0, 7.0];
        // Exact weighted normal equations give numerators [3, 20] over 11
        // for the fit and [19, 14, 14, 19] over 33 for the leverages.
        for w in [
            [1e-300, 2e-300, 2e-300, 1e-300],
            [1., 2., 2., 1.],
            [1e300, 2e300, 2e300, 1e300],
        ] {
            let fit = LeastSquares::fit(&x, 1, &y, true, Some(&w)).unwrap();
            assert!(fit.cutoff() > 0.0);
            close(
                fit.coefficients(),
                &[0.2727272727272727, 1.8181818181818181],
            );
            close(
                fit.residuals(),
                &[
                    0.7272727272727273,
                    -0.09090909090909091,
                    -0.9090909090909091,
                    1.2727272727272727,
                ],
            );
            close(
                &fit.leverage(),
                &[
                    0.5757575757575758,
                    0.42424242424242425,
                    0.42424242424242425,
                    0.5757575757575758,
                ],
            );
            close(
                &fit.coefficient_weights().unwrap(),
                &[
                    0.5757575757575758,
                    0.6060606060606061,
                    0.06060606060606061,
                    -0.24242424242424243,
                    -0.2727272727272727,
                    -0.18181818181818182,
                    0.18181818181818182,
                    0.2727272727272727,
                ],
            );
        }
    }

    #[test]
    fn two_column_sensitivities_recover_each_unit_response_fit() {
        let x = [7.0, -6.0, 8.0, -5.0, 10.0, -7.0, 9.0, -3.0, 8.0, -2.0];
        // NumPy 2.5.1 solve on the weighted normal equations, with one unit
        // response per column. The two diagonal controls are H and I - H.
        #[derive(serde::Deserialize)]
        struct Case {
            intercept: bool,
            weights: Option<[f64; 5]>,
            sensitivity: Vec<f64>,
            leverage: [f64; 5],
            residual: [f64; 5],
        }
        let cases: [Case; 4] =
            serde_json::from_str(include_str!("../../../tests/data/ols_unit_responses.json"))
                .unwrap();
        for case in cases {
            let w = case.weights.as_ref().map(|weights| weights.as_slice());
            let model = LeastSquares::fit(&x, 2, &[1.0; 5], case.intercept, w).unwrap();
            close(&model.coefficient_weights().unwrap(), &case.sensitivity);
            close(&model.leverage(), &case.leverage);
            for i in 0..5 {
                let mut unit = [0.0; 5];
                unit[i] = 1.0;
                let fit = LeastSquares::fit(&x, 2, &unit, case.intercept, w).unwrap();
                let column: Vec<_> = case
                    .sensitivity
                    .as_chunks::<5>()
                    .0
                    .iter()
                    .map(|row| row[i])
                    .collect();
                close(fit.coefficients(), &column);
                close(&[fit.residuals()[i]], &[case.residual[i]]);
            }
        }
    }

    #[test]
    fn rescaled_predictor_matches_six_r_lm_fits() {
        // Base R 4.6.1 lm.fit estimates quoted in each design's original
        // units. The first slope and its 1e-13 tolerance are tabulated for
        // predictor scales 1e-4, 1 and 1e4. NumPy 2.5.1 lstsq on the
        // unscaled panel gives the common residuals for each intercept choice.
        #[derive(serde::Deserialize)]
        struct Case {
            x: Vec<f64>,
            y: Vec<f64>,
            intercept: Option<f64>,
            slopes: [f64; 3],
            first_slope_tolerance: f64,
            residuals: Vec<f64>,
        }
        let cases: [Case; 6] =
            serde_json::from_str(include_str!("../../../tests/data/ols_rescaled.json")).unwrap();
        for case in cases {
            let fit = ols(&case.x, 37, 3, &case.y, case.intercept.is_some()).unwrap();
            assert!((fit.coefficients[0] - case.slopes[0]).abs() < case.first_slope_tolerance);
            close(&fit.coefficients[1..], &case.slopes[1..]);
            close(fit.intercept.as_slice(), case.intercept.as_slice());
            assert_eq!(fit.residuals.len(), 37);
            assert_eq!(case.residuals.len(), 37);
            for (error, expected) in fit.residuals.iter().zip(case.residuals) {
                assert!((error - expected).abs() < 2e-12);
            }
        }
    }

    #[test]
    fn weighted_solve_rejects_invalid_weights_and_rank_deficiency() {
        let x = [1.0, 2.0, 3.0];
        for w in [
            &[1.0, 2.0][..],
            &[0.0; 3],
            &[-1.0; 3],
            &[f64::NAN; 3],
            &[f64::INFINITY; 3],
        ] {
            assert!(LeastSquares::fit(&x, 1, &x, true, Some(w)).is_err());
        }
        assert!(LeastSquares::fit(&[1.0; 3], 1, &x, true, Some(&x)).is_err());
    }

    #[test]
    fn centered_fit_preserves_small_differences_at_large_levels() {
        let x = [
            1e16,
            10_000_000_000_000_002.,
            10_000_000_000_000_004.,
            10_000_000_000_000_006.,
        ];
        for (y, intercept) in [
            ([0., 1., 2., 3.], -5e15),
            (
                [
                    -4e15,
                    -3_999_999_999_999_999.,
                    -3_999_999_999_999_998.,
                    -3_999_999_999_999_997.,
                ],
                -9e15,
            ),
        ] {
            let fit = ols(&x, 4, 1, &y, true).unwrap();
            assert!((fit.coefficients[0] - 0.5).abs() <= f64::EPSILON);
            assert!((fit.intercept.unwrap() - intercept).abs() <= 3.0);
            assert!((fit.r_squared - 1.0).abs() <= f64::EPSILON);
            assert!(fit.residuals.iter().all(|e| e.abs() < 1e-14));
        }
    }

    #[test]
    fn power_of_two_scaling_handles_full_range_and_through_origin_fits() {
        let x = [-f64::MAX, 0.0, f64::MAX];
        let y = [-4.4942328371557893e307, 0., 4.4942328371557893e307];
        for center in [false, true] {
            let fit = ols(&x, 3, 1, &y, center).unwrap();
            assert!((fit.coefficients[0] - 0.25).abs() < 1e-15);
            assert_eq!(fit.intercept, center.then_some(0.0));
        }
        let fit = ols(&[2.0, 3.0, 4.0], 3, 1, &[1.0, 2.0, 3.0], false).unwrap();
        assert!((fit.coefficients[0] - 0.6896551724137931).abs() < 1e-15);
    }

    #[test]
    fn saturated_projection_yields_zero_residuals_while_inference_rejects() {
        let design = PreparedDesign::new(
            &[1.0, 2.0],
            2,
            1,
            None,
            DesignOptions {
                intercept: true,
                rank_policy: DesignRankPolicy::CoreOls,
                allow_saturated: true,
            },
        )
        .unwrap();
        let proj = design.project_residuals(&[2.0, 1.0]).unwrap();
        assert_eq!(proj.residuals, [0.0, 0.0]);
        assert!(LeastSquares::fit(&[1.0, 2.0], 1, &[2.0, 1.0], true, None).is_err());
    }

    #[test]
    fn extreme_scale_projection_survives_when_slopes_overflow() {
        let design = PreparedDesign::new(
            &[-1e-310, 1e-310],
            2,
            1,
            None,
            DesignOptions {
                intercept: false,
                rank_policy: DesignRankPolicy::CoreOls,
                allow_saturated: false,
            },
        )
        .unwrap();
        assert!(design.solve(&[-1.0, 1.0]).is_err());
        let proj2 = design.project_residuals(&[-1.0, 1.0]).unwrap();
        assert!(
            proj2
                .residuals
                .iter()
                .all(|r| r.abs() <= 4.0 * f64::EPSILON)
        );

        let design3 = PreparedDesign::new(
            &[-1e-310, 0.0, 1e-310],
            3,
            1,
            None,
            DesignOptions {
                intercept: false,
                rank_policy: DesignRankPolicy::CoreOls,
                allow_saturated: false,
            },
        )
        .unwrap();
        let proj = design3.project_residuals(&[-1.0, 1.0, 1.0]).unwrap();
        // Slopes overflow to inf in original units, so `solve` fails while projection succeeds.
        assert!(design3.solve(&[-1.0, 1.0, 1.0]).is_err());
        assert!((proj.residuals[1] - 1.0).abs() < 1e-15);
        assert!((proj.residuals[0] - 0.0).abs() < 1e-15);
        assert!((proj.residuals[2] - 0.0).abs() < 1e-15);
    }

    #[test]
    fn near_collinearity_sweep_matches_normalized_singular_spectra() {
        let x_base = [-1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0];
        let d_base = [-1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0];
        for k in 44..=49 {
            let eps_k = 2.0_f64.powi(-k);
            let x_mat: Vec<f64> = x_base
                .iter()
                .zip(&d_base)
                .flat_map(|(&x, &d)| [x, x + eps_k * d])
                .collect();

            let core_res = PreparedDesign::new(
                &x_mat,
                8,
                2,
                None,
                DesignOptions {
                    intercept: true,
                    rank_policy: DesignRankPolicy::CoreOls,
                    allow_saturated: false,
                },
            );
            let feat_res = PreparedDesign::new(
                &x_mat,
                8,
                2,
                None,
                DesignOptions {
                    intercept: true,
                    rank_policy: DesignRankPolicy::ExplicitInterceptMaxDim,
                    allow_saturated: true,
                },
            );

            // Column-L2 normalized design (Analytics style).
            let mut l2 = DMatrix::zeros(8, 2);
            for c in 0..2 {
                let col: Vec<f64> = x_mat.as_chunks::<2>().0.iter().map(|r| r[c]).collect();
                let nrm = col.iter().map(|v| v * v).sum::<f64>().sqrt();
                for (r, &v) in col.iter().enumerate() {
                    l2[(r, c)] = v / nrm;
                }
            }
            let l2_svd = BoundedSvd::compute(l2, SvdOptions::thin_analytics()).unwrap();
            let l2_ok = l2_svd
                .check_full_column_rank(RankCutoff::MaxDimEps { factor: 1.0 })
                .is_ok();

            if k <= 44 {
                assert!(core_res.is_ok(), "CoreOls should admit k={k}");
            }
            if k >= 46 {
                assert!(core_res.is_err(), "CoreOls rejects k={k}");
            }
            if k <= 47 {
                assert!(feat_res.is_ok(), "Features should admit k={k}");
                assert!(l2_ok, "L2 SVD should admit k={k}");
            } else if k == 49 {
                assert!(feat_res.is_err(), "Features rejects k={k}");
                assert!(!l2_ok, "L2 SVD rejects k={k}");
            }
        }
    }

    #[test]
    fn small_r_squared_and_extreme_response_descriptive_summary_survive() {
        let fit =
            LeastSquares::fit(&[-1.0, 0.0, 1.0], 1, &[1.0, -2.0, 1.0 + 1e-9], true, None).unwrap();
        let r2 = fit.r_squared().unwrap();
        assert!((r2 - 8.33333471e-20).abs() < 1e-25, "r2={r2}");

        let large = ols(&[-1.0, 0.0, 1.0], 3, 1, &[0.0, 3e160, 0.0], true).unwrap();
        assert!((large.r_squared - 0.0).abs() < 1e-15);
        assert!((large.adj_r_squared + 1.0).abs() < 1e-15);
        assert!(large.residual_std_error.is_finite());
        assert!(large.residual_std_error > 1e160);
    }

    #[test]
    fn prepared_design_reuses_factorization_across_rescaled_responses() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let design = PreparedDesign::new(&x, 4, 1, None, DesignOptions::default()).unwrap();
        let f1 = design.solve(&[1.0, 3.0, 5.0, 7.0]).unwrap();
        let f2 = design.solve(&[1e20, 3e20, 5e20, 7e20]).unwrap();
        close(f1.coefficients(), &[1.0, 2.0]);
        close(
            &f2.coefficients()
                .iter()
                .map(|v| v * 1e-20)
                .collect::<Vec<_>>(),
            &[1.0, 2.0],
        );
    }

    #[test]
    fn fits_match_exact_rational_solve() {
        // Three predictors and an intercept, solved in exact rational arithmetic outside
        // this test. The designs are well conditioned, yet nalgebra 0.35's own SVD factors
        // put these slopes off by up to 2.3e-7 and 1.2e-8.
        struct Case {
            x: [f64; 24],
            y: [f64; 8],
            weights: Option<[f64; 8]>,
            coefficients: [f64; 4],
            residuals: [f64; 8],
            leverage: [f64; 8],
            first_slope_weights: [f64; 8],
        }
        let cases = [
            Case {
                x: [
                    3.0, -1.0, 2.0, -4.0, 2.0, 3.0, 0.0, 2.0, -5.0, -7.0, -3.0, -9.0, -4.0, -5.0,
                    3.0, -7.0, -5.0, 9.0, -4.0, -6.0, -9.0, -9.0, -1.0, -4.0,
                ],
                y: [2.0, 2.0, -2.0, -9.0, -3.0, -7.0, -1.0, 8.0],
                weights: None,
                coefficients: [
                    0.060124107153882306,
                    -0.08809038451989332,
                    0.7893423066989962,
                    -0.011893405201528968,
                ],
                residuals: [
                    3.0172761635078515,
                    0.04450995697313902,
                    -3.6982757465595193,
                    -7.415770525509908,
                    0.5699061038661121,
                    -3.6230046184843943,
                    3.2165275481467606,
                    7.888831118059958,
                ],
                leverage: [
                    0.6073354269201495,
                    0.48092953993547943,
                    0.4771420622049079,
                    0.3947416956476847,
                    0.31536348199936576,
                    0.6510695499769193,
                    0.6008320050275509,
                    0.4725862382879424,
                ],
                first_slope_weights: [
                    0.06734963521618653,
                    -0.021457206835010102,
                    0.02535713187889214,
                    -0.023593574424226407,
                    0.011045058531716579,
                    -0.024065695503710103,
                    0.022193894373614607,
                    -0.05682924323746324,
                ],
            },
            Case {
                x: [
                    7.0, 0.0, -1.0, -2.0, 7.0, -5.0, 6.0, 6.0, 2.0, 8.0, 4.0, 7.0, 2.0, 6.0, 8.0,
                    -2.0, -5.0, 3.0, 4.0, 1.0, 7.0, -1.0, -8.0, 1.0,
                ],
                y: [5.0, 8.0, -6.0, 6.0, -7.0, 0.0, 0.0, 0.0],
                weights: Some([2.0, 4.0, 1.0, 2.0, 3.0, 3.0, 3.0, 2.0]),
                coefficients: [
                    2.8178009590659316,
                    0.45808929107867624,
                    -0.024137912584104255,
                    -0.91981998079234,
                ],
                residuals: [
                    -1.9442459774090053,
                    1.6682431072184511,
                    -9.581869268448683,
                    6.052776228187454,
                    -3.2305922193799392,
                    0.7371480025479192,
                    1.812719654749847,
                    -1.6329949878677497,
                ],
                leverage: [
                    0.6276927393820365,
                    0.9401659316695234,
                    0.1478001765392534,
                    0.3739840594016465,
                    0.619338765471301,
                    0.5236334118209478,
                    0.28888878484925457,
                    0.4784961308660368,
                ],
                first_slope_weights: [
                    0.06765943801002179,
                    -0.03870682553107246,
                    0.01746565075736595,
                    0.03891827751318269,
                    -0.04296156353460664,
                    -0.043381380608577325,
                    0.006599385492757975,
                    -0.0055929820990719935,
                ],
            },
        ];
        for case in &cases {
            let weights = case.weights.as_ref().map(|w| &w[..]);
            for rank_policy in [
                DesignRankPolicy::CoreOls,
                DesignRankPolicy::ExplicitInterceptMaxDim,
            ] {
                let options = DesignOptions {
                    intercept: true,
                    rank_policy,
                    allow_saturated: false,
                };
                let design = PreparedDesign::new(&case.x, 8, 3, weights, options).unwrap();
                let fit = design.solve(&case.y).unwrap();
                close(fit.coefficients(), &case.coefficients);
                close(fit.residuals(), &case.residuals);
                close(&fit.leverage(), &case.leverage);
                let slope_weights = fit.coefficient_weight_column(1).unwrap();
                close(&slope_weights, &case.first_slope_weights);
                close(
                    &design.coefficient_weights().unwrap()[8..16],
                    &case.first_slope_weights,
                );
                let projection = design.project_residuals(&case.y).unwrap();
                close(&projection.residuals, &case.residuals);
            }
        }
    }

    #[test]
    fn coefficient_weights_match_exact_fractions() {
        // Derivatives of the fitted coefficients for x = (0, 1, 2), from the
        // weighted normal equations in exact fractions.
        let x = [0.0, 1.0, 2.0];
        let w = [1.0, 1.0, 2.0];
        let line = [5.0 / 6.0, 1.0 / 3.0, -1.0 / 6.0, -1.0 / 2.0, 0.0, 1.0 / 2.0];
        let weighted_line = [
            9.0 / 11.0,
            4.0 / 11.0,
            -2.0 / 11.0,
            -5.0 / 11.0,
            -1.0 / 11.0,
            6.0 / 11.0,
        ];
        let origin = [0.0, 1.0 / 5.0, 2.0 / 5.0];
        let weighted_origin = [0.0, 1.0 / 9.0, 4.0 / 9.0];
        let core = DesignRankPolicy::CoreOls;
        let explicit = DesignRankPolicy::ExplicitInterceptMaxDim;
        for (intercept, rank_policy, weights, expected) in [
            (false, core, None, &origin[..]),
            (true, core, None, &line),
            (true, explicit, None, &line),
            (false, core, Some(&w[..]), &weighted_origin),
            (true, core, Some(&w[..]), &weighted_line),
            (true, explicit, Some(&w[..]), &weighted_line),
        ] {
            let options = DesignOptions {
                intercept,
                rank_policy,
                allow_saturated: false,
            };
            let design = PreparedDesign::new(&x, 3, 1, weights, options).unwrap();
            close(&design.coefficient_weights().unwrap(), expected);
            // The weights do not depend on the response.
            let fit = design.solve(&[0.0, 1.0, 4.0]).unwrap();
            close(&fit.coefficient_weights().unwrap(), expected);
        }
    }

    #[test]
    fn coefficient_weight_column_matches_full_matrix() {
        let x = [1.0, 0.5, 2.0, -1.0, 3.0, 1.5, 4.0, 0.0, 5.0, 2.5];
        let y = [1.2, 2.9, 3.1, 4.8, 7.0];
        let w = [1.0, 2.0, 0.5, 1.5, 3.0];
        let n = 5;
        let k = 2;

        for (intercept, weights) in [
            (false, None),
            (true, None),
            (false, Some(&w[..])),
            (true, Some(&w[..])),
        ] {
            let fit = LeastSquares::fit(&x, k, &y, intercept, weights).unwrap();
            let full = fit.coefficient_weights().unwrap();
            let terms = fit.coefficients().len();
            for col in 0..terms {
                let got = fit.coefficient_weight_column(col).unwrap();
                let expected = &full[col * n..(col + 1) * n];
                assert_eq!(got.len(), n);
                for (a, b) in got.iter().zip(expected) {
                    assert!((a - b).abs() < 1e-13, "fit col {col}: {a} != {b}");
                }
            }
            assert!(matches!(
                fit.coefficient_weight_column(terms),
                Err(crate::Error::Validation(_))
            ));
        }
    }
}
