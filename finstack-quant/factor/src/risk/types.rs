//! Portfolio-level factor assignment, decomposition, and what-if analysis.
//!
use super::residual::{ResidualSource, VarianceAmount};
use crate::{FactorBasis, FactorId, RiskMeasure};
use serde::{Deserialize, Serialize};

finstack_quant_core::wire_fields! {
/// Systematic and residual allocations of one portfolio measure.
///
/// Variance and volatility totals are nonnegative. Normal VaR and ES totals
/// are signed P&L and nonpositive. Individual components and derivatives
/// can have either sign. A hedge can have a negative share of total risk.
/// Shares are undefined when portfolio risk is zero.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct RiskDecomposition {
    /// Common monetary and factor coordinates and covariance horizon.
    pub basis: FactorBasis,
    /// Exact ordered holding axis, retained even for a factorless portfolio.
    #[schemars(extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
    pub position_ids: Vec<String>,
    /// Untransformed systematic variance in reporting currency squared.
    pub systematic_variance: VarianceAmount,
    /// Sum of independently supplied source variances at the same horizon.
    pub residual_variance: f64,
    /// Independent residual sources. Presence records a single, possibly empty,
    /// overlay under zero systematic and inter-source cross-covariance.
    pub residual_sources: Option<Vec<ResidualSource>>,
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

#[serde(remote="RiskDecomposition",deny_unknown_fields)]
struct RiskDecompositionWire;
}

finstack_quant_core::checked_wire!(
    RiskDecomposition,
    RiskDecompositionWire,
    RiskDecomposition::validate
);

/// One position's risk that a decomposition leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmodelledRisk {
    /// Portfolio position identifier.
    #[schemars(regex(pattern = r"\S"))]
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
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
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

/// Signed allocation of a net source's horizon variance to one position.
///
/// A hedge can receive a negative allocation. Only the full net source
/// variance has a volatility given by its square root. Use
/// `risk_contribution` for the allocation to the requested measure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionResidualContribution {
    /// Portfolio position identifier.
    #[schemars(regex(pattern = r"\S"))]
    pub position_id: String,
    /// Horizon variance allocated to this position's idiosyncratic risk.
    /// A hedge sharing another position's issuer shock may receive a negative
    /// allocation; the total residual variance must remain non-negative.
    pub residual_variance: f64,
    /// Signed contribution after transforming the combined variance.
    pub risk_contribution: f64,
    /// Where the residual variance came from.
    pub source: ResidualContributionSource,
}

/// Contribution of a single factor to portfolio risk.
///
/// See [`RiskDecomposition`] for the sign convention applied to each field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorContribution {
    /// Signed variance allocation before applying the requested measure.
    pub variance_contribution: VarianceAmount,
    /// Derivative of variance with respect to portfolio exposure, twice the linear product.
    pub variance_derivative: VarianceAmount,
    /// Identifier of the factor being reported.
    #[schemars(with = "String", regex(pattern = r"\S"))]
    pub factor_id: FactorId,
    /// Absolute contribution of the factor to the chosen risk measure.
    /// Sign follows the measure's convention.
    pub absolute_risk: f64,
    /// Contribution expressed as a share of total portfolio risk, or `None`
    /// when total portfolio risk is verified zero. A diversifier has a
    /// negative share, even if all position weights are positive.
    pub relative_risk: Option<f64>,
    /// Marginal sensitivity of portfolio risk to the factor, or `None` for
    /// transformed measures (`Volatility`, `VaR`, `ExpectedShortfall`) when total
    /// portfolio risk is verified zero. For `Variance`, `2 * (Σ b)_j` remains
    /// defined (`Some`) even at zero portfolio variance.
    pub marginal_risk: Option<f64>,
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
        super::residual::validate(self)
    }
}

/// Contribution of a single position to a specific factor bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionFactorContribution {
    /// Weighted position sensitivity times the factor linear product.
    pub variance_contribution: VarianceAmount,
    /// Portfolio position identifier.
    #[schemars(regex(pattern = r"\S"))]
    pub position_id: String,
    /// Identifier of the contributing factor.
    #[schemars(with = "String", regex(pattern = r"\S"))]
    pub factor_id: FactorId,
    /// Risk attributed to this position-factor pair.
    pub risk_contribution: f64,
}

#[cfg(test)]
mod tests {
    use super::RiskDecomposition;
    use crate::RiskMeasure;

    fn empty() -> RiskDecomposition {
        let matrix = crate::SensitivityMatrix::zeros(vec![], vec![]).unwrap();
        let cov = crate::FactorCovarianceMatrix::new(vec![], vec![]).unwrap();
        let basis = crate::FactorBasis::from_definitions(
            &[],
            finstack_quant_core::currency::Currency::USD,
            1.0,
        );
        crate::risk::decompose_factors(&matrix, &cov, &RiskMeasure::Variance, &basis).unwrap()
    }

    #[test]
    fn risk_decomposition_requires_residual_contributions() {
        let mut payload = serde_json::to_value(empty()).unwrap();
        payload
            .as_object_mut()
            .unwrap()
            .remove("position_residual_contributions");
        let error = serde_json::from_value::<RiskDecomposition>(payload)
            .expect_err("position_residual_contributions is required");
        assert!(
            error
                .to_string()
                .contains("position_residual_contributions")
        );
    }

    #[test]
    fn risk_decomposition_serializes_empty_residual_contributions() {
        let json = serde_json::to_value(empty()).expect("serialize");
        assert_eq!(
            json["position_residual_contributions"],
            serde_json::json!([])
        );
    }
}
