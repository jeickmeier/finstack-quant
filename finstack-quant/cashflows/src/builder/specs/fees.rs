//! Fee specification types for fixed and periodic fees.

use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// Fee specification for fixed-fee and periodic-basis-point programs.
///
/// Every fixed instruction and periodic parent emits a row, including zero. Negative fixed amounts and
/// negative `bp` quotes (rebates) flow through as negative fee cashflows for
/// both variants.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[serde(remote = "Self")]
pub enum FeeSpec {
    /// Fixed fee paid once on a specified date.
    Fixed {
        /// Payment date of the fixed fee.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        date: Date,
        /// Fee amount in currency units.
        amount: Money,
    },
    /// Annual basis points over the issue-to-maturity grid. Natural anchors,
    /// unadjusted accrual, no end-of-month rule and zero payment lag apply.
    PeriodicBp {
        /// Economic balance used as the fee base.
        base: FeeBase,
        /// Fee quote in basis points per annum, stored as `Decimal` to preserve
        /// the quoted value exactly.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        bp: Decimal,
        /// Accrual and payment frequency for the fee schedule.
        frequency: Tenor,
        /// Day-count convention used to annualize the fee accrual.
        day_count: DayCount,
        /// Business-day convention applied to generated fee dates. Required:
        /// there is no default convention.
        business_day_convention: BusinessDayConvention,
        /// Holiday calendar identifier used with `business_day_convention`.
        ///
        /// Use `"weekends_only"` when only weekend adjustment is required.
        calendar_id: String,
        /// Required rule for irregular first or last fee periods.
        stub: StubKind,
        /// How the outstanding balance is sampled for fee calculation.
        accrual_basis: FeeAccrualBasis,
    },
}

impl FeeSpec {
    /// Validate a fee instruction before admission to a schedule.
    ///
    /// # Errors
    ///
    /// Rejects negative commitments, zero frequencies and unknown calendars.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Self::PeriodicBp {
            base,
            frequency,
            calendar_id,
            ..
        } = self
        {
            base.validate()?;
            if frequency.count() == 0 {
                return Err(finstack_quant_core::Error::Validation(
                    "periodic fee frequency must be positive".into(),
                ));
            }
            finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;
        }
        Ok(())
    }

    /// Return the required periodic stub rule or None for a fixed fee.
    pub fn get_stub(&self) -> Option<StubKind> {
        match self {
            Self::PeriodicBp { stub, .. } => Some(*stub),
            Self::Fixed { .. } => None,
        }
    }

    /// Return the required sampling basis or None for a fixed fee.
    pub fn get_accrual_basis(&self) -> Option<&FeeAccrualBasis> {
        match self {
            Self::PeriodicBp { accrual_basis, .. } => Some(accrual_basis),
            Self::Fixed { .. } => None,
        }
    }
}

/// Controls how the outstanding balance is sampled during fee accrual.
#[derive(
    Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FeeAccrualBasis {
    /// Use the outstanding balance at the period's accrual start, after
    /// all principal movements effective on that day.
    Opening,
    /// Integrate constant economic balances against differences of the
    /// original fee period's cumulative contractual accrual.
    Integrated,
}

/// Fee base for periodic bp fees.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
#[serde(remote = "Self")]
pub enum FeeBase {
    /// Fee base is the drawn outstanding after amortization and PIK updates.
    Drawn,
    /// Base on undrawn = max(limit - outstanding, 0).
    Undrawn {
        /// Total facility commitment used to compute the undrawn amount.
        /// A schedule build rejects a negative commitment.
        commitment: Money,
    },
}

impl FeeBase {
    /// Validate the nonnegative commitment required by an undrawn fee.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Self::Undrawn { commitment } = self
            && commitment.amount_decimal() < Decimal::ZERO
        {
            return Err(finstack_quant_core::Error::Validation(
                "undrawn fee commitment must be nonnegative".into(),
            ));
        }
        Ok(())
    }
}

/// Fee tier for utilization-based fee structures.
///
/// The tier with the highest threshold not exceeding utilization applies, so
/// a higher utilization moves into a higher tier; below the lowest threshold
/// no tier applies. Tiers must be sorted by threshold (strictly ascending);
/// [`evaluate_fee_tiers`] rejects unordered tiers.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct FeeTier {
    /// Utilization threshold (0.0 to 1.0). Fee applies when utilization >= this threshold.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub threshold: Decimal,
    /// Fee rate in basis points for this tier.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub bp: Decimal,
}

impl FeeTier {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        validate_fraction(self.threshold, "fee threshold")
    }
}

fn validate_fraction(value: Decimal, label: &str) -> finstack_quant_core::Result<()> {
    if !(Decimal::ZERO..=Decimal::ONE).contains(&value) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} must be in [0, 1], got {value}"
        )));
    }
    Ok(())
}

macro_rules! validated_fee_wire {
    ($ty:ty) => {
        impl serde::Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.validate().map_err(serde::ser::Error::custom)?;
                Self::serialize(self, serializer)
            }
        }
        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = Self::deserialize(deserializer)?;
                value.validate().map_err(serde::de::Error::custom)?;
                Ok(value)
            }
        }
    };
}
validated_fee_wire!(FeeBase);
validated_fee_wire!(FeeSpec);
validated_fee_wire!(FeeTier);

