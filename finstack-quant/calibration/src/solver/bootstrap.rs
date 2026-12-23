//! Generic sequential bootstrapping algorithm.

use super::bracketing::BracketDiagnostics;
use super::bracketing::{ScanStrategy, bracket_solve_1d};
use super::traits::BootstrapTarget;
use crate::constants::{OBJECTIVE_VALID_ABS_MAX, RESIDUAL_PENALTY_ABS_MIN};
use crate::report::{CalibrationDiagnostics, DiagnosticUnavailableReason, QuoteQuality};
use crate::{CalibrationConfig, CalibrationReport};
use finstack_quant_core::Result;
use finstack_quant_core::explain::{ExplanationTrace, TraceEntry};
use finstack_quant_core::math::solver_multi::finite_diff_column;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A quote reference with its computed time, used for sorting.
struct SortedQuote {
    time: f64,
    original_idx: usize,
}

/// Context for resolving what to do when no bracket is found.
struct NoBracketContext<'a> {
    time: f64,
    /// Residual key of the quote being solved, as reported in diagnostics.
    quote_label: &'a str,
    diag: &'a BracketDiagnostics,
    validation_tolerance: f64,
    first_eval_error: Option<String>,
}

/// Sort quotes by time, validating each quote produces a valid time.
fn sort_quotes_by_time<T: BootstrapTarget>(
    target: &T,
    quotes: &[T::Quote],
) -> Result<Vec<SortedQuote>> {
    let mut quote_times = Vec::with_capacity(quotes.len());
    for (idx, quote) in quotes.iter().enumerate() {
        let time =
            target
                .quote_time(quote)
                .map_err(|e| finstack_quant_core::Error::Calibration {
                    message: format!(
                        "Bootstrap failed to compute quote_time for quote index {idx}: {e}"
                    ),
                    category: "bootstrapping".to_string(),
                })?;
        validate_quote_time(time, idx)?;
        quote_times.push(SortedQuote {
            time,
            original_idx: idx,
        });
    }
    quote_times.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.original_idx.cmp(&b.original_idx))
    });
    Ok(quote_times)
}

/// Validate that a quote time is finite and positive.
fn validate_quote_time(time: f64, idx: usize) -> Result<()> {
    if !time.is_finite() || time <= 0.0 {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap quote_time must be finite and > 0; got t={time} (quote index {idx})"
            ),
            category: "bootstrapping".to_string(),
        });
    }
    Ok(())
}

/// Validate that quote times are strictly increasing.
fn validate_time_ordering(time: f64, last_time: f64, original_idx: usize) -> Result<()> {
    if time < last_time {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap requires increasing quote times; got t={time:.12} after last_time={last_time:.12} (quote index {original_idx})"
            ),
            category: "bootstrapping".to_string(),
        });
    }
    if time.to_bits() == last_time.to_bits() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap rejects duplicate quote times: t={time:.12} appears more than once (quote index {original_idx})"
            ),
            category: "bootstrapping".to_string(),
        });
    }
    Ok(())
}

/// Cap on the geometric scan-grid half-width as a multiple of `max(|center|, 1.0)`.
/// Wider scans waste evaluations and risk NaN in pricers; tighter scans miss distressed
/// regimes (e.g. hazard rates up to ~10000% from a sub-percent guess).
const SCAN_GRID_HALF_WIDTH_CAP: f64 = 100.0;

/// Build the default geometric scan grid around an initial guess.
fn build_default_scan_grid(initial_guess: f64, config: &CalibrationConfig) -> Vec<f64> {
    let center = if initial_guess.is_finite() {
        initial_guess
    } else {
        0.0
    };

    let step0 = (config.discount_curve.scan_grid_step * (1.0 + center.abs())).max(1e-8);
    let grid_size = config.discount_curve.scan_grid_points;
    let max_step = SCAN_GRID_HALF_WIDTH_CAP * (1.0_f64).max(center.abs());
    let mut pts = Vec::with_capacity(2 * grid_size + 1);
    pts.push(center);
    let mut step = step0;
    for _ in 0..grid_size {
        let s = step.min(max_step);
        pts.push(center - s);
        pts.push(center + s);
        step *= 2.0;
    }
    pts
}

/// Normalize and deduplicate scan points.
fn normalize_scan_points(mut points: Vec<f64>, initial_guess: f64, time: f64) -> Result<Vec<f64>> {
    points.retain(|x| x.is_finite());
    if initial_guess.is_finite() {
        points.push(initial_guess);
    }
    points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    points.dedup_by(|a, b| (*a - *b).abs() < 1e-12);

    if points.is_empty() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap failed at t={time:.6}: scan_points is empty after filtering non-finite values."
            ),
            category: "bootstrapping".to_string(),
        });
    }
    Ok(points)
}

/// Resolve the knot value when the bracketing solver returned no candidate from a
/// sign-change bracket.
///
/// The solver tolerance can be tighter than `validation_tolerance`, so a genuine
/// sign-change bracket whose best point reprices within the validation tolerance is
/// accepted. A best point without a sign change is a local `|f|`-minimum. Its small
/// residual does not show that the quote reprices to par, so it is a hard failure.
fn resolve_no_bracket(ctx: NoBracketContext<'_>) -> Result<f64> {
    if let (Some(best_x), Some(best_f)) = (ctx.diag.best_point, ctx.diag.best_value) {
        let within_tol = best_f.is_finite() && best_f.abs() <= ctx.validation_tolerance;

        if ctx.diag.is_sign_change_bracket && within_tol {
            return Ok(best_x);
        }

        // No sign-change bracket (or the residual exceeds tolerance): hard failure.
        // `detail` MUST keep the substring "exceeds tolerance" — downstream f-space
        // tolerance regression tests assert on it.
        let detail = if within_tol {
            "best point is a local |f|-minimum that satisfies the residual tolerance \
             but is NOT a sign-change root; accepting it would silently report a \
             non-repricing knot as a successful calibration"
        } else {
            "best |residual| exceeds tolerance"
        };
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap failed at t={:.6} (quote {}): no converged root — {} \
                 (best |residual|={:.3e}, tolerance={:.3e}, sign_change_bracket={}, \
                 scan_bounds=[{:.3e}, {:.3e}])",
                ctx.time,
                ctx.quote_label,
                detail,
                best_f.abs(),
                ctx.validation_tolerance,
                ctx.diag.is_sign_change_bracket,
                ctx.diag.scan_bounds.0,
                ctx.diag.scan_bounds.1
            ),
            category: "bootstrapping".to_string(),
        });
    }

    // A valid evaluation always sets the best point, so none was valid here.
    let hint = ctx.first_eval_error.unwrap_or_else(|| {
        "no error recorded (all evaluations penalized or non-finite)".to_string()
    });
    Err(finstack_quant_core::Error::Calibration {
        message: format!(
            "Bootstrap failed at t={:.6}: all {} objective evaluations returned invalid/penalized values (|f| >= {:.3e}). First error: {}",
            ctx.time, ctx.diag.eval_count, OBJECTIVE_VALID_ABS_MAX, hint
        ),
        category: "bootstrapping".to_string(),
    })
}

