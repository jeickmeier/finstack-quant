use std::collections::BTreeMap;

use finstack_quant_core::Result;
use finstack_quant_core::math::stats::{mean, variance};
use finstack_quant_core::types::IssuerId;

use super::config::VolModelChoice;
use super::validation::validation_err;
use crate::FactorId;
use crate::credit::hierarchy::AdderVolSource;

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

/// Step 6 (part A): per-issuer adder annualized **vol** (std dev) computed
/// from the residual series after the last level, for every issuer with at
/// least 2 valid residual observations (any
/// [`IssuerBetaMode`][crate::credit::hierarchy::IssuerBetaMode]).
///
/// Returns the annualized standard deviation `sqrt(var * annualization_factor)`.
/// Issuers with fewer than 2 valid residuals are excluded — they receive their
/// vol via the cascade in [`assign_adder_vol`].
///
/// `BucketOnly` issuers are included deliberately: under
/// [`IssuerBetaPolicy::GloballyOff`][crate::credit::hierarchy::IssuerBetaPolicy]
/// every issuer is `BucketOnly`, and skipping
/// them here would leave the whole model with 0.0 idiosyncratic vol.
///
/// A **numerically-zero** residual series is excluded. Exact IEEE `0.0` is
/// the signature of an issuer alone in its deepest bucket (the residual
/// minus its own bucket mean is exactly `0.0`). Leave-one-out peel on a
/// near-linear panel can leave ~`1e-18` bp of float dust, which is still
/// not a real idiosyncratic series. Recording either as a `FromHistory`
/// estimate of ~0 would silently zero the issuer's specific risk. Excluded
/// issuers fall through the [`assign_adder_vol`] cascade to the bucket peer
/// proxy or the global default instead. Genuine residuals from multi-member
/// buckets carry noise well above `1e-12` bp and are unaffected.
///
/// Variance uses the unbiased sample estimator (`n − 1`, Bessel's correction),
/// matching [`factor_variances`]; sparse adders can have short effective
/// histories where the `n` vs `n − 1` distinction is material. Under
/// [`VolModelChoice::Ewma`] the same EWMA recursion replaces the sample
/// estimator; the `< 2` observation gate is unchanged.
pub(super) fn adder_vols_from_history(
    adder_series: &BTreeMap<IssuerId, Vec<Option<f64>>>,
    vol_model: VolModelChoice,
    annualization_factor: f64,
) -> BTreeMap<IssuerId, f64> {
    let mut out = BTreeMap::new();
    for (issuer, series) in adder_series {
        let n_valid = series.iter().filter(|v| v.is_some()).count();
        if n_valid < 2 {
            continue;
        }
        // Degenerate residual: every observed residual is numerically zero.
        // Exact IEEE 0.0 is the singleton-bucket signature; leave-one-out
        // peel on a near-linear synthetic panel can leave ~1e-18 bp of
        // float noise, which is still not a real idiosyncratic series
        // (genuine residual noise is ~1e-16 bp and above). Treating that
        // dust as `FromHistory` would persist a ~1e-18 annualized vol that
        // is not a JSON f64 fixed point.
        const DEGENERATE_RESIDUAL_BP: f64 = 1e-12;
        if series
            .iter()
            .flatten()
            .all(|v| v.abs() < DEGENERATE_RESIDUAL_BP)
        {
            continue;
        }
        let valid: Vec<f64> = series.iter().flatten().copied().collect();
        if let Ok(ann_var) = variance_for_choice(&valid, vol_model, annualization_factor) {
            out.insert(issuer.clone(), ann_var.sqrt());
        }
    }
    out
}

fn variance_for_choice(
    values: &[f64],
    vol_model: VolModelChoice,
    annualization_factor: f64,
) -> Result<f64> {
    match vol_model {
        VolModelChoice::Sample => sample_variance_annualized(values, annualization_factor),
        VolModelChoice::Ewma { lambda } => {
            ewma_variance_annualized(values, lambda, annualization_factor)
        }
    }
}

