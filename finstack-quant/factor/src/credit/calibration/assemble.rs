use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, nearest_correlation, symmetric_eigen, unflatten_square,
    validate_correlation_matrix, validate_covariance_matrix,
};
use finstack_quant_core::types::IssuerId;

use super::config::{CovarianceStrategy, PanelSpace, VolModelChoice};
use super::statistics::{d_rho_d, ledoit_wolf_cov_and_corr, sample_correlation_flat};
use super::validation::validation_err;
use crate::credit::hierarchy::{
    CreditCalibrationDiagnostics, CreditHierarchySpec, FactorCorrelationMatrix, FactorHistories,
    FitQuality, FoldUpRecord, IssuerBetaMode, IssuerBetaRow, IssuerBetas, LevelAnchor,
    LevelsAtAnchor, VolModel, VolState,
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

fn repaired_sample_cov_and_corr(
    factor_id_order: &[FactorId],
    factor_returns: &BTreeMap<FactorId, Vec<Option<f64>>>,
    stds: &[f64],
    label: &str,
    ridge_alpha: Option<f64>,
) -> Result<(FactorCorrelationMatrix, Vec<f64>)> {
    let n = factor_id_order.len();
    let rho_flat = sample_correlation_flat(factor_id_order, factor_returns)?;
    let mut rho_repaired = if validate_correlation_matrix(&rho_flat, n).is_ok() {
        rho_flat
    } else {
        nearest_correlation(&rho_flat, n, NearestCorrelationOpts::default())
            .map_err(|e| validation_err(format!("{label}: nearest_correlation failed: {e}")))?
    };
    let mut data = d_rho_d(stds, &rho_repaired, n);
    if validate_covariance_matrix(&data, n).is_err() {
        // Projection, marginal rescaling and rounding can leave a negative
        // direction at the PSD boundary. Shift this estimator's correlation
        // by its eigenvalue deficit plus the eigensolver roundoff scale, then
        // restore the unit diagonal before forming the covariance again.
        let (eigenvalues, _) = symmetric_eigen(&rho_repaired, n)?;
        let min = eigenvalues.iter().copied().fold(0.0, f64::min);
        let max = eigenvalues.iter().copied().fold(0.0, f64::max);
        let scale = 1.0 + (n as f64 * f64::EPSILON * max - min);
        for i in 0..n {
            for j in 0..i {
                rho_repaired[i * n + j] /= scale;
                rho_repaired[j * n + i] = rho_repaired[i * n + j];
            }
        }
        data = d_rho_d(stds, &rho_repaired, n);
        validate_covariance_matrix(&data, n)?;
    }
    let corr_data =
        unflatten_square(&rho_repaired, n).map_err(|e| validation_err(e.to_string()))?;
    let corr = FactorCorrelationMatrix::new(factor_id_order.to_vec(), corr_data)
        .map_err(|e| validation_err(format!("{label}: repaired correlation is not valid: {e}")))?;
    if let Some(alpha) = ridge_alpha {
        for i in 0..n {
            data[i * n + i] += alpha;
        }
    }
    Ok((corr, data))
}

/// Assemble `(FactorCorrelationMatrix, FactorModelConfig)` for a given strategy.
///
/// Returns the static correlation matrix and the covariance-embedded config.
pub(super) fn assemble_factor_model_config(
    factor_id_order: &[FactorId],
    factor_variances: &BTreeMap<FactorId, f64>,
    factor_returns: &BTreeMap<FactorId, Vec<Option<f64>>>,
    hierarchy: &CreditHierarchySpec,
    issuer_betas: &[IssuerBetaRow],
    strategy: CovarianceStrategy,
    annualization_factor: f64,
) -> Result<(FactorCorrelationMatrix, FactorModelConfig)> {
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

    // Per-factor standard deviations (sqrt of annualized variances).
    let stds: Vec<f64> = factor_id_order
        .iter()
        .map(|fid| {
            let var = factor_variances.get(fid).copied().unwrap_or(0.0).max(0.0);
            var.sqrt()
        })
        .collect();

    let (static_correlation, cov_data) = match strategy {
        CovarianceStrategy::Diagonal => {
            // Identity correlation; Σ = diag(σ²).
            let corr = FactorCorrelationMatrix::identity(factor_id_order.to_vec());
            let mut data = vec![0.0_f64; n * n];
            for (i, fid) in factor_id_order.iter().enumerate() {
                let var = factor_variances.get(fid).copied().unwrap_or(0.0);
                data[i * n + i] = var.max(0.0);
            }
            (corr, data)
        }
        CovarianceStrategy::Ridge { alpha } => {
            if alpha < 0.0 {
                return Err(validation_err(format!(
                    "Ridge: alpha must be >= 0.0; got {alpha}"
                )));
            }
            // Sample correlation ρ (PSD-repaired if needed); Σ = D·ρ·D + α·I.
            repaired_sample_cov_and_corr(
                factor_id_order,
                factor_returns,
                &stds,
                "Ridge",
                Some(alpha),
            )?
        }
        CovarianceStrategy::FullSampleRepaired => {
            // Sample correlation ρ; repair if not PSD; Σ = D·ρ_repaired·D.
            repaired_sample_cov_and_corr(
                factor_id_order,
                factor_returns,
                &stds,
                "FullSampleRepaired",
                None,
            )?
        }
        CovarianceStrategy::LedoitWolf => {
            // Ledoit-Wolf shrinkage over complete-case observations. Unlike
            // Ridge/FullSampleRepaired, both ρ and the covariance diagonal
            // come from the shrunk estimator; `vol_state` keeps the
            // unregularized vol-model variances for diagnostics. Horizon
            // forecasts scale the calibrated covariance itself.
            let (corr_rows, cov_ann) =
                ledoit_wolf_cov_and_corr(factor_id_order, factor_returns, annualization_factor)?;
            let corr =
                FactorCorrelationMatrix::new(factor_id_order.to_vec(), corr_rows).map_err(|e| {
                    validation_err(format!(
                        "LedoitWolf: derived correlation is not a valid correlation matrix: {e}"
                    ))
                })?;
            (corr, cov_ann)
        }
    };

    let covariance = FactorCovarianceMatrix::new(factor_id_order.to_vec(), cov_data)
        .map_err(|e| validation_err(format!("FactorCovarianceMatrix::new failed: {e}")))?;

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

    Ok((static_correlation, config))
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
    factor_variances: &BTreeMap<FactorId, f64>,
    issuer_betas: &[IssuerBetaRow],
    vol_model: VolModelChoice,
) -> VolState {
    let make_model = |variance: f64| match vol_model {
        VolModelChoice::Sample => VolModel::Sample { variance },
        VolModelChoice::Ewma { .. } => VolModel::Ewma { variance },
    };
    let factors = factor_variances
        .iter()
        .map(|(fid, &var)| (fid.clone(), make_model(var)))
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
    }
}