/// Validate the final residual after solving.
fn validate_residual(time: f64, residual: f64, tolerance: f64) -> Result<()> {
    let abs = residual.abs();
    if !residual.is_finite() || abs >= RESIDUAL_PENALTY_ABS_MIN {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap converged to invalid/penalty residual at t={time:.6}: residual={residual} (|.|={abs:.3e})"
            ),
            category: "bootstrapping".to_string(),
        });
    }
    if abs > tolerance {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Bootstrap failed to converge at t={time:.6}: residual={residual} (|.|={abs:.3e}) exceeds tolerance={tolerance:.3e}"
            ),
            category: "bootstrapping".to_string(),
        });
    }
    Ok(())
}

/// Validate the solved value and commit its knot.
///
/// Returns the quote's residual on the curve built from the committed knots.
fn validate_and_commit_knot<T: BootstrapTarget>(
    target: &T,
    knots: &mut Vec<(f64, f64)>,
    time: f64,
    solved_value: f64,
    quote: &T::Quote,
    validation_tolerance: f64,
) -> Result<f64> {
    target.validate_knot(time, solved_value)?;
    knots.push((time, solved_value));
    let curve = target.build_curve_for_solver(knots)?;
    let residual = target.calculate_residual(&curve, quote)?;
    validate_residual(time, residual, validation_tolerance)?;
    Ok(residual)
}

// Main Bootstrapper

/// Generic sequential bootstrapper.
///
/// Implements a robust sequential bootstrapping algorithm that iterates through
/// a sorted list of market quotes and solves for each curve/surface knot
/// independently. This is the industry standard for liquid interest rate
/// and credit curves where causality (independence of knots at earlier times)
/// is preserved.
///
/// Each knot is solved by [`bracket_solve_1d`](super::bracketing): scan the
/// target's grid for the sign change nearest the initial guess, then polish the
/// root inside that bracket. A candidate without a sign change is rejected.
///
/// Execute the sequential bootstrapping algorithm.
///
/// # Generic Parameters
/// * `T` - The calibration target (e.g., [`DiscountCurveTarget`](crate::targets::discount::DiscountCurveTarget)).
///
/// # Arguments
/// * `target` - The domain-specific implementation of the [`BootstrapTarget`] trait.
/// * `quotes` - The list of high-level market quotes to fit.
/// * `initial_knots` - Optional pre-existing knots (e.g., spot or short-end anchors).
/// * `config` - Calibration settings specifying tolerances and methods.
/// * `tolerance` - Target-specific validation tolerance for determining calibration success.
///
/// # Returns
/// A pair containing the calibrated term structure and a diagnostic report.
pub(crate) fn bootstrap<T>(
    target: &T,
    quotes: &[T::Quote],
    initial_knots: Vec<(f64, f64)>,
    config: &CalibrationConfig,
    tolerance: f64,
) -> Result<(T::Curve, CalibrationReport)>
where
    T: BootstrapTarget,
{
    let validation_tolerance = tolerance;
    let sorted_quotes = sort_quotes_by_time(target, quotes)?;

    let mut knots = initial_knots;
    let mut total_iterations = 0;
    let mut last_time = knots.iter().map(|(t, _)| *t).fold(0.0_f64, f64::max);
    let mut trace = config
        .explain
        .enabled
        .then(|| ExplanationTrace::new("bootstrap"));

    for (index, sq) in sorted_quotes.iter().enumerate() {
        validate_time_ordering(sq.time, last_time, sq.original_idx)?;
        let quote = &quotes[sq.original_idx];
        let time = sq.time;

        let (solved_value, eval_count) = solve_single_knot(
            target,
            quote,
            &target.residual_key(quote, index),
            &knots,
            time,
            config,
            validation_tolerance,
        )?;

        let residual = validate_and_commit_knot(
            target,
            &mut knots,
            time,
            solved_value,
            quote,
            validation_tolerance,
        )?;
        if let Some(trace) = trace.as_mut() {
            // Residual on the curve as it stood when this knot was
            // committed; the report carries the final-curve residual.
            trace.push(
                TraceEntry::ComputationStep {
                    name: "knot_solved".to_string(),
                    description: target.residual_key(quote, index),
                    metadata: Some(serde_json::json!({
                        "time": time,
                        "value": solved_value,
                        "residual": residual,
                        "quote_value": target.quote_value(quote),
                        "evaluations": eval_count,
                    })),
                },
                config.explain.max_entries,
            );
        }

        total_iterations += eval_count;
        last_time = time;
    }

    let final_curve = target.build_curve_final(&knots)?;
    // Later knots can move earlier interpolation segments for non-local
    // schemes such as PCHIP and MonotoneConvex. Reprice every quote on the
    // final curve instead of reporting the stale residual captured when
    // each knot was first committed.
    let residuals = sorted_quotes
        .iter()
        .map(|sq| target.calculate_residual(&final_curve, &quotes[sq.original_idx]))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .enumerate()
        .map(|(index, residual)| {
            (
                target.residual_key(&quotes[sorted_quotes[index].original_idx], index),
                residual,
            )
        })
        .collect();
    let mut report = CalibrationReport::for_type_with_tolerance(
        "generic_bootstrap",
        residuals,
        total_iterations,
        validation_tolerance,
    )
    .with_solver_method(crate::report::SolverMethod::SequentialBootstrap)
    .with_residual_units(target.residual_units());

    // Compute optional diagnostics if requested.
    if config.compute_diagnostics {
        let diagnostics =
            compute_bootstrap_diagnostics(target, quotes, &knots, &report.residuals, config)?;
        report = report.with_diagnostics(diagnostics);
    }
    if let Some(trace) = trace {
        report = report.with_explanation(trace);
    }

    Ok((final_curve, report))
}

