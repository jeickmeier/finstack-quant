//! Coverage-floor check.

use serde::{Deserialize, Serialize};

use crate::analysis::reports::{trailing_sum_at, trailing_window_is_complete};
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckFinding, CheckResult, Materiality, Severity,
};
use finstack_quant_statements::types::NodeId;
use finstack_quant_statements::{Error, Result};

/// Flags periods where a coverage ratio (e.g. DSCR, interest coverage)
/// falls below configurable warning and error floors.
///
/// A *negative* denominator makes the coverage ratio undefined and emits a
/// high-severity finding (consistent with `LeverageRangeCheck`'s treatment
/// of non-positive EBITDA). A *zero* denominator means there is no debt
/// service / interest to cover and the period is skipped.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoverageFloorCheck {
    /// Numerator node (e.g. EBITDA, cash flow available for debt service).
    pub numerator_node: NodeId,
    /// Denominator node (e.g. interest expense, total debt service).
    pub denominator_node: NodeId,
    /// Minimum ratio before a warning is issued.
    pub min_warning: f64,
    /// Minimum ratio before an error is issued.
    pub min_error: f64,
}

impl Check for CoverageFloorCheck {
    fn id(&self) -> &str {
        "coverage_floor"
    }

    fn name(&self) -> &str {
        "Coverage Floor"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::CreditReasonableness
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        self.execute_window(context, false)
    }
}

pub(crate) struct TtmCoverageFloorCheck(pub(crate) CoverageFloorCheck);

impl Check for TtmCoverageFloorCheck {
    fn id(&self) -> &str {
        self.0.id()
    }

    fn name(&self) -> &str {
        self.0.name()
    }

    fn category(&self) -> CheckCategory {
        self.0.category()
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        self.0.execute_window(context, true)
    }
}

impl CoverageFloorCheck {
    fn execute_window(&self, context: &CheckContext, ttm: bool) -> Result<CheckResult> {
        let mut findings = Vec::new();

        for period_spec in context.periods() {
            let pid = &period_spec.get_id();
            crate::analysis::units::validate_matching_units(
                context.results,
                self.numerator_node.as_str(),
                self.denominator_node.as_str(),
                pid,
            )?;

            let (num, denom) = if ttm {
                if !trailing_window_is_complete(context.results, pid)? {
                    continue;
                }
                let mut trailing = |node: &NodeId| -> Result<Option<f64>> {
                    let value = trailing_sum_at(context.results, node.as_str(), pid)?;
                    if value.is_none() {
                        findings.push(finstack_quant_statements::checks::coverage_finding(
                            self.id(),
                            self.name(),
                            *pid,
                            vec![node.clone()],
                        ));
                    }
                    Ok(value)
                };
                (
                    trailing(&self.numerator_node)?,
                    trailing(&self.denominator_node)?,
                )
            } else {
                let mut current = |node: &NodeId| {
                    crate::analysis::checks::required(context, self, node, pid, &mut findings)
                };
                (
                    current(&self.numerator_node),
                    current(&self.denominator_node),
                )
            };
            let (Some(num), Some(denom)) = (num, denom) else {
                continue;
            };

            if denom < 0.0 {
                // Negative denominator → ratio undefined; surface explicitly
                // rather than silently passing (matches LeverageRangeCheck).
                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Coverage ratio undefined in {pid}: denominator = {denom:.2} (< 0)"
                    ),
                    period: Some(*pid),
                    materiality: Some(Materiality {
                        absolute: denom,
                        relative: None,
                        reference_value: denom,
                        reference_label: "denominator".to_string(),
                    }),
                    nodes: vec![self.numerator_node.clone(), self.denominator_node.clone()],
                    comparison: None,
                    coverage: false,
                });
                continue;
            }
            if denom == 0.0 {
                // No debt service to cover this period — nothing to test.
                continue;
            }

            let ratio = num / denom;
            if !ratio.is_finite() {
                return Err(Error::eval(format!(
                    "Coverage ratio is not finite in {pid}"
                )));
            }

            let severity = if ratio < self.min_error {
                Some(Severity::Error)
            } else if ratio < self.min_warning {
                Some(Severity::Warning)
            } else {
                None
            };

            if let Some(sev) = severity {
                let floor = if sev == Severity::Error {
                    self.min_error
                } else {
                    self.min_warning
                };

                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: sev,
                    message: format!(
                        "Coverage ratio {ratio:.2}x in {pid} below {sev:?} floor {floor:.2}x",
                    ),
                    period: Some(*pid),
                    materiality: Some(Materiality {
                        absolute: ratio,
                        relative: None,
                        reference_value: denom,
                        reference_label: "denominator".to_string(),
                    }),
                    nodes: vec![self.numerator_node.clone(), self.denominator_node.clone()],
                    comparison: None,
                    coverage: false,
                });
            }
        }

        let evaluated = context.periods().len();
        Ok(CheckResult::new(self, evaluated, findings, Vec::new()))
    }
}
