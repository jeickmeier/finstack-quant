//! Stochastic forecast kernels.
//!
//! Each kernel draws from a [`Pcg64Rng`] positioned on the node's versioned
//! stream ([`super::stream`]), so a run replays from its recorded seed and
//! stream. A zero standard deviation takes the deterministic transition and
//! consumes no draws.

use super::stream::{PathId, StreamKey};
use crate::error::{Error, Result};
use crate::types::{
    BootstrapParams, DistributionParams, ForecastBootstrapMode, ForecastSpec, MeanRevertingParams,
    NodeId,
};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::math::elementary;
use finstack_quant_core::math::random::Pcg64Rng;
use indexmap::IndexMap;

/// Optional Monte Carlo correlation pair: `(peer_node_id, rho)`.
///
/// When both `correlation_with` and `correlation` are set on a Normal,
/// LogNormal or MeanReverting forecast, Monte Carlo evaluation samples shocks
/// correlated with the peer node's standard normal shocks (same forecast
/// period); the peer's run is generated on demand. Other methods carry no
/// correlation. [`ForecastSpec::validate`] has already required the pair to
/// be given together with `rho` in `[-1, 1]`.
pub(crate) fn correlation(parameters: &ForecastSpec) -> Option<(&str, f64)> {
    let (with, rho) = match parameters {
        ForecastSpec::Normal(p) | ForecastSpec::LogNormal(p) => {
            (p.correlation_with.as_deref(), p.correlation)
        }
        ForecastSpec::MeanReverting(p) => (p.correlation_with.as_deref(), p.correlation),
        _ => return None,
    };
    with.zip(rho)
}

/// The correlation pair of `parameters` when it is active: a peer with a
/// non-zero coefficient. At exactly zero a node is uncorrelated: it draws
/// its own stream and has no dependency on the peer.
pub(crate) fn active_correlation(parameters: &ForecastSpec) -> Option<(&str, f64)> {
    correlation(parameters).filter(|(_, rho)| *rho != 0.0)
}

/// Normal distribution forecast (deterministic with seed).
///
/// Produces a random-walk path starting from `base_value`:
/// `value[t] = value[t-1] + N(mean, std_dev²)`.
///
/// When `base_value` is zero the series reduces to a cumulative sum of
/// i.i.d. normal increments (a discrete Wiener process with drift).
///
/// # Arguments
///
/// * `base_value` - Starting level for the random walk
/// * `forecast_periods` - Periods to simulate
/// * `params` - Per-period drift `mean`, non-negative per-period volatility
///   `std_dev`, and the `seed` of the deterministic sampler
///
/// * `rng` - Generator positioned on the node's stream; advanced by the
///   draws this path consumes
///
/// # Returns
///
/// Returns the per-period levels and the exact sampled standard-normal shocks.
/// A zero `std_dev` records zero shocks and consumes no draws.
///
/// # Errors
///
/// Returns an error if simulation produces a non-finite value. The
/// parameters were validated with the model.
///
/// # References
///
/// - Monte Carlo simulation practice: `docs/REFERENCES.md#glasserman-2004-monte-carlo`
/// - Numerical sampling techniques: `docs/REFERENCES.md#press-numerical-recipes`
pub(crate) fn normal_forecast_with_stream(
    base_value: f64,
    forecast_periods: &[PeriodId],
    p: &DistributionParams,
    rng: &mut Pcg64Rng,
) -> Result<(IndexMap<PeriodId, f64>, IndexMap<PeriodId, f64>)> {
    let mut results = IndexMap::new();
    let mut shocks = IndexMap::new();
    let mut prev = base_value;

    for period_id in forecast_periods {
        let z = standard_shock(rng, p.std_dev)?;
        shocks.insert(*period_id, z);
        let value = normal_step(prev, p, z);
        if !value.is_finite() {
            return Err(Error::forecast(format!(
                "Normal forecast produced a non-finite value at period {:?}",
                period_id
            )));
        }
        results.insert(*period_id, value);
        prev = value;
    }

    Ok((results, shocks))
}

fn normal_step(prev: f64, params: &DistributionParams, z: f64) -> f64 {
    prev + params.mean + params.std_dev * z
}

