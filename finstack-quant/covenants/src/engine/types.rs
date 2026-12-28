//! Core covenant specification, window, waiver, and threshold types.

use super::consequences::CovenantConsequence;
use super::value::{ComparisonRounding, CovenantValue, IndeterminatePolicy};
use crate::metric::CovenantMetricId;
use crate::schedule::ThresholdSchedule;
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Whether a covenant is tested periodically or only upon an action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CovenantScope {
    /// Tested on a schedule (e.g., quarterly leverage tests).
    Maintenance,
    /// Tested only upon specific completed actions (e.g., incurrence of debt).
    Incurrence,
}

/// Optional activation condition for springing covenants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpringingCondition {
    /// Metric that controls activation (e.g., revolver utilization).
    pub metric_id: CovenantMetricId,
    /// Inclusive threshold test applied deterministically to the metric.
    pub test: ThresholdTest,
}

impl SpringingCondition {
    /// Validate that the trigger metric is non-blank and its threshold is finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `metric_id` is blank or the threshold is non-finite.
    pub fn validate(&self) -> Result<()> {
        if self.metric_id.as_str().trim().is_empty() {
            return Err(Error::Validation(
                "springing metric_id must not be empty".into(),
            ));
        }
        self.test.value().validate()
    }

    /// Parse and validate a `SpringingCondition` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the springing condition.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid values.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "SpringingCondition")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this springing condition to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Financial covenant terms with explicit scope, cadence, activation, cure, and consequences.
///
/// No operative field defaults on construction or deserialization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
// `cure_period_days` is mandatory yet nullable: `deserialize_with` makes serde
// reject omitted keys, and listing every mandatory field here keeps the
// `null` branch intact (unlike `#[schemars(required)]`).
#[schemars(extend("required" = [
    "covenant_type",
    "test_frequency",
    "cure_period_days",
    "consequences",
    "is_active",
    "scope",
    "label",
]))]
pub struct Covenant {
    /// Type of covenant (leverage, coverage, monetary, custom, basket, or qualitative).
    pub covenant_type: CovenantType,
    /// Nominal test frequency recorded by the agreement (caller owns actual test dates).
    pub test_frequency: Tenor,
    /// Explicit cure period in calendar days, or `None` for immediate enforcement
    /// with no automatic numerical recovery. `Some(0)` protects the breach date itself.
    #[serde(deserialize_with = "crate::wire::deserialize_required_option")]
    pub cure_period_days: Option<i32>,
    /// Ordered actions taken if the covenant is breached (may be empty `[]`).
    pub consequences: Vec<CovenantConsequence>,
    /// Whether the covenant is currently active.
    pub is_active: bool,
    /// Whether the covenant is maintenance or incurrence.
    pub scope: CovenantScope,
    /// Optional activation condition for springing covenants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub springing_condition: Option<SpringingCondition>,
    /// Required instance label disambiguating covenants of the same type.
    ///
    /// Reports, waivers, and breach history key off this exact string.
    pub label: String,
    /// Treatment of invalid ratio domains (defaults to `Indeterminate`).
    #[serde(default)]
    pub indeterminate_policy: IndeterminatePolicy,
    /// Optional agreement-specified rounding applied prior to comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison_rounding: Option<ComparisonRounding>,
}

impl Covenant {
    /// Create a new covenant with all operative contract terms stated explicitly.
    ///
    /// # Arguments
    ///
    /// * `covenant_type` - Financial, monetary, basket, custom, or qualitative definition.
    /// * `label` - Exact non-blank instance key used in reports, breach history, and waivers.
    /// * `scope` - Maintenance or incurrence scope.
    /// * `test_frequency` - Nominal agreement cadence (metadata; caller selects test dates).
    /// * `is_active` - Whether the covenant is active in the agreement.
    /// * `cure_period_days` - Explicit calendar-day cure window, or `None` for no cure period.
    #[must_use]
    pub fn new(
        covenant_type: CovenantType,
        label: impl Into<String>,
        scope: CovenantScope,
        test_frequency: Tenor,
        is_active: bool,
        cure_period_days: Option<i32>,
    ) -> Self {
        Self {
            covenant_type,
            test_frequency,
            cure_period_days,
            consequences: Vec::new(),
            is_active,
            scope,
            springing_condition: None,
            label: label.into(),
            indeterminate_policy: IndeterminatePolicy::Indeterminate,
            comparison_rounding: None,
        }
    }

