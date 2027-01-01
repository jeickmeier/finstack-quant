//! Multi-input feature transforms.
//!
//! Column averages, pairwise rolling statistics, OLS neutralization, rolling
//! regression, and signal-to-weight helpers that operate on more than one
//! aligned column.

use crate::cross_sectional::{
    ResolvedCrossSectionalOp, assign_exact_weights, assign_weights, centered_scaled_deviations, fit,
};
use crate::index::{entity_runs, partition_by, sorted_indices, trailing_windows};
use crate::panel::{PanelTransformColumn, PanelTransformResult, check_name};
use crate::types::{
    at_row, bool_param, ewma_span, f64_list_param, finite, impl_op_enum, opt_str_param,
    reject_unknown_params, usize_param, validate_lengths, validate_output, window_params,
};
use finstack_quant_core::math::linalg::BoundedSvd;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::{
    DesignOptions, DesignRankPolicy, EwmaCorrelation, PreparedDesign, correlation, covariance,
    exact, simple_slope,
};
use finstack_quant_core::math::summation::{neumaier_sum, scaled_dot};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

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
    /// Exponentially weighted correlation, means removed (`span` required).
    EwmaCorr,
}

impl_op_enum!(
    PairwiseOp,
    "pairwise time-series",
    [RollingCov, RollingCorr, RollingBeta, EwmaCorr]
);

impl PairwiseOp {
    /// JSON parameter keys this operation reads; any other key is rejected.
    #[must_use]
    pub fn param_keys(self) -> &'static [&'static str] {
        match self {
            Self::RollingCov | Self::RollingCorr | Self::RollingBeta => &["window", "min_periods"],
            Self::EwmaCorr => &["span", "min_periods"],
        }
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
        let gross = neumaier_sum(row_weights.iter().map(|w| w.abs()));
        let mean = match (gross, scaled_dot(&row_weights, &row_values)) {
            (Ok(gross), Ok(total))
                if gross.is_normal()
                    && (total == 0.0 || total.is_normal() && (total / gross).is_normal()) =>
            {
                Ok(total / gross)
            }
            // A sum or the mean leaves the normal range.
            _ => {
                let pairs = row_values.iter().zip(&row_weights);
                exact::WeightedTotals::new(pairs.map(|(x, w)| (x * w.signum(), w.abs())).collect())
                    .and_then(|totals| totals.mean(None))
            }
        };
        *cell = Some(at_row(row, mean)?);
    }
    validate_output(&mut output)?;
    Ok(output)
}

