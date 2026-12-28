//! Post-estimation views of a fitted regression.

use crate::{LinearDesign, LinearFit, check_level, check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::validate_covariance_matrix, special_functions::student_t_inv_cdf,
        summation::neumaier_sum,
    },
    table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditional mean estimates for new rows in the supplied order.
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
/// # Arguments
///
/// * `fit` - Regression result in coefficient order. Pass the nested linear
///   result for a panel or instrumental-variables model. Stored bounds and
///   confidence level are exported unchanged. Unsupported tests and bounds remain null.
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
    let mut matrix = cov.concat();
    validate_covariance_matrix(&matrix, k)?;
    let diags: Vec<f64> = (0..k).map(|idx| cov[idx][idx].sqrt()).collect();
    for (i, row) in matrix.chunks_exact_mut(k).enumerate() {
        let se = diags[i];
        // Core publishes schema examples to 12 significant digits. Rounding
        // the SE and variance independently can contribute relative errors
        // up to 5e-12 and 2.5e-12 respectively after the square root.
        // Always compute predictions from the checked covariance itself.
        if (se - fit.std_errors[i]).abs() > 1e-11 * se {
            return Err(Error::Validation(
                "covariance diagonal must match the fitted standard errors".into(),
            ));
        }
        for (j, v) in row.iter_mut().enumerate() {
            if i == j {
                *v = if se == 0.0 { 0.0 } else { 1.0 };
            } else if se == 0.0 || diags[j] == 0.0 {
                if *v != 0.0 {
                    return Err(Error::Validation(
                        "zero covariance diagonal cannot have nonzero off-diagonal covariance"
                            .into(),
                    ));
                }
            } else {
                *v /= se * diags[j];
                if !v.is_finite() {
                    return Err(Error::Computation(
                        "correlation matrix exceeded finite range".into(),
                    ));
                }
            }
        }
    }
    Ok(matrix)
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
/// * `fit` - Ordinary or analytically weighted result from [`crate::linear()`].
///   Fixed-effect and IV regressions do not define this prediction contract.
/// * `x` - Finite new predictors in row-major order, one column per slope,
///   with no constant. For an intercept-only fit an empty slice requests
///   one estimate of the common mean.
/// * `names` - Ordered column names of `x`, exactly matching the fitted slopes.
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