/// Select the signed annual basis points applying to the whole utilization.
/// The highest threshold at or below utilization wins. Empty tables and
/// below-first values return None, distinct from an explicit zero quote.
///
/// # Arguments
///
/// * `tiers` - Thresholds in [0, 1] in strictly increasing input order.
/// * `utilization` - Owner-supplied decimal fraction in [0, 1].
///
/// # Errors
///
/// Rejects invalid utilization, out-of-domain thresholds and unordered tiers
/// before selecting any rate.
pub fn evaluate_fee_tiers(
    tiers: &[FeeTier],
    utilization: Decimal,
) -> finstack_quant_core::Result<Option<Decimal>> {
    validate_fraction(utilization, "fee utilization")?;
    for tier in tiers {
        tier.validate()?;
    }
    if let Some(w) = tiers.windows(2).find(|w| w[0].threshold >= w[1].threshold) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "evaluate_fee_tiers: tier thresholds must be strictly ascending, \
             found {} followed by {}",
            w[0].threshold, w[1].threshold
        )));
    }
    Ok(tiers
        .iter()
        .rev()
        .find(|tier| utilization >= tier.threshold)
        .map(|tier| tier.bp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn fee_spec_rejects_unknown_fields() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::Date;
        use time::Month;

        // Round-trip a valid spec, then inject a typo'd field: strict serde
        // must reject it instead of silently ignoring the typo.
        let spec = FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(50),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".to_string(),
            stub: StubKind::ShortFront,
            accrual_basis: FeeAccrualBasis::Integrated,
        };
        let mut value = serde_json::to_value(&spec).expect("serializable spec");
        for key in ["stub", "business_day_convention", "accrual_basis"] {
            let mut missing = value.clone();
            missing["periodic_bp"].as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<FeeSpec>(missing).is_err());
        }
        let mut obsolete = value.clone();
        obsolete["periodic_bp"]["accrual_basis"] = serde_json::json!("point_in_time");
        assert!(serde_json::from_value::<FeeSpec>(obsolete).is_err());
        let inner = value
            .get_mut("periodic_bp")
            .expect("externally tagged variant")
            .as_object_mut()
            .expect("struct variant body");
        inner.insert("acrual_basis".to_string(), serde_json::json!("opening"));
        let result: Result<FeeSpec, _> = serde_json::from_value(value);
        assert!(
            result.is_err(),
            "FeeSpec::PeriodicBp must reject typo'd field, got {result:?}"
        );

        let spec = FeeSpec::Fixed {
            date: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
            amount: Money::from((100_i64, Currency::USD)),
        };
        let mut value = serde_json::to_value(&spec).expect("serializable spec");
        let inner = value
            .get_mut("fixed")
            .expect("externally tagged variant")
            .as_object_mut()
            .expect("struct variant body");
        inner.insert("ammount".to_string(), serde_json::json!(1.0));
        let result: Result<FeeSpec, _> = serde_json::from_value(value);
        assert!(
            result.is_err(),
            "FeeSpec::Fixed must reject typo'd field, got {result:?}"
        );
    }

    #[test]
    fn fee_tier_rejects_unknown_fields() {
        let tier = FeeTier {
            threshold: dec!(0.5),
            bp: dec!(25),
        };
        let mut value = serde_json::to_value(&tier).expect("serializable tier");
        value
            .as_object_mut()
            .expect("struct body")
            .insert("extra".to_string(), serde_json::json!(1));
        let result: Result<FeeTier, _> = serde_json::from_value(value);
        assert!(result.is_err(), "FeeTier must reject unknown fields");
    }

    #[test]
    fn evaluate_fee_tiers_rejects_unordered_thresholds() {
        let tiers = [
            FeeTier {
                threshold: dec!(0.5),
                bp: dec!(50),
            },
            FeeTier {
                threshold: dec!(0.25),
                bp: dec!(25),
            },
        ];
        let result = evaluate_fee_tiers(&tiers, dec!(0.6));
        assert!(result.is_err(), "descending thresholds must be rejected");

        let ordered = [
            FeeTier {
                threshold: dec!(0.25),
                bp: dec!(25),
            },
            FeeTier {
                threshold: dec!(0.5),
                bp: dec!(50),
            },
        ];
        assert_eq!(
            evaluate_fee_tiers(&ordered, dec!(0.6)).expect("ascending tiers"),
            Some(dec!(50))
        );
        assert_eq!(
            evaluate_fee_tiers(&ordered, dec!(0.1)).expect("ascending tiers"),
            None
        );
    }

    #[test]
    fn strict_tier_input_and_nullable_selection() {
        let tiers = [
            FeeTier {
                threshold: dec!(0.25),
                bp: dec!(-25.5),
            },
            FeeTier {
                threshold: dec!(0.5),
                bp: Decimal::ZERO,
            },
        ];
        assert_eq!(
            evaluate_fee_tiers(&tiers, dec!(0.25)).unwrap(),
            Some(dec!(-25.5))
        );
        assert_eq!(
            evaluate_fee_tiers(&tiers, dec!(0.5)).unwrap(),
            Some(Decimal::ZERO)
        );
        assert_eq!(evaluate_fee_tiers(&tiers, Decimal::ZERO).unwrap(), None);
        assert_eq!(evaluate_fee_tiers(&[], Decimal::ONE).unwrap(), None);
        for invalid in [dec!(-0.001), dec!(1.001)] {
            assert!(evaluate_fee_tiers(&[], invalid).is_err());
            assert!(
                evaluate_fee_tiers(
                    &[FeeTier {
                        threshold: invalid,
                        bp: Decimal::ZERO
                    }],
                    Decimal::ZERO
                )
                .is_err()
            );
        }
    }
}
