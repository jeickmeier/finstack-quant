//! Typed covenant values, rounding policy, outcomes, and threshold metadata.

use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::decimal::{decimal_to_f64_nearest, f64_to_decimal_model_value};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

/// Typed value carried by covenant thresholds, observations, and headroom.
///
/// The three wire representations are disjoint JSON tokens:
/// - `Money`: JSON object `{"amount": "<decimal>", "currency": "<ISO>"}`
/// - `Decimal`: JSON string `"<decimal>"` (exact via [`finstack_quant_core::wire::DecimalWire`])
/// - `Scalar`: finite JSON number (ratios in turns, fractions, or dimensionless scalars)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum CovenantValue {
    /// Exact currency-tagged monetary amount.
    Money(Money),
    /// Exact dimensionless decimal amount or threshold.
    Decimal(
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        Decimal,
    ),
    /// Floating-point scalar (typically a ratio in turns or a decimal fraction).
    Scalar(f64),
}

impl CovenantValue {
    /// Construct a scalar value.
    ///
    /// # Arguments
    ///
    /// * `value` - Scalar value (finiteness is checked during validation/evaluation).
    #[must_use]
    pub const fn from_f64_scalar(value: f64) -> Self {
        Self::Scalar(value)
    }

    /// Construct an exact decimal value.
    ///
    /// # Arguments
    ///
    /// * `value` - Exact `Decimal` value.
    #[must_use]
    pub const fn from_decimal(value: Decimal) -> Self {
        Self::Decimal(value)
    }

    /// Construct an exact currency-tagged monetary value.
    ///
    /// # Arguments
    ///
    /// * `value` - Exact `Money` value.
    #[must_use]
    pub const fn from_money(value: Money) -> Self {
        Self::Money(value)
    }

    /// Return `true` if this value is finite and valid for comparisons.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if a `Scalar` is `NaN` or infinite.
    pub fn validate(&self) -> Result<()> {
        if let Self::Scalar(v) = self
            && !v.is_finite()
        {
            return Err(Error::Validation("covenant value must be finite".into()));
        }
        Ok(())
    }

    /// Return `true` for exact `Money` or `Decimal` variants.
    #[must_use]
    pub const fn is_monetary_or_decimal(&self) -> bool {
        matches!(self, Self::Money(_) | Self::Decimal(_))
    }

    /// Return the ISO currency if this value is `Money`.
    #[must_use]
    pub const fn currency(&self) -> Option<Currency> {
        match self {
            Self::Money(m) => Some(m.currency()),
            Self::Decimal(_) | Self::Scalar(_) => None,
        }
    }

    /// Return `true` if this value is strictly negative (`-0.0` is not negative).
    #[must_use]
    pub fn is_negative(&self) -> bool {
        match self {
            Self::Money(m) => {
                m.amount_decimal().is_sign_negative() && !m.amount_decimal().is_zero()
            }
            Self::Decimal(d) => d.is_sign_negative() && !d.is_zero(),
            Self::Scalar(v) => *v < 0.0,
        }
    }

    /// Return `true` if this value is strictly positive.
    #[must_use]
    pub fn is_positive(&self) -> bool {
        match self {
            Self::Money(m) => m.amount_decimal() > Decimal::ZERO,
            Self::Decimal(d) => *d > Decimal::ZERO,
            Self::Scalar(v) => *v > 0.0,
        }
    }

    /// Return `true` if this value is numerically equal to zero (`+0.0` or `-0.0`).
    #[must_use]
    pub fn is_zero(&self) -> bool {
        match self {
            Self::Money(m) => m.amount_decimal().is_zero(),
            Self::Decimal(d) => d.is_zero(),
            Self::Scalar(v) => *v == 0.0,
        }
    }

