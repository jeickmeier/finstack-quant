//! Multi-input feature transforms.
//!
//! Grouped cross-sectional ops, pairwise rolling statistics, OLS
//! neutralization / residualization, and signal-to-weight helpers that operate
//! on more than one aligned column.

use crate::cross_sectional::{
    ResolvedCrossSectionalOp, assign_weights, centered_scaled_deviations,
};
use crate::index::{entity_runs, partition_by, sorted_indices, trailing_windows};
use crate::types::{
    bool_param, finite, impl_op_enum, opt_str_param, reject_unknown_params, validate_lengths,
    validate_output, window_params,
};
use finstack_quant_core::math::stats::{
    DesignOptions, DesignRankPolicy, PreparedDesign, ProjectedResiduals, correlation, covariance,
};
use finstack_quant_core::math::{
    scaled::ScaledFloat,
    stats::{CenterScale, exact},
};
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

/// Remove cross-sectional exposure effects by OLS residualization per time key.
///
/// `exposures` is a slice of columns, each aligned to `values`. Parameters:
/// `fit_intercept` (default `true`) and `output` (`"residual"` default, or
/// `"zscore"`). Equal-weighted OLS via Core SVD projection; a zero-width design
/// (`exposures` empty and `fit_intercept` `false`) or a singular or
/// underdetermined design in any time partition fails the call. Representable
/// raw residuals are preserved without per-row clamping; `"zscore"` standardizes
/// those residuals per partition with whole-fit exact-roundoff suppression and
/// requires `fit_intercept=true`.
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
/// `fit_intercept = false`, or a time partition has fewer complete rows than
/// columns or a rank-deficient scaled design (the error names that
/// `time_key`), and propagates numerical failures on solver nonconvergence or
/// unrepresentable residuals.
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
    let zscore_output = match output {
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
    let residual =
        neutralize_partitions(values, &partitions, exposures, fit_intercept, zscore_output)?;
    if zscore_output {
        ResolvedCrossSectionalOp::Zscore.apply_partitions(&residual, &partitions)
    } else {
        Ok(residual)
    }
}

