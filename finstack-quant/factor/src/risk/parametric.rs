//! Parametric factor risk decomposition using covariance-based Euler allocation.

use super::types::{FactorContribution, PositionFactorContribution, RiskDecomposition};
use crate::{FactorCovarianceMatrix, RiskMeasure, SensitivityMatrix};
use finstack_quant_core::math::{linalg::symmetric_quadratic_form, summation::scaled_sum};

/// Reject sensitivity matrices that contain non-finite deltas.
///
/// A single NaN sensitivity would otherwise propagate into a NaN portfolio
/// variance which `f64::max(NaN, 0.0)` silently collapses to zero risk —
/// the worst possible failure mode for a production risk engine. The error
/// names the offending position and factor so the bad price can be traced.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] naming the first position /
/// factor pair whose delta is NaN or infinite.
fn validate_finite_sensitivities(
    sensitivities: &SensitivityMatrix,
) -> finstack_quant_core::Result<()> {
    let n_factors = sensitivities.n_factors();
    if n_factors == 0 {
        // Zero factor axes mean an empty matrix; nothing to validate
        // (and `chunks_exact(0)` would panic).
        return Ok(());
    }
    for (position_idx, row) in sensitivities.as_slice().chunks_exact(n_factors).enumerate() {
        for (factor_idx, delta) in row.iter().enumerate() {
            if !delta.is_finite() {
                let position_id = &sensitivities.position_ids()[position_idx];
                let factor_id = sensitivities.factor_ids()[factor_idx].as_str();
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Sensitivity for position '{position_id}' on factor '{factor_id}' is not finite ({delta}); refusing to compute risk from non-finite sensitivities"
                )));
            }
        }
    }
    Ok(())
}

fn validate_factor_axes(
    sensitivities: &SensitivityMatrix,
    covariance: &FactorCovarianceMatrix,
) -> finstack_quant_core::Result<()> {
    if sensitivities.n_factors() != covariance.n_factors() {
        return Err(finstack_quant_core::Error::Validation(
            "SensitivityMatrix and FactorCovarianceMatrix factor dimensions do not match"
                .to_string(),
        ));
    }

    if sensitivities.factor_ids() != covariance.factor_ids() {
        return Err(finstack_quant_core::Error::Validation(
            "SensitivityMatrix and FactorCovarianceMatrix factor order does not match".to_string(),
        ));
    }

    // Covariance is immutable and validates finiteness, symmetry and PSD
    // on construction and deserialization. Re-factorizing it here adds a
    // cubic pass and risks a different acceptance rule from its constructor.
    validate_finite_sensitivities(sensitivities)
}

fn portfolio_exposures(sensitivities: &SensitivityMatrix) -> finstack_quant_core::Result<Vec<f64>> {
    let n_pos = sensitivities.position_ids().len();
    let n_factors = sensitivities.n_factors();
    let data = sensitivities.as_slice();
    let mut exposures = Vec::with_capacity(n_factors);
    let mut column = Vec::with_capacity(n_pos);
    for factor_idx in 0..n_factors {
        column.clear();
        for pos_idx in 0..n_pos {
            column.push(data[pos_idx * n_factors + factor_idx]);
        }
        exposures.push(scaled_sum(&column)?);
    }
    Ok(exposures)
}

