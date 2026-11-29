//! Named suites of checks with filtering and merge support.

use serde::{Deserialize, Serialize};

use super::builtins::{
    BalanceSheetArticulation, CashReconciliation, MissingValueCheck, NonFiniteCheck,
    RetainedEarningsReconciliation, SignConventionCheck,
};
use super::traits::{Check, CheckContext};
use super::types::{
    CheckCategory, CheckConfig, CheckOutcome, CheckReport, CheckResult, CheckSummary, PeriodScope,
    Severity,
};
use crate::Result;
use crate::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use crate::types::FinancialModelSpec;

/// A named, self-contained collection of checks with its own configuration.
pub struct CheckSuite {
    /// Suite name for display/logging.
    name: String,
    /// Optional description.
    description: Option<String>,
    /// Checks in this suite.
    checks: Vec<Box<dyn Check>>,
    /// Configuration applied when running the suite.
    config: CheckConfig,
}

impl CheckSuite {
    /// Start building a new suite.
    #[must_use]
    pub fn builder(name: impl Into<String>) -> CheckSuiteBuilder {
        CheckSuiteBuilder {
            name: name.into(),
            description: None,
            checks: Vec::new(),
            config: CheckConfig::default(),
        }
    }

    /// Merge another suite's checks into this one, consuming the other suite.
    ///
    /// The other suite's checks are appended in their declared order.
    ///
    /// # Arguments
    ///
    /// * `other` - Suite to append. Its configuration must equal this
    ///   suite's, and its check identifiers must not repeat any of this
    ///   suite's.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when the two configurations differ or
    /// when a check identifier would appear twice.
    pub fn merge(mut self, other: CheckSuite) -> Result<Self> {
        if self.config != other.config {
            return Err(crate::Error::invalid_input(format!(
                "check suites '{}' and '{}' have different configurations and cannot be merged",
                self.name, other.name
            )));
        }
        self.checks.extend(other.checks);
        unique_check_ids(&self.name, &self.checks)?;
        Ok(self)
    }

    /// Run every check in declared order against verified results.
    ///
    /// Each check's verdict is decided from all of its findings; the report
    /// verdict from all check verdicts. The `min_severity` and
    /// `materiality_threshold` filters then remove advisory findings only:
    /// an error-severity finding, a coverage finding and every recorded
    /// comparison stay in the report, so no filter can change a verdict or
    /// hide a failure.
    ///
    /// # Arguments
    ///
    /// * `model` - Validated model the results were evaluated from.
    /// * `results` - Results of an evaluation run of `model`. Their recorded
    ///   provenance must identify this model's content, its source snapshot
    ///   and period plan, and a run of it; hand-built results are rejected.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for results with missing or mismatched
    /// provenance, and propagates the first configuration or execution error
    /// of a check, such as a missing required node, incompatible units, or an
    /// invalid check-specific setting. On error no partial report is
    /// returned.
    pub fn run(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
    ) -> Result<CheckReport> {
        results.verified_run_of(model, None)?;
        self.execute(model, results)
    }

    /// Run every check against a rollup of a verified run, at the rollup's
    /// target periods.
    ///
    /// The checks read the rolled cells and iterate the target period plan,
    /// so a flow identity is judged on the rolled sums and a level on its
    /// period-end cells. Verdicts and filters are those of [`Self::run`].
    ///
    /// # Arguments
    ///
    /// * `model` - Validated model the source run evaluated.
    /// * `rolled` - Result of [`StatementResult::rollup`]. Its provenance
    ///   must name a run of this model: the same content, source snapshot
    ///   and run identity under the cutoff and valuation date it records.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when `rolled` carries no rollup
    /// provenance or its source run is not a run of `model`, and propagates
    /// the first configuration or execution error of a check.
    pub fn run_rolled(
        &self,
        model: &FinancialModelSpec,
        rolled: &StatementResult,
    ) -> Result<CheckReport> {
        let not_a_rollup = |what: &str| {
            crate::error::Error::invalid_input(format!(
                "supplied results are not a rollup of a verified run of model '{}': {what}",
                model.id
            ))
        };
        let provenance = rolled
            .rollup_provenance
            .as_ref()
            .ok_or_else(|| not_a_rollup("they record no rollup provenance"))?;
        let source = &provenance.source_run;
        let expected = crate::evaluator::RunProvenance::for_run(
            model,
            source.observation_cutoff,
            source.valuation_date,
            source.market_content_hash.clone(),
        )
        .map_err(|error| not_a_rollup(&format!("the model does not validate ({error})")))?;
        if expected != *source {
            return Err(not_a_rollup(
                "their source run's model content, source snapshot or run identity differs",
            ));
        }
        self.execute(model, rolled)
    }

