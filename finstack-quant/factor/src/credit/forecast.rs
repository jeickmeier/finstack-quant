//! Flat variance forecasts for the calibrated annual covariance and issuer residuals.

use crate::credit::hierarchy::CreditFactorModel;
use crate::{FactorCovarianceMatrix, FactorModelConfig, MatchingConfig, RiskMeasure};
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::types::IssuerId;
use finstack_quant_core::validation::validate_f64_non_negative;
use finstack_quant_core::{Error, Result};

/// Borrow a calibrated credit factor model for forecasts in fractional years.
pub struct FactorCovarianceForecast<'a> {
    model: &'a CreditFactorModel,
}

impl<'a> FactorCovarianceForecast<'a> {
    /// Wrap a calibrated credit factor model for volatility forecasting.
    ///
    /// # Arguments
    ///
    /// * `model` - Annual calibration whose covariance estimator and issuer
    ///   variance estimates are preserved when scaling horizons.
    #[must_use]
    pub fn new(model: &'a CreditFactorModel) -> Self {
        Self { model }
    }

    /// Scale the calibrated covariance, retaining ridge and shrinkage adjustments.
    /// Sample and EWMA forecasts both use a flat variance rate.
    ///
    /// # Arguments
    ///
    /// * `years` - Finite nonnegative year fraction. Ten business days on a
    ///   252-day basis uses `10.0 / 252.0`.
    ///
    /// # Errors
    ///
    /// Rejects invalid horizons, nonannual calibration, mismatched factor axes
    /// and invalid or nonfinite scaled covariance.
    pub fn covariance_at(&self, years: f64) -> Result<FactorCovarianceMatrix> {
        validate_f64_non_negative(years, "forecast years")?;
        self.model.validate()?;
        let covariance = &self.model.config.covariance;
        let horizon = ScaledFloat::new(years);
        let data = covariance
            .as_slice()
            .iter()
            .map(|&v| ScaledFloat::new(v).mul_scaled(horizon).checked_value())
            .collect::<Result<Vec<_>>>()?;
        FactorCovarianceMatrix::from_model(&self.model.config.factors, data, years)
    }

    /// Return the issuer's residual spread standard deviation in basis points.
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Issuer with a calibrated annual residual variance in bp².
    /// * `years` - Finite nonnegative year fraction applied to variance before
    ///   taking its square root.
    ///
    /// # Errors
    ///
    /// Rejects missing issuer state, invalid horizons and invalid annual or
    /// unrepresentable volatility, including malformed issuer state at zero years.
    pub fn idiosyncratic_vol(&self, issuer_id: &IssuerId, years: f64) -> Result<f64> {
        validate_f64_non_negative(years, "forecast years")?;
        self.model.validate()?;
        self.issuer_variance(issuer_id, years)?
            .sqrt()?
            .checked_value()
    }

    fn issuer_variance(&self, issuer_id: &IssuerId, years: f64) -> Result<ScaledFloat> {
        Ok(
            ScaledFloat::new(self.model.annual_issuer_variance(issuer_id)?)
                .mul_scaled(ScaledFloat::new(years)),
        )
    }