    /// Append a consequence to the covenant's ordered breach consequence list.
    ///
    /// # Arguments
    ///
    /// * `consequence` - Action executed in captured order if breached past cure.
    #[must_use]
    pub fn with_consequence(mut self, consequence: CovenantConsequence) -> Self {
        self.consequences.push(consequence);
        self
    }

    /// Replace the covenant's ordered breach consequences.
    ///
    /// # Arguments
    ///
    /// * `consequences` - Explicit ordered list of consequences (empty allowed).
    #[must_use]
    pub fn with_consequences(mut self, consequences: Vec<CovenantConsequence>) -> Self {
        self.consequences = consequences;
        self
    }

    /// Attach a springing condition that controls activation.
    ///
    /// # Arguments
    ///
    /// * `condition` - Trigger metric and inclusive deterministic threshold test.
    #[must_use]
    pub fn with_springing_condition(mut self, condition: SpringingCondition) -> Self {
        self.springing_condition = Some(condition);
        self
    }

    /// Select how invalid ratio domains are classified.
    ///
    /// # Arguments
    ///
    /// * `policy` - `Indeterminate` (default) or explicit `ContractualBreach` election.
    #[must_use]
    pub fn with_indeterminate_policy(mut self, policy: IndeterminatePolicy) -> Self {
        self.indeterminate_policy = policy;
        self
    }

    /// Attach agreement-specified rounding applied before compliance comparison.
    ///
    /// # Arguments
    ///
    /// * `rounding` - Explicit decimal scale and rounding mode.
    #[must_use]
    pub fn with_comparison_rounding(mut self, rounding: ComparisonRounding) -> Self {
        self.comparison_rounding = Some(rounding);
        self
    }

    /// Human-readable description aligned with its static threshold.
    #[must_use]
    pub fn description(&self) -> String {
        self.covenant_type
            .format_with_threshold(self.covenant_type.get_threshold())
    }

    /// Human-readable description aligned with an effective threshold.
    ///
    /// # Arguments
    ///
    /// * `effective` - Effective threshold after schedule and amendment resolution, if numeric.
    #[must_use]
    pub fn description_with_threshold(&self, effective: Option<CovenantValue>) -> String {
        self.covenant_type.format_with_threshold(effective)
    }

    /// Validate all covenant fields, springing condition, rounding, and consequences.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any field violates domain invariants.
    pub fn validate(&self) -> Result<()> {
        if self.cure_period_days.is_some_and(|days| days < 0) {
            return Err(Error::Validation(
                "cure_period_days must be non-negative".to_string(),
            ));
        }
        if self.label.trim().is_empty() {
            return Err(Error::Validation("covenant label must not be empty".into()));
        }
        if let Some(condition) = &self.springing_condition {
            condition.validate()?;
        }
        if let Some(rounding) = &self.comparison_rounding {
            rounding.validate()?;
        }
        for consequence in &self.consequences {
            consequence.validate()?;
        }
        self.covenant_type.validate()
    }

