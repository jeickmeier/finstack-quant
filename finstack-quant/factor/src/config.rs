//! Factor-model run configuration, risk measures, and bump sizing.
//!
//! [`FactorModelConfig`] is the top-level configuration consumed by pricing
//! engines in `finstack-quant-portfolio::sensitivity`. It bundles factor
//! definitions, a matching config, an optional covariance matrix, and
//! sensitivity extraction settings ([`RiskMeasure`],
//! [`BumpSizeConfig`]).

use super::covariance::FactorCovarianceMatrix;
use super::matching::MatchingConfig;
use crate::FactorDefinition;
use crate::{FactorId, FactorType};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Policy for handling dependencies that do not match any factor.
///
/// Serializes in `snake_case`, matching the crate-wide wire convention and
/// this type's own `Display` representation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UnmatchedPolicy {
    /// Fail immediately when any dependency is unmatched.
    ///
    /// Use this in production risk runs where dropping unmapped risk would be a
    /// control failure.
    #[default]
    Strict,
    /// Continue but surface a warning to the caller.
    ///
    /// Suitable for exploratory workflows where visibility matters but a hard
    /// failure would be too disruptive.
    Warn,
}

impl fmt::Display for UnmatchedPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Strict => write!(f, "strict"),
            Self::Warn => write!(f, "warn"),
        }
    }
}

/// Risk measure used when aggregating factor exposures.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[derive(Default)]
#[non_exhaustive]
pub enum RiskMeasure {
    /// Aggregate exposures using factor covariance and portfolio variance.
    #[default]
    Variance,
    /// Aggregate exposures using portfolio volatility.
    Volatility,
    /// Aggregate exposures using Value at Risk at a fixed one-sided loss confidence level.
    ///
    /// This assumes the downstream aggregation engine is interpreting the factor
    /// model as a parametric, one-period loss distribution rather than a full
    /// historical or Monte Carlo simulation.
    ///
    /// # Sign convention
    ///
    /// VaR is reported as a **negative** number on the P&L axis: for a long-risk
    /// portfolio, `total_risk` at 99% is approximately `-sigma * z_{0.99}`.
    /// Factor contributions carry the same sign as the total. Downstream
    /// aggregators and visualizations rely on this convention.
    #[serde(rename = "var")]
    VaR {
        /// Confidence level in the open interval `(0.5, 1)`.
        #[schemars(extend("exclusiveMinimum" = 0.5, "exclusiveMaximum" = 1.0))]
        confidence: f64,
    },
    /// Aggregate exposures using expected shortfall at a fixed one-sided loss confidence level.
    ///
    /// As with [`Self::VaR`], this is intended for parametric factor-model
    /// aggregation rather than full-path simulation, and ES is reported as a
    /// **negative** number using the P&L sign convention.
    ExpectedShortfall {
        /// Confidence level in the open interval `(0.5, 1)`.
        #[schemars(extend("exclusiveMinimum" = 0.5, "exclusiveMaximum" = 1.0))]
        confidence: f64,
    },
}

impl RiskMeasure {
    /// Create a parametric Value at Risk measure at the supplied confidence.
    ///
    /// # Arguments
    /// * `confidence` - One-sided loss confidence in the open interval (0.5, 1).
    ///
    /// # Errors
    /// Returns a validation error for non-finite or out-of-range confidence.
    pub fn var(confidence: f64) -> finstack_quant_core::Result<Self> {
        let measure = Self::VaR { confidence };
        measure.validate()?;
        Ok(measure)
    }

    /// Create a parametric expected shortfall measure at the supplied confidence.
    ///
    /// # Arguments
    /// * `confidence` - One-sided loss confidence in the open interval (0.5, 1).
    ///
    /// # Errors
    /// Returns a validation error for non-finite or out-of-range confidence.
    pub fn expected_shortfall(confidence: f64) -> finstack_quant_core::Result<Self> {
        let measure = Self::ExpectedShortfall { confidence };
        measure.validate()?;
        Ok(measure)
    }

