//! Variation margin and initial margin parameter specifications.
//!
//! Defines the threshold, MTA (Minimum Transfer Amount), and other parameters
//! that govern margin call mechanics.

use super::enums::{ImMethodology, MarginTenor};
use super::serde_validation;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

use crate::registry::embedded_registry;

/// Variation margin parameters.
///
/// These parameters govern the daily (or periodic) exchange of variation margin
/// under a CSA agreement. VM is exchanged to eliminate mark-to-market exposure.
///
/// # ISDA CSA Standard Terms
///
/// The 2016 VM CSA introduced standardized terms for variation margin:
/// - Zero threshold for in-scope entities
/// - Daily exchange with T+1 settlement
/// - Cash or highly liquid securities as collateral
///
/// # Example
///
/// ```
/// use finstack_quant_margin::types::{MarginTenor, VmParameters};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
///
/// let vm_params = VmParameters {
///     threshold: Money::from((10_000_000_i64, Currency::USD)),
///     mta: Money::from((500_000_i64, Currency::USD)),
///     rounding: Money::from((10_000_i64, Currency::USD)),
///     independent_amount: Money::from((0_i64, Currency::USD)),
///     frequency: MarginTenor::Daily,
///     settlement_lag: 1,
/// };
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmParameters {
    /// Threshold amount below which no margin is exchanged.
    ///
    /// Under BCBS-IOSCO rules for covered entities, VM threshold must be zero.
    /// Legacy bilateral CSAs may have non-zero thresholds.
    pub threshold: Money,

    /// Minimum Transfer Amount (MTA).
    ///
    /// Margin calls below MTA are not made. BCBS-IOSCO permits combined
    /// IM+VM MTA up to €500,000 equivalent.
    pub mta: Money,

    /// Rounding increment for margin amounts.
    ///
    /// Margin calls are typically rounded to the nearest multiple of this amount.
    pub rounding: Money,

    /// Independent Amount (IA) / Additional Margin.
    ///
    /// Fixed collateral amount required regardless of exposure.
    /// Often used for credit enhancement or as a buffer.
    pub independent_amount: Money,

    /// Margin call frequency.
    ///
    /// Under BCBS-IOSCO, daily margin exchange is required.
    pub frequency: MarginTenor,

    /// Settlement lag in business days (T+n).
    ///
    /// Standard is T+1 for VM under 2016 VM CSA.
    pub settlement_lag: u32,
}

impl VmParameters {
    /// Create VM parameters with zero threshold (regulatory standard).
    ///
    /// # Arguments
    ///
    /// * `currency` - CSA base currency; selects any registry currency
    ///   overrides (such as JPY UMR limits) and stamps monetary fields in this
    ///   currency.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded.
    pub fn regulatory_standard(currency: Currency) -> Result<Self> {
        embedded_registry()?.defaults.vm_params(currency)
    }

