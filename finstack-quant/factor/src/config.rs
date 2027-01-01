//! Factor-model run configuration, risk measures, and bump sizing.
//!
//! [`FactorModelConfig`] is the top-level configuration consumed by pricing
//! engines in `finstack-quant-portfolio::sensitivity`. It bundles factor
//! definitions, a matching config, a horizon-specific covariance matrix, and
//! sensitivity extraction settings ([`RiskMeasure`],
//! [`BumpSizeConfig`]).

use super::covariance::FactorCovarianceMatrix;
use super::matching::MatchingConfig;
use crate::FactorDefinition;
use crate::{FactorId, FactorType};
use finstack_quant_core::Error;
use finstack_quant_core::validation::validate_f64_positive;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
#[non_exhaustive]
pub enum RiskMeasure {
    /// Aggregate exposures using factor covariance and portfolio variance.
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
    /// Contributions retain their signs. A hedge may contribute positive
    /// P&L against the negative total.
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

/// Explicit finite-difference magnitudes. A supplied ID overrides the asset
/// class. Custom factors always require an ID-specific magnitude.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BumpSizeConfig {
    /// Additive basis points for rates and CPI growth.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub rates_bp: Option<f64>,
    /// Basis points of hazard intensity for direct curves or CDS par spread
    /// for quote replay and assignment-driven credit. The mapping selects the route.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub credit_bp: Option<f64>,
    /// Relative percent for equity and commodity prices (5 moves 80 to 84).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub equity_pct: Option<f64>,
    /// Relative percent for FX spot (1 multiplies spot by 1.01).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub fx_pct: Option<f64>,
    /// Additive volatility points (1 adds 0.01 to decimal sigma).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub vol_points: Option<f64>,
    /// Positive finite magnitudes in the named factors' declared units.
    #[serde(default)]
    #[schemars(extend(
        "propertyNames" = {"pattern": r"\S"},
        "additionalProperties" = {"type": "number", "format": "double", "exclusiveMinimum": 0.0}
    ))]
    pub overrides: BTreeMap<FactorId, f64>,
}

impl BumpSizeConfig {
    /// Return a checked step in the factor's declared unit.
    ///
    /// # Arguments
    ///
    /// * `factor_id` - Exact key for an optional override.
    /// * `factor_type` - Asset class and coordinate used when no override exists.
    ///
    /// # Errors
    ///
    /// Rejects absent, nonfinite or nonpositive steps.
    pub fn bump_size_for_factor(
        &self,
        factor_id: &FactorId,
        factor_type: &FactorType,
    ) -> finstack_quant_core::Result<f64> {
        let size = self
            .overrides
            .get(factor_id)
            .copied()
            .or(match factor_type {
                FactorType::Rates | FactorType::Inflation => self.rates_bp,
                FactorType::Credit => self.credit_bp,
                FactorType::Equity | FactorType::Commodity => self.equity_pct,
                FactorType::Fx => self.fx_pct,
                FactorType::Volatility => self.vol_points,
                FactorType::Custom { .. } => None,
            })
            .ok_or_else(|| {
                Error::Validation(format!("missing explicit bump for factor '{factor_id}'"))
            })?;
        if !size.is_finite() || size <= 0.0 {
            return Err(Error::Validation(format!(
                "bump magnitude for factor '{factor_id}' must be finite and positive"
            )));
        }
        Ok(size)
    }

    /// Admit a complete finite-difference request before dispatch.
    ///
    /// # Arguments
    ///
    /// * `factors` - Ordered active definitions with unique IDs and explicit mappings.
    ///
    /// # Errors
    ///
    /// Rejects invalid definitions, missing steps, undeclared overrides and
    /// nonpositive or nonfinite settings, including unused asset-class settings.
    pub fn validate(&self, factors: &[FactorDefinition]) -> finstack_quant_core::Result<()> {
        let mut ids = BTreeSet::new();
        for factor in factors {
            factor.validate_mapping()?;
            if !ids.insert(&factor.id) {
                return Err(Error::Validation(format!(
                    "duplicate factor ID '{}'",
                    factor.id
                )));
            }
            self.bump_size_for_factor(&factor.id, &factor.factor_type)?;
        }
        for id in self.overrides.keys() {
            if !ids.contains(id) {
                return Err(Error::Validation(format!("unknown bump factor ID '{id}'")));
            }
        }
        for step in [
            self.rates_bp,
            self.credit_bp,
            self.equity_pct,
            self.fx_pct,
            self.vol_points,
        ]
        .into_iter()
        .flatten()
        {
            validate_f64_positive(step, "factor bump magnitude")?;
        }
        Ok(())
    }
}

