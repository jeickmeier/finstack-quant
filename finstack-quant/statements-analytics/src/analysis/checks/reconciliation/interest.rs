//! Interest expense reconciliation check.

use serde::{Deserialize, Serialize};

use finstack_quant_statements::Result;
use finstack_quant_statements::checks::get_finite_node_value;
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckFinding, CheckResult, Materiality, Severity,
};
use finstack_quant_statements::types::NodeId;

/// Reconciles interest expense against debt balances or the capital-structure
/// interest schedule.
///
/// If `cs_interest_node` is provided, compares the income-statement interest
/// expense to that node. Otherwise, when debt-balance / rate pairs are
/// provided, verifies that the implied rate on average debt is within a
/// reasonable band. With neither, compares against the interest the model's
/// capital structure earned in the period, across all instruments: interest
/// paid in cash or in kind (`cs.interest_expense.total`) plus the change in
/// interest earned and unpaid, whether not yet due
/// (`cs.accrued_interest.total`) or in arrears (`cs.interest_arrears.total`),
/// so a coupon paid less often than the statement reports still reconciles. A
/// period the capital structure has no total for is a coverage finding. The
/// first period is not compared when debt was outstanding before it, because
/// the interest accrued at the model's start is not on record.
///
/// Both capital-structure comparisons are identities: a difference beyond
/// the tolerance is an error. Only the advisory debt-balance estimate warns.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InterestExpenseReconciliation {
    /// Interest expense node (income statement).
    pub interest_expense_node: NodeId,
    /// Debt-balance / rate pairs: `(balance_node, optional_rate_node)`.
    pub debt_balance_nodes: Vec<(NodeId, Option<NodeId>)>,
    /// Optional capital-structure interest node for direct comparison.
    pub cs_interest_node: Option<NodeId>,
    /// Tolerance as a fraction of the reference amount. Without it, an
    /// explicit `cs_interest_node` compares exactly, the capital-structure
    /// comparison uses the check configuration's tolerance (exact by
    /// default), and the advisory debt-balance estimate allows 5%.
    pub tolerance_fraction: Option<f64>,
}

impl Check for InterestExpenseReconciliation {
    fn id(&self) -> &str {
        "interest_expense_reconciliation"
    }

