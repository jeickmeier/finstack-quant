//! Multi-input feature transforms.
//!
//! Column averages, pairwise rolling statistics, OLS neutralization /
//! residualization, and signal-to-weight helpers that operate on more than one
//! aligned column.

use crate::cross_sectional::{
    ResolvedCrossSectionalOp, assign_weights, centered_scaled_deviations, fit,
};
use crate::index::{entity_runs, partition_by, sorted_indices, trailing_windows};
use crate::types::{
    at_row, bool_param, f64_list_param, finite, impl_op_enum, opt_str_param, reject_unknown_params,
    usize_param, validate_lengths, validate_output, window_params,
};
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::{
    DesignOptions, DesignRankPolicy, PreparedDesign, ProjectedResiduals, correlation, covariance,
    exact, simple_slope,
};
use finstack_quant_core::math::summation::scaled_dot;
use finstack_quant_core::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Supported pairwise rolling time-series transform operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PairwiseOp {
    /// Rolling sample covariance between `values` and `other`.
    RollingCov,
    /// Rolling Pearson correlation between `values` and `other`.
    RollingCorr,
    /// Rolling beta of `values` to `other`.
    RollingBeta,
}

impl_op_enum!(
    PairwiseOp,
    "pairwise time-series",
    [RollingCov, RollingCorr, RollingBeta]
);

impl PairwiseOp {
    /// JSON parameter keys every pairwise operation reads (`window`,
    /// `min_periods`); any other key is rejected.
    #[must_use]
    pub fn param_keys(self) -> &'static [&'static str] {
        &["window", "min_periods"]
    }
}

/// Average several aligned columns into one, row by row.
///
/// Each row gives `sum(w * x) / sum(|w|)` over the columns present on it, so a
/// missing column leaves both sums and the others keep their proportions. A
/// negative weight flips its column's sign. A column with weight zero is
/// ignored, gaps included. The columns should share a scale: standardize raw
/// measures first, for example with [`crate::CrossSectionalOp::Zscore`].
///
/// # Arguments
///
/// * `columns` - Value columns of equal length, in the order of `weights`.
///   `None` and non-finite cells are missing.
/// * `params` - Optional JSON parameters. `weights` is one finite number per
///   column, of any common scale and either sign (default: 1 each).
///   `min_count` is how many columns with a nonzero weight a row needs, from 1
///   up to their number (default: all of them); a row with fewer is missing.
///
/// # Errors
///
/// Returns a validation error when `columns` is empty, column lengths differ,
/// parameters are malformed, `weights` does not match the columns or is all
/// zero, `min_count` exceeds the number of columns with a nonzero weight, or a
/// mean cannot be represented (the error names the row).
pub fn combine_columns(
    columns: &[Vec<Option<f64>>],
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    reject_unknown_params(params, "combine_columns", &["weights", "min_count"])?;
    let Some(n_rows) = columns.first().map(Vec::len) else {
        return Err(Error::Validation(
            "combine_columns needs at least one column".into(),
        ));
    };
    if let Some((idx, column)) = columns
        .iter()
        .enumerate()
        .find(|(_, column)| column.len() != n_rows)
    {
        return Err(Error::Validation(format!(
            "combine_columns length mismatch: column 0 has length {n_rows}, column {idx} has length {}",
            column.len()
        )));
    }
    let weights = f64_list_param(params, "weights")?.unwrap_or_else(|| vec![1.0; columns.len()]);
    if weights.len() != columns.len() {
        return Err(Error::Validation(format!(
            "combine_columns needs one weight per column: {} weights for {} columns",
            weights.len(),
            columns.len()
        )));
    }
    let used = columns
        .iter()
        .zip(weights)
        .filter(|(_, weight)| *weight != 0.0)
        .collect::<Vec<_>>();
    if used.is_empty() {
        return Err(Error::Validation(
            "combine_columns needs at least one nonzero weight".into(),
        ));
    }
    let min_count = usize_param(params, "min_count", used.len())?;
    if min_count > used.len() {
        return Err(Error::Validation(format!(
            "min_count {min_count} exceeds the {} columns with a nonzero weight",
            used.len()
        )));
    }
    let mut output = vec![None; n_rows];
    let mut row_weights = Vec::with_capacity(used.len());
    let mut row_values = Vec::with_capacity(used.len());
    for (row, cell) in output.iter_mut().enumerate() {
        row_weights.clear();
        row_values.clear();
        for (column, weight) in &used {
            if let Some(value) = finite(column[row]) {
                row_weights.push(*weight);
                row_values.push(value);
            }
        }
        if row_values.len() < min_count {
            continue;
        }
        // Dividing by the largest first keeps the sum of any finite weights finite.
        let largest = row_weights.iter().fold(0.0_f64, |max, w| max.max(w.abs()));
        let gross: f64 = row_weights.iter().map(|w| (w / largest).abs()).sum();
        for weight in &mut row_weights {
            *weight = *weight / largest / gross;
        }
        *cell = Some(at_row(row, scaled_dot(&row_weights, &row_values))?);
    }
    validate_output(&output)?;
    Ok(output)
}

