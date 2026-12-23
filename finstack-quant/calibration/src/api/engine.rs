//! Calibration execution engine.
//!
//! Orchestrates the execution of a calibration plan.

// `ExecuteError::Envelope` carries the full diagnostic payload (available
// IDs, breakdowns, suggestions). The size is the price of preserving that
// context across the engine's cold error path; boxing the variant would
// hurt ergonomics for a single allocator call we never make on the hot path.
#![allow(clippy::result_large_err)]

use super::schema::{CalibrationEnvelope, CalibrationPlan};
use crate::CalibrationReport;
use crate::api::context_builder;
use crate::api::errors::{EnvelopeError, StrictLoadDiagnostic};
use crate::api::market_datum::MarketDatum;
use crate::api::schema::CalibrationStep;
use crate::api::schema::{CalibrationResult, CalibrationResultEnvelope};
use crate::api::validate::{DependencyNode, quotes_by_id};
use crate::config::CalibrationConfig;
use crate::quotes::MarketQuote;
use crate::step_runtime;
use crate::step_runtime::StepOutcome;
use crate::validation::preflight_step;
use finstack_quant_core::explain::{ExplanationTrace, TraceEntry};
use finstack_quant_core::market_data::context::MarketContext;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Stage at which calibration execution failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStage {
    /// Strict request ingestion or static envelope validation.
    Ingestion,
    /// Runtime configuration validation.
    Configuration,
    /// Market-context reconstruction or capture of its final coherent snapshot.
    Context,
    /// Step quote resolution or preflight checks.
    Preflight,
    /// Target construction, pricing, or solver invocation.
    Target,
    /// Final fit acceptance after solver termination.
    Solver,
}

impl ExecutionStage {
    /// Stable snake-case stage identifier used by host-language bindings.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ingestion => "ingestion",
            Self::Configuration => "configuration",
            Self::Context => "context",
            Self::Preflight => "preflight",
            Self::Target => "target",
            Self::Solver => "solver",
        }
    }
}

/// Solver diagnostics attached to a structured execution failure.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExecutionSolverDiagnostics {
    /// Maximum absolute residual at termination.
    pub max_residual: f64,
    /// Fit-acceptance tolerance.
    pub tolerance: f64,
    /// Solver iterations performed.
    pub iterations: u32,
    /// Worst-fitting quote identifier, when available.
    pub worst_quote_id: Option<String>,
    /// Signed worst-quote residual, when available.
    pub worst_quote_residual: Option<f64>,
}

/// Stable cross-language execution-error payload.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutionErrorDetails {
    /// Failure stage.
    pub stage: ExecutionStage,
    /// Failing calibration step, when the stage is step-scoped.
    pub step_id: Option<String>,
    /// Programmatic error category.
    pub category: String,
    /// Solver diagnostics for fit-acceptance failures.
    pub solver_diagnostics: Option<ExecutionSolverDiagnostics>,
    /// Human-readable underlying cause.
    pub cause: String,
    /// Original structured envelope error, when applicable.
    pub envelope_error: Option<EnvelopeError>,
    /// Structured strict-load diagnostics (JSON pointer, message, expected
    /// version, ...) when ingestion rejected the document; empty otherwise.
    #[serde(default)]
    pub diagnostics: Vec<StrictLoadDiagnostic>,
}

impl ExecutionErrorDetails {
    /// Serialize the stable error payload as compact wire JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|error| {
            serde_json::json!({
                "stage": "target",
                "category": "json_serialize",
                "cause": error.to_string(),
            })
            .to_string()
        })
    }
}

/// Engine error retaining a single structured contract across all stages.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ExecuteError {
    /// Static validation or final fit failure.
    #[error("{error}")]
    Envelope {
        /// Failure stage.
        stage: ExecutionStage,
        /// Structured underlying envelope error.
        #[source]
        error: EnvelopeError,
    },
    /// Configuration, context, preflight, or target failure.
    #[error("{source}")]
    Other {
        /// Failure stage.
        stage: ExecutionStage,
        /// Failing step identifier, when applicable.
        step_id: Option<String>,
        /// Underlying core error.
        source: finstack_quant_core::Error,
    },
}

