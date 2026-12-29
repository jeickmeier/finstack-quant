//! Dividend reconciliation check.

use serde::{Deserialize, Serialize};

use finstack_quant_statements::Result;
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckComparison, CheckContext, CheckFinding, CheckResult, DatedOpening,
    Materiality, Severity, SignConventionPolicy,
};
use finstack_quant_statements::types::NodeId;

/// Verifies that dividends paid in cash equal the dividends charged against
/// equity, bridged by the movement in dividends payable when one is
/// mapped.
///
/// Expected cash paid is the declared dividend plus opening dividends
/// payable less closing dividends payable: USD 5 opening payable, USD 30
/// declared and USD 12 closing payable give USD 23 of expected cash paid.
/// Without a payable, declared and cash dividends must match in the same
/// period. A difference beyond the tolerance is an error. A period missing
/// any required value, including the opening payable of the first period,
/// is not compared and reports a coverage finding.
///
/// # Sign convention
///
/// Both dividend nodes carry [`SignConventionPolicy::MagnitudePositive`] by
/// default; under [`SignConventionPolicy::InflowPositive`] both carry the
/// same signed outflow. Dividends payable is a liability balance stated
/// positive under either convention.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendReconciliation {
    /// Dividends paid node (cash flow statement, financing).
    pub dividends_cf_node: NodeId,
    /// Dividends node (equity / retained earnings schedule).
    pub dividends_equity_node: NodeId,
    /// Dividends payable bridging declaration and payment in different
    /// periods; `None` requires them to fall in the same period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividends_payable: Option<DividendsPayable>,
    /// Absolute tolerance override; falls back to
    /// [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
    pub tolerance: Option<f64>,
    /// Sign convention applied to both dividend inputs. Defaults to
    /// [`SignConventionPolicy::MagnitudePositive`].
    #[serde(default)]
    pub sign_convention: SignConventionPolicy,
}

/// The dividends payable balance of a [`DividendReconciliation`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendsPayable {
    /// Period-end dividends payable node (balance sheet liability).
    pub node: NodeId,
    /// Dividends payable at the start of the model's first period; the
    /// first period is not compared without it. Each later period opens at
    /// the immediately preceding period's close.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<DatedOpening>,
}

impl Check for DividendReconciliation {
    fn id(&self) -> &str {
        "dividend_reconciliation"
    }

    fn name(&self) -> &str {
        "Dividend Reconciliation"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::CrossStatementReconciliation
    }

    fn execute(&self, context: &CheckContext) -> Result<CheckResult> {
        let tolerance = self.tolerance.unwrap_or(context.config.default_tolerance);
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(finstack_quant_statements::Error::invalid_input(
                "dividend reconciliation tolerance must be finite and nonnegative",
            ));
        }
        let periods = context.periods();
        if let (Some(payable), Some(first)) = (&self.dividends_payable, periods.first())
            && let Some(opening) = &payable.opening
            && opening.date != first.get_start()
        {
            return Err(finstack_quant_statements::Error::invalid_input(format!(
                "{}: opening dividends payable is dated {} but the first period starts on {}",
                self.id(),
                opening.date,
                first.get_start()
            )));
        }
        let mut findings = Vec::new();
        let mut comparisons = Vec::new();

