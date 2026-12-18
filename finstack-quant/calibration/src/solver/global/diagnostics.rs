//! Input validation, bound clamping, and post-fit Jacobian/condition diagnostics.

use super::super::traits::GlobalSolveTarget;
use crate::CalibrationConfig;
use crate::report::{CalibrationDiagnostics, DiagnosticUnavailableReason, QuoteQuality};
use finstack_quant_core::Result;
use finstack_quant_core::math::linalg::{SvdConditioning, condition_weighted_matrix};
use finstack_quant_core::math::solver_multi::{
    FiniteDiffError, FiniteDiffStencil, fornberg_three_point_derivative, one_sided_derivative,
    plan_finite_diff_stencil,
};
use std::cell::RefCell;

pub(super) fn validate_global_inputs(
    times: &[f64],
    initials: &[f64],
    n_residuals: usize,
) -> Result<()> {
    if times.len() != initials.len() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Global solve requires times.len() == initials.len(); got {} vs {}.",
                times.len(),
                initials.len()
            ),
            category: "global_solve".to_string(),
        });
    }

    if initials.is_empty() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Global fit requires at least one parameter; got n_params=0 and n_residuals={}.",
                n_residuals
            ),
            category: "global_solve".to_string(),
        });
    }

    if n_residuals < initials.len() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Global fit requires n_residuals >= n_params for a stable least-squares solve; got {} vs {}.",
                n_residuals,
                initials.len()
            ),
            category: "global_solve".to_string(),
        });
    }

    for (idx, &t) in times.iter().enumerate() {
        if !t.is_finite() || t < 0.0 {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Global solve requires non-negative finite times; got {} at index {}.",
                    t, idx
                ),
                category: "global_solve".to_string(),
            });
        }
    }

    for (idx, &init) in initials.iter().enumerate() {
        if !init.is_finite() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Global solve requires finite initial guesses; got {} at index {}.",
                    init, idx
                ),
                category: "global_solve".to_string(),
            });
        }
    }

    for idx in 1..times.len() {
        let prev = times[idx - 1];
        let next = times[idx];
        if next <= prev {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Global solve requires strictly increasing times; indices {} -> {} have values {} -> {}.",
                    idx - 1,
                    idx,
                    prev,
                    next
                ),
                category: "global_solve".to_string(),
            });
        }
    }

    Ok(())
}

#[derive(Debug, Default)]
pub(super) struct EvalDiagnostics {
    pub(super) invalid_eval_count: usize,
    pub(super) first_invalid_eval: Option<String>,
}

pub(super) fn record_eval_error(
    store: &RefCell<EvalDiagnostics>,
    eval_idx: usize,
    stage: &str,
    params: &[f64],
    detail: &str,
) {
    let mut diag = store.borrow_mut();
    diag.invalid_eval_count += 1;
    if diag.first_invalid_eval.is_some() {
        return;
    }
    let (min_param, max_param) = param_range(params);
    diag.first_invalid_eval = Some(format!(
        "Global fit {stage} failed at eval #{eval_idx} (param_range=[{min:.4e}, {max:.4e}]): {detail}",
        stage = stage,
        eval_idx = eval_idx,
        min = min_param,
        max = max_param,
        detail = detail
    ));
}

pub(super) fn validate_parameter_bounds(
    initials: &[f64],
    lower: &Option<Vec<f64>>,
    upper: &Option<Vec<f64>>,
) -> Result<()> {
    let expected = initials.len();
    for (name, bounds) in [("lower", lower), ("upper", upper)] {
        if let Some(values) = bounds {
            if values.len() != expected {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "global solver {name} bounds length {} does not match parameter count {expected}",
                    values.len()
                )));
            }
            if let Some((index, value)) = values
                .iter()
                .enumerate()
                .find(|(_, value)| !value.is_finite())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "global solver {name} bound at index {index} must be finite, got {value}"
                )));
            }
        }
    }
    if let (Some(lower), Some(upper)) = (lower, upper)
        && let Some(index) = lower
            .iter()
            .zip(upper)
            .position(|(lower, upper)| lower > upper)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "global solver bounds are inverted at index {index}: lower={} > upper={}",
            lower[index], upper[index]
        )));
    }
    Ok(())
}

