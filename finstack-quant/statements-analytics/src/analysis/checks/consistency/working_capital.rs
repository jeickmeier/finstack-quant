//! Working-capital consistency check.

use serde::{Deserialize, Serialize};

use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckFinding, CheckResult, Materiality, Severity,
};
use finstack_quant_statements::types::NodeId;
use finstack_quant_statements::{Error, Result};

/// Verifies that the change in working capital on the cash flow statement
/// equals the negative delta of net working capital on the balance sheet.
///
/// NWC = Σ current_assets − Σ current_liabilities.
/// Expected WC change on CFS = −(NWC_t − NWC_{t−1}).
///
/// Skips the first period because no prior balance is available. A missing
/// balance makes coverage incomplete; a mismatch beyond tolerance fails.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WorkingCapitalConsistency {
    /// Working-capital change node from the cash flow statement.
    pub wc_change_cf_node: NodeId,
    /// Current-asset nodes from the balance sheet.
    pub current_assets_nodes: Vec<NodeId>,
    /// Current-liability nodes from the balance sheet.
    pub current_liabilities_nodes: Vec<NodeId>,
    /// Tolerance override; falls back to
    /// [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
    pub tolerance: Option<f64>,
}

impl Check for WorkingCapitalConsistency {
    fn id(&self) -> &str {
        "working_capital_consistency"
    }

    fn name(&self) -> &str {
        "Working Capital Consistency"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::InternalConsistency
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        let tolerance = self.tolerance.unwrap_or(context.config.default_tolerance);
        let mut findings = Vec::new();
        let mut evaluated = 0;
        let periods = context.periods();

        'period: for i in 1..periods.len() {
            let prev_pid = &periods[i - 1].get_id();
            let curr_pid = &periods[i].get_id();
            for node in self
                .current_assets_nodes
                .iter()
                .chain(&self.current_liabilities_nodes)
            {
                crate::analysis::units::validate_matching_units(
                    context.results,
                    self.wc_change_cf_node.as_str(),
                    node.as_str(),
                    curr_pid,
                )?;
                if crate::analysis::units::node_unit_at(context.results, node.as_str(), prev_pid)?
                    != crate::analysis::units::node_unit_at(
                        context.results,
                        node.as_str(),
                        curr_pid,
                    )?
                {
                    return Err(Error::invalid_input(format!(
                        "Working-capital node '{node}' must retain its type and currency between {prev_pid} and {curr_pid}"
                    )));
                }
            }

            let Some(wc_cf) = crate::analysis::checks::required(
                context,
                self,
                &self.wc_change_cf_node,
                curr_pid,
                &mut findings,
            ) else {
                continue;
            };

            let mut balances = [0.0; 2];
            for (pid, balance) in [prev_pid, curr_pid].into_iter().zip(&mut balances) {
                for (nodes, sign) in [
                    (&self.current_assets_nodes, 1.0),
                    (&self.current_liabilities_nodes, -1.0),
                ] {
                    for node in nodes {
                        let Some(amount) = crate::analysis::checks::required(
                            context,
                            self,
                            node,
                            pid,
                            &mut findings,
                        ) else {
                            continue 'period;
                        };
                        *balance += sign * amount;
                    }
                }
            }
            let expected_wc_change = balances[0] - balances[1];
            let diff = wc_cf - expected_wc_change;

            if !diff.is_finite() {
                return Err(Error::eval(format!(
                    "Working-capital check requires finite balances and differences in {curr_pid}"
                )));
            }
            evaluated += 1;

            if diff.abs() > tolerance {
                let reference = expected_wc_change.abs().max(1.0);
                let relative = (diff / reference).abs();
                if !relative.is_finite() {
                    return Err(Error::eval(format!(
                        "Working-capital relative difference is not finite in {curr_pid}"
                    )));
                }

                let mut nodes = vec![self.wc_change_cf_node.clone()];
                nodes.extend(self.current_assets_nodes.iter().cloned());
                nodes.extend(self.current_liabilities_nodes.iter().cloned());

                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "WC change on CFS ({wc_cf:.2}) != −ΔNWC ({expected_wc_change:.2}) \
                         in {curr_pid}, difference = {diff:.2}"
                    ),
                    period: Some(*curr_pid),
                    materiality: Some(Materiality {
                        absolute: diff.abs(),
                        relative: Some(relative),
                        reference_value: expected_wc_change,
                        reference_label: "expected_wc_change".to_string(),
                    }),
                    nodes,
                    comparison: None,
                    coverage: false,
                });
            }
        }

        Ok(CheckResult::new(self, evaluated, findings, Vec::new()))
    }
}
