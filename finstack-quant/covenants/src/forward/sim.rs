//! Stable analytic lognormal marginal breach probabilities and shared-grid Monte Carlo.

use super::types::SamplingEndpointFlag;
use crate::engine::BoundKind;
use finstack_quant_core::math::random::{Pcg64Rng, path_stream};
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::{Error, Result};

/// Compute `ln(threshold / base)` accurately across extreme scales and ratios near 1.
pub(crate) fn stable_log_ratio(threshold: f64, base: f64) -> Result<f64> {
    if !threshold.is_finite() || !base.is_finite() || threshold <= 0.0 || base <= 0.0 {
        return Err(Error::Computation(
            "lognormal ratio requires strictly positive finite base and threshold".into(),
        ));
    }
    let ratio = threshold / base;
    let log_ratio = if ratio.is_finite() && (0.5..=2.0).contains(&ratio) {
        ((threshold - base) / base).ln_1p()
    } else {
        threshold.ln() - base.ln()
    };
    if !log_ratio.is_finite() {
        return Err(Error::Computation(
            "lognormal breach threshold ratio is not finite".into(),
        ));
    }
    Ok(log_ratio)
}

/// Evaluate exact marginal breach probability under the mean-preserving lognormal overlay.
///
/// Uses `norm_cdf(-z)` directly for upper tails (no `1 - Phi(z)` cancellation).
pub(crate) fn lognormal_breach_probability(
    bound_kind: BoundKind,
    base: f64,
    threshold: f64,
    sigma: f64,
    t_years: f64,
) -> Result<f64> {
    if threshold <= 0.0 {
        return Ok(match bound_kind {
            BoundKind::AtMost => 1.0,
            BoundKind::AtLeast => 0.0,
        });
    }
    let log_ratio = stable_log_ratio(threshold, base)?;
    let s = sigma * t_years.sqrt();
    let z = if !s.is_finite() {
        f64::INFINITY
    } else if s == 0.0 {
        if log_ratio > 0.0 {
            f64::INFINITY
        } else if log_ratio < 0.0 {
            f64::NEG_INFINITY
        } else {
            0.0
        }
    } else {
        let half_s = 0.5 * s;
        let scaled = log_ratio / s;
        let candidate = scaled + half_s;
        if candidate.is_nan() {
            return Err(Error::Computation(
                "standardized lognormal threshold is undefined".into(),
            ));
        }
        candidate
    };
    let p = norm_cdf(match bound_kind {
        BoundKind::AtMost => -z,
        BoundKind::AtLeast => z,
    })
    .map_err(|e| Error::Computation(format!("normal CDF evaluation failed: {e}")))?;
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(Error::Computation(
            "lognormal breach probability is not finite or outside [0, 1]".into(),
        ));
    }
    Ok(p)
}

fn mc_brownian_cutoff(base: f64, threshold: f64, sigma: f64, horizon: f64) -> Result<f64> {
    let log_ratio = stable_log_ratio(threshold, base)?;
    let drift = 0.5 * sigma * horizon;
    let scaled = log_ratio / sigma;
    let cutoff = scaled + drift;
    if cutoff.is_nan() {
        return Err(Error::Computation(
            "Monte Carlo lognormal breach cutoff is undefined".into(),
        ));
    }
    Ok(cutoff)
}

fn metric_stream(metric_name: &str, unit: u64) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in metric_name.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    path_stream(unit ^ path_stream(hash))
}