    /// Execute the checks against results the caller has admitted.
    fn execute(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
    ) -> Result<CheckReport> {
        self.config.validate()?;
        let context = CheckContext {
            model,
            results,
            config: self.config.clone(),
        };
        let min_severity = context.config.min_severity;
        let mat_threshold = context.config.materiality_threshold;

        let mut results: Vec<CheckResult> = Vec::with_capacity(self.checks.len());
        for check in &self.checks {
            // The verdict is decided inside `CheckResult::new` from every
            // finding. The reporting filters below remove advisory findings
            // only: an error-severity finding, a coverage finding and every
            // recorded comparison stay visible, and no filter changes an
            // outcome.
            let mut result = check.execute(&context)?;
            result.findings.retain(|f| {
                if f.severity == Severity::Error || f.coverage {
                    return true;
                }
                if f.severity < min_severity {
                    return false;
                }
                !(mat_threshold > 0.0
                    && f.materiality
                        .as_ref()
                        .is_some_and(|m| m.absolute.abs() < mat_threshold))
            });
            results.push(result);
        }

        let count = |outcome: CheckOutcome| results.iter().filter(|r| r.outcome == outcome).count();
        let (passed, failed, incomplete, unevaluated) = (
            count(CheckOutcome::Pass),
            count(CheckOutcome::Fail),
            count(CheckOutcome::Incomplete),
            count(CheckOutcome::Unevaluated),
        );
        // An empty suite, or one in which no check had anything to examine,
        // is unevaluated: a pass requires evaluated work.
        let outcome = if failed > 0 {
            CheckOutcome::Fail
        } else if incomplete > 0 {
            CheckOutcome::Incomplete
        } else if passed > 0 {
            CheckOutcome::Pass
        } else {
            CheckOutcome::Unevaluated
        };
        let severity_count = |severity: Severity| {
            results
                .iter()
                .flat_map(|r| &r.findings)
                .filter(|f| f.severity == severity)
                .count()
        };
        let summary = CheckSummary {
            total_checks: results.len(),
            passed,
            failed,
            incomplete,
            unevaluated,
            errors: severity_count(Severity::Error),
            warnings: severity_count(Severity::Warning),
            infos: severity_count(Severity::Info),
        };
        Ok(CheckReport {
            outcome,
            results,
            summary,
        })
    }

