//! Breach episodes, cure rules/evidence, consequence policies, and tracking log types.

use super::evaluation::{apply_comparison_rounding, satisfies_bound};
use super::types::{BoundKind, CovenantScope};
use super::value::{ComparisonRounding, CovenantValue, IndeterminateReason, ThresholdSource};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Consequence of a covenant breach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CovenantConsequence {
    /// Event of default.
    Default,
    /// Interest rate margin increase in exact basis points.
    RateIncrease {
        /// Exact non-negative increase in basis points (for example `"200"` or `"12.5"`).
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        bp_increase: Decimal,
    },
    /// Mandatory cash sweep of excess cash flow.
    CashSweep {
        /// Exact decimal fraction of excess cash flow to sweep, in `[0, 1]`.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        sweep_fraction: Decimal,
    },
    /// Block distributions to equity holders.
    BlockDistributions,
    /// Require additional collateral (record-only unless target supports typed collateral).
    RequireCollateral {
        /// Non-blank description of the collateral requirement.
        description: String,
    },
    /// Accelerate loan maturity date.
    AccelerateMaturity {
        /// New accelerated maturity date; must be `>= execution_date` and earlier than current maturity.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        new_maturity: Date,
    },
    /// Halt new delayed-draw term loan or revolving credit drawings while uncured.
    DrawStop,
    /// Trap post-debt-service cash in a reserve account (or retained cash) instead of equity.
    CashTrap {
        /// Optional reserve account ID in a waterfall; falls back to retained cash when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reserve_id: Option<String>,
        /// Explicit exact fraction of distributable cash to trap, in `(0, 1]`.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        trap_fraction: Decimal,
    },
}

/// Shadow enum so internally tagged unit variants reject unknown fields at runtime.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum CovenantConsequenceWire {
    Default {},
    RateIncrease {
        #[serde(with = "finstack_quant_core::wire::decimal")]
        bp_increase: Decimal,
    },
    CashSweep {
        #[serde(with = "finstack_quant_core::wire::decimal")]
        sweep_fraction: Decimal,
    },
    BlockDistributions {},
    RequireCollateral {
        description: String,
    },
    AccelerateMaturity {
        new_maturity: Date,
    },
    DrawStop {},
    CashTrap {
        #[serde(default)]
        reserve_id: Option<String>,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        trap_fraction: Decimal,
    },
}

impl<'de> Deserialize<'de> for CovenantConsequence {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match CovenantConsequenceWire::deserialize(deserializer)? {
            CovenantConsequenceWire::Default {} => Self::Default,
            CovenantConsequenceWire::RateIncrease { bp_increase } => {
                Self::RateIncrease { bp_increase }
            }
            CovenantConsequenceWire::CashSweep { sweep_fraction } => {
                Self::CashSweep { sweep_fraction }
            }
            CovenantConsequenceWire::BlockDistributions {} => Self::BlockDistributions,
            CovenantConsequenceWire::RequireCollateral { description } => {
                Self::RequireCollateral { description }
            }
            CovenantConsequenceWire::AccelerateMaturity { new_maturity } => {
                Self::AccelerateMaturity { new_maturity }
            }
            CovenantConsequenceWire::DrawStop {} => Self::DrawStop,
            CovenantConsequenceWire::CashTrap {
                reserve_id,
                trap_fraction,
            } => Self::CashTrap {
                reserve_id,
                trap_fraction,
            },
        })
    }
}

