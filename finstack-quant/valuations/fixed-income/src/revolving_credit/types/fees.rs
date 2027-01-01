//! Revolving credit fee structures, utilization tiers, and dated fee steps.

use crate::loan_terms::{FeeStep, UpfrontFee};
use finstack_quant_cashflows::builder::{FeeTier, evaluate_fee_tiers};
use finstack_quant_core::dates::Date;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// Fee structure for a revolving credit facility.
///
/// Contains the various fees charged on the facility:
/// - Upfront: one-time fee at commitment
/// - Commitment: annual fee on undrawn amount (can be tiered by utilization)
/// - Usage: annual fee on drawn amount (can be tiered by utilization)
/// - Facility: annual fee on total commitment
///
/// Flat fees can be represented as single-tier vectors.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct RevolvingCreditFees {
    /// One-time upfront (arrangement or OID) fee paid by the borrower to the
    /// lender on the commitment date, as an absolute amount or a fraction of
    /// the opening commitment. Enters the present value only while the
    /// commitment date lies after the valuation date, and the effective-rate
    /// metrics always.
    #[serde(default)]
    pub upfront_fee: Option<UpfrontFee>,

    /// Commitment fee tiers (utilization-based). Empty vector means no commitment fee.
    /// Tiers should be sorted by threshold ascending.
    #[serde(default)]
    pub commitment_fee_tiers: Vec<FeeTier>,

    /// Usage fee tiers (utilization-based). Empty vector means no usage fee.
    /// Tiers should be sorted by threshold ascending.
    #[serde(default)]
    pub usage_fee_tiers: Vec<FeeTier>,

    /// Annual facility fee rate on total commitment (basis points).
    /// Facility fee is not tiered (applies to total commitment regardless of utilization).
    pub facility_fee_bp: f64,

    /// Dated fee changes, cumulative from their dates, each shifting every
    /// tier of the corresponding fee in basis points per annum. Dates must be
    /// strictly increasing and strictly inside the facility life. Empty by
    /// default.
    #[serde(default)]
    pub steps: Vec<FeeStep>,
}

impl Default for RevolvingCreditFees {
    fn default() -> Self {
        Self {
            upfront_fee: None,
            commitment_fee_tiers: Vec::new(),
            usage_fee_tiers: Vec::new(),
            facility_fee_bp: 0.0,
            steps: Vec::new(),
        }
    }
}

/// Cumulative fee deltas in force on a date, in basis points per annum.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FeeDeltas {
    /// Shift of every commitment-fee tier.
    pub commitment_bp: f64,
    /// Shift of every usage-fee tier.
    pub usage_bp: f64,
    /// Shift of the facility fee.
    pub facility_bp: f64,
}

