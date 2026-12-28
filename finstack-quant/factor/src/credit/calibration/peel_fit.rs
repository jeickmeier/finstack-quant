use finstack_quant_core::math::stats::SimpleLinearFit;
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::types::IssuerId;

use super::config::{BetaShrinkage, CreditCalibrationConfig};
use super::panel::WorkingPanel;
use crate::FactorId;
use crate::credit::factor_id::{CREDIT_GENERIC_FACTOR_ID, bucket_factor_id_from_path};
use crate::credit::hierarchy::{
    BetaSource, FitQuality, IssuerBetaMode, IssuerBetas, LoadingDecision,
};
use crate::credit::peel::{BucketMean, is_folded, residual};

/// Outcome of the PC + per-level peel (steps 4 + 5).
pub(super) struct PeelOutcome {
    pub(super) structural_singletons: BTreeSet<IssuerId>,
    pub(super) loadings: BTreeMap<IssuerId, Vec<LoadingDecision>>,
    /// Calibrated betas per issuer.
    pub(super) betas: BTreeMap<IssuerId, IssuerBetas>,
    /// Adder return series per issuer (length = working panel length).
    pub(super) adder_series: BTreeMap<IssuerId, Vec<Option<f64>>>,
    /// PC-fit quality stats for IssuerBeta issuers.
    pub(super) fit_quality: BTreeMap<IssuerId, FitQuality>,
    /// Per-level fit quality for IssuerBeta issuers, aligned with
    /// `betas.levels` (`None` where no fit ran: folded level or degenerate
    /// regressor). BucketOnly issuers have no entry.
    pub(super) level_fit_quality: BTreeMap<IssuerId, Vec<Option<FitQuality>>>,
    /// Complete working-space factor histories.
    pub(super) factor_returns: BTreeMap<FactorId, Vec<Option<f64>>>,
}

