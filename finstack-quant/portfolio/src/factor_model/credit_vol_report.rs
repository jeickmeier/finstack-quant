//! Portfolio reporting adapters for credit factor-risk decompositions.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};
use crate::types::PositionId;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::summation::{NeumaierAccumulator, scaled_sum};
use finstack_quant_core::{
    Error as CoreError, Result as CoreResult, validation::validate_f64_non_negative,
};
use finstack_quant_factor::CREDIT_GENERIC_FACTOR_ID;
use finstack_quant_factor::RiskMeasure;
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, dimension_key, valid_segment};
use finstack_quant_factor::risk::{
    ResidualContributionSource, RiskDecomposition, verify_net_conservation,
};

finstack_quant_core::wire_fields! {
    /// Aggregated credit risk grouped by hierarchy level.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct CreditVolReport {
        /// Currency of the monetary risk, squared for variance.
        pub reporting_currency: Currency,
        /// Common covariance and residual forecast horizon, in years.
        pub horizon_years: f64,
        /// Total risk under the selected measure.
        pub total: f64,
        /// Risk measure used by the underlying decomposition.
        pub measure: RiskMeasure,
        /// Contribution from the generic credit factor.
        pub generic: f64,
        /// Per-hierarchy-level rollups.
        pub by_level: Vec<LevelVolContribution>,
        /// Portfolio idiosyncratic contribution.
        pub idiosyncratic_total: f64,
        /// Position-level breakdown; `None` unless requested.
        pub by_position: Option<Vec<PositionVolContribution>>,
    }

    #[serde(remote = "CreditVolReport", deny_unknown_fields)]
    struct CreditVolReportWire;
}

finstack_quant_core::checked_wire!(
    CreditVolReport,
    CreditVolReportWire,
    CreditVolReport::validate
);

finstack_quant_core::wire_fields! {
    /// Aggregated risk contribution for one hierarchy level.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct LevelVolContribution {
        /// Hierarchy level name: the level's dimension key (`"rating"`,
        /// `"region"`, `"sector"` or a custom dimension's own key), matching
        /// `CreditFactorModel::level_names` and the issuer-tag keys.
        pub level_name: String,
        /// Total contribution across the level's buckets.
        pub total: f64,
        /// Contributions keyed by canonical bucket path.
        pub by_bucket: BTreeMap<String, f64>,
    }

    #[serde(remote = "LevelVolContribution", deny_unknown_fields)]
    struct LevelVolContributionWire;
}

finstack_quant_core::checked_wire!(
    LevelVolContribution,
    LevelVolContributionWire,
    LevelVolContribution::validate
);

finstack_quant_core::wire_fields! {
    /// Position-level credit risk breakdown.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionVolContribution {
        /// Portfolio position identifier.
        pub position_id: PositionId,
        /// Systematic factor contribution.
        pub factor_total: f64,
        /// Idiosyncratic contribution.
        pub idiosyncratic: f64,
        /// Sum of systematic and idiosyncratic contributions.
        pub total: f64,
    }

    #[serde(remote = "PositionVolContribution", deny_unknown_fields)]
    struct PositionVolContributionWire;
}

finstack_quant_core::checked_wire!(
    PositionVolContribution,
    PositionVolContributionWire,
    PositionVolContribution::validate
);

impl LevelVolContribution {
    fn validate(&self) -> CoreResult<()> {
        if !valid_segment(&self.level_name)
            || self
                .by_bucket
                .keys()
                .any(|key| !key.split('.').all(valid_segment))
        {
            return Err(CoreError::Validation(
                "invalid credit level or bucket".into(),
            ));
        }
        let buckets: Vec<_> = self.by_bucket.values().copied().collect();
        verify_net_conservation(self.total, &buckets, "credit buckets to level")
    }
}

impl PositionVolContribution {
    fn validate(&self) -> CoreResult<()> {
        if self.position_id.as_str().trim().is_empty() {
            return Err(CoreError::Validation("blank credit position ID".into()));
        }
        verify_net_conservation(
            self.total,
            &[self.factor_total, self.idiosyncratic],
            "credit position risk",
        )
    }
}