/// One standard-normal innovation, or zero without a draw when the
/// transition is deterministic.
fn standard_shock(rng: &mut Pcg64Rng, std_dev: f64) -> Result<f64> {
    if std_dev == 0.0 {
        Ok(0.0)
    } else {
        Ok(rng.normal(0.0, 1.0)?)
    }
}

/// Advance a log level by one lognormal step and restore the level.
///
/// The exponent is not clipped. The restored level must be finite and
/// strictly positive; a positive subnormal is valid.
fn lognormal_step(log_level: &mut f64, params: &DistributionParams, z: f64) -> Option<f64> {
    *log_level += (params.mean - 0.5 * params.std_dev * params.std_dev) + params.std_dev * z;
    let level = elementary::exp(*log_level);
    (level.is_finite() && level > 0.0).then_some(level)
}

fn mean_reverting_step(prev: f64, params: &MeanRevertingParams, z: f64) -> f64 {
    prev + params.reversion_speed * (params.long_run_mean - prev) + params.std_dev * z
}

/// Validate the strictly positive anchor required by a LogNormal path.
///
/// Zero is not silently converted into an unrelated i.i.d. level process:
/// under GBM it is absorbing, and no path-return shocks can be recovered for
/// correlated Monte Carlo peers. Negative and non-finite levels are likewise
/// invalid.
fn validate_lognormal_base(base_value: f64, context: &str) -> Result<()> {
    if !base_value.is_finite() || base_value <= 0.0 {
        return Err(crate::error::Error::forecast(format!(
            "{context} requires a finite, strictly positive base value; got {base_value}. \
             Use a Normal forecast or an explicitly level-based model for series that can \
             be zero or negative."
        )));
    }
    Ok(())
}

/// Log-normal distribution forecast (deterministic with seed).
///
/// Produces a geometric Brownian motion path starting from `base_value`:
/// `value[t] = value[t-1] * exp(N(mean - 0.5*std_dev², std_dev))`.
///
/// The Itô correction (`-0.5 * σ²`) ensures the expected value of the
/// multiplicative increment is `exp(mean)`, matching the drift convention
/// in Black–Scholes and standard GBM literature.
///
/// `base_value` must be strictly positive. Zero is an absorbing state under
/// GBM and cannot be inverted to recover Monte Carlo correlation shocks, so
/// callers must use a Normal or explicitly level-based forecast for zero-
/// anchored series.
///
/// # Arguments
///
/// * `base_value` - Strictly positive starting level for the geometric walk
/// * `forecast_periods` - Periods to simulate
/// * `params` - Continuously compounded expected-growth drift `mean` (the
///   expected log return is `mean - 0.5 * std_dev²`), non-negative log-return
///   volatility `std_dev`, and the `seed` of the deterministic sampler
///
/// * `rng` - Generator positioned on the node's stream; advanced by the
///   draws this path consumes
///
/// # Returns
///
/// Returns the per-period positive levels and exact sampled standard-normal shocks.
/// A zero `std_dev` records zero shocks and consumes no draws.
///
/// # Errors
///
/// Returns an error if `base_value` is not finite and strictly positive, or
/// exponentiation produces a non-finite value. The parameters were validated
/// with the model.
///
/// # References
///
/// - Monte Carlo simulation practice: `docs/REFERENCES.md#glasserman-2004-monte-carlo`
/// - Numerical sampling techniques: `docs/REFERENCES.md#press-numerical-recipes`
pub(crate) fn lognormal_forecast_with_stream(
    base_value: f64,
    forecast_periods: &[PeriodId],
    p: &DistributionParams,
    rng: &mut Pcg64Rng,
) -> Result<(IndexMap<PeriodId, f64>, IndexMap<PeriodId, f64>)> {
    validate_lognormal_base(base_value, "LogNormal forecast")?;

    let mut results = IndexMap::new();
    let mut shocks = IndexMap::new();
    let mut log_level = elementary::log(base_value);

    for period_id in forecast_periods {
        let z = standard_shock(rng, p.std_dev)?;
        shocks.insert(*period_id, z);
        let value = lognormal_step(&mut log_level, p, z).ok_or_else(|| {
            Error::forecast(format!(
                "LogNormal forecast produced a level that is not finite and strictly \
                 positive at period {period_id:?}"
            ))
        })?;
        results.insert(*period_id, value);
    }

    Ok((results, shocks))
}

