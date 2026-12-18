use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, nearest_correlation, pearson_correlation_matrix,
    validate_correlation_matrix,
};
use finstack_quant_core::math::summation::scaled_norm;
use finstack_quant_core::types::IssuerId;

use super::config::{CorrelationRepairConfig, CovarianceStrategy, PanelSpace, VolModelChoice};
use super::statistics::{AlignedFactorChanges, d_rho_d, ledoit_wolf_cov};
use super::validation::validation_err;
use crate::credit::hierarchy::{
    CovarianceCalibrationDiagnostics, CreditCalibrationDiagnostics, CreditHierarchySpec, DateRange,
    FactorCorrelationMatrix, FactorHistories, FitQuality, FoldUpRecord, IssuerBetaMode,
    IssuerBetaRow, IssuerBetas, LevelAnchor, LevelsAtAnchor, VolModel, VolState,
};
use crate::matching::MatchingConfig;
use crate::matching::{CREDIT_GENERIC_FACTOR_ID, CreditHierarchicalConfig};
use crate::{
    FactorCovarianceMatrix, FactorDefinition, FactorId, FactorModelConfig, FactorType,
    MarketMapping,
};

/// Anchor-step output: anchor levels + per-issuer adder values at as_of.
pub(super) struct AnchorOutcome {
    pub(super) levels: LevelsAtAnchor,
    pub(super) adder: BTreeMap<IssuerId, f64>,
}

/// Step 7: anchor levels at as_of (level space, not return space).
///
/// Reuses [`crate::credit::peel::peel_single_observation`] directly with the
/// calibrated betas from steps 4–5 and the bucket paths pre-computed during
/// inventory construction.
pub(super) fn anchor_levels(
    hierarchy: &CreditHierarchySpec,
    as_of_spreads: &BTreeMap<IssuerId, f64>,
    bucket_paths: &BTreeMap<IssuerId, Vec<String>>,
    generic_at_asof: f64,
    betas: &BTreeMap<IssuerId, IssuerBetas>,
    folded: &BTreeMap<IssuerId, Vec<bool>>,
    weights: &BTreeMap<IssuerId, f64>,
) -> AnchorOutcome {
    let num_levels = hierarchy.levels.len();
    let betas_ref: BTreeMap<&IssuerId, &IssuerBetas> = betas.iter().collect();
    let peel =
        crate::credit::peel::peel_single_observation(crate::credit::peel::PeelSingleObservation {
            observed_spreads: as_of_spreads,
            observed_generic: generic_at_asof,
            betas: &betas_ref,
            bucket_paths,
            folded,
            num_levels,
            weights,
        });
    let by_level: Vec<LevelAnchor> = peel
        .by_level
        .into_iter()
        .enumerate()
        .map(|(k, values)| LevelAnchor {
            level_index: k,
            dimension: hierarchy.levels[k].clone(),
            values,
        })
        .collect();

    AnchorOutcome {
        levels: LevelsAtAnchor {
            pc: generic_at_asof,
            by_level,
        },
        adder: peel.adder,
    }
}

/// Canonical factor ID order: PC first, then bucket factors sorted lexicographically.
pub(super) fn build_factor_id_order(
    factor_returns: &BTreeMap<FactorId, Vec<Option<f64>>>,
) -> Vec<FactorId> {
    let pc = FactorId::new(CREDIT_GENERIC_FACTOR_ID);
    let mut buckets: Vec<FactorId> = factor_returns
        .keys()
        .filter(|f| f.as_str() != CREDIT_GENERIC_FACTOR_ID)
        .cloned()
        .collect();
    buckets.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut order = Vec::with_capacity(1 + buckets.len());
    order.push(pc);
    order.extend(buckets);
    order
}

pub(super) fn repair_correlation_if_needed(
    rho_raw: Vec<f64>,
    k: usize,
    repair: CorrelationRepairConfig,
    label: &str,
) -> Result<(Vec<f64>, bool, Option<f64>)> {
    if validate_correlation_matrix(&rho_raw, k).is_ok() {
        return Ok((rho_raw, false, None));
    }
    let repaired = nearest_correlation(
        &rho_raw,
        k,
        NearestCorrelationOpts {
            max_iter: repair.max_iter,
            tol: repair.tol,
        },
    )
    .map_err(|e| validation_err(format!("{label}: nearest_correlation failed: {e}")))?;

    let diffs: Vec<f64> = repaired.iter().zip(&rho_raw).map(|(a, b)| a - b).collect();
    let dist = scaled_norm(&diffs)?;
    if dist > repair.max_distance {
        return Err(validation_err(format!(
            "{label}: PSD correlation repair distance {dist:.6} exceeds max_distance {}",
            repair.max_distance
        )));
    }
    Ok((repaired, true, Some(dist)))
}