impl CreditVolReport {
    // PORTFOLIO-ATTRIBUTION-013 requires closure at each published level,
    // including when the caller elects to omit the position detail.
    pub(crate) fn validate(&self) -> CoreResult<()> {
        self.measure.validate()?;
        validate_f64_non_negative(self.horizon_years, "credit report horizon")?;
        let mut names = BTreeSet::new();
        let mut components = vec![self.generic];
        for (index, level) in self.by_level.iter().enumerate() {
            level.validate()?;
            if !names.insert(&level.level_name)
                || level
                    .by_bucket
                    .keys()
                    .any(|path| path.split('.').count() != index + 1)
            {
                return Err(CoreError::Validation(
                    "duplicate credit level or invalid bucket path".into(),
                ));
            }
            components.push(level.total);
        }
        let systematic = scaled_sum(&components)?;
        // With zero cross-covariance the net systematic and issuer
        // variances are nonnegative. Their transformed contributions have
        // the measure's sign, even when individual hedges have the opposite.
        for (name, amount) in [
            ("portfolio", self.total),
            ("systematic", systematic),
            ("idiosyncratic", self.idiosyncratic_total),
        ] {
            let signed = match self.measure {
                RiskMeasure::Variance | RiskMeasure::Volatility => amount,
                RiskMeasure::VaR { .. } | RiskMeasure::ExpectedShortfall { .. } => -amount,
                _ => {
                    return Err(CoreError::Validation(
                        "unsupported credit risk measure".into(),
                    ));
                }
            };
            validate_f64_non_negative(signed, name)?;
        }
        if self.horizon_years == 0.0
            && (self.total != 0.0 || systematic != 0.0 || self.idiosyncratic_total != 0.0)
        {
            return Err(CoreError::Validation(
                "nonzero credit risk at zero horizon".into(),
            ));
        }
        // With zero systematic variance every systematic Euler allocation
        // vanishes. A single flat level may still contain hedging buckets
        // when the other levels or the generic factor carry systematic risk.
        if systematic == 0.0
            && (components.iter().any(|&value| value != 0.0)
                || self
                    .by_level
                    .iter()
                    .any(|level| level.by_bucket.values().any(|&value| value != 0.0)))
        {
            return Err(CoreError::Validation(
                "nonzero bucket allocation on zero systematic risk".into(),
            ));
        }
        components.push(self.idiosyncratic_total);
        verify_net_conservation(self.total, &components, "credit portfolio risk")?;
        if let Some(rows) = &self.by_position {
            let mut ids = BTreeSet::new();
            let mut factors = Vec::with_capacity(rows.len());
            let mut residuals = Vec::with_capacity(rows.len());
            let mut totals = Vec::with_capacity(rows.len());
            for row in rows {
                row.validate()?;
                if (systematic == 0.0 && row.factor_total != 0.0)
                    || (self.idiosyncratic_total == 0.0 && row.idiosyncratic != 0.0)
                {
                    return Err(CoreError::Validation(
                        "nonzero holding allocation on a flat risk source".into(),
                    ));
                }
                if !ids.insert(&row.position_id) {
                    return Err(CoreError::Validation("duplicate credit position ID".into()));
                }
                factors.push(row.factor_total);
                residuals.push(row.idiosyncratic);
                totals.push(row.total);
            }
            verify_net_conservation(systematic, &factors, "credit position systematic risk")?;
            verify_net_conservation(
                self.idiosyncratic_total,
                &residuals,
                "credit position residual risk",
            )?;
            verify_net_conservation(self.total, &totals, "credit positions to portfolio")?;
        }
        Ok(())
    }
}