/// Mean-reverting AR(1) forecast (deterministic with seed).
///
/// Produces an Ornstein–Uhlenbeck-style discrete path starting from
/// `base_value`:
/// `value[t] = value[t-1] + reversion_speed * (long_run_mean - value[t-1]) + std_dev * z[t]`.
///
/// Use this for autocorrelated series that revert toward a through-the-cycle
/// level — credit spreads, charge-off rates, net interest margins.
///
/// # Arguments
///
/// * `base_value` - Starting level for the mean-reverting walk; must be finite
/// * `forecast_periods` - Periods to simulate
/// * `params` - `long_run_mean` (level the series reverts toward, node
///   units), `reversion_speed` (fraction of the gap closed per period, in
///   `(0, 1]`), `std_dev` (per-period additive shock volatility,
///   non-negative), and the `seed` of the deterministic sampler
///
/// * `rng` - Generator positioned on the node's stream; advanced by the
///   draws this path consumes
///
/// # Returns
///
/// Returns the per-period levels and the exact sampled standard-normal shocks.
/// A zero `std_dev` records zero shocks and consumes no draws.
///
/// # Errors
///
/// Returns an error if `base_value` is non-finite or simulation produces a
/// non-finite value. The parameters were validated with the model.
///
/// # References
///
/// - Monte Carlo simulation practice: `docs/REFERENCES.md#glasserman-2004-monte-carlo`
pub(crate) fn mean_reverting_forecast_with_stream(
    base_value: f64,
    forecast_periods: &[PeriodId],
    p: &MeanRevertingParams,
    rng: &mut Pcg64Rng,
) -> Result<(IndexMap<PeriodId, f64>, IndexMap<PeriodId, f64>)> {
    if !base_value.is_finite() {
        return Err(Error::forecast(format!(
            "MeanReverting forecast requires a finite base_value, got {base_value}"
        )));
    }

    let mut results = IndexMap::new();
    let mut shocks = IndexMap::new();
    let mut prev = base_value;

    for period_id in forecast_periods {
        let z = standard_shock(rng, p.std_dev)?;
        shocks.insert(*period_id, z);
        let value = mean_reverting_step(prev, p, z);
        if !value.is_finite() {
            return Err(Error::forecast(format!(
                "MeanReverting forecast produced a non-finite value at period {:?}",
                period_id
            )));
        }
        results.insert(*period_id, value);
        prev = value;
    }

    Ok((results, shocks))
}

/// Per-step increments of a bootstrap's history: growth rates or level
/// diffs. [`ForecastSpec::validate`] has already required at least two finite
/// levels, strictly positive in growth mode.
fn bootstrap_increments(p: &BootstrapParams) -> Vec<f64> {
    let hist = &p.historical;
    match p.mode {
        ForecastBootstrapMode::Growth => hist.windows(2).map(|w| w[1] / w[0] - 1.0).collect(),
        ForecastBootstrapMode::Diff => hist.windows(2).map(|w| w[1] - w[0]).collect(),
    }
}