fn neutralize_partitions(
    values: &[Option<f64>],
    partitions: &std::collections::BTreeMap<&str, Vec<usize>>,
    exposures: &[Vec<Option<f64>>],
    fit_intercept: bool,
    suppress_exact_fit_roundoff: bool,
) -> Result<Vec<Option<f64>>> {
    let mut output = vec![None; values.len()];
    for (key, indices) in partitions {
        residualize_partition(
            values,
            exposures,
            key,
            indices,
            fit_intercept,
            suppress_exact_fit_roundoff,
            &mut output,
        )?;
    }
    validate_output(&output)?;
    Ok(output)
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
/// Returns a validation error when input lengths differ or operation parameters
/// are malformed.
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
    let required = min_periods.max(2);
    let mut output = vec![None; values.len()];
    let indices = sorted_indices(entity, order);
    for entity_indices in entity_runs(entity, &indices) {
        for (idx, window_indices) in trailing_windows(entity_indices, window) {
            let mut left = Vec::new();
            let mut right = Vec::new();
            for &window_idx in window_indices {
                if let (Some(y), Some(x)) = (finite(values[window_idx]), finite(other[window_idx]))
                {
                    left.push(y);
                    right.push(x);
                }
            }
            if left.len() >= required {
                output[idx] = pairwise_value(&left, &right, op)?;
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
/// malformed, `exposures` is empty with `fit_intercept = false`, or parameters
/// are malformed, and propagates numerical solver or representation errors.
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
        for (idx, window_indices) in trailing_windows(entity_indices, window) {
            if !is_complete_row(values, exposures, idx) {
                continue;
            }
            output[idx] = rolling_residual_for_window(
                values,
                exposures,
                window_indices,
                idx,
                fit_intercept,
                min_periods,
            )?;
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
        let fit = if lost_precision {
            None
        } else {
            Some(CenterScale::fit(&sample)?)
        };
        if let Some(fit) = fit
            && fit
                .population_std_scaled()
                .is_some_and(|sd| sd > 64.0 * f64::EPSILON)
        {
            centered_scaled_deviations(&sample, &fit, &mut centered)?;
            assign_weights(&rows, &centered, &mut output)?;
        } else {
            pairs.clear();
            pairs.reserve(rows.len());
            for &row in &rows {
                pairs.push(
                    values[row].zip(volatility[row]).ok_or_else(|| {
                        Error::Internal("missing eligible risk weight input".into())
                    })?,
                );
            }
            let exact = exact::centered_ratios(&pairs)
                .map_err(|err| crate::types::map_numeric_error(rows[0], err))?;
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

fn pairwise_value(left: &[f64], right: &[f64], op: PairwiseOp) -> Result<Option<f64>> {
    if left.len() < 2 {
        return Ok(None);
    }
    match op {
        PairwiseOp::RollingCov => covariance(left, right),
        PairwiseOp::RollingCorr => correlation(left, right),
        PairwiseOp::RollingBeta => finstack_quant_core::math::stats::simple_slope(right, left),
    }
}

fn is_complete_row(values: &[Option<f64>], exposures: &[Vec<Option<f64>>], idx: usize) -> bool {
    finite(values[idx]).is_some() && exposures.iter().all(|col| finite(col[idx]).is_some())
}

fn collect_ols_inputs(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    indices: &[usize],
) -> (Vec<usize>, Vec<f64>, Vec<f64>) {
    let mut complete = Vec::with_capacity(indices.len());
    let mut x_row_major = Vec::with_capacity(indices.len().saturating_mul(exposures.len()));
    let mut y = Vec::with_capacity(indices.len());
    for &idx in indices {
        let Some(y_val) = finite(values[idx]) else {
            continue;
        };
        if !exposures.iter().all(|col| finite(col[idx]).is_some()) {
            continue;
        }
        complete.push(idx);
        y.push(y_val);
        for exposure in exposures {
            x_row_major.push(exposure[idx].unwrap_or(0.0));
        }
    }
    (complete, x_row_major, y)
}

fn project_ols_residuals(
    x_row_major: &[f64],
    n_obs: usize,
    n_features: usize,
    y: &[f64],
    fit_intercept: bool,
) -> Result<ProjectedResiduals> {
    let design = PreparedDesign::new(
        x_row_major,
        n_obs,
        n_features,
        None,
        DesignOptions {
            intercept: fit_intercept,
            rank_policy: DesignRankPolicy::ExplicitInterceptMaxDim,
            allow_saturated: true,
        },
    )?;
    design.project_residuals(y)
}

fn residualize_partition(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    time_key: &str,
    indices: &[usize],
    fit_intercept: bool,
    suppress_exact_fit_roundoff: bool,
    output: &mut [Option<f64>],
) -> Result<()> {
    let (complete, x_row_major, y) = collect_ols_inputs(values, exposures, indices);
    let projected = match project_ols_residuals(
        &x_row_major,
        complete.len(),
        exposures.len(),
        &y,
        fit_intercept,
    ) {
        Ok(proj) => proj,
        Err(err) if err.kind() == ErrorKind::Validation => {
            return Err(Error::Validation(format!(
                "neutralize OLS failed for time_key '{time_key}': singular or underdetermined design"
            )));
        }
        Err(err) => return Err(err),
    };
    let width = exposures.len() + usize::from(fit_intercept);
    let exact_fit_roundoff = suppress_exact_fit_roundoff
        && projected.scaled_residual_norm
            <= 8.0
                * f64::EPSILON
                * complete.len().max(width) as f64
                * (projected.scaled_target_norm + projected.scaled_fitted_norm);
    for (pos, &idx) in complete.iter().enumerate() {
        output[idx] = Some(if exact_fit_roundoff {
            0.0
        } else {
            projected.residuals[pos]
        });
    }
    Ok(())
}

fn rolling_residual_for_window(
    values: &[Option<f64>],
    exposures: &[Vec<Option<f64>>],
    window_indices: &[usize],
    target_idx: usize,
    fit_intercept: bool,
    min_periods: usize,
) -> Result<Option<f64>> {
    let width = exposures.len() + usize::from(fit_intercept);
    let (complete, x_row_major, y) = collect_ols_inputs(values, exposures, window_indices);
    if width == 0 || complete.len() < width.max(min_periods) {
        return Ok(None);
    }
    let Some(target_pos) = complete.iter().position(|&idx| idx == target_idx) else {
        return Ok(None);
    };
    let projected = match project_ols_residuals(
        &x_row_major,
        complete.len(),
        exposures.len(),
        &y,
        fit_intercept,
    ) {
        Ok(proj) => proj,
        Err(err) if err.kind() == ErrorKind::Validation => return Ok(None),
        Err(err) => return Err(err),
    };
    Ok(Some(projected.residuals[target_pos]))
}
