//! Margin-specific metrics.
//!
//! This module provides metrics calculators for margin-related analysis:
//!
//! - Margin utilization
//! - Excess collateral
//! - Margin funding cost
//! - Haircut sensitivity (Haircut01)

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::units::{BASIS_POINTS_PER_UNIT, ONE_BASIS_POINT};
use finstack_quant_core::money::Money;
use tracing::warn;

/// Reject implicit cross-currency operands.
///
/// The workspace forbids implicit cross-currency math: converting requires an
/// explicit [`finstack_quant_core::money::fx::FxProvider`] so the applied policy can be
/// stamped into the result.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when `actual` differs
/// from `expected`.
pub(crate) fn ensure_same_currency(what: &str, expected: Currency, actual: Currency) -> Result<()> {
    if expected == actual {
        return Ok(());
    }
    warn!(context = what, expected = %expected, got = %actual, "margin currency mismatch");
    Err(finstack_quant_core::Error::Validation(format!(
        "{what} currency mismatch: expected {expected}, got {actual}"
    )))
}

/// Margin utilization result.
///
/// Ratio of posted margin to required margin.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "MarginUtilizationWire", into = "MarginUtilizationWire")]
pub struct MarginUtilization {
    /// Posted margin amount
    pub posted: Money,
    /// Required margin amount
    pub required: Money,
    /// Utilization ratio (posted / required)
    pub ratio: f64,
}

// Only primitive amounts are serialized. The ratio is derived on decode, so
// positive collateral against zero requirement never writes invalid JSON infinity.
#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct MarginUtilizationWire {
    posted: Money,
    required: Money,
}

impl TryFrom<MarginUtilizationWire> for MarginUtilization {
    type Error = finstack_quant_core::Error;
    fn try_from(value: MarginUtilizationWire) -> Result<Self> {
        Self::new(value.posted, value.required)
    }
}

impl From<MarginUtilization> for MarginUtilizationWire {
    fn from(value: MarginUtilization) -> Self {
        Self {
            posted: value.posted,
            required: value.required,
        }
    }
}

impl MarginUtilization {
    /// Create a new margin utilization result.
    ///
    /// # Arguments
    ///
    /// * `posted` - Non-negative posted margin amount in the margin currency.
    /// * `required` - Non-negative required margin amount in the same currency as `posted`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `posted` and
    /// `required` are denominated in different currencies or when either amount
    /// is negative. The ratio is a same-currency quotient; converting first
    /// requires an explicit FX policy so it cannot be done implicitly here.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_margin::metrics::MarginUtilization;
    ///
    /// let util = MarginUtilization::new(
    ///     Money::from((12_000_000_i64, Currency::USD)),
    ///     Money::from((10_000_000_i64, Currency::USD)),
    /// )?;
    /// assert!(util.is_adequate());
    ///
    /// // Cross-currency inputs are rejected rather than silently mixed.
    /// assert!(MarginUtilization::new(
    ///     Money::from((12_000_000_i64, Currency::EUR)),
    ///     Money::from((10_000_000_i64, Currency::USD)),
    /// )
    /// .is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(posted: Money, required: Money) -> Result<Self> {
        ensure_same_currency("margin utilization", posted.currency(), required.currency())?;
        if posted.amount_decimal().is_sign_negative()
            || required.amount_decimal().is_sign_negative()
        {
            return Err(finstack_quant_core::Error::Validation(
                "margin amounts must be finite and nonnegative".into(),
            ));
        }

        let ratio = if !required.amount_decimal().is_zero() {
            posted.ratio(required)?
        } else if !posted.amount_decimal().is_zero() {
            f64::INFINITY
        } else {
            1.0
        };

        Ok(Self {
            posted,
            required,
            ratio,
        })
    }

    /// Check if margin is adequate (`posted >= required` in the same currency).
    #[must_use]
    pub fn is_adequate(&self) -> bool {
        self.posted.currency() == self.required.currency()
            && self.posted.amount_decimal() >= self.required.amount_decimal()
    }

    /// Get the shortfall amount (if any) using exact decimal arithmetic.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `posted` and
    /// `required` have mismatched currencies, or an overflow error if
    /// `required - posted` exceeds the representable decimal range.
    pub fn shortfall(&self) -> finstack_quant_core::Result<Money> {
        ensure_same_currency(
            "margin utilization",
            self.posted.currency(),
            self.required.currency(),
        )?;
        if self.posted.amount_decimal() < self.required.amount_decimal() {
            self.required.checked_sub(self.posted)
        } else {
            Ok(Money::zero(self.posted.currency()))
        }
    }
}