/// Inward offset applied when clamping solver parameters to bounds.
///
/// Keeps parameters strictly interior to the feasible region so that
/// finite-difference Jacobian perturbations (typically ~1e-7) do not land
/// exactly on the boundary, which would create a flat gradient plateau.
pub(super) const BOUND_INWARD_EPS: f64 = 1e-8;

/// Clamp `params` to representable points within the original bounds and return
/// the number of parameters that were actually clamped.
pub(super) fn clamp_to_bounds(
    params: &[f64],
    lb: &Option<Vec<f64>>,
    ub: &Option<Vec<f64>>,
    out: &mut Vec<f64>,
) -> usize {
    out.clear();
    out.reserve(params.len());
    let mut clamped = 0usize;
    for (i, &p) in params.iter().enumerate() {
        let lower_bound = lb.as_ref().map(|values| values[i]);
        let upper_bound = ub.as_ref().map(|values| values[i]);
        let value = match (lower_bound, upper_bound) {
            (Some(lower), Some(upper)) if lower.to_bits() == upper.to_bits() => lower,
            (Some(lower), Some(upper)) => {
                let width = upper - lower;
                let inward = BOUND_INWARD_EPS.min(0.25 * width);
                let interior_lower = (lower + inward).clamp(lower, upper);
                let interior_upper = (upper - inward).clamp(lower, upper);
                if interior_lower <= interior_upper {
                    p.clamp(interior_lower, interior_upper)
                } else {
                    // The interval has no representable interior point at this
                    // scale. Preserve the inclusive original bounds.
                    p.clamp(lower, upper)
                }
            }
            (Some(lower), None) => {
                let candidate = lower + BOUND_INWARD_EPS;
                let minimum = if candidate.is_finite() && candidate >= lower {
                    candidate
                } else {
                    lower
                };
                p.max(minimum).max(lower)
            }
            (None, Some(upper)) => {
                let candidate = upper - BOUND_INWARD_EPS;
                let maximum = if candidate.is_finite() && candidate <= upper {
                    candidate
                } else {
                    upper
                };
                p.min(maximum).min(upper)
            }
            (None, None) => p,
        };
        if value.to_bits() != p.to_bits() {
            clamped += 1;
        }
        out.push(value);
    }
    clamped
}

