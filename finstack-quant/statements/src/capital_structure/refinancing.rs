//! Refinancing: new debt issued to retire old debt.

use crate::error::{Error, Result};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use serde::{Deserialize, Serialize};

/// New debt that retires one old debt in full, if the borrower qualifies.
///
/// The replacement is an ordinary debt instrument of the capital structure,
/// written in full. Its issue date is the refinancing date and its principal is a
/// maximum: the engine issues only what is needed, and nothing before that date or
/// when the refinancing does not happen.
///
/// On the retired debt's maturity the replacement pays the final principal. On an
/// earlier date the retired debt ends there: its remaining principal, its call
/// premium and the interest earned so far fall due. The replacement pays the
/// principal and the premium, and the company pays the interest from its own cash.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_statements::capital_structure::{
///     RefinancingGate, RefinancingLimit, RefinancingSpec,
/// };
///
/// // Refinance only if leverage closed the previous period at 5.0x or below.
/// let refinancing = RefinancingSpec {
///     retires: "TERM-LOAN-B".to_string(),
///     replacement: "NEW-TERM-LOAN".to_string(),
///     gate: Some(RefinancingGate {
///         metric: "leverage".to_string(),
///         limit: RefinancingLimit::AtMost(5.0),
///     }),
///     new_money: None,
/// };
/// refinancing.validate()?;
/// # Ok::<(), finstack_quant_statements::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefinancingSpec {
    /// Id of the debt to repay: a term loan, a bond or a deterministic revolver.
    pub retires: String,
    /// Id of the new debt: a bond, or a term loan funded in one draw. It is in the
    /// currency of the retired debt.
    pub replacement: String,
    /// Test the borrower must pass. Without one the refinancing always goes ahead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<RefinancingGate>,
    /// Cash to raise on top of the refinancing, in the replacement's currency. It
    /// joins the period's cash pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_money: Option<Money>,
}

/// The test a borrower must pass to refinance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefinancingGate {
    /// Node or formula read at the close of the period before the refinancing. It
    /// may read that period's `cs.*` amounts.
    pub metric: String,
    /// Limit in the units of `metric`.
    pub limit: RefinancingLimit,
}

/// Limit of a [`RefinancingGate`]. A metric exactly on the limit passes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefinancingLimit {
    /// The metric must not exceed the limit, for example leverage.
    AtMost(f64),
    /// The metric must reach the limit, for example interest coverage.
    AtLeast(f64),
}

impl RefinancingLimit {
    /// Whether `metric` passes.
    ///
    /// # Arguments
    ///
    /// * `metric` - Value in the units of the limit.
    #[must_use]
    pub fn admits(self, metric: f64) -> bool {
        match self {
            Self::AtMost(limit) => metric <= limit,
            Self::AtLeast(limit) => metric >= limit,
        }
    }
}

impl RefinancingSpec {
    /// Validate the rule on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error for an empty id or metric, a debt that replaces
    /// itself, a limit that is not finite, or negative new money.
    pub fn validate(&self) -> Result<()> {
        if self.retires.trim().is_empty() || self.replacement.trim().is_empty() {
            return Err(Error::build(
                "RefinancingSpec: `retires` and `replacement` must each name a debt instrument.",
            ));
        }
        if self.retires == self.replacement {
            return Err(Error::build(format!(
                "RefinancingSpec: '{}' cannot replace itself.",
                self.retires
            )));
        }
        if let Some(gate) = &self.gate {
            if gate.metric.trim().is_empty() {
                return Err(Error::build(format!(
                    "RefinancingSpec: the gate of '{}' needs a `metric`: a node or formula.",
                    self.replacement
                )));
            }
            let (RefinancingLimit::AtMost(limit) | RefinancingLimit::AtLeast(limit)) = gate.limit;
            if !limit.is_finite() {
                return Err(Error::build(format!(
                    "RefinancingSpec: the gate limit of '{}' must be finite, got {limit}.",
                    self.replacement
                )));
            }
        }
        if let Some(new_money) = self.new_money
            && new_money.amount() < 0.0
        {
            return Err(Error::build(format!(
                "RefinancingSpec: `new_money` of '{}' cannot be negative, got {new_money}.",
                self.replacement
            )));
        }
        Ok(())
    }
}

/// Whether a refinancing happened, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefinancingStatus {
    /// The replacement was issued.
    Issued,
    /// The gate metric was on the wrong side of its limit.
    GateFailed,
    /// The gate metric had no value at the previous close, or there was no
    /// previous period.
    GateUnavailable,
    /// An early refinancing needed more than the replacement's maximum. At
    /// maturity the maximum is issued instead and `uncovered` is the rest.
    MaximumTooSmall,
    /// The retired debt could not be called on the date.
    NotCallable,
    /// The retired debt had no principal left.
    NothingToRetire,
}

/// What became of one refinancing on its date.
///
/// The amounts are zero unless the status says that the replacement was issued.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefinancingOutcome {
    /// Id of the retired debt.
    pub retires: String,
    /// Id of the replacement.
    pub replacement: String,
    /// Refinancing date: the replacement's issue date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Whether it happened.
    pub status: RefinancingStatus,
    /// Gate metric at the previous close, when there is a gate and a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_value: Option<f64>,
    /// Principal of the replacement.
    pub issued: Money,
    /// Cash raised, after the replacement's discount and before its upfront fees.
    pub proceeds: Money,
    /// Upfront fees of the replacement, paid from the proceeds.
    pub fees: Money,
    /// Principal of the retired debt paid from the proceeds.
    pub principal_repaid: Money,
    /// Call premium paid from the proceeds, negative for a call below par.
    pub premium: Money,
    /// Principal due on the date that the proceeds did not cover. It stays an
    /// ordinary claim on the company's cash.
    pub uncovered: Money,
    /// Proceeds left for the company: the new money, and any part of a cent by
    /// which the issue was rounded up.
    pub new_money: Money,
}
