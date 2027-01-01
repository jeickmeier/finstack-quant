//! Parametric factor risk decomposition using covariance-based Euler allocation.

use super::VarianceAmount;
use super::types::{FactorContribution, PositionFactorContribution, RiskDecomposition};
use crate::{FactorBasis, FactorCovarianceMatrix, RiskMeasure, SensitivityMatrix};
use finstack_quant_core::math::{
    linalg::symmetric_quadratic_form_scaled, scaled::ScaledFloat, summation::scaled_sum_parts,
};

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

fn portfolio_exposures(
    sensitivities: &SensitivityMatrix,
) -> finstack_quant_core::Result<Vec<ScaledFloat>> {
    // A column sum can exceed binary64 while the requested risk remains
    // representable. Keep its exponent until the final measure is known.
    let n = sensitivities.n_factors();
    let mut column = Vec::with_capacity(sensitivities.position_ids().len());
    (0..n)
        .map(|j| {
            column.clear();
            column.extend(sensitivities.as_slice().chunks_exact(n).map(|row| row[j]));
            scaled_sum_parts(&column)
        })
        .collect()
}

/// Decompose the requested portfolio risk measure into factor and residual components.
///
/// `sensitivities` must already reflect any position sizing or weighting applied by the
/// upstream sensitivity engine: each row is aligned with
/// `sensitivities.position_ids()` and portfolio weights are not re-applied.
/// Portfolio exposures are the column sums of the matrix, and
/// Euler allocations are computed directly from those weighted exposures.
///
/// # Sign convention
///
/// `Variance` and `Volatility` are returned as non-negative numbers. `VaR` and
/// `ExpectedShortfall` follow the P&L sign convention: **losses are reported as
/// negative numbers**. A hedge can have a positive VaR or ES contribution
/// and a negative share. Shares are undefined at zero total risk.
///
/// # References
///
/// - `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
/// - `docs/REFERENCES.md#tasche-2008-capital-allocation`
///
/// # Arguments
///
/// * `sensitivities` - Weighted position-factor sensitivity matrix. A monetary
///   matrix must match the basis currency and the original shock coordinates.
///   The basis supplies any missing currency or units for external rows.
/// * `covariance` - Factor covariance matrix aligned to the same factor order.
/// * `measure` - Risk measure to decompose.
/// * `basis` - Reporting currency, horizon in years and exact ordered shock units
///   of the supplied sensitivity and covariance axes. No rescaling is applied.
///
/// # Returns
///
/// Factor and residual risk decomposition in the units implied by `measure`.
///
/// # Errors
///
/// Returns a validation error when factor axes or reporting currencies disagree, the
/// covariance matrix is not finite, symmetric and positive semi-definite,
/// or the requested measure cannot be evaluated.
pub fn decompose_factors(
    sensitivities: &SensitivityMatrix,
    covariance: &FactorCovarianceMatrix,
    measure: &RiskMeasure,
    basis: &FactorBasis,
) -> finstack_quant_core::Result<RiskDecomposition> {
    validate_factor_axes(sensitivities, covariance)?;
    measure.validate()?;
    let n = covariance.n_factors();
    basis.validate(n)?;
    if let Some(currency) = sensitivities.get_base_currency() {
        basis.validate_currency(currency)?;
    }
    if sensitivities
        .get_sensitivity_units()
        .is_some_and(|units| units != basis.sensitivity_units.as_slice())
    {
        return Err(finstack_quant_core::Error::Validation(
            "factor coordinates disagree with the sensitivity matrix's original shock units".into(),
        ));
    }
    covariance.validate_basis(basis.horizon_years, basis.covariance_units.iter().cloned())?;
    let exposures = portfolio_exposures(sensitivities)?;
    let quad = symmetric_quadratic_form_scaled(covariance.as_slice(), &exposures)?;
    let mut result = RiskDecomposition {
        basis: basis.clone(),
        position_ids: sensitivities.position_ids().to_vec(),
        systematic_variance: VarianceAmount::new(quad.variance_scaled()),
        residual_variance: 0.,
        residual_sources: None,
        total_risk: 0.,
        measure: *measure,
        factor_contributions: Vec::with_capacity(n),
        residual_risk: 0.,
        position_factor_contributions: Vec::with_capacity(sensitivities.as_slice().len()),
        position_residual_contributions: Vec::new(),
        unmodelled_risk: Vec::new(),
    };
    let mut products = Vec::with_capacity(n);
    for (j, id) in covariance.factor_ids().iter().enumerate() {
        let (allocation, q) = quad.allocation_scaled(j)?;
        products.push(q);
        result.factor_contributions.push(FactorContribution {
            factor_id: id.clone(),
            variance_contribution: VarianceAmount::new(allocation),
            variance_derivative: VarianceAmount::new(q.mul_scaled(ScaledFloat::new(2.))),
            absolute_risk: 0.,
            relative_risk: None,
            marginal_risk: None,
        });
    }
    for (id, row) in sensitivities
        .position_ids()
        .iter()
        .zip(sensitivities.as_slice().chunks_exact(n.max(1)))
    {
        for (j, &delta) in row.iter().enumerate() {
            result
                .position_factor_contributions
                .push(PositionFactorContribution {
                    position_id: id.clone(),
                    factor_id: covariance.factor_ids()[j].clone(),
                    variance_contribution: VarianceAmount::new(
                        products[j].mul_scaled(ScaledFloat::new(delta)),
                    ),
                    risk_contribution: 0.,
                });
        }
    }
    super::residual::transform(&mut result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{VarianceAmount, decompose_factors};
    use crate::SensitivityMatrix;
    use crate::{FactorCovarianceMatrix, FactorId, RiskMeasure};

    // Analytic controls, evaluated outside the suite. Rates and credit
    // have q = (5.5, 7.5), v = 925 and allocations (550, 375). Use
    // sqrt(925), NormalDist.inv_cdf(.99) and the normal density/tail ratio.
    // Retain the original 1e-10 algebra and 1e-6 tail allowances.
    use crate::FactorCoordinate::{CreditBp, RatesBp};
    fn basis(units: Vec<crate::FactorCoordinate>) -> crate::FactorBasis {
        crate::FactorBasis {
            reporting_currency: finstack_quant_core::currency::Currency::USD,
            horizon_years: 1.,
            sensitivity_units: units.clone(),
            covariance_units: units,
        }
    }

    type TestResult = finstack_quant_core::Result<()>;

    #[test]
    fn monetary_risk_rejects_relabelling_after_wire_and_raw_restore() -> TestResult {
        use finstack_quant_core::currency::Currency;
        // Two EUR per bp with variance 9 bp² gives 36 EUR². Substituting
        // USD would silently assume a unit FX rate.
        let wire = crate::SensitivityMatrixJson {
            base_currency: Currency::EUR,
            sensitivity_units: None,
            position_ids: vec!["bond".into()],
            factor_ids: vec![FactorId::new("rates")],
            data: vec![vec![2.]],
        };
        let matrix = SensitivityMatrix::try_from(wire)?;
        let raw = serde_json::to_string(&matrix).unwrap();
        let restored: SensitivityMatrix = serde_json::from_str(&raw).unwrap();
        let covariance = FactorCovarianceMatrix::new(vec![FactorId::new("rates")], vec![9.])?;
        let usd = basis(vec![RatesBp]);
        let eur = crate::FactorBasis {
            reporting_currency: Currency::EUR,
            ..usd.clone()
        };
        for input in [&matrix, &restored] {
            let err =
                decompose_factors(input, &covariance, &RiskMeasure::Variance, &usd).unwrap_err();
            assert!(err.to_string().contains("base_currency"));
            let result = decompose_factors(input, &covariance, &RiskMeasure::Variance, &eur)?;
            assert_eq!(result.basis.reporting_currency, Currency::EUR);
            assert_eq!(result.total_risk, 36.);
        }
        Ok(())
    }

    #[test]
    fn risk_rejects_inconsistent_coordinates_and_zero_horizon() -> TestResult {
        let (d, c) = test_setup()?;
        let mut mismatched = basis(vec![RatesBp, CreditBp]);
        mismatched.covariance_units[1] = RatesBp;
        assert!(decompose_factors(&d, &c, &RiskMeasure::Variance, &mismatched).is_err());
        let mut instantaneous = basis(vec![RatesBp, CreditBp]);
        instantaneous.horizon_years = 0.;
        assert!(decompose_factors(&d, &c, &RiskMeasure::Variance, &instantaneous).is_err());
        Ok(())
    }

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
                let mut sensitivities = SensitivityMatrix::zeros(vec!["position".into()], ids)?;
                sensitivities.set_delta(0, 0, 1.0)?;
                sensitivities.set_delta(0, 1, 1.0)?;
                let result = decompose_factors(
                    &sensitivities,
                    &covariance,
                    &RiskMeasure::Variance,
                    &basis(vec![RatesBp, RatesBp]),
                )?;
                assert!((result.total_risk - expected).abs() < 1e-9);
            }
        }
        Ok(())
    }

    fn test_setup() -> finstack_quant_core::Result<(SensitivityMatrix, FactorCovarianceMatrix)> {
        let mut sensitivities = SensitivityMatrix::zeros(
            vec!["pos-A".into(), "pos-B".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        )?;
        sensitivities.set_delta(0, 0, 100.0)?;
        sensitivities.set_delta(0, 1, 0.0)?;
        sensitivities.set_delta(1, 0, 0.0)?;
        sensitivities.set_delta(1, 1, 50.0)?;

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
            decompose_factors(
                &sensitivities,
                &covariance,
                &measure,
                &basis(vec![RatesBp, CreditBp]),
            )?;
        }
        let bad = RiskMeasure::VaR { confidence: 1.5 };
        assert!(
            decompose_factors(
                &sensitivities,
                &covariance,
                &bad,
                &basis(vec![RatesBp, CreditBp])
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn test_parametric_nan_sensitivity_errors_instead_of_zero_risk() -> TestResult {
        let (mut sensitivities, covariance) = test_setup()?;
        let result = sensitivities.set_delta(0, 1, f64::NAN);

        let Err(error) = result else {
            return Err(finstack_quant_core::Error::Validation(
                "NaN sensitivity must produce an error, not zero risk".to_string(),
            ));
        };
        let message = error.to_string();
        assert!(message.contains("pos-A"), "error names position: {message}");
        assert!(message.contains("Credit"), "error names factor: {message}");
        let unchanged = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp, CreditBp]),
        )?;
        assert!((unchanged.total_risk - 30.4138126514911).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn test_parametric_variance_decomposition_uses_weighted_sensitivities_directly() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Variance,
            &basis(vec![RatesBp, CreditBp]),
        )?;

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
        assert!((rates.relative_risk.unwrap() - (0.5945945945945946)).abs() < 1e-10);
        assert!((credit.relative_risk.unwrap() - (0.40540540540540543)).abs() < 1e-10);
        assert!((rates.marginal_risk.unwrap() - 11.0).abs() < 1e-10);
        assert!((credit.marginal_risk.unwrap() - 15.0).abs() < 1e-10);
        assert!((result.residual_risk).abs() < 1e-12);

        // The two shares are 22/37 and 15/37. The production validator
        // checks closure, and these two bounds imply total error below 1e-12.
        result.validate()?;
        assert!((rates.relative_risk.unwrap() - 0.5945945945945946).abs() < 4.9e-13);
        assert!((credit.relative_risk.unwrap() - 0.40540540540540543).abs() < 4.9e-13);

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
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp, CreditBp]),
        )?;

        assert!((result.total_risk - 30.4138126514911).abs() < 1e-10);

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

        assert!((rates.absolute_risk - 18.0838886035893).abs() < 1e-10);
        assert!((credit.absolute_risk - 12.329924047901796).abs() < 1e-10);
        assert!((rates.marginal_risk.unwrap() - 0.18083888603589302).abs() < 1e-10);
        assert!((credit.marginal_risk.unwrap() - 0.24659848095803594).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn test_parametric_var_decomposition_uses_validated_confidence_scaling() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::VaR { confidence: 0.99 },
            &basis(vec![RatesBp, CreditBp]),
        )?;

        let expected_var = -70.75310840327275;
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
        assert!((rates.absolute_risk - (-42.06941580735136)).abs() < 1e-6);
        assert!(rates.absolute_risk < 0.0);
        // Relative share is preserved as a non-negative fraction because total
        // and component share the same sign.
        assert!((rates.relative_risk.unwrap() - (0.5945945945945946)).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn test_parametric_expected_shortfall_scales_component_variance() -> TestResult {
        let (sensitivities, covariance) = test_setup()?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::ExpectedShortfall { confidence: 0.99 },
            &basis(vec![RatesBp, CreditBp]),
        )?;

        // ES is reported as a negative loss.
        assert!((result.total_risk - (-81.05932597368732)).abs() < 1e-6);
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
        assert!((rates.absolute_risk - (-48.1974370654357)).abs() < 1e-6);
        assert!(rates.absolute_risk < 0.0);

        Ok(())
    }

    #[test]
    fn test_parametric_zero_risk_portfolio_leaves_shares_and_transformed_marginals_undefined()
    -> TestResult {
        let sensitivities = SensitivityMatrix::zeros(
            vec!["cash".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        )?;
        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
            vec![0.04, 0.0, 0.0, 0.09],
        )?;
        let var_res = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Variance,
            &basis(vec![RatesBp, CreditBp]),
        )?;
        assert_eq!(var_res.total_risk, 0.0);
        for contribution in &var_res.factor_contributions {
            assert_eq!(contribution.absolute_risk, 0.0);
            assert_eq!(contribution.relative_risk, None);
            assert_eq!(contribution.marginal_risk, Some(0.0));
        }

        let vol_res = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp, CreditBp]),
        )?;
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
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Variance,
            &basis(vec![RatesBp, CreditBp]),
        );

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
        let sensitivities = SensitivityMatrix::zeros(vec!["cash".into()], vec![])?;
        let covariance = FactorCovarianceMatrix::new(vec![], vec![])?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Variance,
            &basis(vec![]),
        )?;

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
        )?;
        sensitivities.set_delta(0, 0, 10.0)?;
        sensitivities.set_delta(0, 1, 10.0)?;

        // Rates and Duplicate are perfectly correlated with the same variance.
        let covariance = FactorCovarianceMatrix::new(
            vec![FactorId::new("Rates"), FactorId::new("Duplicate")],
            vec![0.04, 0.04, 0.04, 0.04],
        )?;
        let result = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Variance,
            &basis(vec![RatesBp, RatesBp]),
        )?;

        // Portfolio variance = (10+10)^2 * 0.04 = 16.0.
        assert!((result.total_risk - 16.0).abs() < 1e-10);

        Ok(())
    }

    #[test]
    fn nested_cancellation_preserves_the_smallest_holding() -> TestResult {
        // Two nested pairs ±2^60 and ±1 surround an exposure of 2^-60.
        // A single compensation term loses it. The variance is 2^-120.
        let ids = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(ids.clone(), vec![1.])?;
        let matrix = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into(), "C".into(), "D".into(), "E".into()],
            ids,
            vec![
                vec![1.152921504606847e18],
                vec![1.],
                vec![8.673617379884035e-19],
                vec![-1.],
                vec![-1.152921504606847e18],
            ],
        )?;
        let vol = decompose_factors(
            &matrix,
            &covariance,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp]),
        )?;
        assert_eq!(vol.total_risk, 8.673617379884035e-19);
        assert_eq!(vol.systematic_variance.as_f64(), Some(7.52316384526264e-37));
        assert_eq!(
            vol.position_factor_contributions[2].risk_contribution,
            8.673617379884035e-19
        );
        Ok(())
    }

    #[test]
    fn volatility_survives_an_unrepresentable_exposure_sum() -> TestResult {
        // Two 2^1023 deltas and covariance 2^-1022 give q = 4, variance
        // 2^1026, volatility 2^513 and marginal 2^-511. All representable
        // quantities are powers of two, so rounding allowances are unnecessary.
        let ids = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(ids.clone(), vec![f64::MIN_POSITIVE])?;
        let matrix = SensitivityMatrix::from_rows(
            vec!["Long1".into(), "Long2".into()],
            ids,
            vec![vec![8.98846567431158e307], vec![8.98846567431158e307]],
        )?;
        let basis = basis(vec![RatesBp]);
        let vol = decompose_factors(&matrix, &covariance, &RiskMeasure::Volatility, &basis)?;
        assert_eq!(vol.total_risk, 2.6815615859885194e154);
        assert_eq!(
            vol.systematic_variance,
            VarianceAmount::Scaled {
                significand: 0.5,
                exponent: 1027
            }
        );
        assert_eq!(
            vol.factor_contributions[0].marginal_risk,
            Some(1.4916681462400413e-154)
        );
        assert_eq!(
            vol.factor_contributions[0].variance_derivative,
            VarianceAmount::Finite(8.)
        );
        assert_eq!(vol.position_factor_contributions.len(), 2);
        for row in vol.position_factor_contributions {
            assert_eq!(row.risk_contribution, 1.3407807929942597e154);
        }
        assert!(decompose_factors(&matrix, &covariance, &RiskMeasure::Variance, &basis).is_err());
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
            let mut sens = SensitivityMatrix::zeros(vec!["P".into()], ids.clone())?;
            for (j, &v) in b.iter().enumerate() {
                sens.set_delta(0, j, v)?;
            }
            let vol = decompose_factors(
                &sens,
                &ones,
                &RiskMeasure::Volatility,
                &basis(vec![RatesBp; 3]),
            )?;
            assert!((vol.total_risk - 1.0).abs() < 1e-14);
            // A pair of offsetting risks cannot justify changing the smaller
            // allocation and its table row while leaving total risk at one.
            let mut edited = vol;
            let j = b.iter().position(|v| *v == 1.).unwrap();
            let row = &mut edited.factor_contributions[j];
            row.variance_contribution = VarianceAmount::Finite(100.);
            row.absolute_risk = 100.;
            row.relative_risk = Some(100.);
            edited.position_factor_contributions[j].variance_contribution =
                VarianceAmount::Finite(100.);
            edited.position_factor_contributions[j].risk_contribution = 100.;
            assert!(edited.validate().is_err());
            let var95 = decompose_factors(
                &sens,
                &ones,
                &RiskMeasure::var(0.95)?,
                &basis(vec![RatesBp; 3]),
            )?;
            assert!((var95.total_risk - (-1.6448536269514724)).abs() < 1e-12);
            let es95 = decompose_factors(
                &sens,
                &ones,
                &RiskMeasure::expected_shortfall(0.95)?,
                &basis(vec![RatesBp; 3]),
            )?;
            assert!((es95.total_risk - (-2.062712807507425)).abs() < 1e-12);
        }

        // 2. Recover volatility 1e-200 when requested alone.
        let single_id = vec![FactorId::new("F")];
        let unit_cov = FactorCovarianceMatrix::new(single_id.clone(), vec![1.0])?;
        let mut tiny_sens = SensitivityMatrix::zeros(vec!["P".into()], single_id)?;
        tiny_sens.set_delta(0, 0, 1.0e-200)?;
        let tiny_vol = decompose_factors(
            &tiny_sens,
            &unit_cov,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp]),
        )?;
        assert_eq!(tiny_vol.total_risk, 1.0e-200);
        assert!(
            decompose_factors(
                &tiny_sens,
                &unit_cov,
                &RiskMeasure::Variance,
                &basis(vec![RatesBp])
            )
            .is_err()
        );

        // 3. Signed allocations +2.4 and -0.6 sum to 1.8 for [2, -1] with 0.8 correlation.
        let pair_ids = vec![FactorId::new("F1"), FactorId::new("F2")];
        let pair_cov = FactorCovarianceMatrix::new(pair_ids.clone(), vec![1.0, 0.8, 0.8, 1.0])?;
        let mut pair_sens = SensitivityMatrix::zeros(vec!["P".into()], pair_ids)?;
        pair_sens.set_delta(0, 0, 2.0)?;
        pair_sens.set_delta(0, 1, -1.0)?;
        let pair_var = decompose_factors(
            &pair_sens,
            &pair_cov,
            &RiskMeasure::Variance,
            &basis(vec![RatesBp; 2]),
        )?;
        assert!((pair_var.total_risk - 1.8).abs() < 1e-14);
        assert!((pair_var.factor_contributions[0].absolute_risk - 2.4).abs() < 1e-14);
        assert!((pair_var.factor_contributions[1].absolute_risk - (-0.6)).abs() < 1e-14);
        assert!((pair_var.factor_contributions[0].marginal_risk.unwrap() - 2.4).abs() < 1e-14);
        assert!((pair_var.factor_contributions[1].marginal_risk.unwrap() - 1.2).abs() < 1e-14);

        // Independent 70-digit central differences for sqrt(1.8 + d h + h²),
        // with d = 2.4 or 1.2 and h = ±1e-6. Truncation versus the analytical
        // derivative is below 1.1e-13 for both coordinates.
        let vol = decompose_factors(
            &pair_sens,
            &pair_cov,
            &RiskMeasure::Volatility,
            &basis(vec![RatesBp; 2]),
        )?;
        assert!(
            (vol.factor_contributions[0].marginal_risk.unwrap() - 0.8944271909998662).abs()
                < 1.2e-13
        );
        assert!(
            (vol.factor_contributions[1].marginal_risk.unwrap() - 0.44721359549985855).abs()
                < 1.2e-13
        );
        assert!(
            (vol.factor_contributions[1].relative_risk.unwrap() + 0.3333333333333333).abs() < 1e-14
        );

        Ok(())
    }
}