impl ExecuteError {
    /// Wrap a structured envelope failure at its execution stage.
    pub(crate) fn envelope(stage: ExecutionStage, error: EnvelopeError) -> Self {
        Self::Envelope { stage, error }
    }

    /// Wrap a core error with stage and optional step context.
    pub(crate) fn other(
        stage: ExecutionStage,
        step_id: Option<String>,
        source: finstack_quant_core::Error,
    ) -> Self {
        Self::Other {
            stage,
            step_id,
            source,
        }
    }

    /// Materialize the stable cross-language error payload.
    pub fn details(&self) -> ExecutionErrorDetails {
        match self {
            Self::Envelope { stage, error } => {
                let solver_diagnostics = match error {
                    EnvelopeError::SolverNotConverged {
                        max_residual,
                        tolerance,
                        iterations,
                        worst_quote_id,
                        worst_quote_residual,
                        ..
                    } => Some(ExecutionSolverDiagnostics {
                        max_residual: *max_residual,
                        tolerance: *tolerance,
                        iterations: *iterations,
                        worst_quote_id: worst_quote_id.clone(),
                        worst_quote_residual: *worst_quote_residual,
                    }),
                    _ => None,
                };
                let diagnostics = match error {
                    EnvelopeError::StrictLoad { diagnostics, .. } => diagnostics.clone(),
                    _ => Vec::new(),
                };
                ExecutionErrorDetails {
                    stage: *stage,
                    step_id: error.step_id().map(str::to_string),
                    category: error.kind_str().to_string(),
                    solver_diagnostics,
                    cause: error.to_string(),
                    envelope_error: Some(error.clone()),
                    diagnostics,
                }
            }
            Self::Other {
                stage,
                step_id,
                source,
            } => ExecutionErrorDetails {
                stage: *stage,
                step_id: step_id.clone(),
                category: core_error_category(source),
                solver_diagnostics: None,
                cause: source.to_string(),
                envelope_error: None,
                diagnostics: Vec::new(),
            },
        }
    }
}

fn core_error_category(error: &finstack_quant_core::Error) -> String {
    match error {
        finstack_quant_core::Error::Calibration { category, .. } => category.clone(),
        finstack_quant_core::Error::Input(_) => "input".to_string(),
        finstack_quant_core::Error::Validation(_) => "validation".to_string(),
        _ => "execution".to_string(),
    }
}

impl From<finstack_quant_core::Error> for ExecuteError {
    fn from(source: finstack_quant_core::Error) -> Self {
        Self::other(ExecutionStage::Target, None, source)
    }
}

impl From<EnvelopeError> for ExecuteError {
    fn from(error: EnvelopeError) -> Self {
        Self::envelope(ExecutionStage::Ingestion, error)
    }
}

impl From<ExecuteError> for finstack_quant_core::Error {
    fn from(error: ExecuteError) -> Self {
        let details = error.details();
        finstack_quant_core::Error::Calibration {
            message: details.cause,
            category: details.category,
        }
    }
}

