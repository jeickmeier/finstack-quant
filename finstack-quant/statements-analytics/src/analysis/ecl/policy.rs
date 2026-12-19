//! Accounting-policy defaults for ECL configurations.
//!
//! Runtime `Default` implementations return compile-time constants generated from
//! `data/accounting/ecl_policy.v1.json` by `scripts/codegen/generate_embedded_defaults.py`.
//! Tests parse and validate the JSON asset directly to guarantee byte-identical
//! parity between the generated defaults and the embedded policy document.

use super::{CeclConfig, EclConfig, StagingConfig};

impl Default for EclConfig {
    /// The default IFRS 9 ECL configuration from the embedded policy registry.
    fn default() -> Self {
        super::generated_defaults::default_ecl_config()
    }
}

impl Default for StagingConfig {
    /// The default IFRS 9 staging configuration from the embedded policy registry.
    fn default() -> Self {
        super::generated_defaults::default_staging_config()
    }
}

impl Default for CeclConfig {
    /// The default CECL configuration from the embedded policy registry.
    fn default() -> Self {
        super::generated_defaults::default_cecl_config()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CeclMethodology, LgdType, ReversionMethod};
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct EclPolicyRegistry {
        schema: String,
        default_ifrs9_policy_id: String,
        default_cecl_policy_id: String,
        ifrs9_policies: Vec<Ifrs9PolicyRecord>,
        cecl_policies: Vec<CeclPolicyRecord>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ifrs9PolicyRecord {
        ids: Vec<String>,
        source: String,
        source_version: String,
        effective_date: String,
        ecl: Ifrs9EclRecord,
        staging: StagingPolicyRecord,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ifrs9EclRecord {
        bucket_width_years: f64,
        lgd_type: LgdType,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StagingPolicyRecord {
        pd_delta_absolute: f64,
        pd_delta_relative: Option<f64>,
        rating_downgrade_notches: u32,
        #[serde(default)]
        rating_scale_labels: Option<Vec<String>>,
        dpd_stage2_threshold: u32,
        dpd_stage3_threshold: u32,
        qualitative_triggers_enabled: bool,
        stage3_qualitative_triggers_enabled: bool,
        cure_periods_stage2_to_1: u32,
        cure_periods_stage3_to_2: u32,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CeclPolicyRecord {
        ids: Vec<String>,
        source: String,
        source_version: String,
        effective_date: String,
        bucket_width_years: f64,
        forecast_horizon_years: f64,
        reversion_method: ReversionMethod,
        historical_annual_pd: f64,
        #[serde(default = "super::super::cecl::default_impaired_dpd_threshold")]
        impaired_dpd_threshold: u32,
        #[serde(default = "super::super::cecl::default_impaired_qualitative_triggers_enabled")]
        impaired_qualitative_triggers_enabled: bool,
        #[serde(default = "super::super::cecl::default_impaired_time_to_recovery_years")]
        impaired_time_to_recovery_years: f64,
        #[serde(default = "super::super::cecl::default_discount_expected_losses")]
        discount_expected_losses: bool,
        methodology: CeclMethodology,
    }

    #[test]
    fn production_policy_boundaries() {
        for (width, accepted) in [(0.00009999, false), (0.0001, true)] {
            assert_eq!(
                EclConfig {
                    bucket_width_years: width,
                    ..Default::default()
                }
                .validate()
                .is_ok(),
                accepted
            );
            assert_eq!(
                CeclConfig {
                    bucket_width_years: width,
                    ..Default::default()
                }
                .validate()
                .is_ok(),
                accepted
            );
        }
        for (threshold, accepted) in [(-0.001, false), (0.0, true), (1.1, true)] {
            assert_eq!(
                StagingConfig {
                    pd_delta_absolute: threshold,
                    ..Default::default()
                }
                .validate()
                .is_ok(),
                accepted
            );
        }
    }

    #[test]
    fn generated_defaults_match_embedded_ecl_policy_registry() {
        let reg: EclPolicyRegistry =
            serde_json::from_str(include_str!("../../../data/accounting/ecl_policy.v1.json"))
                .unwrap();
        assert_eq!(reg.schema, "finstack_quant.ecl_policy/1");
        assert_eq!(reg.default_ifrs9_policy_id, "ifrs9_default");
        assert_eq!(reg.default_cecl_policy_id, "cecl_default");
        assert_eq!(reg.ifrs9_policies.len(), 1);
        assert_eq!(reg.cecl_policies.len(), 1);
        let ifrs9 = &reg.ifrs9_policies[0];
        assert_eq!(ifrs9.ids, ["ifrs9_default", "ifrs9"]);
        assert_eq!(
            ifrs9.source,
            "IFRS 9 Financial Instruments, Section 5.5 impairment policy defaults"
        );
        assert_eq!(ifrs9.source_version, "2026-04");
        assert_eq!(ifrs9.effective_date, "2026-04-26");
        let staging = StagingConfig::default();
        staging.validate().unwrap();
        assert_eq!(staging.pd_delta_absolute, ifrs9.staging.pd_delta_absolute);
        assert_eq!(staging.pd_delta_relative, ifrs9.staging.pd_delta_relative);
        assert_eq!(
            staging.rating_downgrade_notches,
            ifrs9.staging.rating_downgrade_notches
        );
        assert_eq!(
            staging.rating_scale_labels,
            ifrs9.staging.rating_scale_labels
        );
        assert_eq!(
            staging.dpd_stage2_threshold,
            ifrs9.staging.dpd_stage2_threshold
        );
        assert_eq!(
            staging.dpd_stage3_threshold,
            ifrs9.staging.dpd_stage3_threshold
        );
        assert_eq!(
            staging.qualitative_triggers_enabled,
            ifrs9.staging.qualitative_triggers_enabled
        );
        assert_eq!(
            staging.stage3_qualitative_triggers_enabled,
            ifrs9.staging.stage3_qualitative_triggers_enabled
        );
        assert_eq!(
            staging.cure_periods_stage2_to_1,
            ifrs9.staging.cure_periods_stage2_to_1
        );
        assert_eq!(
            staging.cure_periods_stage3_to_2,
            ifrs9.staging.cure_periods_stage3_to_2
        );

        let ecl = EclConfig::default();
        ecl.validate().unwrap();
        assert_eq!(ecl.bucket_width_years, ifrs9.ecl.bucket_width_years);
        assert_eq!(ecl.lgd_type, ifrs9.ecl.lgd_type);

        let cecl_policy = &reg.cecl_policies[0];
        assert_eq!(cecl_policy.ids, ["cecl_default", "cecl"]);
        assert_eq!(
            cecl_policy.source,
            "ASC 326 Current Expected Credit Losses policy defaults"
        );
        assert_eq!(cecl_policy.source_version, "2026-04");
        assert_eq!(cecl_policy.effective_date, "2026-04-26");
        let cecl = CeclConfig::default();
        cecl.validate().unwrap();
        assert_eq!(cecl.bucket_width_years, cecl_policy.bucket_width_years);
        assert_eq!(
            cecl.forecast_horizon_years,
            cecl_policy.forecast_horizon_years
        );
        assert_eq!(cecl.reversion_method, cecl_policy.reversion_method);
        assert_eq!(cecl.historical_annual_pd, cecl_policy.historical_annual_pd);
        assert_eq!(
            cecl.impaired_dpd_threshold,
            cecl_policy.impaired_dpd_threshold
        );
        assert_eq!(
            cecl.impaired_qualitative_triggers_enabled,
            cecl_policy.impaired_qualitative_triggers_enabled
        );
        assert_eq!(
            cecl.impaired_time_to_recovery_years,
            cecl_policy.impaired_time_to_recovery_years
        );
        assert_eq!(
            cecl.discount_expected_losses,
            cecl_policy.discount_expected_losses
        );
        assert_eq!(cecl.methodology, cecl_policy.methodology);
    }

    #[test]
    fn embedded_registry_preserves_ifrs9_defaults() {
        let staging = StagingConfig::default();
        staging.validate().unwrap();
        assert_eq!(staging.pd_delta_absolute, 0.01);
        assert_eq!(staging.pd_delta_relative, Some(2.0));
        assert_eq!(staging.rating_downgrade_notches, 3);
        assert_eq!(staging.rating_scale_labels, None);
        assert!(staging.qualitative_triggers_enabled);
        assert!(staging.stage3_qualitative_triggers_enabled);
        assert_eq!(staging.dpd_stage2_threshold, 30);
        assert_eq!(staging.dpd_stage3_threshold, 90);
        assert_eq!(staging.cure_periods_stage2_to_1, 3);
        assert_eq!(staging.cure_periods_stage3_to_2, 12);

        let config = EclConfig::default();
        assert_eq!(config.bucket_width_years, 0.25);
        assert_eq!(config.lgd_type, LgdType::PointInTime);
    }

    #[test]
    fn embedded_registry_preserves_cecl_defaults() {
        let config = CeclConfig::default();
        assert_eq!(config.bucket_width_years, 0.25);
        assert_eq!(config.forecast_horizon_years, 2.0);
        assert_eq!(config.reversion_method, ReversionMethod::Immediate);
        assert_eq!(config.historical_annual_pd, 0.02);
        assert_eq!(config.methodology, CeclMethodology::PdLgdEad);
        assert_eq!(config.impaired_dpd_threshold, 90);
        assert!(config.impaired_qualitative_triggers_enabled);
        assert_eq!(config.impaired_time_to_recovery_years, 1.0);
        assert!(config.discount_expected_losses);
        assert!(config.warm_annual_loss_rate.is_none());
    }

    #[test]
    fn persisted_ecl_enum_values_are_snake_case() {
        assert_eq!(
            serde_json::to_string(&LgdType::PointInTime).expect("serialize LGD type"),
            "\"point_in_time\""
        );
        assert_eq!(
            serde_json::to_string(&ReversionMethod::Immediate).expect("serialize reversion method"),
            "\"immediate\""
        );
        assert_eq!(
            serde_json::to_string(&CeclMethodology::PdLgdEad).expect("serialize CECL methodology"),
            "\"pd_lgd_ead\""
        );
    }

    #[test]
    fn retired_ecl_enum_values_are_rejected() {
        // schema-rejection-test: old persisted enum spellings must stay invalid.
        assert!(serde_json::from_str::<LgdType>("\"PointInTime\"").is_err());
        assert!(serde_json::from_str::<ReversionMethod>("\"Immediate\"").is_err());
        assert!(serde_json::from_str::<CeclMethodology>("\"PdLgdEad\"").is_err());
    }
}