/// Runs the PC + per-level peel over the working panel.
///
/// `weights` are **per-date** bucket weights aligned to the working panel
/// (see [`super::panel::issuer_bucket_weight_series`]): under DTS weighting
/// each date's bucket mean uses that date's contemporaneous DTS, so no
/// as-of information leaks into historical factor construction.
pub(super) fn run_peel(
    config: &CreditCalibrationConfig,
    panel: WorkingPanel,
    modes: &BTreeMap<IssuerId, IssuerBetaMode>,
    bucket_paths: &BTreeMap<IssuerId, Vec<String>>,
    folded: &BTreeMap<IssuerId, Vec<bool>>,
    weights: &BTreeMap<IssuerId, Vec<f64>>,
) -> finstack_quant_core::Result<PeelOutcome> {
    let n = panel.generic.len();
    let num_levels = config.hierarchy.levels.len();

    let mut betas: BTreeMap<IssuerId, IssuerBetas> = BTreeMap::new();
    let mut loadings = BTreeMap::new();
    let mut structural_singletons = BTreeSet::new();
    let mut residuals = panel.issuers;
    let mut fit_quality = BTreeMap::new();
    let mut level_fit_quality = BTreeMap::new();
    let mut factor_returns = BTreeMap::new();
    factor_returns.insert(
        FactorId::new(CREDIT_GENERIC_FACTOR_ID),
        panel.generic.iter().copied().map(Some).collect(),
    );

    if residuals.len() != bucket_paths.len() {
        return Err(Error::Validation(
            "credit panel and bucket universes disagree".into(),
        ));
    }
    for (issuer, values) in &mut residuals {
        if values.len() != n
            || weights.get(issuer).is_none_or(|w| w.len() != n)
            || bucket_paths
                .get(issuer)
                .is_none_or(|p| p.len() != num_levels)
        {
            return Err(Error::Validation(format!(
                "incomplete credit panel for {issuer}"
            )));
        }
        let mode = modes
            .get(issuer)
            .ok_or_else(|| Error::Validation(format!("missing beta mode for {issuer}")))?;
        let pc = match mode {
            IssuerBetaMode::BucketOnly => LoadingDecision::fixed(BetaSource::Elected, 1.0),
            IssuerBetaMode::IssuerBeta => {
                level_fit_quality.insert(issuer.clone(), vec![None; num_levels]);
                select_loading(config, issuer, "generic", &panel.generic, values, None)?
            }
        };
        if let Some(stats) = apply(values, &panel.generic, &pc)? {
            fit_quality.insert(issuer.clone(), stats);
        }
        betas.insert(
            issuer.clone(),
            IssuerBetas {
                pc: pc.applied,
                levels: vec![0.0; num_levels],
            },
        );
        let mut decisions = vec![LoadingDecision::fixed(BetaSource::Folded, 0.0); num_levels + 1];
        decisions[0] = pc;
        loadings.insert(issuer.clone(), decisions);
    }

    let mut scratch = finstack_quant_core::math::scaled::ScaledSum::default();
    let mut active_ancestors: BTreeMap<&str, Vec<&IssuerId>> = BTreeMap::new();
    for k in 0..num_levels {
        let mut buckets: BTreeMap<&str, Vec<&IssuerId>> = BTreeMap::new();
        for (issuer, paths) in bucket_paths {
            if !is_folded(folded, issuer, k) {
                buckets.entry(&paths[k]).or_default().push(issuer);
            }
        }
        for (&name, members) in &buckets {
            // Walk all ancestor prefixes so a folded intermediate level under
            // non-monotonic per-level thresholds cannot hide a non-refining bucket.
            let mut ancestor = name.rsplit_once('.').map(|(parent, _)| parent);
            let mut non_refining = false;
            while let Some(prefix) = ancestor {
                if let Some(parent_members) = active_ancestors.get(prefix) {
                    non_refining = parent_members == members;
                    break;
                }
                ancestor = prefix.rsplit_once('.').map(|(parent, _)| parent);
            }
            // Resolve each member once. Only a refining bucket with a fitted
            // member can consume a leave-one-out predictor. Freeze all its
            // peers before applying any loading, including elected members.
            let needs_peers = members.len() > 1
                && !non_refining
                && members
                    .iter()
                    .any(|id| modes[*id] == IssuerBetaMode::IssuerBeta);
            let rows: Vec<_> = members
                .iter()
                .map(|id| (&residuals[*id], &weights[*id]))
                .collect();
            let mut totals = Vec::new();
            let mut factor = Vec::with_capacity(n);
            let mut observations = Vec::with_capacity(rows.len());
            for t in 0..n {
                observations.extend(rows.iter().map(|(values, weights)| (values[t], weights[t])));
                let bucket = BucketMean::new(observations, &mut scratch)?;
                factor.push(bucket.mean(None)?);
                if needs_peers {
                    totals.push(bucket);
                    observations = Vec::new();
                } else {
                    observations = bucket.into_observations();
                    observations.clear();
                }
            }
            for (idx, &issuer) in members.iter().enumerate() {
                let values = residuals.get_mut(issuer).ok_or_else(|| {
                    Error::Validation(format!("missing pre-step series for {issuer}"))
                })?;
                let decision = if modes[issuer] == IssuerBetaMode::BucketOnly {
                    LoadingDecision::fixed(BetaSource::Elected, 1.0)
                } else {
                    let reason = if members.len() == 1 {
                        Some("no leave-one-out peers")
                    } else if non_refining {
                        Some("non-refining hierarchy level")
                    } else {
                        None
                    };
                    let predictor = if reason.is_none() {
                        totals
                            .iter()
                            .map(|s| s.mean(Some(idx)))
                            .collect::<Result<Vec<_>>>()?
                    } else {
                        Vec::new()
                    };
                    select_loading(config, issuer, name, &predictor, values, reason)?
                };
                if let Some(stats) = apply(values, &factor, &decision)? {
                    let slots = level_fit_quality
                        .get_mut(issuer)
                        .ok_or_else(|| Error::Internal("missing credit diagnostic row".into()))?;
                    slots[k] = Some(stats);
                }
                if members.len() == 1 && decision.applied.to_bits() == 1.0_f64.to_bits() {
                    structural_singletons.insert(issuer.clone());
                }
                betas
                    .get_mut(issuer)
                    .ok_or_else(|| Error::Internal("missing loading row".into()))?
                    .levels[k] = decision.applied;
                loadings
                    .get_mut(issuer)
                    .ok_or_else(|| Error::Internal("missing credit decisions".into()))?[k + 1] =
                    decision;
            }
            let id = bucket_factor_id_from_path(&config.hierarchy, k, name)
                .ok_or_else(|| Error::Validation(format!("invalid credit bucket {name}")))?;
            factor_returns.insert(id, factor.into_iter().map(Some).collect());
        }
        active_ancestors.extend(buckets);
    }
    let adder_series: BTreeMap<IssuerId, Vec<Option<f64>>> = residuals
        .into_iter()
        .map(|(id, col)| (id, col.into_iter().map(Some).collect()))
        .collect();
    Ok(PeelOutcome {
        structural_singletons,
        loadings,
        betas,
        adder_series,
        fit_quality,
        level_fit_quality,
        factor_returns,
    })
}