impl CovenantConsequence {
    /// Return the canonical serde kind of this covenant consequence.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::RateIncrease { .. } => "rate_increase",
            Self::CashSweep { .. } => "cash_sweep",
            Self::BlockDistributions => "block_distributions",
            Self::RequireCollateral { .. } => "require_collateral",
            Self::AccelerateMaturity { .. } => "accelerate_maturity",
            Self::DrawStop => "draw_stop",
            Self::CashTrap { .. } => "cash_trap",
        }
    }

    /// Convert a `RateIncrease` basis-point increment into its exact decimal rate (`bp / 10_000`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if this consequence is not `RateIncrease`,
    /// or [`Error::Computation`] if exact decimal division fails.
    pub fn rate_increase_decimal(&self) -> Result<Decimal> {
        match self {
            Self::RateIncrease { bp_increase } => {
                self.validate()?;
                bp_increase
                    .checked_div(Decimal::from(10_000_u32))
                    .ok_or_else(|| {
                        Error::Computation("rate_increase basis-point conversion overflowed".into())
                    })
            }
            _ => Err(Error::Validation(
                "consequence is not a rate_increase".into(),
            )),
        }
    }

    /// Validate consequence bounds and text fields.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when numeric fractions/bps fall outside
    /// their contractual domain or text fields are blank.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::RateIncrease { bp_increase } => {
                if *bp_increase < Decimal::ZERO {
                    return Err(Error::Validation(
                        "rate_increase bp_increase must be non-negative".into(),
                    ));
                }
            }
            Self::CashSweep { sweep_fraction } => {
                if *sweep_fraction < Decimal::ZERO || *sweep_fraction > Decimal::ONE {
                    return Err(Error::Validation(
                        "cash_sweep sweep_fraction must be in [0, 1]".into(),
                    ));
                }
            }
            Self::RequireCollateral { description } => {
                if description.trim().is_empty() {
                    return Err(Error::Validation(
                        "require_collateral description must not be empty".into(),
                    ));
                }
            }
            Self::CashTrap {
                reserve_id,
                trap_fraction,
            } => {
                if *trap_fraction <= Decimal::ZERO || *trap_fraction > Decimal::ONE {
                    return Err(Error::Validation(
                        "cash_trap trap_fraction must be in (0, 1]".into(),
                    ));
                }
                if reserve_id.as_ref().is_some_and(|id| id.trim().is_empty()) {
                    return Err(Error::Validation(
                        "cash_trap reserve_id must not be empty when specified".into(),
                    ));
                }
            }
            Self::Default
            | Self::BlockDistributions
            | Self::AccelerateMaturity { .. }
            | Self::DrawStop => {}
        }
        Ok(())
    }

    /// Parse and validate a `CovenantConsequence` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the consequence.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid values.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantConsequence")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this consequence to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Resolution rule when multiple active episodes emit `RateIncrease`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RateConflictRule {
    /// Sum basis-point increments across enforceable episodes.
    Cumulative,
    /// Apply the single largest basis-point increment.
    MaxRate,
    /// Reject conflicting active rate increases before mutation.
    RejectConflict,
}

/// Resolution rule when multiple active episodes emit `CashSweep` or `CashTrap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SweepConflictRule {
    /// Apply the highest fraction among competing sweeps/traps.
    MaxFraction,
    /// Reject conflicting active sweeps/traps before mutation.
    RejectConflict,
}

/// Resolution rule when multiple active episodes emit `AccelerateMaturity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaturityConflictRule {
    /// Apply the earliest effective accelerated maturity date.
    EarliestDate,
    /// Reject conflicting active maturity accelerations before mutation.
    RejectConflict,
}

/// Agreement-specified conflict resolution rules for competing breach consequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsequenceConflictPolicy {
    /// Rule for combining multiple `RateIncrease` actions.
    pub rate_increase: RateConflictRule,
    /// Rule for combining multiple `CashSweep` actions.
    pub cash_sweep: SweepConflictRule,
    /// Rule for combining multiple `CashTrap` actions targeting the same reserve.
    pub cash_trap: SweepConflictRule,
    /// Rule for combining multiple `AccelerateMaturity` actions.
    pub accelerate_maturity: MaturityConflictRule,
}

impl ConsequenceConflictPolicy {
    /// Parse a `ConsequenceConflictPolicy` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the policy.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, missing fields, or unknown fields.
    pub fn from_json(json: &str) -> Result<Self> {
        parse_strict_json(json, "ConsequenceConflictPolicy")
    }

    /// Serialize this conflict policy to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        to_canonical_json_string(self)
    }
}