    /// Parse and validate a `Covenant` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the covenant.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, missing
    /// operative fields, or invalid terms.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "Covenant")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this covenant to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Type of financial, monetary, basket, custom, or qualitative covenant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CovenantType {
    /// Maximum debt-to-EBITDA ratio (turns).
    MaxDebtToEbitda {
        /// Maximum allowed ratio in turns.
        threshold: f64,
    },
    /// Minimum interest coverage ratio (turns).
    MinInterestCoverage {
        /// Minimum required ratio in turns.
        threshold: f64,
    },
    /// Minimum fixed charge coverage ratio (turns).
    MinFixedChargeCoverage {
        /// Minimum required coverage in turns.
        threshold: f64,
    },
    /// Maximum total leverage ratio (turns).
    MaxTotalLeverage {
        /// Maximum allowed leverage in turns.
        threshold: f64,
    },
    /// Maximum senior leverage ratio (turns).
    MaxSeniorLeverage {
        /// Maximum allowed senior leverage in turns.
        threshold: f64,
    },
    /// Minimum asset coverage ratio (turns).
    MinAssetCoverage {
        /// Minimum required coverage in turns.
        threshold: f64,
    },
    /// Negative covenant (qualitative prohibition requiring external assessment).
    Negative {
        /// Non-blank description of the restriction.
        restriction: String,
    },
    /// Affirmative covenant (qualitative requirement requiring external assessment).
    Affirmative {
        /// Non-blank description of the requirement.
        requirement: String,
    },
    /// Custom covenant with explicit test direction and typed bound.
    Custom {
        /// Non-blank name of the custom metric.
        metric: String,
        /// Threshold test (maximum or minimum).
        test: ThresholdTest,
    },
    /// Basket utilization covenant (upper bound on supplied utilization).
    Basket {
        /// Non-blank basket identifier.
        name: String,
        /// Maximum allowed utilization (exact `Decimal`/`Money` or finite non-negative scalar).
        limit: CovenantValue,
    },
    /// Minimum debt service coverage ratio (turns).
    MinDscr {
        /// Minimum required coverage in turns.
        threshold: f64,
    },
    /// Maximum net debt to EBITDA ratio (turns; negative net leverage allowed with positive denominator).
    MaxNetDebtToEbitda {
        /// Maximum allowed ratio in turns.
        threshold: f64,
    },
    /// Maximum capital expenditure (exact `Money` or `Decimal`).
    MaxCapex {
        /// Maximum allowed capex amount (`Money` or `Decimal`).
        threshold: CovenantValue,
    },
    /// Minimum liquidity (exact `Money` or `Decimal`).
    MinLiquidity {
        /// Minimum required liquidity (`Money` or `Decimal`).
        threshold: CovenantValue,
    },
    /// Maximum loan-to-value ratio (decimal fraction, e.g. `0.65` for 65%).
    MaxLtv {
        /// Maximum allowed LTV ratio (decimal fraction).
        threshold: f64,
    },
    /// Minimum debt yield ratio (decimal fraction, e.g. `0.09` for 9%).
    MinDebtYield {
        /// Minimum required debt yield (decimal fraction).
        threshold: f64,
    },
}

impl std::fmt::Display for CovenantType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.format_with_threshold(self.get_threshold()))
    }
}

/// Threshold test direction and typed bound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ThresholdTest {
    /// Maximum allowed value (inclusive).
    Maximum(CovenantValue),
    /// Minimum required value (inclusive).
    Minimum(CovenantValue),
}

/// Direction of inequality for numeric covenants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BoundKind {
    /// Covenant passes when the metric is less than or equal to the threshold.
    AtMost,
    /// Covenant passes when the metric is greater than or equal to the threshold.
    AtLeast,
}

impl ThresholdTest {
    /// Build a threshold test from its wire label and typed value.
    ///
    /// # Arguments
    ///
    /// * `test` - `"maximum"` or `"minimum"` (case-sensitive).
    /// * `value` - Bound in the metric's native units and domain.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `test` is not `"maximum"` or `"minimum"`.
    pub fn new(test: &str, value: impl Into<CovenantValue>) -> Result<Self> {
        let value = value.into();
        match test {
            "maximum" => Ok(Self::Maximum(value)),
            "minimum" => Ok(Self::Minimum(value)),
            other => Err(Error::Validation(format!(
                "test must be \"maximum\" or \"minimum\", got {other:?}"
            ))),
        }
    }