    /// Validate any embedded confidence levels before downstream risk calculations use them.
    ///
    /// Variance and volatility carry no additional parameters. Parametric VaR
    /// and expected shortfall require a finite one-sided loss confidence in
    /// `(0.5, 1)`; their negative P&L sign convention is described on the enum
    /// variants.
    ///
    /// # Errors
    ///
    /// Returns an error when a VaR or expected-shortfall confidence is NaN,
    /// infinite, less than or equal to `0.5`, or greater than or equal to `1`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        match self {
            Self::Variance | Self::Volatility => Ok(()),
            Self::VaR { confidence } | Self::ExpectedShortfall { confidence } => {
                finstack_quant_core::validation::validate_tail_confidence(*confidence, "confidence")
            }
        }
    }
}

impl<'de> Deserialize<'de> for RiskMeasure {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case", deny_unknown_fields)]
        enum RiskMeasureSerde {
            Variance,
            Volatility,
            #[serde(rename = "var")]
            VaR {
                confidence: f64,
            },
            ExpectedShortfall {
                confidence: f64,
            },
        }

        let measure = match RiskMeasureSerde::deserialize(deserializer)? {
            RiskMeasureSerde::Variance => Self::Variance,
            RiskMeasureSerde::Volatility => Self::Volatility,
            RiskMeasureSerde::VaR { confidence } => Self::VaR { confidence },
            RiskMeasureSerde::ExpectedShortfall { confidence } => {
                Self::ExpectedShortfall { confidence }
            }
        };

        measure.validate().map_err(serde::de::Error::custom)?;
        Ok(measure)
    }
}

/// Per-factor-type bump magnitudes for finite-difference sensitivity engines.
///
/// Unknown fields are rejected on deserialization: every field here has a
/// serde default, so a typo'd key (e.g. `"credit_bp"`) would otherwise be
/// silently dropped and the bump would silently revert to 1.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BumpSizeConfig {
    /// Default rates bump in basis points.
    #[serde(default = "default_one")]
    pub rates_bp: f64,
    /// Default credit bump in CDS par-spread basis points: the issuer's stored
    /// par spreads move by this amount and the hazard curve is re-solved, for
    /// curve-mapped and hierarchy credit factors alike (never a
    /// hazard-intensity bp, which is about `(1 − R)` of a spread bp).
    #[serde(default = "default_one")]
    pub credit_bp: f64,
    /// Relative percent bump for equities and commodity price curves (`5.0` moves `80` to `84`).
    #[serde(default = "default_one")]
    pub equity_pct: f64,
    /// Relative percent bump for FX spot (`1.0` multiplies spot by `1.01`).
    #[serde(default = "default_one")]
    pub fx_pct: f64,
    /// Default volatility bump in vol points (`1.0` = one vol point =
    /// `0.01` absolute vol).
    #[serde(default = "default_one")]
    pub vol_points: f64,
    /// Per-factor overrides that take precedence over factor-type defaults.
    #[serde(default)]
    pub overrides: BTreeMap<FactorId, f64>,
}

fn default_one() -> f64 {
    1.0
}

impl Default for BumpSizeConfig {
    fn default() -> Self {
        Self {
            rates_bp: 1.0,
            credit_bp: 1.0,
            equity_pct: 1.0,
            fx_pct: 1.0,
            vol_points: 1.0,
            overrides: BTreeMap::new(),
        }
    }
}