    /// Build a validated portfolio configuration for the requested horizon.
    ///
    /// Systematic covariance is already scaled. Matching rows retain annual
    /// issuer volatilities and carry the horizon for portfolio residual risk.
    ///
    /// # Arguments
    ///
    /// * `years` - Finite nonnegative year fraction for both variance components.
    /// * `risk_measure` - Measure applied after combining the two components.
    ///
    /// # Errors
    ///
    /// Rejects an invalid calibration or risk measure, missing or inconsistent
    /// issuer state, or a horizon that cannot produce finite variances.
    pub fn factor_model_at(
        &self,
        years: f64,
        risk_measure: RiskMeasure,
    ) -> Result<FactorModelConfig> {
        let covariance = self.covariance_at(years)?;
        let mut config = self.model.config.clone();
        let MatchingConfig::CreditHierarchical(credit) = &mut config.matching else {
            return Err(Error::Validation(
                "credit forecast requires a calibrated credit hierarchy".into(),
            ));
        };
        for row in &credit.issuer_betas {
            let stored = self
                .issuer_variance(&row.issuer_id, years)?
                .checked_value()?;
            if stored.to_bits() != row.residual_variance(years)?.to_bits() {
                return Err(Error::Validation(format!(
                    "issuer {} forecast disagrees with matching variance",
                    row.issuer_id
                )));
            }
        }
        credit.horizon_years = years;
        config.horizon_years = years;
        config.covariance = covariance;
        config.risk_measure = risk_measure;
        config.validate()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credit::calibration::{BucketWeighting, PanelFrequency, PanelSpace};
    use crate::credit::hierarchy::{
        CreditCalibrationDiagnostics, CreditFactorModelSchema, CreditHierarchySpec, DateRange,
        FactorCorrelationMatrix, GenericFactorSpec, HierarchyDimension, IssuerBetaPolicy,
        LevelsAtAnchor, VolModel, VolState,
    };
    use crate::matching::MatchingConfig;
    use crate::{FactorDefinition, FactorId, FactorType, MarketMapping};
    use finstack_quant_core::dates::create_date;
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::types::CurveId;
    use std::collections::BTreeMap;
    use time::Month;

    fn fixture_model() -> CreditFactorModel {
        let rates = FactorId::new("Rates");
        let credit = FactorId::new("Credit");
        let factors = vec![
            FactorDefinition {
                id: rates.clone(),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: credit.clone(),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("CDX-IG")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ];
        let static_correlation = FactorCorrelationMatrix::new(
            vec![rates.clone(), credit.clone()],
            vec![vec![Some(1.0), Some(0.5)], vec![Some(0.5), Some(1.0)]],
        )
        .expect("valid correlation fixture");
        let covariance = FactorCovarianceMatrix::new(
            vec![rates.clone(), credit.clone()],
            vec![0.04, 0.02, 0.02, 0.04],
        )
        .expect("valid covariance fixture");
        let mut factor_vols = BTreeMap::new();
        factor_vols.insert(rates, VolModel::Sample { variance: 0.04 });
        factor_vols.insert(credit, VolModel::Sample { variance: 0.04 });

        CreditFactorModel::try_from(crate::credit::hierarchy::CreditModelData {
            schema: CreditFactorModelSchema::CURRENT,
            source: crate::credit::hierarchy::CreditModelSource::Supplied,
            as_of: create_date(2024, Month::March, 29).expect("valid date"),
            calibration_window: DateRange {
                start: create_date(2022, Month::March, 29).expect("valid date"),
                end: create_date(2024, Month::March, 29).expect("valid date"),
            },
            policy: IssuerBetaPolicy::GloballyOff,
            generic_factor: GenericFactorSpec {
                name: "CDX IG 5Y".to_owned(),
                series_id: "cdx.ig.5y".to_owned(),
            },
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating, HierarchyDimension::Sector],
            },
            panel_frequency: PanelFrequency::Monthly,
            use_returns_or_levels: PanelSpace::Returns,
            bucket_weighting: BucketWeighting::Equal,
            config: FactorModelConfig {
                horizon_years: 1.0,
                factors,
                covariance,
                matching: MatchingConfig::MappingTable(vec![]),

                risk_measure: RiskMeasure::Variance,
                bump_config: None,
                unmatched_policy: None,
            },
            issuer_betas: vec![],
            anchor_state: LevelsAtAnchor {
                pc: 0.0,
                by_level: vec![],
            },
            static_correlation,
            vol_state: VolState {
                factors: factor_vols,
                idiosyncratic: BTreeMap::new(),
            },
            factor_histories: None,
            diagnostics: CreditCalibrationDiagnostics {
                mode_counts: BTreeMap::new(),
                bucket_sizes_per_level: vec![],
                fold_ups: vec![],
                r_squared_histogram: None,
                tag_taxonomy: BTreeMap::new(),
                covariance: None,
            },
        })
        .expect("valid supplied credit model")
    }