    /// Wire label of the test direction: `"maximum"` or `"minimum"`.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Maximum(_) => "maximum",
            Self::Minimum(_) => "minimum",
        }
    }

    /// Bound the metric is compared against.
    #[must_use]
    pub const fn value(&self) -> CovenantValue {
        match *self {
            Self::Maximum(v) | Self::Minimum(v) => v,
        }
    }
}

impl CovenantType {
    /// Whether this covenant type admits negative finite thresholds/amendments.
    #[must_use]
    pub(crate) const fn allows_negative_threshold(&self) -> bool {
        matches!(self, Self::Custom { .. })
    }

    /// Whether this covenant is a built-in leverage or coverage ratio requiring an
    /// explicit `denominator_metric_id`.
    #[must_use]
    pub const fn requires_denominator(&self) -> bool {
        matches!(
            self,
            Self::MaxDebtToEbitda { .. }
                | Self::MaxTotalLeverage { .. }
                | Self::MaxSeniorLeverage { .. }
                | Self::MaxNetDebtToEbitda { .. }
                | Self::MinInterestCoverage { .. }
                | Self::MinFixedChargeCoverage { .. }
                | Self::MinDscr { .. }
                | Self::MinAssetCoverage { .. }
                | Self::MaxLtv { .. }
                | Self::MinDebtYield { .. }
        )
    }

    /// Whether this covenant forbids negative ratio values (gross leverage and LTV).
    #[must_use]
    pub(crate) const fn is_gross_leverage(&self) -> bool {
        matches!(
            self,
            Self::MaxDebtToEbitda { .. }
                | Self::MaxTotalLeverage { .. }
                | Self::MaxSeniorLeverage { .. }
                | Self::MaxLtv { .. }
        )
    }