/// Excess collateral result.
///
/// Amount of collateral above the required level.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "ExcessCollateralWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct ExcessCollateral {
    /// Collateral value
    pub collateral_value: Money,
    /// Required value
    pub required_value: Money,
    /// Excess amount (positive) or shortfall (negative)
    pub excess: Money,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ExcessCollateralWire {
    collateral_value: Money,
    required_value: Money,
    excess: Money,
}

impl TryFrom<ExcessCollateralWire> for ExcessCollateral {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: ExcessCollateralWire) -> Result<Self> {
        let expected = Self::new(wire.collateral_value, wire.required_value)?;
        ensure_same_currency(
            "excess collateral excess",
            expected.excess.currency(),
            wire.excess.currency(),
        )?;
        if wire.excess != expected.excess {
            return Err(finstack_quant_core::Error::Validation(format!(
                "excess collateral excess {} does not match collateral_value - required_value ({})",
                wire.excess, expected.excess
            )));
        }
        Ok(expected)
    }
}

impl ExcessCollateral {
    /// Create a new excess collateral result.
    ///
    /// # Arguments
    ///
    /// * `collateral_value` - Non-negative market value of posted collateral in the margin currency.
    /// * `required_value` - Non-negative required collateral value in the same currency as `collateral_value`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when
    /// `collateral_value` and `required_value` are denominated in different
    /// currencies or when either input is negative. Subtracting across
    /// currencies and stamping the difference with the collateral currency
    /// would report arithmetic nonsense as a currency-tagged amount.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_margin::metrics::ExcessCollateral;
    ///
    /// let excess = ExcessCollateral::new(
    ///     Money::from((105_000_000_i64, Currency::USD)),
    ///     Money::from((100_000_000_i64, Currency::USD)),
    /// )?;
    /// assert!(excess.has_excess());
    ///
    /// // Cross-currency inputs are rejected rather than silently mixed.
    /// assert!(ExcessCollateral::new(
    ///     Money::from((105_000_000_i64, Currency::EUR)),
    ///     Money::from((100_000_000_i64, Currency::USD)),
    /// )
    /// .is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(collateral_value: Money, required_value: Money) -> Result<Self> {
        ensure_same_currency(
            "excess collateral",
            collateral_value.currency(),
            required_value.currency(),
        )?;
        if collateral_value.amount_decimal().is_sign_negative()
            || required_value.amount_decimal().is_sign_negative()
        {
            return Err(finstack_quant_core::Error::Validation(
                "excess collateral amounts must be finite and nonnegative".into(),
            ));
        }

        let excess = collateral_value.checked_sub(required_value)?;

        Ok(Self {
            collateral_value,
            required_value,
            excess,
        })
    }

    /// Check if there is excess collateral.
    #[must_use]
    pub fn has_excess(&self) -> bool {
        !self.excess.amount_decimal().is_zero() && self.excess.amount_decimal().is_sign_positive()
    }

    /// Check if there is a shortfall.
    #[must_use]
    pub fn has_shortfall(&self) -> bool {
        self.excess.amount_decimal().is_sign_negative()
    }

    /// Excess divided by the required value (0.10 for 10%), or zero for a nonpositive requirement.
    #[must_use]
    pub fn excess_fraction(&self) -> f64 {
        if !self.required_value.amount_decimal().is_zero()
            && self.required_value.amount_decimal().is_sign_positive()
        {
            self.excess.ratio(self.required_value).unwrap_or(0.0)
        } else {
            0.0
        }
    }
}

/// Margin funding cost result.
///
/// Cost of funding posted margin collateral.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "MarginFundingCostWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct MarginFundingCost {
    /// Posted margin amount
    pub margin_posted: Money,
    /// Funding rate (annualized)
    pub funding_rate: f64,
    /// Collateral return rate (e.g., Fed Funds)
    pub collateral_rate: f64,
    /// Net funding cost (annualized)
    pub annual_cost: Money,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MarginFundingCostWire {
    margin_posted: Money,
    funding_rate: f64,
    collateral_rate: f64,
    annual_cost: Money,
}