/// Remove what exposures and groups explain, by least squares on each date.
///
/// Every time partition is fitted on its own. `groups` gives each group on the
/// date its own level, so the result is what is left after, say, sector and
/// duration together. `weights` sets how much a row counts in the fit, for
/// example issue size; it is not a position. With weights the weighted mean of
/// the residuals is zero, not their plain mean.
///
/// A partition without a complete row, such as a date before an exposure
/// starts, has nothing to fit and stays missing. A name alone in its group gets
/// a residual of zero up to rounding. `"zscore"` divides the residuals by their
/// population standard deviation on the date and gives zeros when the fit is
/// exact up to roundoff.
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
/// * `groups` - Optional row-aligned group labels, such as sectors, or `None`
///   for one common level per date. They need `fit_intercept = true`.
/// * `weights` - Optional row-aligned nonnegative regression weights of any
///   common scale, or `None` to count rows equally. A row with a zero, missing
///   or non-finite weight yields no residual. They cannot be combined with
///   `output = "zscore"`, whose plain centering would move the residuals off
///   neutral.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, a weight is negative,
/// parameters are malformed or combined in a way excluded above, `"zscore"` or
/// `groups` comes with `fit_intercept = false`, or `exposures` is empty with
/// `fit_intercept = false`. A date with some complete rows also fails, and is
/// named with its rows and terms, when it has fewer rows than terms (exposures
/// plus groups present, or plus one without groups), or when an exposure is
/// constant inside every group or follows from the others. So does a date with a
/// weight so far below its largest that their ratio rounds to zero or a design
/// above the [SVD workspace bound](BoundedSvd::checked_elements). A residual
/// that cannot be represented names a row of its date. Solver nonconvergence is
/// a computation error.
pub fn neutralize(
    values: &[Option<f64>],
    time_key: &[String],
    exposures: &[Vec<Option<f64>>],
    params: Option<&Value>,
    groups: Option<&[String]>,
    weights: Option<&[Option<f64>]>,
) -> Result<Vec<Option<f64>>> {
    validate_exposures(values.len(), exposures)?;
    validate_lengths(values.len(), &[("time_key", time_key.len())])?;
    if let Some(groups) = groups {
        validate_lengths(values.len(), &[("groups", groups.len())])?;
    }
    if let Some(weights) = weights {
        validate_lengths(values.len(), &[("weights", weights.len())])?;
        if let Some(row) = weights
            .iter()
            .position(|weight| finite(*weight).is_some_and(|w| w < 0.0))
        {
            return Err(Error::Validation(format!(
                "neutralize weights must not be negative (row {row})"
            )));
        }
    }
    reject_unknown_params(params, "neutralize", &["fit_intercept", "output"])?;
    let fit_intercept = bool_param(params, "fit_intercept", true)?;
    let output = opt_str_param(params, "output")?.unwrap_or("residual");
    let standardize = match output {
        "residual" => false,
        "zscore" => true,
        other => {
            return Err(Error::Validation(format!(
                "unsupported neutralize output '{other}'; expected 'residual' or 'zscore'"
            )));
        }
    };
    if !fit_intercept {
        let conflict = if standardize {
            Some("output='zscore'")
        } else {
            groups.map(|_| "groups")
        };
        if let Some(conflict) = conflict {
            return Err(Error::Validation(format!(
                "neutralize with {conflict} requires fit_intercept=true"
            )));
        }
        if exposures.is_empty() {
            return Err(Error::Validation(
                "neutralize OLS design must include at least one exposure column or fit_intercept=true"
                    .into(),
            ));
        }
    }
    if standardize && weights.is_some() {
        return Err(Error::Validation(
            "neutralize cannot combine weights with output='zscore': a weighted fit centers the weighted mean, not the mean"
                .into(),
        ));
    }
    let partitions = partition_by(time_key.iter().map(String::as_str));
    let mut residual = vec![None; values.len()];
    for (key, indices) in &partitions {
        let mut rows = complete_rows(values, exposures, indices);
        let row_weights = weights.map(|weights| {
            rows.retain(|&row| finite(weights[row]).is_some_and(|w| w > 0.0));
            rows.iter()
                .filter_map(|&row| finite(weights[row]))
                .collect::<Vec<_>>()
        });
        if rows.is_empty() {
            continue;
        }
        if let Some(weights) = &row_weights {
            let largest = weights.iter().copied().fold(0.0, f64::max);
            if weights.iter().any(|weight| weight / largest == 0.0) {
                return Err(Error::Validation(format!(
                    "neutralize weights for time_key '{key}' are too far apart: the smallest share of {largest} rounds to zero"
                )));
            }
        }
        // One 0/1 column per group present, less the first, beside the intercept.
        let mut present = groups.map_or_else(Vec::new, |groups| {
            rows.iter().map(|&row| groups[row].as_str()).collect()
        });
        present.sort_unstable();
        present.dedup();
        let effects = present.get(1..).unwrap_or_default();
        let row_major = rows.iter().flat_map(|&row| {
            let member = move |name: &&str| {
                f64::from(u8::from(groups.is_some_and(|groups| groups[row] == *name)))
            };
            exposures
                .iter()
                .filter_map(move |column| column[row])
                .chain(effects.iter().map(member))
        });
        let n_columns = exposures.len() + effects.len();
        let design = prepare_design(
            row_major,
            rows[0],
            rows.len(),
            n_columns,
            row_weights.as_deref(),
            fit_intercept,
        )
        .and_then(|design| {
            design.ok_or_else(|| Error::Validation("singular or underdetermined design".into()))
        })
        .map_err(|err| match err {
            Error::Validation(message) => Error::Validation(format!(
                "neutralize OLS failed for time_key '{key}': {message} ({} rows, {} terms)",
                rows.len(),
                n_columns + usize::from(fit_intercept)
            )),
            other => other,
        })?;
        let y = targets(values, &rows);
        // Population scores are invariant to the positive response scale.
        // Only raw residuals need to be representable in original units.
        let fit = if standardize {
            at_row(rows[0], design.project_scaled_residuals(&y))?.0
        } else {
            at_row(rows[0], design.project_residuals(&y))?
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
    validate_output(&mut residual)?;
    if standardize {
        ResolvedCrossSectionalOp::Zscore.apply_partitions(&residual, &partitions)
    } else {
        Ok(residual)
    }
}

/// Transform two value columns per entity with a typed pairwise op.
///
/// For the rolling operations `window` spans trailing rows, including missing
/// rows. `min_periods` counts finite pairs within that window and cannot exceed
/// its length. Aggregates can emit at a missing current row when enough pairs
/// remain. Neither parameter counts calendar days. All three rolling statistics
/// need at least two complete pairs. Covariance uses the sample divisor n−1.
/// A constant side gives zero covariance and missing correlation. Beta is
/// missing for a constant regressor and zero for a constant response with a
/// varying regressor.
///
/// [`PairwiseOp::EwmaCorr`] weights the pairs by age with
/// `alpha = 2 / (span + 1)`, as the EWMA transforms of one column do, so a
/// RiskMetrics decay of 0.94 is span 32.3. It removes both means, which
/// RiskMetrics does not. Only a row with both values advances the average, and
/// only such a row gets a result. Zero dispersion on either side gives missing.
/// Two pairs with positive dispersion on both sides always give 1 or -1.
/// `min_periods` hides early estimates, by default until as many pairs as the
/// span, rounded up. For a forecast use `econ::dcc`.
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
/// * `op` - Typed pairwise statistic to calculate.
/// * `params` - Optional JSON parameters. Rolling operations read `window`
///   (default 1) and `min_periods` (default `window`). `ewma_corr` reads `span`
///   in pairs (required, at least 1) and `min_periods` (default `span`, rounded
///   up).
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
    let statistic: fn(&[f64], &[f64]) -> Result<Option<f64>> = match op {
        PairwiseOp::RollingCov => covariance,
        PairwiseOp::RollingCorr => correlation,
        PairwiseOp::RollingBeta => |y, x| simple_slope(x, y),
        PairwiseOp::EwmaCorr => return ewma_corr(values, other, entity, order, params),
    };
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
                output[idx] = at_row(idx, statistic(&left, &right))?;
            }
        }
    }
    validate_output(&mut output)?;
    Ok(output)
}