struct SampleCovarianceOutcome {
    data: Vec<f64>,
    repair_applied: bool,
    repair_distance: Option<f64>,
    pre_ridge_correlation: Option<FactorCorrelationMatrix>,
}

fn sample_or_repaired_covariance(
    aligned: &AlignedFactorChanges,
    factor_variances: &BTreeMap<FactorId, f64>,
    repair: CorrelationRepairConfig,
    ridge_alpha: Option<f64>,
    label: &str,
) -> Result<SampleCovarianceOutcome> {
    let n = aligned.factor_ids.len();
    let mut stds = Vec::with_capacity(n);
    let mut positive_indices = Vec::new();
    for (idx, fid) in aligned.factor_ids.iter().enumerate() {
        let var = *factor_variances.get(fid).ok_or_else(|| {
            validation_err(format!(
                "{label}: missing standalone variance for factor {}",
                fid.as_str()
            ))
        })?;
        if var > 0.0 {
            stds.push(var.sqrt());
            positive_indices.push(idx);
        } else {
            stds.push(0.0);
        }
    }

    let mut full_corr = vec![vec![None; n]; n];
    let mut repair_applied = false;
    let mut repair_distance: Option<f64> = None;

    let cov_data = if positive_indices.is_empty() {
        vec![0.0_f64; n * n]
    } else {
        let k = positive_indices.len();
        let pos_cols: Vec<&[f64]> = positive_indices
            .iter()
            .map(|&idx| aligned.columns[idx].as_slice())
            .collect();
        let rho_raw = pearson_correlation_matrix(&pos_cols).map_err(|e| {
            validation_err(format!(
                "{label}: undefined sample Pearson correlation among positive-variance factors: {e}"
            ))
        })?;

        let (rho_pos, applied, dist) = repair_correlation_if_needed(rho_raw, k, repair, label)?;
        repair_applied = applied;
        repair_distance = dist;

        let mut rho_full = vec![0.0_f64; n * n];
        for (ai, &i) in positive_indices.iter().enumerate() {
            for (aj, &j) in positive_indices.iter().enumerate() {
                let entry = rho_pos[ai * k + aj];
                rho_full[i * n + j] = entry;
                full_corr[i][j] = Some(entry);
            }
        }
        d_rho_d(&stds, &rho_full, n)
    };

    let mut data = cov_data;
    let pre_ridge_correlation = if let Some(alpha) = ridge_alpha {
        let corr = FactorCorrelationMatrix::new(aligned.factor_ids.clone(), full_corr)
            .map_err(|e| validation_err(format!("{label}: pre-ridge correlation invalid: {e}")))?;
        for i in 0..n {
            data[i * n + i] += alpha;
        }
        Some(corr)
    } else {
        None
    };

    Ok(SampleCovarianceOutcome {
        data,
        repair_applied,
        repair_distance,
        pre_ridge_correlation,
    })
}

pub(super) struct AssembleFactorModelInput<'a> {
    pub(super) aligned: &'a AlignedFactorChanges,
    pub(super) factor_variances: &'a BTreeMap<FactorId, f64>,
    pub(super) observation_span: Option<DateRange>,
    pub(super) vol_model: VolModelChoice,
    pub(super) hierarchy: &'a CreditHierarchySpec,
    pub(super) issuer_betas: &'a [IssuerBetaRow],
    pub(super) strategy: CovarianceStrategy,
    pub(super) correlation_repair: CorrelationRepairConfig,
    pub(super) annualization_factor: f64,
}