    /// Run this suite against supplied results or evaluate the model first.
    ///
    /// # Arguments
    ///
    /// * `model` - Financial model whose node definitions and periods provide
    ///   check context.
    /// * `observation_cutoff` - The requested evaluation context: which
    ///   observations the run may read.
    /// * `results` - Optional results of that run, or a rollup of it
    ///   ([`StatementResult::rollup`]), which is checked at its target
    ///   periods as [`Self::run_rolled`] does. They are accepted only with
    ///   verified identity: this model's content, source snapshot and period
    ///   plan, and the requested cutoff. When absent, the model is evaluated
    ///   under `observation_cutoff`.
    ///
    /// # Returns
    ///
    /// A complete report containing one result per check and aggregate counts.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for supplied results with missing or
    /// mismatched provenance, and the first model-evaluation or
    /// check-execution error. Supplied results are never recomputed.
    pub fn run_model(
        &self,
        model: &FinancialModelSpec,
        observation_cutoff: &ObservationCutoff,
        results: Option<&StatementResult>,
    ) -> Result<CheckReport> {
        match results {
            Some(rolled) if rolled.rollup_provenance.is_some() => {
                let report = self.run_rolled(model, rolled)?;
                let source_cutoff = rolled
                    .rollup_provenance
                    .as_ref()
                    .map(|provenance| &provenance.source_run.observation_cutoff);
                if source_cutoff != Some(observation_cutoff) {
                    return Err(crate::error::Error::invalid_input(format!(
                        "supplied results are not a rollup of a verified run of model '{}': \
                         their observation cutoff is not the requested one",
                        model.id
                    )));
                }
                Ok(report)
            }
            Some(results) => {
                results.verified_run_of(model, Some(observation_cutoff))?;
                self.run(model, results)
            }
            None => {
                let evaluated =
                    Evaluator::new().evaluate_under_cutoff(model, observation_cutoff)?;
                self.run(model, &evaluated)
            }
        }
    }

    /// Number of checks in the suite.
    pub fn len(&self) -> usize {
        self.checks.len()
    }

    /// True when the suite contains no checks.
    pub fn is_empty(&self) -> bool {
        self.checks.is_empty()
    }

    /// Identifiers of the checks in this suite, in execution order.
    ///
    /// Useful for reporting which checks a factory-built suite actually
    /// assembled, since several are conditional on the supplied mapping.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_statements::checks::builtins::NonFiniteCheck;
    /// use finstack_quant_statements::checks::CheckSuite;
    ///
    /// # fn main() -> finstack_quant_statements::Result<()> {
    /// let suite = CheckSuite::builder("demo")
    ///     .add_check(NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() })
    ///     .build()?;
    /// assert_eq!(suite.check_ids(), vec!["non_finite"]);
    /// # Ok(())
    /// # }
    /// ```
    pub fn check_ids(&self) -> Vec<&str> {
        self.checks.iter().map(|c| c.id()).collect()
    }

    /// Suite name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Suite description, if set.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

/// Fluent builder for [`CheckSuite`].
pub struct CheckSuiteBuilder {
    name: String,
    description: Option<String>,
    checks: Vec<Box<dyn Check>>,
    config: CheckConfig,
}

impl CheckSuiteBuilder {
    /// Set the suite description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a check to the suite.
    pub fn add_check(mut self, check: impl Check + 'static) -> Self {
        self.checks.push(Box::new(check));
        self
    }

    /// Override the default configuration.
    pub fn config(mut self, config: CheckConfig) -> Self {
        self.config = config;
        self
    }

    /// Consume the builder and produce a [`CheckSuite`].
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when two checks share an identifier.
    pub fn build(self) -> Result<CheckSuite> {
        unique_check_ids(&self.name, &self.checks)?;
        Ok(CheckSuite {
            name: self.name,
            description: self.description,
            checks: self.checks,
            config: self.config,
        })
    }
}

/// Reject a suite in which two checks share an identifier: results are
/// reported per check, so an identifier names exactly one of them.
fn unique_check_ids(suite: &str, checks: &[Box<dyn Check>]) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for check in checks {
        if !seen.insert(check.id()) {
            return Err(crate::Error::invalid_input(format!(
                "check suite '{suite}' has two checks with the identifier '{}'",
                check.id()
            )));
        }
    }
    Ok(())
}

// Serializable suite spec

