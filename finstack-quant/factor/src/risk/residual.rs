//! Residual-risk overlays for additive factor decompositions.

use super::types::{PositionResidualContribution, RiskDecomposition};
use crate::RiskMeasure;
use finstack_quant_core::math::{linalg::combine_risk_with_residual, summation::scaled_sum};

/// Add one residual-risk overlay to a factor-only decomposition.
///
/// Factor and position-factor contributions are rescaled so the resulting
/// decomposition remains Euler-additive under the selected risk measure.
/// Pass all residual contributions together. An already-overlaid decomposition
/// is rejected without mutation rather than treating earlier residual risk as
/// systematic risk.
///
/// # Arguments
///
/// * `decomposition` - Factor-only decomposition to update in place; residual
///   risk must be zero and residual contribution rows must be empty.
/// * `residual_contributions` - Finite per-position annualized variance
///   allocations whose sum is non-negative. Individual allocations may be
///   negative for hedging positions sharing an issuer shock.
///
/// # Errors
///
/// Returns a validation error before mutation for an existing residual overlay,
/// non-finite allocations, a negative aggregate residual variance, or an invalid
/// risk measure or total risk.
pub fn apply_residual_contributions(
    decomposition: &mut RiskDecomposition,
    residual_contributions: Vec<PositionResidualContribution>,
) -> finstack_quant_core::Result<()> {
    if decomposition.residual_risk != 0.0
        || !decomposition.position_residual_contributions.is_empty()
    {
        return Err(finstack_quant_core::Error::Validation(
            "residual contributions must be applied together to a factor-only decomposition".into(),
        ));
    }
    decomposition.measure.validate()?;
    if !decomposition.total_risk.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "total risk must be finite before applying residual contributions".into(),
        ));
    }
    if residual_contributions
        .iter()
        .any(|contribution| !contribution.residual_variance.is_finite())
    {
        return Err(finstack_quant_core::Error::Validation(
            "residual variance allocations must be finite".into(),
        ));
    }
    let res_terms: Vec<f64> = residual_contributions
        .iter()
        .map(|contribution| contribution.residual_variance)
        .collect();
    let residual_variance = scaled_sum(&res_terms)?;
    if !residual_variance.is_finite() || residual_variance < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "aggregate residual variance must be finite and non-negative".into(),
        ));
    }
    if residual_variance == 0.0 {
        decomposition
            .position_residual_contributions
            .extend(residual_contributions);
        return Ok(());
    }

    let mult = super::signed_sigma_multiplier(decomposition.measure)?;
    let (combined_total, factor_rescale, residual_scale) =
        combine_risk_with_residual(decomposition.total_risk, residual_variance, mult)?;

    for contribution in &mut decomposition.factor_contributions {
        if let Some(r) = factor_rescale {
            contribution.absolute_risk *= r;
            contribution.marginal_risk = contribution.marginal_risk.map(|m| m * r);
        } else {
            contribution.absolute_risk = 0.0;
            if !matches!(decomposition.measure, RiskMeasure::Variance) {
                contribution.marginal_risk = Some(0.0);
            }
        }
        if !contribution.absolute_risk.is_finite()
            || contribution.marginal_risk.is_some_and(|m| !m.is_finite())
        {
            return Err(finstack_quant_core::Error::Internal(
                "non-finite factor contribution after residual overlay".into(),
            ));
        }
        let rel = contribution.absolute_risk / combined_total;
        if !rel.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "non-finite factor relative share after residual overlay".into(),
            ));
        }
        contribution.relative_risk = Some(rel);
    }
    let pos_rescale = factor_rescale.unwrap_or(0.0);
    for contribution in &mut decomposition.position_factor_contributions {
        contribution.risk_contribution *= pos_rescale;
        if !contribution.risk_contribution.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "non-finite position contribution after residual overlay".into(),
            ));
        }
    }

    let residual_risk = residual_variance * residual_scale;
    if !residual_risk.is_finite() {
        return Err(finstack_quant_core::Error::Internal(
            "non-finite residual risk after overlay".into(),
        ));
    }
    decomposition.total_risk = combined_total;
    decomposition.residual_risk = residual_risk;
    decomposition
        .position_residual_contributions
        .extend(residual_contributions);
    decomposition.validate()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::risk::{ResidualContributionSource, decompose_factors};
    use crate::{FactorCovarianceMatrix, FactorId, SensitivityMatrix};

    fn base(measure: RiskMeasure) -> finstack_quant_core::Result<RiskDecomposition> {
        let factors = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(factors.clone(), vec![1.0])?;
        let mut sensitivities = SensitivityMatrix::zeros(vec!["P".into()], factors);
        sensitivities.set_delta(0, 0, 10.0);
        decompose_factors(&sensitivities, &covariance, &measure)
    }

    fn residual(variance: f64) -> PositionResidualContribution {
        PositionResidualContribution {
            position_id: "P".into(),
            residual_variance: variance,
            source: ResidualContributionSource::Other,
        }
    }

    #[test]
    fn repeated_residual_overlay_is_rejected_without_mutation() -> finstack_quant_core::Result<()> {
        // Independent allocation of the 100:25 variance split at each scale.
        for (measure, total, systematic, residual_value) in [
            (RiskMeasure::Variance, 125., 100., 25.),
            (
                RiskMeasure::Volatility,
                11.180339887498949,
                8.94427190999916,
                2.23606797749979,
            ),
            (
                RiskMeasure::VaR { confidence: 0.99 },
                -26.009359928337194,
                -20.807487942669756,
                -5.201871985667439,
            ),
        ] {
            let mut decomposition = base(measure)?;
            apply_residual_contributions(&mut decomposition, vec![residual(25.0)])?;
            let first = decomposition.clone();
            assert!(
                apply_residual_contributions(&mut decomposition, vec![residual(25.0)]).is_err()
            );
            assert_eq!(decomposition, first);
            assert_eq!(decomposition.factor_contributions.len(), 1);
            assert!(
                (decomposition.factor_contributions[0].absolute_risk - systematic).abs() < 1e-12
            );
            assert!((decomposition.residual_risk - residual_value).abs() < 1e-12);
            assert!((decomposition.total_risk - total).abs() < 1e-12);
        }
        Ok(())
    }

    #[test]
    fn residual_allocations_allow_hedges_but_reject_invalid_totals()
    -> finstack_quant_core::Result<()> {
        let mut decomposition = base(RiskMeasure::Variance)?;
        apply_residual_contributions(&mut decomposition, vec![residual(50.0), residual(-25.0)])?;
        assert_eq!(decomposition.total_risk, 125.0);
        assert_eq!(decomposition.residual_risk, 25.0);
        for invalid in [-1.0, f64::NAN, f64::INFINITY] {
            let mut decomposition = base(RiskMeasure::Variance)?;
            let before = decomposition.clone();
            assert!(
                apply_residual_contributions(&mut decomposition, vec![residual(invalid)]).is_err()
            );
            assert_eq!(decomposition, before);
        }
        Ok(())
    }

    #[test]
    fn zero_systematic_plus_residual_updates_shares_and_marginals_cleanly()
    -> finstack_quant_core::Result<()> {
        let factors = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(factors.clone(), vec![1.0])?;
        let sensitivities = SensitivityMatrix::zeros(vec!["P".into()], factors);
        let mut decomp = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Volatility)?;
        assert_eq!(decomp.total_risk, 0.0);
        assert_eq!(decomp.factor_contributions[0].relative_risk, None);
        assert_eq!(decomp.factor_contributions[0].marginal_risk, None);

        apply_residual_contributions(&mut decomp, vec![residual(9.0)])?;
        assert!((decomp.total_risk - 3.0).abs() < 1e-12);
        assert!((decomp.residual_risk - 3.0).abs() < 1e-12);
        assert_eq!(decomp.factor_contributions[0].absolute_risk, 0.0);
        assert_eq!(decomp.factor_contributions[0].relative_risk, Some(0.0));
        assert_eq!(decomp.factor_contributions[0].marginal_risk, Some(0.0));
        Ok(())
    }
}