/// Remove cross-sectional exposure effects by OLS residualization per time key.
///
/// `exposures` is a slice of columns, each aligned to `values`. Parameters:
/// `fit_intercept` (default `true`) and `output` (`"residual"` default, or
/// `"zscore"`). Equal-weighted OLS via Core SVD projection; a zero-width design
/// (`exposures` empty and `fit_intercept` `false`) or a singular or
/// underdetermined design in any time partition fails the call. A partition
/// without a complete row, such as a date before an exposure starts, has nothing
/// to fit and stays missing. Representable raw residuals are preserved without
/// per-row clamping; `"zscore"` standardizes those residuals per partition with
/// whole-fit exact-roundoff suppression and requires `fit_intercept=true`.
///
/// # Arguments
///
/// * `values` - Row-aligned dependent-variable observations to residualize.
/// * `time_key` - Row-aligned labels defining independent cross-sectional OLS
///   regressions for each time partition.
/// * `exposures` - Explanatory-variable columns, each row-aligned with
///   `values`; incomplete rows yield no residual.
/// * `params` - Optional JSON parameters; `fit_intercept` defaults to `true`,
///   and `output` selects `"residual"` (default) or `"zscore"`.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, exposure shapes are
/// malformed, parameters are malformed, `output` is invalid or pairs
/// `"zscore"` with `fit_intercept = false`, `exposures` is empty with
/// `fit_intercept = false`, or a time partition has some complete rows but fewer
/// than fitted coefficients or a rank-deficient scaled design (the error names
/// that `time_key`), or a residual cannot be represented (the error names a row
/// of that partition). Solver nonconvergence is a computation error.
pub fn neutralize(
    values: &[Option<f64>],
    time_key: &[String],
    exposures: &[Vec<Option<f64>>],
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    validate_exposures(values.len(), exposures)?;
    validate_lengths(values.len(), &[("time_key", time_key.len())])?;
    reject_unknown_params(params, "neutralize", &["fit_intercept", "output"])?;
    let fit_intercept = bool_param(params, "fit_intercept", true)?;
    let output = opt_str_param(params, "output")?.unwrap_or("residual");
    let standardize = match output {
        "residual" => false,
        "zscore" => {
            if !fit_intercept {
                return Err(Error::Validation(
                    "neutralize with output='zscore' requires fit_intercept=true".into(),
                ));
            }
            true
        }
        other => {
            return Err(Error::Validation(format!(
                "unsupported neutralize output '{other}'; expected 'residual' or 'zscore'"
            )));
        }
    };
    if exposures.is_empty() && !fit_intercept {
        return Err(Error::Validation(
            "neutralize OLS design must include at least one exposure column or fit_intercept=true"
                .into(),
        ));
    }
    let partitions = partition_by(time_key.iter().map(String::as_str));
    let mut residual = vec![None; values.len()];
    for (key, indices) in &partitions {
        let rows = complete_rows(values, exposures, indices);
        if rows.is_empty() {
            continue;
        }
        let Some(fit) = fit_residuals(values, exposures, &rows, fit_intercept, indices[0])? else {
            return Err(Error::Validation(format!(
                "neutralize OLS failed for time_key '{key}': singular or underdetermined design"
            )));
        };
        // Standardizing the roundoff left by an exact linear fit would turn it
        // into a unit-variance signal.
        let exact_fit = standardize
            && fit.scaled_residual_norm
                <= 8.0
                    * f64::EPSILON
                    * rows.len() as f64
                    * (fit.scaled_target_norm + fit.scaled_fitted_norm);
        for (&row, &value) in rows.iter().zip(&fit.residuals) {
            residual[row] = Some(if exact_fit { 0.0 } else { value });
        }
    }
    validate_output(&residual)?;
    if standardize {
        ResolvedCrossSectionalOp::Zscore.apply_partitions(&residual, &partitions)
    } else {
        Ok(residual)
    }
}