impl BetaShrinkage {
    pub(crate) fn apply(&self, raw: f64) -> f64 {
        match self {
            Self::None => raw,
            Self::TowardOne { alpha } => (1.0 - alpha) * raw + alpha,
        }
    }
}

/// Only identification failures may fall back to an authorized proxy.
fn select_loading(
    config: &CreditCalibrationConfig,
    issuer: &IssuerId,
    level: &str,
    xs: &[f64],
    ys: &[f64],
    unavailable: Option<&str>,
) -> Result<LoadingDecision> {
    let aligned_count = xs.len();
    let reason = if let Some(reason) = unavailable {
        reason
    } else if aligned_count < 3 {
        "insufficient aligned observations"
    } else if let Some(fit) = SimpleLinearFit::fit(xs, ys)? {
        if fit.is_degenerate_regressor(1e-12) {
            "unidentifiable regressor relative to response"
        } else {
            let raw = fit.slope()?;
            return Ok(LoadingDecision {
                source: BetaSource::Fitted,
                aligned_count,
                raw_slope: Some(raw),
                applied: config.beta_shrinkage.apply(raw),
                reason: None,
            });
        }
    } else {
        "constant predictor"
    };
    if !config.allow_unit_beta_proxy {
        return Err(Error::Validation(format!(
            "issuer {issuer} loading at {level}: {reason}, unit proxy not authorized"
        )));
    }
    Ok(LoadingDecision {
        source: BetaSource::UnitProxy,
        aligned_count,
        raw_slope: None,
        applied: 1.0,
        reason: Some(reason.to_string()),
    })
}