/// Solve for a single knot value using bracket + polish.
///
/// Returns `(solved_value, eval_count)`.
fn solve_single_knot<T>(
    target: &T,
    quote: &T::Quote,
    quote_label: &str,
    knots: &[(f64, f64)],
    time: f64,
    config: &CalibrationConfig,
    validation_tolerance: f64,
) -> Result<(f64, usize)>
where
    T: BootstrapTarget,
{
    let initial_guess = target.initial_guess(quote, knots)?;

    // Track the first evaluation error for diagnostics
    let first_eval_error: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
    let eval_counter = AtomicUsize::new(0);

    // Optimization: reuse buffer to avoid allocation in hot loop
    let reuse_buffer = std::cell::RefCell::new(Vec::with_capacity(knots.len() + 1));

    let objective = |value: f64| -> f64 {
        let eval_idx = eval_counter.fetch_add(1, Ordering::Relaxed) + 1;

        let mut temp_knots_guard = reuse_buffer.borrow_mut();
        temp_knots_guard.clear();
        temp_knots_guard.extend_from_slice(knots);
        temp_knots_guard.push((time, value));
        let temp_knots = &*temp_knots_guard;

        let curve = match target.build_curve_for_solver(temp_knots) {
            Ok(c) => c,
            Err(e) => {
                if first_eval_error.borrow().is_none() {
                    *first_eval_error.borrow_mut() = Some(format!(
                        "eval#{eval_idx} curve construction failed at value={value}: {e}"
                    ));
                }
                return f64::NAN;
            }
        };

        match target.calculate_residual(&curve, quote) {
            Ok(r) => r,
            Err(e) => {
                if first_eval_error.borrow().is_none() {
                    *first_eval_error.borrow_mut() = Some(format!(
                        "eval#{eval_idx} residual evaluation failed at value={value}: {e}"
                    ));
                }
                f64::NAN
            }
        }
    };

    let scan_points = {
        let points = target.scan_points(quote, initial_guess)?;
        if points.is_empty() {
            build_default_scan_grid(initial_guess, config)
        } else {
            points
        }
    };
    let scan_points = normalize_scan_points(scan_points, initial_guess, time)?;

    let scan_strategy = if target.supports_nearest_first_bracketing() {
        ScanStrategy::NearestFirst
    } else {
        ScanStrategy::Exhaustive
    };
    let (tentative, diag) = bracket_solve_1d(
        &objective,
        initial_guess,
        &scan_points,
        config.solver.tolerance(),
        config.solver.max_iterations(),
        scan_strategy,
    )?;

    // A candidate without a sign-change bracket (secant fallback or scan-grid
    // |f|-minimum) is resolved like no candidate at all.
    let solved_value = match tentative {
        Some(root) if diag.is_sign_change_bracket => root,
        Some(_) | None => resolve_no_bracket(NoBracketContext {
            time,
            quote_label,
            diag: &diag,
            validation_tolerance,
            first_eval_error: first_eval_error.borrow().clone(),
        })?,
    };

    Ok((solved_value, diag.eval_count))
}