/// Evidence of a completed borrower action required to track incurrence tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IncurrenceAction {
    /// Stable, non-blank identifier of the completed transaction/action.
    pub action_id: String,
    /// Date on which the completed action occurred (must be on or before `test_date`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub occurrence_date: Date,
}

impl IncurrenceAction {
    /// Validate that `action_id` is non-blank.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `action_id` is empty or whitespace.
    pub fn validate(&self) -> Result<()> {
        if self.action_id.trim().is_empty() {
            return Err(Error::Validation(
                "incurrence action_id must not be empty".into(),
            ));
        }
        Ok(())
    }
}

/// Scope and completed-action evidence for `evaluate_and_track`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrackingScope {
    /// Scheduled maintenance testing.
    Maintenance,
    /// Completed incurrence action identified by `action_id` and `occurrence_date`.
    Incurrence(IncurrenceAction),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum TrackingScopeWire {
    Maintenance {},
    Incurrence {
        action_id: String,
        occurrence_date: Date,
    },
}

impl<'de> Deserialize<'de> for TrackingScope {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match TrackingScopeWire::deserialize(deserializer)? {
            TrackingScopeWire::Maintenance {} => Self::Maintenance,
            TrackingScopeWire::Incurrence {
                action_id,
                occurrence_date,
            } => Self::Incurrence(IncurrenceAction {
                action_id,
                occurrence_date,
            }),
        })
    }
}

impl TrackingScope {
    /// Return the corresponding [`CovenantScope`].
    #[must_use]
    pub const fn covenant_scope(&self) -> CovenantScope {
        match self {
            Self::Maintenance => CovenantScope::Maintenance,
            Self::Incurrence(_) => CovenantScope::Incurrence,
        }
    }

    /// Return the incurrence action evidence when tracking an incurrence event.
    #[must_use]
    pub const fn action(&self) -> Option<&IncurrenceAction> {
        match self {
            Self::Maintenance => None,
            Self::Incurrence(action) => Some(action),
        }
    }
}

/// Cure rule captured immutably when a breach episode opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CureRule {
    /// Explicit choice of no cure period: immediate consequence eligibility and
    /// no automatic numerical recovery.
    NoCurePeriod,
    /// Inclusive calendar-day cure window allowing numerical recovery against
    /// the captured breach threshold through `deadline`.
    NumericalRecovery {
        /// Captured non-negative cure period in calendar days.
        cure_period_days: i32,
        /// Inclusive last date on which numerical recovery cures the episode.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        deadline: Date,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum CureRuleWire {
    NoCurePeriod {},
    NumericalRecovery {
        cure_period_days: i32,
        deadline: Date,
    },
}

impl<'de> Deserialize<'de> for CureRule {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match CureRuleWire::deserialize(deserializer)? {
            CureRuleWire::NoCurePeriod {} => Self::NoCurePeriod,
            CureRuleWire::NumericalRecovery {
                cure_period_days,
                deadline,
            } => Self::NumericalRecovery {
                cure_period_days,
                deadline,
            },
        })
    }
}

/// Basis under which a breach episode was cured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CureBasis {
    /// Passing reassessment against the captured breach threshold within the cure window.
    NumericalRecovery,
    /// Documented external cure (for example sponsor notice or lender confirmation).
    DocumentedCure,
}

/// Dated evidence recording how and when a breach episode cured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CureRecord {
    /// Calendar date on which cure occurred.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub cured_date: Date,
    /// Permitted cure basis.
    pub basis: CureBasis,
    /// Observed value demonstrating numerical recovery when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_value: Option<CovenantValue>,
    /// Non-blank description or reference for the cure evidence.
    pub evidence: String,
}

impl CureRecord {
    /// Validate cure evidence fields.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `evidence` is blank, `observed_value`
    /// is non-finite, or `NumericalRecovery` omits `observed_value`.
    pub fn validate(&self) -> Result<()> {
        if self.evidence.trim().is_empty() {
            return Err(Error::Validation(
                "cure record evidence must not be empty".into(),
            ));
        }
        if let Some(value) = &self.observed_value {
            value.validate()?;
        }
        if self.basis == CureBasis::NumericalRecovery && self.observed_value.is_none() {
            return Err(Error::Validation(
                "numerical_recovery cure record requires observed_value".into(),
            ));
        }
        Ok(())
    }
}