    #[test]
    fn supplied_covariance_without_credit_matching_still_requires_an_annual_basis() {
        let mut model = fixture_model();
        model.config.horizon_years = 0.5;
        let error = FactorCovarianceForecast::new(&model)
            .covariance_at(0.25)
            .unwrap_err();
        assert!(error.to_string().contains("annual calibration"));
    }

    #[test]
    fn supplied_static_correlation_must_equal_annual_covariance_correlation() {
        // Equal annual variances of 0.04 and covariance 0.02 give exactly 0.5.
        // A different symmetric PSD correlation should fail at the financial handoff.
        let mut model = fixture_model();
        model.static_correlation.data[0][1] = Some(0.5000000001);
        model.static_correlation.data[1][0] = Some(0.5000000001);
        let error = FactorCovarianceForecast::new(&model)
            .covariance_at(1.0)
            .unwrap_err();
        assert!(error.to_string().contains("static_correlation"));
    }

    #[test]
    fn covariance_forecast_is_psd_and_scales_by_horizon() {
        let model = fixture_model();
        let forecast = FactorCovarianceForecast::new(&model);
        let one = forecast.covariance_at(1.0).expect("annual covariance");
        let four = forecast.covariance_at(4.0).expect("four-year covariance");

        for (actual, expected) in one.as_slice().iter().zip([0.04, 0.02, 0.02, 0.04]) {
            assert!((actual - expected).abs() < 1e-12);
        }
        assert_eq!(one.as_slice().len(), 4);
        assert_eq!(four.as_slice().len(), 4);
        for (actual, expected) in four.as_slice().iter().zip([0.16, 0.08, 0.08, 0.16]) {
            assert!((actual - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn covariance_forecast_preserves_calibrated_ridge_and_ledoit_wolf()
    -> finstack_quant_core::Result<()> {
        use crate::credit::calibration::{
            CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
            GenericFactorSeries, HistoryPanel, IssuerTagPanel,
        };
        use crate::credit::hierarchy::IssuerTags;

        let dates = vec![
            create_date(2024, Month::January, 28)?,
            create_date(2024, Month::February, 28)?,
            create_date(2024, Month::March, 28)?,
            create_date(2024, Month::April, 28)?,
        ];
        let issuer = IssuerId::new("A");
        for (strategy, values, expected) in [
            (
                CovarianceStrategy::Ridge { alpha: 4.0 },
                vec![0.01; 4],
                [0., 1., 4., 8.],
            ),
            (
                CovarianceStrategy::LedoitWolf,
                vec![0.01, 0.011, 0.013, 0.013],
                [0., 200., 800., 1600.],
            ),
        ] {
            let model = CreditCalibrator::new(CreditCalibrationConfig {
                covariance_strategy: strategy,
                bucket_weighting: BucketWeighting::Equal,
                ..crate::credit::calibration::monthly_config()
            })
            .calibrate(CreditCalibrationInputs {
                history_panel: HistoryPanel {
                    observation_cut: "close".into(),
                    dates: dates.clone(),
                    spreads: BTreeMap::from([(
                        issuer.clone(),
                        values.iter().copied().map(Some).collect(),
                    )]),
                },
                issuer_tags: IssuerTagPanel {
                    tags: BTreeMap::from([(issuer.clone(), IssuerTags(BTreeMap::new()))]),
                },
                generic_factor: GenericFactorSeries {
                    observation_cut: "close".into(),
                    spec: GenericFactorSpec {
                        name: "PC".into(),
                        series_id: "PC".into(),
                    },
                    values: values.clone(),
                },
                as_of: dates[3],
                as_of_spreads: BTreeMap::from([(issuer.clone(), values[3])]),
                idiosyncratic_overrides: BTreeMap::new(),
                spread_durations: BTreeMap::new(),
            })?;
            let forecast = FactorCovarianceForecast::new(&model);
            assert!((model.config.covariance.variance_at(0)? - expected[2]).abs() < 1e-10);
            for (years, reference) in [0.0, 0.25, 1.0, 2.0].into_iter().zip(expected) {
                assert!((forecast.covariance_at(years)?.variance_at(0)? - reference).abs() < 1e-10);
            }
        }
        Ok(())
    }

    #[test]
    fn zero_covariance_does_not_mask_an_invalid_horizon() {
        let mut model = fixture_model();
        model.config.covariance = FactorCovarianceMatrix::new(
            model.config.covariance.factor_ids().to_vec(),
            vec![0.0; 4],
        )
        .unwrap();
        for years in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(
                FactorCovarianceForecast::new(&model)
                    .covariance_at(years)
                    .is_err()
            );
        }
    }

    fn issuer_fixture(decimal_vol: f64) -> (CreditFactorModel, IssuerId) {
        use crate::credit::{calibration::CreditCalibrator, hierarchy::CreditModelSource};
        let model: CreditFactorModel = serde_json::from_str(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let issuer = model.issuer_betas[0].issuer_id.clone();
        let CreditModelSource::CalibratedV1 {
            config, mut inputs, ..
        } = model.source.clone()
        else {
            unreachable!("canonical calibration")
        };
        inputs
            .idiosyncratic_overrides
            .insert(issuer.clone(), decimal_vol);
        let model = CreditCalibrator::new(*config).calibrate(*inputs).unwrap();
        (model, issuer)
    }

    #[test]
    fn annual_and_forecast_covariance_reject_relabelling() -> Result<()> {
        use crate::{FactorBasis, FactorCoordinate, SensitivityMatrix, risk::decompose_factors};
        use finstack_quant_core::currency::Currency;

        let model = CreditFactorModel::from_json(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))?;
        let annual = &model.config.covariance;
        let forecast = FactorCovarianceForecast::new(&model);
        let mut quarter = forecast.factor_model_at(0.25, RiskMeasure::Variance)?;
        let matrix: FactorCovarianceMatrix =
            serde_json::from_str(&serde_json::to_string(&quarter.covariance).unwrap()).unwrap();
        let origin = matrix.get_origin().unwrap();
        assert_eq!(origin.horizon_years, 0.25);
        assert_eq!(origin.covariance_units, vec![FactorCoordinate::CreditBp; 9]);
        assert_eq!(annual.get_origin().unwrap().horizon_years, 1.0);
        let holdings = SensitivityMatrix::from_rows(
            vec!["GENERIC".into()],
            annual.factor_ids().to_vec(),
            vec![vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]],
        )?;
        let mut basis = FactorBasis::from_definitions(&quarter.factors, Currency::USD, 0.25);
        // One USD/bp of generic risk. Exact rational arithmetic on the 23
        // monthly bp changes gives three times their sample variance of
        // 465242732342043175075979197839 / 1265000000000000000000000000000
        // USD² over a quarter. Allow 1e-13 USD² for binary decimal-to-bp
        // conversion and differencing before the sample variance.
        let actual = decompose_factors(&holdings, &matrix, &RiskMeasure::Variance, &basis)?;
        assert!((actual.total_risk - 0.36778081608066654).abs() < 1e-13);
        assert!(decompose_factors(&holdings, annual, &RiskMeasure::Variance, &basis).is_err());
        basis.horizon_years = 1.0;
        assert!(decompose_factors(&holdings, &matrix, &RiskMeasure::Variance, &basis).is_err());
        basis.horizon_years = 0.25;
        basis.covariance_units[0] = FactorCoordinate::HazardBp;
        basis.sensitivity_units[0] = FactorCoordinate::HazardBp;
        assert!(decompose_factors(&holdings, &matrix, &RiskMeasure::Variance, &basis).is_err());

        quarter.covariance = annual.clone();
        assert!(
            quarter
                .validate()
                .unwrap_err()
                .to_string()
                .contains("covariance origin")
        );
        assert!(
            serde_json::from_value::<FactorModelConfig>(serde_json::to_value(&quarter).unwrap())
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn calibrated_covariance_requires_complete_origin_on_restore() {
        let canonical = include_str!("../../tests/data/canonical/credit_factor_model.json");
        let mut doc: serde_json::Value = serde_json::from_str(canonical).unwrap();
        doc["config"]["covariance"]["origin"]["covariance_units"] =
            serde_json::json!(["credit_bp"]);
        assert!(
            serde_json::from_value::<FactorCovarianceMatrix>(doc["config"]["covariance"].clone())
                .is_err()
        );
        doc["config"]["covariance"]
            .as_object_mut()
            .unwrap()
            .remove("origin");
        assert!(CreditFactorModel::from_json(&doc.to_string()).is_err());
    }

    #[test]
    fn idiosyncratic_forecast_uses_issuer_state() {
        let (model, issuer) = issuer_fixture(0.00003);
        let forecast = FactorCovarianceForecast::new(&model);

        let vol = forecast
            .idiosyncratic_vol(&issuer, 4.0)
            .expect("issuer forecast");
        assert!((vol - 0.6).abs() < 1e-12);
        assert!(
            forecast
                .idiosyncratic_vol(&IssuerId::new("MISSING"), 1.0)
                .is_err()
        );
    }

    /// Independent annual-volatility controls. Four years doubles the
    /// 1e154 bp standard deviation. A 1e-16 year horizon scales 1e-154 bp
    /// by 1e-8. Only the intermediate variances are outside binary64.
    #[test]
    fn idiosyncratic_forecast_retains_scale_through_the_root() {
        for (decimal_vol, years, expected, tolerance) in
            [(1e150, 4.0, 2e154, 4e138), (1e-158, 1e-16, 1e-162, 4e-178)]
        {
            let (model, issuer) = issuer_fixture(decimal_vol);
            let forecast = FactorCovarianceForecast::new(&model);
            let actual = forecast.idiosyncratic_vol(&issuer, years).unwrap();
            assert!((actual - expected).abs() <= tolerance);
        }
    }

    #[test]
    fn forecast_and_matching_scale_the_stored_subnormal_annual_variance() -> Result<()> {
        // In units u = 2^-1074, the squared 2.5e-162 bp volatility is
        // approximately 1.265u. Stored annual variance is therefore 1u.
        // Four years gives 4u and sqrt(4u) = 2^-536 bp. Scaling the
        // unrounded square would instead publish 5u in matching.
        let (model, issuer) = issuer_fixture(2.5e-166);
        assert_eq!(model.annual_issuer_variance(&issuer)?.to_bits(), 1);
        let forecast = FactorCovarianceForecast::new(&model);
        assert_eq!(
            forecast.idiosyncratic_vol(&issuer, 4.)?,
            4.445517498970155e-162
        );
        let config = forecast.factor_model_at(4., RiskMeasure::Variance)?;
        let matching = config.matching.credit_configs()[0];
        let row = &matching.issuer_betas[0];
        assert_eq!(row.issuer_id, issuer);
        assert_eq!(row.residual_variance(matching.horizon_years)?.to_bits(), 4);
        Ok(())
    }

    #[test]
    fn inconsistent_issuer_state_is_rejected_on_restore_and_forecast() {
        let mut model: CreditFactorModel = serde_json::from_str(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let issuer = model.issuer_betas[0].issuer_id.clone();
        model.vol_state.idiosyncratic.insert(
            issuer.clone(),
            VolModel::Sample {
                variance: 999_999.0,
            },
        );
        assert!(model.to_json().is_err());
        let bad_json = serde_json::to_string(&*model).unwrap();
        assert!(CreditFactorModel::from_json(&bad_json).is_err());
        assert!(serde_json::from_str::<CreditFactorModel>(&bad_json).is_err());
        let forecast = FactorCovarianceForecast::new(&model);
        assert!(forecast.idiosyncratic_vol(&issuer, 1.0).is_err());
        assert!(
            forecast
                .factor_model_at(1.0, RiskMeasure::Variance)
                .is_err()
        );
    }

    #[test]
    fn annual_source_is_required_for_both_forecasts_and_restoration() {
        let mut model: CreditFactorModel = serde_json::from_str(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let MatchingConfig::CreditHierarchical(credit) = &mut model.config.matching else {
            unreachable!("canonical credit config")
        };
        credit.horizon_years = 0.25;
        let issuer = &model.issuer_betas[0].issuer_id;
        let forecast = FactorCovarianceForecast::new(&model);
        assert!(forecast.idiosyncratic_vol(issuer, 1.0).is_err());
        assert!(forecast.covariance_at(1.0).is_err());
        assert!(model.to_json().is_err());
        assert!(CreditFactorModel::from_json(&serde_json::to_string(&*model).unwrap()).is_err());
    }

    #[test]
    fn portfolio_config_requires_a_single_finite_credit_horizon() {
        let model: CreditFactorModel = serde_json::from_str(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let mut config = model.config.clone();
        let MatchingConfig::CreditHierarchical(mut credit) = config.matching else {
            unreachable!("canonical credit config")
        };
        // A zero horizon with the fixture's nonzero annual covariance is inconsistent.
        for years in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            credit.horizon_years = years;
            config.matching = MatchingConfig::CreditHierarchical(credit.clone());
            assert!(
                config
                    .validate()
                    .unwrap_err()
                    .to_string()
                    .contains("horizon_years")
            );
        }
        credit.horizon_years = 1.0;
        let mut other = credit.clone();
        other.issuer_betas.clear();
        other.horizon_years = 0.25;
        config.matching = MatchingConfig::Cascade(vec![
            MatchingConfig::CreditHierarchical(credit),
            MatchingConfig::CreditHierarchical(other),
        ]);
        assert!(
            config
                .validate()
                .unwrap_err()
                .to_string()
                .contains("horizon_years")
        );
    }

    #[test]
    fn factor_model_at_preserves_annual_issuer_data_and_carries_horizon() -> Result<()> {
        let (mut model, issuer) = issuer_fixture(0.001);
        let forecast = FactorCovarianceForecast::new(&model);
        // Independent time scaling of the canonical generic variance and
        // 10 bp annual issuer volatility. ACT/252 for the ten-day point.
        for (years, generic_variance, issuer_vol) in [
            (0.0, 0.0, 0.0),
            (0.03968253968253968, 0.05837790731439129, 1.9920476822239894),
            (0.25, 0.36778081608066515, 5.0),
            (1.0, 1.4711232643226606, 10.0),
        ] {
            let config = forecast.factor_model_at(years, RiskMeasure::Variance)?;
            let matching = config.matching.credit_configs()[0];
            assert_eq!(matching.horizon_years, years);
            assert_eq!(config.horizon_years, years);
            assert_eq!(matching.issuer_betas[0].adder_vol_annualized, 10.0);
            assert_eq!(config.covariance.variance_at(0)?, generic_variance);
            assert!((forecast.idiosyncratic_vol(&issuer, years)? - issuer_vol).abs() < 1e-12);
        }
        assert!(
            forecast
                .factor_model_at(1.0, RiskMeasure::VaR { confidence: 1.0 })
                .is_err()
        );
        model.vol_state.idiosyncratic.remove(&issuer);
        assert!(
            FactorCovarianceForecast::new(&model)
                .factor_model_at(0.0, RiskMeasure::Variance)
                .is_err()
        );
        for variance in [-1.0, 99.0, f64::INFINITY] {
            model
                .vol_state
                .idiosyncratic
                .insert(issuer.clone(), VolModel::Sample { variance });
            assert!(
                FactorCovarianceForecast::new(&model)
                    .factor_model_at(0.0, RiskMeasure::Variance)
                    .is_err()
            );
        }
        Ok(())
    }
}