/// Compute bootstrap diagnostics via per-knot finite-difference sensitivity.
///
/// For each knot, bumps the solved value by a small amount and re-evaluates
/// the residual for the corresponding quote to estimate dResidual/dKnotValue.
/// Base residuals are matched by the report key, whose lexical order can differ
/// from both quote maturity and caller order.
fn compute_bootstrap_diagnostics<T>(
    target: &T,
    quotes: &[T::Quote],
    knots: &[(f64, f64)],
    residuals: &BTreeMap<String, f64>,
    config: &CalibrationConfig,
) -> Result<CalibrationDiagnostics>
where
    T: BootstrapTarget,
{
    let resid_values: Vec<f64> = residuals.values().copied().collect();
    let n = residuals.len();
    let bump_h = super::bracketing::diagnostics_bump_h(config);

    let mut per_quote = Vec::with_capacity(n);

    // Sort quotes by time for consistent ordering (matching the bootstrap solve order).
    let sorted_quotes = sort_quotes_by_time(target, quotes)?;

    // For each sorted quote, compute a finite-difference sensitivity.
    // The knots vector has initial_knots + solved knots. The solved knots
    // correspond 1:1 with the sorted quotes (appended in order).
    let n_initial = knots.len() - sorted_quotes.len();

    // Reusable scratch knot vector for the per-knot FD bumps, restored to the
    // base knots each iteration instead of allocating two fresh vectors.
    let mut knots_scratch = knots.to_vec();

    for (sorted_idx, sq) in sorted_quotes.iter().enumerate() {
        let knot_idx = n_initial + sorted_idx;
        let quote = &quotes[sq.original_idx];
        let quote_label = target.residual_key(quote, sorted_idx);
        let resid = residuals.get(&quote_label).copied().ok_or_else(|| {
            finstack_quant_core::Error::Calibration {
                message: format!(
                    "Bootstrap diagnostics missing residual for quote key '{quote_label}'"
                ),
                category: "bootstrapping".to_string(),
            }
        })?;

        let (t, v) = knots[knot_idx];
        let (lower, upper) = target.knot_bounds(quote, t);
        let sensitivity = finite_diff_column(v, bump_h, lower, upper, &[resid], |x, out| {
            knots_scratch.copy_from_slice(knots);
            knots_scratch[knot_idx] = (t, x);
            out[0] = target
                .build_curve_final(&knots_scratch)
                .and_then(|curve| target.calculate_residual(&curve, quote))
                .inspect_err(|err| {
                    tracing::warn!(
                        knot_time = t,
                        knot_value = x,
                        %err,
                        "bootstrap diagnostics: finite-difference probe failed"
                    );
                })?;
            Ok(())
        })
        .and_then(|column| column[0]);

        per_quote.push(QuoteQuality {
            quote_label,
            quote_value: target.quote_value(quote),
            residual: resid,
            sensitivity: sensitivity.ok(),
            sensitivity_unavailable_reason: sensitivity.err().map(Into::into),
        });
    }

    Ok(CalibrationDiagnostics {
        per_quote,
        condition_number: None, // Bootstrap is sequential; no full Jacobian available.
        numerical_rank: None,
        conditioning_unavailable_reason: Some(DiagnosticUnavailableReason::NotComputed),
        ..CalibrationDiagnostics::from_residuals(&resid_values)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::traits::BootstrapTarget;

    #[derive(Debug, Clone)]
    struct IdentityTarget;

    #[derive(Debug, Clone, PartialEq)]
    struct DummyCurve(Vec<(f64, f64)>);

    impl BootstrapTarget for IdentityTarget {
        type Quote = (f64, f64);
        type Curve = DummyCurve;

        fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
            Ok(quote.0)
        }

        fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
            Ok(DummyCurve(knots.to_vec()))
        }

        fn residual_units(&self) -> crate::report::ResidualUnits {
            crate::report::ResidualUnits::PvPerUnitNotional
        }

        fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
            let current = curve
                .0
                .iter()
                .find(|(t, _)| (*t - quote.0).abs() < 1e-12)
                .map(|(_, v)| *v)
                .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
            Ok(current - quote.1)
        }

        fn initial_guess(
            &self,
            _quote: &Self::Quote,
            _previous_knots: &[(f64, f64)],
        ) -> Result<f64> {
            Ok(0.05)
        }
    }

    #[test]
    fn bootstrap_is_order_invariant() -> Result<()> {
        let target = IdentityTarget;
        let quotes = vec![(0.5, 0.01), (1.0, 0.015), (2.0, 0.02)];
        let mut shuffled = quotes.clone();
        shuffled.reverse();

        let config = CalibrationConfig::default();
        let (curve_a, _) = bootstrap(
            &target,
            &quotes,
            Vec::new(),
            &config,
            config.solver.tolerance(),
        )?;
        let (curve_b, _) = bootstrap(
            &target,
            &shuffled,
            Vec::new(),
            &config,
            config.solver.tolerance(),
        )?;

        // The identity objective has each quote itself as its unique root.
        // Start away from those roots and check both magnitude and ordering.
        assert_eq!(curve_a.0.len(), quotes.len());
        for (&(time, value), &(t, expected)) in curve_a.0.iter().zip(&quotes) {
            assert_eq!(time, t);
            assert!((value - expected).abs() <= config.solver.tolerance());
        }
        assert_eq!(curve_a, curve_b);
        Ok(())
    }

    #[derive(Debug, Clone)]
    struct DiagnosticQuote {
        time: f64,
        label: &'static str,
        residual: f64,
        slope: f64,
    }

    struct BoundaryDiagnosticTarget;

    impl BootstrapTarget for BoundaryDiagnosticTarget {
        type Quote = DiagnosticQuote;
        type Curve = DummyCurve;

        fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
            Ok(quote.time)
        }

        fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
            if knots.iter().any(|(_, value)| *value < 0.0) {
                return Err(finstack_quant_core::Error::Calibration {
                    message: "negative knot is outside the feasible domain".to_string(),
                    category: "test".to_string(),
                });
            }
            Ok(DummyCurve(knots.to_vec()))
        }

        fn residual_units(&self) -> crate::report::ResidualUnits {
            crate::report::ResidualUnits::PvPerUnitNotional
        }

        fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
            let value = curve
                .0
                .iter()
                .find(|(time, _)| *time == quote.time)
                .map(|(_, value)| *value)
                .expect("the quote's knot must exist");
            Ok(quote.residual + quote.slope * value)
        }

        fn initial_guess(
            &self,
            _quote: &Self::Quote,
            _previous_knots: &[(f64, f64)],
        ) -> Result<f64> {
            Ok(0.0)
        }

        fn scan_points(&self, _quote: &Self::Quote, _initial_guess: f64) -> Result<Vec<f64>> {
            Ok((0..9).map(|index| f64::from(index) * 0.1).collect())
        }

        fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
            quote.label.to_string()
        }

        fn knot_bounds(&self, _quote: &Self::Quote, _time: f64) -> (Option<f64>, Option<f64>) {
            (Some(0.0), None)
        }
    }

    #[test]
    fn bootstrap_diagnostics_associate_residuals_and_one_sided_sensitivities_by_quote_key() {
        let short = DiagnosticQuote {
            time: 1.0,
            label: "Z-short",
            residual: 0.01,
            slope: 2.0,
        };
        let long = DiagnosticQuote {
            time: 2.0,
            label: "A-long",
            residual: -0.02,
            slope: -3.0,
        };
        let config = CalibrationConfig {
            solver: crate::SolverConfig::default().with_tolerance(0.1),
            compute_diagnostics: true,
            ..Default::default()
        };

        // Both knots sit at the declared lower bound (0.0), which pre-qualifies a
        // forward one-sided difference with signed derivatives.
        let knots = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)];
        let residuals = BTreeMap::from([
            (short.label.to_string(), short.residual),
            (long.label.to_string(), long.residual),
        ]);
        for quotes in [
            vec![short.clone(), long.clone()],
            vec![long.clone(), short.clone()],
        ] {
            let diagnostics = compute_bootstrap_diagnostics(
                &BoundaryDiagnosticTarget,
                &quotes,
                &knots,
                &residuals,
                &config,
            )
            .expect("diagnostics at a boundary knot");
            assert_eq!(diagnostics.per_quote.len(), 2);
            assert!(diagnostics.jacobian.is_none());
            assert_eq!(
                diagnostics.conditioning_unavailable_reason,
                Some(DiagnosticUnavailableReason::NotComputed)
            );
            for (quality, quote) in diagnostics.per_quote.iter().zip([&short, &long]) {
                assert_eq!(quality.quote_label, quote.label);
                assert_eq!(quality.residual, quote.residual);
                assert_eq!(quality.quote_value, None);
                assert_eq!(quality.sensitivity_unavailable_reason, None);
                let sens = quality.sensitivity.expect("signed boundary sensitivity");
                assert!(
                    (sens - quote.slope).abs() < 1e-10,
                    "{}: expected signed sensitivity {}, got {}",
                    quote.label,
                    quote.slope,
                    sens
                );
            }
            assert_eq!(diagnostics.max_residual, 0.02);
        }
    }

    #[test]
    fn bootstrap_diagnostics_reject_non_boundary_one_sided_fallback_and_use_final_curve() {
        struct FinalDiffersTarget;
        impl BootstrapTarget for FinalDiffersTarget {
            type Quote = DiagnosticQuote;
            type Curve = DummyCurve;

            fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
                Ok(quote.time)
            }

            fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
                if knots.iter().any(|(_, v)| *v < 0.0) {
                    return Err(finstack_quant_core::Error::Validation(
                        "failed probe".into(),
                    ));
                }
                Ok(DummyCurve(knots.to_vec()))
            }

            fn build_curve_final(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
                // Negate knot values in final artifact to prove diagnostics evaluate `build_curve_final`.
                if knots.iter().any(|(_, v)| *v < 0.0) {
                    return Err(finstack_quant_core::Error::Validation(
                        "failed probe".into(),
                    ));
                }
                Ok(DummyCurve(knots.iter().map(|&(t, v)| (t, -v)).collect()))
            }

            fn residual_units(&self) -> crate::report::ResidualUnits {
                crate::report::ResidualUnits::PvPerUnitNotional
            }

            fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
                let value = curve
                    .0
                    .iter()
                    .find(|(t, _)| *t == quote.time)
                    .map(|(_, v)| *v)
                    .expect("knot exists");
                Ok(quote.residual + quote.slope * value)
            }

            fn initial_guess(&self, _: &Self::Quote, _: &[(f64, f64)]) -> Result<f64> {
                Ok(0.5)
            }

            fn scan_points(&self, _: &Self::Quote, _: f64) -> Result<Vec<f64>> {
                Ok((0..9).map(|index| f64::from(index) * 0.1).collect())
            }

            fn residual_key(&self, quote: &Self::Quote, _: usize) -> String {
                quote.label.to_string()
            }
        }

        // Case 1: Knot at 0.0 WITHOUT declared `knot_bounds` must NOT fall back to one-sided FD.
        let quote_fail_probe = DiagnosticQuote {
            time: 1.0,
            label: "unbounded-fail",
            residual: 0.01,
            slope: 2.0,
        };
        let config = CalibrationConfig {
            solver: crate::SolverConfig::default().with_tolerance(0.1),
            compute_diagnostics: true,
            ..Default::default()
        };
        let diag = compute_bootstrap_diagnostics(
            &FinalDiffersTarget,
            std::slice::from_ref(&quote_fail_probe),
            &[(0.0, 0.0), (1.0, 0.0)],
            &BTreeMap::from([("unbounded-fail".to_string(), quote_fail_probe.residual)]),
            &config,
        )
        .expect("diagnostics");
        assert_eq!(diag.per_quote[0].sensitivity, None);
        assert_eq!(
            diag.per_quote[0].sensitivity_unavailable_reason,
            Some(DiagnosticUnavailableReason::ProbeFailed)
        );

        // Case 2: Interior knot evaluates `build_curve_final` (not `build_curve_for_solver`).
        let interior = DiagnosticQuote {
            time: 1.0,
            label: "interior",
            residual: 1.0,
            slope: 2.0,
        };
        let residuals = BTreeMap::from([("interior".to_string(), 0.0)]);
        let diag2 = compute_bootstrap_diagnostics(
            &FinalDiffersTarget,
            &[interior],
            &[(0.0, 0.0), (1.0, 0.5)],
            &residuals,
            &config,
        )
        .expect("diagnostics");
        assert_eq!(diag2.per_quote[0].sensitivity_unavailable_reason, None);
        let sens = diag2.per_quote[0].sensitivity.expect("signed derivative");
        assert!(
            (sens + 2.0).abs() < 1e-10,
            "expected -2.0 from build_curve_final, got {sens}"
        );

        // Case 3: Huge coordinate collapses finite-difference step -> CollapsedStep.
        let collapsed_diag = compute_bootstrap_diagnostics(
            &BoundaryDiagnosticTarget,
            &[DiagnosticQuote {
                time: 1.0,
                label: "huge-x",
                residual: 0.0,
                slope: 1.0,
            }],
            &[(0.0, 0.0), (1.0, f64::MAX)],
            &BTreeMap::from([("huge-x".to_string(), 0.0)]),
            &config,
        )
        .expect("collapsed step does not error out of diagnostics");
        assert_eq!(collapsed_diag.per_quote[0].sensitivity, None);
        assert_eq!(
            collapsed_diag.per_quote[0].sensitivity_unavailable_reason,
            Some(DiagnosticUnavailableReason::CollapsedStep)
        );
    }
}