/// Step 6 (part B): build the peer proxy index for the bucket-peer cascade.
///
/// Returns a `Vec` (indexed by hierarchy level `k`) of `BTreeMap` from
/// `bucket_path_at_level_k` to the list of `FromHistory` adder vols of all
/// peers in that bucket.
///
/// Only issuers present in `from_history_vols` (i.e., successful `FromHistory`
/// fits) contribute to the index; issuers with insufficient history are
/// implicitly excluded because they have no entry in `from_history_vols`.
///
/// The returned structure is deterministic: `BTreeMap` key order and `Vec`
/// element order both follow `BTreeMap` iteration (lexicographic).
pub(super) fn build_peer_proxy_index(
    from_history_vols: &BTreeMap<IssuerId, f64>,
    bucket_paths: &BTreeMap<IssuerId, Vec<String>>,
    num_levels: usize,
) -> Vec<BTreeMap<String, Vec<f64>>> {
    // One BTreeMap<bucket_path, vols> per hierarchy level.
    let mut index: Vec<BTreeMap<String, Vec<f64>>> = vec![BTreeMap::new(); num_levels];

    // Iterate in BTreeMap order (sorted by issuer_id) for determinism.
    for (issuer, vol) in from_history_vols {
        if let Some(paths) = bucket_paths.get(issuer) {
            for (k, path) in paths.iter().enumerate() {
                if k < num_levels {
                    index[k].entry(path.clone()).or_default().push(*vol);
                }
            }
        }
    }

    // Sort each bucket's vol list for fully deterministic mean computation.
    for level_map in &mut index {
        for vols in level_map.values_mut() {
            vols.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        }
    }

    index
}

/// Step 6 (part C): assign an `(adder_vol, AdderVolSource)` pair to a single
/// issuer using the full caller → history → peer-proxy → global → zero cascade.
///
/// # Cascade order
///
/// 1. **Caller override** (present in `idiosyncratic_overrides`): use it with
///    `AdderVolSource::CallerSupplied`. Wins for both `IssuerBeta` and `BucketOnly`.
/// 2. **Successful `FromHistory` fit** (any mode): use the history-derived
///    vol with `AdderVolSource::FromHistory`.
/// 3. **Bucket-peer proxy** (deepest level first, then walking up): find the
///    deepest level `k` such that the issuer has a path at level `k` and there
///    is at least one peer with a `FromHistory` vol in that bucket.
///    Use the mean of those peers' vols with
///    `AdderVolSource::BucketPeerProxy { peer_bucket }`.
/// 4. **Global default**: if no peers exist anywhere up the hierarchy, use the
///    mean of *all* `FromHistory` vols across the entire model.
///    `AdderVolSource::Default`.
/// 5. **No data at all**: `(0.0, AdderVolSource::Default)` — applies when
///    `from_history_vols` is completely empty (e.g. single-observation panel).
pub(super) fn assign_adder_vol(
    issuer_id: &IssuerId,
    from_history_vols: &BTreeMap<IssuerId, f64>,
    peer_proxy_index: &[BTreeMap<String, Vec<f64>>],
    bucket_paths: &BTreeMap<IssuerId, Vec<String>>,
    idiosyncratic_overrides: &BTreeMap<IssuerId, f64>,
    num_levels: usize,
) -> finstack_quant_core::Result<(f64, AdderVolSource)> {
    // 1. Caller override wins for any mode.
    if let Some(&override_vol) = idiosyncratic_overrides.get(issuer_id) {
        return Ok((override_vol, AdderVolSource::CallerSupplied));
    }

    // 2. Successful FromHistory fit (any mode).
    if let Some(&vol) = from_history_vols.get(issuer_id) {
        return Ok((vol, AdderVolSource::FromHistory));
    }

    // 3. Bucket-peer proxy cascade: walk from deepest level to broadest.
    if let Some(paths) = bucket_paths.get(issuer_id) {
        for k in (0..num_levels).rev() {
            if k < paths.len() && k < peer_proxy_index.len() {
                let bucket = &paths[k];
                if let Some(peer_vols) = peer_proxy_index[k].get(bucket)
                    && !peer_vols.is_empty()
                {
                    return Ok((
                        mean(peer_vols)?.unwrap_or(0.0),
                        AdderVolSource::BucketPeerProxy {
                            peer_bucket: bucket.clone(),
                        },
                    ));
                }
            }
        }
    }

    // 4. Global mean of all IssuerBeta FromHistory vols.
    if !from_history_vols.is_empty() {
        let global_vols: Vec<f64> = from_history_vols.values().copied().collect();
        return Ok((mean(&global_vols)?.unwrap_or(0.0), AdderVolSource::Default));
    }

    // 5. No IssuerBeta data anywhere: hardcoded 0.0.
    Ok((0.0, AdderVolSource::Default))
}