impl BumpSizeConfig {
    /// Return the configured bump size for `factor_id`, checking overrides first.
    ///
    /// The returned `f64` is in the *canonical* units for the factor type:
    /// basis points for rates/credit/inflation, relative percent for equity/commodity/FX,
    /// absolute vol points for volatility. Callers that cannot statically
    /// know the unit pair this with [`FactorType::bump_units`], which
    /// carries the unit as a `BumpUnits` tag. Per-factor `overrides`
    /// inherit the factor type's canonical unit.
    #[must_use]
    pub fn bump_size_for_factor(&self, factor_id: &FactorId, factor_type: &FactorType) -> f64 {
        if let Some(&size) = self.overrides.get(factor_id) {
            return size;
        }

        match factor_type {
            FactorType::Rates | FactorType::Inflation | FactorType::Custom(_) => self.rates_bp,
            FactorType::Credit => self.credit_bp,
            FactorType::Equity | FactorType::Commodity => self.equity_pct,
            FactorType::Fx => self.fx_pct,
            FactorType::Volatility => self.vol_points,
        }
    }
}

/// Serializable configuration bundle for constructing a factor-model workflow.
///
/// The `factors` vector defines the canonical factor ordering. The covariance
/// matrix must use the same factor IDs and ordering, and the matching
/// configuration is expected to emit exposures against that same universe.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorModelConfig {
    /// Factor definitions spanning the model universe.
    pub factors: Vec<FactorDefinition>,
    /// Covariance matrix aligned to `factors`.
    pub covariance: FactorCovarianceMatrix,
    /// Declarative dependency-to-factor matching configuration.
    pub matching: MatchingConfig,
    /// Risk measure used when aggregating factor sensitivities.
    #[serde(default)]
    pub risk_measure: RiskMeasure,
    /// Optional finite-difference bump overrides for sensitivity engines;
    /// `None` uses [`BumpSizeConfig::default`] (1 bp rates/credit, 1 %
    /// equity/commodity/FX, one vol point).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bump_config: Option<BumpSizeConfig>,
    /// Policy used when a dependency does not map to a configured factor.
    /// `None` selects `Strict`, which fails the run. Select `Warn` explicitly
    /// to continue with unmatched dependencies reported to the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmatched_policy: Option<UnmatchedPolicy>,
}

impl FactorModelConfig {
    /// Validate factor ordering, matching rules, and the selected risk measure.
    ///
    /// # Errors
    ///
    /// Returns a validation error when covariance axes do not exactly match the
    /// ordered factor definitions, a factor's mapping names no market object
    /// ([`FactorDefinition::validate_mapping`]), matching rules emit undeclared factor IDs,
    /// issuer rows are duplicated, credit horizons or issuer variances are
    /// invalid, or a confidence-bearing risk measure is outside its accepted range.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.factors.len() != self.covariance.factor_ids().len()
            || !self
                .factors
                .iter()
                .map(|factor| &factor.id)
                .eq(self.covariance.factor_ids().iter())
        {
            let factor_ids: Vec<&FactorId> = self.factors.iter().map(|factor| &factor.id).collect();
            let covariance_ids: Vec<&FactorId> = self.covariance.factor_ids().iter().collect();
            return Err(finstack_quant_core::Error::Validation(format!(
                "FactorModelConfig: covariance factor ids must exactly match factors in order; \
                 factors={factor_ids:?}, covariance={covariance_ids:?}"
            )));
        }
        self.risk_measure.validate()?;
        for factor in &self.factors {
            factor.validate_mapping()?;
        }
        self.validate_matching_factor_ids()
    }

    /// Validates that every factor identifier the matcher can emit is also
    /// present in `factors` and no issuer beta row is duplicated.
    fn validate_matching_factor_ids(&self) -> finstack_quant_core::Result<()> {
        use std::collections::BTreeSet;
        let known: BTreeSet<&FactorId> = self.factors.iter().map(|f| &f.id).collect();
        for fid in self.matching.enumerate_factor_ids() {
            if !known.contains(&fid) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FactorModelConfig: matcher references factor_id {fid:?} not present in factors"
                )));
            }
        }
        validate_credit_rows(self)
    }
}