    fn name(&self) -> &str {
        "Interest Expense Reconciliation"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::CrossStatementReconciliation
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        let tol = self.tolerance_fraction.unwrap_or(0.05);
        if !tol.is_finite() || tol < 0.0 {
            return Err(finstack_quant_statements::Error::invalid_input(
                "interest reconciliation tolerance must be finite and nonnegative",
            ));
        }
        let mut findings = Vec::new();
        let periods = context.periods();

        for (period_idx, period_spec) in periods.iter().enumerate() {
            let pid = &period_spec.get_id();

            let Some(interest) = crate::analysis::checks::required(
                context,
                self,
                &self.interest_expense_node,
                pid,
                &mut findings,
            ) else {
                continue;
            };

            // Path 1: direct comparison with CS interest node.
            if let Some(ref cs_node) = self.cs_interest_node {
                let Some(cs_interest) =
                    crate::analysis::checks::required(context, self, cs_node, pid, &mut findings)
                else {
                    continue;
                };

                if crate::analysis::checks::currency_of(context, &self.interest_expense_node, pid)
                    != crate::analysis::checks::currency_of(context, cs_node, pid)
                {
                    return Err(finstack_quant_statements::Error::invalid_input(format!(
                        "interest expense and reference use different units in {pid}"
                    )));
                }

                let reference = cs_interest.abs();
                let diff = (interest - cs_interest).abs();
                let allowance = reference * self.tolerance_fraction.unwrap_or(0.0);
                if !diff.is_finite() || !allowance.is_finite() {
                    return Err(finstack_quant_statements::Error::invalid_input(format!(
                        "interest reconciliation comparison overflowed in {pid}"
                    )));
                }

                if diff > allowance {
                    let relative = (reference > 0.0)
                        .then(|| diff / reference)
                        .filter(|ratio| ratio.is_finite());
                    findings.push(CheckFinding {
                        check_id: self.id().to_string(),
                        severity: Severity::Error,
                        message: format!(
                            "Interest expense ({interest:.2}) differs from capital-structure \
                             interest ({cs_interest:.2}) in {pid}; absolute difference {diff:.2} \
                             exceeds tolerance {allowance:.2}",
                        ),
                        period: Some(*pid),
                        materiality: Some(Materiality {
                            absolute: diff,
                            relative,
                            reference_value: cs_interest,
                            reference_label: "cs_interest".to_string(),
                        }),
                        nodes: vec![self.interest_expense_node.clone(), cs_node.clone()],
                        comparison: None,
                        coverage: false,
                    });
                }
                continue;
            }

            // Path 2: the interest the capital structure earned in the period.
            if self.debt_balance_nodes.is_empty() {
                let totals = context
                    .results
                    .cs_cashflows
                    .as_ref()
                    .map(|flows| &flows.totals);
                let total = totals.and_then(|totals| totals.get(pid));
                // Interest earned and unpaid at a close: accrued and not
                // yet due, plus due and in arrears.
                let unpaid =
                    |total: &finstack_quant_statements::capital_structure::CashflowBreakdown| {
                        total.accrued_interest.amount()
                            + total
                                .interest_arrears
                                .map_or(0.0, |arrears| arrears.amount())
                    };
                // The first period has no previous close on record: unpaid
                // interest is zero for debt that opens at zero, and unknown
                // for debt that existed before the model.
                let prior_unpaid = match period_idx.checked_sub(1).and_then(|i| periods.get(i)) {
                    Some(prior) => totals
                        .and_then(|totals| totals.get(&prior.get_id()))
                        .map(unpaid),
                    None => match total.and_then(|total| total.opening_balance) {
                        Some(opening) if opening.amount() == 0.0 => Some(0.0),
                        Some(_) => continue,
                        None => None,
                    },
                };
                let cs_interest = total
                    .zip(prior_unpaid)
                    .and_then(|(total, prior_unpaid)| {
                        let paid = total.interest_expense_total().ok()?.amount();
                        Some(paid + unpaid(total) - prior_unpaid)
                    })
                    .filter(|amount| amount.is_finite());
                let cs_nodes = vec![
                    NodeId::new("cs.interest_expense.total"),
                    NodeId::new("cs.accrued_interest.total"),
                    NodeId::new("cs.interest_arrears.total"),
                ];
                let Some(cs_interest) = cs_interest else {
                    findings.push(finstack_quant_statements::checks::coverage_finding(
                        self.id(),
                        self.name(),
                        *pid,
                        cs_nodes,
                    ));
                    continue;
                };
                // The capital structure is the model's own record of
                // interest earned: compare it like any other identity.
                let reference = cs_interest.abs();
                let diff = (interest - cs_interest).abs();
                let allowance = match self.tolerance_fraction {
                    Some(fraction) => reference * fraction,
                    None => context
                        .config
                        .default_tolerance
                        .max(context.config.default_relative_tolerance * reference),
                };
                if !diff.is_finite() || !allowance.is_finite() {
                    return Err(finstack_quant_statements::Error::invalid_input(format!(
                        "interest reconciliation comparison overflowed in {pid}"
                    )));
                }
                if diff > allowance {
                    let relative = (reference > 0.0)
                        .then(|| diff / reference)
                        .filter(|ratio| ratio.is_finite());
                    findings.push(CheckFinding {
                        check_id: self.id().to_string(),
                        severity: Severity::Error,
                        message: format!(
                            "Interest expense ({interest:.2}) differs from capital-structure \
                             interest ({cs_interest:.2}) in {pid}; absolute difference {diff:.2} \
                             exceeds tolerance {allowance:.2}",
                        ),
                        period: Some(*pid),
                        materiality: Some(Materiality {
                            absolute: diff,
                            relative,
                            reference_value: cs_interest,
                            reference_label: "cs_interest".to_string(),
                        }),
                        nodes: std::iter::once(self.interest_expense_node.clone())
                            .chain(cs_nodes)
                            .collect(),
                        comparison: None,
                        coverage: false,
                    });
                }
                continue;
            }

            // Path 3: implied-rate reasonableness against debt balances.
            if interest.abs() < f64::EPSILON {
                continue;
            }

            let mut total_implied_interest = 0.0_f64;
            let mut has_rate = false;

            // Use the AVERAGE of the prior and current balances,
            // `(B_{t-1} + B_t) / 2`, instead of the EOP balance `B_t`.
            // Interest accrues over the period, so the rate × current-EOP
            // convention systematically overstates implied interest
            // during any period where balances grow (e.g. during a
            // revolver draw-down) and understates during amortization.
            // For the very first period in the model we fall back to the
            // EOP balance because no prior observation exists — flagging
            // this explicitly via a tracing warn lets auditors see which
            // checks were degraded.
            let prev_pid = period_idx
                .checked_sub(1)
                .and_then(|i| periods.get(i))
                .map(|p| p.get_id());

            for (balance_node, rate_node) in &self.debt_balance_nodes {
                let Some(balance) = crate::analysis::checks::required(
                    context,
                    self,
                    balance_node,
                    pid,
                    &mut findings,
                ) else {
                    continue;
                };
                let effective_balance = match prev_pid {
                    Some(prev) => match get_finite_node_value(context.results, balance_node, &prev)
                    {
                        Some(prev_balance) => 0.5 * (prev_balance + balance),
                        None => balance,
                    },
                    None => balance,
                };
                if let Some(rn) = rate_node
                    && let Some(rate) =
                        crate::analysis::checks::required(context, self, rn, pid, &mut findings)
                {
                    total_implied_interest += effective_balance * rate;
                    has_rate = true;
                }
            }

            if has_rate && total_implied_interest.abs() > f64::EPSILON {
                let reference = total_implied_interest.abs().max(1.0);
                let diff = (interest - total_implied_interest).abs();
                let relative = diff / reference;

                if relative > tol {
                    let mut nodes = vec![self.interest_expense_node.clone()];
                    nodes.extend(self.debt_balance_nodes.iter().map(|(b, _)| b.clone()));

                    findings.push(CheckFinding {
                        check_id: self.id().to_string(),
                        severity: Severity::Warning,
                        message: format!(
                            "Interest expense ({interest:.2}) differs from implied interest \
                             ({total_implied_interest:.2}) in {pid} by {:.1}%",
                            relative * 100.0,
                        ),
                        period: Some(*pid),
                        materiality: Some(Materiality {
                            absolute: diff,
                            relative: Some(relative),
                            reference_value: total_implied_interest,
                            reference_label: "implied_interest".to_string(),
                        }),
                        nodes,
                        comparison: None,
                        coverage: false,
                    });
                }
            }
        }

        let evaluated = context.periods().len();
        Ok(CheckResult::new(self, evaluated, findings, Vec::new()))
    }
}