    /// Return `true` if `self` and `other` belong to the same value domain and currency.
    #[must_use]
    pub fn same_domain(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Money(a), Self::Money(b)) => a.currency() == b.currency(),
            (Self::Decimal(_), Self::Decimal(_)) | (Self::Scalar(_), Self::Scalar(_)) => true,
            _ => false,
        }
    }

    /// Return the underlying scalar as finite `f64`, or convert exact decimals
    /// to nearest finite `f64` for model/relative-headroom calculations.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the value is non-finite or overflows `f64`.
    pub fn to_f64_checked(&self) -> Result<f64> {
        let value = match self {
            Self::Money(m) => decimal_to_f64_nearest(m.amount_decimal()),
            Self::Decimal(d) => decimal_to_f64_nearest(*d),
            Self::Scalar(v) => *v,
        };
        if !value.is_finite() {
            return Err(Error::Validation(
                "covenant value is not finite in binary64".into(),
            ));
        }
        Ok(value)
    }

    /// Compare two validated values in the same domain without loss of precision.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if values have mismatched domains/currencies
    /// or non-finite scalars.
    pub(crate) fn compare_same_domain(&self, other: &Self) -> Result<Ordering> {
        self.validate()?;
        other.validate()?;
        match (self, other) {
            (Self::Money(a), Self::Money(b)) if a.currency() == b.currency() => {
                Ok(a.amount_decimal().cmp(&b.amount_decimal()))
            }
            (Self::Money(a), Self::Money(b)) => Err(Error::Validation(format!(
                "covenant currency mismatch: {} vs {}",
                a.currency(),
                b.currency()
            ))),
            (Self::Decimal(a), Self::Decimal(b)) => Ok(a.cmp(b)),
            (Self::Scalar(a), Self::Scalar(b)) => a
                .partial_cmp(b)
                .ok_or_else(|| Error::Validation("cannot compare non-finite scalar values".into())),
            _ => Err(Error::Validation(
                "covenant value domain mismatch (money, decimal, and scalar cannot be mixed)"
                    .into(),
            )),
        }
    }

    /// Subtract `other` from `self` in their shared domain with overflow checking.
    ///
    /// Returns `Ok(None)` when exact `Decimal`/`Money` subtraction overflows or
    /// `f64` subtraction yields a non-finite result. Returns `Err` on domain mismatch.
    pub(crate) fn checked_sub_same_domain(&self, other: &Self) -> Result<Option<Self>> {
        self.validate()?;
        other.validate()?;
        match (self, other) {
            (Self::Money(a), Self::Money(b)) if a.currency() == b.currency() => {
                Ok(a.amount_decimal().checked_sub(b.amount_decimal()).map(|d| {
                    Self::Money(Money::from_decimal(normalize_decimal_zero(d), a.currency()))
                }))
            }
            (Self::Money(a), Self::Money(b)) => Err(Error::Validation(format!(
                "covenant currency mismatch: {} vs {}",
                a.currency(),
                b.currency()
            ))),
            (Self::Decimal(a), Self::Decimal(b)) => Ok(a
                .checked_sub(*b)
                .map(|d| Self::Decimal(normalize_decimal_zero(d)))),
            (Self::Scalar(a), Self::Scalar(b)) => {
                let diff = a - b;
                Ok(diff
                    .is_finite()
                    .then_some(Self::Scalar(normalize_f64_zero(diff))))
            }
            _ => Err(Error::Validation(
                "covenant value domain mismatch (money, decimal, and scalar cannot be mixed)"
                    .into(),
            )),
        }
    }

    /// Normalize signed zero to positive zero.
    #[must_use]
    pub(crate) fn normalize_zero(self) -> Self {
        match self {
            Self::Money(m) => Self::Money(Money::from_decimal(
                normalize_decimal_zero(m.amount_decimal()),
                m.currency(),
            )),
            Self::Decimal(d) => Self::Decimal(normalize_decimal_zero(d)),
            Self::Scalar(v) => Self::Scalar(normalize_f64_zero(v)),
        }
    }
}

impl From<f64> for CovenantValue {
    fn from(value: f64) -> Self {
        Self::Scalar(value)
    }
}

impl From<Decimal> for CovenantValue {
    fn from(value: Decimal) -> Self {
        Self::Decimal(value)
    }
}

impl From<Money> for CovenantValue {
    fn from(value: Money) -> Self {
        Self::Money(value)
    }
}

impl fmt::Display for CovenantValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Money(m) => write!(f, "{} {}", m.currency(), m.amount_decimal().normalize()),
            Self::Decimal(d) => write!(f, "{}", normalize_decimal_zero(*d).normalize()),
            Self::Scalar(v) => write!(f, "{v:.2}"),
        }
    }
}

fn normalize_decimal_zero(value: Decimal) -> Decimal {
    if value.is_zero() {
        Decimal::ZERO
    } else {
        value
    }
}

pub(crate) fn normalize_f64_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

