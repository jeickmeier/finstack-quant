//! Post-estimation views of a fitted regression.
//!
//! Table export preserves unsupported inference as null cells. Prediction additionally
//! needs a consistent covariance and an ordinary design so that every requested
//! conditional mean has a resolved standard error.

use crate::{LinearDesign, LinearFit, check_level, check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::normalized_covariance, special_functions::student_t_inv_cdf,
        summation::neumaier_sum,
    },
    table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditional mean estimates for new rows in the supplied order.
///
/// All four vectors use the same observation axis. Bounds apply separately to each
/// conditional mean under the fitted covariance and reference degrees of freedom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Prediction {
    /// Predicted means in the units of the fitted response.
    pub mean: Vec<f64>,
    /// Standard errors of the fitted means, excluding new observation noise.
    pub std_errors: Vec<f64>,
    /// Pointwise lower bounds in response units.
    pub lower: Vec<f64>,
    /// Pointwise upper bounds in response units.
    pub upper: Vec<f64>,
    /// Two-sided coverage probability inherited from the regression.
    pub level: f64,
}

// Fits may arrive from a deserialized host object. Validate the axes used by
// post-estimation views before indexing, even for an intercept-only model.
pub(crate) fn check_terms(fit: &LinearFit) -> Result<()> {
    check_level(fit.level)?;
    check_names(&fit.names, false)?;
    let k = fit.names.len();
    if k == 0
        || fit.coefficients.len() != k
        || fit.coefficients.iter().any(|b| !b.is_finite())
        || fit.std_errors.len() != k
        || fit.std_errors.iter().any(|s| !s.is_finite() || *s < 0.)
        || fit.reference_df == 0
    {
        return Err(Error::Validation(
            "invalid coefficient values, term counts or reference degrees of freedom".into(),
        ));
    }
    if [
        fit.lower.len(),
        fit.upper.len(),
        fit.statistics.len(),
        fit.p_values.len(),
    ] != [k; 4]
        || (0..k).any(|i| {
            match (
                fit.lower[i],
                fit.upper[i],
                fit.statistics[i],
                fit.p_values[i],
            ) {
                (None, None, None, None) => false,
                (Some(lo), Some(hi), Some(t), Some(p)) => {
                    fit.negligible_residuals
                        || !lo.is_finite()
                        || !hi.is_finite()
                        || lo > fit.coefficients[i]
                        || hi < fit.coefficients[i]
                        || !t.is_finite()
                        || !(0.0..=1.0).contains(&p)
                        || fit.std_errors[i] == 0.0
                }
                _ => true,
            }
        })
    {
        return Err(Error::Validation(
            "inconsistent coefficient tests or confidence bounds".into(),
        ));
    }
    Ok(())
}

/// Export a full-precision coefficient table for a linear, within or IV fit.
///
/// See [`crate::linear()`] for an example that exports the table and predicts
/// from the same fitted model. For inference conventions see [`crate::Covariance`].
///
/// # Arguments
///
/// * `fit` - Supply the [`crate::LinearFit`] containing the labelled coefficients and their
///   uncertainty. For panel and instrumental-variables models pass the nested linear result.
///   The table preserves the fitted term order, bounds and confidence level, with nulls for
///   unsupported tests or bounds.
///
/// # Returns
///
/// One Core table row per term. `term` identifies the row, `estimate` and `std_error`
/// use coefficient units, and `level` repeats the fitted coverage. `statistic`,
/// `p_value`, `lower` and `upper` remain null when inference is unavailable.
///
/// # Errors
///
/// Rejects duplicate labels, malformed columns, invalid probabilities or bounds.
pub fn coefficient_table(fit: &LinearFit) -> Result<TableEnvelope> {
    check_terms(fit)?;
    let k = fit.names.len();
    let measure =
        |name: &str, data| TableColumn::new(name, data).with_role(TableColumnRole::Measure);
    use TableColumnData::{Float64, NullableFloat64};
    TableEnvelope::new(
        vec![
            TableColumn::new("term", TableColumnData::String(fit.names.clone()))
                .with_role(TableColumnRole::Dimension),
            measure("estimate", Float64(fit.coefficients.clone())),
            measure("std_error", Float64(fit.std_errors.clone())),
            measure("statistic", NullableFloat64(fit.statistics.clone())),
            measure("p_value", NullableFloat64(fit.p_values.clone())),
            measure("lower", NullableFloat64(fit.lower.clone())),
            measure("upper", NullableFloat64(fit.upper.clone())),
            TableColumn::new("level", Float64(vec![fit.level; k]))
                .with_role(TableColumnRole::Attribute),
        ],
        Default::default(),
    )
}

pub(super) fn correlations(fit: &LinearFit) -> Result<Vec<f64>> {
    let k = fit.names.len();
    let cov = &fit.covariance;
    if cov.len() != k || cov.iter().any(|row| row.len() != k) {
        return Err(Error::Validation(
            "covariance must have one row and column per coefficient".into(),
        ));
    }
    check_workspace(k.saturating_mul(k).saturating_mul(6))?;
    let correlation = normalized_covariance(&cov.concat(), k)?;
    for (i, row) in cov.iter().enumerate() {
        let se = row[i].sqrt();
        // Core publishes schema examples to 12 significant digits. Rounding
        // the SE and variance independently can contribute relative errors
        // up to 5e-12 and 2.5e-12 respectively after the square root.
        // Always compute predictions from the checked covariance itself.
        if (se - fit.std_errors[i]).abs() > 1e-11 * se {
            return Err(Error::Validation(
                "covariance diagonal must match the fitted standard errors".into(),
            ));
        }
    }
    Ok(correlation)
}