    /// Create VM parameters with a threshold (bilateral thresholds).
    ///
    /// # Arguments
    ///
    /// * `threshold` - Uncollateralized exposure allowance in major currency units; its currency selects the currency of the default rounding and independent amounts.
    /// * `mta` - Minimum transfer amount in the threshold currency, below which a margin transfer is not requested.
    #[must_use]
    pub fn with_threshold(threshold: Money, mta: Money) -> Self {
        let currency = threshold.currency();
        Self {
            threshold,
            mta,
            rounding: Money::from((10000_i64, currency)),
            independent_amount: Money::from((0_i64, currency)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        }
    }

    /// Validate all monetary elections in the contractual currency.
    ///
    /// # Arguments
    ///
    /// * `currency` - CSA base currency; no implicit FX conversion is performed.
    ///
    /// # Errors
    ///
    /// Rejects non-finite, negative, or cross-currency elections.
    pub fn validate(&self, currency: Currency) -> Result<()> {
        for (name, value) in [
            ("threshold", self.threshold),
            ("MTA", self.mta),
            ("rounding", self.rounding),
            ("independent amount", self.independent_amount),
        ] {
            if value.currency() != currency || value.amount_decimal().is_sign_negative() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VM {name} must be finite, nonnegative and denominated in {currency}"
                )));
            }
        }
        if self.settlement_lag > i32::MAX as u32 {
            return Err(finstack_quant_core::Error::Validation(
                "VM settlement lag exceeds supported range".into(),
            ));
        }
        Ok(())
    }

    /// Compute the required credit support amount **before** netting
    /// against currently posted collateral, rounding, and the MTA cutoff.
    ///
    /// # ISDA CSA Formula (symmetric, bilateral)
    ///
    /// ```text
    /// Excess              = sign(Exposure) × max(0, |Exposure| − Threshold)
    /// Required Support    = Excess + Independent_Amount
    /// ```
    ///
    /// This is the single source of truth used by the margin-call
    /// calculation behind [`crate::calculators::VmCalculator::calculate`] to avoid silent
    /// formula drift between the net-exposure reporting field and the
    /// margin-call amount.
    ///
    /// # Arguments
    ///
    /// * `exposure` - Signed mark-to-market exposure in the CSA base currency
    ///   (positive means the counterparty owes the desk).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `exposure.currency()`
    /// does not match the threshold currency, or a conversion overflow if the
    /// required support is not representable.
    pub fn required_credit_support(&self, exposure: Money) -> Result<Money> {
        self.validate(exposure.currency())?;
        if exposure.abs().amount_decimal() <= self.threshold.amount_decimal() {
            return Ok(self.independent_amount);
        }
        let excess = if exposure.amount_decimal().is_sign_negative() {
            exposure.checked_add(self.threshold)?
        } else {
            exposure.checked_sub(self.threshold)?
        };
        excess.checked_add(self.independent_amount)
    }

    /// Calculate the credit support amount (margin to be delivered/returned)
    /// and keep its intermediate amounts.
    ///
    /// # ISDA CSA Formula
    ///
    /// Bilateral netting uses a **symmetric** threshold around signed exposure:
    ///
    /// ```text
    /// Excess = sign(Exposure) × max(0, |Exposure| − Threshold)
    /// Credit Support Amount = Excess + Independent_Amount − Current_Collateral
    /// ```
    ///
    /// When `Credit Support Amount` is negative and `Exposure ≥ 0`, the magnitude is
    /// **excess collateral returned** to the counterparty. When `Exposure < 0`, a
    /// negative amount means **delivery** of margin to the counterparty.
    ///
    /// Calls where the unrounded credit support amount is strictly below the
    /// Minimum Transfer Amount return zero. Deliveries round up and returns
    /// round down in magnitude to the CSA increment; an exact multiple stays
    /// unchanged. A zero increment disables rounding.
    ///
    /// This is the single implementation behind
    /// [`crate::calculators::VmCalculator::calculate`], which also reports the
    /// pre-MTA, pre-rounding amount so the reported steps are the ones
    /// actually used.
    ///
    /// # Arguments
    ///
    /// * `exposure` - Signed mark-to-market (positive = counterparty owes us)
    /// * `current_collateral` - Value of currently posted collateral
    ///
    /// # Returns
    ///
    /// `MarginCallSteps` whose `call` is the signed credit support amount
    /// (positive = collect from them; negative = return excess when
    /// `Exposure ≥ 0`, or post margin when `Exposure < 0`), zero if below MTA
    /// before rounding.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid CSA terms, mixed currencies, or an
    /// unrepresentable transfer amount.
    pub(crate) fn margin_call_steps(
        &self,
        exposure: Money,
        current_collateral: Money,
    ) -> Result<MarginCallSteps> {
        if current_collateral.currency() != self.threshold.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VM collateral currency mismatch: expected {}, got {}",
                self.threshold.currency(),
                current_collateral.currency()
            )));
        }

        let required = self.required_credit_support(exposure)?;
        let unrounded = required.checked_sub(current_collateral)?;
        let call = if unrounded.abs().amount_decimal() < self.mta.amount_decimal() {
            Money::zero(required.currency())
        } else {
            self.round_transfer_amount(unrounded, required)?
        };
        Ok(MarginCallSteps {
            required,
            unrounded,
            call,
        })
    }

    /// Round a transfer amount according to ISDA delivery/return elections.
    fn round_transfer_amount(&self, amount: Money, required: Money) -> Result<Money> {
        let increment = self.rounding.amount_decimal();
        if increment.is_zero() {
            return Ok(amount);
        }
        let magnitude = amount.abs();
        let remainder = magnitude
            .amount_decimal()
            .checked_rem(increment)
            .ok_or(finstack_quant_core::InputError::ConversionOverflow)?;
        if remainder.is_zero() {
            return Ok(amount);
        }
        let negative = amount.amount_decimal().is_sign_negative();
        let delivery = !required.amount_decimal().is_zero()
            && negative == required.amount_decimal().is_sign_negative();
        let subtract_remainder = Money::from_decimal(-remainder, amount.currency());
        let rounded = if delivery {
            magnitude.checked_sum_exact([subtract_remainder, self.rounding])?
        } else {
            magnitude.checked_sum_exact([subtract_remainder])?
        };
        Ok(if negative {
            rounded.checked_neg()
        } else {
            rounded
        })
    }
}