/// Residual RMS and signed R² use the inclusive application factor.
fn apply(ys: &mut [f64], xs: &[f64], decision: &LoadingDecision) -> Result<Option<FitQuality>> {
    use finstack_quant_core::math::{
        scaled::ScaledFloat, stats::CenterScale, summation::scaled_rms,
    };
    if ys.len() != xs.len() {
        return Err(finstack_quant_core::InputError::DimensionMismatch.into());
    }
    let response = if decision.source == BetaSource::Fitted {
        Some(CenterScale::fit(ys)?)
    } else {
        None
    };
    for (y, &x) in ys.iter_mut().zip(xs) {
        *y = residual(*y, decision.applied, x)?;
    }
    let Some(centered) = response else {
        return Ok(None);
    };
    let residual_std = scaled_rms(ys)?;
    let r_squared = if centered.is_constant() {
        0.0
    } else {
        let scale = centered
            .population_std_scaled()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(|| Error::Internal("missing application dispersion".into()))?;
        let ratio = ScaledFloat::new(residual_std)
            .div_scaled(ScaledFloat::normalize(scale, centered.exponent()))
            .to_f64()?;
        let r2 = (-ratio).mul_add(ratio, 1.0);
        if !r2.is_finite() {
            return Err(Error::Internal(
                "credit application R² outside binary64 range".into(),
            ));
        }
        r2
    };
    Ok(Some(FitQuality {
        r_squared,
        residual_std,
        n_obs: ys.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_batched_pass_per_stage_and_preserved_dominant_peer_fit() {
        use crate::credit::hierarchy::{CreditHierarchySpec, HierarchyDimension};
        let config = CreditCalibrationConfig {
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            ..CreditCalibrationConfig::default()
        };
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let c = IssuerId::new("C");
        // All responses are orthogonal to generic [1,-2,1]. The pre-step
        // peer slopes against time are 1 and 3, hence A's slope against
        // their equal mean is 2. B and C see A's *unpeeled* slope 4.
        let panel = WorkingPanel {
            generic: vec![1., -2., 1.],
            issuers: BTreeMap::from([
                (a.clone(), vec![4., 8., 12.]),
                (b.clone(), vec![1., 2., 3.]),
                (c.clone(), vec![3., 6., 9.]),
            ]),
        };
        let modes = panel
            .issuers
            .keys()
            .map(|id| (id.clone(), IssuerBetaMode::IssuerBeta))
            .collect();
        let paths = panel
            .issuers
            .keys()
            .map(|id| (id.clone(), vec!["IG".to_string()]))
            .collect();
        let weights = BTreeMap::from([
            (a.clone(), vec![1e300; 3]),
            (b.clone(), vec![1.; 3]),
            (c.clone(), vec![1.; 3]),
        ]);
        let result = run_peel(&config, panel, &modes, &paths, &BTreeMap::new(), &weights).unwrap();
        assert_eq!(result.loadings[&a][1].raw_slope, Some(2.0));
        assert_eq!(result.loadings[&b][1].raw_slope, Some(0.25));
        assert_eq!(result.loadings[&c][1].raw_slope, Some(0.75));
        assert_eq!(result.adder_series[&a], [Some(-4.), Some(-8.), Some(-12.)]);
    }

    #[test]
    fn late_fitted_member_sees_elected_rows_before_the_bucket_peel() {
        use crate::credit::hierarchy::{CreditHierarchySpec, HierarchyDimension};
        let config = CreditCalibrationConfig {
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            ..Default::default()
        };
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let c = IssuerId::new("C");
        // Elected A and B leave [1,2,3] and [3,6,9] after applying
        // the generic. Their frozen mean [2,4,6] gives C a slope of 2.
        let panel = WorkingPanel {
            generic: vec![1., -2., 1.],
            issuers: BTreeMap::from([
                (a.clone(), vec![2., 0., 4.]),
                (b.clone(), vec![4., 4., 10.]),
                (c.clone(), vec![4., 8., 12.]),
            ]),
        };
        let modes = BTreeMap::from([
            (a.clone(), IssuerBetaMode::BucketOnly),
            (b.clone(), IssuerBetaMode::BucketOnly),
            (c.clone(), IssuerBetaMode::IssuerBeta),
        ]);
        let paths = panel
            .issuers
            .keys()
            .map(|id| (id.clone(), vec!["IG".to_string()]))
            .collect();
        let weights = BTreeMap::from([
            (a.clone(), vec![1.; 3]),
            (b, vec![1.; 3]),
            (c.clone(), vec![1e300; 3]),
        ]);
        let result = run_peel(&config, panel, &modes, &paths, &BTreeMap::new(), &weights).unwrap();
        assert_eq!(result.loadings[&a][1].source, BetaSource::Elected);
        assert_eq!(result.loadings[&c][1].raw_slope, Some(2.0));
        assert_eq!(result.adder_series[&c], [Some(-4.), Some(-8.), Some(-12.)]);
    }

    #[test]
    fn generic_fit_subtracts_only_loading_and_preserves_signed_quality() {
        let xs = [-1.0, 0.0, 1.0];
        let ys = [8.0, 10.0, 12.0];
        let id = IssuerId::new("A");
        let config = CreditCalibrationConfig::default();
        let fit = select_loading(&config, &id, "generic", &xs, &ys, None).unwrap();
        assert_eq!(fit.raw_slope, Some(2.0));
        assert_eq!(fit.applied, 2.0);
        let mut peeled = ys;
        let q = apply(&mut peeled, &xs, &fit).unwrap().unwrap();
        assert_eq!(q.residual_std, 10.0);
        assert!((q.r_squared + 36.5).abs() < 1e-13);
        assert_eq!(peeled, [10.0, 10.0, 10.0]);
    }

    #[test]
    fn core_slope_preserves_cancellation_and_credit_enforces_identifiability() {
        let x = [0., 1., -1.];
        let y = [1e308, 0., 1.];
        // The extreme response is at the exact predictor mean. Its
        // contribution to the centered cross-product is zero.
        let core = SimpleLinearFit::fit(&x, &y).unwrap().unwrap();
        assert_eq!(core.slope().unwrap(), -0.5);
        let config = CreditCalibrationConfig::default();
        let id = IssuerId::new("A");
        // A numerical answer alone does not clear the credit relative
        // dispersion gate. Tiny but proportionate variation does.
        assert!(select_loading(&config, &id, "generic", &x, &y, None).is_err());
        let tiny = select_loading(
            &config,
            &id,
            "generic",
            &[0., 1e-210, -1e-210],
            &[0., 2e-210, -2e-210],
            None,
        )
        .unwrap();
        assert_eq!(tiny.raw_slope, Some(2.0));
        let elected = CreditCalibrationConfig {
            allow_unit_beta_proxy: true,
            ..config
        };
        // Slope underflows. Authorization must not swallow numerical errors.
        assert!(
            select_loading(
                &elected,
                &id,
                "generic",
                &[0., 1e210, -1e210],
                &[0., 2e-210, -2e-210],
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn identification_requires_an_explicit_proxy() {
        let id = IssuerId::new("A");
        let mut config = CreditCalibrationConfig::default();
        assert!(select_loading(&config, &id, "generic", &[0.0, 1.0], &[2.0, 3.0], None).is_err());
        config.allow_unit_beta_proxy = true;
        let proxy =
            select_loading(&config, &id, "generic", &[1.0; 3], &[2.0, 3.0, 4.0], None).unwrap();
        assert_eq!(proxy.source, BetaSource::UnitProxy);
        assert_eq!(proxy.reason.as_deref(), Some("constant predictor"));
        let zero = select_loading(
            &config,
            &id,
            "generic",
            &[0.0, 1e-120, 2e-120],
            &[7.0; 3],
            None,
        )
        .unwrap();
        assert_eq!(zero.source, BetaSource::Fitted);
        assert_eq!(zero.raw_slope, Some(0.0));
    }

    #[test]
    fn non_refining_check_walks_past_folded_intermediate_level() {
        use crate::credit::hierarchy::{CreditHierarchySpec, HierarchyDimension};
        let config = CreditCalibrationConfig {
            hierarchy: CreditHierarchySpec {
                levels: vec![
                    HierarchyDimension::Rating,
                    HierarchyDimension::Region,
                    HierarchyDimension::Sector,
                ],
            },
            allow_unit_beta_proxy: true,
            ..CreditCalibrationConfig::default()
        };
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let panel = WorkingPanel {
            generic: vec![1.0, -2.0, 1.0],
            issuers: BTreeMap::from([
                (a.clone(), vec![1.0, 2.0, 3.0]),
                (b.clone(), vec![2.0, 4.0, 6.0]),
            ]),
        };
        let modes = BTreeMap::from([
            (a.clone(), IssuerBetaMode::IssuerBeta),
            (b.clone(), IssuerBetaMode::IssuerBeta),
        ]);
        let paths = BTreeMap::from([
            (
                a.clone(),
                vec!["IG".into(), "IG.EU".into(), "IG.EU.FIN".into()],
            ),
            (
                b.clone(),
                vec!["IG".into(), "IG.EU".into(), "IG.EU.FIN".into()],
            ),
        ]);
        // Level 1 is folded while levels 0 and 2 stay active with identical membership.
        let folded = BTreeMap::from([
            (a.clone(), vec![false, true, false]),
            (b.clone(), vec![false, true, false]),
        ]);
        let weights = BTreeMap::from([(a.clone(), vec![1.0; 3]), (b.clone(), vec![1.0; 3])]);
        let result = run_peel(&config, panel, &modes, &paths, &folded, &weights).unwrap();
        assert_eq!(result.loadings[&a][3].source, BetaSource::UnitProxy);
        assert_eq!(
            result.loadings[&a][3].reason.as_deref(),
            Some("non-refining hierarchy level")
        );
        assert_eq!(result.loadings[&b][3].source, BetaSource::UnitProxy);
        assert_eq!(
            result.loadings[&b][3].reason.as_deref(),
            Some("non-refining hierarchy level")
        );
    }
}
