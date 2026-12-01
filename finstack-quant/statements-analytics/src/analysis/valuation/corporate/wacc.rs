//! Weighted average cost of capital.

use finstack_quant_core::wire::DecimalWire;
use finstack_quant_statements::Result;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};

/// Capital-structure inputs of a [`wacc`] calculation.
///
/// All rates follow the crate-wide decimal convention (`0.10` means `10%`);
/// weights are decimal fractions of total capital and must sum to one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WaccInputs {
    /// Equity share of total capital as a decimal fraction (`0.6` means 60%
    /// equity-funded); non-negative.
    pub equity_weight: DecimalWire,
    /// Required return on equity in decimal form, typically from CAPM
    /// (`0.115` means `11.5%`).
    pub cost_of_equity: f64,
    /// Debt share of total capital as a decimal fraction (`0.4` means 40%
    /// debt-funded); non-negative, and sums with `equity_weight` to `1.0`.
    pub debt_weight: DecimalWire,
    /// **Pre-tax** cost of debt in decimal form: the marginal borrowing yield
    /// before the tax shield (`0.06` means `6%`).
    pub cost_of_debt: f64,
    /// Marginal corporate tax rate as a decimal fraction in `[0, 1]` (`0.25`
    /// means `25%`).
    pub tax_rate: f64,
}

/// Weighted-average cost of capital (WACC).
///
/// Blends the required return on equity with the *after-tax* cost of debt at
/// the firm's target capital structure:
///
/// ```text
/// WACC = w_E · r_E + w_D · r_D · (1 − T)
/// ```
///
/// The `(1 − T)` factor is the interest tax shield: because interest is
/// deductible, the cash cost of debt to the firm is lower than the coupon
/// investors receive. Equity carries no equivalent shield, so `cost_of_equity`
/// enters untaxed. Pass market-value weights, not book-value weights, for a
/// valuation discount rate. The result is the rate to feed to
/// [`DcfInputs::wacc`](crate::analysis::DcfInputs::wacc).
///
/// # Arguments
///
/// * `inputs` - Capital weights, the cost of equity, the pre-tax cost of debt
///   and the marginal tax rate, all decimals (see [`WaccInputs`]).
///
/// # Returns
///
/// Returns the blended discount rate as a decimal fraction.
///
/// # Errors
///
/// Returns an error if a cost is nonfinite or at or below -100%, if either weight is
/// negative, if the weights do not sum exactly to one, if
/// `tax_rate` falls outside `[0, 1]`, or if the annual effective result
/// is non-finite or at or below -100%.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::wire::DecimalWire;
/// use finstack_quant_statements_analytics::analysis::{wacc, WaccInputs};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// // 60% equity at 11.5%, 40% debt at 6% pre-tax, 25% tax rate.
/// let rate = wacc(&WaccInputs {
///     equity_weight: DecimalWire("0.6".parse()?),
///     cost_of_equity: 0.115,
///     debt_weight: DecimalWire("0.4".parse()?),
///     cost_of_debt: 0.06,
///     tax_rate: 0.25,
/// })?;
/// assert!((rate - 0.087).abs() < 1e-12);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - Modigliani, F., & Miller, M. H. (1958). "The Cost of Capital, Corporation
///   Finance and the Theory of Investment." *American Economic Review*, 48(3),
///   261-297.
/// - Modigliani, F., & Miller, M. H. (1963). "Corporate Income Taxes and the
///   Cost of Capital: A Correction." *American Economic Review*, 53(3),
///   433-443 — the source of the `(1 − T)` debt tax shield.
/// - Koller, T., Goedhart, M., & Wessels, D. (2020). *Valuation: Measuring and
///   Managing the Value of Companies* (7th ed.). Wiley. Ch. 13. `docs/REFERENCES.md#koller-valuation`
pub fn wacc(inputs: &WaccInputs) -> Result<f64> {
    let WaccInputs {
        equity_weight: DecimalWire(equity),
        cost_of_equity,
        debt_weight: DecimalWire(debt),
        cost_of_debt,
        tax_rate,
    } = *inputs;
    let invalid = |message: &str| finstack_quant_statements::Error::Eval(message.into());
    if equity < Decimal::ZERO || debt < Decimal::ZERO {
        return Err(invalid("WACC requires non-negative capital weights"));
    }
    // With equity held between zero and one, the complement is exact within
    // Decimal's complete scale. Addition could round a sum back to one.
    if equity > Decimal::ONE || debt != Decimal::ONE - equity {
        return Err(invalid(
            "WACC requires capital weights summing exactly to one",
        ));
    }
    if [cost_of_equity, cost_of_debt]
        .into_iter()
        .any(|rate| !rate.is_finite() || rate <= -1.0)
    {
        return Err(invalid(
            "WACC component costs must be finite annual effective rates above -100%",
        ));
    }
    if !(0.0..=1.0).contains(&tax_rate) {
        return Err(invalid("WACC requires a finite tax_rate in [0, 1]"));
    }
    let equity = equity
        .to_f64()
        .ok_or_else(|| invalid("WACC equity weight cannot be represented"))?;
    let debt = debt
        .to_f64()
        .ok_or_else(|| invalid("WACC debt weight cannot be represented"))?;
    let rate = equity * cost_of_equity + (debt * (1.0 - tax_rate)) * cost_of_debt;
    if !rate.is_finite() || rate <= -1.0 {
        return Err(invalid(
            "WACC result cannot be represented as a finite effective rate above -100%",
        ));
    }
    Ok(rate)
}