impl TryFrom<MarginFundingCostWire> for MarginFundingCost {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: MarginFundingCostWire) -> Result<Self> {
        let expected =
            Self::calculate(wire.margin_posted, wire.funding_rate, wire.collateral_rate)?;
        ensure_same_currency(
            "margin funding cost annual_cost",
            expected.annual_cost.currency(),
            wire.annual_cost.currency(),
        )?;
        if wire.annual_cost != expected.annual_cost {
            return Err(finstack_quant_core::Error::Validation(format!(
                "margin funding cost annual_cost {} does not match margin_posted * (funding_rate - collateral_rate) ({})",
                wire.annual_cost, expected.annual_cost
            )));
        }
        Ok(expected)
    }
}

impl MarginFundingCost {
    /// Calculate margin funding cost.
    ///
    /// # Formula
    ///
    /// ```text
    /// Annual_Cost = Margin × (Funding_Rate - Collateral_Rate)
    /// ```
    ///
    /// # Arguments
    ///
    /// * `margin_posted` - Non-negative posted margin; the cost is stated in its currency.
    /// * `funding_rate` - Unsecured funding rate as an annualized decimal (0.05 is 5%).
    /// * `collateral_rate` - Rate earned on posted collateral as an annualized decimal.
    ///
    /// # Errors
    ///
    /// Returns an error when `margin_posted` is negative, either rate or the
    /// funding spread is non-finite, or the annual cost overflows the Decimal
    /// amount range.
    pub fn calculate(
        margin_posted: Money,
        funding_rate: f64,
        collateral_rate: f64,
    ) -> Result<Self> {
        if margin_posted.amount_decimal().is_sign_negative() {
            return Err(finstack_quant_core::Error::Validation(
                "posted margin must be finite and nonnegative".into(),
            ));
        }
        finstack_quant_core::validation::validate_f64_finite(funding_rate, "funding_rate")?;
        finstack_quant_core::validation::validate_f64_finite(collateral_rate, "collateral_rate")?;
        let spread = funding_rate - collateral_rate;
        let annual_cost = margin_posted.checked_mul_f64(spread)?;

        Ok(Self {
            margin_posted,
            funding_rate,
            collateral_rate,
            annual_cost,
        })
    }

    /// Get the annualized funding spread as a decimal rate.
    #[must_use]
    pub fn spread_rate(&self) -> f64 {
        self.funding_rate - self.collateral_rate
    }

    /// Get the annualized funding spread in basis points.
    #[must_use]
    pub fn spread_bp(&self) -> f64 {
        self.spread_rate() * BASIS_POINTS_PER_UNIT
    }

    /// Calculate cost for a specific period.
    ///
    /// # Arguments
    ///
    /// * `year_fraction` - Non-negative length of the period in years; scales the annual cost linearly.
    ///
    /// # Errors
    ///
    /// Returns an error when `year_fraction` is negative or non-finite, or the
    /// period cost overflows the Decimal amount range.
    pub fn cost_for_period(&self, year_fraction: f64) -> Result<Money> {
        finstack_quant_core::validation::validate_f64_non_negative(year_fraction, "year_fraction")?;
        self.annual_cost.checked_mul_f64(year_fraction)
    }
}

/// Haircut sensitivity (Haircut01) result.
///
/// Change in PV for a 1bp change in haircut.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "Haircut01Wire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct Haircut01 {
    /// Collateral value
    pub collateral_value: Money,
    /// Current haircut (decimal)
    #[schemars(range(min = 0.0, max = 1.0))]
    pub current_haircut: f64,
    /// PV change for +1bp haircut
    pub pv_change: Money,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Haircut01Wire {
    collateral_value: Money,
    current_haircut: f64,
    pv_change: Money,
}

impl TryFrom<Haircut01Wire> for Haircut01 {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: Haircut01Wire) -> Result<Self> {
        let expected = Self::calculate(wire.collateral_value, wire.current_haircut)?;
        ensure_same_currency(
            "haircut01 pv_change",
            expected.pv_change.currency(),
            wire.pv_change.currency(),
        )?;
        if wire.pv_change != expected.pv_change {
            return Err(finstack_quant_core::Error::Validation(format!(
                "haircut01 pv_change {} does not match collateral_value * 0.0001 ({})",
                wire.pv_change, expected.pv_change
            )));
        }
        Ok(expected)
    }
}