#[derive(Clone, Copy)]
pub(crate) struct McQuery {
    pub(crate) grid_index: usize,
    pub(crate) bound_kind: BoundKind,
    pub(crate) base: f64,
    pub(crate) threshold: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct McResult {
    pub(crate) probability: f64,
    pub(crate) stderr: f64,
    pub(crate) endpoint_flag: SamplingEndpointFlag,
}

#[derive(Clone, Copy)]
pub(crate) struct McParams {
    pub(crate) sigma: f64,
    pub(crate) seed: u64,
    pub(crate) num_paths: usize,
    pub(crate) antithetic: bool,
}

/// Simulate Brownian paths `W(T_k)` on one chronological grid per exact metric ID.
pub(crate) fn simulate_metric_grid(
    metric_name: &str,
    grid_horizons: &[f64],
    queries: &[McQuery],
    params: McParams,
) -> Result<Vec<McResult>> {
    let n_grid = grid_horizons.len();
    let n_queries = queries.len();
    let n_units = if params.antithetic {
        params.num_paths / 2
    } else {
        params.num_paths
    };
    let mut cutoffs = Vec::with_capacity(n_queries);
    let mut queries_by_grid = vec![Vec::new(); n_grid];
    for (q_idx, q) in queries.iter().enumerate() {
        let cutoff = if q.threshold > 0.0 {
            Some(mc_brownian_cutoff(
                q.base,
                q.threshold,
                params.sigma,
                grid_horizons[q.grid_index],
            )?)
        } else {
            None
        };
        cutoffs.push(cutoff);
        queries_by_grid[q.grid_index].push(q_idx);
    }

    let mut step_scales = Vec::with_capacity(n_grid);
    let mut t_prev = 0.0_f64;
    for &t in grid_horizons {
        let dt = t - t_prev;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Computation(
                "Monte Carlo time grid horizons must be finite and strictly increasing".into(),
            ));
        }
        step_scales.push(dt.sqrt());
        t_prev = t;
    }

    let mut stats = vec![OnlineStats::new(); n_queries];
    let mut hit_counts = vec![0usize; n_queries];
    for unit in 0..n_units {
        let mut rng = Pcg64Rng::new(params.seed, metric_stream(metric_name, unit as u64));
        let mut w_pos = 0.0_f64;
        let mut w_neg = 0.0_f64;
        for (k, &scale) in step_scales.iter().enumerate() {
            let draw = rng
                .normal(0.0, 1.0)
                .map_err(|e| Error::Computation(format!("Monte Carlo RNG draw failed: {e}")))?;
            let step = scale * draw;
            w_pos += step;
            w_neg -= step;
            if !w_pos.is_finite() || (params.antithetic && !w_neg.is_finite()) {
                return Err(Error::Computation(
                    "Monte Carlo Brownian state overflowed".into(),
                ));
            }
            for &q_idx in &queries_by_grid[k] {
                let q = queries[q_idx];
                let hit = |w: f64| -> bool {
                    match cutoffs[q_idx] {
                        None => matches!(q.bound_kind, BoundKind::AtMost),
                        Some(cutoff) => match q.bound_kind {
                            BoundKind::AtMost => w > cutoff,
                            BoundKind::AtLeast => w < cutoff,
                        },
                    }
                };
                let pos_hit = hit(w_pos);
                let unit_value = if params.antithetic {
                    let neg_hit = hit(w_neg);
                    hit_counts[q_idx] += usize::from(pos_hit) + usize::from(neg_hit);
                    0.5 * (f64::from(pos_hit) + f64::from(neg_hit))
                } else {
                    hit_counts[q_idx] += usize::from(pos_hit);
                    f64::from(pos_hit)
                };
                stats[q_idx]
                    .update(unit_value)
                    .map_err(|e| Error::Computation(format!("Monte Carlo stats failed: {e}")))?;
            }
        }
    }

    let mut out = Vec::with_capacity(n_queries);
    for (q_idx, col) in stats.iter().enumerate() {
        let probability = col
            .get_mean()
            .map_err(|e| Error::Computation(format!("Monte Carlo mean failed: {e}")))?
            .unwrap_or(0.0);
        let stderr = col
            .get_stderr()
            .map_err(|e| Error::Computation(format!("Monte Carlo stderr failed: {e}")))?
            .unwrap_or(0.0);
        if !probability.is_finite()
            || !(0.0..=1.0).contains(&probability)
            || !stderr.is_finite()
            || stderr < 0.0
        {
            return Err(Error::Computation(
                "Monte Carlo breach probability or standard error is invalid".into(),
            ));
        }
        let endpoint_flag = if hit_counts[q_idx] == 0 {
            SamplingEndpointFlag::ZeroHit
        } else if hit_counts[q_idx] == params.num_paths {
            SamplingEndpointFlag::AllHit
        } else {
            SamplingEndpointFlag::Interior
        };
        out.push(McResult {
            probability,
            stderr,
            endpoint_flag,
        });
    }
    Ok(out)
}