/// Return a comma-separated string naming the `k` quotes with the largest
/// absolute residuals, formatted as `"<key>=±<resid>"`. Used to make
/// calibration failure messages actionable without requiring the user to
/// re-run with `compute_diagnostics=true`.
pub(super) fn top_k_worst_fits<T>(
    target: &T,
    quotes: &[T::Quote],
    residuals: &[f64],
    k: usize,
) -> String
where
    T: GlobalSolveTarget,
{
    let mut indexed: Vec<(usize, f64)> = residuals
        .iter()
        .enumerate()
        .map(|(i, r)| (i, r.abs()))
        .collect();
    indexed.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    indexed
        .into_iter()
        .take(k)
        .filter_map(|(i, mag)| {
            quotes
                .get(i)
                .map(|q| format!("{}={:.2e}", target.residual_key(q, i), mag))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn param_range(params: &[f64]) -> (f64, f64) {
    if params.is_empty() {
        return (0.0, 0.0);
    }
    let mut min_val = f64::INFINITY;
    let mut max_val = f64::NEG_INFINITY;
    for &p in params {
        if p.is_finite() {
            if p < min_val {
                min_val = p;
            }
            if p > max_val {
                max_val = p;
            }
        }
    }
    if !min_val.is_finite() || !max_val.is_finite() {
        (0.0, 0.0)
    } else {
        (min_val, max_val)
    }
}

/// Direct SVD conditioning summary for a weighted Jacobian matrix `diag(weight_scales) * J`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct JacobianConditioning {
    pub(crate) condition_number: Option<f64>,
    pub(crate) numerical_rank: Option<usize>,
    pub(crate) unavailable_reason: Option<DiagnosticUnavailableReason>,
}

/// Inputs for post-fit global calibration diagnostics.
pub(super) struct GlobalDiagnosticsInput<'a, T: GlobalSolveTarget> {
    pub(super) target: &'a T,
    pub(super) active_quotes: &'a [T::Quote],
    pub(super) times: &'a [f64],
    pub(super) solved_params: &'a [f64],
    pub(super) resid_values: &'a [f64],
    pub(super) weight_scales: &'a [f64],
    pub(super) lower_bounds: Option<&'a [f64]>,
    pub(super) upper_bounds: Option<&'a [f64]>,
    pub(super) config: &'a CalibrationConfig,
}

/// Compute post-fit global calibration diagnostics on the final calibrated artifact.
///
/// Builds the unweighted finite-difference Jacobian using `build_curve_final_from_params`,
/// represented-step Fornberg central differences, and boundary-prequalified one-sided
/// differences, preserving independently valid columns and signed dominant sensitivities.
pub(super) fn compute_global_diagnostics<T>(
    input: GlobalDiagnosticsInput<'_, T>,
) -> CalibrationDiagnostics
where
    T: GlobalSolveTarget,
{
    let GlobalDiagnosticsInput {
        target,
        active_quotes,
        times,
        solved_params,
        resid_values,
        weight_scales,
        lower_bounds,
        upper_bounds,
        config,
    } = input;

    let n_residuals = resid_values.len();
    let n_params = solved_params.len();
    let bump_h = super::super::bracketing::diagnostics_bump_h(config);

    let free_cols: Vec<bool> = (0..n_params)
        .map(|j| {
            let lb = lower_bounds.and_then(|b| b.get(j).copied());
            let ub = upper_bounds.and_then(|b| b.get(j).copied());
            !matches!((lb, ub), (Some(l), Some(u)) if l >= u)
        })
        .collect();

    let mut jacobian: Vec<Vec<Option<f64>>> = vec![vec![None; n_params]; n_residuals];
    let mut col_reasons: Vec<Option<DiagnosticUnavailableReason>> = vec![None; n_params];

    let mut bumped = solved_params.to_vec();
    let mut resid_up = vec![0.0; n_residuals];
    let mut resid_dn = vec![0.0; n_residuals];

    for j in 0..n_params {
        let lb = lower_bounds.and_then(|b| b.get(j).copied());
        let ub = upper_bounds.and_then(|b| b.get(j).copied());

        match plan_finite_diff_stencil(solved_params[j], bump_h, lb, ub) {
            Ok(FiniteDiffStencil::Central {
                x_minus,
                x_plus,
                span_minus,
                span_plus,
            }) => {
                bumped[j] = x_plus;
                let ok_up = target
                    .build_curve_final_from_params(times, &bumped)
                    .and_then(|c| target.calculate_residuals(&c, active_quotes, &mut resid_up))
                    .is_ok();

                bumped[j] = x_minus;
                let ok_dn = target
                    .build_curve_final_from_params(times, &bumped)
                    .and_then(|c| target.calculate_residuals(&c, active_quotes, &mut resid_dn))
                    .is_ok();

                bumped[j] = solved_params[j];

                if ok_up && ok_dn {
                    for i in 0..n_residuals {
                        match fornberg_three_point_derivative(
                            resid_dn[i],
                            resid_values[i],
                            resid_up[i],
                            span_minus,
                            span_plus,
                        ) {
                            Ok(deriv) => jacobian[i][j] = Some(deriv),
                            Err(FiniteDiffError::CollapsedStep) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::CollapsedStep);
                            }
                            Err(_) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::NumericalFailure);
                            }
                        }
                    }
                } else {
                    col_reasons[j] = Some(DiagnosticUnavailableReason::ProbeFailed);
                }
            }
            Ok(FiniteDiffStencil::Forward { x_plus, span }) => {
                bumped[j] = x_plus;
                let ok_up = target
                    .build_curve_final_from_params(times, &bumped)
                    .and_then(|c| target.calculate_residuals(&c, active_quotes, &mut resid_up))
                    .is_ok();
                bumped[j] = solved_params[j];

                if ok_up {
                    for i in 0..n_residuals {
                        match one_sided_derivative(resid_values[i], resid_up[i], span) {
                            Ok(deriv) => jacobian[i][j] = Some(deriv),
                            Err(FiniteDiffError::CollapsedStep) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::CollapsedStep);
                            }
                            Err(_) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::NumericalFailure);
                            }
                        }
                    }
                } else {
                    col_reasons[j] = Some(DiagnosticUnavailableReason::ProbeFailed);
                }
            }
            Ok(FiniteDiffStencil::Backward { x_minus, span }) => {
                bumped[j] = x_minus;
                let ok_dn = target
                    .build_curve_final_from_params(times, &bumped)
                    .and_then(|c| target.calculate_residuals(&c, active_quotes, &mut resid_dn))
                    .is_ok();
                bumped[j] = solved_params[j];

                if ok_dn {
                    for i in 0..n_residuals {
                        match one_sided_derivative(resid_values[i], resid_dn[i], -span) {
                            Ok(deriv) => jacobian[i][j] = Some(deriv),
                            Err(FiniteDiffError::CollapsedStep) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::CollapsedStep);
                            }
                            Err(_) => {
                                col_reasons[j]
                                    .get_or_insert(DiagnosticUnavailableReason::NumericalFailure);
                            }
                        }
                    }
                } else {
                    col_reasons[j] = Some(DiagnosticUnavailableReason::ProbeFailed);
                }
            }
            Err(FiniteDiffError::CollapsedStep) => {
                col_reasons[j] = Some(DiagnosticUnavailableReason::CollapsedStep);
            }
            Err(_) => {
                col_reasons[j] = Some(DiagnosticUnavailableReason::NumericalFailure);
            }
        }
    }

    let mut per_quote = Vec::with_capacity(n_residuals);
    for (i, (&resid, quote)) in resid_values.iter().zip(active_quotes.iter()).enumerate() {
        let (sensitivity, sensitivity_unavailable_reason) =
            summarize_row_sensitivity(&jacobian[i], &free_cols, &col_reasons);

        per_quote.push(QuoteQuality {
            quote_label: target.residual_key(quote, i),
            quote_value: target.quote_value(quote),
            residual: resid,
            sensitivity,
            sensitivity_unavailable_reason,
        });
    }

    let conditioning = compute_jacobian_conditioning(&jacobian, &free_cols, weight_scales, None);

    CalibrationDiagnostics {
        per_quote,
        condition_number: conditioning.condition_number,
        numerical_rank: conditioning.numerical_rank,
        conditioning_unavailable_reason: conditioning.unavailable_reason,
        jacobian: Some(jacobian),
        ..CalibrationDiagnostics::from_residuals(resid_values)
    }
}

