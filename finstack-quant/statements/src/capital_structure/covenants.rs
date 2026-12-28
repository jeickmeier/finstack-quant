//! Closed-loop covenant specifications, statement observation bindings, and
//! the [`TermLoanConsequenceAdapter`] target.
//!
//! [`CovenantObservationBinding`] and [`CovenantStatementUnit`] map contractual
//! covenant metric identifiers onto explicitly unit-checked statement nodes.
//! [`CapitalStructureCovenantsSpec`] embeds maintenance covenants directly in
//! [`CapitalStructureSpec`](crate::types::CapitalStructureSpec) so breaches
//! detected at the end of period `t` automatically apply consequences from
//! period `t + 1` onward while preserving DAG acyclicity.

use crate::capital_structure::FacilitySelection;
use crate::error::{Error, Result};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_covenants::{
    ConsequenceConflictPolicy, ConsequenceTarget, ConsequenceTargetError, CovenantConsequence,
    CovenantEngine, CovenantSpec, CovenantWaiver,
};
use finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep;
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    TermLoan, TermLoanCovenantEvents,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

/// Comparable units of an elected statement observation bound to a covenant metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CovenantStatementUnit {
    /// Scalar ratio in turns or decimal fraction (for example `4.2` for 4.2x
    /// leverage or `0.65` for 65% LTV).
    Ratio,
    /// Monetary amount whose denomination must match the covenant terms.
    Money {
        /// Expected consistent ISO reporting currency.
        currency: Currency,
    },
}

/// Bind one contractual covenant metric, denominator, or springing trigger to a named statement node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantObservationBinding {
    /// Exact statement node identifier, with no name fallback.
    pub node: String,
    /// Expected monetary or ratio units.
    pub unit: CovenantStatementUnit,
}

/// Closed-loop maintenance covenant package attached to a [`CapitalStructureSpec`](crate::types::CapitalStructureSpec).
///
/// Each period is evaluated in two DAG-safe passes (pre-waterfall, waterfall,
/// post-waterfall); after Pass 2 completes and all statement and `cs.*` metrics
/// are final, the engine evaluates maintenance covenants at period close.
/// Uncured breaches past their cure deadline apply their contractual
/// consequences starting in the next period without creating
/// any same-period circularity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureCovenantsSpec {
    /// Financial and operational covenant specifications tested each period.
    pub specs: Vec<CovenantSpec>,
    /// Explicit statement node bindings for every metric, denominator, and
    /// springing condition referenced by `specs`.
    pub bindings: BTreeMap<String, CovenantObservationBinding>,
    /// Optional lender waivers and threshold amendments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<CovenantWaiver>,
    /// Eligible facilities (term loans and/or revolvers) that receive
    /// instrument-level consequences (`RateIncrease`, `DrawStop`,
    /// `AccelerateMaturity`, `Default`).
    pub consequence_targets: FacilitySelection,
    /// Agreement-specified policy governing competing breach consequences.
    pub conflict_policy: ConsequenceConflictPolicy,
    /// Whether uncured breaches automatically enforce their consequences on
    /// subsequent periods. Defaults to `true`.
    #[serde(default = "default_true")]
    pub enforce_consequences: bool,
}

impl CapitalStructureCovenantsSpec {
    /// Build a validated [`CovenantEngine`] initialized from `specs` and `waivers`.
    ///
    /// # Errors
    ///
    /// Returns a build error when any covenant specification, waiver, binding,
    /// or target facility selection is invalid.
    pub fn build_engine(&self) -> Result<CovenantEngine> {
        self.validate()?;
        let mut engine = CovenantEngine::new(self.specs.clone());
        for waiver in &self.waivers {
            engine.add_waiver(waiver.clone());
        }
        engine
            .validate()
            .map_err(|err| Error::build(format!("CapitalStructureCovenantsSpec: {err}")))?;
        Ok(engine)
    }

    /// Validate the covenant package on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when `specs` is empty, any spec uses a non-maintenance
    /// scope, `CovenantEngine::validate` fails, any binding names an empty node
    /// id, or `consequence_targets` is invalid.
    pub fn validate(&self) -> Result<()> {
        if self.specs.is_empty() {
            return Err(Error::build(
                "CapitalStructureCovenantsSpec: `specs` must list at least one covenant.",
            ));
        }
        for spec in &self.specs {
            if spec.covenant.scope != finstack_quant_covenants::CovenantScope::Maintenance {
                return Err(Error::build(format!(
                    "CapitalStructureCovenantsSpec: covenant '{}' has scope {:?}; only maintenance covenants are supported in closed-loop statements.",
                    spec.covenant.label, spec.covenant.scope
                )));
            }
        }
        let mut engine = CovenantEngine::new(self.specs.clone());
        for waiver in &self.waivers {
            engine.add_waiver(waiver.clone());
        }
        engine
            .validate()
            .map_err(|err| Error::build(format!("CapitalStructureCovenantsSpec: {err}")))?;
        for (metric, binding) in &self.bindings {
            if metric.trim().is_empty() || binding.node.trim().is_empty() {
                return Err(Error::build(
                    "CapitalStructureCovenantsSpec: binding metric keys and node names must be non-empty.",
                ));
            }
        }
        self.consequence_targets
            .validate("covenants.consequence_targets")
    }
}