/// Transform two value columns per entity with a typed rolling pairwise op.
///
/// `window` spans trailing rows, including missing rows. `min_periods` counts
/// finite pairs within that window and cannot exceed its length. Aggregates can
/// emit at a missing current row when enough pairs remain. Neither parameter
/// counts calendar days.
///
/// # Arguments
///
/// * `values` - Row-aligned first series, treated as the dependent series for
///   rolling beta.
/// * `other` - Row-aligned second series; paired observations require finite
///   values in both series.
/// * `entity` - Row-aligned entity identifiers; each entity is rolled
///   independently.
/// * `order` - Row-aligned sortable keys that establish order within entities.
///   Time order is lexicographic; use ISO-8601 for calendar chronology.
/// * `op` - Typed pairwise rolling statistic to calculate.
/// * `params` - Optional JSON parameters; `window` defaults to 1 and
///   `min_periods` defaults to `window`.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, operation parameters
/// are malformed, or a statistic cannot be represented.
pub fn transform_timeseries_pairwise(
    values: &[Option<f64>],
    other: &[Option<f64>],
    entity: &[String],
    order: &[String],
    op: PairwiseOp,
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    validate_lengths(
        values.len(),
        &[
            ("other", other.len()),
            ("entity", entity.len()),
            ("order", order.len()),
        ],
    )?;
    reject_unknown_params(params, &op.name(), op.param_keys())?;
    let (window, min_periods) = window_params(params)?;
    let mut output = vec![None; values.len()];
    let mut left = Vec::new();
    let mut right = Vec::new();
    let indices = sorted_indices(entity, order);
    for entity_indices in entity_runs(entity, &indices) {
        for (idx, rows) in trailing_windows(entity_indices, window) {
            left.clear();
            right.clear();
            for &row in rows {
                if let (Some(y), Some(x)) = (finite(values[row]), finite(other[row])) {
                    left.push(y);
                    right.push(x);
                }
            }
            if left.len() >= min_periods {
                let statistic = match op {
                    PairwiseOp::RollingCov => covariance(&left, &right),
                    PairwiseOp::RollingCorr => correlation(&left, &right),
                    PairwiseOp::RollingBeta => simple_slope(&right, &left),
                };
                output[idx] = at_row(idx, statistic)?;
            }
        }
    }
    validate_output(&output)?;
    Ok(output)
}

