//! Margin call event types.
//!
//! Defines margin call events and their classification.

use super::collateral::CollateralAssetClass;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use std::fmt;

/// Type of margin call.
///
/// Classifies the nature of a margin call for proper processing
/// and accounting treatment.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum MarginCallType {
    /// Variation margin paid by the desk
    ///
    /// Includes new collateral posted and excess collateral returned.
    VariationMarginPost,

    /// Variation margin received by the desk
    ///
    /// Includes new collateral collected and return of collateral previously posted.
    VariationMarginCollect,
}

impl fmt::Display for MarginCallType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MarginCallType::VariationMarginPost => write!(f, "variation_margin_post"),
            MarginCallType::VariationMarginCollect => write!(f, "variation_margin_collect"),
        }
    }
}

impl std::str::FromStr for MarginCallType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "variation_margin_post" => Ok(MarginCallType::VariationMarginPost),
            "variation_margin_collect" => Ok(MarginCallType::VariationMarginCollect),
            other => Err(format!("Unknown margin call type: {}", other)),
        }
    }
}

/// Margin call event.
///
/// Represents a single margin call with all relevant details for
/// processing and settlement.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarginCall {
    /// Date the margin call is issued
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub call_date: Date,

    /// Settlement date for the margin transfer
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,

    /// Type of margin call
    pub call_type: MarginCallType,

    /// Nonnegative transfer amount; call_type specifies the desk cashflow direction.
    pub amount: Money,

    /// Specific collateral type requested (if applicable)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collateral_type: Option<CollateralAssetClass>,

    /// Mark-to-market value that triggered the call
    pub mtm_trigger: Money,

    /// Threshold in effect at time of call
    pub threshold: Money,

    /// MTA applied (may have reduced the call amount)
    pub mta_applied: Money,
}

impl MarginCall {
    /// Create a variation margin payment by the desk.
    ///
    /// # Arguments
    ///
    /// * `call_date` - CSA business date on which the margin call is issued.
    /// * `settlement_date` - CSA business date on which the transfer settles.
    /// * `amount` - Nonnegative cash amount paid by the desk in the CSA currency.
    /// * `mtm_trigger` - Signed mark-to-market exposure that triggered the call.
    /// * `threshold` - CSA threshold in effect when the call was computed.
    /// * `mta` - CSA minimum transfer amount stored in `mta_applied`.
    #[must_use]
    pub fn vm_post(
        call_date: Date,
        settlement_date: Date,
        amount: Money,
        mtm_trigger: Money,
        threshold: Money,
        mta: Money,
    ) -> Self {
        Self {
            call_date,
            settlement_date,
            call_type: MarginCallType::VariationMarginPost,
            amount,
            collateral_type: None,
            mtm_trigger,
            threshold,
            mta_applied: mta,
        }
    }

    /// Create a variation margin collection by the desk.
    ///
    /// # Arguments
    ///
    /// * `call_date` - CSA business date on which the margin call is issued.
    /// * `settlement_date` - CSA business date on which the transfer settles.
    /// * `amount` - Nonnegative cash amount received by the desk in the CSA currency.
    /// * `mtm_trigger` - Signed mark-to-market exposure that triggered the call.
    /// * `threshold` - CSA threshold in effect when the call was computed.
    /// * `mta` - CSA minimum transfer amount stored in `mta_applied`.
    #[must_use]
    pub fn vm_collect(
        call_date: Date,
        settlement_date: Date,
        amount: Money,
        mtm_trigger: Money,
        threshold: Money,
        mta: Money,
    ) -> Self {
        Self {
            call_date,
            settlement_date,
            call_type: MarginCallType::VariationMarginCollect,
            amount,
            collateral_type: None,
            mtm_trigger,
            threshold,
            mta_applied: mta,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::Month;

    fn test_date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), d)
            .expect("valid date")
    }

    #[test]
    fn margin_call_type_display() {
        assert_eq!(
            MarginCallType::VariationMarginPost.to_string(),
            "variation_margin_post"
        );
        assert_eq!(
            "variation_margin_collect"
                .parse::<MarginCallType>()
                .expect("canonical margin call type"),
            MarginCallType::VariationMarginCollect
        );
        for noncanonical in [
            "vm_post",
            "initial_margin",
            "top_up",
            "substitution",
            "variation-margin-return",
        ] {
            assert!(noncanonical.parse::<MarginCallType>().is_err());
        }
    }

    #[test]
    fn vm_post_call() {
        let call = MarginCall::vm_post(
            test_date(2025, 1, 15),
            test_date(2025, 1, 16),
            Money::from((1_000_000_i64, Currency::USD)),
            Money::from((5_000_000_i64, Currency::USD)),
            Money::from((1_000_000_i64, Currency::USD)),
            Money::from((500_000_i64, Currency::USD)),
        );

        assert_eq!(call.call_type, MarginCallType::VariationMarginPost);
        assert_eq!(call.amount, Money::from((1_000_000_i64, Currency::USD)));
    }

    #[test]
    fn vm_collect_call() {
        let call = MarginCall::vm_collect(
            test_date(2025, 1, 15),
            test_date(2025, 1, 16),
            Money::from((500_000_i64, Currency::USD)),
            Money::from((2_000_000_i64, Currency::USD)),
            Money::from((1_000_000_i64, Currency::USD)),
            Money::from((500_000_i64, Currency::USD)),
        );

        assert_eq!(call.call_type, MarginCallType::VariationMarginCollect);
    }
}