/// Serializable configuration bundle for constructing a factor-model workflow.
///
/// The `factors` vector defines the canonical factor ordering. The covariance
/// matrix must use the same factor IDs and ordering, and the matching
/// configuration is expected to emit exposures against that same universe.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorModelConfig {
    /// Factor definitions spanning the model universe.
    pub factors: Vec<FactorDefinition>,
    /// Covariance matrix aligned to `factors`.
    pub covariance: FactorCovarianceMatrix,
    /// Declarative dependency-to-factor matching configuration.
    pub matching: MatchingConfig,
    /// Risk measure used when aggregating factor sensitivities.
    pub risk_measure: RiskMeasure,
    /// Finite nonnegative year fraction already represented by the covariance.
    #[schemars(range(min = 0.0))]
    pub horizon_years: f64,
    /// Finite-difference settings. Omit only for workflows without bumping,
    /// such as storing the annual covariance of a calibration.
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
    /// * `bump_config` - Complete step settings, or `None` for a model without finite differences.
    /// * `unmatched_policy` - Handling of a dependency no factor matches; `None`
    ///   is [`UnmatchedPolicy::Strict`].
    /// * `horizon_years` - Finite nonnegative years covered by the covariance and residuals.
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
        horizon_years: f64,
    ) -> finstack_quant_core::Result<Self> {
        let config = Self {
            factors,
            covariance,
            matching,
            risk_measure,
            bump_config,
            unmatched_policy,
            horizon_years,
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
        self.covariance.validate_basis(
            self.horizon_years,
            self.factors.iter().map(FactorDefinition::coordinate),
        )?;
        if let Some(bumps) = &self.bump_config {
            bumps.validate(&self.factors)?;
        } else {
            for factor in &self.factors {
                factor.validate_mapping()?;
            }
        }
        let descriptive = self.matching.validate(self.covariance.factor_ids())?;
        let credits = self.matching.credit_configs();
        for factor in &self.factors {
            let id = factor.id.as_str();
            if factor.is_assignment_driven() && descriptive.contains(&factor.id) {
                return Err(Error::Validation(format!(
                    "table or tree cannot supply assignment_credit loading for '{id}'"
                )));
            }
            let hierarchy_id =
                id == crate::CREDIT_GENERIC_FACTOR_ID || id.starts_with("credit::level");
            if !credits.is_empty() && hierarchy_id != factor.is_assignment_driven() {
                return Err(Error::Validation(format!(
                    "factor '{id}' must use assignment_credit exactly for the declared credit hierarchy"
                )));
            }
        }
        for credit in credits {
            if credit.horizon_years.partial_cmp(&self.horizon_years)
                != Some(std::cmp::Ordering::Equal)
            {
                return Err(Error::Validation(
                    "credit and covariance must share one horizon_years (1.0 for annual calibration)".into(),
                ));
            }
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for FactorModelConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            factors: Vec<FactorDefinition>,
            covariance: FactorCovarianceMatrix,
            matching: MatchingConfig,
            risk_measure: RiskMeasure,
            horizon_years: f64,
            bump_config: Option<BumpSizeConfig>,
            unmatched_policy: Option<UnmatchedPolicy>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::new(
            wire.factors,
            wire.covariance,
            wire.matching,
            wire.risk_measure,
            wire.bump_config,
            wire.unmatched_policy,
            wire.horizon_years,
        )
        .map_err(serde::de::Error::custom)
    }
}