/// Return rolling OLS residuals per entity using aligned exposure columns.
///
/// Parameters: `window`, `min_periods` (default `window`), and `fit_intercept`
/// (default `true`). `window` spans rows, including missing rows.
/// Rank-deficient windows emit `None` for that row; that is intentional and
/// unlike [`neutralize`], which fails the call.
///
/// # Arguments
///
/// * `values` - Row-aligned dependent observations used in each rolling OLS
///   regression.
/// * `exposures` - Explanatory-variable columns, each aligned to `values`.
/// * `entity` - Row-aligned entity identifiers; regressions do not cross entity
///   boundaries.
/// * `order` - Row-aligned sortable keys that establish rolling chronology.
///   Time order is lexicographic; use ISO-8601 for calendar chronology.
/// * `params` - Optional JSON controls for `window`, `min_periods`, and
///   `fit_intercept`. `window` spans rows; `min_periods` counts complete rows
///   within it and must not exceed `window`.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, exposure shapes are
/// malformed, `exposures` is empty with `fit_intercept = false`, parameters are
/// malformed, or a residual cannot be represented. Solver nonconvergence is a
/// computation error.
pub fn rolling_regression_residual(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    entity: &[String],
    order: &[String],
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    validate_exposures(values.len(), exposures)?;
    validate_lengths(
        values.len(),
        &[("entity", entity.len()), ("order", order.len())],
    )?;
    reject_unknown_params(
        params,
        "rolling_regression_residual",
        &["window", "min_periods", "fit_intercept"],
    )?;
    let (window, min_periods) = window_params(params)?;
    let fit_intercept = bool_param(params, "fit_intercept", true)?;
    if exposures.is_empty() && !fit_intercept {
        return Err(Error::Validation(
            "rolling_regression_residual OLS design must include at least one exposure column or fit_intercept=true"
                .into(),
        ));
    }
    let mut output = vec![None; values.len()];
    let indices = sorted_indices(entity, order);
    for entity_indices in entity_runs(entity, &indices) {
        for (idx, window_rows) in trailing_windows(entity_indices, window) {
            let rows = complete_rows(values, exposures, window_rows);
            // The window ends at the current row, so its residual is the last.
            if rows.last() == Some(&idx) && rows.len() >= min_periods {
                output[idx] = fit_residuals(values, exposures, &rows, fit_intercept, idx)?
                    .and_then(|fit| fit.residuals.last().copied());
            }
        }
    }
    validate_output(&output)?;
    Ok(output)
}

