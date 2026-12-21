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
    /// Assemble a configuration from its parts and validate it.
    ///
    /// # Arguments
    ///
    /// * `factors` - Factor definitions in covariance order.
    /// * `covariance` - Factor covariance over the forecast horizon; its factor
    ///   ids must equal the factors' ids in the same order.
    /// * `matching` - Matcher assigning position dependencies to factors.
    /// * `risk_measure` - Reported risk measure (variance, volatility, VaR or ES).
    /// * `bump_config` - Per-asset-class bump sizes for sensitivities; `None`
    ///   bumps one unit of each factor.
    /// * `unmatched_policy` - Handling of a dependency no factor matches; `None`
    ///   is [`UnmatchedPolicy::Strict`].
    ///
    /// # Errors
    ///
    /// Returns the [`FactorModelConfig::validate`] error of the assembled
    /// configuration.
    pub fn new(
        factors: Vec<FactorDefinition>,
        covariance: FactorCovarianceMatrix,
        matching: MatchingConfig,
        risk_measure: RiskMeasure,
        bump_config: Option<BumpSizeConfig>,
        unmatched_policy: Option<UnmatchedPolicy>,
    ) -> finstack_quant_core::Result<Self> {
        let config = Self {
            factors,
            covariance,
            matching,
            risk_measure,
            bump_config,
            unmatched_policy,
        };
        config.validate()?;
        Ok(config)
    }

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
    let configs = model.matching.credit_configs();
    if !configs.is_empty() {
        for id in model
            .covariance
            .factor_ids()
            .iter()
            .filter(|id| id.as_str().starts_with("credit::level"))
        {
            if !configs
                .iter()
                .any(|credit| credit.hierarchy.parse_bucket_factor_id(id).is_some())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "credit bucket factor {id} disagrees with declared hierarchy"
                )));
            }
        }
    }
    for config in configs {
        validate_f64_non_negative(config.horizon_years, "credit horizon_years")?;
        if horizon
            .replace(config.horizon_years)
            .is_some_and(|h| h.partial_cmp(&config.horizon_years) != Some(Ordering::Equal))
        {
            return Err(finstack_quant_core::Error::Validation(
                "credit matching configurations must share one horizon_years".into(),
            ));
        }
        use crate::credit::hierarchy::{dimension_key, valid_segment};
        let mut dimensions = BTreeSet::new();
        for dimension in &config.hierarchy.levels {
            let key = dimension_key(dimension);
            if !valid_segment(key) || !dimensions.insert(key) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "invalid or duplicate credit hierarchy dimension {key:?}"
                )));
            }
        }
        for (id, proxy) in &config.proxies {
            if id.as_str().trim().is_empty()
                || !proxy.valid_for(&config.hierarchy)
                || !seen.insert(id.as_str())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "invalid or duplicate credit proxy {id}"
                )));
            }
        }
        for row in &config.issuer_betas {
            if row.issuer_id.as_str().trim().is_empty()
                || row.betas.levels.len() != config.hierarchy.levels.len()
                || !row.matching_loadings_valid()
                || config.hierarchy.bucket_paths(&row.tags).is_err()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "invalid credit tags or loading dimensions for issuer {}",
                    row.issuer_id
                )));
            }

            row.residual_variance(config.horizon_years)?;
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