/// Materialize the quotes a step consumes and check that it can run on `context`.
fn prepare_step(
    step: &CalibrationStep,
    plan: &CalibrationPlan,
    quotes_by_id: &HashMap<&str, &MarketDatum>,
    context: &MarketContext,
) -> std::result::Result<Vec<MarketQuote>, ExecuteError> {
    let fail = |error| ExecuteError::other(ExecutionStage::Preflight, Some(step.id.clone()), error);
    let missing = |id| fail(finstack_quant_core::InputError::NotFound { id }.into());
    let quotes = plan
        .quote_sets
        .get(&step.quote_set)
        .ok_or_else(|| missing(format!("Quote set '{}' not found", step.quote_set)))?
        .iter()
        .map(|id| {
            quotes_by_id
                .get(id.as_str())
                .and_then(|datum| datum.as_quote())
                .ok_or_else(|| {
                    missing(format!(
                        "Quote ID '{id}' (referenced by quote_set '{}') not in market_data",
                        step.quote_set
                    ))
                })
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    preflight_step(step, &quotes, context, &plan.settings).map_err(fail)?;
    Ok(quotes)
}

/// Whether a step reads or writes a market object that the batch writes.
fn depends_on_batch(node: &DependencyNode, writes: &HashSet<&str>) -> bool {
    node.reads
        .iter()
        .chain(&node.writes)
        .any(|id| writes.contains(id.as_str()))
}

/// Execute the plan's steps in declared order and install their outputs in `context`.
///
/// With `use_parallel`, adjacent steps that share no input or output run together.
/// Their outcomes are still judged and installed in declared order, so both modes
/// return the same results and the same first error.
fn execute_steps(
    plan: &CalibrationPlan,
    nodes: &[DependencyNode],
    market_data: &[MarketDatum],
    context: &mut MarketContext,
) -> std::result::Result<BTreeMap<String, CalibrationReport>, ExecuteError> {
    let quotes_by_id = quotes_by_id(market_data);
    let limit = if plan.settings.use_parallel {
        plan.steps.len()
    } else {
        1
    };
    let mut step_reports = BTreeMap::new();
    let mut next = 0;
    while next < plan.steps.len() {
        let mut writes = HashSet::new();
        let mut batch = Vec::new();
        for (step, node) in plan.steps.iter().zip(nodes).skip(next).take(limit) {
            if depends_on_batch(node, &writes) {
                break;
            }
            match prepare_step(step, plan, &quotes_by_id, context) {
                Ok(quotes) => batch.push((step, quotes)),
                Err(error) if batch.is_empty() => return Err(error),
                // Tried again, and reported, once the earlier steps have been judged.
                Err(_) => break,
            }
            writes.extend(node.writes.iter().map(String::as_str));
        }
        next += batch.len();
        tracing::debug!(
            step_ids = ?batch.iter().map(|(step, _)| step.id.as_str()).collect::<Vec<_>>(),
            "executing calibration batch"
        );

        let run = |(step, quotes): &(&CalibrationStep, Vec<MarketQuote>)| {
            step_runtime::execute(step, quotes, context, &plan.settings).map_err(|error| {
                ExecuteError::other(ExecutionStage::Target, Some(step.id.clone()), error)
            })
        };
        let outcomes = if let [item] = batch.as_slice() {
            vec![run(item)]
        } else {
            let Ok(outcomes) = finstack_quant_core::parallel::try_map_ordered(&batch, |item| {
                Ok::<_, std::convert::Infallible>(run(item))
            });
            outcomes
        };

        for ((step, _), outcome) in batch.iter().zip(outcomes) {
            let StepOutcome {
                output,
                report,
                credit_index_update,
            } = outcome?;
            if plan.settings.fail_on_bad_fit && !report.success {
                return Err(ExecuteError::envelope(
                    ExecutionStage::Solver,
                    bad_fit_envelope_error(&step.id, &report)?,
                ));
            }
            step_runtime::apply_output(context, output, credit_index_update).map_err(|error| {
                ExecuteError::other(ExecutionStage::Context, Some(step.id.clone()), error)
            })?;
            step_reports.insert(step.id.clone(), report);
        }
    }
    Ok(step_reports)
}

/// Merges explanation traces from individual calibration steps into a plan-level trace.
fn merge_step_traces(
    step_reports: &BTreeMap<String, CalibrationReport>,
    config: &CalibrationConfig,
) -> Option<ExplanationTrace> {
    if !config.explain.enabled {
        return None;
    }

    let mut merged = ExplanationTrace::new("calibration_plan");
    for (step_id, report) in step_reports {
        merged.push(
            TraceEntry::ComputationStep {
                name: format!("step:{step_id}"),
                description: "Begin step trace".to_string(),
                metadata: None,
            },
            config.explain.max_entries,
        );

        if let Some(step_trace) = report.explanation.as_ref() {
            for entry in &step_trace.entries {
                merged.push(entry.clone(), config.explain.max_entries);
            }
            if step_trace.is_truncated() {
                merged.truncated = Some(true);
            }
        }
    }
    Some(merged)
}

/// Aggregates per-step reports into a single plan execution report.
///
/// Step residuals have different units, so each is divided by its step's own
/// acceptance tolerance. A step report without one is an error.
fn aggregate_plan_report(
    step_reports: &BTreeMap<String, CalibrationReport>,
    config: &CalibrationConfig,
) -> std::result::Result<CalibrationReport, ExecuteError> {
    let mut tolerance_ratios = BTreeMap::new();
    for (step_id, report) in step_reports {
        let tolerance = step_success_tolerance(step_id, report)?;
        tolerance_ratios.extend(report.residuals.iter().map(|(key, residual)| {
            (
                format!("{step_id}:{key}:tolerance_ratio"),
                residual.abs() / tolerance,
            )
        }));
    }
    let total_iterations = step_reports.values().map(|report| report.iterations).sum();
    let all_steps_success = step_reports.values().all(|report| report.success);
    let all_steps_validation_passed = step_reports.values().all(|report| report.validation_passed);

    let mut report = CalibrationReport::new(
        tolerance_ratios,
        total_iterations,
        all_steps_success && all_steps_validation_passed,
        if all_steps_success && all_steps_validation_passed {
            "Plan execution completed"
        } else {
            "Plan execution completed with failures"
        },
    )
    .with_plan_aggregation(step_reports);
    report.update_metadata(
        "market_freshness_status",
        if config.market_freshness.is_verifiable() {
            "verified"
        } else {
            "unverified"
        },
    );
    if let Some(timestamp) = config.market_freshness.snapshot_timestamp.as_ref() {
        report.update_metadata("market_snapshot_timestamp", timestamp);
    }
    if let Some(timestamp) = config.market_freshness.as_of_timestamp.as_ref() {
        report.update_metadata("market_as_of_timestamp", timestamp);
    }
    report.update_metadata("type", "plan_execution");
    report.update_metadata(
        "solver_tolerance",
        format!("{:.2e}", config.solver.tolerance()),
    );
    report = report
        .with_solver_method(crate::report::SolverMethod::PlanExecution)
        .with_residual_units(crate::report::ResidualUnits::AbsoluteResidualOverStepTolerance);
    report.update_metadata("raw_residuals", "retained_in_step_reports");

    if !all_steps_validation_passed {
        let failures = collect_validation_failures(step_reports);
        report = report.with_validation_result(false, Some(failures.join("; ")));
    }

    if let Some(trace) = merge_step_traces(step_reports, config) {
        report = report.with_explanation(trace);
    }

    Ok(report)
}

/// Collect validation failure messages from step reports.
fn collect_validation_failures(step_reports: &BTreeMap<String, CalibrationReport>) -> Vec<String> {
    step_reports
        .iter()
        .filter(|(_, r)| !r.validation_passed)
        .map(|(step_id, r)| {
            format!(
                "{step_id}:{}",
                r.validation_error.as_deref().unwrap_or("validation failed")
            )
        })
        .collect()
}

/// Require the exact acceptance gate used to judge this step's residuals.
fn step_success_tolerance(
    step_id: &str,
    report: &CalibrationReport,
) -> std::result::Result<f64, ExecuteError> {
    report
        .success_tolerance
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| {
            ExecuteError::other(
                ExecutionStage::Solver,
                Some(step_id.to_string()),
                finstack_quant_core::Error::Validation(
                    "calibration step report requires a positive finite acceptance tolerance"
                        .to_string(),
                ),
            )
        })
}

fn bad_fit_envelope_error(
    step_id: &str,
    report: &CalibrationReport,
) -> std::result::Result<EnvelopeError, ExecuteError> {
    Ok(EnvelopeError::SolverNotConverged {
        step_id: step_id.to_string(),
        max_residual: report.max_residual,
        tolerance: step_success_tolerance(step_id, report)?,
        iterations: report.iterations.try_into().unwrap_or(u32::MAX),
        worst_quote_id: report.worst_quote_id.clone(),
        worst_quote_residual: report.worst_quote_residual,
    })
}

/// Execute a full [`CalibrationEnvelope`] plan.
///
/// Returns a structured [`ExecuteError`] for ingestion, configuration,
/// context, preflight, target, and solver-acceptance failures (including
/// `worst_quote_id` on non-convergence). `From<ExecuteError>` maps that
/// payload to [`finstack_quant_core::Error`] so `?` still works in
/// functions that return `finstack_quant_core::Result`.
///
/// Static validation is fail-fast: the first envelope error is returned.
/// [`super::validate::dry_run`] lists every static error without solving.
///
/// # Arguments
///
/// * `envelope` - Typed calibration plan, inputs, quote sets, and solver
///   settings to execute in declared dependency order.
pub fn calibrate(
    envelope: &CalibrationEnvelope,
) -> std::result::Result<CalibrationResultEnvelope, ExecuteError> {
    let _span = tracing::info_span!(
        "calibration_plan",
        plan_id = %envelope.plan.id,
        steps = envelope.plan.steps.len(),
    )
    .entered();

    let validation = super::validate::validate(envelope);
    if let Some(error) = validation.errors.into_iter().next() {
        return Err(ExecuteError::envelope(ExecutionStage::Ingestion, error));
    }
    let plan = &envelope.plan;
    plan.settings
        .validate()
        .map_err(|error| ExecuteError::other(ExecutionStage::Configuration, None, error))?;
    let mut context = context_builder::build_initial_context(
        &envelope.prior_market,
        &envelope.market_data,
        &plan.settings,
    )
    .map_err(|error| ExecuteError::other(ExecutionStage::Context, None, error))?;
    let step_reports = execute_steps(
        plan,
        &validation.dependency_graph.nodes,
        &envelope.market_data,
        &mut context,
    )?;
    let aggregated_report = aggregate_plan_report(&step_reports, &plan.settings)?;
    tracing::info!(
        success = %aggregated_report.success,
        max_residual = %aggregated_report.max_residual,
        iterations = %aggregated_report.iterations,
        "calibration plan completed"
    );

    let result = CalibrationResult {
        final_market: (&context)
            .try_into()
            .map_err(|error| ExecuteError::other(ExecutionStage::Context, None, error))?,
        report: aggregated_report,
        step_reports,
        results_meta: finstack_quant_core::config::results_meta(
            &finstack_quant_core::config::FinstackConfig::default(),
        ),
    };

    Ok(CalibrationResultEnvelope::new(result))
}

#[cfg(test)]
#[path = "tests/engine_dependency_review.rs"]
mod dependency_review_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::explain::ExplanationTrace;

    #[test]
    fn aggregation_uses_exact_typed_fit_tolerance_and_requires_a_gate() {
        for (tolerance, residual, expected) in
            [(1e-3, 5e-4, 0.5), (1.004e-3, 1.003e-3, 0.9990039840637449)]
        {
            let report = CalibrationReport::new(
                BTreeMap::from([("quote".to_string(), residual)]),
                1,
                true,
                "fit",
            )
            .with_success_tolerance(tolerance);
            let aggregated = aggregate_plan_report(
                &BTreeMap::from([("step".to_string(), report.clone())]),
                &CalibrationConfig::default(),
            )
            .expect("typed tolerance");
            assert!((aggregated.residuals["step:quote:tolerance_ratio"] - expected).abs() < 1e-12);
            let EnvelopeError::SolverNotConverged {
                tolerance: actual, ..
            } = bad_fit_envelope_error("step", &report).expect("fit error")
            else {
                panic!("wrong error")
            };
            assert_eq!(actual, tolerance);
        }
        let ungated = CalibrationReport::new(BTreeMap::new(), 0, true, "no gate");
        assert!(
            aggregate_plan_report(
                &BTreeMap::from([("step".to_string(), ungated)]),
                &CalibrationConfig::default(),
            )
            .is_err()
        );
    }

    #[test]
    fn aggregated_report_uses_dimensionless_tolerance_ratios() {
        let cfg = crate::config::CalibrationConfig {
            solver: crate::solver::SolverConfig::default().with_tolerance(1e-12),
            ..Default::default()
        };
        let step_reports = BTreeMap::from([
            (
                "s1".to_string(),
                CalibrationReport::for_type_with_tolerance(
                    "pv",
                    BTreeMap::from([("a".to_string(), 3.0)]),
                    2,
                    3.0,
                ),
            ),
            (
                "s2".to_string(),
                CalibrationReport::for_type_with_tolerance(
                    "vol",
                    BTreeMap::from([("b".to_string(), 4.0)]),
                    3,
                    2.0,
                ),
            ),
        ]);
        let report = aggregate_plan_report(&step_reports, &cfg).expect("typed tolerances");
        assert_eq!(report.iterations, 5);

        // Plan aggregation keeps the raw residual aggregates on `rmse` /
        // `max_residual` and exposes the tolerance-normalized values on the
        // `*_ratio` fields, so the dimensionless assertion reads `rmse_ratio`.
        let expected = 1.581_138_830_084_189_8;
        assert!(
            (report.rmse_ratio.expect("plan aggregation sets rmse_ratio") - expected).abs() < 1e-12
        );
        assert!((report.objective_value - expected).abs() < 1e-12);
        assert!(!report.metadata.contains_key("residual_units"));
        assert_eq!(
            report.residual_units,
            Some(crate::ResidualUnits::AbsoluteResidualOverStepTolerance)
        );
        assert_eq!(
            report.solver_method,
            Some(crate::SolverMethod::PlanExecution)
        );
        assert!(
            report
                .residuals
                .keys()
                .all(|key| key.ends_with(":tolerance_ratio"))
        );
    }

    #[test]
    fn aggregated_report_merges_step_traces_when_enabled() {
        let mut step_reports = BTreeMap::new();
        let mut r1 =
            CalibrationReport::new(BTreeMap::new(), 0, true, "ok").with_success_tolerance(1e-8);
        r1.explanation = Some(ExplanationTrace {
            trace_type: "calibration".to_string(),
            entries: vec![TraceEntry::ComputationStep {
                name: "inner".to_string(),
                description: "inner step".to_string(),
                metadata: None,
            }],
            truncated: None,
        });
        step_reports.insert("s1".to_string(), r1);

        let cfg = crate::config::CalibrationConfig {
            explain: finstack_quant_core::explain::ExplainOpts::enabled(),
            ..Default::default()
        };
        let report = aggregate_plan_report(&step_reports, &cfg).expect("typed tolerance");
        let trace = report.explanation.expect("merged explanation");
        assert!(
            trace
                .entries
                .iter()
                .any(|e| matches!(e, TraceEntry::ComputationStep { name, .. } if name == "inner")),
            "expected merged trace to contain the step's entries"
        );
    }

    #[test]
    fn aggregated_report_surfaces_validation_failures() {
        let mut step_reports = BTreeMap::new();
        let failed = CalibrationReport::new(BTreeMap::new(), 1, true, "converged")
            .with_success_tolerance(1e-8)
            .with_validation_result(false, Some("invalid curve shape".to_string()));
        step_reports.insert("curve_step".to_string(), failed);

        let cfg = crate::config::CalibrationConfig::default();
        let report = aggregate_plan_report(&step_reports, &cfg).expect("typed tolerance");

        assert!(!report.validation_passed);
        assert!(!report.success);
        let msg = report
            .validation_error
            .as_deref()
            .expect("validation error should be present");
        assert!(
            msg.contains("curve_step:invalid curve shape"),
            "expected step id and reason in validation error: {msg}"
        );
    }
    #[test]
    fn execution_errors_share_stage_step_category_and_cause_contract() {
        let preflight = ExecuteError::other(
            ExecutionStage::Preflight,
            Some("hazard".to_string()),
            finstack_quant_core::Error::Validation("missing discount curve".to_string()),
        );
        let details = preflight.details();
        assert_eq!(details.stage, ExecutionStage::Preflight);
        assert_eq!(details.step_id.as_deref(), Some("hazard"));
        assert_eq!(details.category, "validation");
        assert!(details.cause.contains("missing discount curve"));
        let wire: serde_json::Value =
            serde_json::from_str(&preflight.details().to_json()).expect("compact error JSON");
        assert_eq!(wire["stage"], "preflight");

        let solver = ExecuteError::envelope(
            ExecutionStage::Solver,
            EnvelopeError::SolverNotConverged {
                step_id: "hazard".to_string(),
                max_residual: 2e-6,
                tolerance: 1e-6,
                iterations: 12,
                worst_quote_id: Some("CDS-5Y".to_string()),
                worst_quote_residual: Some(2e-6),
            },
        );
        let details = solver.details();
        assert_eq!(details.stage, ExecutionStage::Solver);
        assert_eq!(details.category, "solver_not_converged");
        let source = std::error::Error::source(&solver).expect("envelope source must be preserved");
        assert!(source.to_string().contains("hazard"));
        assert_eq!(
            details
                .solver_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.worst_quote_id.as_deref()),
            Some("CDS-5Y")
        );
    }
    #[test]
    fn batch_conflicts_use_all_step_io_writes() {
        let base_corr_a: CalibrationStep = serde_json::from_value(serde_json::json!({
            "id": "bc-a",
            "quote_set": "quotes",
            "kind": "base_correlation",
            "copula": {"type":"gaussian"},
            "index_id": "CDX-NA-IG",
            "series": 42,
            "index_version": 1,
            "curve_id": "CDX-NA-IG_CORR",
            "maturity": "2030-06-20",
            "discount_curve_id": "USD-OIS",
            "currency": "USD",
            "base_date": "2025-01-01",
            "date_regime": "standard"
        }))
        .expect("base correlation step");
        let conflicting: CalibrationStep = serde_json::from_value(serde_json::json!({
            "id": "xccy-b",
            "quote_set": "quotes",
            "kind": "xccy_basis",
            "curve_id": "CDX-NA-IG",
            "currency": "EUR",
            "base_date": "2025-01-01",
            "fx_spot": 1.1,
            "domestic_discount_id": "USD-OIS"
        }))
        .expect("conflicting xccy step");
        let student_a: CalibrationStep = serde_json::from_value(serde_json::json!({
            "id": "student-a",
            "quote_set": "quotes",
            "kind": "student_t",
            "base_date": "2025-03-20", "notional": 1000000, "date_regime": "standard",
            "fit_id": "TRANCHE_STUDENT_T_DF",
            "tranche_instrument_id": "TRANCHE",
            "discount_curve_id": "USD-OIS", "correlation": 0.3
        }))
        .expect("first student step");
        let student_b: CalibrationStep = serde_json::from_value(serde_json::json!({
            "id": "student-b",
            "quote_set": "quotes",
            "kind": "student_t",
            "base_date": "2025-03-20", "notional": 1000000, "date_regime": "standard",
            "fit_id": "TRANCHE_STUDENT_T_DF",
            "tranche_instrument_id": "TRANCHE",
            "discount_curve_id": "USD-OIS", "correlation": 0.3
        }))
        .expect("second student step");
        let nodes: Vec<_> = [base_corr_a, conflicting, student_a, student_b]
            .iter()
            .enumerate()
            .map(|(step_index, step)| {
                let io = step.params.io();
                DependencyNode {
                    step_index,
                    step_id: step.id.clone(),
                    kind: step.params.kind_str().to_string(),
                    reads: io.reads,
                    writes: io.writes,
                }
            })
            .collect();

        fn written_by(node: &DependencyNode) -> HashSet<&str> {
            node.writes.iter().map(String::as_str).collect()
        }
        assert!(
            depends_on_batch(&nodes[1], &written_by(&nodes[0])),
            "secondary XCCY basis-curve write must conflict"
        );
        assert!(
            depends_on_batch(&nodes[3], &written_by(&nodes[2])),
            "duplicate Student-t scalar write must conflict"
        );
    }
}