impl Haircut01 {
    /// Calculate Haircut01.
    ///
    /// # Formula
    ///
    /// ```text
    /// Haircut01 = Collateral_Value × 0.0001
    /// ```
    ///
    /// # Arguments
    ///
    /// * `collateral_value` - Non-negative collateral market value; the PV change is stated in its currency.
    /// * `current_haircut` - Current haircut as a decimal fraction in `[0.0, 1.0]` (0.02 is 2%), stored for reporting.
    ///
    /// # Errors
    ///
    /// Returns an error when `collateral_value` is negative, `current_haircut`
    /// is non-finite or outside `[0.0, 1.0]`, or the one-basis-point PV change
    /// overflows the Decimal amount range.
    pub fn calculate(collateral_value: Money, current_haircut: f64) -> Result<Self> {
        if collateral_value.amount_decimal().is_sign_negative() {
            return Err(finstack_quant_core::Error::Validation(
                "collateral value must be finite and nonnegative".into(),
            ));
        }
        finstack_quant_core::validation::validate_f64_unit_interval(
            current_haircut,
            "current_haircut",
        )?;
        let pv_change = collateral_value.checked_mul_f64(ONE_BASIS_POINT)?;

        Ok(Self {
            collateral_value,
            current_haircut,
            pv_change,
        })
    }