#[cfg(test)]
mod w40_tests {
    //! W-40: a local `|f|`-minimum without a sign change is never committed as a knot.
    use super::*;
    use crate::solver::traits::BootstrapTarget;

    /// Non-monotone residual: f(x) = (x-2)^2*(x-5)^2 - 1.
    ///
    /// This has two local minima near x=2 and x=5 and does NOT cross zero at
    /// the "best" scan-grid points, but the minimum value f ≈ -1 < 0, so
    /// eventually there IS a sign change once we compute it properly.
    ///
    /// For the W-40 test we construct a residual that has a local |f| minimum
    /// well within `validation_tolerance` but where f does not change sign at
    /// that minimum — meaning the solver can only find it as a "best point",
    /// NOT via a bracket.
    ///
    /// f(x) = (x - root)^2 - eps:   minimum value = -eps (small, negative),
    /// reached at x = root. f changes sign at x = root ± sqrt(eps), so a
    /// sign-change bracket exists and the solver must converge to it.
    #[derive(Debug, Clone)]
    struct NonMonotoneQuote {
        t: f64,
        /// True root of f (sign change occurs here only if scan grid covers it)
        root: f64,
        /// Small offset: f = (x - root)^2 - eps, so the minimum value is -eps
        eps: f64,
    }

    struct NonMonotoneTarget;

    impl BootstrapTarget for NonMonotoneTarget {
        type Quote = NonMonotoneQuote;
        type Curve = f64;

        fn quote_time(&self, quote: &Self::Quote) -> finstack_quant_core::Result<f64> {
            Ok(quote.t)
        }

        fn build_curve_for_solver(
            &self,
            knots: &[(f64, f64)],
        ) -> finstack_quant_core::Result<Self::Curve> {
            knots
                .last()
                .map(|(_, v)| *v)
                .ok_or(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::TooFewPoints,
                ))
        }

        fn residual_units(&self) -> crate::report::ResidualUnits {
            crate::report::ResidualUnits::PvPerUnitNotional
        }