impl RevolvingCreditFees {
    /// Create fees with flat (non-tiered) commitment and usage fees.
    ///
    /// Convenience constructor for simple fee structures without utilization tiers.
    ///
    /// # Arguments
    ///
    /// * `commitment_fee_bp` - Annual commitment fee on the undrawn amount, in
    ///   basis points (e.g. `25.0` for 25bp). Must be finite and non-negative;
    ///   `0.0` disables the commitment fee tier.
    /// * `usage_fee_bp` - Annual usage fee on the drawn amount, in basis
    ///   points. Must be finite and non-negative; `0.0` disables the usage fee
    ///   tier.
    /// * `facility_fee_bp` - Annual facility fee on the total commitment, in
    ///   basis points. Must be finite and non-negative.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when any fee input
    /// is non-finite, negative, or a positive tier quote cannot be represented
    /// in Decimal.
    pub fn flat(
        commitment_fee_bp: f64,
        usage_fee_bp: f64,
        facility_fee_bp: f64,
    ) -> finstack_quant_core::Result<Self> {
        for (name, bp) in [
            ("commitment_fee_bp", commitment_fee_bp),
            ("usage_fee_bp", usage_fee_bp),
            ("facility_fee_bp", facility_fee_bp),
        ] {
            if !bp.is_finite() || bp < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCreditFees::flat: {name} must be finite and non-negative, got {bp}"
                )));
            }
        }
        let make_tier = |bp: f64| -> finstack_quant_core::Result<Vec<FeeTier>> {
            if bp > 0.0 {
                Ok(vec![FeeTier {
                    threshold: Decimal::ZERO,
                    bp: finstack_quant_core::decimal::f64_to_decimal(bp)?,
                }])
            } else {
                Ok(Vec::new())
            }
        };

        Ok(Self {
            upfront_fee: None,
            commitment_fee_tiers: make_tier(commitment_fee_bp)?,
            usage_fee_tiers: make_tier(usage_fee_bp)?,
            facility_fee_bp,
            steps: Vec::new(),
        })
    }

    /// Cumulative fee deltas in force on `date`: the sum of every step dated
    /// on or before it.
    ///
    /// # Arguments
    ///
    /// * `date` - Accrual date the running fees are wanted for.
    pub fn deltas_at(&self, date: Date) -> FeeDeltas {
        self.steps.iter().filter(|step| step.date <= date).fold(
            FeeDeltas::default(),
            |acc, step| FeeDeltas {
                commitment_bp: acc.commitment_bp + step.commitment_delta_bp,
                usage_bp: acc.usage_bp + step.usage_delta_bp,
                facility_bp: acc.facility_bp + step.facility_delta_bp,
            },
        )
    }

    /// Commitment fee in force on `date` for the given utilization: the tier
    /// rate plus the cumulative step delta.
    ///
    /// # Arguments
    ///
    /// * `utilization` - Drawn plus LC usage over the commitment in force, as a
    ///   decimal in `[0, 1]`, used to select the tier.
    /// * `date` - Accrual date the steps are evaluated on.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `utilization` is
    /// invalid, tiers are unordered, or the effective fee rate is non-finite or
    /// negative.
    pub fn commitment_fee_bp_at(
        &self,
        utilization: f64,
        date: Date,
    ) -> finstack_quant_core::Result<f64> {
        let rate = self.commitment_fee_bp(utilization)? + self.deltas_at(date).commitment_bp;
        if !rate.is_finite() || rate < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit effective commitment fee on {date} must be finite and \
                 non-negative, got {rate} bp"
            )));
        }
        Ok(rate)
    }

    /// Usage fee in force on `date` for the given utilization (tier rate plus
    /// cumulative step delta).
    ///
    /// # Arguments
    ///
    /// * `utilization` - Drawn plus LC usage over the commitment in force, as a
    ///   decimal in `[0, 1]`, used to select the tier.
    /// * `date` - Accrual date the steps are evaluated on.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `utilization` is
    /// invalid, tiers are unordered, or the effective fee rate is non-finite or
    /// negative.
    pub fn usage_fee_bp_at(
        &self,
        utilization: f64,
        date: Date,
    ) -> finstack_quant_core::Result<f64> {
        let rate = self.usage_fee_bp(utilization)? + self.deltas_at(date).usage_bp;
        if !rate.is_finite() || rate < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit effective usage fee on {date} must be finite and \
                 non-negative, got {rate} bp"
            )));
        }
        Ok(rate)
    }

    /// Facility fee in force on `date` (flat rate plus cumulative step delta).
    ///
    /// # Arguments
    ///
    /// * `date` - Accrual date the steps are evaluated on.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the effective
    /// facility fee rate is non-finite or negative.
    pub fn facility_fee_bp_at(&self, date: Date) -> finstack_quant_core::Result<f64> {
        let rate = self.facility_fee_bp + self.deltas_at(date).facility_bp;
        if !rate.is_finite() || rate < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit effective facility fee on {date} must be finite and \
                 non-negative, got {rate} bp"
            )));
        }
        Ok(rate)
    }

    /// Commitment fee in basis points for a utilization: the rate of the
    /// highest tier whose threshold the utilization reaches, or `0.0` when no
    /// tier applies. Tiers must be sorted by threshold ascending.
    ///
    /// # Arguments
    ///
    /// * `utilization` - Drawn plus LC usage over the commitment, as a
    ///   decimal (`0.4` = 40% used).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `utilization` is not finite or the
    /// tiers are not strictly ascending.
    pub fn commitment_fee_bp(&self, utilization: f64) -> finstack_quant_core::Result<f64> {
        tier_bp(&self.commitment_fee_tiers, utilization, "commitment")
    }

    /// Usage fee in basis points for a utilization: the rate of the highest
    /// tier whose threshold the utilization reaches, or `0.0` when no tier
    /// applies. Tiers must be sorted by threshold ascending.
    ///
    /// # Arguments
    ///
    /// * `utilization` - Drawn plus LC usage over the commitment, as a
    ///   decimal (`0.4` = 40% used).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `utilization` is not finite or the
    /// tiers are not strictly ascending.
    pub fn usage_fee_bp(&self, utilization: f64) -> finstack_quant_core::Result<f64> {
        tier_bp(&self.usage_fee_tiers, utilization, "usage")
    }

    /// Validate fee rates and utilization-tier ordering.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if !self.facility_fee_bp.is_finite() || self.facility_fee_bp < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCreditFees facility_fee_bp must be finite and non-negative, got {}",
                self.facility_fee_bp
            )));
        }
        for (label, tiers) in [
            ("commitment_fee_tiers", &self.commitment_fee_tiers),
            ("usage_fee_tiers", &self.usage_fee_tiers),
        ] {
            for (idx, tier) in tiers.iter().enumerate() {
                if !(Decimal::ZERO..=Decimal::ONE).contains(&tier.threshold)
                    || tier.bp < Decimal::ZERO
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RevolvingCreditFees {label}[{idx}] threshold must be in [0, 1] and bp >= 0"
                    )));
                }
            }
            if tiers.windows(2).any(|w| w[1].threshold <= w[0].threshold) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCreditFees {label} must be strictly increasing by threshold"
                )));
            }
        }
        Ok(())
    }
}

impl serde::Serialize for RevolvingCreditFees {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for RevolvingCreditFees {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Tier rate in basis points for a finite utilization.
fn tier_bp(tiers: &[FeeTier], utilization: f64, label: &str) -> finstack_quant_core::Result<f64> {
    let util = finstack_quant_core::decimal::f64_to_decimal(utilization).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit {label} fee: utilization must be finite, got {utilization}"
        ))
    })?;
    // The facility charges no base fee before its first tier.
    let Some(bp) = evaluate_fee_tiers(tiers, util)? else {
        return Ok(0.0);
    };
    bp.to_f64().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit {label} fee tier rate is not representable as f64"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_quotes_preserve_conversion_errors_and_missing_tiers_are_free() {
        assert!(RevolvingCreditFees::flat(1e100, 0.0, 0.0).is_err());
        assert!(RevolvingCreditFees::flat(0.0, 1e-40, 0.0).is_err());
        let fees = RevolvingCreditFees::flat(0.0, 25.125, 0.0).unwrap();
        assert_eq!(fees.commitment_fee_bp(0.5).unwrap(), 0.0);
        assert_eq!(fees.usage_fee_bp(0.5).unwrap(), 25.125);
        assert!(fees.commitment_fee_bp(1.01).is_err());
    }
}