        for (index, period_spec) in periods.iter().enumerate() {
            let pid = &period_spec.get_id();

            // Every side is read so a period missing several values names
            // each gap.
            let div_cf = crate::analysis::checks::required(
                context,
                self,
                &self.dividends_cf_node,
                pid,
                &mut findings,
            );
            let div_eq = crate::analysis::checks::required(
                context,
                self,
                &self.dividends_equity_node,
                pid,
                &mut findings,
            );
            let currency =
                crate::analysis::checks::currency_of(context, &self.dividends_cf_node, pid);
            let bridge = match &self.dividends_payable {
                None => Some(0.0),
                Some(payable) => {
                    let closing = crate::analysis::checks::required(
                        context,
                        self,
                        &payable.node,
                        pid,
                        &mut findings,
                    );
                    let opening = match index.checked_sub(1) {
                        None => match &payable.opening {
                            Some(opening) => Some(opening.value.value()),
                            None => {
                                findings.push(finstack_quant_statements::checks::coverage_finding(
                                    self.id(),
                                    self.name(),
                                    *pid,
                                    vec![payable.node.clone()],
                                ));
                                None
                            }
                        },
                        Some(prior) if periods[prior].get_end() == period_spec.get_start() => {
                            crate::analysis::checks::required(
                                context,
                                self,
                                &payable.node,
                                &periods[prior].get_id(),
                                &mut findings,
                            )
                        }
                        Some(_) => {
                            findings.push(finstack_quant_statements::checks::coverage_finding(
                                self.id(),
                                self.name(),
                                *pid,
                                vec![payable.node.clone()],
                            ));
                            None
                        }
                    };
                    opening
                        .zip(closing)
                        .map(|(opening, closing)| opening - closing)
                }
            };
            let (Some(div_cf), Some(div_eq), Some(bridge)) = (div_cf, div_eq, bridge) else {
                continue;
            };
            let mut units = vec![crate::analysis::checks::currency_of(
                context,
                &self.dividends_equity_node,
                pid,
            )];
            if let Some(payable) = &self.dividends_payable {
                units.push(crate::analysis::checks::currency_of(
                    context,
                    &payable.node,
                    pid,
                ));
                if index == 0
                    && let Some(opening) = &payable.opening
                {
                    units.push(opening.value.currency());
                }
            }
            if units.iter().any(|unit| *unit != currency) {
                return Err(finstack_quant_statements::Error::invalid_input(format!(
                    "{}: cash dividends, declared dividends and dividends payable use \
                     different units in {pid}",
                    self.id()
                )));
            }

            // Flag magnitude-positive violations.
            if let Some(f) = self.sign_convention.validate(
                div_cf,
                self.dividends_cf_node.as_str(),
                Some(*pid),
                self.id(),
            ) {
                findings.push(f);
            }
            if let Some(f) = self.sign_convention.validate(
                div_eq,
                self.dividends_equity_node.as_str(),
                Some(*pid),
                self.id(),
            ) {
                findings.push(f);
            }

            // A fall in the payable is cash paid beyond the declaration.
            let expected = match self.sign_convention {
                SignConventionPolicy::MagnitudePositive => div_eq + bridge,
                SignConventionPolicy::InflowPositive => div_eq - bridge,
            };
            let diff = div_cf - expected;
            if !diff.is_finite() {
                return Err(finstack_quant_statements::Error::invalid_input(format!(
                    "{}: dividend comparison overflowed in {pid}",
                    self.id()
                )));
            }
            let comparison = CheckComparison::from_floats(
                "dividends_reconciliation",
                *pid,
                currency,
                (div_cf, expected, tolerance),
            )?;
            comparisons.push(comparison.clone());

            if diff.abs() > tolerance {
                let reference = expected.abs().max(1.0);
                let relative = (diff / reference).abs();
                let mut nodes = vec![
                    self.dividends_cf_node.clone(),
                    self.dividends_equity_node.clone(),
                ];
                nodes.extend(self.dividends_payable.iter().map(|p| p.node.clone()));

                findings.push(CheckFinding {
                    check_id: self.id().to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Dividends do not reconcile in {pid}: cash paid ({div_cf:.2}) != \
                         expected ({expected:.2}), difference = {diff:.2}"
                    ),
                    period: Some(*pid),
                    materiality: Some(Materiality {
                        absolute: diff.abs(),
                        relative: Some(relative),
                        reference_value: expected,
                        reference_label: "expected_dividends_paid".to_string(),
                    }),
                    nodes,
                    comparison: Some(comparison),
                    coverage: false,
                });
            }
        }

        let evaluated = periods.len();
        Ok(CheckResult::new(self, evaluated, findings, comparisons))
    }
}
