//! Constants for margin calculations.
//!
//! Financial constants used across margin computation modules,
//! following ISDA SIMM and industry standard conventions.

use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;

/// SIMM tenor bucket boundaries in years.
pub mod tenor_buckets {
    /// 3 month bucket threshold (short-dated).
    pub const BUCKET_3M: f64 = 0.25;
}

/// The margin constants a host needs to interpret inputs and results, as one
/// serializable value.
///
/// Field names serialize in the spelling of the Rust constants they mirror.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MarginConstants {
    /// [`CALENDAR_DAYS_PER_YEAR`]: days per year for ACT/365 Fixed year fractions.
    #[serde(rename = "CALENDAR_DAYS_PER_YEAR")]
    pub calendar_days_per_year: f64,
    /// One basis point as a decimal ([`finstack_quant_core::math::units::ONE_BASIS_POINT`]).
    #[serde(rename = "ONE_BP")]
    pub one_bp: f64,
    /// SIMM tenor bucket boundaries in years, keyed by the [`tenor_buckets`] constant names.
    pub tenor_buckets: TenorBucketYears,
    /// Registry id of the BCBS-IOSCO regulatory IM schedule.
    #[serde(rename = "BCBS_IOSCO_SCHEDULE_ID")]
    pub bcbs_iosco_schedule_id: String,
    /// Margin period of risk, in business days, stamped on haircut-based IM results.
    #[serde(rename = "HAIRCUT_MPOR_DAYS")]
    pub haircut_mpor_days: u32,
    /// SIMM tenor bucket labels accepted by the sensitivity containers, shortest first.
    #[serde(rename = "SIMM_TENORS")]
    pub simm_tenors: Vec<String>,
    /// Number of SIMM commodity buckets.
    #[serde(rename = "SIMM_COMMODITY_BUCKET_COUNT")]
    pub simm_commodity_bucket_count: u8,
}

/// SIMM tenor bucket boundaries in years (the [`tenor_buckets`] constants).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "SCREAMING_SNAKE_CASE")]
pub struct TenorBucketYears {
    /// 3 month bucket threshold.
    pub bucket_3m: f64,
}

impl MarginConstants {
    /// The constants compiled into this build.
    #[must_use]
    pub fn current() -> Self {
        Self {
            calendar_days_per_year: CALENDAR_DAYS_PER_YEAR,
            one_bp: finstack_quant_core::math::units::ONE_BASIS_POINT,
            tenor_buckets: TenorBucketYears {
                bucket_3m: tenor_buckets::BUCKET_3M,
            },
            bcbs_iosco_schedule_id: crate::calculators::im::schedule::BCBS_IOSCO_SCHEDULE_ID
                .to_string(),
            haircut_mpor_days: crate::calculators::im::HAIRCUT_MPOR_DAYS,
            simm_tenors: crate::types::SIMM_TENORS
                .iter()
                .map(ToString::to_string)
                .collect(),
            simm_commodity_bucket_count: crate::types::SIMM_COMMODITY_BUCKET_COUNT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_serializes_under_the_rust_constant_names() {
        let value = serde_json::to_value(MarginConstants::current()).expect("serialize");
        assert_eq!(value["CALENDAR_DAYS_PER_YEAR"], 365.0);
        assert_eq!(value["ONE_BP"], 0.0001);
        assert_eq!(value["tenor_buckets"]["BUCKET_3M"], 0.25);
        assert_eq!(value["HAIRCUT_MPOR_DAYS"], 2);
        assert_eq!(value["SIMM_TENORS"][0], "2W");
        assert_eq!(value["SIMM_COMMODITY_BUCKET_COUNT"], 17);
        assert_eq!(
            serde_json::from_value::<MarginConstants>(value).expect("round trip"),
            MarginConstants::current()
        );
    }
}