/// Intermediate amounts of one CSA margin-call calculation.
pub(crate) struct MarginCallSteps {
    /// Required credit support: threshold-adjusted exposure plus independent amount.
    pub(crate) required: Money,
    /// Signed `required − current collateral`, before the MTA test and rounding.
    pub(crate) unrounded: Money,
    /// Signed transfer amount after the MTA test and rounding.
    pub(crate) call: Money,
}

/// Initial margin parameters.
///
/// Initial margin is collateral posted to cover potential future exposure (PFE)
/// during the close-out period following a default. IM is required for
/// non-centrally cleared derivatives under BCBS-IOSCO rules.
///
/// # Margin Period of Risk (MPOR)
///
/// The MPOR determines the horizon over which PFE is calculated:
/// - Standard: 10 business days for bilateral derivatives
/// - Reduced: 5 days for certain liquid products
///
/// # Example
///
/// ```
/// use finstack_quant_margin::types::{ImMethodology, ImParameters};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
///
/// let im_params = ImParameters {
///     methodology: ImMethodology::Simm,
///     mpor_days: 10,
///     threshold: Money::from((50_000_000_i64, Currency::USD)),
///     mta: Money::from((0_i64, Currency::USD)), // Combined with VM MTA
///     segregated: true,
/// };
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImParameters {
    /// IM calculation methodology.
    ///
    /// Options include SIMM, regulatory schedule, or CCP methodology.
    pub methodology: ImMethodology,

    /// Margin Period of Risk in business days.
    ///
    /// Standard is 10 days under BCBS-IOSCO. CCPs may use shorter periods.
    #[serde(
        deserialize_with = "serde_validation::mpor_days::deserialize",
        serialize_with = "serde_validation::mpor_days::serialize"
    )]
    #[schemars(range(min = 1))]
    pub mpor_days: u32,

    /// Group-level IM threshold allocated to this CSA by the caller.
    ///
    /// BCBS-IOSCO permits €50M aggregate threshold at group level.
    /// Many large dealers operate with zero threshold by agreement.
    pub threshold: Money,

    /// Minimum Transfer Amount for IM.
    ///
    /// Combined IM+VM MTA must not exceed €500,000 under BCBS-IOSCO.
    pub mta: Money,

    /// Whether IM must be held in a segregated account.
    ///
    /// Under BCBS-IOSCO, IM must be segregated with a third-party custodian
    /// to protect it in case of the collecting party's insolvency.
    pub segregated: bool,
}