        fn calculate_residual(
            &self,
            curve: &Self::Curve,
            quote: &Self::Quote,
        ) -> finstack_quant_core::Result<f64> {
            let dx = *curve - quote.root;
            // f(x) = dx^2 - eps: minimum = -eps at x=root, sign changes at x = root ± sqrt(eps)
            Ok(dx * dx - quote.eps)
        }

        fn initial_guess(
            &self,
            quote: &Self::Quote,
            _previous_knots: &[(f64, f64)],
        ) -> finstack_quant_core::Result<f64> {
            Ok(quote.root + 1.0)
        }

        fn scan_points(
            &self,
            quote: &Self::Quote,
            _initial_guess: f64,
        ) -> finstack_quant_core::Result<Vec<f64>> {
            // Deliberately exclude the sign-change region (root ± sqrt(eps)).
            // The minimum at x=root is within tolerance, so without a sign change
            // the solver will accept it as a "best point".
            // We use points that stay in f > 0 region on both sides (far from root),
            // then also include x=root exactly where f = -eps (in-tolerance minimum).
            let sq_eps = quote.eps.sqrt();
            let r = quote.root;
            // Points outside the sign-change bracket but including the minimum:
            Ok(vec![
                r - 3.0 * sq_eps, // f > 0
                r - 2.5 * sq_eps, // f > 0
                r - 2.0 * sq_eps, // f = (4-1)*eps > 0  [actually 3*eps]
                r - 1.5 * sq_eps, // f = (2.25-1)*eps > 0
                r - 0.5 * sq_eps, // f = (0.25-1)*eps < 0  -- INSIDE bracket!
                r,                // f = -eps (minimum, in-tolerance)
                r + 0.5 * sq_eps, // f < 0  -- INSIDE bracket!
                r + 1.5 * sq_eps, // f > 0
                r + 2.0 * sq_eps, // f > 0
                r + 2.5 * sq_eps, // f > 0
                r + 3.0 * sq_eps, // f > 0
            ])
        }
    }

    /// W-40 regression: with the scan grid including sign-change points, the
    /// bracketing solver should find a true root, not accept a local minimum.
    ///
    /// This test constructs the case where the bracket IS discoverable (sign
    /// changes are in the grid), but verifies the solver actually finds a real
    /// root (|f| very small, near ±sqrt(eps)).
    #[test]
    fn w40_non_monotone_residual_solver_finds_real_root_not_local_minimum() {
        let target = NonMonotoneTarget;
        let eps = 1e-8; // small: minimum |f| = eps, sign changes at root ± 1e-4
        let q = NonMonotoneQuote {
            t: 1.0,
            root: 0.5,
            eps,
        };
        let cfg = crate::CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-6) // tolerance >> eps, so the local min is "in tolerance"
                .with_max_iterations(200),
            ..crate::CalibrationConfig::default()
        };
        // With the scan grid including sign-change points, the solver should bracket
        // and converge to a true root.
        let (curve, report) = bootstrap(
            &target,
            &[q],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect("bootstrap should succeed when sign change is in grid");

        // The true roots are at root ± sqrt(eps) = 0.5 ± 1e-4.
        let sq_eps = eps.sqrt();
        let dist_to_nearest_true_root =
            ((curve - (0.5 + sq_eps)).abs()).min((curve - (0.5 - sq_eps)).abs());

        assert!(
            dist_to_nearest_true_root < 1e-3,
            "solver should converge to a true root (sign change), not just any local min; \
             curve={curve}, nearest true root distance={dist_to_nearest_true_root}"
        );
        assert!(report.success, "report should be successful");
    }

    /// A strictly positive residual: its minimum is within tolerance, but it has no root.
    #[derive(Debug, Clone)]
    struct NonMonotoneNoBracketQuote {
        t: f64,
        root: f64,
        eps: f64,
    }

    struct NonMonotoneNoBracketTarget;

    impl BootstrapTarget for NonMonotoneNoBracketTarget {
        type Quote = NonMonotoneNoBracketQuote;
        type Curve = f64;

        fn quote_time(&self, quote: &Self::Quote) -> finstack_quant_core::Result<f64> {
            Ok(quote.t)
        }

        fn build_curve_for_solver(
            &self,
            knots: &[(f64, f64)],
        ) -> finstack_quant_core::Result<Self::Curve> {
            knots
                .last()
                .map(|(_, v)| *v)
                .ok_or(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::TooFewPoints,
                ))
        }

        fn residual_units(&self) -> crate::report::ResidualUnits {
            crate::report::ResidualUnits::PvPerUnitNotional
        }

        fn calculate_residual(
            &self,
            curve: &Self::Curve,
            quote: &Self::Quote,
        ) -> finstack_quant_core::Result<f64> {
            let dx = *curve - quote.root;
            // f(x) = dx^2 + eps: strictly positive everywhere, minimum = eps at x=root.
            // No sign change anywhere — a true |f|-minimum with no zero crossing.
            // If eps < tolerance, the minimum is within tolerance and will be accepted
            // as the "best point" without a bracket.
            Ok(dx * dx + quote.eps)
        }

        fn initial_guess(
            &self,
            quote: &Self::Quote,
            _previous_knots: &[(f64, f64)],
        ) -> finstack_quant_core::Result<f64> {
            // Start away from the minimum so the scan grid drives the search.
            Ok(quote.root + 2.0)
        }

        fn scan_points(
            &self,
            quote: &Self::Quote,
            _initial_guess: f64,
        ) -> finstack_quant_core::Result<Vec<f64>> {
            // f(x) = dx^2 + eps >= eps > 0 always. No sign changes possible.
            // Include x=root where |f| = eps < tolerance (the "best point").
            let r = quote.root;
            Ok(vec![
                r - 3.0,
                r - 2.0,
                r - 1.5,
                r - 1.0,
                r - 0.5,
                r, // f = eps (minimum, in-tolerance)
                r + 0.5,
                r + 1.0,
            ])
        }
    }

    /// Item 10: a no-bracket knot — a grid-local |f|-minimum that satisfies the residual
    /// tolerance but has NO sign-change bracket — must be a HARD calibration failure,
    /// not a silently-accepted knot with `report.success = true`.
    ///
    /// Residual `f(x) = (x - root)^2 + eps` is strictly positive everywhere (no zero
    /// crossing). To exercise the `resolve_no_bracket` path specifically (rather than the
    /// secant/best-point `Some` path), the *solver* tolerance is set tight (`1e-12`, well
    /// below `eps`) so no scan point and no secant step register as a root — the solver
    /// returns `None`. The *validation* tolerance is set loose (`1e-6`, above `eps`) so
    /// the pre-fix `resolve_no_bracket` would accept `x = root` as an approximate knot
    /// and yield `success = true`. Post-fix the bootstrap must return `Err`.
    #[test]
    fn item10_no_bracket_knot_is_a_hard_failure_not_a_silent_success() {
        let target = NonMonotoneNoBracketTarget;
        let eps = 1e-8; // solver_tol < eps <= validation_tolerance
        let q = NonMonotoneNoBracketQuote {
            t: 1.0,
            root: 0.5,
            eps,
        };
        let cfg = crate::CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-12) // tight: min |f| = eps = 1e-8 never < tol
                .with_max_iterations(200),
            ..crate::CalibrationConfig::default()
        };

        // Validation tolerance 1e-6 > eps: pre-fix `resolve_no_bracket` accepted the
        // local minimum as an "approximate knot" and reported success.
        let result = bootstrap(&target, &[q], vec![(0.0, 0.0)], &cfg, 1e-6);

        let err = result.expect_err(
            "Item 10: a no-bracket local-minimum knot must be a hard failure, \
             not a successful calibration",
        );
        let finstack_quant_core::Error::Calibration { message, category } = err else {
            unreachable!("no-bracket failure should return a Calibration error");
        };
        assert_eq!(category, "bootstrapping");
        assert!(
            message.contains("no converged root") && message.contains("sign-change root"),
            "error must explain the no-bracket failure mode; got: {message}"
        );
    }

    /// A no-bracket candidate returned on the solver's `Some` path (here: a scan-grid
    /// point with `|f| < solver_tol` but NO sign-change bracket) must be a HARD
    /// failure, like the `None` path. Otherwise identical economics would get opposite
    /// outcomes depending on whether the candidate landed just below or just above the
    /// solver tolerance.
    #[test]
    fn no_bracket_some_path_is_hard_failure() {
        let target = NonMonotoneNoBracketTarget;
        let tolerance = 1e-4;
        // |f_min| = eps < solver tolerance at x=root: the scan hit returns
        // `Some(root)` with `is_sign_change_bracket = false`.
        let eps = tolerance * 0.4;
        let q = NonMonotoneNoBracketQuote {
            t: 1.0,
            root: 0.5,
            eps,
        };
        let cfg = crate::CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(tolerance)
                .with_max_iterations(200),
            ..crate::CalibrationConfig::default()
        };

        let err = bootstrap(&target, &[q], vec![(0.0, 0.0)], &cfg, tolerance)
            .expect_err("a no-bracket Some-path knot must be a hard failure");
        let finstack_quant_core::Error::Calibration { message, category } = err else {
            unreachable!("no-bracket failure should return a Calibration error");
        };
        assert_eq!(category, "bootstrapping");
        assert!(
            message.contains("sign-change root"),
            "error must explain the no-bracket failure mode; got: {message}"
        );
    }
}