/// Agreement-specified rounding applied before covenant compliance comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComparisonRounding {
    /// Decimal places to round to (`0..=28`).
    pub scale: u32,
    /// Rounding mode specified by the credit agreement.
    pub mode: RoundingMode,
}

impl ComparisonRounding {
    /// Validate the rounding scale against `Decimal::MAX_SCALE` and mode support.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `scale > 28` or `mode` is unsupported.
    pub fn validate(&self) -> Result<()> {
        if self.scale > Decimal::MAX_SCALE {
            return Err(Error::Validation(format!(
                "comparison_rounding scale {} exceeds maximum {}",
                self.scale,
                Decimal::MAX_SCALE
            )));
        }
        let _ = rounding_strategy(self.mode)?;
        Ok(())
    }

    /// Apply this rounding rule to `value` before comparison.
    ///
    /// `Money` and `Decimal` are rounded directly in `Decimal` arithmetic.
    /// `Scalar` is converted through `f64_to_decimal_model_value` and rounded
    /// into an exact `Decimal` so comparisons never drift in binary64.
    ///
    /// # Arguments
    ///
    /// * `value` - Validated finite value to round.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the rounding configuration or value is invalid.
    pub fn apply(&self, value: CovenantValue) -> Result<CovenantValue> {
        self.validate()?;
        let strategy = rounding_strategy(self.mode)?;
        Ok(match value {
            CovenantValue::Money(m) => CovenantValue::Money(Money::from_decimal(
                normalize_decimal_zero(
                    m.amount_decimal()
                        .round_dp_with_strategy(self.scale, strategy),
                ),
                m.currency(),
            )),
            CovenantValue::Decimal(d) => CovenantValue::Decimal(normalize_decimal_zero(
                d.round_dp_with_strategy(self.scale, strategy),
            )),
            CovenantValue::Scalar(v) => {
                let decimal = f64_to_decimal_model_value(v)?;
                CovenantValue::Decimal(normalize_decimal_zero(
                    decimal.round_dp_with_strategy(self.scale, strategy),
                ))
            }
        })
    }

    /// Return the continuous binary64 threshold corresponding to `round(X) <= t_r`
    /// or `round(X) >= t_r` for a strictly positive continuous random variable `X`.
    ///
    /// For continuous distributions, boundary tie points have measure zero, so
    /// `Bankers` and `MidpointAwayFromZero` share the half-quantum offset `±u/2`
    /// (`u = 10^-scale`), `Floor` and `TowardZero` share `[t_r, t_r + u)` for
    /// positive `X`, and `Ceil` uses `(t_r - u, t_r]`.
    pub(crate) fn stochastic_boundary_f64(
        &self,
        threshold: CovenantValue,
        bound_kind: super::types::BoundKind,
    ) -> Result<f64> {
        let rounded = self.apply(threshold)?;
        let t_r = match rounded {
            CovenantValue::Money(m) => m.amount_decimal(),
            CovenantValue::Decimal(d) => d,
            CovenantValue::Scalar(v) => f64_to_decimal_model_value(v)?,
        };
        let half_quantum_f64 = || 0.5 * 10_f64.powi(-(self.scale as i32));
        let boundary = match (self.mode, bound_kind) {
            (
                RoundingMode::Bankers | RoundingMode::MidpointAwayFromZero,
                super::types::BoundKind::AtMost,
            ) => {
                if self.scale < Decimal::MAX_SCALE {
                    let delta = Decimal::new(5, self.scale + 1);
                    t_r.checked_add(delta).map_or_else(
                        || decimal_to_f64_nearest(t_r) + decimal_to_f64_nearest(delta),
                        decimal_to_f64_nearest,
                    )
                } else {
                    decimal_to_f64_nearest(t_r) + half_quantum_f64()
                }
            }
            (
                RoundingMode::Bankers | RoundingMode::MidpointAwayFromZero,
                super::types::BoundKind::AtLeast,
            ) => {
                if self.scale < Decimal::MAX_SCALE {
                    let delta = Decimal::new(-5, self.scale + 1);
                    t_r.checked_add(delta).map_or_else(
                        || decimal_to_f64_nearest(t_r) + decimal_to_f64_nearest(delta),
                        decimal_to_f64_nearest,
                    )
                } else {
                    decimal_to_f64_nearest(t_r) - half_quantum_f64()
                }
            }
            (RoundingMode::Floor | RoundingMode::TowardZero, super::types::BoundKind::AtMost) => {
                let delta = Decimal::new(1, self.scale);
                t_r.checked_add(delta).map_or_else(
                    || decimal_to_f64_nearest(t_r) + decimal_to_f64_nearest(delta),
                    decimal_to_f64_nearest,
                )
            }
            (RoundingMode::Ceil, super::types::BoundKind::AtLeast) => {
                let delta = Decimal::new(-1, self.scale);
                t_r.checked_add(delta).map_or_else(
                    || decimal_to_f64_nearest(t_r) + decimal_to_f64_nearest(delta),
                    decimal_to_f64_nearest,
                )
            }
            (RoundingMode::Floor | RoundingMode::TowardZero, super::types::BoundKind::AtLeast)
            | (RoundingMode::Ceil, super::types::BoundKind::AtMost) => decimal_to_f64_nearest(t_r),
            (other, _) => {
                return Err(Error::Validation(format!(
                    "unsupported covenant rounding mode: {other}"
                )));
            }
        };
        if !boundary.is_finite() {
            return Err(Error::Validation(
                "rounded stochastic breach threshold is not finite in binary64".into(),
            ));
        }
        Ok(boundary)
    }
}