/// One-way IM collateral account after applying the CSA's allocated threshold.
///
/// IM remains separate from VM. Segregation determines the custody requirement;
/// it does not discount gross model risk or allow the account to offset VM.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImCollateralResult {
    /// Gross model IM after MPOR adjustment, before contractual thresholds.
    pub gross_initial_margin: Money,
    /// Target collateral balance, max(gross IM minus allocated CSA threshold, 0).
    pub required_collateral: Money,
    /// Existing nonnegative collateral balance in this one-way IM account.
    pub current_collateral: Money,
    /// Signed transfer: positive posts additional IM, negative returns excess.
    /// Absolute transfers strictly below MTA are zero; equality triggers transfer.
    pub transfer: Money,
    /// True requires separate custody with no reuse to satisfy VM obligations.
    pub segregated: bool,
}

impl ImParameters {
    /// Apply IM terms once to the gross IM of all netting sets under one CSA.
    ///
    /// # Arguments
    ///
    /// * `gross_initial_margin` - Nonnegative model IM in the threshold currency,
    ///   already calculated for `mpor_days`; this method applies no time scaling.
    /// * `current_collateral` - Nonnegative existing one-way IM account balance
    ///   in the same currency; excludes VM and the opposite party's IM account.
    ///
    /// # Returns
    ///
    /// Gross IM, threshold-adjusted target, current balance, signed MTA-filtered
    /// transfer and custody requirement. The threshold is the group's allocation
    /// to this CSA; allocation across separate CSAs is the caller's responsibility.
    ///
    /// # Errors
    ///
    /// Rejects zero MPOR, mixed currencies, negative or non-finite amounts.
    pub fn apply_collateral_terms(
        &self,
        gross_initial_margin: Money,
        current_collateral: Money,
    ) -> Result<ImCollateralResult> {
        let currency = self.threshold.currency();
        for (name, amount) in [
            ("gross IM", gross_initial_margin),
            ("current IM collateral", current_collateral),
            ("IM threshold", self.threshold),
            ("IM MTA", self.mta),
        ] {
            if amount.currency() != currency || amount.amount_decimal().is_sign_negative() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{name} must be finite, nonnegative and denominated in {currency}"
                )));
            }
        }
        if self.mpor_days == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "IM MPOR must be positive".into(),
            ));
        }
        let required_collateral =
            if gross_initial_margin.amount_decimal() <= self.threshold.amount_decimal() {
                Money::zero(currency)
            } else {
                gross_initial_margin.checked_sub(self.threshold)?
            };
        let difference = required_collateral.checked_sub(current_collateral)?;
        let transfer = if difference.abs().amount_decimal() < self.mta.amount_decimal() {
            Money::zero(currency)
        } else {
            difference
        };
        Ok(ImCollateralResult {
            gross_initial_margin,
            required_collateral,
            current_collateral,
            transfer,
            segregated: self.segregated,
        })
    }

    /// Canonical constructor: build IM parameters for a given methodology
    /// from the embedded margin registry.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded.
    ///
    /// # Arguments
    ///
    /// * `methodology` - Margin methodology selecting the regulatory calculation rules.
    /// * `currency` - ISO-4217 currency that defines scale, rounding, and display units
    pub fn for_methodology(methodology: ImMethodology, currency: Currency) -> Result<Self> {
        let registry = embedded_registry()?;
        Self::from_registry_defaults(methodology, currency, registry)
    }

    /// Shared construction path for the methodology-keyed constructors.
    pub(crate) fn from_registry_defaults(
        methodology: ImMethodology,
        currency: Currency,
        registry: &crate::registry::MarginRegistry,
    ) -> Result<Self> {
        registry.defaults.im_params(methodology, currency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vm_params_regulatory_standard() {
        let params =
            VmParameters::regulatory_standard(Currency::USD).expect("registry should load");
        assert_eq!(params.threshold, Money::from((0_i64, Currency::USD)));
        assert_eq!(params.frequency, MarginTenor::Daily);
        assert_eq!(params.settlement_lag, 1);
    }

    #[test]
    fn vm_margin_call_calculation() {
        let params = VmParameters {
            threshold: Money::from((1_000_000_i64, Currency::USD)),
            mta: Money::from((100_000_i64, Currency::USD)),
            rounding: Money::from((10_000_i64, Currency::USD)),
            independent_amount: Money::from((0_i64, Currency::USD)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        };

        // Exposure below threshold: no margin call
        let exposure = Money::from((500_000_i64, Currency::USD));
        let collateral = Money::from((0_i64, Currency::USD));
        let call = params
            .margin_call_steps(exposure, collateral)
            .expect("matching currencies should succeed")
            .call;
        assert_eq!(call, Money::from((0_i64, Currency::USD)));

        // Exposure above threshold: margin call
        let exposure = Money::from((2_000_000_i64, Currency::USD));
        let call = params
            .margin_call_steps(exposure, collateral)
            .expect("matching currencies should succeed")
            .call;
        assert_eq!(call, Money::from((1_000_000_i64, Currency::USD))); // 2M - 1M threshold

        // Amount below MTA: no call
        let exposure = Money::from((1_050_000_i64, Currency::USD));
        let call = params
            .margin_call_steps(exposure, collateral)
            .expect("matching currencies should succeed")
            .call;
        assert_eq!(call, Money::from((0_i64, Currency::USD))); // 50K < 100K MTA
    }

    #[test]
    fn vm_margin_call_mta_applies_before_rounding() {
        let params = VmParameters {
            threshold: Money::from((0_i64, Currency::USD)),
            mta: Money::from((150_000_i64, Currency::USD)),
            rounding: Money::from((10_000_i64, Currency::USD)),
            independent_amount: Money::from((0_i64, Currency::USD)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        };

        // Raw excess 147k is below MTA, so no call should be made even
        // though the rounded amount would reach the 150k threshold.
        let exposure = Money::from((147_000_i64, Currency::USD));
        let collateral = Money::from((0_i64, Currency::USD));
        let call = params
            .margin_call_steps(exposure, collateral)
            .expect("matching currencies should succeed")
            .call;
        assert_eq!(call, Money::from((0_i64, Currency::USD)));
    }

    #[test]
    fn vm_margin_call_rounds_delivery_up_and_return_down() {
        let params = VmParameters {
            threshold: Money::from((0_i64, Currency::USD)),
            mta: Money::from((100_000_i64, Currency::USD)),
            rounding: Money::from((10_000_i64, Currency::USD)),
            independent_amount: Money::from((0_i64, Currency::USD)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        };

        let delivery_to_us = params
            .margin_call_steps(
                Money::from((151_001_i64, Currency::USD)),
                Money::from((0_i64, Currency::USD)),
            )
            .expect("delivery call should calculate")
            .call;
        assert_eq!(delivery_to_us, Money::from((160_000_i64, Currency::USD)));

        let return_to_them = params
            .margin_call_steps(
                Money::from((0_i64, Currency::USD)),
                Money::from((151_001_i64, Currency::USD)),
            )
            .expect("return call should calculate")
            .call;
        assert_eq!(return_to_them, Money::from((-150_000_i64, Currency::USD)));

        let delivery_to_them = params
            .margin_call_steps(
                Money::from((-151_001_i64, Currency::USD)),
                Money::from((0_i64, Currency::USD)),
            )
            .expect("negative exposure delivery call should calculate")
            .call;
        assert_eq!(delivery_to_them, Money::from((-160_000_i64, Currency::USD)));
    }

    #[test]
    fn vm_margin_call_negative_exposure_bilateral() {
        let params = VmParameters {
            threshold: Money::from((1_000_000_i64, Currency::USD)),
            mta: Money::from((100_000_i64, Currency::USD)),
            rounding: Money::from((10_000_i64, Currency::USD)),
            independent_amount: Money::from((0_i64, Currency::USD)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        };

        // We owe the counterparty: symmetric excess applies to |Exposure| − Threshold.
        let exposure = Money::from((-2_000_000_i64, Currency::USD));
        let collateral = Money::from((0_i64, Currency::USD));
        let call = params
            .margin_call_steps(exposure, collateral)
            .expect("matching currencies should succeed")
            .call;
        assert_eq!(call, Money::from((-1_000_000_i64, Currency::USD))); // −(2M − 1M)
    }

    #[test]
    fn vm_margin_call_rejects_cross_currency_independent_amount() {
        let params = VmParameters {
            threshold: Money::from((0_i64, Currency::USD)),
            mta: Money::from((0_i64, Currency::USD)),
            rounding: Money::from((0_i64, Currency::USD)),
            independent_amount: Money::from((1_000_000_i64, Currency::EUR)),
            frequency: MarginTenor::Daily,
            settlement_lag: 1,
        };
        let zero = Money::from((0_i64, Currency::USD));
        assert!(params.margin_call_steps(zero, zero).is_err());
    }

    #[test]
    fn im_params_simm_standard() {
        let params =
            ImParameters::for_methodology(crate::types::ImMethodology::Simm, Currency::EUR)
                .expect("registry should load");
        assert_eq!(params.methodology, ImMethodology::Simm);
        assert_eq!(params.mpor_days, 10);
        assert!(params.segregated);
    }

    #[test]
    fn im_params_cleared() {
        let params = ImParameters::for_methodology(
            crate::types::ImMethodology::ClearingHouse,
            Currency::USD,
        )
        .expect("registry should load");
        assert_eq!(params.methodology, ImMethodology::ClearingHouse);
        assert_eq!(params.mpor_days, 5);
        assert!(!params.segregated);
        assert_eq!(params.threshold, Money::from((0_i64, Currency::USD)));
    }

    #[test]
    fn im_apply_collateral_terms_preserves_exact_decimal_precision() {
        let zero_terms = ImParameters {
            methodology: ImMethodology::Simm,
            mpor_days: 10,
            threshold: Money::zero(Currency::USD),
            mta: Money::zero(Currency::USD),
            segregated: true,
        };
        let gross = Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("gross");
        let current = Money::from_decimal_str("0.01", Currency::USD).expect("current");
        let res = zero_terms
            .apply_collateral_terms(gross, current)
            .expect("exact decimal IM terms");
        assert_eq!(res.required_collateral, gross);
        assert_eq!(
            res.transfer,
            Money::from_decimal_str("10000000000000000", Currency::USD).expect("1e16")
        );

        let threshold_terms = ImParameters {
            methodology: ImMethodology::Simm,
            mpor_days: 10,
            threshold: Money::from_decimal_str("0.02", Currency::USD).expect("threshold"),
            mta: Money::from_decimal_str("0.02", Currency::USD).expect("mta"),
            segregated: true,
        };
        let gross_hi =
            Money::from_decimal_str("10000000000000000.03", Currency::USD).expect("gross");
        let res_thr = threshold_terms
            .apply_collateral_terms(gross_hi, current)
            .expect("exact threshold IM terms");
        assert_eq!(res_thr.required_collateral, gross);
        assert_eq!(
            res_thr.transfer,
            Money::from_decimal_str("10000000000000000", Currency::USD).expect("1e16")
        );

        // Difference of $0.01 < $0.02 MTA -> zero transfer; difference of $0.02 == $0.02 MTA -> triggers transfer.
        let current_near =
            Money::from_decimal_str("10000000000000000.00", Currency::USD).expect("near");
        let below_mta = threshold_terms
            .apply_collateral_terms(gross_hi, current_near)
            .expect("below MTA");
        assert_eq!(below_mta.transfer, Money::zero(Currency::USD));

        let current_at_mta =
            Money::from_decimal_str("9999999999999999.99", Currency::USD).expect("at MTA");
        let at_mta = threshold_terms
            .apply_collateral_terms(gross_hi, current_at_mta)
            .expect("at MTA");
        assert_eq!(
            at_mta.transfer,
            Money::from_decimal_str("0.02", Currency::USD).expect("0.02")
        );
    }
}
