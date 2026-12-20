use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::Result;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::{CenterScale, mean};
use finstack_quant_core::types::IssuerId;

use super::config::{CreditCalibrationConfig, VolModelChoice};
use super::validation::validation_err;
use crate::FactorId;
use crate::credit::hierarchy::{AdderVolSource, ResidualUnavailable};

/// Complete aligned panel of basis-point factor changes (`n_obs >= 2`).
pub(super) struct AlignedFactorChanges {
    pub(super) factor_ids: Vec<FactorId>,
    pub(super) columns: Vec<Vec<f64>>,
    pub(super) n_obs: usize,
}

impl AlignedFactorChanges {
    /// Validate and materialize one complete aligned matrix of bp factor changes.
    pub(super) fn from_factor_returns(
        factor_id_order: &[FactorId],
        factor_returns: &BTreeMap<FactorId, Vec<Option<f64>>>,
    ) -> Result<Self> {
        let mut columns = Vec::with_capacity(factor_id_order.len());
        let mut expected_len: Option<usize> = None;

        for fid in factor_id_order {
            let series = factor_returns.get(fid).ok_or_else(|| {
                validation_err(format!(
                    "CreditCalibrator: missing return series for active factor {}",
                    fid.as_str()
                ))
            })?;
            match expected_len {
                None => expected_len = Some(series.len()),
                Some(len) if series.len() != len => {
                    return Err(validation_err(format!(
                        "CreditCalibrator: factor {} has {} change rows, expected {len}",
                        fid.as_str(),
                        series.len()
                    )));
                }
                _ => {}
            }
            if series.len() < 2 {
                return Err(validation_err(format!(
                    "CreditCalibrator: active factor {} requires at least 2 aligned bp changes, got {}",
                    fid.as_str(),
                    series.len()
                )));
            }
            let mut col = Vec::with_capacity(series.len());
            for (t, value) in series.iter().enumerate() {
                let Some(v) = value else {
                    return Err(validation_err(format!(
                        "CreditCalibrator: active factor {} has incomplete bp change at index {t}",
                        fid.as_str()
                    )));
                };
                if !v.is_finite() {
                    return Err(validation_err(format!(
                        "CreditCalibrator: active factor {} has non-finite bp change {v} at index {t}",
                        fid.as_str()
                    )));
                }
                col.push(*v);
            }
            columns.push(col);
        }

        Ok(Self {
            factor_ids: factor_id_order.to_vec(),
            columns,
            n_obs: expected_len.unwrap_or(0),
        })
    }
}

