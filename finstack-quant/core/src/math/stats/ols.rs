//! Ordinary least-squares regression on a complete numeric panel.

use super::{frexp_exp, ldexp, mean};
use crate::math::summation::neumaier_sum;
use crate::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use crate::{Error, Result};
use nalgebra::{DMatrix, DVector, linalg::SVD};
use serde::{Deserialize, Serialize};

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

/// Weights divided by their maximum. The same normalization and centring
/// apply to the design, outcome, coefficient map and leverage.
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
            return Ok(
                neumaier_sum(values.iter().zip(w).map(|(x, weight)| x * weight))? / self.sum,
            );
        }
        Ok(mean(values)?.unwrap_or_default())
    }
}

/// In scaled units the column mean is the sum of these two offsets. Keep
/// them separate so a large level cannot round away the mean displacement.
struct ColumnScaling {
    exponent: i32,
    scaled_origin: f64,
    mean_displacement: f64,
}

fn scaled_column(
    values: impl Iterator<Item = f64> + Clone,
    center: bool,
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
    let exponent = if spread > 0.0 { frexp_exp(spread) } else { 0 };
    let mut scaled: Vec<_> = values.map(|x| ldexp(x - origin, -exponent)).collect();
    let mean_displacement = if center { weights.mean(&scaled)? } else { 0.0 };
    scaled.iter_mut().for_each(|x| *x -= mean_displacement);
    Ok((
        scaled,
        ColumnScaling {
            exponent,
            scaled_origin: ldexp(origin, -exponent),
            mean_displacement,
        },
    ))
}

/// Thin factors of the centred (if requested), scaled and whitened slopes.
/// The constant is orthogonal to these columns and handled analytically.
struct Factors {
    u: DMatrix<f64>,
    v_t: DMatrix<f64>,
    singular: DVector<f64>,
    cutoff: f64,
}

impl Factors {
    fn solve(
        design: &DMatrix<f64>,
        response: &DVector<f64>,
        weights: &RowWeights,
    ) -> Result<(Self, DVector<f64>)> {
        let n = design.nrows();
        if design.ncols() == 0 {
            return Ok((
                Self {
                    u: DMatrix::zeros(n, 0),
                    v_t: DMatrix::zeros(0, 0),
                    singular: DVector::zeros(0),
                    cutoff: 0.0,
                },
                DVector::zeros(0),
            ));
        }
        let mut x = design.clone();
        let mut y = response.clone();
        if let Some(w) = &weights.relative {
            for (i, &weight) in w.iter().enumerate() {
                let root = weight.sqrt();
                x.row_mut(i).scale_mut(root);
                y[i] *= root;
            }
        }
        let svd = SVD::try_new(x, true, true, f64::EPSILON, 1000).ok_or_else(|| {
            Error::Internal("Least-squares singular value decomposition did not converge".into())
        })?;
        let cutoff = 8.0 * f64::EPSILON * n as f64 * svd.singular_values[0];
        if svd.singular_values.iter().any(|value| *value <= cutoff) {
            return Err(Error::Validation("OLS design is rank deficient".into()));
        }
        let slopes = svd
            .solve(&y, cutoff)
            .map_err(|error| Error::Internal(format!("Least-squares solve failed: {error}")))?;
        let (Some(u), Some(v_t)) = (svd.u, svd.v_t) else {
            return Err(Error::Internal(
                "Least-squares SVD lost its requested factors".into(),
            ));
        };
        Ok((
            Self {
                u,
                v_t,
                singular: svd.singular_values,
                cutoff,
            },
            slopes,
        ))
    }
}