/// Historical bootstrap forecast (deterministic with seed).
///
/// Resamples per-period increments observed in a historical series (i.i.d.,
/// with replacement) and applies them sequentially from `base_value`:
///
/// - `mode = "growth"`: increments are period-over-period growth
///   rates `h[i]/h[i-1] - 1`; the path compounds
///   `value[t] = value[t-1] * (1 + g*)`. Requires strictly positive history.
/// - `mode = "diff"`: increments are additive level changes `h[i] - h[i-1]`;
///   the path accumulates `value[t] = value[t-1] + d*`. Works for series
///   that cross zero.
///
/// Unlike the parametric Normal/LogNormal methods, the bootstrap reproduces
/// the empirical distribution of observed changes — including fat tails —
/// without a normality assumption.
///
/// # Arguments
///
/// * `base_value` - Starting level for the resampled path; must be finite,
///   and strictly positive in growth mode
/// * `forecast_periods` - Periods to simulate
/// * `params` - `historical` (at least 2 finite numbers in the node's own
///   units, oldest first), the resampling `mode`, and the `seed` of the
///   deterministic resampler
///
/// # Returns
///
/// Returns one simulated scalar per forecast period forming a path.
///
/// # Errors
///
/// Returns an error if the path produces a non-finite value. The history
/// was validated with the model.
pub(crate) fn bootstrap_forecast_with_stream(
    base_value: f64,
    forecast_periods: &[PeriodId],
    p: &BootstrapParams,
    rng: &mut Pcg64Rng,
) -> Result<IndexMap<PeriodId, f64>> {
    let increments = bootstrap_increments(p);

    if !base_value.is_finite() {
        return Err(Error::forecast(format!(
            "Bootstrap forecast requires a finite base_value, got {base_value}"
        )));
    }
    if p.mode == ForecastBootstrapMode::Growth && base_value <= 0.0 {
        return Err(Error::forecast(format!(
            "Bootstrap growth mode requires a strictly positive base value, got {base_value}. \
             Use mode = \"diff\" for series that touch zero or change sign."
        )));
    }

    let mut results = IndexMap::new();
    let mut prev = base_value;

    for period_id in forecast_periods {
        // Unbiased uniform index, with replacement.
        let idx = rng.index(increments.len());
        let value = match p.mode {
            ForecastBootstrapMode::Growth => prev * (1.0 + increments[idx]),
            ForecastBootstrapMode::Diff => prev + increments[idx],
        };
        if !value.is_finite() {
            return Err(Error::forecast(format!(
                "Bootstrap forecast produced a non-finite value at period {:?}. \
                 Consider fewer periods or less extreme historical increments.",
                period_id
            )));
        }
        results.insert(*period_id, value);
        prev = value;
    }

    Ok(results)
}

/// Inputs for [`monte_carlo_correlated_series`].
pub(crate) struct CorrelatedMonteCarloSeries<'a> {
    /// Forecast parameters (Normal, LogNormal, or MeanReverting only).
    pub parameters: &'a ForecastSpec,
    /// Starting level anchoring the path; must match the peer-path convention.
    pub base_value: f64,
    pub forecast_periods: &'a [PeriodId],
    /// The Monte Carlo path whose stream the independent shocks come from.
    pub path: PathId,
    pub node_id: &'a str,
    pub peer_id: &'a str,
    pub rho: f64,
    pub mc_z_cache: &'a IndexMap<NodeId, IndexMap<PeriodId, f64>>,
}