fn rounding_strategy(mode: RoundingMode) -> Result<RoundingStrategy> {
    match mode {
        RoundingMode::Bankers => Ok(RoundingStrategy::MidpointNearestEven),
        RoundingMode::MidpointAwayFromZero => Ok(RoundingStrategy::MidpointAwayFromZero),
        RoundingMode::TowardZero => Ok(RoundingStrategy::ToZero),
        RoundingMode::Floor => Ok(RoundingStrategy::ToNegativeInfinity),
        RoundingMode::Ceil => Ok(RoundingStrategy::ToPositiveInfinity),
        other => Err(Error::Validation(format!(
            "unsupported covenant rounding mode: {other}"
        ))),
    }
}

/// Source that produced the effective covenant threshold on a test date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdSource {
    /// Static threshold declared directly on `CovenantType`.
    Static,
    /// Scheduled threshold from `CovenantSpec::threshold_schedule`.
    Schedule,
    /// Lender threshold amendment from an active `CovenantWaiver`.
    Amendment,
}

/// Outcome of evaluating one covenant test on one date.
///
/// Only `Passed` and `Breached` represent a contractual pass/fail result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CovenantOutcome {
    /// Assessed test complied with its effective threshold.
    Passed,
    /// Assessed test breached its effective threshold (or was elected as a
    /// contractual breach from an indeterminate ratio).
    Breached,
    /// Ratio domain was invalid (non-positive denominator or negative gross
    /// leverage) and the agreement did not elect contractual-breach treatment.
    Indeterminate,
    /// Selected covenant was marked inactive or outside the effective window.
    Inactive,
    /// Full lender waiver applied on the test date.
    Waived,
    /// Springing activation condition was evaluated and not met.
    Untriggered,
    /// Applicable test lacked a required metric, denominator, or trigger input.
    Incomplete,
    /// Applicable qualitative covenant (`Negative`/`Affirmative`) requires external review.
    RequiresExternalAssessment,
}

/// Reason a built-in ratio covenant could not be meaningfully assessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IndeterminateReason {
    /// Supplied denominator metric was zero or negative.
    NonPositiveDenominator,
    /// Supplied gross leverage ratio was strictly negative.
    NegativeGrossLeverage,
    /// Supplied gross leverage ratio was negative and denominator was non-positive.
    NegativeGrossLeverageAndNonPositiveDenominator,
}

/// Policy electing how invalid ratio domains are reported.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IndeterminatePolicy {
    /// Report `CovenantOutcome::Indeterminate` with no modeled breach probability.
    #[default]
    Indeterminate,
    /// Record a contractual `CovenantOutcome::Breached` with `indeterminate_reason`
    /// preserved and no modeled breach probability.
    ContractualBreach,
}

/// Arithmetic overflow encountered when computing headroom measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeadroomOverflow {
    /// Neither absolute nor relative headroom could be represented.
    AbsoluteAndRelative,
    /// Absolute headroom succeeded, but normalizing by `|threshold|` overflowed binary64.
    RelativeOnly,
}