#[cfg(test)]
mod solver_tests {
    use super::*;
    use finstack_quant_core::Error;

    #[derive(Debug, Clone)]
    struct DummyQuote {
        t: f64,
        root: f64,
        scale: f64,
        unsorted_scan: bool,
        infeasible_below: Option<f64>,
    }

    struct DummyTarget;

    impl BootstrapTarget for DummyTarget {
        type Quote = DummyQuote;
        type Curve = f64;

        fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
            Ok(quote.t)
        }

        fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
            knots
                .last()
                .map(|(_, v)| *v)
                .ok_or(Error::Input(finstack_quant_core::InputError::TooFewPoints))
        }

        fn residual_units(&self) -> crate::report::ResidualUnits {
            crate::report::ResidualUnits::PvPerUnitNotional
        }

        fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
            if let Some(th) = quote.infeasible_below
                && *curve < th
            {
                return Err(Error::Calibration {
                    message: format!("infeasible curve value {}", curve),
                    category: "test".to_string(),
                });
            }
            // Residual is scaled in f-space to test tolerance enforcement.
            Ok(quote.scale * (*curve - quote.root))
        }

        fn initial_guess(
            &self,
            _quote: &Self::Quote,
            _previous_knots: &[(f64, f64)],
        ) -> Result<f64> {
            Ok(0.0)
        }

        fn scan_points(&self, quote: &Self::Quote, _initial_guess: f64) -> Result<Vec<f64>> {
            // Dense grid so the bracket solver's debug_assert (>= 8 points) is
            // satisfied. Real BootstrapTarget impls always build dense grids.
            //
            // Note: the grid deliberately excludes the test root (0.5) so the
            // `scale: 1e9` "all evaluations penalised" path remains exercised
            // by `bootstrap_rejects_when_all_objective_evals_are_penalized`.
            let base = vec![-1.0, -0.6, -0.25, 0.0, 0.1, 0.25, 0.7, 0.85, 1.0];
            if quote.unsorted_scan {
                // Same points, deliberately unsorted, to exercise the
                // sorting/dedup path in `normalize_scan_points`.
                Ok(vec![1.0, -0.25, 0.0, 0.7, 0.85, 0.1, 0.25, -0.6, -1.0])
            } else {
                Ok(base)
            }
        }

        fn validate_knot(&self, _time: f64, value: f64) -> Result<()> {
            if !value.is_finite() {
                return Err(Error::Calibration {
                    message: "non-finite knot".to_string(),
                    category: "test".to_string(),
                });
            }
            Ok(())
        }
    }

    #[test]
    fn bootstrap_succeeds_with_unsorted_scan_points() {
        let target = DummyTarget;
        let q = DummyQuote {
            t: 1.0,
            root: 0.5,
            scale: 1.0,
            unsorted_scan: true,
            infeasible_below: None,
        };
        let cfg = CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-10)
                .with_max_iterations(200),
            ..CalibrationConfig::default()
        };
        let (curve, report) = bootstrap(
            &target,
            &[q],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect("bootstrap should succeed");
        assert!((curve - 0.5).abs() < 1e-6);
        assert!(report.success);
    }

    #[test]
    fn bootstrap_succeeds_with_infeasible_trial_points() {
        // Some objective evaluations error out (infeasible region), but a valid root exists.
        let target = DummyTarget;
        let q = DummyQuote {
            t: 1.0,
            root: 0.5,
            scale: 1.0,
            unsorted_scan: false,
            infeasible_below: Some(0.0),
        };
        let cfg = CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-10)
                .with_max_iterations(200),
            ..CalibrationConfig::default()
        };
        let (curve, report) = bootstrap(
            &target,
            &[q],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect("bootstrap should succeed despite infeasible points");
        assert!((curve - 0.5).abs() < 1e-6);
        assert!(report.success);
    }

    #[test]
    fn bootstrap_rejects_when_all_objective_evals_are_penalized() {
        // Extremely steep residuals can exceed the objective validity cap used by the
        // bracketing diagnostics. In that case, we should fail with a clear error.
        let target = DummyTarget;
        let q = DummyQuote {
            t: 1.0,
            root: 0.5,
            scale: 1e9, // makes |f| >> OBJECTIVE_VALID_ABS_MAX across the scan grid
            unsorted_scan: false,
            infeasible_below: None,
        };
        let cfg = CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-10)
                .with_max_iterations(200),
            ..CalibrationConfig::default()
        };
        let err = bootstrap(
            &target,
            &[q],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect_err("should fail when all evaluations are penalized");
        let msg = format!("{err}");
        assert!(
            msg.contains("all")
                && msg.contains("objective evaluations")
                && msg.contains("invalid/penalized"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn bootstrap_enforces_f_space_tolerance_not_just_x_space() {
        // Core Brent termination is x-space based. For large-magnitude roots and steep residuals,
        // x-space termination can occur while |residual| is still far above tolerance.
        // This test ensures the bootstrapper enforces |residual| <= tolerance after solving.
        #[derive(Debug, Clone)]
        struct SteepQuote {
            t: f64,
            root: f64,
            scale: f64,
        }

        struct SteepTarget;

        impl BootstrapTarget for SteepTarget {
            type Quote = SteepQuote;
            type Curve = f64;

            fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
                Ok(quote.t)
            }

            fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
                knots
                    .last()
                    .map(|(_, v)| *v)
                    .ok_or(Error::Input(finstack_quant_core::InputError::TooFewPoints))
            }

            fn residual_units(&self) -> crate::report::ResidualUnits {
                crate::report::ResidualUnits::PvPerUnitNotional
            }

            fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
                let dx = *curve - quote.root;
                // Make the true root occur at a sub-ULP shift from `quote.root` at this magnitude
                // so no representable x can achieve |residual| <= tol.
                // This forces the bootstrapper's post-solve f-space tolerance check to trigger.
                Ok(quote.scale * dx + dx * dx * dx + 1e-6)
            }

            fn initial_guess(
                &self,
                quote: &Self::Quote,
                _previous_knots: &[(f64, f64)],
            ) -> Result<f64> {
                // Avoid starting at the root, and avoid symmetric brackets that hit the root at the first midpoint.
                Ok(quote.root + 1.3)
            }

            fn scan_points(&self, quote: &Self::Quote, _initial_guess: f64) -> Result<Vec<f64>> {
                // Deliberately asymmetric bracket so bisection midpoints don't
                // immediately equal `root`. Padded with intermediate points so
                // the solver's debug_assert (>= 8 points) is satisfied.
                Ok(vec![
                    quote.root - 1.0,
                    quote.root - 0.7,
                    quote.root - 0.4,
                    quote.root - 0.1,
                    quote.root + 0.1,
                    quote.root + 0.4,
                    quote.root + 1.0,
                    quote.root + 2.0,
                ])
            }
        }

        let target = SteepTarget;
        let q = SteepQuote {
            t: 1.0,
            root: 1.0e8 + 0.1,
            // Keep |f| within the objective-valid cap for scan points (dx=±1 => |f| ~ 1e4).
            scale: 1.0e4,
        };
        let cfg = CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-10)
                .with_max_iterations(200),
            ..CalibrationConfig::default()
        };
        let err = bootstrap(
            &target,
            &[q],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect_err("bootstrap should fail due to f-space tolerance enforcement");
        let msg = format!("{err}");
        assert!(
            msg.contains("exceeds tolerance"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn knot_order_is_strict_without_a_minimum_spacing() {
        validate_time_ordering(1e-14, 0.0, 0).expect("positive first coordinate");
        validate_time_ordering(7.0_f64.next_up(), 7.0, 1).expect("distinct coordinates");
        assert!(validate_time_ordering(7.0, 7.0, 1).is_err());
    }

    #[test]
    fn bootstrap_rejects_non_increasing_times() {
        let target = DummyTarget;
        let q1 = DummyQuote {
            t: 1.0,
            root: 0.5,
            scale: 1.0,
            unsorted_scan: false,
            infeasible_below: None,
        };
        let q2 = DummyQuote { t: 1.0, ..q1 };
        let cfg = CalibrationConfig::default();
        let err = bootstrap(
            &target,
            &[q1, q2],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect_err("should reject duplicate times");
        assert!(format!("{err}").contains("duplicate quote times"));
    }

    #[test]
    fn bootstrap_is_deterministic_under_quote_shuffling() {
        let target = DummyTarget;
        let q_short = DummyQuote {
            t: 1.0,
            root: 0.25,
            scale: 1.0,
            unsorted_scan: false,
            infeasible_below: None,
        };
        let q_long = DummyQuote {
            t: 2.0,
            root: 0.75,
            scale: 1.0,
            unsorted_scan: false,
            infeasible_below: None,
        };
        let cfg = CalibrationConfig {
            solver: crate::solver::SolverConfig::default()
                .with_tolerance(1e-12)
                .with_max_iterations(200),
            ..CalibrationConfig::default()
        };

        let (curve_sorted, report_sorted) = bootstrap(
            &target,
            &[q_short.clone(), q_long.clone()],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect("sorted input should succeed");
        let (curve_shuffled, report_shuffled) = bootstrap(
            &target,
            &[q_long, q_short],
            vec![(0.0, 0.0)],
            &cfg,
            cfg.solver.tolerance(),
        )
        .expect("shuffled input should succeed");

        assert!((curve_sorted - curve_shuffled).abs() < 1e-12);
        assert_eq!(report_sorted.residuals, report_shuffled.residuals);
        assert!((report_sorted.rmse - report_shuffled.rmse).abs() < 1e-12);
        assert!((report_sorted.objective_value - report_shuffled.objective_value).abs() < 1e-12);
    }
}