/// Clone-isolated [`ConsequenceTarget`] adapter over a [`TermLoan`].
///
/// Applies supported loan-level consequences (`RateIncrease` preserving
/// fractional basis points via [`MarginStep`], `DrawStop`, `BlockDistributions`,
/// and validated `AccelerateMaturity`) and defers consequences requiring richer
/// typed inputs (`Default`, `CashSweep`, `CashTrap`, and `RequireCollateral`)
/// with [`ConsequenceTargetError::MissingTypedInput`].
#[derive(Debug, Clone)]
pub struct TermLoanConsequenceAdapter {
    /// Underlying term loan mutated atomically on successful actions.
    pub loan: TermLoan,
    /// Whether equity distributions are blocked by a covenant breach.
    pub distributions_blocked: bool,
    /// Whether future draws are stopped by a covenant breach.
    pub draw_stopped: bool,
}

impl TermLoanConsequenceAdapter {
    /// Wrap a [`TermLoan`] with clean consequence flags.
    ///
    /// # Arguments
    ///
    /// * `loan` - Validated term loan instance to target.
    #[must_use]
    pub fn new(loan: TermLoan) -> Self {
        Self {
            loan,
            distributions_blocked: false,
            draw_stopped: false,
        }
    }
}

impl ConsequenceTarget for TermLoanConsequenceAdapter {
    fn target_id(&self) -> &str {
        self.loan.id.as_str()
    }

    fn current_maturity(&self) -> Option<Date> {
        Some(self.loan.maturity)
    }

    fn apply_consequence(
        &mut self,
        consequence: &CovenantConsequence,
        execution_date: Date,
    ) -> std::result::Result<(), ConsequenceTargetError> {
        match consequence {
            CovenantConsequence::RateIncrease { bp_increase } => {
                let events = self
                    .loan
                    .covenants
                    .get_or_insert_with(TermLoanCovenantEvents::default);
                if let Some(existing) = events
                    .margin_steps
                    .iter_mut()
                    .find(|step| step.date == execution_date)
                {
                    existing.delta_bp =
                        existing.delta_bp.checked_add(*bp_increase).ok_or_else(|| {
                            ConsequenceTargetError::Failed(
                                "margin step delta_bp overflow".to_owned(),
                            )
                        })?;
                } else {
                    let pos = events
                        .margin_steps
                        .partition_point(|step| step.date < execution_date);
                    events.margin_steps.insert(
                        pos,
                        MarginStep {
                            date: execution_date,
                            delta_bp: *bp_increase,
                        },
                    );
                }
                self.loan
                    .validate()
                    .map_err(|err| ConsequenceTargetError::Failed(err.to_string()))
            }
            CovenantConsequence::DrawStop => {
                let events = self
                    .loan
                    .covenants
                    .get_or_insert_with(TermLoanCovenantEvents::default);
                if let Err(pos) = events.draw_stop_dates.binary_search(&execution_date) {
                    events.draw_stop_dates.insert(pos, execution_date);
                }
                self.draw_stopped = true;
                self.loan
                    .validate()
                    .map_err(|err| ConsequenceTargetError::Failed(err.to_string()))
            }
            CovenantConsequence::BlockDistributions => {
                self.distributions_blocked = true;
                self.loan
                    .attributes
                    .meta
                    .insert("distributions_blocked".to_owned(), "true".to_owned());
                Ok(())
            }
            CovenantConsequence::AccelerateMaturity { new_maturity } => {
                if *new_maturity < execution_date {
                    return Err(ConsequenceTargetError::Failed(format!(
                        "accelerated maturity {new_maturity} precedes execution_date {execution_date}"
                    )));
                }
                if *new_maturity >= self.loan.maturity {
                    return Err(ConsequenceTargetError::Failed(format!(
                        "accelerated maturity {new_maturity} must be earlier than current maturity {}",
                        self.loan.maturity
                    )));
                }
                self.loan.maturity = *new_maturity;
                self.loan
                    .validate()
                    .map_err(|err| ConsequenceTargetError::Failed(err.to_string()))
            }
            CovenantConsequence::Default => Err(ConsequenceTargetError::MissingTypedInput(
                "term loan default requires explicit default/recovery terms".to_owned(),
            )),
            CovenantConsequence::CashSweep { .. } => Err(ConsequenceTargetError::MissingTypedInput(
                "term loan cash_sweep requires explicit cash-flow sweep base and payment schedule"
                    .to_owned(),
            )),
            CovenantConsequence::CashTrap { .. } => Err(ConsequenceTargetError::MissingTypedInput(
                "term loan cash_trap requires an explicit waterfall reserve account".to_owned(),
            )),
            CovenantConsequence::RequireCollateral { .. } => {
                Err(ConsequenceTargetError::MissingTypedInput(
                    "term loan require_collateral requires explicit collateral transfer terms"
                        .to_owned(),
                ))
            }
        }
    }
}