/// Outcome of attempting one captured consequence action against a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConsequenceApplicationOutcome {
    /// Action committed successfully to the target and episode history.
    Applied,
    /// Target lacked required typed inputs; action remains outstanding.
    DeferredMissingInput,
    /// Action failed against the target; action remains outstanding.
    Failed,
}

/// Immutable dated record of a committed consequence application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsequenceApplication {
    /// Stable breach episode identifier.
    pub episode_id: String,
    /// Zero-based position in `CovenantBreach::consequences`.
    pub action_index: usize,
    /// Target instrument or facility identifier.
    pub instrument_id: String,
    /// Date on which the consequence was committed.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub applied_date: Date,
    /// Consequence action executed.
    pub consequence: CovenantConsequence,
    /// Recorded outcome (`Applied` for committed prefix entries).
    pub outcome: ConsequenceApplicationOutcome,
}

/// Details of the action that halted consequence execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsequenceFailure {
    /// Stable breach episode identifier.
    pub episode_id: String,
    /// Zero-based position of the failed action in `CovenantBreach::consequences`.
    pub action_index: usize,
    /// Target instrument or facility identifier.
    pub instrument_id: String,
    /// Date on which execution was attempted.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub attempted_date: Date,
    /// Consequence action that failed or lacked typed inputs.
    pub consequence: CovenantConsequence,
    /// Non-applied failure outcome (`DeferredMissingInput` or `Failed`).
    pub outcome: ConsequenceApplicationOutcome,
    /// Non-blank diagnostic explanation.
    pub reason: String,
}

/// Result of applying consequences across one or more episodes.
///
/// Prior successful actions remain committed on both the target and breach
/// history even when `failure` is `Some(...)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsequenceExecutionReport {
    /// Actions committed during this execution call, in execution order.
    pub committed: Vec<ConsequenceApplication>,
    /// Failure that stopped execution after `committed`, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<ConsequenceFailure>,
}

impl ConsequenceExecutionReport {
    /// Validate committed application records and any failure record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if identifiers/reasons are blank, outcomes
    /// contradict their container (`committed` vs `failure`), or consequences are invalid.
    pub fn validate(&self) -> Result<()> {
        for app in &self.committed {
            if app.episode_id.trim().is_empty() || app.instrument_id.trim().is_empty() {
                return Err(Error::Validation(
                    "consequence application episode_id and instrument_id must not be empty".into(),
                ));
            }
            if app.outcome != ConsequenceApplicationOutcome::Applied {
                return Err(Error::Validation(
                    "committed consequence application must have outcome 'applied'".into(),
                ));
            }
            app.consequence.validate()?;
        }
        if let Some(failure) = &self.failure {
            if failure.episode_id.trim().is_empty()
                || failure.instrument_id.trim().is_empty()
                || failure.reason.trim().is_empty()
            {
                return Err(Error::Validation(
                    "consequence failure identifiers and reason must not be empty".into(),
                ));
            }
            if failure.outcome == ConsequenceApplicationOutcome::Applied {
                return Err(Error::Validation(
                    "consequence failure must not have outcome 'applied'".into(),
                ));
            }
            failure.consequence.validate()?;
        }
        Ok(())
    }

    /// Parse and validate a `ConsequenceExecutionReport` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the execution report.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent records.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "ConsequenceExecutionReport")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this execution report to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Error returned by a [`ConsequenceTarget`] when an action cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsequenceTargetError {
    /// Target lacks required typed inputs to execute the consequence (for example
    /// cash-flow sweep base or collateral transfer terms). Action stays outstanding.
    MissingTypedInput(String),
    /// Target rejected or failed to execute the consequence. Action stays outstanding.
    Failed(String),
}