fn representation_error() -> Error {
    Error::Internal("Least-squares fit cannot be represented consistently in original units".into())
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
    factors: Factors,
    intercept: bool,
    // Scaled sums used by the unweighted OLS summary only.
    response_exponent: i32,
    total_ss: f64,
    rss: f64,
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
        let n = y.len();
        let terms = n_features.saturating_add(usize::from(intercept));
        if terms == 0 || n <= terms || n.checked_mul(n_features) != Some(x_row_major.len()) {
            return Err(Error::Validation("OLS requires a matching response and a rectangular design with positive residual degrees of freedom".into()));
        }
        if x_row_major.iter().chain(y).any(|value| !value.is_finite()) {
            return Err(Error::Validation("OLS inputs must be finite".into()));
        }
        let weights = RowWeights::new(weights, n)?;
        let (target, y_scale) = scaled_column(y.iter().copied(), intercept, &weights)?;
        let target = DVector::from_vec(target);
        let mut design = DMatrix::zeros(n, n_features);
        let mut scales = Vec::with_capacity(n_features);
        for col in 0..n_features {
            let (column, scale) = scaled_column(
                x_row_major.chunks_exact(n_features).map(|row| row[col]),
                intercept,
                &weights,
            )?;
            design.column_mut(col).copy_from_slice(&column);
            scales.push(scale);
        }
        let (factors, slopes) = Factors::solve(&design, &target, &weights)?;
        let total_ss = target.norm_squared();
        let mut coefficients = Vec::with_capacity(terms);
        if intercept {
            let offsets = [y_scale.scaled_origin, y_scale.mean_displacement];
            let contributions = slopes.iter().zip(&scales).flat_map(|(&slope, scale)| {
                [
                    -slope * scale.scaled_origin,
                    -slope * scale.mean_displacement,
                ]
            });
            let constant = neumaier_sum(offsets.into_iter().chain(contributions))?;
            coefficients.push(ldexp(constant, y_scale.exponent));
        }
        coefficients.extend(
            slopes
                .iter()
                .zip(&scales)
                .map(|(&slope, scale)| ldexp(slope, y_scale.exponent - scale.exponent)),
        );
        let errors = &target - &design * &slopes;
        let residuals = errors.iter().map(|&e| ldexp(e, y_scale.exponent)).collect();
        let fit = Self {
            coefficients,
            residuals,
            scales,
            weights,
            factors,
            intercept,
            response_exponent: y_scale.exponent,
            total_ss,
            rss: errors.norm_squared(),
        };
        fit.check_reconstruction(&design, &target, &y_scale)?;
        Ok(fit)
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
        let slopes: Vec<_> = self.coefficients[usize::from(self.intercept)..]
            .iter()
            .zip(&self.scales)
            .map(|(&slope, scale)| ldexp(slope, scale.exponent - y_scale.exponent))
            .collect();
        let mut discrepancy = 0.0_f64;
        let mut scale = 0.0_f64;
        for (i, &y) in target.iter().enumerate() {
            let e = ldexp(self.residuals[i], -y_scale.exponent);
            let mut diff = e - y;
            let mut magnitude = y.abs() + e.abs();
            for (j, &slope) in slopes.iter().enumerate() {
                let term = slope * design[(i, j)];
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
                ldexp(self.coefficients[0], -y_scale.exponent),
                -y_scale.scaled_origin,
                -y_scale.mean_displacement,
            ];
            let contributions = slopes
                .iter()
                .zip(&self.scales)
                .flat_map(|(&slope, x)| [slope * x.scaled_origin, slope * x.mean_displacement]);
            let terms = offsets.into_iter().chain(contributions);
            let bound = terms.clone().fold(scale, |m, term| m.max(term.abs()));
            if !bound.is_finite() || neumaier_sum(terms)?.abs() > tol * bound {
                return Err(representation_error());
            }
        }
        Ok(())
    }

    /// Coefficients in original units, with the intercept first when fitted,
    /// then slopes in predictor order.
    pub fn coefficients(&self) -> &[f64] {
        &self.coefficients
    }

    /// Observed minus fitted values in original response units and row order.
    pub fn residuals(&self) -> &[f64] {
        &self.residuals
    }

    /// Absolute rank cutoff on the scaled, whitened slope singular values.
    /// Zero for an intercept-only fit where no singular values are needed.
    pub fn cutoff(&self) -> f64 {
        self.factors.cutoff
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
        // nalgebra's column-major n × k storage is the desired k × n
        // coefficient-major layout. Build U Σ⁻¹ Vᵀ directly in its slope block.
        let mut map = DMatrix::zeros(n, self.coefficients.len());
        if !self.scales.is_empty() {
            let mut transform = self.factors.v_t.clone();
            for (j, &sigma) in self.factors.singular.iter().enumerate() {
                transform.row_mut(j).unscale_mut(sigma);
            }
            map.columns_mut(base, self.scales.len())
                .gemm(1.0, &self.factors.u, &transform, 0.0);
            if let Some(weights) = &self.weights.relative {
                for (i, w) in weights.iter().enumerate() {
                    map.row_mut(i).scale_mut(w.sqrt());
                }
            }
        }
        if self.intercept {
            // Differentiate the weighted centring of the response before
            // reconstructing the constant in the original feature basis.
            for mut column in map.column_iter_mut().skip(base) {
                let sum = neumaier_sum(column.iter().copied())?;
                for (i, v) in column.iter_mut().enumerate() {
                    *v -= self.weights.share(i) * sum;
                }
            }
            for i in 0..n {
                let terms = self.scales.iter().enumerate().flat_map(|(j, scale)| {
                    let slope = map[(i, base + j)];
                    [
                        -slope * scale.scaled_origin,
                        -slope * scale.mean_displacement,
                    ]
                });
                map[(i, 0)] = neumaier_sum(std::iter::once(self.weights.share(i)).chain(terms))?;
            }
        }
        for (mut column, scale) in map.column_iter_mut().skip(base).zip(&self.scales) {
            for v in column.iter_mut() {
                let restored = ldexp(*v, -scale.exponent);
                if !restored.is_finite() || (restored == 0.0 && *v != 0.0) {
                    return Err(representation_error());
                }
                *v = restored;
            }
        }
        Ok(map.data.into())
    }

    /// Diagonal of the weighted projection in observation order, including
    /// the intercept contribution where applicable. Uses only the thin left
    /// singular vectors and the normalized observation weights.
    pub fn leverage(&self) -> Vec<f64> {
        self.factors
            .u
            .row_iter()
            .enumerate()
            .map(|(i, row)| {
                let constant = if self.intercept {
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
    if fit.total_ss == 0.0 {
        return Err(Error::Validation(
            "OLS response total variation must be positive".into(),
        ));
    }
    let residual_dof = (n_obs - fit.coefficients.len()) as f64;
    let r_squared = 1.0 - fit.rss / fit.total_ss;
    let adj_r_squared = 1.0
        - (fit.rss / fit.total_ss) * ((n_obs - usize::from(add_intercept)) as f64 / residual_dof);
    let residual_std_error = ldexp((fit.rss / residual_dof).sqrt(), fit.response_exponent);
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
    use super::{LeastSquares, ols};

    fn close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (x, y) in actual.iter().zip(expected) {
            assert!((x - y).abs() < 1e-13, "{x} != {y}");
        }
    }

    #[test]
    fn unrepresentable_perfect_fit_is_a_computation_error() {
        for exponent in [600, -600] {
            let x = 2.0_f64.powi(exponent);
            let y = 2.0_f64.powi(-exponent);
            let error = ols(&[x, -x], 2, 1, &[y, -y], false).unwrap_err();
            assert_eq!(error.kind(), crate::ErrorKind::Computation);
        }
    }

    #[test]
    fn scaled_reconstruction_distinguishes_subnormal_slopes_and_roundoff() {
        let x = 2.0_f64.powi(600);
        let y = 2.0_f64.powi(-474);
        let fit = ols(&[x, -x], 2, 1, &[y, -y], false).unwrap();
        assert_eq!(fit.coefficients[0].to_bits(), 1);
        // A nonzero rounded slope is just as misleading when it loses a third
        // of the signal. A genuinely orthogonal outcome is admissible.
        assert!(ols(&[x, -x], 2, 1, &[1.5 * y, -1.5 * y], false).is_err());
        let zero = ols(&[x, -x], 2, 1, &[y, y], false).unwrap();
        assert_eq!(zero.coefficients, [0.0]);
        for residual in zero.residuals {
            assert!((residual / y - 1.0).abs() <= 4.0 * f64::EPSILON);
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
        for scale in [1e-300, 1.0, 1e300] {
            let w = [scale, 2.0 * scale, 2.0 * scale, scale];
            let fit = LeastSquares::fit(&x, 1, &y, true, Some(&w)).unwrap();
            assert!(fit.cutoff() > 0.0);
            close(fit.coefficients(), &[3.0 / 11.0, 20.0 / 11.0]);
            close(fit.residuals(), &[8.0, -1.0, -10.0, 14.0].map(|v| v / 11.0));
            close(&fit.leverage(), &[19.0, 14.0, 14.0, 19.0].map(|v| v / 33.0));
            close(
                &fit.coefficient_weights().unwrap(),
                &[19.0, 20.0, 2.0, -8.0, -9.0, -6.0, 6.0, 9.0].map(|v| v / 33.0),
            );
        }
    }

    #[test]
    fn two_column_sensitivities_recover_each_unit_response_fit() {
        let x = [7.0, -6.0, 8.0, -5.0, 10.0, -7.0, 9.0, -3.0, 8.0, -2.0];
        let weights = [1.0, 4.0, 3.0, 7.0, 2.0];
        for intercept in [true, false] {
            for w in [None, Some(weights.as_slice())] {
                let model = LeastSquares::fit(&x, 2, &[1.0; 5], intercept, w).unwrap();
                let map = model.coefficient_weights().unwrap();
                let leverage = model.leverage();
                for i in 0..5 {
                    let mut unit = [0.0; 5];
                    unit[i] = 1.0;
                    let fit = LeastSquares::fit(&x, 2, &unit, intercept, w).unwrap();
                    let column: Vec<_> = map.chunks_exact(5).map(|row| row[i]).collect();
                    close(&column, fit.coefficients());
                    close(&[leverage[i]], &[1.0 - fit.residuals()[i]]);
                }
            }
        }
    }

    #[test]
    fn rescaled_predictor_matches_six_r_lm_fits() {
        // Base R 4.6.1 lm.fit on this panel, with and without a constant.
        // The first slope below is quoted for scale 1.
        let y: Vec<_> = (1..=37)
            .map(|j| f64::from(2 * j + (13 * j) % 7 - 3 * ((7 * j) % 11) + (j * j) % 17))
            .collect();
        for scale in [1e-4, 1.0, 1e4] {
            let x: Vec<_> = (1..=37)
                .flat_map(|j| {
                    [
                        scale * f64::from(j - 20),
                        f64::from((j * j) % 17 - 8),
                        f64::from((7 * j) % 11 - 5),
                    ]
                })
                .collect();
            for (constant, slopes) in [
                (
                    Some(36.1189506784645),
                    [1.9844430375613182, 0.9635675208378439, -3.0568512508398915],
                ),
                (
                    None,
                    [1.6497419818337697, 0.5953341865750199, -2.5622733251598877],
                ),
            ] {
                let fit = ols(&x, y.len(), 3, &y, constant.is_some()).unwrap();
                let mut actual = fit.coefficients;
                actual[0] *= scale;
                close(&actual, &slopes);
                close(fit.intercept.as_slice(), constant.as_slice());
                for ((row, response), error) in x.chunks_exact(3).zip(&y).zip(fit.residuals) {
                    let predicted = constant.unwrap_or_default()
                        + row[0] / scale * slopes[0]
                        + row[1] * slopes[1]
                        + row[2] * slopes[2];
                    assert!((response - predicted - error).abs() < 2e-12);
                }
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
        let x = [1e16, 1e16 + 2.0, 1e16 + 4.0, 1e16 + 6.0];
        for response_origin in [0.0, -4e15] {
            let y = [0.0, 1.0, 2.0, 3.0].map(|y| response_origin + y);
            let fit = ols(&x, 4, 1, &y, true).unwrap();
            assert!((fit.coefficients[0] - 0.5).abs() <= f64::EPSILON);
            assert!((fit.intercept.unwrap() - (response_origin - 5e15)).abs() <= 3.0);
            assert!((fit.r_squared - 1.0).abs() <= f64::EPSILON);
            assert!(fit.residuals.iter().all(|e| e.abs() < 1e-14));
        }
    }

    #[test]
    fn power_of_two_scaling_handles_full_range_and_through_origin_fits() {
        let x = [-f64::MAX, 0.0, f64::MAX];
        let y = x.map(|x| x * 0.25);
        for center in [false, true] {
            let fit = ols(&x, 3, 1, &y, center).unwrap();
            assert!((fit.coefficients[0] - 0.25).abs() < 1e-15);
            assert_eq!(fit.intercept, center.then_some(0.0));
        }
        let fit = ols(&[2.0, 3.0, 4.0], 3, 1, &[1.0, 2.0, 3.0], false).unwrap();
        assert!((fit.coefficients[0] - 20.0 / 29.0).abs() < 1e-15);
    }
}
