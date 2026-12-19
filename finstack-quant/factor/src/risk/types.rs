//! Portfolio-level factor assignment, decomposition, and what-if analysis.
//!
use crate::{FactorId, RiskMeasure};
use serde::{Deserialize, Serialize};

/// Portfolio-level decomposition of total risk across common factors and residuals.
///
/// # Sign convention
///
/// The sign of [`RiskDecomposition::total_risk`], [`FactorContribution::absolute_risk`],
/// [`FactorContribution::marginal_risk`], and [`RiskDecomposition::residual_risk`]
/// depends on the selected [`RiskMeasure`]:
///
/// * [`RiskMeasure::Variance`] and [`RiskMeasure::Volatility`] — non-negative.
/// * [`RiskMeasure::VaR`] and [`RiskMeasure::ExpectedShortfall`] — **non-positive**
///   (losses reported as negative numbers; see [`RiskMeasure`] for details).
///
/// [`FactorContribution::relative_risk`] is always a dimensionless share (`None`
/// when total portfolio risk is verified zero) and stays non-negative for a
/// long-risk portfolio because numerator and denominator carry the same sign.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskDecomposition {
    /// Total portfolio risk under the selected `measure`. Sign follows the
    /// measure's convention (see struct-level docs).
    pub total_risk: f64,
    /// Risk measure used to aggregate and report the decomposition.
    pub measure: RiskMeasure,
    /// Aggregate factor-level contributions to portfolio risk.
    pub factor_contributions: Vec<FactorContribution>,
    /// Unattributed or idiosyncratic risk left after factor aggregation.
    /// Same sign convention as `total_risk`.
    pub residual_risk: f64,
    /// Per-position, per-factor contributions that roll up into the portfolio view.
    pub position_factor_contributions: Vec<PositionFactorContribution>,
    /// Per-position residual (idiosyncratic) variance contributions.
    ///
    /// Populated only by credit-aware position decomposers that have access to
    /// per-issuer idiosyncratic vol estimates. Empty when the decomposer has no
    /// position-level residual allocation.
    pub position_residual_contributions: Vec<PositionResidualContribution>,
    /// Risk the decomposition leaves out, per position, and why.
    ///
    /// Each entry is exposure the model could not measure: a dependency no
    /// factor matched, a factor the matcher named that the model does not
    /// declare (both only under `UnmatchedPolicy::Warn`; `Strict` fails), or a
    /// credit position whose issuer has no calibrated idiosyncratic vol, whose
    /// specific risk is therefore absent from `residual_risk`. Empty when the
    /// decomposition covers every position completely.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmodelled_risk: Vec<UnmodelledRisk>,
}

/// One position's risk that a decomposition leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmodelledRisk {
    /// Portfolio position identifier.
    pub position_id: String,
    /// Which part of the position's risk is missing.
    pub reason: UnmodelledReason,
}

/// Why part of a position's risk is not in a decomposition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum UnmodelledReason {
    /// A market dependency of the position that no factor matched; its
    /// exposure is in no factor column.
    UnmatchedDependency {
        /// The unmatched dependency, as its debug description.
        dependency: String,
    },
    /// The matcher named a factor the model does not declare (typically a
    /// runtime issuer tagged into a bucket outside the calibrated universe);
    /// that credit exposure is dropped.
    UndeclaredFactor {
        /// The undeclared factor identifier.
        factor_id: FactorId,
    },
    /// A credit position whose issuer has no calibrated idiosyncratic
    /// (adder) vol, or carries no issuer id, so its specific risk is not in
    /// the residual.
    UncalibratedIssuer {
        /// The position's issuer id; `None` when the instrument carries none.
        issuer_id: Option<String>,
    },
}

/// Source of a per-position residual variance contribution.
///
/// Distinguishes residuals derived from a credit factor model (where the
/// idiosyncratic adder is calibrated per issuer) from generic / unattributed
/// residual sources used by other decomposers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResidualContributionSource {
    /// Residual variance sourced from a `CreditFactorModel`'s idiosyncratic
    /// vol forecast for the named issuer.
    FromCreditModel {
        /// Issuer whose idiosyncratic vol drives this residual contribution.
        issuer_id: String,
    },
    /// Residual variance from any other source (e.g. unattributed simulation
    /// noise or a decomposer that does not track the issuer).
    Other,
}

/// Annualized residual variance contributed by a single position.
///
/// `residual_variance` is reported in variance units (not vol) so that
/// per-position residuals add linearly into a portfolio-level total. Callers
/// that want per-position residual *vol* should take the square root of this
/// field after summing the relevant subset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionResidualContribution {
    /// Portfolio position identifier.
    pub position_id: String,
    /// Annualized variance allocated to this position's idiosyncratic risk.
    /// A hedge sharing another position's issuer shock may receive a negative
    /// allocation; the total residual variance must remain non-negative.
    pub residual_variance: f64,
    /// Where the residual variance came from.
    pub source: ResidualContributionSource,
}