#[cfg(test)]
thread_local! {
    static PEER_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Collect only qualified issuer histories before assigning any proxy. Both
/// elected and fitted issuers are eligible. Neither overrides nor previously
/// assigned proxies can contribute to any peer pool.
pub(super) fn residual_volatilities(
    changes: &BTreeMap<IssuerId, Vec<Option<f64>>>,
    structural_singletons: &BTreeSet<IssuerId>,
    bucket_paths: &BTreeMap<IssuerId, Vec<String>>,
    overrides: &BTreeMap<IssuerId, f64>,
    config: &CreditCalibrationConfig,
) -> Result<BTreeMap<IssuerId, (f64, AdderVolSource)>> {
    let mut resolved = BTreeMap::new();
    let mut unavailable = Vec::new();
    for (issuer, series) in changes {
        let (vol, source) = if let Some(&vol) = overrides.get(issuer) {
            (vol, AdderVolSource::CallerSupplied)
        } else if structural_singletons.contains(issuer) {
            unavailable.push((issuer, ResidualUnavailable::Singleton));
            continue;
        } else {
            let values: Vec<_> = series.iter().flatten().copied().collect();
            if values.len() < 2 {
                unavailable.push((issuer, ResidualUnavailable::InsufficientHistory));
                continue;
            }
            let annualization = config.panel_frequency.annualization_factor();
            let variance = match config.vol_model {
                VolModelChoice::Sample => sample_variance_scaled(&values, annualization)?,
                VolModelChoice::Ewma { lambda } => {
                    ewma_variance_scaled(&values, lambda, annualization)?
                }
            };
            (
                variance.sqrt()?.checked_value()?,
                AdderVolSource::FromHistory,
            )
        };
        resolved.insert(issuer.clone(), (vol, source));
    }
    let Some(&(first, reason)) = unavailable.first() else {
        return Ok(resolved);
    };
    let minimum = config.min_residual_peers.ok_or_else(|| {
        validation_err(format!(
            "CreditCalibrator: issuer {:?} residual history unavailable ({reason:?}), peer selection disabled",
            first.as_str()
        ))
    })?;

    // Build each arithmetic mean once in issuer order. The preselected set
    // has no overlap with unavailable, so the issuer itself is never a peer.
    let mut buckets = BTreeMap::<&str, Vec<f64>>::new();
    let mut global = Vec::new();
    for (issuer, (vol, source)) in &resolved {
        if *source != AdderVolSource::FromHistory {
            continue;
        }
        if config.allow_global_residual_proxy {
            global.push(*vol);
        }
        for path in bucket_paths.get(issuer).into_iter().flatten() {
            buckets.entry(path).or_default().push(*vol);
        }
    }
    let pool = |values: &[f64]| -> Result<Option<(f64, usize)>> {
        if values.len() >= minimum {
            let vol = mean(values)?.ok_or_else(|| validation_err("empty residual peer pool"))?;
            Ok(Some((vol, values.len())))
        } else {
            Ok(None)
        }
    };
    let mut eligible = BTreeMap::new();
    for (path, values) in buckets {
        if let Some(summary) = pool(&values)? {
            eligible.insert(path, summary);
        }
    }
    let global = pool(&global)?;
    for (issuer, reason) in unavailable {
        let peer = bucket_paths.get(issuer).and_then(|paths| {
            paths.iter().rev().find_map(|path| {
                #[cfg(test)]
                PEER_PROBES.set(PEER_PROBES.get() + 1);
                eligible.get(path.as_str()).map(|&(vol, eligible_count)| {
                    (
                        vol,
                        AdderVolSource::BucketPeerProxy {
                            peer_bucket: path.clone(),
                            eligible_count,
                            reason,
                        },
                    )
                })
            })
        });
        let chosen = peer
            .or_else(|| {
                global.map(|(vol, eligible_count)| {
                    (vol, AdderVolSource::GlobalPeerProxy { eligible_count, reason })
                })
            })
            .ok_or_else(|| {
                validation_err(format!(
                    "CreditCalibrator: issuer {:?} residual history unavailable ({reason:?}), no authorized residual volatility source meets minimum {minimum}",
                    issuer.as_str()
                ))
            })?;
        resolved.insert(issuer.clone(), chosen);
    }
    Ok(resolved)
}

fn sample_variance_scaled(values: &[f64], annualization: f64) -> Result<ScaledFloat> {
    let centered = CenterScale::fit(values)?;
    let variance = centered.sample_variance_scaled().ok_or_else(|| {
        validation_err("CreditCalibrator: sample variance requires at least 2 observations")
    })?;
    Ok(ScaledFloat::normalize(variance, 2 * centered.exponent())
        .mul_scaled(ScaledFloat::new(annualization)))
}

/// Annualize in the fitted binary coordinates before rounding to bp².
pub(super) fn sample_variance_annualized(values: &[f64], annualization: f64) -> Result<f64> {
    sample_variance_scaled(values, annualization)?.checked_value()
}

/// RiskMetrics finite, oldest-first zero-mean second moment. The weighted
/// square sum retains its own exponent through every decay. Forming λ^k
/// first can remove a large early move even when its contribution is finite.
fn ewma_variance_scaled(values: &[f64], lambda: f64, annualization: f64) -> Result<ScaledFloat> {
    if values.len() < 2 {
        return Err(validation_err(
            "CreditCalibrator: EWMA variance requires at least 2 observations",
        ));
    }
    if !(0.0 < lambda && lambda < 1.0) {
        return Err(validation_err(
            "CreditCalibrator: EWMA lambda must be strictly in (0,1)",
        ));
    }
    let decay = ScaledFloat::new(lambda);
    let mut mass = 0.0;
    let mut sum = ScaledFloat::new(0.0);
    for &r in values {
        if !r.is_finite() {
            return Err(validation_err(
                "CreditCalibrator: EWMA observation must be finite",
            ));
        }
        let movement = ScaledFloat::new(r);
        sum = sum
            .mul_scaled(decay)
            .add_scaled(movement.mul_scaled(movement));
        mass = lambda.mul_add(mass, 1.0);
    }
    Ok(sum
        .mul_scaled(ScaledFloat::new(annualization))
        .div_scaled(ScaledFloat::new(mass)))
}

pub(super) fn ewma_variance_annualized(
    values: &[f64],
    lambda: f64,
    annualization: f64,
) -> Result<f64> {
    ewma_variance_scaled(values, lambda, annualization)?.checked_value()
}

/// Step 8: per-factor annualized variance under the configured vol model on aligned bp changes.
pub(super) fn factor_variances(
    aligned: &AlignedFactorChanges,
    vol_model: VolModelChoice,
    annualization_factor: f64,
) -> Result<BTreeMap<FactorId, f64>> {
    let mut out = BTreeMap::new();
    for (fid, series) in aligned.factor_ids.iter().zip(&aligned.columns) {
        let var = match vol_model {
            VolModelChoice::Sample => sample_variance_annualized(series, annualization_factor)?,
            VolModelChoice::Ewma { lambda } => {
                ewma_variance_annualized(series, lambda, annualization_factor)?
            }
        };
        out.insert(fid.clone(), var);
    }
    Ok(out)
}

/// Compute Σ = D · ρ · D from the elected variances and a flat correlation
/// matrix. Keep the original diagonal. Multiplying two separately rounded
/// standard deviations can violate Cauchy–Schwarz for perfectly correlated
/// sibling factors even when the variances are identical.
pub(super) fn d_rho_d(variances: &[f64], rho_flat: &[f64], n: usize) -> Result<Vec<f64>> {
    if variances.len() != n
        || n.checked_mul(n) != Some(rho_flat.len())
        || variances.iter().any(|v| !v.is_finite() || *v < 0.0)
        || rho_flat.iter().any(|r| !r.is_finite() || r.abs() > 1.0)
    {
        return Err(validation_err(
            "CreditCalibrator: invalid covariance scales or correlation",
        ));
    }
    let mut out = vec![0.0_f64; n * n];
    for (i, &vi) in variances.iter().enumerate() {
        out[i * n + i] = vi;
        for (j, &vj) in variances[..i].iter().enumerate() {
            let rho = rho_flat[i * n + j];
            let cov = finstack_quant_core::math::linalg::covariance_from_correlation(rho, vi, vj)?;
            out[i * n + j] = cov;
            out[j * n + i] = cov;
        }
    }
    Ok(out)
}

/// Ledoit-Wolf covariance assembly over the aligned bp-change panel.
///
/// Returns `(shrinkage_intensity, annualized_covariance_flat)`.
pub(super) fn ledoit_wolf_cov(
    aligned: &AlignedFactorChanges,
    annualization_factor: f64,
) -> Result<(f64, Vec<f64>)> {
    let n = aligned.factor_ids.len();
    let t = aligned.n_obs;
    let mut rows = Vec::with_capacity(t * n);
    for date_idx in 0..t {
        for col in &aligned.columns {
            rows.push(col[date_idx]);
        }
    }

    let lw = finstack_quant_core::math::linalg::ledoit_wolf_shrinkage_with_multiplier(
        &rows,
        t,
        n,
        annualization_factor,
    )?;
    Ok((lw.shrinkage, lw.covariance))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact dyadic references. The unbiased per-month variance of [0, 2^-537]
    /// is 2^-1075, half the smallest subnormal. The population variance used
    /// in a one-factor Ledoit-Wolf fit is 2^-1076. At 12 months both fit.
    #[test]
    fn annualization_precedes_sample_and_shrinkage_rounding() {
        let moves = [0.0, f64::from_bits(0x1e60_0000_0000_0000)];
        let variance = sample_variance_annualized(&moves, 12.0).unwrap();
        assert_eq!(variance.to_bits(), 6);
        let aligned = AlignedFactorChanges {
            factor_ids: vec![FactorId::new("A")],
            columns: vec![moves.to_vec()],
            n_obs: 2,
        };
        let (_, covariance) = ledoit_wolf_cov(&aligned, 12.0).unwrap();
        assert_eq!(covariance[0].to_bits(), 3);
        assert!(sample_variance_annualized(&moves, 1.0).is_err());
    }

    /// For decay 2^-600 the weighted contribution of a 2^600 move after two
    /// decays is exactly one. The finite-window mass rounds to one as well.
    #[test]
    fn ewma_retains_old_dominant_move_before_annualization() {
        let large = f64::from_bits(0x6570_0000_0000_0000);
        let decay = f64::from_bits(0x1a70_0000_0000_0000);
        assert_eq!(
            ewma_variance_annualized(&[large, 0.0, 0.0], decay, 12.0).unwrap(),
            12.0
        );
        assert_eq!(
            ewma_variance_annualized(&[large, 0.0, 1.0], decay, 12.0).unwrap(),
            24.0
        );
        // Even at the smallest decay, the old 2^537 move contributes
        // one. The finite-window mass rounds to one.
        let previous = f64::from_bits(0x6180_0000_0000_0000);
        assert_eq!(
            ewma_variance_annualized(&[previous, 0.0], f64::from_bits(1), 252.0).unwrap(),
            252.0
        );
        assert!(ewma_variance_annualized(&[0.0, large], decay, 12.0).is_err());
        assert!(ewma_variance_annualized(&[0.0, f64::from_bits(1)], 0.5, 12.0).is_err());
        assert!(ewma_variance_annualized(&[1.0, 2.0], 0.0, 12.0).is_err());
        assert!(ewma_variance_annualized(&[1.0, 2.0], 1.0, 12.0).is_err());
    }

    /// At weights 1/2,1 the normalized second moment of [2^-537,0]
    /// is one third of a subnormal unit. The monthly annualization gives four.
    #[test]
    fn ewma_annualization_retains_subnormal_units() {
        let tiny = f64::from_bits(0x1e60_0000_0000_0000);
        let variance = ewma_variance_annualized(&[tiny, 0.0], 0.5, 12.0).unwrap();
        assert_eq!(variance.to_bits(), 4);
    }

    /// Quarterly zero-mean EWMA on equal absolute changes of 5 and 15 bp
    /// produces 10 and 30 bp annual volatility. Only these two histories
    /// qualify for the parent pool. Each unavailable name probes two paths.
    #[test]
    fn repeated_parent_lookups_exclude_overrides_and_existing_proxies() {
        use super::super::config::PanelFrequency;
        let config = CreditCalibrationConfig {
            vol_model: VolModelChoice::Ewma { lambda: 0.5 },
            panel_frequency: PanelFrequency::Quarterly,
            min_residual_peers: Some(2),
            ..Default::default()
        };
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let c = IssuerId::new("C");
        let d = IssuerId::new("D");
        let e = IssuerId::new("E");
        let changes = BTreeMap::from([
            (a.clone(), vec![Some(-5.0), Some(5.0)]),
            (b.clone(), vec![Some(15.0), Some(-15.0)]),
            (c.clone(), vec![Some(8.0), Some(-8.0)]),
            (d.clone(), vec![Some(0.0), Some(0.0)]),
            (e.clone(), vec![Some(0.0), Some(0.0)]),
        ]);
        let paths = BTreeMap::from([
            (a, vec!["IG".into(), "IG.1".into()]),
            (b, vec!["IG".into(), "IG.1".into()]),
            (c.clone(), vec!["IG".into(), "IG.1".into()]),
            (d.clone(), vec!["IG".into(), "IG.2".into()]),
            (e.clone(), vec!["IG".into(), "IG.3".into()]),
        ]);
        PEER_PROBES.set(0);
        let result = residual_volatilities(
            &changes,
            &BTreeSet::from([d.clone(), e.clone()]),
            &paths,
            &BTreeMap::from([(c, 0.0)]),
            &config,
        )
        .unwrap();
        assert_eq!(PEER_PROBES.get(), 4);
        for id in [d, e] {
            assert_eq!(
                result[&id],
                (
                    20.0,
                    AdderVolSource::BucketPeerProxy {
                        peer_bucket: "IG".into(),
                        eligible_count: 2,
                        reason: ResidualUnavailable::Singleton,
                    }
                )
            );
        }
    }

    /// A constant magnitude of 2^±600 bp at quarterly frequency has
    /// annual EWMA volatility 2^(±600 + 1), though neither variance fits.
    /// Here the requested output is volatility alone.
    #[test]
    fn residual_root_precedes_restoring_bp_units() {
        use super::super::config::PanelFrequency;
        let config = CreditCalibrationConfig {
            vol_model: VolModelChoice::Ewma { lambda: 0.5 },
            panel_frequency: PanelFrequency::Quarterly,
            ..Default::default()
        };
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let large = f64::from_bits(0x6570_0000_0000_0000);
        let small = f64::from_bits(0x1a70_0000_0000_0000);
        let result = residual_volatilities(
            &BTreeMap::from([
                (a.clone(), vec![Some(large), Some(large)]),
                (b.clone(), vec![Some(small), Some(small)]),
            ]),
            &BTreeSet::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &config,
        )
        .unwrap();
        assert_eq!(result[&a].0.to_bits(), 0x6580_0000_0000_0000);
        assert_eq!(result[&b].0.to_bits(), 0x1a80_0000_0000_0000);
    }

    /// An eligible global pool must never conceal a numerical error.
    #[test]
    fn arithmetic_failure_is_not_a_reason_to_use_peers() {
        for vol_model in [VolModelChoice::Sample, VolModelChoice::Ewma { lambda: 0.5 }] {
            let config = CreditCalibrationConfig {
                vol_model,
                allow_global_residual_proxy: true,
                min_residual_peers: Some(2),
                ..Default::default()
            };
            let changes = BTreeMap::from([
                (IssuerId::new("A"), vec![Some(1.0), Some(2.0)]),
                (IssuerId::new("B"), vec![Some(2.0), Some(3.0)]),
                (IssuerId::new("C"), vec![Some(0.0), Some(f64::MAX)]),
            ]);
            assert!(
                residual_volatilities(
                    &changes,
                    &BTreeSet::new(),
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                    &config,
                )
                .is_err()
            );
        }
    }

    /// Standard deviations 2^500 and 2^-500 cancel in the covariance.
    /// Prematurely multiplying the second by ρ = 2^-600 loses the result.
    #[test]
    fn covariance_retains_small_correlation_for_reciprocal_scales() {
        let large = f64::from_bits(0x7e70_0000_0000_0000);
        let small = f64::from_bits(0x0170_0000_0000_0000);
        let rho = f64::from_bits(0x1a70_0000_0000_0000);
        let matrix = d_rho_d(&[large, small], &[1.0, rho, rho, 1.0], 2).unwrap();
        assert_eq!(matrix[1], rho);
        assert_eq!(matrix[2], rho);
        assert!(d_rho_d(&[large, small], &[1.0, rho, f64::NAN, 1.0], 2).is_err());
    }
}