/// All credit rows share the covariance horizon, even across cascade members.
fn validate_credit_rows(model: &FactorModelConfig) -> finstack_quant_core::Result<()> {
    use finstack_quant_core::validation::validate_f64_non_negative;
    use std::cmp::Ordering;
    use std::collections::BTreeSet;
    let mut seen = BTreeSet::new();
    let mut horizon = None;
    for config in model.matching.credit_configs() {
        validate_f64_non_negative(config.horizon_years, "credit horizon_years")?;
        if horizon
            .replace(config.horizon_years)
            .is_some_and(|h| h.partial_cmp(&config.horizon_years) != Some(Ordering::Equal))
        {
            return Err(finstack_quant_core::Error::Validation(
                "credit matching configurations must share one horizon_years".into(),
            ));
        }
        for row in &config.issuer_betas {
            validate_f64_non_negative(row.adder_vol_annualized, "annual issuer volatility")?;
            if !(row.adder_vol_annualized.powi(2) * config.horizon_years).is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "nonfinite residual variance for issuer {}",
                    row.issuer_id
                )));
            }
            if !seen.insert(row.issuer_id.as_str()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FactorModelConfig: duplicate issuer_id {:?} in credit \
                     hierarchical matching config (within one config or \
                     across cascade members)",
                    row.issuer_id.as_str()
                )));
            }
        }
    }
    if horizon == Some(0.0) && model.covariance.as_slice().iter().any(|&v| v != 0.0) {
        return Err(finstack_quant_core::Error::Validation(
            "credit horizon_years of zero requires zero covariance".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::matching::MatchingConfig;
    use crate::{
        FactorCovarianceMatrix, FactorDefinition, FactorType, MarketMapping, UnmatchedPolicy,
    };
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::types::CurveId;

    /// S15 (S-3). A mapping that names no market object bumps nothing, so its
    /// exposure column is silently zero; only a credit hierarchy factor (a
    /// `Credit` factor with no curves) legitimately has an empty mapping.
    #[test]
    fn mappings_that_name_no_market_object_are_rejected() {
        let config = |factor_type: FactorType, market_mapping: MarketMapping| FactorModelConfig {
            factors: vec![FactorDefinition {
                id: FactorId::new("F"),
                factor_type,
                market_mapping,
                description: None,
            }],
            covariance: FactorCovarianceMatrix::new(vec![FactorId::new("F")], vec![0.04])
                .expect("covariance"),
            matching: MatchingConfig::MappingTable(vec![]),
            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };
        let empty = [
            (
                FactorType::Rates,
                MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
            ),
            (
                FactorType::Rates,
                MarketMapping::CurveBucketed {
                    curve_id: CurveId::new("USD-OIS"),
                    tenor_weights: vec![],
                },
            ),
            (
                FactorType::Equity,
                MarketMapping::EquitySpot { tickers: vec![] },
            ),
            (
                FactorType::Volatility,
                MarketMapping::VolShift {
                    vol_surface_ids: vec![],
                    units: BumpUnits::Fraction,
                },
            ),
        ];
        for (factor_type, mapping) in empty {
            let err = config(factor_type, mapping.clone())
                .validate()
                .expect_err("empty mapping");
            assert!(err.to_string().contains("'F'"), "{mapping:?}: {err}");
        }
        // A credit hierarchy factor takes its curves from the assignment.
        assert!(
            config(
                FactorType::Credit,
                MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
            )
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn test_unmatched_policy_default() {
        assert_eq!(UnmatchedPolicy::default(), UnmatchedPolicy::Strict);
    }

    #[test]
    fn unsupported_residual_policy_is_rejected() {
        assert!(serde_json::from_str::<UnmatchedPolicy>("\"residual\"").is_err());
    }

    #[test]
    fn test_unmatched_policy_serde() {
        let policy = UnmatchedPolicy::Strict;
        let json_result = serde_json::to_string(&policy);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<UnmatchedPolicy, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };
        assert_eq!(policy, back);
    }

    #[test]
    fn unmatched_policy_serializes_snake_case_and_rejects_pascal_case() {
        let json = serde_json::to_string(&UnmatchedPolicy::Strict).unwrap_or_default();
        assert_eq!(json, "\"strict\"");
        assert!(serde_json::from_str::<UnmatchedPolicy>("\"Residual\"").is_err());
    }

    #[test]
    fn test_risk_measure_serde_roundtrip_for_all_variants() {
        let cases = [
            (RiskMeasure::Variance, "\"variance\""),
            (RiskMeasure::Volatility, "\"volatility\""),
            (
                RiskMeasure::VaR { confidence: 0.99 },
                r#"{"var":{"confidence":0.99}}"#,
            ),
            (
                RiskMeasure::ExpectedShortfall { confidence: 0.975 },
                r#"{"expected_shortfall":{"confidence":0.975}}"#,
            ),
        ];

        for (measure, expected_json) in cases {
            let json_result = serde_json::to_string(&measure);
            assert!(json_result.is_ok());
            let Ok(json) = json_result else {
                return;
            };

            assert_eq!(json, expected_json);

            let back_result: Result<RiskMeasure, _> = serde_json::from_str(&json);
            assert!(back_result.is_ok());
            let Ok(back) = back_result else {
                return;
            };

            assert_eq!(measure, back);
        }
    }

    #[test]
    fn test_risk_measure_default_is_variance() {
        assert_eq!(RiskMeasure::default(), RiskMeasure::Variance);
    }

    #[test]
    fn test_risk_measure_validate_rejects_invalid_confidence() {
        let invalid_measures = [
            RiskMeasure::VaR { confidence: 0.1 },
            RiskMeasure::VaR { confidence: 0.5 },
            RiskMeasure::VaR { confidence: 0.0 },
            RiskMeasure::VaR { confidence: 1.0 },
            RiskMeasure::ExpectedShortfall { confidence: 0.25 },
            RiskMeasure::ExpectedShortfall { confidence: 0.5 },
            RiskMeasure::ExpectedShortfall { confidence: -0.1 },
            RiskMeasure::ExpectedShortfall { confidence: 1.1 },
        ];

        for measure in invalid_measures {
            assert!(measure.validate().is_err());
        }
    }

    #[test]
    fn test_risk_measure_serde_rejects_invalid_confidence() {
        let invalid_payloads = [
            r#"{"var":{"confidence":0.1}}"#,
            r#"{"var":{"confidence":0.5}}"#,
            r#"{"var":{"confidence":0.0}}"#,
            r#"{"var":{"confidence":1.0}}"#,
            r#"{"expected_shortfall":{"confidence":0.25}}"#,
            r#"{"expected_shortfall":{"confidence":0.5}}"#,
            r#"{"expected_shortfall":{"confidence":-0.1}}"#,
            r#"{"expected_shortfall":{"confidence":1.1}}"#,
        ];

        for payload in invalid_payloads {
            let result: Result<RiskMeasure, _> = serde_json::from_str(payload);
            assert!(result.is_err());
        }
    }
    #[test]
    fn test_bump_size_config_defaults() {
        let config = BumpSizeConfig::default();
        assert!((config.rates_bp - 1.0).abs() < 1e-12);
        assert!((config.credit_bp - 1.0).abs() < 1e-12);
        assert!((config.equity_pct - 1.0).abs() < 1e-12);
        assert!((config.fx_pct - 1.0).abs() < 1e-12);
        assert!((config.vol_points - 1.0).abs() < 1e-12);
        assert!(config.overrides.is_empty());
    }

    #[test]
    fn test_bump_size_for_factor_override() {
        let mut config = BumpSizeConfig::default();
        config.overrides.insert(FactorId::new("USD-Rates"), 0.5);

        let overridden =
            config.bump_size_for_factor(&FactorId::new("USD-Rates"), &FactorType::Rates);
        assert!((overridden - 0.5).abs() < 1e-12);

        let fallback = config.bump_size_for_factor(&FactorId::new("EUR-Rates"), &FactorType::Rates);
        assert!((fallback - 1.0).abs() < 1e-12);
    }

    #[test]
    fn test_bump_size_config_serde() {
        let config = BumpSizeConfig::default();
        let json_result = serde_json::to_string(&config);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<BumpSizeConfig, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };

        assert!((config.rates_bp - back.rates_bp).abs() < 1e-12);
        assert!((config.credit_bp - back.credit_bp).abs() < 1e-12);
        assert!((config.equity_pct - back.equity_pct).abs() < 1e-12);
        assert!((config.fx_pct - back.fx_pct).abs() < 1e-12);
        assert!((config.vol_points - back.vol_points).abs() < 1e-12);
        assert_eq!(config.overrides, back.overrides);
    }

    #[test]
    fn test_factor_model_config_serde_roundtrip() {
        let config = FactorModelConfig {
            factors: vec![FactorDefinition {
                id: FactorId::new("Rates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            }],
            covariance: {
                let covariance_result =
                    FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
                assert!(covariance_result.is_ok());
                let Ok(covariance) = covariance_result else {
                    return;
                };
                covariance
            },
            matching: MatchingConfig::MappingTable(vec![]),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: Some(UnmatchedPolicy::Warn),
        };

        let json_result = serde_json::to_string_pretty(&config);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };
        let back_result: Result<FactorModelConfig, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };

        assert_eq!(back.factors.len(), 1);

        assert_eq!(back.risk_measure, RiskMeasure::Variance);
        assert_eq!(back.unmatched_policy, Some(UnmatchedPolicy::Warn));
    }

    #[test]
    fn test_factor_model_config_deserialize_uses_defaults_for_omitted_optionals() {
        let original = FactorModelConfig {
            factors: vec![FactorDefinition {
                id: FactorId::new("Rates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            }],
            covariance: {
                let covariance_result =
                    FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
                assert!(covariance_result.is_ok());
                let Ok(covariance) = covariance_result else {
                    return;
                };
                covariance
            },
            matching: MatchingConfig::MappingTable(vec![]),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };

        let value_result = serde_json::to_value(original);
        assert!(value_result.is_ok());
        let Ok(mut value) = value_result else {
            return;
        };
        assert!(value.is_object());
        let Some(object) = value.as_object_mut() else {
            return;
        };
        object.remove("risk_measure");
        object.remove("bump_config");
        object.remove("unmatched_policy");

        let config_result: Result<FactorModelConfig, _> = serde_json::from_value(value);
        assert!(config_result.is_ok());
        let Ok(config) = config_result else {
            return;
        };

        assert_eq!(config.risk_measure, RiskMeasure::Variance);
        assert_eq!(config.bump_config, None);
        assert_eq!(config.unmatched_policy, None);
    }

    // A vol bump of 1.0 vol point is an additive percent bump: it resolves to
    // 0.01 absolute vol, not 1.0 (a 100x oversized bump).
    #[test]
    fn vol_point_resolves_to_one_percent_additive() {
        use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType};

        let size = BumpSizeConfig::default()
            .bump_size_for_factor(&FactorId::new("VOL-1"), &FactorType::Volatility);
        let units = FactorType::Volatility.bump_units();
        assert!((size - 1.0).abs() < 1e-12);
        assert_eq!(units, BumpUnits::Percent);
        let spec = BumpSpec {
            mode: BumpMode::Additive,
            units,
            value: size,
            bump_type: BumpType::Parallel,
        };
        assert_eq!(
            spec.resolve_standard_values(),
            Some((0.01, false)),
            "one vol point must be 0.01 absolute vol"
        );
    }

    #[test]
    fn factor_model_config_rejects_retired_bump_size_key() {
        let mut value = serde_json::json!({
            "factors": [],
            "covariance": {"data": [], "factor_ids": [], "n": 0},
            "matching": {"mapping_table": []},

        });
        assert!(serde_json::from_value::<FactorModelConfig>(value.clone()).is_ok());
        value["bump_size"] = serde_json::json!({}); // schema-rejection-test
        let err = serde_json::from_value::<FactorModelConfig>(value)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(err.contains("unknown field"), "unexpected error: {err}");
    }

    #[test]
    fn bump_size_config_rejects_unknown_fields() {
        let json = r#"{"credit_bps": 5.0}"#; // schema-rejection-test
        let result: Result<BumpSizeConfig, _> = serde_json::from_str(json);
        assert!(result.is_err());
    }

    #[test]
    fn credit_hierarchical_config_rejects_unknown_factor_id() {
        use crate::credit::hierarchy::{
            AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
            IssuerBetas, IssuerTags,
        };
        use crate::matching::{CreditHierarchicalConfig, DependencyFilter};
        use finstack_quant_core::types::IssuerId;
        use std::collections::BTreeMap;

        let mut tags = BTreeMap::new();
        tags.insert("rating".to_owned(), "IG".to_owned());
        let row = IssuerBetaRow {
            issuer_id: IssuerId::new("ISSUER-A"),
            tags: IssuerTags(tags),
            mode: IssuerBetaMode::IssuerBeta,
            betas: IssuerBetas {
                pc: 0.9,
                levels: vec![0.85],
            },
            adder_at_anchor: 0.0,
            adder_vol_annualized: 0.01,
            adder_vol_source: AdderVolSource::Default,
            fit_quality: None,
            level_fit_quality: vec![],
            spread_duration: 1.0,
        };
        let credit_config = CreditHierarchicalConfig {
            horizon_years: 1.0,
            dependency_filter: DependencyFilter::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![row],
            require_issuer_id: false,
        };

        // Build a FactorModelConfig where `factors` only knows about
        // `credit::generic` but NOT the `credit::level0::Rating::IG` bucket
        // factor that the matcher will try to emit.
        let factor_id = FactorId::new("credit::generic");
        let factors = vec![FactorDefinition {
            id: factor_id.clone(),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("CDX.IG")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];
        let covariance = FactorCovarianceMatrix::new(vec![factor_id], vec![0.04]).unwrap();

        let config = FactorModelConfig {
            factors,
            covariance,
            matching: MatchingConfig::CreditHierarchical(credit_config),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };

        let result = config.validate_matching_factor_ids();
        assert!(
            result.is_err(),
            "validation must reject matcher referencing unknown factor IDs"
        );
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("credit::level0::Rating::IG"),
            "error must name the missing factor: {msg}"
        );
    }

    #[test]
    fn validate_matching_factor_ids_accepts_aligned_config() {
        // Single MappingTable rule referencing a factor that does exist.
        let factor_id = FactorId::new("Rates");
        let factors = vec![FactorDefinition {
            id: factor_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];
        let covariance = FactorCovarianceMatrix::new(vec![factor_id.clone()], vec![0.04]).unwrap();
        let config = FactorModelConfig {
            factors,
            covariance,
            matching: MatchingConfig::MappingTable(vec![crate::matching::MappingRule {
                dependency_filter: crate::matching::DependencyFilter::default(),
                attribute_filter: crate::matching::AttributeFilter::default(),
                factor_id,
            }]),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };
        assert!(config.validate().is_ok());
    }

    #[test]
    fn validate_rejects_covariance_axis_order_mismatch() {
        let factor_id = FactorId::new("Rates");
        let config = FactorModelConfig {
            factors: vec![FactorDefinition {
                id: factor_id,
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            }],
            covariance: FactorCovarianceMatrix::new(vec![FactorId::new("Other")], vec![0.04])
                .unwrap(),
            matching: MatchingConfig::MappingTable(Vec::new()),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };

        assert!(config.validate().is_err());
    }

    #[test]
    fn validate_matching_factor_ids_rejects_duplicate_issuer_rows() {
        use crate::credit::hierarchy::{
            AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
            IssuerBetas, IssuerTags,
        };
        use crate::matching::CreditHierarchicalConfig;
        use finstack_quant_core::types::IssuerId;
        use std::collections::BTreeMap;

        let row = |adder_vol: f64| IssuerBetaRow {
            issuer_id: IssuerId::new("ACME"),
            tags: IssuerTags(BTreeMap::from([("rating".to_string(), "IG".to_string())])),
            mode: IssuerBetaMode::BucketOnly,
            betas: IssuerBetas {
                pc: 1.0,
                levels: vec![1.0],
            },
            adder_at_anchor: 0.0,
            adder_vol_annualized: adder_vol,
            adder_vol_source: AdderVolSource::Default,
            fit_quality: None,
            level_fit_quality: vec![],
            spread_duration: 1.0,
        };
        let generic = FactorId::new("credit::generic");
        let bucket = FactorId::new("credit::level0::Rating::IG");
        let factors: Vec<FactorDefinition> = [&generic, &bucket]
            .into_iter()
            .map(|id| FactorDefinition {
                id: id.clone(),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
                description: None,
            })
            .collect();
        let covariance =
            FactorCovarianceMatrix::new(vec![generic, bucket], vec![1.0, 0.0, 0.0, 1.0]).unwrap();
        // Two rows for the same issuer: lookup and idiosyncratic-variance
        // consumers could silently pick different rows.
        let config = FactorModelConfig {
            factors,
            covariance,
            matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
                horizon_years: 1.0,
                dependency_filter: Default::default(),
                hierarchy: CreditHierarchySpec {
                    levels: vec![HierarchyDimension::Rating],
                },
                issuer_betas: vec![row(20.0), row(200.0)],
                require_issuer_id: false,
            }),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };
        let err = config
            .validate_matching_factor_ids()
            .expect_err("duplicate issuer rows in the matching config must be rejected");
        assert!(
            err.to_string().contains("ACME"),
            "error must name the duplicated issuer: {err}"
        );
    }
    #[test]
    fn validate_matching_factor_ids_rejects_duplicates_across_cascade_members() {
        use crate::credit::hierarchy::{
            AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
            IssuerBetas, IssuerTags,
        };
        use crate::matching::CreditHierarchicalConfig;
        use finstack_quant_core::types::IssuerId;
        use std::collections::BTreeMap;

        let row = || IssuerBetaRow {
            issuer_id: IssuerId::new("ACME"),
            tags: IssuerTags(BTreeMap::from([("rating".to_string(), "IG".to_string())])),
            mode: IssuerBetaMode::BucketOnly,
            betas: IssuerBetas {
                pc: 1.0,
                levels: vec![1.0],
            },
            adder_at_anchor: 0.0,
            adder_vol_annualized: 10.0,
            adder_vol_source: AdderVolSource::Default,
            fit_quality: None,
            level_fit_quality: vec![],
            spread_duration: 1.0,
        };
        let member = |r: IssuerBetaRow| {
            MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
                horizon_years: 1.0,
                dependency_filter: Default::default(),
                hierarchy: CreditHierarchySpec {
                    levels: vec![HierarchyDimension::Rating],
                },
                issuer_betas: vec![r],
                require_issuer_id: false,
            })
        };
        let generic = FactorId::new("credit::generic");
        let bucket = FactorId::new("credit::level0::Rating::IG");
        let factors: Vec<FactorDefinition> = [&generic, &bucket]
            .into_iter()
            .map(|id| FactorDefinition {
                id: id.clone(),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
                description: None,
            })
            .collect();
        // Same issuer appears in two different cascade members: the
        // idiosyncratic-variance collector would let the later member
        // silently overwrite the earlier one's adder variance.
        let config = FactorModelConfig {
            factors,
            covariance: FactorCovarianceMatrix::new(
                vec![generic, bucket],
                vec![1.0, 0.0, 0.0, 1.0],
            )
            .unwrap(),
            matching: MatchingConfig::Cascade(vec![member(row()), member(row())]),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: None,
        };
        let err = config
            .validate_matching_factor_ids()
            .expect_err("same issuer in two cascade members must be rejected");
        assert!(err.to_string().contains("ACME"), "must name issuer: {err}");
    }
}