/// Contribution of a single factor to portfolio risk.
///
/// See [`RiskDecomposition`] for the sign convention applied to each field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorContribution {
    /// Identifier of the factor being reported.
    pub factor_id: FactorId,
    /// Absolute contribution of the factor to the chosen risk measure.
    /// Sign follows the measure's convention.
    pub absolute_risk: f64,
    /// Contribution expressed as a share of total portfolio risk, or `None`
    /// when total portfolio risk is verified zero. Dimensionless, non-negative
    /// for standard long-risk portfolios (signs of numerator and denominator cancel).
    pub relative_risk: Option<f64>,
    /// Marginal sensitivity of portfolio risk to the factor, or `None` for
    /// transformed measures (`Volatility`, `VaR`, `ExpectedShortfall`) when total
    /// portfolio risk is verified zero. For `Variance`, `2 * (Σ b)_j` remains
    /// defined (`Some`) even at zero portfolio variance.
    pub marginal_risk: Option<f64>,
}

#[derive(Deserialize)]
#[serde(remote = "RiskDecomposition", deny_unknown_fields)]
struct RiskDecompositionWire {
    total_risk: f64,
    measure: RiskMeasure,
    factor_contributions: Vec<FactorContribution>,
    residual_risk: f64,
    position_factor_contributions: Vec<PositionFactorContribution>,
    position_residual_contributions: Vec<PositionResidualContribution>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unmodelled_risk: Vec<UnmodelledRisk>,
}

impl<'de> Deserialize<'de> for RiskDecomposition {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = RiskDecompositionWire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl RiskDecomposition {
    /// Validate numerical finiteness and sign consistency of a deserialized decomposition.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] for invalid measures, non-finite
    /// metrics or contributions, sign mismatches with `measure`, or defined shares/transformed
    /// marginals at zero total risk.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.measure.validate()?;
        if !self.total_risk.is_finite() || !self.residual_risk.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "RiskDecomposition totals must be finite".into(),
            ));
        }
        let sign_ok = match self.measure {
            RiskMeasure::Variance | RiskMeasure::Volatility => {
                self.total_risk >= 0.0 && self.residual_risk >= 0.0
            }
            RiskMeasure::VaR { .. } | RiskMeasure::ExpectedShortfall { .. } => {
                self.total_risk <= 0.0 && self.residual_risk <= 0.0
            }
        };
        if !sign_ok {
            return Err(finstack_quant_core::Error::Validation(
                "RiskDecomposition totals violate the risk measure sign convention".into(),
            ));
        }
        for fc in &self.factor_contributions {
            if !fc.absolute_risk.is_finite()
                || fc.relative_risk.is_some_and(|v| !v.is_finite())
                || fc.marginal_risk.is_some_and(|v| !v.is_finite())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RiskDecomposition: non-finite contribution fields for factor {}",
                    fc.factor_id.as_str()
                )));
            }
            if self.total_risk == 0.0 {
                if fc.relative_risk.is_some() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RiskDecomposition: relative_risk must be None at zero total risk (factor {})",
                        fc.factor_id.as_str()
                    )));
                }
                if !matches!(self.measure, RiskMeasure::Variance) && fc.marginal_risk.is_some() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RiskDecomposition: marginal_risk must be None for {:?} at zero total risk (factor {})",
                        self.measure,
                        fc.factor_id.as_str()
                    )));
                }
            }
        }
        for pfc in &self.position_factor_contributions {
            if !pfc.risk_contribution.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "RiskDecomposition: non-finite position_factor_contributions entry".into(),
                ));
            }
        }
        for prc in &self.position_residual_contributions {
            if !prc.residual_variance.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "RiskDecomposition: non-finite position_residual_contributions entry".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Contribution of a single position to a specific factor bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionFactorContribution {
    /// Portfolio position identifier.
    pub position_id: String,
    /// Identifier of the contributing factor.
    pub factor_id: FactorId,
    /// Risk attributed to this position-factor pair.
    pub risk_contribution: f64,
}

#[cfg(test)]
mod tests {
    use super::RiskDecomposition;
    use crate::RiskMeasure;

    #[test]
    fn risk_decomposition_requires_residual_contributions() {
        let incomplete_json = r#"{
            "total_risk": 100.0,
            "measure": "variance",
            "factor_contributions": [
                {
                    "factor_id": "Rates",
                    "absolute_risk": 60.0,
                    "relative_risk": 0.6,
                    "marginal_risk": 0.3
                }
            ],
            "residual_risk": 0.0,
            "position_factor_contributions": []
        }"#;
        let error = serde_json::from_str::<RiskDecomposition>(incomplete_json)
            .expect_err("position_residual_contributions is required");
        assert!(
            error
                .to_string()
                .contains("position_residual_contributions")
        );
    }

    #[test]
    fn risk_decomposition_serializes_empty_residual_contributions() {
        let decomp = RiskDecomposition {
            total_risk: 0.0,
            measure: RiskMeasure::Variance,
            factor_contributions: vec![],
            residual_risk: 0.0,
            position_factor_contributions: vec![],
            position_residual_contributions: vec![],
            unmodelled_risk: Vec::new(),
        };
        let json = serde_json::to_value(&decomp).expect("serialize");
        assert_eq!(
            json["position_residual_contributions"],
            serde_json::json!([])
        );
    }
}