    /// Get the haircut in basis points.
    #[must_use]
    pub fn haircut_bp(&self) -> f64 {
        self.current_haircut * BASIS_POINTS_PER_UNIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use serde_json::json;

    #[test]
    fn margin_utilization() {
        let posted = Money::from((12_000_000_i64, Currency::USD));
        let required = Money::from((10_000_000_i64, Currency::USD));
        let util = MarginUtilization::new(posted, required).unwrap();

        assert!(util.is_adequate());
        assert_eq!(util.ratio, 1.2);
        assert_eq!(
            util.shortfall()
                .expect("valid margin shortfall fixture")
                .amount(),
            0.0
        );
    }

    #[test]
    fn margin_shortfall() {
        let posted = Money::from((8_000_000_i64, Currency::USD));
        let required = Money::from((10_000_000_i64, Currency::USD));
        let util = MarginUtilization::new(posted, required).unwrap();

        assert!(!util.is_adequate());
        assert_eq!(util.ratio, 0.8);
        assert_eq!(
            util.shortfall()
                .expect("valid margin shortfall fixture")
                .amount(),
            2_000_000.0
        );
    }

    #[test]
    fn excess_collateral() {
        let collateral = Money::from((105_000_000_i64, Currency::USD));
        let required = Money::from((100_000_000_i64, Currency::USD));
        let excess = ExcessCollateral::new(collateral, required).unwrap();

        assert!(excess.has_excess());
        assert!(!excess.has_shortfall());
        assert_eq!(excess.excess.amount(), 5_000_000.0);
        assert_eq!(excess.excess_fraction(), 0.05);
    }

    #[test]
    fn margin_funding_cost() {
        let margin = Money::from((50_000_000_i64, Currency::USD));
        let funding_rate = 0.055; // 5.5%
        let collateral_rate = 0.053; // 5.3%

        let cost = MarginFundingCost::calculate(margin, funding_rate, collateral_rate).unwrap();

        assert!((cost.spread_rate() - 0.002).abs() < 1e-10); // 20bp
        assert!((cost.spread_bp() - 20.0).abs() < 1e-10);
        assert!((cost.annual_cost.amount() - 100_000.0).abs() < 0.01); // 50M × 0.2%
    }

    #[test]
    fn margin_utilization_rejects_currency_mismatch() {
        let posted = Money::from((12_000_000_i64, Currency::EUR));
        let required = Money::from((10_000_000_i64, Currency::USD));

        let err = MarginUtilization::new(posted, required).unwrap_err();
        assert!(
            matches!(err, finstack_quant_core::Error::Validation(_)),
            "expected a Validation error, got {err:?}"
        );
    }

    #[test]
    fn excess_collateral_rejects_currency_mismatch() {
        let collateral = Money::from((105_000_000_i64, Currency::EUR));
        let required = Money::from((100_000_000_i64, Currency::USD));

        let err = ExcessCollateral::new(collateral, required).unwrap_err();
        assert!(
            matches!(err, finstack_quant_core::Error::Validation(_)),
            "expected a Validation error, got {err:?}"
        );
    }

    #[test]
    fn haircut01() {
        let collateral = Money::from((100_000_000_i64, Currency::USD));
        let h01 = Haircut01::calculate(collateral, 0.02).unwrap();

        assert_eq!(h01.pv_change.amount(), 10_000.0); // 100M × 0.01%
        assert_eq!(h01.haircut_bp(), 200.0); // 2% = 200bp
    }

    #[test]
    fn exact_decimal_precision_preserved_at_1e16_plus_one_cent() {
        let base = Money::from_decimal_str("10000000000000000.00", Currency::USD).expect("base");
        let plus_cent =
            Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("base+0.01");
        let one_cent = Money::from_decimal_str("0.01", Currency::USD).expect("0.01");
        let neg_one_cent = Money::from_decimal_str("-0.01", Currency::USD).expect("-0.01");

        // MarginUtilization: $0.01 shortfall at $1e16 is detected exactly even though f64 ratio rounds to 1.0.
        let util = MarginUtilization::new(base, plus_cent).expect("valid utilization");
        assert!(!util.is_adequate());
        assert_eq!(util.shortfall().expect("exact shortfall"), one_cent);

        // ExcessCollateral: exact +$0.01 excess and -$0.01 shortfall at $1e16.
        let excess = ExcessCollateral::new(plus_cent, base).expect("valid excess");
        assert!(excess.has_excess());
        assert!(!excess.has_shortfall());
        assert_eq!(excess.excess, one_cent);

        let shortfall = ExcessCollateral::new(base, plus_cent).expect("valid shortfall");
        assert!(!shortfall.has_excess());
        assert!(shortfall.has_shortfall());
        assert_eq!(shortfall.excess, neg_one_cent);
    }

    #[test]
    fn metric_constructors_reject_negative_and_out_of_range_inputs() {
        let neg = Money::from((-1_i64, Currency::USD));
        let pos = Money::from((100_i64, Currency::USD));
        let zero = Money::zero(Currency::USD);

        assert!(ExcessCollateral::new(neg, pos).is_err());
        assert!(ExcessCollateral::new(pos, neg).is_err());
        assert!(ExcessCollateral::new(zero, zero).is_ok());

        assert!(MarginFundingCost::calculate(neg, 0.05, 0.03).is_err());
        assert!(MarginFundingCost::calculate(pos, f64::NAN, 0.03).is_err());
        assert!(MarginFundingCost::calculate(pos, 0.05, f64::INFINITY).is_err());
        let benefit =
            MarginFundingCost::calculate(pos, -0.005, 0.005).expect("negative rates & benefit ok");
        assert!(benefit.annual_cost.amount_decimal().is_sign_negative());
        assert!(benefit.cost_for_period(-0.25).is_err());
        assert!(benefit.cost_for_period(f64::NAN).is_err());
        assert!(benefit.cost_for_period(0.0).is_ok());

        assert!(Haircut01::calculate(neg, 0.02).is_err());
        for bad_haircut in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                Haircut01::calculate(pos, bad_haircut).is_err(),
                "haircut {bad_haircut} must be rejected"
            );
        }
        assert!(Haircut01::calculate(zero, 0.0).is_ok());
        assert!(Haircut01::calculate(pos, 1.0).is_ok());
    }

    #[test]
    fn metric_wire_deserialization_rejects_unknown_fields_and_tampered_values() {
        // ExcessCollateral: valid excess, zero, and shortfall round-trips.
        for (coll, req) in [
            (
                Money::from((120_i64, Currency::USD)),
                Money::from((100_i64, Currency::USD)),
            ),
            (Money::zero(Currency::USD), Money::zero(Currency::USD)),
            (
                Money::from((95_i64, Currency::USD)),
                Money::from((100_i64, Currency::USD)),
            ),
        ] {
            let valid = ExcessCollateral::new(coll, req).expect("valid excess");
            let wire = serde_json::to_value(&valid).expect("serialize excess");
            let round_trip: ExcessCollateral =
                serde_json::from_value(wire).expect("deserialize valid excess");
            assert_eq!(round_trip, valid);
        }

        let excess_wire = serde_json::to_value(
            ExcessCollateral::new(
                Money::from((120_i64, Currency::USD)),
                Money::from((100_i64, Currency::USD)),
            )
            .expect("valid"),
        )
        .expect("serialize");
        let mut excess_unknown = excess_wire.clone();
        excess_unknown["unknown_field"] = json!(1);
        let err = serde_json::from_value::<ExcessCollateral>(excess_unknown)
            .expect_err("unknown field must fail");
        assert!(err.to_string().contains("unknown field"), "{err}");

        let mut excess_tampered = excess_wire.clone();
        excess_tampered["excess"]["amount"] = json!("21");
        assert!(serde_json::from_value::<ExcessCollateral>(excess_tampered).is_err());

        let mut excess_currency_mismatch = excess_wire.clone();
        excess_currency_mismatch["excess"]["currency"] = json!("EUR");
        assert!(serde_json::from_value::<ExcessCollateral>(excess_currency_mismatch).is_err());

        let mut excess_neg = excess_wire;
        excess_neg["collateral_value"]["amount"] = json!("-10");
        excess_neg["excess"]["amount"] = json!("-110");
        assert!(serde_json::from_value::<ExcessCollateral>(excess_neg).is_err());

        // MarginFundingCost: valid positive cost, funding benefit, and zero balance round-trips.
        for (posted, f_rate, c_rate) in [
            (Money::from((10_000_000_i64, Currency::USD)), 0.055, 0.0525),
            (Money::from((10_000_000_i64, Currency::EUR)), -0.005, 0.002),
            (Money::zero(Currency::USD), 0.05, 0.03),
        ] {
            let valid =
                MarginFundingCost::calculate(posted, f_rate, c_rate).expect("valid funding cost");
            let wire = serde_json::to_value(&valid).expect("serialize funding cost");
            let round_trip: MarginFundingCost =
                serde_json::from_value(wire).expect("deserialize valid funding cost");
            assert_eq!(round_trip, valid);
        }

        let funding_wire = serde_json::to_value(
            MarginFundingCost::calculate(Money::from((10_000_000_i64, Currency::USD)), 0.05, 0.03)
                .expect("valid"),
        )
        .expect("serialize");
        let mut funding_unknown = funding_wire.clone();
        funding_unknown["unknown_field"] = json!(1);
        let err = serde_json::from_value::<MarginFundingCost>(funding_unknown)
            .expect_err("unknown field must fail");
        assert!(err.to_string().contains("unknown field"), "{err}");

        let mut funding_tampered = funding_wire.clone();
        funding_tampered["annual_cost"]["amount"] = json!("199999");
        assert!(serde_json::from_value::<MarginFundingCost>(funding_tampered).is_err());

        let mut funding_currency_mismatch = funding_wire.clone();
        funding_currency_mismatch["annual_cost"]["currency"] = json!("EUR");
        assert!(serde_json::from_value::<MarginFundingCost>(funding_currency_mismatch).is_err());

        let mut funding_neg = funding_wire;
        funding_neg["margin_posted"]["amount"] = json!("-100");
        funding_neg["annual_cost"]["amount"] = json!("-2");
        assert!(serde_json::from_value::<MarginFundingCost>(funding_neg).is_err());

        // Haircut01: valid round-trips and rejections.
        for haircut in [0.0, 0.02, 1.0] {
            let valid = Haircut01::calculate(Money::from((5_000_000_i64, Currency::USD)), haircut)
                .expect("valid haircut01");
            let wire = serde_json::to_value(&valid).expect("serialize haircut01");
            let round_trip: Haircut01 =
                serde_json::from_value(wire).expect("deserialize valid haircut01");
            assert_eq!(round_trip, valid);
        }

        let h01_wire = serde_json::to_value(
            Haircut01::calculate(Money::from((5_000_000_i64, Currency::USD)), 0.02).expect("valid"),
        )
        .expect("serialize");
        let mut h01_unknown = h01_wire.clone();
        h01_unknown["unknown_field"] = json!(1);
        let err =
            serde_json::from_value::<Haircut01>(h01_unknown).expect_err("unknown field must fail");
        assert!(err.to_string().contains("unknown field"), "{err}");

        let mut h01_tampered = h01_wire.clone();
        h01_tampered["pv_change"]["amount"] = json!("501");
        assert!(serde_json::from_value::<Haircut01>(h01_tampered).is_err());

        let mut h01_currency_mismatch = h01_wire.clone();
        h01_currency_mismatch["pv_change"]["currency"] = json!("EUR");
        assert!(serde_json::from_value::<Haircut01>(h01_currency_mismatch).is_err());

        let mut h01_bad_hc = h01_wire.clone();
        h01_bad_hc["current_haircut"] = json!(1.05);
        assert!(serde_json::from_value::<Haircut01>(h01_bad_hc).is_err());

        let mut h01_neg = h01_wire;
        h01_neg["collateral_value"]["amount"] = json!("-5000000");
        h01_neg["pv_change"]["amount"] = json!("-500");
        assert!(serde_json::from_value::<Haircut01>(h01_neg).is_err());
    }
}