// Evaluate (x D) R (x D)' with D the marginal standard errors. Scaling
// x D before the quadratic form keeps the SE representable even when its
// square would underflow or overflow. A rounded covariance can lose all
// information about uncertainty along a near-null direction.
fn mean_error(row: &mut [f64], fit: &LinearFit, correlation: &[f64]) -> Result<f64> {
    let mut scale = 0_f64;
    for (i, v) in row.iter_mut().enumerate() {
        *v *= fit.covariance[i][i].sqrt();
        scale = scale.max(v.abs());
    }
    if !scale.is_finite() {
        return Err(Error::Computation(
            "prediction standard error exceeded finite range".into(),
        ));
    }
    if scale == 0. {
        return Ok(0.);
    }
    for v in row.iter_mut() {
        *v /= scale;
    }
    let terms = row
        .iter()
        .zip(correlation.chunks_exact(row.len()))
        .flat_map(|(a, c)| row.iter().zip(c).map(move |(b, v)| a * v * b));
    let variance = neumaier_sum(terms.clone())?;
    let magnitude = neumaier_sum(terms.map(f64::abs))?;
    if variance <= f64::EPSILON.sqrt() * magnitude {
        return Err(Error::Computation(
            "prediction variance loses precision through cancellation; refit with centered predictors".into(),
        ));
    }
    Ok(scale * variance.sqrt())
}

/// Predict conditional means with pointwise Student-t confidence intervals.
///
/// Uses the full fitted covariance, with its original correction, level and
/// reference degrees of freedom. The intervals omit future observation noise.
///
/// # Arguments
///
/// * `fit` - An ordinary or analytically weighted [`crate::LinearFit`] from
///   [`crate::linear()`] with resolved residual variation. Its covariance, confidence level
///   and reference degrees of freedom determine the intervals. Fixed-effect and IV fits are
///   unsupported.
/// * `x` - One or more finite new rows flattened in row-major order, with one value per
///   slope in training units. Omit the constant. For an intercept-only fit an empty slice
///   requests one estimate of the common mean.
/// * `names` - Labels of the supplied predictor columns, matching fitted slope names exactly
///   in spelling and order. Exclude the intercept. The function checks these labels without
///   reordering columns.
///
/// # Returns
///
/// A [`crate::Prediction`] with one mean, standard error and pair of bounds for each
/// supplied row. A failure on any row rejects the batch. See [`crate::linear()`] for a
/// worked prediction.
///
/// # Errors
///
/// Rejects unsupported models, exact fits (`negligible_residuals`), rows loading on
/// terms with undefined tests, inconsistent coefficient axes or covariance, malformed
/// designs and projected variances lost to overflow or cancellation.
pub fn predict(fit: &LinearFit, x: &[f64], names: &[String]) -> Result<Prediction> {
    check_terms(fit)?;
    if fit.negligible_residuals {
        return Err(Error::Validation(
            "prediction intervals are undefined when residuals are negligible".into(),
        ));
    }
    let offset =
        match fit.design {
            LinearDesign::WithIntercept if fit.names[0] == "intercept" => 1,
            LinearDesign::ThroughOrigin => 0,
            _ => return Err(Error::Validation(
                "prediction requires an ordinary or weighted linear fit with the original design"
                    .into(),
            )),
        };
    let design = super::design::PredictionDesign::new(x, names, &fit.names, offset == 1, 4)?;
    let means = design.predict(&fit.coefficients)?;
    let correlation = correlations(fit)?;
    let p = names.len();
    let n = means.len();
    let mut out = Prediction {
        level: fit.level,
        mean: Vec::with_capacity(n),
        std_errors: Vec::with_capacity(n),
        lower: Vec::with_capacity(n),
        upper: Vec::with_capacity(n),
    };
    let critical = -student_t_inv_cdf((1. - fit.level) * 0.5, fit.reference_df as f64)?;
    let mut row = vec![1.; fit.names.len()];
    for (i, mean) in means.into_iter().enumerate() {
        row[0] = 1.;
        row[offset..].copy_from_slice(&x[i * p..(i + 1) * p]);
        if row
            .iter()
            .zip(&fit.statistics)
            .any(|(&v, stat)| v != 0.0 && stat.is_none())
        {
            return Err(Error::Validation(
                "prediction depends on a coefficient whose inference is undefined".into(),
            ));
        }
        let se = mean_error(&mut row, fit, &correlation)?;
        let lo = mean - critical * se;
        let hi = mean + critical * se;
        if !lo.is_finite() || !hi.is_finite() {
            return Err(Error::Computation(
                "prediction interval exceeds finite range".into(),
            ));
        }
        out.mean.push(mean);
        out.std_errors.push(se);
        out.lower.push(lo);
        out.upper.push(hi);
    }
    Ok(out)
}