/// Clone-isolated target capable of receiving captured covenant consequences.
///
/// Cloning must isolate mutable state and `apply_consequence` must perform no
/// external side effects so failed actions can roll back cleanly per action.
pub trait ConsequenceTarget: Clone {
    /// Stable identifier of the target instrument or facility.
    fn target_id(&self) -> &str;

    /// Current contractual maturity date, when the target has a maturity.
    fn current_maturity(&self) -> Option<Date>;

    /// Apply a single validated consequence on `execution_date`.
    ///
    /// # Arguments
    ///
    /// * `consequence` - Captured consequence action to execute.
    /// * `execution_date` - Calendar date on which execution occurs.
    ///
    /// # Errors
    ///
    /// Returns [`ConsequenceTargetError::MissingTypedInput`] when required typed
    /// inputs are absent, or [`ConsequenceTargetError::Failed`] on execution failure.
    fn apply_consequence(
        &mut self,
        consequence: &CovenantConsequence,
        execution_date: Date,
    ) -> std::result::Result<(), ConsequenceTargetError>;
}

/// Immutable captured breach episode and its cure and consequence progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantBreach {
    /// Stable episode identifier unique across `breach_history`.
    pub episode_id: String,
    /// Stable covenant instance identifier matching `Covenant::label`.
    pub covenant_id: String,
    /// Scope of the breached covenant.
    pub scope: CovenantScope,
    /// Completed action ID for incurrence breaches; `None` for maintenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    /// Human-readable description aligned with the effective threshold at breach.
    pub covenant_type: String,
    /// Inequality direction captured at breach (used for numerical recovery).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_kind: Option<BoundKind>,
    /// Date of the first confirmed breach.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub breach_date: Date,
    /// Actual value that caused the breach (`None` for indeterminate breaches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_value: Option<CovenantValue>,
    /// Effective threshold captured at breach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<CovenantValue>,
    /// Source of the captured threshold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_source: Option<ThresholdSource>,
    /// Indeterminate reason when a contractual-breach election triggered this episode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indeterminate_reason: Option<IndeterminateReason>,
    /// Agreement rounding actually applied when the breach was assessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_rounding: Option<ComparisonRounding>,
    /// Captured cure rule governing whether and when numerical recovery may close this episode.
    pub cure_rule: CureRule,
    /// Dated cure evidence when the episode has been cured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cure: Option<CureRecord>,
    /// Consequences captured immutably from the effective specification at breach.
    pub consequences: Vec<CovenantConsequence>,
    /// Dated applied prefix of `consequences` for a single target `instrument_id`; retries resume at `len()`.
    #[serde(default)]
    pub consequence_applications: Vec<ConsequenceApplication>,
}

impl CovenantBreach {
    /// Return `true` when dated cure evidence has closed this episode.
    #[must_use]
    pub const fn is_cured(&self) -> bool {
        self.cure.is_some()
    }

    /// Return the inclusive cure deadline if the captured rule has one.
    #[must_use]
    pub const fn cure_deadline(&self) -> Option<Date> {
        match self.cure_rule {
            CureRule::NoCurePeriod => None,
            CureRule::NumericalRecovery { deadline, .. } => Some(deadline),
        }
    }