fn ewma_corr(
    values: &[Option<f64>],
    other: &[Option<f64>],
    entity: &[String],
    order: &[String],
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    let span = ewma_span(params)?;
    // A cast from f64 saturates, and no panel has that many pairs.
    let min_periods = usize_param(params, "min_periods", span.ceil() as usize)?;
    let mut output = vec![None; values.len()];
    let indices = sorted_indices(entity, order);
    for rows in entity_runs(entity, &indices) {
        let mut state: Option<EwmaCorrelation> = None;
        let mut pairs = 0;
        for &idx in rows {
            let (Some(x), Some(y)) = (finite(values[idx]), finite(other[idx])) else {
                continue;
            };
            let next = at_row(
                idx,
                match state {
                    Some(previous) => previous.update_with_span(x, y, span),
                    None => EwmaCorrelation::first(x, y),
                },
            )?;
            pairs += 1;
            if pairs >= min_periods {
                output[idx] = at_row(idx, next.checked_correlation())?;
            }
            state = Some(next);
        }
    }
    Ok(output)
}

/// Fit a regression on named factors over a trailing window, entity by entity.
///
/// Each row gets the equal-weighted OLS fit of its window: the last `window`
/// rows of its entity, missing ones included. The result has one column per
/// output, aligned to `values`:
///
/// * `intercept`, unless `fit_intercept` is `false`;
/// * `beta_<name>` for each factor, in the order given;
/// * `r_squared`, about the mean, or about zero without an intercept. It is
///   missing when the window's values do not vary, or without an intercept
///   when they are all zero;
/// * `residual`, the row's own value less its fitted value. The row is part of
///   its own fit.
///
/// A window with fewer than `min_periods` complete rows, fewer rows than
/// coefficients or collinear factors is missing in every column. That is
/// intentional and unlike [`neutralize`], which fails the call. The betas and
/// `r_squared` are also given at a row whose own data are missing, as long as
/// its window can be fitted; `residual` is not.
///
/// For one factor [`transform_timeseries_pairwise`] with
/// [`PairwiseOp::RollingBeta`] gives the same beta faster. For one series
/// without gaps, `econ::rolling_linear` adds standard errors.
///
/// # Arguments
///
/// * `values` - Row-aligned dependent observations, such as returns.
/// * `factors` - Named explanatory columns, each aligned to `values`. A name
///   must not be blank, `values` or repeated.
/// * `entity` - Row-aligned entity identifiers; a window does not cross
///   entities.
/// * `order` - Row-aligned sortable keys that establish rolling chronology.
///   Time order is lexicographic; use ISO-8601 for calendar chronology.
/// * `params` - Optional JSON controls: `window` in rows (default 1),
///   `min_periods` in complete rows (default `window`, and no larger) and
///   `fit_intercept` (default `true`).
///
/// # Errors
///
/// Returns a validation error when input lengths differ, a factor name is
/// blank, reserved or repeated, `factors` is empty with `fit_intercept = false`,
/// parameters are malformed, the design exceeds the [SVD workspace
/// bound](BoundedSvd::checked_elements), or an output cannot be represented
/// (the error names the row). Solver nonconvergence is a computation error.
pub fn rolling_regression(
    values: &[Option<f64>],
    factors: &[PanelTransformColumn],
    entity: &[String],
    order: &[String],
    params: Option<&Value>,
) -> Result<PanelTransformResult> {
    validate_lengths(
        values.len(),
        &[("entity", entity.len()), ("order", order.len())],
    )?;
    let mut names = BTreeSet::new();
    for factor in factors {
        check_name("factor", &factor.name, &mut names)?;
        validate_lengths(values.len(), &[(factor.name.as_str(), factor.values.len())])?;
    }
    reject_unknown_params(
        params,
        "rolling_regression",
        &["window", "min_periods", "fit_intercept"],
    )?;
    let (window, min_periods) = window_params(params)?;
    let fit_intercept = bool_param(params, "fit_intercept", true)?;
    if factors.is_empty() && !fit_intercept {
        return Err(Error::Validation(
            "rolling_regression needs at least one factor or fit_intercept=true".into(),
        ));
    }
    let exposures = factors
        .iter()
        .map(|factor| factor.values.as_slice())
        .collect::<Vec<_>>();
    let n_rows = values.len();
    let mut coefficients = vec![vec![None; n_rows]; factors.len() + usize::from(fit_intercept)];
    let mut r_squared = vec![None; n_rows];
    let mut residual = vec![None; n_rows];
    let indices = sorted_indices(entity, order);
    for entity_indices in entity_runs(entity, &indices) {
        for (idx, window_rows) in trailing_windows(entity_indices, window) {
            let rows = complete_rows(values, &exposures, window_rows);
            if rows.len() < min_periods {
                continue;
            }
            let row_major = rows
                .iter()
                .flat_map(|&row| exposures.iter().filter_map(move |column| column[row]));
            let Some(design) = prepare_design(
                row_major,
                idx,
                rows.len(),
                exposures.len(),
                None,
                fit_intercept,
            )?
            else {
                continue;
            };
            let targets = targets(values, &rows);
            let fit = at_row(idx, design.solve(&targets))?;
            for (column, &coefficient) in coefficients.iter_mut().zip(fit.coefficients()) {
                column[idx] = Some(coefficient);
            }
            r_squared[idx] = fit.r_squared();
            // The window ends at the current row, so its residual is the last.
            if rows.last() == Some(&idx) {
                residual[idx] = at_row(idx, design.project_residuals(&targets))?
                    .residuals
                    .last()
                    .copied();
            }
        }
    }
    let columns = fit_intercept
        .then(|| "intercept".to_string())
        .into_iter()
        .chain(factors.iter().map(|factor| format!("beta_{}", factor.name)))
        .chain(["r_squared".to_string(), "residual".to_string()])
        .zip(coefficients.into_iter().chain([r_squared, residual]))
        .map(|(name, values)| PanelTransformColumn { name, values })
        .collect();
    PanelTransformResult::new(columns)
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
                // Divide normalized significands so even the intermediate
                // quotient stays in range. Keep the division residual: a
                // near-flat cross-section amplifies the low bits of each
                // ratio when the common level is subtracted.
                let signal = ScaledFloat::new(sig);
                let risk = ScaledFloat::new(vol);
                let shift = signal.exponent() - risk.exponent();
                let q = signal.significand() / risk.significand();
                let rem = (-q).mul_add(risk.significand(), signal.significand());
                let ratio = ScaledFloat::normalize(q, shift);
                let correction = ScaledFloat::normalize(rem / risk.significand(), shift);
                if !ratio.is_zero() {
                    exponent = exponent.max(ratio.exponent());
                }
                ratios.push((ratio, correction));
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
        for (ratio, _) in &ratios {
            let x = ratio.at_exponent(exponent);
            lost_precision |= !ratio.is_zero() && x.abs() < f64::MIN_POSITIVE;
            sample.push(x);
        }
        if !lost_precision {
            let moments = fit(&rows, &sample)?;
            // Dispersion alone cannot certify the sign of a row at the
            // mean. Compare each coordinate in the original quotient scale.
            // A dyadic sum of already rounded quotients cannot recover it.
            let guard = ScaledFloat::new(64.0 * f64::EPSILON).at_exponent(moments.exponent());
            let inexact = ratios.iter().any(|(_, error)| !error.is_zero());
            if inexact {
                // Resolve ambiguity before refining a dyadic center. The
                // rounded ratios alone can have a deviation below binary64
                // even when the original ratios have a material difference.
                for (&row, &value) in rows.iter().zip(&sample) {
                    if at_row(row, moments.centered_scaled(value))?.abs() <= guard {
                        lost_precision = true;
                        break;
                    }
                }
            }
            if !lost_precision {
                lost_precision =
                    centered_scaled_deviations(&rows, &sample, &moments, &mut centered)?;
                if inexact && !lost_precision {
                    // Center the quotient errors in the same units as the
                    // deviations. Inside the guard only exact fractions can
                    // distinguish a zero deviation from a tiny position.
                    let scale = exponent + moments.exponent();
                    let errors = ratios.iter().map(|(_, error)| error.at_exponent(scale));
                    let mean_error =
                        at_row(rows[0], neumaier_sum(errors.clone()))? / rows.len() as f64;
                    for (d, error) in centered.iter_mut().zip(errors) {
                        *d += error - mean_error;
                    }
                }
            }
        }
        if lost_precision {
            pairs.clear();
            pairs.extend(
                rows.iter()
                    .filter_map(|&row| values[row].zip(volatility[row])),
            );
            assign_exact_weights(&rows, &pairs, &mut output)?;
        } else {
            assign_weights(&rows, &centered, &mut output)?;
        }
    }
    validate_output(&mut output)?;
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
    exposures: &[impl AsRef<[Option<f64>]>],
    indices: &[usize],
) -> Vec<usize> {
    let complete = |idx: usize| {
        finite(values[idx]).is_some()
            && exposures
                .iter()
                .all(|column| finite(column.as_ref()[idx]).is_some())
    };
    indices
        .iter()
        .copied()
        .filter(|&idx| complete(idx))
        .collect()
}