/// Annualized unbiased sample variance (`n - 1` divisor) via Core scaled moments.
pub(super) fn sample_variance_annualized(values: &[f64], annualization_factor: f64) -> Result<f64> {
    let per_period = variance(values)?.ok_or_else(|| {
        validation_err(format!(
            "CreditCalibrator: sample variance requires at least 2 observations, got {}",
            values.len()
        ))
    })?;
    if per_period == 0.0 {
        return Ok(0.0);
    }
    let annual = per_period * annualization_factor;
    if !annual.is_finite() || annual == 0.0 {
        return Err(finstack_quant_core::Error::Internal(
            "annualized sample variance outside representable binary64 range".into(),
        ));
    }
    Ok(annual.max(0.0))
}

/// Annualized RiskMetrics zero-mean finite-window EWMA variance over a dense slice.
///
/// Uses binary-power scaling and stabilized recency normalization
/// `1 - λ^n = -expm1(n * log1p(λ - 1))` across `0 < λ < 1`.
pub(super) fn ewma_variance_annualized(
    values: &[f64],
    lambda: f64,
    annualization_factor: f64,
) -> Result<f64> {
    if values.len() < 2 {
        return Err(validation_err(format!(
            "CreditCalibrator: EWMA variance requires at least 2 observations, got {}",
            values.len()
        )));
    }
    if !lambda.is_finite() || lambda <= 0.0 || lambda >= 1.0 {
        return Err(validation_err(format!(
            "CreditCalibrator: EWMA lambda must lie strictly in (0, 1), got {lambda}"
        )));
    }
    let mut max_abs = 0.0_f64;
    for &r in values {
        if !r.is_finite() {
            return Err(validation_err(format!(
                "CreditCalibrator: EWMA observation must be finite, got {r}"
            )));
        }
        max_abs = max_abs.max(r.abs());
    }
    if max_abs == 0.0 {
        return Ok(0.0);
    }
    let exp = max_abs.log2().floor() as i32;
    let scale = 2.0_f64.powi(exp);
    let mut acc = 0.0_f64;
    for &r in values {
        let u = r / scale;
        acc = lambda * acc + u * u;
    }
    // 1 - λ^n = -expm1(n * ln(1 + (λ - 1))) avoids cancellation near λ = 1 and λ = 0.
    let one_minus_lambda = 1.0 - lambda;
    let denom = -((values.len() as f64) * (-one_minus_lambda).ln_1p()).exp_m1();
    let weight = one_minus_lambda / denom;
    let per_period_scaled = acc * weight;
    let annual = if (-500..=500).contains(&exp) {
        (per_period_scaled * (scale * scale)) * annualization_factor
    } else {
        let sd = (per_period_scaled * annualization_factor).sqrt() * scale;
        sd * sd
    };
    if !annual.is_finite() || (annual == 0.0 && per_period_scaled > 0.0) {
        return Err(finstack_quant_core::Error::Internal(
            "annualized EWMA variance outside representable binary64 range".into(),
        ));
    }
    Ok(annual.max(0.0))
}

/// Step 8: per-factor annualized variance under the configured vol model on aligned bp changes.
pub(super) fn factor_variances(
    aligned: &AlignedFactorChanges,
    vol_model: VolModelChoice,
    annualization_factor: f64,
) -> Result<BTreeMap<FactorId, f64>> {
    let mut out = BTreeMap::new();
    for (fid, series) in aligned.factor_ids.iter().zip(&aligned.columns) {
        let var = variance_for_choice(series, vol_model, annualization_factor)?;
        out.insert(fid.clone(), var);
    }
    Ok(out)
}

/// Compute `Σ = D · ρ · D` from standard deviations and flat correlation matrix.
///
/// Returns flat row-major `n×n` covariance matrix.
pub(super) fn d_rho_d(stds: &[f64], rho_flat: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0_f64; n * n];
    for i in 0..n {
        for j in 0..=i {
            let cov = stds[i] * rho_flat[i * n + j] * stds[j];
            out[i * n + j] = cov;
            out[j * n + i] = cov;
        }
    }
    out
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

    let lw = finstack_quant_core::math::linalg::ledoit_wolf_shrinkage(&rows, t, n)?;
    let mut cov_ann = lw.covariance;
    for v in &mut cov_ann {
        let annual = *v * annualization_factor;
        if !annual.is_finite() || (annual == 0.0 && *v != 0.0) {
            return Err(finstack_quant_core::Error::Internal(
                "annualized credit covariance outside finite representable range".into(),
            ));
        }
        *v = annual;
    }

    Ok((lw.shrinkage, cov_ann))
}
