//! Ordinary least-squares regression on a complete numeric panel.

use super::{frexp_exp, ldexp, mean};
use crate::math::summation::neumaier_sum;
use crate::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use crate::{Error, Result};
use nalgebra::{DMatrix, DVector, linalg::SVD};
use serde::{Deserialize, Serialize};

/// Fit of a full-rank linear regression with one residual per input row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
) -> Result<(Vec<f64>, ColumnScaling)> {
    let (low, high) = values
        .clone()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    // For one-sided data, shifting by the endpoint nearest zero preserves
    // small differences at large levels. A mixed-sign column needs no shift,
    // so subtracting the origin can never overflow.
    let origin = if center {
        0.0_f64.clamp(low, high)
    } else {
        0.0
    };
    let spread = (high - origin).max(origin - low);
    let exponent = if spread > 0.0 { frexp_exp(spread) } else { 0 };
    let mut scaled: Vec<_> = values.map(|x| ldexp(x - origin, -exponent)).collect();
    let mean_displacement = if center {
        mean(&scaled)?.unwrap_or_default()
    } else {
        0.0
    };
    scaled
        .iter_mut()
        .for_each(|value| *value -= mean_displacement);
    Ok((
        scaled,
        ColumnScaling {
            exponent,
            scaled_origin: ldexp(origin, -exponent),
            mean_displacement,
        },
    ))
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
    let terms = n_features.saturating_add(usize::from(add_intercept));
    if n_features == 0
        || n_obs <= terms
        || n_obs != y.len()
        || n_obs.checked_mul(n_features) != Some(x_row_major.len())
    {
        return Err(Error::Validation("OLS requires a matching response and a rectangular design with positive residual degrees of freedom".into()));
    }
    if x_row_major.iter().chain(y).any(|value| !value.is_finite()) {
        return Err(Error::Validation("OLS inputs must be finite".into()));
    }
    let (target, y_scaling) = scaled_column(y.iter().copied(), add_intercept)?;
    let target = DVector::from_vec(target);
    let total_ss = target.norm_squared();
    if total_ss == 0.0 {
        return Err(Error::Validation(
            "OLS response total variation must be positive".into(),
        ));
    }
    let mut design = DMatrix::zeros(n_obs, n_features);
    let mut scales = Vec::with_capacity(n_features);
    for col in 0..n_features {
        let (column, scale) = scaled_column(
            x_row_major.chunks_exact(n_features).map(|row| row[col]),
            add_intercept,
        )?;
        design.set_column(col, &DVector::from_vec(column));
        scales.push(scale);
    }

    let svd = SVD::try_new(design.clone(), true, true, f64::EPSILON, 1000).ok_or_else(|| {
        Error::Validation("OLS singular value decomposition did not converge".into())
    })?;
    let tolerance = 8.0 * f64::EPSILON * n_obs.max(n_features) as f64 * svd.singular_values[0];
    if svd.singular_values.iter().any(|value| *value <= tolerance) {
        return Err(Error::Validation("OLS design is rank deficient".into()));
    }
    let scaled_beta = svd
        .solve(&target, tolerance)
        .map_err(|error| Error::Validation(format!("OLS solve failed: {error}")))?;
    let scaled_errors = target - design * &scaled_beta;
    let rss = scaled_errors.norm_squared();
    let residual_dof = (n_obs - terms) as f64;
    let coefficients: Vec<_> = scaled_beta
        .iter()
        .zip(&scales)
        .map(|(&beta, scale)| ldexp(beta, y_scaling.exponent - scale.exponent))
        .collect();
    let intercept = if add_intercept {
        let offsets = [y_scaling.scaled_origin, y_scaling.mean_displacement];
        let contributions = scaled_beta.iter().zip(&scales).flat_map(|(&slope, scale)| {
            [
                -slope * scale.scaled_origin,
                -slope * scale.mean_displacement,
            ]
        });
        Some(ldexp(
            neumaier_sum(offsets.into_iter().chain(contributions))?,
            y_scaling.exponent,
        ))
    } else {
        None
    };
    let r_squared = 1.0 - rss / total_ss;
    let adj_r_squared =
        1.0 - (rss / total_ss) * ((n_obs - usize::from(add_intercept)) as f64 / residual_dof);
    let residual_std_error = ldexp((rss / residual_dof).sqrt(), y_scaling.exponent);
    let residuals: Vec<_> = scaled_errors
        .iter()
        .map(|&value| ldexp(value, y_scaling.exponent))
        .collect();
    if coefficients
        .iter()
        .chain(intercept.iter())
        .chain(residuals.iter())
        .chain([&r_squared, &adj_r_squared, &residual_std_error])
        .any(|value| !value.is_finite())
    {
        return Err(Error::Validation(
            "OLS fit cannot be represented with finite results".into(),
        ));
    }
    Ok(OlsResult {
        coefficients,
        intercept,
        r_squared,
        adj_r_squared,
        residual_std_error,
        residuals,
        n_obs,
        n_features,
    })
}

#[cfg(test)]
mod tests {
    use super::ols;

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