/// Finite observations at complete `rows`.
fn targets(values: &[Option<f64>], rows: &[usize]) -> Vec<f64> {
    rows.iter().filter_map(|&row| finite(values[row])).collect()
}

/// Factor a row-major design. `None` means that it is singular or has fewer
/// rows than terms.
fn prepare_design(
    row_major: impl Iterator<Item = f64>,
    row: usize,
    n_rows: usize,
    n_columns: usize,
    weights: Option<&[f64]>,
    fit_intercept: bool,
) -> Result<Option<PreparedDesign>> {
    let terms = n_columns + usize::from(fit_intercept);
    if n_rows < terms {
        return Ok(None);
    }
    // Check the solver budget before expanding group labels to dense columns.
    // Exceeding it fails the request, even for a rolling fit. Only singular
    // designs can fail validation after filtering and this size check.
    BoundedSvd::checked_elements(n_rows, terms)?;
    let row_major = row_major.collect::<Vec<_>>();
    let options = DesignOptions {
        intercept: fit_intercept,
        rank_policy: DesignRankPolicy::ExplicitInterceptMaxDim,
        allow_saturated: true,
    };
    match PreparedDesign::new(&row_major, n_rows, n_columns, weights, options) {
        Ok(design) => Ok(Some(design)),
        Err(Error::Validation(_)) => Ok(None),
        Err(Error::Computation(message)) => Err(Error::Validation(format!(
            "unrepresentable design at row {row}: {message}"
        ))),
        Err(err) => Err(err),
    }
}
