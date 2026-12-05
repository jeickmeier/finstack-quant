//! Closed-loop covenant specifications and statement observation bindings.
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
use finstack_quant_covenants::{CovenantEngine, CovenantSpec, CovenantWaiver};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

/// Comparable units of an elected statement observation bound to a covenant metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    /// Returns a build error when `specs` is empty, `CovenantEngine::validate`
    /// fails, any binding names an empty node id, or `consequence_targets` is
    /// invalid.
    pub fn validate(&self) -> Result<()> {
        if self.specs.is_empty() {
            return Err(Error::build(
                "CapitalStructureCovenantsSpec: `specs` must list at least one covenant.",
            ));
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