    /// Format a human-readable description reflecting the supplied effective threshold.
    ///
    /// # Arguments
    ///
    /// * `effective` - Effective threshold to embed; falls back to the static threshold when `None`.
    #[must_use]
    pub fn format_with_threshold(&self, effective: Option<CovenantValue>) -> String {
        let thr = effective.or_else(|| self.get_threshold());
        match self {
            Self::MaxDebtToEbitda { .. } => {
                format!(
                    "Debt/EBITDA <= {}x",
                    thr.map_or_else(String::new, |v| v.to_string())
                )
            }
            Self::MinInterestCoverage { .. } => format!(
                "Interest Coverage >= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MinFixedChargeCoverage { .. } => format!(
                "Fixed Charge Coverage >= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MaxTotalLeverage { .. } => format!(
                "Total Leverage <= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MaxSeniorLeverage { .. } => format!(
                "Senior Leverage <= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MinAssetCoverage { .. } => format!(
                "Asset Coverage >= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::Negative { restriction } => format!("Negative: {restriction}"),
            Self::Affirmative { requirement } => format!("Affirmative: {requirement}"),
            Self::Custom { metric, test } => match test {
                ThresholdTest::Maximum(_) => {
                    format!(
                        "{metric} <= {}",
                        thr.map_or_else(String::new, |v| v.to_string())
                    )
                }
                ThresholdTest::Minimum(_) => {
                    format!(
                        "{metric} >= {}",
                        thr.map_or_else(String::new, |v| v.to_string())
                    )
                }
            },
            Self::Basket { name, .. } => format!(
                "{name} Utilization <= {}",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MinDscr { .. } => {
                format!(
                    "DSCR >= {}x",
                    thr.map_or_else(String::new, |v| v.to_string())
                )
            }
            Self::MaxNetDebtToEbitda { .. } => format!(
                "Net Debt/EBITDA <= {}x",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MaxCapex { .. } => {
                format!(
                    "Capex <= {}",
                    thr.map_or_else(String::new, |v| v.to_string())
                )
            }
            Self::MinLiquidity { .. } => format!(
                "Liquidity >= {}",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
            Self::MaxLtv { .. } => {
                format!("LTV <= {}", thr.map_or_else(String::new, |v| v.to_string()))
            }
            Self::MinDebtYield { .. } => format!(
                "Debt Yield >= {}",
                thr.map_or_else(String::new, |v| v.to_string())
            ),
        }
    }

    /// Validate covenant variant fields and threshold domains.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for blank descriptions/names, non-finite
    /// values, disallowed negative thresholds, or `Scalar` used on monetary variants.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Custom { metric, .. } if metric.trim().is_empty() => {
                return Err(Error::Validation(
                    "custom covenant metric must not be empty".to_string(),
                ));
            }
            Self::Basket { name, .. } if name.trim().is_empty() => {
                return Err(Error::Validation(
                    "basket covenant name must not be empty".to_string(),
                ));
            }
            Self::Negative { restriction } if restriction.trim().is_empty() => {
                return Err(Error::Validation(
                    "negative covenant restriction must not be empty".to_string(),
                ));
            }
            Self::Affirmative { requirement } if requirement.trim().is_empty() => {
                return Err(Error::Validation(
                    "affirmative covenant requirement must not be empty".to_string(),
                ));
            }
            Self::MaxCapex { threshold } | Self::MinLiquidity { threshold }
                if !threshold.is_monetary_or_decimal() =>
            {
                return Err(Error::Validation(
                    "monetary covenant thresholds (max_capex, min_liquidity) require exact Money or Decimal".into(),
                ));
            }
            _ => {}
        }
        if let Some(value) = self.get_threshold() {
            value.validate()?;
            if !self.allows_negative_threshold() && value.is_negative() {
                return Err(Error::Validation(
                    "built-in covenant thresholds and limits must be non-negative".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Returns the inequality direction required for numeric covenants.
    #[must_use]
    pub const fn bound_kind(&self) -> Option<BoundKind> {
        match self {
            Self::MaxDebtToEbitda { .. }
            | Self::MaxTotalLeverage { .. }
            | Self::MaxSeniorLeverage { .. }
            | Self::MaxNetDebtToEbitda { .. }
            | Self::MaxCapex { .. }
            | Self::MaxLtv { .. }
            | Self::Basket { .. }
            | Self::Custom {
                test: ThresholdTest::Maximum(_),
                ..
            } => Some(BoundKind::AtMost),
            Self::MinInterestCoverage { .. }
            | Self::MinFixedChargeCoverage { .. }
            | Self::MinAssetCoverage { .. }
            | Self::MinDscr { .. }
            | Self::MinLiquidity { .. }
            | Self::MinDebtYield { .. }
            | Self::Custom {
                test: ThresholdTest::Minimum(_),
                ..
            } => Some(BoundKind::AtLeast),
            Self::Negative { .. } | Self::Affirmative { .. } => None,
        }
    }

    /// Returns the typed static threshold associated with this covenant type, if numeric.
    #[must_use]
    pub const fn get_threshold(&self) -> Option<CovenantValue> {
        match *self {
            Self::MaxDebtToEbitda { threshold }
            | Self::MinInterestCoverage { threshold }
            | Self::MinFixedChargeCoverage { threshold }
            | Self::MaxTotalLeverage { threshold }
            | Self::MaxSeniorLeverage { threshold }
            | Self::MinAssetCoverage { threshold }
            | Self::MinDscr { threshold }
            | Self::MaxNetDebtToEbitda { threshold }
            | Self::MaxLtv { threshold }
            | Self::MinDebtYield { threshold } => Some(CovenantValue::Scalar(threshold)),
            Self::MaxCapex { threshold } | Self::MinLiquidity { threshold } => Some(threshold),
            Self::Custom { test, .. } => Some(test.value()),
            Self::Basket { limit, .. } => Some(limit),
            Self::Negative { .. } | Self::Affirmative { .. } => None,
        }
    }

    /// Stable machine-readable identifier based on the variant discriminant only.
    #[must_use]
    pub const fn covenant_id(&self) -> &'static str {
        match self {
            Self::MaxDebtToEbitda { .. } => "max_debt_ebitda",
            Self::MinInterestCoverage { .. } => "min_interest_coverage",
            Self::MinFixedChargeCoverage { .. } => "min_fcc",
            Self::MaxTotalLeverage { .. } => "max_total_leverage",
            Self::MaxSeniorLeverage { .. } => "max_senior_leverage",
            Self::MinAssetCoverage { .. } => "min_asset_coverage",
            Self::MinDscr { .. } => "min_dscr",
            Self::MaxNetDebtToEbitda { .. } => "max_net_debt_ebitda",
            Self::MaxCapex { .. } => "max_capex",
            Self::MinLiquidity { .. } => "min_liquidity",
            Self::MaxLtv { .. } => "max_ltv",
            Self::MinDebtYield { .. } => "min_debt_yield",
            Self::Negative { .. } => "negative",
            Self::Affirmative { .. } => "affirmative",
            Self::Custom { .. } => "custom",
            Self::Basket { .. } => "basket",
        }
    }

    /// Parse and validate a `CovenantType` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the covenant type.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid values.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantType")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this covenant type to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// A covenant waiver or threshold amendment granted by lenders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantWaiver {
    /// Stable instance identifier of the waived covenant (from [`Covenant::label`]).
    pub covenant_id: String,
    /// Inclusive start date of the waiver period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub effective_date: Date,
    /// Inclusive end date of the waiver period (`None` = open-ended).
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub expiry_date: Option<Date>,
    /// Amended threshold (`None` = full waiver suppressing evaluation).
    pub amended_threshold: Option<CovenantValue>,
    /// Free-text description of the waiver terms.
    pub description: String,
}

impl CovenantWaiver {
    /// Validate waiver identifiers, date ordering, and amended threshold finiteness.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on blank `covenant_id`, reversed dates, or non-finite threshold.
    pub fn validate(&self) -> Result<()> {
        if self.covenant_id.trim().is_empty() {
            return Err(Error::Validation(
                "waiver covenant_id must not be empty".into(),
            ));
        }
        if self
            .expiry_date
            .is_some_and(|expiry| expiry < self.effective_date)
        {
            return Err(Error::Validation(format!(
                "waiver '{}' expiry date must be on or after effective date",
                self.covenant_id
            )));
        }
        if let Some(amended) = &self.amended_threshold {
            amended.validate()?;
        }
        Ok(())
    }

    /// Parse and validate a `CovenantWaiver` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the waiver.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid values.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantWaiver")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this waiver to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Covenant evaluation specification with explicit metric and denominator bindings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantSpec {
    /// Operative covenant terms.
    pub covenant: Covenant,
    /// Exact metric ID for numeric covenants; must be `None` for qualitative covenants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric_id: Option<CovenantMetricId>,
    /// Explicit denominator metric ID required for all built-in leverage and coverage
    /// ratios, and optionally permitted for `Custom` covenants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denominator_metric_id: Option<CovenantMetricId>,
    /// Time-varying threshold schedule overriding the static threshold from each date onward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_schedule: Option<ThresholdSchedule>,
}

impl CovenantSpec {
    /// Create a numeric covenant specification with an explicit metric ID and no defaults.
    ///
    /// Built-in leverage and coverage ratios also require `.with_denominator_metric(...)`.
    ///
    /// # Arguments
    ///
    /// * `covenant` - Explicit contractual covenant terms.
    /// * `metric_id` - Exact identifier of the tested metric in the source.
    #[must_use]
    pub fn with_metric(covenant: Covenant, metric_id: impl Into<CovenantMetricId>) -> Self {
        Self {
            covenant,
            metric_id: Some(metric_id.into()),
            denominator_metric_id: None,
            threshold_schedule: None,
        }
    }

    /// Create a qualitative (`Negative` or `Affirmative`) covenant specification
    /// with no metric, denominator, or threshold schedule.
    ///
    /// # Arguments
    ///
    /// * `covenant` - Qualitative covenant terms.
    #[must_use]
    pub fn qualitative(covenant: Covenant) -> Self {
        Self {
            covenant,
            metric_id: None,
            denominator_metric_id: None,
            threshold_schedule: None,
        }
    }

    /// Attach a time-varying threshold schedule.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Validated schedule sharing the covenant threshold's domain.
    #[must_use]
    pub fn with_threshold_schedule(mut self, schedule: ThresholdSchedule) -> Self {
        self.threshold_schedule = Some(schedule);
        self
    }

    /// Bind the explicit denominator metric used to validate a ratio covenant.
    ///
    /// # Arguments
    ///
    /// * `metric_id` - Exact identifier of the same-period denominator metric.
    #[must_use]
    pub fn with_denominator_metric(mut self, metric_id: impl Into<CovenantMetricId>) -> Self {
        self.denominator_metric_id = Some(metric_id.into());
        self
    }

    /// Validate covenant terms, explicit metric/denominator bindings, and schedule domain.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for invalid terms, missing/blank/inapplicable
    /// metric or denominator IDs, or schedule domain/sign mismatches.
    pub fn validate(&self) -> Result<()> {
        self.covenant.validate()?;
        let cov_type = &self.covenant.covenant_type;
        let is_numeric = cov_type.bound_kind().is_some();

        if is_numeric {
            let Some(metric_id) = &self.metric_id else {
                return Err(Error::Validation(format!(
                    "numeric covenant '{}' requires an explicit metric_id",
                    self.covenant.label
                )));
            };
            if metric_id.as_str().trim().is_empty() {
                return Err(Error::Validation(format!(
                    "covenant '{}' metric_id must not be empty",
                    self.covenant.label
                )));
            }
        } else {
            if self.metric_id.is_some()
                || self.denominator_metric_id.is_some()
                || self.threshold_schedule.is_some()
            {
                return Err(Error::Validation(format!(
                    "qualitative covenant '{}' must not specify metric_id, denominator_metric_id, or threshold_schedule",
                    self.covenant.label
                )));
            }
            return Ok(());
        }

        if cov_type.requires_denominator() {
            let Some(denom) = &self.denominator_metric_id else {
                return Err(Error::Validation(format!(
                    "ratio covenant '{}' ({}) requires an explicit denominator_metric_id",
                    self.covenant.label,
                    cov_type.covenant_id()
                )));
            };
            if denom.as_str().trim().is_empty() {
                return Err(Error::Validation(format!(
                    "covenant '{}' denominator_metric_id must not be empty",
                    self.covenant.label
                )));
            }
        } else if let Some(denom) = &self.denominator_metric_id {
            if !matches!(cov_type, CovenantType::Custom { .. }) {
                return Err(Error::Validation(format!(
                    "non-ratio covenant '{}' ({}) must not specify denominator_metric_id",
                    self.covenant.label,
                    cov_type.covenant_id()
                )));
            }
            if denom.as_str().trim().is_empty() {
                return Err(Error::Validation(format!(
                    "covenant '{}' denominator_metric_id must not be empty",
                    self.covenant.label
                )));
            }
        }

        if let (Some(schedule), Some(static_thr)) =
            (&self.threshold_schedule, cov_type.get_threshold())
        {
            for (date, value) in schedule.entries() {
                value.validate()?;
                if !static_thr.same_domain(value) {
                    return Err(Error::Validation(format!(
                        "covenant '{}' schedule entry on {date} does not match threshold domain/currency",
                        self.covenant.label
                    )));
                }
                if !cov_type.allows_negative_threshold() && value.is_negative() {
                    return Err(Error::Validation(format!(
                        "covenant '{}' schedule entry on {date} must be non-negative",
                        self.covenant.label
                    )));
                }
            }
        }
        Ok(())
    }

    /// Parse and validate a `CovenantSpec` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the specification.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid terms.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantSpec")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this specification to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Inclusive replacement window overriding the top-level specification set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantWindow {
    /// Inclusive start date of the window.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Inclusive end date of the window.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Complete replacement covenant specifications active during `[start, end]`.
    pub covenants: Vec<CovenantSpec>,
}
