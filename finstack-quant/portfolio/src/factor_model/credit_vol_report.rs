//! Portfolio reporting adapters for credit factor-risk decompositions.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};
use crate::types::PositionId;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_factor::CREDIT_GENERIC_FACTOR_ID;
use finstack_quant_factor::RiskMeasure;
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, dimension_key};
use finstack_quant_factor::risk::RiskDecomposition;

/// Aggregated credit risk grouped by hierarchy level.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditVolReport {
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

/// Aggregated risk contribution for one hierarchy level.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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

/// Position-level credit risk breakdown.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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

/// Build a portfolio credit report from a models-owned risk decomposition.
///
/// # Arguments
///
/// * `decomposition` - Factor and residual contributions to aggregate.
///   Each factor appears once in the aggregate, with case-sensitive hierarchy
///   dimensions. Position contributions must use those same identifiers.
/// * `model` - Validated credit model whose hierarchy supplies level names.
///   When it has a covariance axis, contributions must use those factor IDs.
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
/// - aggregate `position_residual_contributions` variance is negative;
/// - `position_residual_contributions` are missing (when `by_position` is
///   `true`) or sum to `0.0` while `decomposition.residual_risk` is non-zero;
/// - residual scaling or position totals overflow to a non-finite value.
pub fn build_credit_vol_report(
    decomposition: &RiskDecomposition,
    model: &CreditFactorModel,
    by_position: bool,
) -> Result<CreditVolReport> {
    model.validate()?;
    decomposition.validate()?;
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
        if !model.config.factors.is_empty()
            && !model
                .vol_state
                .factors
                .contains_key(&contribution.factor_id)
        {
            return Err(Error::invalid_input(format!(
                "credit vol report factor '{id}' is absent from the model covariance axis"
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

    let mut residual_variance_acc = NeumaierAccumulator::new();
    for contribution in &decomposition.position_residual_contributions {
        residual_variance_acc.add(contribution.residual_variance)?;
    }
    let residual_variance = residual_variance_acc.get_total()?;
    if residual_variance < 0.0 {
        return Err(Error::invalid_input(format!(
            "credit vol report aggregate residual variance must be non-negative, got {residual_variance}"
        )));
    }
    if !decomposition.position_residual_contributions.is_empty()
        && residual_variance == 0.0
        && decomposition.residual_risk != 0.0
    {
        return Err(Error::invalid_input(format!(
            "credit vol report position_residual_contributions sum to 0.0 while residual_risk is {}",
            decomposition.residual_risk
        )));
    }
    if by_position && decomposition.residual_risk != 0.0 && residual_variance == 0.0 {
        return Err(Error::invalid_input(format!(
            "credit vol report with by_position=true requires positive position_residual_contributions \
             when residual_risk is non-zero ({})",
            decomposition.residual_risk
        )));
    }
    let residual_scale = if residual_variance > 0.0 {
        let scale = decomposition.residual_risk / residual_variance;
        if !scale.is_finite() {
            return Err(Error::invalid_input(format!(
                "credit vol report residual scaling overflowed (residual_risk = {}, residual_variance = {residual_variance})",
                decomposition.residual_risk
            )));
        }
        scale
    } else {
        0.0
    };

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
            let allocated = contribution.residual_variance * residual_scale;
            if !allocated.is_finite() {
                return Err(Error::invalid_input(format!(
                    "credit vol report non-finite position residual contribution for '{}' \
                     (residual_variance = {}, residual_scale = {residual_scale})",
                    contribution.position_id, contribution.residual_variance
                )));
            }
            residual_by_position
                .entry(contribution.position_id.clone())
                .or_default()
                .add(allocated)?;
        }
        let keys: BTreeSet<String> = factor_by_position
            .keys()
            .chain(residual_by_position.keys())
            .cloned()
            .collect();
        let mut rows = Vec::with_capacity(keys.len());
        for id in keys {
            let factor_total = match factor_by_position.get(&id) {
                Some(acc) => acc.get_total()?,
                None => 0.0,
            };
            let idiosyncratic = match residual_by_position.get(&id) {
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
                position_id: PositionId::new(id),
                factor_total,
                idiosyncratic,
                total,
            });
        }
        Some(rows)
    } else {
        None
    };

    Ok(CreditVolReport {
        total: decomposition.total_risk,
        measure: decomposition.measure,
        generic,
        by_level,
        idiosyncratic_total: decomposition.residual_risk,
        by_position: position_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn decomposition_with(factor_id: &str) -> RiskDecomposition {
        serde_json::from_value(serde_json::json!({
            "total_risk": 1.0,
            "measure": "variance",
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": 0.4,
                 "relative_risk": 0.4, "marginal_risk": 0.0},
                {"factor_id": factor_id, "absolute_risk": 0.6,
                 "relative_risk": 0.6, "marginal_risk": 0.0}
            ],
            "residual_risk": 0.0,
            "position_factor_contributions": [],
            "position_residual_contributions": []
        }))
        .expect("risk decomposition")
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
            "credit::generic",
        ] {
            let error = build_credit_vol_report(&decomposition_with(factor_id), &model, false)
                .expect_err("unattributable credit factor must be rejected");
            assert!(
                error.to_string().contains(factor_id),
                "error must name '{factor_id}', got: {error}"
            );
        }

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
        decomposition.position_factor_contributions.push(
            finstack_quant_factor::risk::PositionFactorContribution {
                position_id: "POS1".into(),
                factor_id: finstack_quant_factor::FactorId::new("credit::level0::Rating::OTHER"),
                risk_contribution: 0.6,
            },
        );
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
        let report = build_credit_vol_report(
            &decomposition_with("credit::level0::Rating::IG"),
            &model,
            false,
        )
        .unwrap();
        assert_eq!(report.by_level[0].by_bucket["IG"], 0.6);
    }

    #[test]
    fn credit_vol_report_round_trips_through_json() {
        let report = CreditVolReport {
            total: 1.0,
            measure: RiskMeasure::Variance,
            generic: 0.1,
            by_level: vec![LevelVolContribution {
                level_name: "rating".to_owned(),
                total: 0.2,
                by_bucket: BTreeMap::from([("IG".to_owned(), 0.2)]),
            }],
            idiosyncratic_total: 0.4,
            by_position: Some(vec![PositionVolContribution {
                position_id: PositionId::new("POS1"),
                factor_total: 0.3,
                idiosyncratic: 0.0,
                total: 0.3,
            }]),
        };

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
        let decomposition: RiskDecomposition = serde_json::from_value(serde_json::json!({
            "total_risk": 1.0,
            "measure": "variance",
            "factor_contributions": [
                {"factor_id": "credit::level0::Rating::IG", "absolute_risk": 1e16,
                 "relative_risk": 1e16, "marginal_risk": 0.0},
                {"factor_id": "credit::level0::Rating::HY", "absolute_risk": 1.0,
                 "relative_risk": 1.0, "marginal_risk": 0.0},
                {"factor_id": "credit::level0::Rating::CCC", "absolute_risk": -1e16,
                 "relative_risk": -1e16, "marginal_risk": 0.0}
            ],
            "residual_risk": 0.0,
            "position_factor_contributions": [
                {"position_id": "POS1", "factor_id": "credit::level0::Rating::IG", "risk_contribution": 1e16},
                {"position_id": "POS1", "factor_id": "credit::level0::Rating::HY", "risk_contribution": 1.0},
                {"position_id": "POS1", "factor_id": "credit::level0::Rating::CCC", "risk_contribution": -1e16}
            ],
            "position_residual_contributions": []
        }))
        .expect("decomposition");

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

        // 1. Positive residual_risk with empty position_residual_contributions:
        //    rejected when by_position = true, allowed when by_position = false.
        let mut missing_rows = decomposition_with("credit::level0::Rating::IG");
        missing_rows.total_risk = 1.4;
        missing_rows.residual_risk = 0.4;
        let err = build_credit_vol_report(&missing_rows, &model, true).expect_err(
            "by_position=true must reject missing residual rows when residual_risk != 0",
        );
        assert!(matches!(err, Error::InvalidInput(_)), "{err}");
        let aggregate_only = build_credit_vol_report(&missing_rows, &model, false)
            .expect("by_position=false allows aggregate residual_risk without position rows");
        assert_eq!(aggregate_only.idiosyncratic_total, 0.4);
        assert!(aggregate_only.by_position.is_none());

        // 2. Negative VaR residual_risk with empty position_residual_contributions:
        //    must also be rejected when by_position = true (supports negative loss convention).
        let var_missing: RiskDecomposition = serde_json::from_value(serde_json::json!({
            "total_risk": -1.4,
            "measure": {"var": {"confidence": 0.99}},
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": -1.0,
                 "relative_risk": 0.7142857142857143, "marginal_risk": 0.0}
            ],
            "residual_risk": -0.4,
            "position_factor_contributions": [],
            "position_residual_contributions": []
        }))
        .expect("var decomposition");
        let err = build_credit_vol_report(&var_missing, &model, true).expect_err(
            "negative VaR residual_risk must also require residual rows when by_position=true",
        );
        assert!(matches!(err, Error::InvalidInput(_)), "{err}");

        // 3. Negative aggregate residual_variance is rejected regardless of by_position.
        let neg_var: RiskDecomposition = serde_json::from_value(serde_json::json!({
            "total_risk": 1.0,
            "measure": "variance",
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": 1.0,
                 "relative_risk": 1.0, "marginal_risk": 0.0}
            ],
            "residual_risk": 0.0,
            "position_factor_contributions": [],
            "position_residual_contributions": [
                {"position_id": "POS1", "residual_variance": -0.1, "source": {"kind": "other"}}
            ]
        }))
        .expect("negative residual variance decomposition");
        for by_pos in [false, true] {
            let err = build_credit_vol_report(&neg_var, &model, by_pos)
                .expect_err("negative aggregate residual variance must fail");
            assert!(matches!(err, Error::InvalidInput(_)), "{err}");
        }

        // 4. Non-empty cancelling residual rows (sum == 0.0) with non-zero residual_risk:
        //    rejected regardless of by_position.
        let cancelling: RiskDecomposition = serde_json::from_value(serde_json::json!({
            "total_risk": 1.4,
            "measure": "variance",
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": 1.0,
                 "relative_risk": 0.7142857142857143, "marginal_risk": 0.0}
            ],
            "residual_risk": 0.4,
            "position_factor_contributions": [],
            "position_residual_contributions": [
                {"position_id": "POS1", "residual_variance": 0.5, "source": {"kind": "other"}},
                {"position_id": "POS2", "residual_variance": -0.5, "source": {"kind": "other"}}
            ]
        }))
        .expect("cancelling residual decomposition");
        for by_pos in [false, true] {
            let err = build_credit_vol_report(&cancelling, &model, by_pos)
                .expect_err("cancelling residual rows with non-zero residual_risk must fail");
            assert!(matches!(err, Error::InvalidInput(_)), "{err}");
        }

        // 5. Hedged positive net residual rows (+1.5, -0.5 => sum 1.0) under negative VaR (-2.0):
        //    allocated idiosyncratic risks are [-3.0, +1.0], summing exactly to -2.0.
        let var_hedged: RiskDecomposition = serde_json::from_value(serde_json::json!({
            "total_risk": -3.0,
            "measure": {"var": {"confidence": 0.99}},
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": -1.0,
                 "relative_risk": 0.3333333333333333, "marginal_risk": 0.0}
            ],
            "residual_risk": -2.0,
            "position_factor_contributions": [],
            "position_residual_contributions": [
                {"position_id": "POS1", "residual_variance": 1.5, "source": {"kind": "other"}},
                {"position_id": "POS2", "residual_variance": -0.5, "source": {"kind": "other"}}
            ]
        }))
        .expect("hedged VaR decomposition");
        let report = build_credit_vol_report(&var_hedged, &model, true)
            .expect("hedged VaR report should succeed");
        let rows = report.by_position.expect("by_position rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].position_id.as_str(), "POS1");
        assert!((rows[0].idiosyncratic + 3.0).abs() < 1e-12);
        assert_eq!(rows[1].position_id.as_str(), "POS2");
        assert!((rows[1].idiosyncratic - 1.0).abs() < 1e-12);
        assert!(
            (rows[0].idiosyncratic + rows[1].idiosyncratic - report.idiosyncratic_total).abs()
                < 1e-12
        );
    }
}