/// Assemble `(FactorCorrelationMatrix, FactorModelConfig, CovarianceCalibrationDiagnostics)`
/// for a given covariance strategy.
pub(super) fn assemble_factor_model_config(
    input: AssembleFactorModelInput<'_>,
) -> Result<(
    FactorCorrelationMatrix,
    FactorModelConfig,
    CovarianceCalibrationDiagnostics,
)> {
    let AssembleFactorModelInput {
        aligned,
        factor_variances,
        observation_span,
        vol_model,
        hierarchy,
        issuer_betas,
        strategy,
        correlation_repair,
        annualization_factor,
    } = input;

    let factor_id_order = &aligned.factor_ids;
    let mut factors = Vec::with_capacity(factor_id_order.len());
    for fid in factor_id_order {
        // Empty curve_ids are an honest no-op for hierarchy-derived factors;
        // downstream attribution uses the credit hierarchical matcher rather
        // than these placeholder curve mappings.
        factors.push(FactorDefinition {
            id: fid.clone(),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![],
                units: BumpUnits::RateBp,
            },
            description: None,
        });
    }

    let n = factor_id_order.len();
    let mut repair_applied = false;
    let mut repair_distance: Option<f64> = None;
    let mut max_repair_distance: Option<f64> = None;
    let mut shrinkage_intensity: Option<f64> = None;
    let mut pre_ridge_correlation: Option<FactorCorrelationMatrix> = None;

    let (strategy_name, cov_data) = match strategy {
        CovarianceStrategy::Diagonal => {
            let mut data = vec![0.0_f64; n * n];
            for (i, fid) in factor_id_order.iter().enumerate() {
                let var = *factor_variances.get(fid).ok_or_else(|| {
                    validation_err(format!(
                        "Diagonal: missing standalone variance for factor {}",
                        fid.as_str()
                    ))
                })?;
                data[i * n + i] = var;
            }
            ("diagonal", data)
        }
        CovarianceStrategy::Ridge { alpha } => {
            if !alpha.is_finite() || alpha < 0.0 {
                return Err(validation_err(format!(
                    "Ridge: alpha must be finite and >= 0.0; got {alpha}"
                )));
            }
            max_repair_distance = Some(correlation_repair.max_distance);
            let outcome = sample_or_repaired_covariance(
                aligned,
                factor_variances,
                correlation_repair,
                Some(alpha),
                "Ridge",
            )?;
            repair_applied = outcome.repair_applied;
            repair_distance = outcome.repair_distance;
            pre_ridge_correlation = outcome.pre_ridge_correlation;
            ("ridge", outcome.data)
        }
        CovarianceStrategy::FullSampleRepaired => {
            max_repair_distance = Some(correlation_repair.max_distance);
            let outcome = sample_or_repaired_covariance(
                aligned,
                factor_variances,
                correlation_repair,
                None,
                "FullSampleRepaired",
            )?;
            repair_applied = outcome.repair_applied;
            repair_distance = outcome.repair_distance;
            ("full_sample_repaired", outcome.data)
        }
        CovarianceStrategy::LedoitWolf => {
            let (delta, cov_ann) = ledoit_wolf_cov(aligned, annualization_factor)?;
            shrinkage_intensity = Some(delta);
            ("ledoit_wolf", cov_ann)
        }
    };

    let covariance = FactorCovarianceMatrix::new(factor_id_order.to_vec(), cov_data)
        .map_err(|e| validation_err(format!("FactorCovarianceMatrix::new failed: {e}")))?;
    let static_correlation =
        FactorCorrelationMatrix::from_covariance(&covariance).map_err(|e| {
            validation_err(format!("{strategy_name}: derived correlation invalid: {e}"))
        })?;

    let matching = MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: Default::default(),
        hierarchy: hierarchy.clone(),
        issuer_betas: issuer_betas.to_vec(),
        // Calibrated artifacts know their issuer universe; a missing
        // issuer-id meta key on a credit position is a data gap that must
        // surface rather than silently proxy to PC-only.
        require_issuer_id: true,
    });

    let config = FactorModelConfig {
        factors,
        covariance,
        matching,

        risk_measure: Default::default(),
        bump_config: None,
        // Calibrated artifacts explicitly select Warn: a runtime issuer
        // matching a bucket outside their factor universe is surfaced as a
        // data gap without rejecting the exploratory analysis.
        unmatched_policy: Some(crate::UnmatchedPolicy::Warn),
    };

    let cov_diag = CovarianceCalibrationDiagnostics {
        strategy: strategy_name.to_owned(),
        observation_count: aligned.n_obs,
        observation_span,
        annualization_factor,
        vol_model,
        repair_applied,
        repair_distance,
        max_repair_distance,
        shrinkage_intensity,
        pre_ridge_correlation,
        standalone_factor_variances: factor_variances.clone(),
    };

    Ok((static_correlation, config, cov_diag))
}