/// Serializable descriptor for a [`CheckSuite`] that can be saved/loaded as
/// JSON for team-wide check policies.
///
/// Both built-in and formula checks are resolved by [`CheckSuiteSpec::resolve`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CheckSuiteSpec {
    /// Suite name.
    pub name: String,
    /// Suite description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Built-in checks to include.
    #[serde(default)]
    pub builtin_checks: Vec<BuiltinCheckSpec>,
    /// User-defined formula checks.
    #[serde(default)]
    pub formula_checks: Vec<FormulaCheckSpec>,
    /// Suite configuration.
    #[serde(default)]
    pub config: CheckConfig,
}

impl CheckSuiteSpec {
    /// Serde `type` tags of every built-in check, in declaration order.
    ///
    /// These are the strings a suite spec's `builtin_checks[].type` field
    /// accepts. Host bindings expose the list so callers can discover the
    /// catalog without reading the schema.
    pub const fn builtin_check_names() -> &'static [&'static str] {
        &[
            "balance_sheet_articulation",
            "retained_earnings_reconciliation",
            "cash_reconciliation",
            "missing_value",
            "sign_convention",
            "non_finite",
        ]
    }

    /// Number of built-in checks declared by the suite.
    #[must_use]
    pub fn builtin_check_count(&self) -> usize {
        self.builtin_checks.len()
    }

    /// Number of formula checks declared by the suite.
    #[must_use]
    pub fn formula_check_count(&self) -> usize {
        self.formula_checks.len()
    }

    /// Validate the specification's configuration thresholds.
    ///
    /// # Errors
    ///
    /// Returns an error when configured tolerances or materiality thresholds
    /// are negative or non-finite.
    pub fn validate(&self) -> Result<()> {
        self.config.validate()
    }

    /// Resolve the spec into a runnable [`CheckSuite`].
    ///
    /// The resolved suite preserves this spec's name, description, and
    /// filtering configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when configured tolerances or materiality thresholds
    /// are negative or non-finite. Formula syntax and references are validated
    /// when the suite runs against a model.
    pub fn resolve(&self) -> Result<CheckSuite> {
        self.validate()?;
        let mut checks: Vec<Box<dyn Check>> = self
            .builtin_checks
            .iter()
            .map(BuiltinCheckSpec::to_check)
            .collect();
        checks.extend(
            self.formula_checks
                .iter()
                .cloned()
                .map(|check| Box::new(check) as Box<dyn Check>),
        );
        unique_check_ids(&self.name, &checks)?;
        Ok(CheckSuite {
            name: self.name.clone(),
            description: self.description.clone(),
            checks,
            config: self.config.clone(),
        })
    }
}

/// Tagged enum describing any built-in check in a serializable form.
///
/// Each variant wraps its check struct, so the struct is the single schema;
/// the JSON shape is the struct's fields plus a `type` tag. Convert into a
/// boxed [`Check`] via [`BuiltinCheckSpec::to_check`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BuiltinCheckSpec {
    /// Balance sheet articulation: Assets = Liabilities + Equity.
    BalanceSheetArticulation(BalanceSheetArticulation),
    /// Retained earnings reconciliation across periods.
    RetainedEarningsReconciliation(RetainedEarningsReconciliation),
    /// Cash balance reconciliation: Cash(t) = Cash(t-1) + TotalCF(t).
    CashReconciliation(CashReconciliation),
    /// Flags required nodes that lack values in applicable periods.
    MissingValue(MissingValueCheck),
    /// Flags values with unexpected signs.
    SignConvention(SignConventionCheck),
    /// Detects NaN or infinite values.
    NonFinite(NonFiniteCheck),
}

impl BuiltinCheckSpec {
    /// Convert this spec into a boxed [`Check`] implementation.
    pub fn to_check(&self) -> Box<dyn Check> {
        match self {
            Self::BalanceSheetArticulation(check) => Box::new(check.clone()),
            Self::RetainedEarningsReconciliation(check) => Box::new(check.clone()),
            Self::CashReconciliation(check) => Box::new(check.clone()),
            Self::MissingValue(check) => Box::new(check.clone()),
            Self::SignConvention(check) => Box::new(check.clone()),
            Self::NonFinite(check) => Box::new(check.clone()),
        }
    }
}