    /// Validate breach episode invariants.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if identifiers are blank, scope/action_id
    /// disagree, values are non-finite or incompatible, cure rules/records are
    /// inconsistent, or consequence applications do not form a valid dated prefix
    /// for a single target instrument.
    pub fn validate(&self) -> Result<()> {
        if self.episode_id.trim().is_empty() || self.covenant_id.trim().is_empty() {
            return Err(Error::Validation(
                "breach episode_id and covenant_id must not be empty".into(),
            ));
        }
        if self.covenant_type.trim().is_empty() {
            return Err(Error::Validation(
                "breach covenant_type description must not be empty".into(),
            ));
        }
        match (self.scope, &self.action_id) {
            (CovenantScope::Maintenance, Some(_)) => {
                return Err(Error::Validation(format!(
                    "maintenance breach '{}' must not carry an incurrence action_id",
                    self.episode_id
                )));
            }
            (CovenantScope::Incurrence, None) => {
                return Err(Error::Validation(format!(
                    "incurrence breach '{}' requires action_id",
                    self.episode_id
                )));
            }
            (CovenantScope::Incurrence, Some(id)) if id.trim().is_empty() => {
                return Err(Error::Validation(format!(
                    "incurrence breach '{}' action_id must not be empty",
                    self.episode_id
                )));
            }
            _ => {}
        }
        if let Some(v) = &self.actual_value {
            v.validate()?;
        }
        if let Some(t) = &self.threshold {
            t.validate()?;
        }
        if let (Some(v), Some(t)) = (&self.actual_value, &self.threshold)
            && !v.same_domain(t)
        {
            return Err(Error::Validation(format!(
                "breach '{}' actual_value and threshold domains do not match",
                self.episode_id
            )));
        }
        if self.threshold.is_some() != self.threshold_source.is_some() {
            return Err(Error::Validation(format!(
                "breach '{}' threshold and threshold_source must both be present or both absent",
                self.episode_id
            )));
        }
        if self.indeterminate_reason.is_some() && self.actual_value.is_some() {
            return Err(Error::Validation(format!(
                "indeterminate breach '{}' must not record actual_value",
                self.episode_id
            )));
        }
        if let Some(rounding) = &self.applied_rounding {
            rounding.validate()?;
        }
        match self.cure_rule {
            CureRule::NoCurePeriod => {}
            CureRule::NumericalRecovery {
                cure_period_days,
                deadline,
            } => {
                if cure_period_days < 0 {
                    return Err(Error::Validation(format!(
                        "breach '{}' cure_period_days must be non-negative",
                        self.episode_id
                    )));
                }
                let expected_deadline = self
                    .breach_date
                    .checked_add(time::Duration::days(i64::from(cure_period_days)))
                    .ok_or_else(|| {
                        Error::Validation("cure deadline exceeds supported date range".into())
                    })?;
                if deadline != expected_deadline {
                    return Err(Error::Validation(format!(
                        "breach '{}' cure deadline {deadline} does not match breach_date + {cure_period_days}d ({expected_deadline})",
                        self.episode_id
                    )));
                }
            }
        }
        if let Some(cure) = &self.cure {
            cure.validate()?;
            if cure.cured_date < self.breach_date {
                return Err(Error::Validation(format!(
                    "breach '{}' cured_date {} precedes breach_date {}",
                    self.episode_id, cure.cured_date, self.breach_date
                )));
            }
            if cure.basis == CureBasis::NumericalRecovery {
                match self.cure_rule {
                    CureRule::NoCurePeriod => {
                        return Err(Error::Validation(format!(
                            "breach '{}' has no cure period and cannot record numerical_recovery cure",
                            self.episode_id
                        )));
                    }
                    CureRule::NumericalRecovery { deadline, .. } if cure.cured_date > deadline => {
                        return Err(Error::Validation(format!(
                            "breach '{}' numerical cure date {} exceeds deadline {deadline}",
                            self.episode_id, cure.cured_date
                        )));
                    }
                    CureRule::NumericalRecovery { .. } => {}
                }
                let Some(observed) = cure.observed_value else {
                    return Err(Error::Validation(format!(
                        "breach '{}' numerical_recovery cure requires observed_value",
                        self.episode_id
                    )));
                };
                let (Some(bound), Some(captured_thr)) = (self.bound_kind, self.threshold) else {
                    return Err(Error::Validation(format!(
                        "breach '{}' cannot validate numerical_recovery cure without captured bound_kind and threshold",
                        self.episode_id
                    )));
                };
                if !observed.same_domain(&captured_thr) {
                    return Err(Error::Validation(format!(
                        "breach '{}' numerical_recovery cure observed_value domain does not match captured threshold",
                        self.episode_id
                    )));
                }
                let (cmp_observed, cmp_thr) =
                    apply_comparison_rounding(observed, captured_thr, self.applied_rounding)?;
                if !satisfies_bound(bound, cmp_observed, cmp_thr)? {
                    return Err(Error::Validation(format!(
                        "breach '{}' numerical_recovery cure observed_value {observed} does not satisfy captured threshold {captured_thr}",
                        self.episode_id
                    )));
                }
            }
        }
        for consequence in &self.consequences {
            consequence.validate()?;
        }
        if self.consequence_applications.len() > self.consequences.len() {
            return Err(Error::Validation(format!(
                "breach '{}' has more consequence applications than consequences",
                self.episode_id
            )));
        }
        let expected_target = self
            .consequence_applications
            .first()
            .map(|a| a.instrument_id.as_str());
        for (idx, app) in self.consequence_applications.iter().enumerate() {
            if app.episode_id != self.episode_id
                || app.action_index != idx
                || app.instrument_id.trim().is_empty()
                || app.outcome != ConsequenceApplicationOutcome::Applied
                || app.consequence != self.consequences[idx]
            {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence_applications[{idx}] does not match captured prefix",
                    self.episode_id
                )));
            }
            if let Some(target) = expected_target
                && app.instrument_id != target
            {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence_applications[{idx}] target '{}' does not match episode target '{target}'",
                    self.episode_id, app.instrument_id
                )));
            }
            if app.applied_date < self.breach_date {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence application date {} precedes breach_date {}",
                    self.episode_id, app.applied_date, self.breach_date
                )));
            }
            if idx > 0 && app.applied_date < self.consequence_applications[idx - 1].applied_date {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence_applications[{idx}] date {} precedes prior application date {}",
                    self.episode_id,
                    app.applied_date,
                    self.consequence_applications[idx - 1].applied_date
                )));
            }
            if let Some(cure) = &self.cure
                && app.applied_date > cure.cured_date
            {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence application date {} cannot follow cure date {}",
                    self.episode_id, app.applied_date, cure.cured_date
                )));
            }
            if self
                .cure_deadline()
                .is_some_and(|deadline| app.applied_date <= deadline)
            {
                return Err(Error::Validation(format!(
                    "breach '{}' consequence application date {} must be strictly after cure deadline",
                    self.episode_id, app.applied_date
                )));
            }
        }
        Ok(())
    }

    /// Parse and validate a `CovenantBreach` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the breach episode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent state.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantBreach")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this breach episode to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Snapshot of one covenant's outcome recorded in [`TrackingRecord`] for replay verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrackedCovenantSnapshot {
    /// Covenant instance label.
    pub covenant_id: String,
    /// Recorded outcome on the tracked date.
    pub outcome: super::value::CovenantOutcome,
    /// Actual value when assessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_value: Option<CovenantValue>,
    /// Effective threshold when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<CovenantValue>,
    /// Source of the effective threshold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_source: Option<ThresholdSource>,
    /// Indeterminate reason when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indeterminate_reason: Option<IndeterminateReason>,
    /// Missing metric ID when outcome is `Incomplete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_metric: Option<String>,
}

/// Immutable record of one `evaluate_and_track` invocation for chronology and replay safety.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrackingRecord {
    /// Tracked test date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub test_date: Date,
    /// Scope and optional completed incurrence action.
    pub tracking: TrackingScope,
    /// Ordered snapshots for all applicable covenants in the tracked scope.
    pub snapshots: Vec<TrackedCovenantSnapshot>,
}

/// Deterministic episode identifier for a newly recorded breach.
pub(crate) fn make_episode_id(
    covenant_id: &str,
    scope: CovenantScope,
    breach_date: Date,
    action_id: Option<&str>,
) -> String {
    match (scope, action_id) {
        (CovenantScope::Maintenance, _) => format!("maintenance:{covenant_id}:{breach_date}"),
        (CovenantScope::Incurrence, Some(action)) => {
            format!(
                "incurrence:{}:{covenant_id}:{action}:{breach_date}",
                covenant_id.len()
            )
        }
        (CovenantScope::Incurrence, None) => {
            format!("incurrence:none:{covenant_id}:{breach_date}")
        }
    }
}