pub(super) fn build_factor_histories(
    dates: &[Date],
    space: &PanelSpace,
    factor_returns: &BTreeMap<FactorId, Vec<Option<f64>>>,
) -> Result<FactorHistories> {
    // Returns: histories align to dates[1..]. Levels: histories align to dates.
    let aligned_dates = match space {
        PanelSpace::Returns => dates.iter().skip(1).copied().collect::<Vec<_>>(),
        PanelSpace::Levels => dates.to_vec(),
    };
    // Histories are the official dense bp series. Task-1 completeness
    // guarantees every date is a real observation — do not 0-fill gaps.
    let mut values: BTreeMap<FactorId, Vec<f64>> = BTreeMap::new();
    for (fid, series) in factor_returns {
        let mut dense = Vec::with_capacity(series.len());
        for (t, value) in series.iter().enumerate() {
            let Some(v) = value else {
                return Err(validation_err(format!(
                    "CreditCalibrator: factor {} is missing an observation at \
                     history index {t}; factor histories must be a complete \
                     dense bp series",
                    fid.as_str()
                )));
            };
            dense.push(*v);
        }
        values.insert(fid.clone(), dense);
    }
    Ok(FactorHistories {
        dates: aligned_dates,
        values,
    })
}

pub(super) fn build_vol_state(
    covariance: &FactorCovarianceMatrix,
    issuer_betas: &[IssuerBetaRow],
    vol_model: VolModelChoice,
) -> VolState {
    let make_model = |variance: f64| match vol_model {
        VolModelChoice::Sample => VolModel::Sample { variance },
        VolModelChoice::Ewma { .. } => VolModel::Ewma { variance },
    };
    let factors = covariance
        .factor_ids()
        .iter()
        .enumerate()
        .map(|(i, fid)| (fid.clone(), make_model(covariance.variance_at(i))))
        .collect();
    let idiosyncratic = issuer_betas
        .iter()
        .map(|row| {
            (
                row.issuer_id.clone(),
                make_model(row.adder_vol_annualized.powi(2)),
            )
        })
        .collect();
    VolState {
        factors,
        idiosyncratic,
    }
}

pub(super) fn build_diagnostics(
    modes: &BTreeMap<IssuerId, IssuerBetaMode>,
    bucket_sizes_per_level: Vec<BTreeMap<String, usize>>,
    fold_ups: Vec<FoldUpRecord>,
    fit_quality: &BTreeMap<IssuerId, FitQuality>,
    tag_taxonomy: BTreeMap<String, BTreeSet<String>>,
    covariance: CovarianceCalibrationDiagnostics,
) -> CreditCalibrationDiagnostics {
    let mut mode_counts: BTreeMap<String, usize> = BTreeMap::new();
    mode_counts.insert("issuer_beta".to_owned(), 0);
    mode_counts.insert("bucket_only".to_owned(), 0);
    for mode in modes.values() {
        let key = match mode {
            IssuerBetaMode::IssuerBeta => "issuer_beta",
            IssuerBetaMode::BucketOnly => "bucket_only",
        };
        *mode_counts.entry(key.to_owned()).or_insert(0) += 1;
    }

    // R² histogram: 5 bins [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]. Values < 0 fall into
    // the lowest bin; values > 1 (rare in OLS but possible if mean-shifted) fall
    // into the highest. Bin keys are stable strings for deterministic JSON.
    let r_squared_histogram = if fit_quality.is_empty() {
        None
    } else {
        let mut hist: BTreeMap<String, usize> = BTreeMap::new();
        for label in [
            "[0.0,0.2)",
            "[0.2,0.4)",
            "[0.4,0.6)",
            "[0.6,0.8)",
            "[0.8,1.0]",
        ] {
            hist.insert(label.to_owned(), 0);
        }
        for fq in fit_quality.values() {
            let r2 = fq.r_squared.clamp(0.0, 1.0);
            let key = if r2 < 0.2 {
                "[0.0,0.2)"
            } else if r2 < 0.4 {
                "[0.2,0.4)"
            } else if r2 < 0.6 {
                "[0.4,0.6)"
            } else if r2 < 0.8 {
                "[0.6,0.8)"
            } else {
                "[0.8,1.0]"
            };
            *hist.entry(key.to_owned()).or_insert(0) += 1;
        }
        Some(hist)
    };

    CreditCalibrationDiagnostics {
        mode_counts,
        bucket_sizes_per_level,
        fold_ups,
        r_squared_histogram,
        tag_taxonomy,
        covariance: Some(covariance),
    }
}