/// Decompose the requested portfolio risk measure into factor and residual components.
///
/// `sensitivities` must already reflect any position sizing or weighting applied by the
/// upstream sensitivity engine: each row is aligned with
/// `sensitivities.position_ids()` and portfolio weights are not re-applied.
/// Portfolio exposures are therefore just the column sums of the matrix, and
/// Euler allocations are computed directly from those weighted exposures.
///
/// # Sign convention
///
/// `Variance` and `Volatility` are returned as non-negative numbers. `VaR` and
/// `ExpectedShortfall` follow the P&L sign convention: **losses are reported as
/// negative numbers**, so `total_risk` and factor contributions for VaR / ES are
/// non-positive for a long-risk portfolio. `relative_risk` is preserved as a
/// non-negative share because numerator and denominator carry the same sign.
///
/// # References
///
/// - `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
/// - `docs/REFERENCES.md#tasche-2008-capital-allocation`
///
/// # Arguments
///
/// * `sensitivities` - Weighted position-factor sensitivity matrix.
/// * `covariance` - Factor covariance matrix aligned to the same factor order.
/// * `measure` - Risk measure to decompose.
///
/// # Returns
///
/// Factor and residual risk decomposition in the units implied by `measure`.
///
/// # Errors
///
/// Returns a validation error when factor axes are inconsistent, the
/// covariance matrix is not finite, symmetric and positive semi-definite,
/// or the requested measure cannot be evaluated.
pub fn decompose_factors(
    sensitivities: &SensitivityMatrix,
    covariance: &FactorCovarianceMatrix,
    measure: &RiskMeasure,
) -> finstack_quant_core::Result<RiskDecomposition> {
    validate_factor_axes(sensitivities, covariance)?;
    measure.validate()?;

    if sensitivities.n_factors() == 0 {
        return Ok(RiskDecomposition {
            total_risk: 0.0,
            measure: *measure,
            factor_contributions: Vec::new(),
            residual_risk: 0.0,
            position_factor_contributions: Vec::new(),
            position_residual_contributions: Vec::new(),
            unmodelled_risk: Vec::new(),
        });
    }

    let exposures = portfolio_exposures(sensitivities)?;
    let quad = symmetric_quadratic_form(covariance.as_slice(), &exposures)?;
    let mult = super::signed_sigma_multiplier(*measure)?;
    let total_risk = match mult {
        None => quad.variance_f64()?,
        Some(m) => quad.scaled_total(m)?,
    };

    let factor_ids = covariance.factor_ids();
    let n_factors = factor_ids.len();
    let mut factor_abs = Vec::with_capacity(n_factors);
    let mut factor_contributions = Vec::with_capacity(n_factors);
    for (j, factor_id) in factor_ids.iter().enumerate() {
        let absolute_risk = match mult {
            None => quad.variance_component(j)?,
            Some(m) => quad.scaled_component(j, m)?,
        };
        let relative_risk = quad.relative_share(j)?;
        let marginal_risk = match mult {
            None => Some(quad.variance_marginal(j)?),
            Some(m) => quad.scaled_marginal(j, m)?,
        };
        factor_abs.push(absolute_risk);
        factor_contributions.push(FactorContribution {
            factor_id: factor_id.clone(),
            absolute_risk,
            relative_risk,
            marginal_risk,
        });
    }

    super::verify_conservation(total_risk, &factor_abs, "parametric factor risk")?;

    let n_pos = sensitivities.position_ids().len();
    let mut position_factor_contributions = Vec::with_capacity(n_pos * n_factors);
    for (position_id, row) in sensitivities
        .position_ids()
        .iter()
        .zip(sensitivities.as_slice().chunks_exact(n_factors))
    {
        for (j, (factor_id, &delta)) in factor_ids.iter().zip(row.iter()).enumerate() {
            let risk_contribution = match mult {
                None => quad.position_variance_contribution(delta, j)?,
                Some(m) => quad.position_scaled_contribution(delta, j, m)?,
            };
            position_factor_contributions.push(PositionFactorContribution {
                position_id: position_id.clone(),
                factor_id: factor_id.clone(),
                risk_contribution,
            });
        }
    }

    let mut factor_pos_terms = Vec::with_capacity(n_pos);
    for (j, fc) in factor_contributions.iter().enumerate() {
        factor_pos_terms.clear();
        for pos_idx in 0..n_pos {
            factor_pos_terms
                .push(position_factor_contributions[pos_idx * n_factors + j].risk_contribution);
        }
        super::verify_conservation(
            fc.absolute_risk,
            &factor_pos_terms,
            "position-to-factor risk",
        )?;
    }

    let result = RiskDecomposition {
        total_risk,
        measure: *measure,
        factor_contributions,
        residual_risk: 0.0,
        position_factor_contributions,
        position_residual_contributions: Vec::new(),
        unmodelled_risk: Vec::new(),
    };
    result.validate()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::decompose_factors;
    use crate::SensitivityMatrix;
    use crate::{FactorCovarianceMatrix, FactorId, RiskMeasure};

    type TestResult = finstack_quant_core::Result<()>;

    #[test]
    fn mixed_scale_covariance_risk_is_invariant_to_factor_order() -> TestResult {
        // The binary64 coefficient immediately below 0.1 is the largest
        // admissible covariance for these two rounded variances. The
        // second pair is exactly rank one, with loadings 2^-10 and 128.
        for (low, cov, high, expected) in [
            (1e-6, 0.09999999999999999, 1e4, 10000.200001),
            (0.00000095367431640625, 0.125, 16384., 16384.250000953674),
        ] {
            for (ids, data) in [
                (
                    vec![FactorId::new("Low"), FactorId::new("High")],
                    vec![low, cov, cov, high],
                ),
                (
                    vec![FactorId::new("High"), FactorId::new("Low")],
                    vec![high, cov, cov, low],
                ),
            ] {
                let covariance = FactorCovarianceMatrix::new(ids.clone(), data)?;
                let mut sensitivities = SensitivityMatrix::zeros(vec!["position".into()], ids);
                sensitivities.set_delta(0, 0, 1.0);
                sensitivities.set_delta(0, 1, 1.0);
                let result =
                    decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance)?;
                assert!((result.total_risk - expected).abs() < 1e-9);
            }
        }
        Ok(())
    }

    fn test_setup() -> finstack_quant_core::Result<(SensitivityMatrix, FactorCovarianceMatrix)> {
        let mut sensitivities = SensitivityMatrix::zeros(
            vec!["pos-A".into(), "pos-B".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        );
        sensitivities.set_delta(0, 0, 100.0);
        sensitivities.set_delta(0, 1, 0.0);
        sensitivities.set_delta(1, 0, 0.0);
        sensitivities.set_delta(1, 1, 50.0);

        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
            vec![0.04, 0.03, 0.03, 0.09],
        )?;

        Ok((sensitivities, covariance))
    }

    /// Support all four risk measures and reject invalid confidence.
    #[test]
    fn decompose_factors_supports_all_risk_measures_and_rejects_bad_confidence() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        for measure in [
            RiskMeasure::Variance,
            RiskMeasure::Volatility,
            RiskMeasure::VaR { confidence: 0.99 },
            RiskMeasure::ExpectedShortfall { confidence: 0.975 },
        ] {
            decompose_factors(&sensitivities, &covariance, &measure)?;
        }
        let bad = RiskMeasure::VaR { confidence: 1.5 };
        assert!(decompose_factors(&sensitivities, &covariance, &bad).is_err());
        Ok(())
    }

    #[test]
    fn test_parametric_nan_sensitivity_errors_instead_of_zero_risk() -> TestResult {
        let (mut sensitivities, covariance) = test_setup()?;
        sensitivities.set_delta(0, 1, f64::NAN);

        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Volatility);

        let Err(error) = result else {
            return Err(finstack_quant_core::Error::Validation(
                "NaN sensitivity must produce an error, not zero risk".to_string(),
            ));
        };
        let message = error.to_string();
        assert!(message.contains("pos-A"), "error names position: {message}");
        assert!(message.contains("Credit"), "error names factor: {message}");
        Ok(())
    }

    #[test]
    fn test_parametric_variance_decomposition_uses_weighted_sensitivities_directly() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance)?;

        assert!((result.total_risk - 925.0).abs() < 1e-10);

        let Some(rates) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Rates"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "rates contribution must exist".to_string(),
            ));
        };
        let Some(credit) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Credit"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "credit contribution must exist".to_string(),
            ));
        };

        assert!((rates.absolute_risk - 550.0).abs() < 1e-10);
        assert!((credit.absolute_risk - 375.0).abs() < 1e-10);
        assert!((rates.relative_risk.unwrap() - (550.0 / 925.0)).abs() < 1e-10);
        assert!((credit.relative_risk.unwrap() - (375.0 / 925.0)).abs() < 1e-10);
        assert!((rates.marginal_risk.unwrap() - 11.0).abs() < 1e-10);
        assert!((credit.marginal_risk.unwrap() - 15.0).abs() < 1e-10);
        assert!((result.residual_risk).abs() < 1e-12);

        let sum_relative: f64 = result
            .factor_contributions
            .iter()
            .map(|contribution| contribution.relative_risk.unwrap())
            .sum();
        assert!((sum_relative - 1.0).abs() < 1e-12);

        let expected_rows = vec![
            (String::from("pos-A"), FactorId::new("Rates"), 550.0),
            (String::from("pos-A"), FactorId::new("Credit"), 0.0),
            (String::from("pos-B"), FactorId::new("Rates"), 0.0),
            (String::from("pos-B"), FactorId::new("Credit"), 375.0),
        ];

        assert_eq!(
            result.position_factor_contributions.len(),
            expected_rows.len()
        );

        for (position_id, factor_id, expected_contribution) in expected_rows {
            let Some(row) = result
                .position_factor_contributions
                .iter()
                .find(|contribution| {
                    contribution.position_id == position_id && contribution.factor_id == factor_id
                })
            else {
                return Err(finstack_quant_core::Error::Validation(
                    "position-factor contribution must exist".to_string(),
                ));
            };
            assert!((row.risk_contribution - expected_contribution).abs() < 1e-10);
        }

        Ok(())
    }

    #[test]
    fn test_parametric_volatility_decomposition_scales_component_variance() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Volatility)?;

        let sigma = 925.0_f64.sqrt();
        assert!((result.total_risk - sigma).abs() < 1e-10);

        let Some(rates) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Rates"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "rates contribution must exist".to_string(),
            ));
        };
        let Some(credit) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Credit"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "credit contribution must exist".to_string(),
            ));
        };

        assert!((rates.absolute_risk - (550.0 / sigma)).abs() < 1e-10);
        assert!((credit.absolute_risk - (375.0 / sigma)).abs() < 1e-10);
        assert!((rates.marginal_risk.unwrap() - (5.5 / sigma)).abs() < 1e-10);
        assert!((credit.marginal_risk.unwrap() - (7.5 / sigma)).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn test_parametric_var_decomposition_uses_validated_confidence_scaling() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::VaR { confidence: 0.99 },
        )?;

        let sigma = 925.0_f64.sqrt();
        let z_99 = 2.326_347_874_040_840_8;
        // VaR is reported as a negative loss.
        let expected_var = -sigma * z_99;
        assert!((result.total_risk - expected_var).abs() < 1e-6);
        assert!(result.total_risk < 0.0, "VaR must be negative");

        let Some(rates) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Rates"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "rates contribution must exist".to_string(),
            ));
        };
        assert!((rates.absolute_risk - (-(550.0 / sigma) * z_99)).abs() < 1e-6);
        assert!(rates.absolute_risk < 0.0);
        // Relative share is preserved as a non-negative fraction because total
        // and component share the same sign.
        assert!((rates.relative_risk.unwrap() - (550.0 / 925.0)).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn test_parametric_expected_shortfall_scales_component_variance() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::ExpectedShortfall { confidence: 0.99 },
        )?;

        let sigma = 925.0_f64.sqrt();
        let z_99 = 2.326_347_874_040_840_8;
        let pdf = (-0.5_f64 * z_99 * z_99).exp() / (2.0_f64 * std::f64::consts::PI).sqrt();
        let es_multiplier = pdf / 0.01;

        // ES is reported as a negative loss.
        assert!((result.total_risk - (-sigma * es_multiplier)).abs() < 1e-6);
        assert!(result.total_risk < 0.0, "ES must be negative");

        let Some(rates) = result
            .factor_contributions
            .iter()
            .find(|contribution| contribution.factor_id == FactorId::new("Rates"))
        else {
            return Err(finstack_quant_core::Error::Validation(
                "rates contribution must exist".to_string(),
            ));
        };
        assert!((rates.absolute_risk - (-(550.0 / sigma) * es_multiplier)).abs() < 1e-6);
        assert!(rates.absolute_risk < 0.0);

        Ok(())
    }

    #[test]
    fn test_parametric_zero_risk_portfolio_leaves_shares_and_transformed_marginals_undefined()
    -> TestResult {
        let sensitivities = SensitivityMatrix::zeros(
            vec!["cash".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        );
        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
            vec![0.04, 0.0, 0.0, 0.09],
        )?;
        let var_res = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance)?;
        assert_eq!(var_res.total_risk, 0.0);
        for contribution in &var_res.factor_contributions {
            assert_eq!(contribution.absolute_risk, 0.0);
            assert_eq!(contribution.relative_risk, None);
            assert_eq!(contribution.marginal_risk, Some(0.0));
        }

        let vol_res = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Volatility)?;
        assert_eq!(vol_res.total_risk, 0.0);
        for contribution in &vol_res.factor_contributions {
            assert_eq!(contribution.absolute_risk, 0.0);
            assert_eq!(contribution.relative_risk, None);
            assert_eq!(contribution.marginal_risk, None);
        }

        Ok(())
    }

    #[test]
    fn test_parametric_rejects_factor_axis_order_mismatch() -> TestResult {
        let (sensitivities, _) = test_setup()?;
        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Credit"), FactorId::new("Rates")],
            vec![0.09, 0.03, 0.03, 0.04],
        )?;
        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance);

        assert!(result.is_err());
        let Err(error) = result else {
            return Err(finstack_quant_core::Error::Validation(
                "factor order mismatch should be rejected".to_string(),
            ));
        };
        assert!(format!("{error}").contains("factor"));

        Ok(())
    }

    #[test]
    fn test_parametric_zero_factor_axes_return_empty_zero_risk_decomposition() -> TestResult {
        let sensitivities = SensitivityMatrix::zeros(vec!["cash".into()], vec![]);
        let covariance = FactorCovarianceMatrix::new(vec![], vec![])?;
        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance)?;

        assert!((result.total_risk).abs() < 1e-12);
        assert!(result.factor_contributions.is_empty());
        assert!(result.position_factor_contributions.is_empty());
        assert!((result.residual_risk).abs() < 1e-12);

        Ok(())
    }

    #[test]
    fn test_parametric_accepts_rank_deficient_psd_covariance() -> TestResult {
        // Two perfectly collinear factors: covariance is PSD but not PD
        // (rank 1). The parametric decomposer should accept this because
        // the rank-tolerant Cholesky used for validation handles the
        // zero-eigenvalue direction cleanly.
        let mut sensitivities = SensitivityMatrix::zeros(
            vec!["pos-A".into()],
            vec![FactorId::new("Rates"), FactorId::new("Duplicate")],
        );
        sensitivities.set_delta(0, 0, 10.0);
        sensitivities.set_delta(0, 1, 10.0);

        // Rates and Duplicate are perfectly correlated with the same variance.
        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Rates"), FactorId::new("Duplicate")],
            vec![0.04, 0.04, 0.04, 0.04],
        )?;
        let result = decompose_factors(&sensitivities, &covariance, &RiskMeasure::Variance)?;

        // Portfolio variance = (10+10)^2 * 0.04 = 16.0.
        assert!((result.total_risk - 16.0).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn slice31_cancellation_permutations_tiny_vol_and_signed_allocations() -> TestResult {
        // 1. All 6 permutations of [1e16, 1, -1e16] with all-ones covariance recover unit risk.
        let ids = vec![FactorId::new("A"), FactorId::new("B"), FactorId::new("C")];
        let ones = FactorCovarianceMatrix::new(ids.clone(), vec![1.0; 9])?;
        let base = [1.0e16, 1.0, -1.0e16];
        let perms = [
            [base[0], base[1], base[2]],
            [base[0], base[2], base[1]],
            [base[1], base[0], base[2]],
            [base[1], base[2], base[0]],
            [base[2], base[0], base[1]],
            [base[2], base[1], base[0]],
        ];
        for b in perms {
            let mut sens = SensitivityMatrix::zeros(vec!["P".into()], ids.clone());
            for (j, &v) in b.iter().enumerate() {
                sens.set_delta(0, j, v);
            }
            let vol = decompose_factors(&sens, &ones, &RiskMeasure::Volatility)?;
            assert!((vol.total_risk - 1.0).abs() < 1e-14);
            let var95 = decompose_factors(&sens, &ones, &RiskMeasure::var(0.95)?)?;
            assert!((var95.total_risk - (-1.6448536269514724)).abs() < 1e-12);
            let es95 = decompose_factors(&sens, &ones, &RiskMeasure::expected_shortfall(0.95)?)?;
            assert!((es95.total_risk - (-2.062712807507425)).abs() < 1e-12);
        }

        // 2. Recover volatility 1e-200 when requested alone.
        let single_id = vec![FactorId::new("F")];
        let unit_cov = FactorCovarianceMatrix::new(single_id.clone(), vec![1.0])?;
        let mut tiny_sens = SensitivityMatrix::zeros(vec!["P".into()], single_id);
        tiny_sens.set_delta(0, 0, 1.0e-200);
        let tiny_vol = decompose_factors(&tiny_sens, &unit_cov, &RiskMeasure::Volatility)?;
        assert_eq!(tiny_vol.total_risk, 1.0e-200);
        assert!(decompose_factors(&tiny_sens, &unit_cov, &RiskMeasure::Variance).is_err());

        // 3. Signed allocations +2.4 and -0.6 sum to 1.8 for [2, -1] with 0.8 correlation.
        let pair_ids = vec![FactorId::new("F1"), FactorId::new("F2")];
        let pair_cov = FactorCovarianceMatrix::new(pair_ids.clone(), vec![1.0, 0.8, 0.8, 1.0])?;
        let mut pair_sens = SensitivityMatrix::zeros(vec!["P".into()], pair_ids);
        pair_sens.set_delta(0, 0, 2.0);
        pair_sens.set_delta(0, 1, -1.0);
        let pair_var = decompose_factors(&pair_sens, &pair_cov, &RiskMeasure::Variance)?;
        assert!((pair_var.total_risk - 1.8).abs() < 1e-14);
        assert!((pair_var.factor_contributions[0].absolute_risk - 2.4).abs() < 1e-14);
        assert!((pair_var.factor_contributions[1].absolute_risk - (-0.6)).abs() < 1e-14);
        assert!((pair_var.factor_contributions[0].marginal_risk.unwrap() - 2.4).abs() < 1e-14);
        assert!((pair_var.factor_contributions[1].marginal_risk.unwrap() - 1.2).abs() < 1e-14);

        Ok(())
    }
}