fn summarize_row_sensitivity(
    row: &[Option<f64>],
    free_cols: &[bool],
    col_reasons: &[Option<DiagnosticUnavailableReason>],
) -> (Option<f64>, Option<DiagnosticUnavailableReason>) {
    if row.is_empty() {
        return (None, Some(DiagnosticUnavailableReason::NotComputed));
    }

    let inspect_free_only = free_cols.iter().any(|&is_free| is_free);
    let mut best: Option<f64> = None;
    let mut any_present = false;
    let mut missing_reason: Option<DiagnosticUnavailableReason> = None;
    let mut any_missing = false;

    for (j, (&entry, &is_free)) in row.iter().zip(free_cols.iter()).enumerate() {
        if inspect_free_only && !is_free {
            continue;
        }
        match entry {
            Some(val) if val.is_finite() => {
                any_present = true;
                best = Some(match best {
                    None => val,
                    Some(prev) if val.abs() > prev.abs() => val,
                    Some(prev) => prev,
                });
            }
            Some(_) => {
                any_missing = true;
                missing_reason = Some(DiagnosticUnavailableReason::NumericalFailure);
            }
            None => {
                any_missing = true;
                let reason =
                    col_reasons[j].unwrap_or(DiagnosticUnavailableReason::NumericalFailure);
                missing_reason = Some(match missing_reason {
                    None => reason,
                    Some(prev) if prev == reason => prev,
                    Some(_) => DiagnosticUnavailableReason::IncompleteProbes,
                });
            }
        }
    }

    if any_missing {
        let reason = if any_present {
            DiagnosticUnavailableReason::IncompleteProbes
        } else {
            missing_reason.unwrap_or(DiagnosticUnavailableReason::NotComputed)
        };
        (None, Some(reason))
    } else {
        (best, None)
    }
}