/// Correlated Normal / LogNormal / MeanReverting series for Monte Carlo.
///
/// The shock `z_t = ρ·z_peer + sqrt((1-ρ)(1+ρ))·z_indep` (the peer shock
/// copied at ρ = 1 and negated at ρ = -1) is applied in the **same
/// recurrence** as the independent forecast paths
/// ([`normal_forecast_with_stream`], [`lognormal_forecast_with_stream`],
/// [`mean_reverting_forecast_with_stream`]) so correlated and uncorrelated
/// outputs live on the same process:
///
/// - Normal: additive random walk `v_t = v_{t-1} + mean + std_dev * z_t`
///   anchored at `base_value`.
/// - LogNormal (strictly positive GBM):
///   `v_t = v_{t-1} * exp((mean - 0.5*std_dev²) + std_dev * z_t)`.
///   Zero, negative, and non-finite bases are rejected.
/// - MeanReverting: AR(1)
///   `v_t = v_{t-1} + reversion_speed·(long_run_mean - v_{t-1}) + std_dev * z_t`.
///
/// Uses the sampled shocks returned by the independent Gaussian kernels,
/// preserving correlation even when path values round to a constant.
pub(crate) fn monte_carlo_correlated_series(
    input: CorrelatedMonteCarloSeries<'_>,
) -> Result<(IndexMap<PeriodId, f64>, IndexMap<PeriodId, f64>)> {
    let CorrelatedMonteCarloSeries {
        parameters,
        base_value,
        forecast_periods,
        path,
        node_id,
        peer_id,
        rho,
        mc_z_cache,
    } = input;

    if !base_value.is_finite() {
        return Err(Error::forecast(format!(
            "Monte Carlo correlated forecast for '{node_id}' requires a finite base_value, \
             got {base_value}"
        )));
    }
    if matches!(parameters, ForecastSpec::LogNormal(_)) {
        // Apply the identical guard the independent path uses, so toggling
        // `correlation_with` on a node cannot change whether an invalid base is
        // caught or silently simulated in a different regime.
        validate_lognormal_base(
            base_value,
            &format!("Monte Carlo correlated LogNormal forecast for '{node_id}'"),
        )?;
    }

    let peer_key = NodeId::new(peer_id);
    let peer_map = mc_z_cache.get(&peer_key).ok_or_else(|| {
        Error::forecast(format!(
            "Monte Carlo correlation peer '{peer_id}' must be evaluated before node '{node_id}' \
             (no Z-scores in cache for peer)"
        ))
    })?;

    // A zero-variance peer (e.g. std_dev = 0) records all-zero Z-scores. Mixing
    // that into `z = rho·z_peer + sqrt(1-rho^2)·z_indep` would silently collapse
    // the dependent node's shock variance from sigma^2 to (1-rho^2)·sigma^2 with
    // no diagnostic. Reject it rather than produce badly understated tails.
    if rho.abs() > 0.0
        && !forecast_periods.is_empty()
        && forecast_periods
            .iter()
            .all(|pid| peer_map.get(pid).copied() == Some(0.0))
    {
        return Err(Error::forecast(format!(
            "Monte Carlo correlation peer '{peer_id}' has zero variance (e.g. std_dev = 0), so it \
             cannot anchor the correlation for '{node_id}': the dependent node's shock variance \
             would silently collapse to (1 - rho^2)·sigma^2. Give the peer a positive std_dev or \
             remove the correlation."
        )));
    }

    /// Per-method recurrence parameters for the correlated path.
    enum Kernel<'p> {
        Normal(&'p DistributionParams),
        LogNormal(&'p DistributionParams),
        MeanReverting(&'p MeanRevertingParams),
    }

    let (kernel, seed, sigma, method_name) = match parameters {
        ForecastSpec::Normal(p) => (Kernel::Normal(p), p.seed, p.std_dev, "Normal"),
        ForecastSpec::LogNormal(p) => (Kernel::LogNormal(p), p.seed, p.std_dev, "LogNormal"),
        ForecastSpec::MeanReverting(p) => {
            (Kernel::MeanReverting(p), p.seed, p.std_dev, "MeanReverting")
        }
        _ => {
            return Err(Error::forecast(
                "Monte Carlo correlation is only supported for Normal, LogNormal, and \
                 MeanReverting forecasts"
                    .to_string(),
            ));
        }
    };

    // The same generator an uncorrelated node would use, so a zero
    // correlation reproduces the uncorrelated draws exactly.
    let mut rng = StreamKey {
        seed,
        node_id,
        path: Some(path),
    }
    .rng()?;
    let mut values = IndexMap::new();
    let mut z_out = IndexMap::new();
    let mut prev = base_value;
    let mut log_level = elementary::log(base_value);

    // sqrt((1 - ρ)(1 + ρ)): exact at the endpoints and never negative on
    // [-1, 1].
    let indep_weight = ((1.0 - rho) * (1.0 + rho)).sqrt();

    for period_id in forecast_periods {
        let z_peer = peer_map.get(period_id).copied().ok_or_else(|| {
            Error::forecast(format!(
                "Monte Carlo correlation: peer '{peer_id}' has no Z-score for period {:?}. \
                 Ensure the peer forecast covers the same forecast periods.",
                period_id
            ))
        })?;

        // A deterministic transition takes no shock and consumes no draw.
        // At the endpoints the peer shock is copied or negated exactly,
        // with no independent draw.
        let z = if sigma == 0.0 {
            0.0
        } else if rho >= 1.0 {
            z_peer
        } else if rho <= -1.0 {
            -z_peer
        } else {
            rho * z_peer + indep_weight * rng.normal(0.0, 1.0)?
        };
        z_out.insert(*period_id, z);

        let value = match kernel {
            Kernel::Normal(p) => Some(normal_step(prev, p, z)),
            Kernel::LogNormal(p) => lognormal_step(&mut log_level, p, z),
            Kernel::MeanReverting(p) => Some(mean_reverting_step(prev, p, z)),
        }
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            Error::forecast(format!(
                "{method_name} correlated forecast produced an unrepresentable value at \
                 period {period_id:?}"
            ))
        })?;
        values.insert(*period_id, value);
        prev = value;
    }

    Ok((values, z_out))
}

#[cfg(test)]
#[path = "tests/statistical.rs"]
mod tests;