/// Build a portfolio credit report from a factor-crate risk decomposition.
///
/// # Arguments
///
/// * `decomposition` - Factor and residual contributions to aggregate.
///   Each factor appears once in the aggregate, with case-sensitive hierarchy
///   dimensions. Position contributions must use those same identifiers.
/// * `model` - Validated credit model whose hierarchy supplies level names.
///   When it has a covariance axis, contributions must use the complete
///   axis in order and every residual must identify a model issuer.
///   A supplied hierarchy without factors only classifies external results.
/// * `by_position` - Whether to include position-level contribution rows.
///
/// # Returns
///
/// The [`CreditVolReport`]; `generic` plus every level total accounts for all
/// of the decomposition's factor contributions.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] when:
/// - a factor contribution is duplicated, absent from a calibrated model's
///   covariance axis, or neither the generic credit factor nor a credit bucket
///   factor of one of `model`'s hierarchy levels;
/// - a position factor contribution references an unreported factor;
/// - the decomposition fails source or position reconciliation, or the
///   position totals overflow.
pub fn build_credit_vol_report(
    decomposition: &RiskDecomposition,
    model: &CreditFactorModel,
    by_position: bool,
) -> Result<CreditVolReport> {
    model.validate()?;
    decomposition
        .validate()
        .map_err(|error| Error::invalid_input(error.to_string()))?;
    if decomposition
        .basis
        .sensitivity_units
        .iter()
        .any(|unit| !matches!(unit, finstack_quant_factor::FactorCoordinate::CreditBp))
    {
        return Err(Error::invalid_input(
            "credit vol report requires credit spread coordinates",
        ));
    }
    if !model.config.factors.is_empty() {
        let axis = model.config.covariance.factor_ids();
        for (index, row) in decomposition.factor_contributions.iter().enumerate() {
            if axis.get(index) != Some(&row.factor_id) {
                return Err(Error::invalid_input(format!(
                    "credit vol report factor '{}' differs from the model covariance axis at index {index}",
                    row.factor_id
                )));
            }
        }
        if axis.len() != decomposition.factor_contributions.len() {
            return Err(Error::invalid_input(
                "incomplete credit model covariance axis",
            ));
        }
        for residual in decomposition.residual_sources.iter().flatten() {
            let ResidualContributionSource::FromCreditModel { issuer_id } = &residual.source else {
                return Err(Error::invalid_input(
                    "credit model residuals require an issuer identity",
                ));
            };
            if !model
                .vol_state
                .idiosyncratic
                .contains_key(&finstack_quant_core::types::IssuerId::new(issuer_id))
            {
                return Err(Error::invalid_input(format!(
                    "credit vol report issuer '{issuer_id}' is absent from the model residual state"
                )));
            }
        }
    }
    let mut level_totals: Vec<NeumaierAccumulator> = (0..model.hierarchy.levels.len())
        .map(|_| NeumaierAccumulator::new())
        .collect();
    let mut level_buckets: Vec<BTreeMap<String, NeumaierAccumulator>> =
        vec![BTreeMap::new(); model.hierarchy.levels.len()];

    let mut generic_acc = NeumaierAccumulator::new();
    let mut reported = BTreeSet::new();
    for contribution in &decomposition.factor_contributions {
        let id = contribution.factor_id.as_str();
        if !reported.insert(id) {
            return Err(Error::invalid_input(format!(
                "duplicate credit vol report factor '{id}'"
            )));
        }
        if id == CREDIT_GENERIC_FACTOR_ID {
            generic_acc.add(contribution.absolute_risk)?;
            continue;
        }
        let Some((level, bucket)) = model
            .hierarchy
            .parse_bucket_factor_id(&contribution.factor_id)
            .filter(|(level, _)| *level < model.hierarchy.levels.len())
        else {
            return Err(Error::invalid_input(format!(
                "credit vol report cannot attribute factor '{id}': it is neither the generic \
                 credit factor nor a bucket of the model's {} hierarchy levels",
                model.hierarchy.levels.len()
            )));
        };
        level_totals[level].add(contribution.absolute_risk)?;
        level_buckets[level]
            .entry(bucket.to_owned())
            .or_default()
            .add(contribution.absolute_risk)?;
    }

    let generic = generic_acc.get_total()?;
    let mut by_level = Vec::with_capacity(model.hierarchy.levels.len());
    for ((level, total_acc), bucket_accs) in model
        .hierarchy
        .levels
        .iter()
        .zip(level_totals)
        .zip(level_buckets)
    {
        let mut by_bucket = BTreeMap::new();
        for (bucket, acc) in bucket_accs {
            by_bucket.insert(bucket, acc.get_total()?);
        }
        by_level.push(LevelVolContribution {
            level_name: dimension_key(level).to_owned(),
            total: total_acc.get_total()?,
            by_bucket,
        });
    }

    for contribution in &decomposition.position_factor_contributions {
        if !reported.contains(contribution.factor_id.as_str()) {
            return Err(Error::invalid_input(format!(
                "position '{}' contributes to an unreported factor '{}'",
                contribution.position_id, contribution.factor_id
            )));
        }
    }

    let position_rows = if by_position {
        let mut factor_by_position: BTreeMap<String, NeumaierAccumulator> = BTreeMap::new();
        for contribution in &decomposition.position_factor_contributions {
            factor_by_position
                .entry(contribution.position_id.clone())
                .or_default()
                .add(contribution.risk_contribution)?;
        }
        let mut residual_by_position: BTreeMap<String, NeumaierAccumulator> = BTreeMap::new();
        for contribution in &decomposition.position_residual_contributions {
            residual_by_position
                .entry(contribution.position_id.clone())
                .or_default()
                .add(contribution.risk_contribution)?;
        }
        let mut rows = Vec::with_capacity(decomposition.position_ids.len());
        for id in &decomposition.position_ids {
            let factor_total = match factor_by_position.get(id) {
                Some(acc) => acc.get_total()?,
                None => 0.0,
            };
            let idiosyncratic = match residual_by_position.get(id) {
                Some(acc) => acc.get_total()?,
                None => 0.0,
            };
            let total = factor_total + idiosyncratic;
            if !total.is_finite() {
                return Err(Error::invalid_input(format!(
                    "credit vol report non-finite position total for '{id}' \
                     (factor_total = {factor_total}, idiosyncratic = {idiosyncratic})"
                )));
            }
            rows.push(PositionVolContribution {
                position_id: PositionId::new(id.as_str()),
                factor_total,
                idiosyncratic,
                total,
            });
        }
        Some(rows)
    } else {
        None
    };

    let report = CreditVolReport {
        reporting_currency: decomposition.basis.reporting_currency,
        horizon_years: decomposition.basis.horizon_years,
        total: decomposition.total_risk,
        measure: decomposition.measure,
        generic,
        by_level,
        idiosyncratic_total: decomposition.residual_risk,
        by_position: position_rows,
    };
    report
        .validate()
        .map_err(|error| Error::invalid_input(error.to_string()))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_factor::{
        FactorBasis, FactorCoordinate, FactorCovarianceMatrix, FactorId, SensitivityMatrix,
        risk::{
            ResidualAllocation, ResidualOverlay, ResidualSource, apply_residual_contributions,
            decompose_factors,
        },
    };

    fn two_level_model() -> CreditFactorModel {
        serde_json::from_value(serde_json::json!({
            "schema": "finstack_quant.credit_factor_model/1",
            "source": "supplied",
            "as_of": "2024-03-29",
            "calibration_window": {"start": "2022-03-29", "end": "2024-03-29"},
            "policy": "globally_off",
            "generic_factor": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
            "hierarchy": {"levels": ["rating", "region"]},
            "panel_frequency": "monthly",
            "use_returns_or_levels": "returns",
            "bucket_weighting": "equal",
            "config": {
                "horizon_years": 1.0,
                "risk_measure": "variance",
                "factors": [],
                "covariance": {"n": 0, "factor_ids": [], "data": []},
                "matching": {"mapping_table": []}
            },
            "issuer_betas": [],
            "anchor_state": {"pc": 0.0, "by_level": []},
            "static_correlation": {"factor_ids": [], "data": []},
            "vol_state": {"factors": {}, "idiosyncratic": {}},
            "factor_histories": null,
            "diagnostics": {
                "mode_counts": {},
                "bucket_sizes_per_level": [],
                "fold_ups": [],
                "r_squared_histogram": null,
                "tag_taxonomy": {}
            }
        }))
        .expect("two-level credit factor model")
    }

    fn decompose(
        factors: &[&str],
        positions: &[&str],
        rows: Vec<Vec<f64>>,
        covariance: Vec<f64>,
        measure: RiskMeasure,
    ) -> RiskDecomposition {
        let ids: Vec<_> = factors.iter().map(|id| FactorId::new(*id)).collect();
        let sensitivity = SensitivityMatrix::from_rows(
            positions.iter().map(|id| (*id).to_owned()).collect(),
            ids.clone(),
            rows,
        )
        .expect("credit sensitivities");
        let covariance = FactorCovarianceMatrix::new(ids, covariance).expect("valid covariance");
        let basis = FactorBasis {
            reporting_currency: Currency::USD,
            horizon_years: 1.0,
            sensitivity_units: vec![FactorCoordinate::CreditBp; factors.len()],
            covariance_units: vec![FactorCoordinate::CreditBp; factors.len()],
        };
        decompose_factors(&sensitivity, &covariance, &measure, &basis).expect("credit risk")
    }

    fn decomposition_with(factor_id: &str) -> RiskDecomposition {
        // Two dollars per bp on independent variances 0.1 and 0.15 give
        // allocations of 0.4 and 0.6 USD², respectively.
        decompose(
            &["credit::generic", factor_id],
            &["POS1"],
            vec![vec![2., 2.]],
            vec![0.1, 0., 0., 0.15],
            RiskMeasure::Variance,
        )
    }

    fn with_residuals(
        mut risk: RiskDecomposition,
        variance: f64,
        allocations: &[(&str, f64)],
    ) -> RiskDecomposition {
        apply_residual_contributions(
            &mut risk,
            ResidualOverlay {
                reporting_currency: Currency::USD,
                horizon_years: 1.,
                zero_cross_covariance: true,
                sources: vec![ResidualSource {
                    source: ResidualContributionSource::Other,
                    variance,
                }],
                allocations: allocations
                    .iter()
                    .map(|&(position_id, residual_variance)| ResidualAllocation {
                        position_id: position_id.to_owned(),
                        residual_variance,
                        source: ResidualContributionSource::Other,
                    })
                    .collect(),
            },
        )
        .expect("valid residual overlay");
        risk
    }

    #[test]
    fn credit_vol_report_rejects_contributions_it_cannot_attribute() {
        // Dropping these silently made `generic + by_level` fall short of the
        // decomposition's factor risk with no signal to the caller.
        let model = two_level_model();
        for factor_id in [
            "usd_rates",
            "credit::levelX::rating::IG",
            "credit::level2::a.b.c::x.y.z",
            "credit::level0::Sector::IG",
            "credit::level1::rating.region::IG.EU",
            "credit::level1::Region.Rating::IG.EU",
        ] {
            let error = build_credit_vol_report(&decomposition_with(factor_id), &model, false)
                .expect_err("unattributable credit factor must be rejected");
            assert!(
                error.to_string().contains(factor_id),
                "error must name '{factor_id}', got: {error}"
            );
        }

        let mut duplicate = decomposition_with("credit::level0::Rating::IG");
        duplicate.factor_contributions[1].factor_id = FactorId::new("credit::generic");
        duplicate.position_factor_contributions[1].factor_id = FactorId::new("credit::generic");
        let error = build_credit_vol_report(&duplicate, &model, false)
            .expect_err("duplicate aggregate factor");
        assert!(error.to_string().contains("credit::generic"), "{error}");

        let report = build_credit_vol_report(
            &decomposition_with("credit::level1::Rating.Region::IG.EU"),
            &model,
            false,
        )
        .expect("known credit bucket");
        assert_eq!(report.by_level[1].by_bucket["IG.EU"], 0.6);
    }

    #[test]
    fn credit_vol_report_checks_position_factors_against_aggregate() {
        let model = two_level_model();
        let mut decomposition = decomposition_with("credit::level0::Rating::IG");
        decomposition.position_factor_contributions[1].factor_id =
            FactorId::new("credit::level0::Rating::OTHER");
        let error = build_credit_vol_report(&decomposition, &model, true).unwrap_err();
        assert!(error.to_string().contains("OTHER"));
    }

    #[test]
    fn calibrated_report_requires_factors_on_the_calibrated_axis() {
        let model = CreditFactorModel::from_json(include_str!(
            "../../../factor/tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        for id in [
            "credit::level0::Sector::IG",
            "credit::level0::Rating::OTHER",
        ] {
            let err = build_credit_vol_report(&decomposition_with(id), &model, false)
                .expect_err("undeclared axis");
            assert!(err.to_string().contains(id));
        }
        let subset = decomposition_with("credit::level0::Rating::IG");
        let report = build_credit_vol_report(&subset, &two_level_model(), false)
            .expect("supplied hierarchy classifies external results");
        assert_eq!(report.by_level[0].by_bucket["IG"], 0.6);
        let err =
            build_credit_vol_report(&subset, &model, false).expect_err("missing model buckets");
        assert!(err.to_string().contains("axis"), "{err}");

        // The approved annual snapshot has nine independent factors.
        // A two USD/bp IG holding contributes four times the pinned
        // 0.007695893506801246 bp² IG diagonal variance. Zero-load
        // buckets still appear in the calibrated report.
        let ids = model.config.covariance.factor_ids().to_vec();
        let sensitivity = SensitivityMatrix::from_rows(
            vec!["POS1".to_owned()],
            ids,
            vec![vec![0., 0., 2., 0., 0., 0., 0., 0., 0.]],
        )
        .unwrap();
        let risk = decompose_factors(
            &sensitivity,
            &model.config.covariance,
            &RiskMeasure::Variance,
            &FactorBasis::from_definitions(&model.config.factors, Currency::USD, 1.),
        )
        .unwrap();
        let report = build_credit_vol_report(&risk, &model, false).expect("model axis");
        assert_eq!(report.by_level[0].by_bucket["IG"], 0.030783574027204982);
        assert_eq!(report.by_level[0].by_bucket["HY"], 0.);
        assert_eq!(report.total, 0.030783574027204982);
        let mut reordered = risk.clone();
        reordered.factor_contributions.swap(0, 1);
        reordered.position_factor_contributions.swap(0, 1);
        let err = build_credit_vol_report(&reordered, &model, true)
            .expect_err("reordered credit factors");
        assert!(err.to_string().contains("axis"), "{err}");

        for issuer in ["ISSUER-A", "UNKNOWN"] {
            let source = ResidualContributionSource::FromCreditModel {
                issuer_id: issuer.to_owned(),
            };
            let mut covered = risk.clone();
            apply_residual_contributions(
                &mut covered,
                ResidualOverlay {
                    reporting_currency: Currency::USD,
                    horizon_years: 1.,
                    zero_cross_covariance: true,
                    sources: vec![ResidualSource {
                        source: source.clone(),
                        variance: 0.,
                    }],
                    allocations: vec![ResidualAllocation {
                        position_id: "POS1".to_owned(),
                        source,
                        residual_variance: 0.,
                    }],
                },
            )
            .unwrap();
            let report = build_credit_vol_report(&covered, &model, true);
            if issuer == "ISSUER-A" {
                assert_eq!(report.unwrap().by_position.unwrap()[0].idiosyncratic, 0.);
            } else {
                assert!(report.unwrap_err().to_string().contains("UNKNOWN"));
            }
        }
    }

    #[test]
    fn credit_report_restoration_requires_conservation_even_without_positions() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/host_parity.json"))
                .expect("host parity fixture");
        let model = serde_json::from_value(fixture["inputs"]["credit_model"].clone()).unwrap();
        let risk =
            serde_json::from_value(fixture["inputs"]["credit_decomposition"].clone()).unwrap();
        // Independent USD² allocations: generic .1, rating .2, region .3
        // and residual .4. Removing the region leaves only .7 of the 1 total.
        for detail in [false, true] {
            let report = build_credit_vol_report(&risk, &model, detail).unwrap();
            assert_eq!(report.total, 1.0);
            assert_eq!(report.by_level[1].by_bucket["IG.EU"], 0.3);
            let mut wire = serde_json::to_value(&report).unwrap();
            assert_eq!(wire["by_position"].is_null(), !detail);
            wire["by_level"].as_array_mut().unwrap().remove(1);
            let error = serde_json::from_value::<CreditVolReport>(wire).unwrap_err();
            assert!(error.to_string().contains("credit portfolio risk"));
            let mut broken = report;
            broken.by_level[1].by_bucket.clear();
            assert!(broken.to_level_table().is_err());
            assert!(broken.to_position_table().is_err());
            assert!(serde_json::to_value(broken).is_err());
        }
        let report = build_credit_vol_report(&risk, &model, true).unwrap();
        let wire = serde_json::to_value(report).unwrap();
        // Both mutations keep a +1 variance total and .5 in buckets.
        // The systematic or residual aggregate has the wrong sign.
        for (generic, residual) in [(-1., 1.5), (1., -0.5)] {
            let mut invalid = wire.clone();
            invalid["by_position"] = serde_json::Value::Null;
            invalid["generic"] = serde_json::json!(generic);
            invalid["idiosyncratic_total"] = serde_json::json!(residual);
            assert!(serde_json::from_value::<CreditVolReport>(invalid).is_err());
        }
        let mut shifted = wire.clone();
        // The holding and portfolio totals still close. The split by
        // systematic and residual risk must also close independently.
        shifted["by_position"][0]["factor_total"] = serde_json::json!(0.2);
        shifted["by_position"][0]["idiosyncratic"] = serde_json::json!(0.5);
        assert!(serde_json::from_value::<CreditVolReport>(shifted).is_err());
        for (pointer, amount) in [
            ("/measure", serde_json::json!({"var":{"confidence":0.99}})),
            (
                "/measure",
                serde_json::json!({"expected_shortfall":{"confidence":0.99}}),
            ),
            ("/horizon_years", serde_json::json!(0.0)),
            ("/by_position/0/total", serde_json::json!(0.6)),
            ("/by_position/1/position_id", serde_json::json!("POS1")),
            ("/by_level/1/by_bucket/IG.EU", serde_json::json!(0.2)),
            ("/by_level/0/by_bucket", serde_json::json!({"IG::A": 0.2})),
        ] {
            let mut invalid = wire.clone();
            *invalid.pointer_mut(pointer).unwrap() = amount;
            assert!(
                serde_json::from_value::<CreditVolReport>(invalid).is_err(),
                "{pointer}"
            );
        }
    }

    #[test]
    fn zero_horizon_credit_report_rejects_offsetting_nonzero_amounts() {
        use serde_json::json;
        let ids = vec![
            FactorId::new("credit::generic"),
            FactorId::new("credit::level0::Rating::IG"),
        ];
        let covariance = FactorCovarianceMatrix::new(ids.clone(), vec![0.; 4]).unwrap();
        let exposure = SensitivityMatrix::from_rows(
            vec!["POS1".into(), "POS2".into()],
            ids,
            vec![vec![1., 2.], vec![-1., 3.]],
        )
        .unwrap();
        let basis = FactorBasis {
            reporting_currency: Currency::USD,
            horizon_years: 0.,
            sensitivity_units: vec![FactorCoordinate::CreditBp; 2],
            covariance_units: vec![FactorCoordinate::CreditBp; 2],
        };
        let risk =
            decompose_factors(&exposure, &covariance, &RiskMeasure::Variance, &basis).unwrap();
        let report = build_credit_vol_report(&risk, &two_level_model(), true).unwrap();
        assert_eq!(report.total, 0.);
        assert_eq!(report.by_level[0].by_bucket["IG"], 0.);
        let wire = serde_json::to_value(report).unwrap();
        let mut buckets = wire.clone();
        buckets["by_level"][0]["by_bucket"] = json!({"IG":1.0,"HY":-1.0});
        assert!(serde_json::from_value::<CreditVolReport>(buckets).is_err());
        let mut positions = wire;
        positions["by_position"][0]["factor_total"] = json!(1.);
        positions["by_position"][0]["total"] = json!(1.);
        positions["by_position"][1]["factor_total"] = json!(-1.);
        positions["by_position"][1]["total"] = json!(-1.);
        assert!(serde_json::from_value::<CreditVolReport>(positions).is_err());
    }

    #[test]
    fn positive_horizon_distinguishes_flat_systematic_risk_from_a_hedged_level() {
        use serde_json::json;
        let model = two_level_model();
        let ids = [
            "credit::generic",
            "credit::level0::Rating::IG",
            "credit::level0::Rating::HY",
        ];
        // One common unit shock. The two holdings have opposite exposures
        // of +2 and -2. The only risk is one independent residual USD².
        let flat = decompose(
            &ids,
            &["POS1", "POS2"],
            vec![vec![1., 1., 0.], vec![-1., 0., -1.]],
            vec![1.; 9],
            RiskMeasure::Variance,
        );
        let residual = with_residuals(flat, 1., &[("POS1", 0.5), ("POS2", 0.5)]);
        let report = build_credit_vol_report(&residual, &model, true).unwrap();
        assert_eq!(report.horizon_years, 1.);
        assert_eq!(report.total, 1.);
        assert_eq!(report.generic, 0.);
        assert_eq!(report.by_level[0].by_bucket["HY"], 0.);
        let wire = serde_json::to_value(report).unwrap();
        let mut buckets = wire.clone();
        buckets["by_position"] = serde_json::Value::Null;
        buckets["by_level"][0]["by_bucket"] = json!({"IG":1.0,"HY":-1.0});
        assert!(serde_json::from_value::<CreditVolReport>(buckets).is_err());
        let mut holdings = wire;
        holdings["by_position"][0]["factor_total"] = json!(1.);
        holdings["by_position"][0]["total"] = json!(1.5);
        holdings["by_position"][1]["factor_total"] = json!(-1.);
        holdings["by_position"][1]["total"] = json!(-0.5);
        assert!(serde_json::from_value::<CreditVolReport>(holdings).is_err());

        // Same covariance. Net exposure one gives one USD². The generic
        // factor carries it all while IG and HY genuinely offset.
        let hedged = decompose(
            &ids,
            &["POS1", "POS2"],
            vec![vec![1., 1., 0.], vec![0., 0., -1.]],
            vec![1.; 9],
            RiskMeasure::Variance,
        );
        let systematic = with_residuals(hedged, 0., &[("POS1", 0.), ("POS2", 0.)]);
        let report = build_credit_vol_report(&systematic, &model, true).unwrap();
        assert_eq!(report.total, 1.);
        assert_eq!(report.generic, 1.);
        assert_eq!(report.by_level[0].total, 0.);
        assert_eq!(report.by_level[0].by_bucket["IG"], 1.);
        assert_eq!(report.by_level[0].by_bucket["HY"], -1.);
        let rows = report.by_position.as_ref().unwrap();
        assert_eq!(rows[0].total, 2.);
        assert_eq!(rows[1].total, -1.);
        let mut holdings = serde_json::to_value(report).unwrap();
        holdings["by_position"][0]["idiosyncratic"] = json!(1.);
        holdings["by_position"][0]["total"] = json!(3.);
        holdings["by_position"][1]["idiosyncratic"] = json!(-1.);
        holdings["by_position"][1]["total"] = json!(-2.);
        assert!(serde_json::from_value::<CreditVolReport>(holdings).is_err());
    }

    #[test]
    fn credit_vol_report_round_trips_through_json() {
        // Independent factors carry .1/.2/.3 USD². POS2 also carries
        // all .4 USD² residual risk, so the complete grid totals 1 USD².
        let risk = decompose(
            &[
                "credit::generic",
                "credit::level0::Rating::IG",
                "credit::level1::Rating.Region::IG.EU",
            ],
            &["POS1", "POS2"],
            vec![vec![2., 2., 0.], vec![0., 0., 2.]],
            vec![0.025, 0., 0., 0., 0.05, 0., 0., 0., 0.075],
            RiskMeasure::Variance,
        );
        let risk = with_residuals(risk, 0.4, &[("POS1", 0.), ("POS2", 0.4)]);
        let report =
            build_credit_vol_report(&risk, &two_level_model(), true).expect("valid report");
        assert_eq!(report.total, 1.0);
        assert_eq!(report.generic, 0.1);
        assert_eq!(report.idiosyncratic_total, 0.4);
        assert_eq!(report.by_level[1].total, 0.3);
        let rows = report.by_position.as_ref().expect("position detail");
        assert_eq!(rows[0].idiosyncratic, 0.0);
        assert!((rows[0].factor_total - 0.3).abs() < 1e-15);
        assert!((rows[0].total - 0.3).abs() < 1e-15);
        assert_eq!(rows[1].total, 0.7);

        let json = serde_json::to_value(&report).expect("serialize");
        assert_eq!(json["measure"], "variance");
        assert_eq!(json["by_level"][0]["by_bucket"]["IG"], 0.2);
        assert_eq!(json["by_position"][0]["position_id"], "POS1");
        let restored: CreditVolReport = serde_json::from_value(json).expect("deserialize");
        assert_eq!(restored, report);
    }

    #[test]
    fn credit_vol_report_compensated_summation_preserves_small_terms() {
        let model = two_level_model();
        // A single common unit shock has rank-one covariance 11'.
        // Perfectly hedged IG and CCC leave just HY exposure of one,
        // with signed Euler allocations of 1e16, 1 and -1e16.
        let decomposition = decompose(
            &[
                "credit::level0::Rating::IG",
                "credit::level0::Rating::HY",
                "credit::level0::Rating::CCC",
            ],
            &["POS1"],
            vec![vec![1e16, 1., -1e16]],
            vec![1.; 9],
            RiskMeasure::Variance,
        );

        let report = build_credit_vol_report(&decomposition, &model, true)
            .expect("compensated credit vol report");
        assert_eq!(report.by_level[0].total, 1.0);
        let rows = report.by_position.expect("by_position rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].factor_total, 1.0);
        assert_eq!(rows[0].total, 1.0);
    }

    #[test]
    fn credit_vol_report_rejects_residual_variance_mismatch() {
        let model = two_level_model();

        // Both views require a reconciled result. Corrupt a valid overlay
        // at the report boundary, leaving its independent total intact.
        let aggregate = with_residuals(
            decomposition_with("credit::level0::Rating::IG"),
            0.4,
            &[("POS1", 0.4)],
        );
        let aggregate_only =
            build_credit_vol_report(&aggregate, &model, false).expect("complete aggregate");
        assert_eq!(aggregate_only.idiosyncratic_total, 0.4);
        assert!(aggregate_only.by_position.is_none());

        let mut missing_rows = aggregate;
        missing_rows.position_residual_contributions.clear();
        let mut var_missing = decompose(
            &["credit::generic"],
            &["POS1"],
            vec![vec![1.]],
            vec![1.],
            RiskMeasure::VaR { confidence: 0.99 },
        );
        var_missing.total_risk = -1.4;
        var_missing.residual_risk = -0.4;

        let mut neg_var = with_residuals(
            decompose(
                &["credit::generic"],
                &["POS1"],
                vec![vec![1.]],
                vec![1.],
                RiskMeasure::Variance,
            ),
            0.,
            &[("POS1", 0.)],
        );
        neg_var.position_residual_contributions[0].residual_variance = -0.1;

        let mut cancelling = with_residuals(
            decompose(
                &["credit::generic"],
                &["POS1", "POS2"],
                vec![vec![1.], vec![0.]],
                vec![1.],
                RiskMeasure::Variance,
            ),
            0.4,
            &[("POS1", 0.5), ("POS2", -0.1)],
        );
        cancelling.position_residual_contributions[1].residual_variance = -0.5;
        cancelling.position_residual_contributions[1].risk_contribution = -0.5;
        for invalid in [missing_rows, var_missing, neg_var, cancelling] {
            for by_position in [false, true] {
                let err = build_credit_vol_report(&invalid, &model, by_position)
                    .expect_err("a residual mismatch must fail independently of report detail");
                assert!(matches!(err, Error::InvalidInput(_)), "{err}");
            }
        }
    }

    #[test]
    fn hedged_var_allocations_follow_the_total_variance() {
        let model = two_level_model();
        let measure = RiskMeasure::VaR { confidence: 0.99 };
        // z = 2.326347874040841. With total variance 1.5 the allocation
        // multiplier is -z / sqrt(1.5), not -2 as in the old synthetic result.
        let risk = decompose(
            &["credit::generic"],
            &["POS1", "POS2"],
            vec![vec![1.], vec![0.]],
            vec![0.5],
            measure,
        );
        let mut hedged = with_residuals(risk, 1., &[("POS1", 1.5), ("POS2", -0.5)]);
        let report = build_credit_vol_report(&hedged, &model, true).expect("hedged report");
        let rows = report.by_position.expect("position contributions");
        assert!((rows[0].idiosyncratic + 2.849182627804246).abs() < 1e-12);
        assert!((rows[1].idiosyncratic - 0.949727542601416).abs() < 1e-12);

        hedged.total_risk = -3.;
        hedged.residual_risk = -2.;
        hedged.factor_contributions[0].absolute_risk = -1.;
        hedged.position_factor_contributions[0].risk_contribution = -1.;
        hedged.position_residual_contributions[0].risk_contribution = -3.;
        hedged.position_residual_contributions[1].risk_contribution = 1.;
        for by_position in [false, true] {
            build_credit_vol_report(&hedged, &model, by_position)
                .expect_err("synthetic -3 total is inconsistent with variance 1.5");
        }
        // With systematic variance 3/z² and source variance 6/z², the
        // independent VaR is -3. Allocations 9/z² and -3/z² give -3 and +1.
        let risk = decompose(
            &["credit::generic"],
            &["POS1", "POS2"],
            vec![vec![1.], vec![0.]],
            vec![0.5543345381583031],
            measure,
        );
        let var_hedged = with_residuals(
            risk,
            1.1086690763166062,
            &[("POS1", 1.6630036144749096), ("POS2", -0.5543345381583031)],
        );
        let report = build_credit_vol_report(&var_hedged, &model, true)
            .expect("hedged VaR report should succeed");
        assert!((report.total + 3.0).abs() < 1e-12);
        assert!((report.generic + 1.0).abs() < 1e-12);
        assert!((report.idiosyncratic_total + 2.0).abs() < 1e-12);
        let rows = report.by_position.expect("by_position rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].position_id.as_str(), "POS1");
        assert!((rows[0].idiosyncratic + 3.0).abs() < 1e-12);
        assert_eq!(rows[1].position_id.as_str(), "POS2");
        assert!((rows[1].idiosyncratic - 1.0).abs() < 1e-12);
    }
}