/// Compute 2-norm conditioning and numerical rank of a dense Jacobian `J` weighted by `weight_scales`.
pub(crate) fn compute_dense_jacobian_conditioning(
    jacobian: &[Vec<f64>],
    n_params: usize,
    weight_scales: &[f64],
    relative_cutoff: Option<f64>,
) -> JacobianConditioning {
    let free_cols = vec![true; n_params];
    let opt_jac: Vec<Vec<Option<f64>>> = jacobian
        .iter()
        .map(|row| row.iter().map(|&v| Some(v)).collect())
        .collect();
    compute_jacobian_conditioning(&opt_jac, &free_cols, weight_scales, relative_cutoff)
}

/// Compute direct SVD conditioning of the active weighted Jacobian `diag(weight_scales) * J`.
///
/// Filters to rows with strictly positive `weight_scales` and parameters marked free in
/// `free_cols`, delegates to Core's exponent-separated [`condition_weighted_matrix`], and
/// maps the result without ever forming `Jᵀ W J`.
pub(crate) fn compute_jacobian_conditioning(
    jacobian: &[Vec<Option<f64>>],
    free_cols: &[bool],
    weight_scales: &[f64],
    relative_cutoff: Option<f64>,
) -> JacobianConditioning {
    let unavailable = |reason| JacobianConditioning {
        condition_number: None,
        numerical_rank: None,
        unavailable_reason: Some(reason),
    };

    let n_params = free_cols.len();
    if jacobian.is_empty()
        || jacobian.len() != weight_scales.len()
        || jacobian.iter().any(|row| row.len() != n_params)
        || weight_scales.iter().any(|w| !w.is_finite() || *w < 0.0)
    {
        return unavailable(DiagnosticUnavailableReason::NumericalFailure);
    }

    let active_cols: Vec<usize> = free_cols
        .iter()
        .enumerate()
        .filter_map(|(j, &is_free)| is_free.then_some(j))
        .collect();
    let active_rows: Vec<usize> = weight_scales
        .iter()
        .enumerate()
        .filter_map(|(i, &w)| (w > 0.0).then_some(i))
        .collect();

    if active_cols.is_empty() || active_rows.len() < active_cols.len() {
        return unavailable(DiagnosticUnavailableReason::Underdetermined);
    }

    let mut sub_rows = Vec::with_capacity(active_rows.len());
    let mut sub_weights = Vec::with_capacity(active_rows.len());
    for &i in &active_rows {
        let mut row_vals = Vec::with_capacity(active_cols.len());
        for &j in &active_cols {
            let Some(val) = jacobian[i][j] else {
                return unavailable(DiagnosticUnavailableReason::IncompleteProbes);
            };
            if !val.is_finite() {
                return unavailable(DiagnosticUnavailableReason::NumericalFailure);
            }
            row_vals.push(val);
        }
        sub_rows.push(row_vals);
        sub_weights.push(weight_scales[i]);
    }

    let cutoff = match relative_cutoff {
        Some(c) if c.is_finite() && c > 0.0 && c < 1.0 => c,
        Some(_) => return unavailable(DiagnosticUnavailableReason::NumericalFailure),
        None => 8.0 * f64::EPSILON * active_rows.len().max(active_cols.len()) as f64,
    };
    if !cutoff.is_finite() || cutoff <= 0.0 || cutoff >= 1.0 {
        return unavailable(DiagnosticUnavailableReason::NumericalFailure);
    }

    match condition_weighted_matrix(&sub_rows, &sub_weights, cutoff) {
        Ok(SvdConditioning::FullRank {
            condition_number,
            rank,
            ..
        }) => JacobianConditioning {
            condition_number: Some(condition_number),
            numerical_rank: Some(rank),
            unavailable_reason: None,
        },
        Ok(SvdConditioning::RankDeficient { rank, .. }) => JacobianConditioning {
            condition_number: None,
            numerical_rank: Some(rank),
            unavailable_reason: Some(DiagnosticUnavailableReason::RankDeficient),
        },
        Ok(SvdConditioning::ZeroMatrix) => JacobianConditioning {
            condition_number: None,
            numerical_rank: Some(0),
            unavailable_reason: Some(DiagnosticUnavailableReason::ZeroMatrix),
        },
        Ok(SvdConditioning::Underdetermined { .. }) => {
            unavailable(DiagnosticUnavailableReason::Underdetermined)
        }
        Err(_) => unavailable(DiagnosticUnavailableReason::NumericalFailure),
    }
}
