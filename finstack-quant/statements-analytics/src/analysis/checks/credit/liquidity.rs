//! Liquidity-runway check.

use serde::{Deserialize, Serialize};

use finstack_quant_statements::Result;
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckFinding, CheckResult, Materiality, Severity,
};
use finstack_quant_statements::types::NodeId;

/// Estimates the liquidity runway in months and flags periods that fall
/// below configurable warning and error thresholds.
///
/// The burn node is interpreted as cash burn **per model period**; the
/// runway is converted to months using the model's period cadence:
/// `months = (cash / burn_per_period) * (12 / slots_per_year)` — e.g. a
/// quarterly model with `cash / burn = 2` periods of runway reports 6
/// months. Daily and weekly models have no fixed month length, so the check
/// errors on them.
///
/// Negative cash is a liquidity failure regardless of the burn rate.
/// Otherwise, periods with non-positive cash burn have no finite runway.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LiquidityRunwayCheck {
    /// Cash balance node.
    pub cash_node: NodeId,
    /// Cash burn rate node (positive = burning cash).
    pub cash_burn_node: NodeId,
    /// Minimum runway (in months) before a warning.
    pub min_months_warning: f64,
    /// Minimum runway (in months) before an error.
    pub min_months_error: f64,
}

impl Check for LiquidityRunwayCheck {
    fn id(&self) -> &str {
        "liquidity_runway"
    }

    fn name(&self) -> &str {
        "Liquidity Runway"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::CreditReasonableness
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        let mut findings = Vec::new();

        for period_spec in context.periods() {
            let pid = &period_spec.get_id();

            let Some(cash) = crate::analysis::checks::required(
                context,
                self,
                &self.cash_node,
                pid,
                &mut findings,
            ) else {
                continue;
            };
            if cash < 0.0 {
                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: Severity::Error,
                    message: format!("Negative cash balance in {pid}: {cash}"),
                    period: Some(*pid),
                    materiality: None,
                    nodes: vec![self.cash_node.clone()],
                    comparison: None,
                    coverage: false,
                });
                continue;
            }
            let Some(burn) = crate::analysis::checks::required(
                context,
                self,
                &self.cash_burn_node,
                pid,
                &mut findings,
            ) else {
                continue;
            };

            if burn <= 0.0 {
                continue;
            }

            // `cash / burn` is the runway in *model periods*; convert to
            // months with the calendar partition (12 / slots per year). Days
            // and weeks have no fixed month length.
            let slots = pid.kind().slots_per_year().ok_or_else(|| {
                finstack_quant_statements::Error::invalid_input(format!(
                    "liquidity runway in months needs monthly or coarser periods, not {}",
                    pid.kind()
                ))
            })?;
            let months = (cash / burn) * (12.0 / f64::from(slots));

            let severity = if months < self.min_months_error {
                Some(Severity::Error)
            } else if months < self.min_months_warning {
                Some(Severity::Warning)
            } else {
                None
            };

            if let Some(sev) = severity {
                let floor = if sev == Severity::Error {
                    self.min_months_error
                } else {
                    self.min_months_warning
                };

                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: sev,
                    message: format!(
                        "Liquidity runway {months:.1} months in {pid} below \
                         {sev:?} threshold {floor:.1} months",
                    ),
                    period: Some(*pid),
                    materiality: Some(Materiality {
                        absolute: months,
                        relative: None,
                        reference_value: burn,
                        reference_label: "cash_burn".to_string(),
                    }),
                    nodes: vec![self.cash_node.clone(), self.cash_burn_node.clone()],
                    comparison: None,
                    coverage: false,
                });
            }
        }

        let evaluated = context.periods().len();
        Ok(CheckResult::new(self, evaluated, findings, Vec::new()))
    }
}