/// How a formula check judges its formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FormulaCheckMode {
    /// The formula is Boolean: true passes and false is a breach.
    Predicate,
    /// The formula is a signed scalar or monetary residual compared with
    /// zero: it passes when its absolute value is at most the tolerance.
    Residual,
}

/// Serializable, runnable user-defined formula-check specification.
///
/// Full suite definitions (built-in + formula) can be stored as a single JSON
/// document and resolved directly with [`CheckSuiteSpec::resolve`].
///
/// The mode and the period scope are stated explicitly. In each in-scope
/// period the check ends in one of three ways: pass, breach (a finding with
/// the configured `severity`), or incomplete. The formula is evaluated on
/// the typed cells of the verified run and consumes observations only on the
/// paths it takes: an untaken branch may read a missing cell, and an
/// explicit `coalesce` supplies a fallback. A period is incomplete (a
/// coverage finding) when a needed observation, or the eligibility
/// condition, is missing or unavailable. A division by zero, a domain error
/// or an overflow is an execution error, for an advisory check too.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FormulaCheckSpec {
    /// Unique identifier for this check instance.
    pub id: String,
    /// Human-readable name shown in reports.
    pub name: String,
    /// Category grouping.
    pub category: CheckCategory,
    /// Severity assigned to a breach.
    pub severity: Severity,
    /// Whether the formula is a Boolean predicate or a residual.
    pub mode: FormulaCheckMode,
    /// Which periods the check covers: all, actuals only or forecasts only.
    pub scope: PeriodScope,
    /// Statements DSL expression to evaluate: Boolean in predicate mode
    /// (`"revenue > 0"`), a scalar or monetary amount in residual mode
    /// (`"assets - liabilities - equity"`).
    ///
    /// Formula checks use the same evaluator as calculated statement nodes,
    /// including time-series functions and `cs.*` capital-structure references.
    pub formula: String,
    /// Optional Boolean formula; a period in which it is false is out of
    /// scope, and one in which it has no value is incomplete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eligibility: Option<String>,
    /// Template for the breach message (`{period}` is replaced at runtime).
    pub message_template: String,
    /// Residual mode only: finite, non-negative absolute bound in the
    /// residual's units. Omitted means zero, an exact comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every advertised builtin name must be the serde `type` tag of exactly
    /// one variant, so the discovery list cannot drift from the wire format.
    #[test]
    fn builtin_names_match_serde_tags() {
        // A known tag with missing fields fails on the *fields*; an unknown
        // tag fails on the variant. Only the latter means the list drifted.
        for name in CheckSuiteSpec::builtin_check_names() {
            let attempt: std::result::Result<BuiltinCheckSpec, serde_json::Error> =
                serde_json::from_value(serde_json::json!({ "type": name }));
            if let Err(err) = attempt {
                assert!(
                    !err.to_string().contains("unknown variant"),
                    "'{name}' is not a BuiltinCheckSpec tag: {err}"
                );
            }
        }
        let unknown: std::result::Result<BuiltinCheckSpec, serde_json::Error> =
            serde_json::from_value(serde_json::json!({ "type": "no_such_check" }));
        assert!(
            unknown
                .expect_err("unknown tag must fail")
                .to_string()
                .contains("unknown variant")
        );
        // The sign check's groups default to empty; the validity check's
        // node selection is explicit and has no default.
        serde_json::from_value::<BuiltinCheckSpec>(
            serde_json::json!({ "type": "sign_convention" }),
        )
        .expect("defaultable builtin");
        serde_json::from_value::<BuiltinCheckSpec>(serde_json::json!({ "type": "non_finite" }))
            .expect_err("the node selection is required");
        serde_json::from_value::<BuiltinCheckSpec>(
            serde_json::json!({ "type": "non_finite", "nodes": "all" }),
        )
        .expect("explicit selection of all nodes");
    }
}