/// Convert a signal to dollar-neutral inverse-risk-scaled weights per time key.
///
/// Finite rows with `vol > 0` become `raw = signal / vol`, then
/// `centered = raw - mean(raw)`, then `weight = centered / sum(|centered|)`.
/// Exactly proportional signals emit `0.0` for every eligible row. Quotients
/// are scaled before centering. Ambiguous differences are resolved from
/// the original signal and volatility pairs. Negative volatility fails. Missing
/// signal or volatility stays missing.
///
/// # Arguments
///
/// * `values` - Row-aligned raw signal values to convert into portfolio weights.
/// * `time_key` - Row-aligned labels defining independently normalized
///   cross-sections.
/// * `volatility` - Row-aligned nonnegative risk estimates using a common horizon
///   and units; negative values fail, while zero, missing, or non-finite values
///   produce missing output weights.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, volatility is negative,
/// exact centering exceeds its work limit, or a nonzero result is out of range.
pub fn risk_scaled_weights(
    values: &[Option<f64>],
    time_key: &[String],
    volatility: &[Option<f64>],
) -> Result<Vec<Option<f64>>> {
    validate_lengths(
        values.len(),
        &[
            ("time_key", time_key.len()),
            ("volatility", volatility.len()),
        ],
    )?;
    if volatility
        .iter()
        .any(|vol| finite(*vol).is_some_and(|v| v < 0.0))
    {
        return Err(Error::Validation("volatility must not be negative".into()));
    }
    let partitions = partition_by(time_key.iter().map(String::as_str));
    let mut output = vec![None; values.len()];
    let mut pairs = Vec::new();
    let mut ratios = Vec::new();
    let mut sample = Vec::new();
    let mut centered = Vec::new();
    // Each partition already owns the row indices in input order. Compact
    // them in place as we gather quotients, then reuse the eligible count
    // for scratch sizing, including the exact path.
    for mut rows in partitions.into_values() {
        ratios.clear();
        ratios.reserve(rows.len());
        sample.clear();
        let mut exponent = i32::MIN;
        rows.retain(|&idx| {
            if let (Some(sig), Some(vol)) = (finite(values[idx]), finite(volatility[idx]))
                && vol > 0.0
            {
                // Division commutes with power-of-two scaling for normal
                // quotients. Preserve the significand outside that range.
                let quotient = sig / vol;
                let ratio =
                    if (quotient.is_finite() && quotient.abs() > f64::MIN_POSITIVE) || sig == 0.0 {
                        ScaledFloat::new(quotient)
                    } else {
                        ScaledFloat::new(sig).div_scaled(ScaledFloat::new(vol))
                    };
                if !ratio.is_zero() {
                    exponent = exponent.max(ratio.exponent());
                }
                ratios.push(ratio);
                true
            } else {
                false
            }
        });
        if rows.is_empty() {
            continue;
        }
        if exponent == i32::MIN {
            exponent = 0;
        }
        // Judge cancellation in the common quotient scale before fitting
        // rescales the spread and can hide lost division bits.
        let mut lost_precision = false;
        sample.reserve(rows.len());
        for ratio in &ratios {
            let x = ratio.at_exponent(exponent);
            lost_precision |= !ratio.is_zero() && x.abs() < f64::MIN_POSITIVE;
            sample.push(x);
        }
        let moments = if lost_precision {
            None
        } else {
            Some(fit(&rows, &sample)?)
        };
        if let Some(moments) = moments
            && moments
                .population_std_scaled()
                .is_some_and(|sd| sd > 64.0 * f64::EPSILON)
        {
            centered_scaled_deviations(&rows, &sample, &moments, &mut centered)?;
            assign_weights(&rows, &centered, &mut output)?;
        } else {
            pairs.clear();
            pairs.extend(
                rows.iter()
                    .filter_map(|&row| values[row].zip(volatility[row])),
            );
            let exact = at_row(rows[0], exact::centered_ratios(&pairs))?;
            assign_weights(&rows, &exact, &mut output)?;
        }
    }
    validate_output(&output)?;
    Ok(output)
}

fn validate_exposures(primary_len: usize, exposures: &[Vec<Option<f64>>]) -> Result<()> {
    for (idx, exposure) in exposures.iter().enumerate() {
        if exposure.len() != primary_len {
            return Err(Error::Validation(format!(
                "panel transform length mismatch: values has length {primary_len}, exposure {idx} has length {}",
                exposure.len()
            )));
        }
    }
    Ok(())
}

/// Rows of `indices` with a finite value and finite exposures.
fn complete_rows(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    indices: &[usize],
) -> Vec<usize> {
    let complete = |idx: usize| {
        finite(values[idx]).is_some() && exposures.iter().all(|col| finite(col[idx]).is_some())
    };
    indices
        .iter()
        .copied()
        .filter(|&idx| complete(idx))
        .collect()
}

/// Fit equal-weighted OLS on complete `rows`. `None` means that the design is
/// singular or underdetermined. An unrepresentable residual is reported at
/// `error_row`.
fn fit_residuals(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    rows: &[usize],
    fit_intercept: bool,
    error_row: usize,
) -> Result<Option<ProjectedResiduals>> {
    let targets = rows
        .iter()
        .filter_map(|&row| finite(values[row]))
        .collect::<Vec<_>>();
    let row_major = rows
        .iter()
        .flat_map(|&row| exposures.iter().filter_map(move |column| column[row]))
        .collect::<Vec<_>>();
    let design = PreparedDesign::new(
        &row_major,
        rows.len(),
        exposures.len(),
        None,
        DesignOptions {
            intercept: fit_intercept,
            rank_policy: DesignRankPolicy::ExplicitInterceptMaxDim,
            allow_saturated: true,
        },
    );
    match design {
        Ok(design) => at_row(error_row, design.project_residuals(&targets)).map(Some),
        Err(err) if err.kind() == ErrorKind::Validation => Ok(None),
        Err(err) => Err(err),
    }
}
