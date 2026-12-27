//! Inference after searching over many investment strategies.
//!
//! The selected strategy's return distribution enters the deflated Sharpe
//! calculation. The two loss tests instead use the complete candidate set
//! and one common stationary-bootstrap path per draw.

use crate::{
    check_names, check_workspace,
    regression::bootstrap::default_replications,
    series::sharpe::{influence_score, standardized_returns},
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        special_functions::{norm_cdf, standard_normal_inv_cdf},
        stats::mean,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Search history used to estimate the Sharpe threshold under the zero-skill null.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeflatedSharpeSpec {
    /// Positive number of independent trials, accounting for similarity across strategies.
    pub effective_trials: usize,
    /// Nonnegative cross-trial standard deviation of Sharpe ratios in per-period units.
    pub trial_std_dev: f64,
}

/// Selection-adjusted probability for one strategy using nonannualized returns.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeflatedSharpe {
    /// Number of consecutive excess returns.
    pub n_obs: usize,
    /// Assumed search size and trial dispersion.
    pub spec: DeflatedSharpeSpec,
    /// Sample mean excess return divided by the sample standard deviation (N − 1).
    pub sharpe: f64,
    /// Standardized third central moment using divisor N.
    pub skewness: f64,
    /// Standardized fourth central moment using divisor N, with Gaussian reference three.
    pub kurtosis: f64,
    /// Approximate expected maximum per-period Sharpe under the search null.
    pub threshold: f64,
    /// Estimated sampling error of the selected per-period Sharpe ratio.
    pub std_error: f64,
    /// Selected Sharpe less threshold in estimated standard errors.
    pub statistic: f64,
    /// Deflated Sharpe ratio, the standard normal CDF at the test statistic.
    pub probability: f64,
    /// Upper-tail normal probability under the selection-adjusted threshold.
    pub p_value: f64,
}

/// Estimate the probability that a selected strategy clears the multiple-trial threshold.
///
/// Uses [Bailey and López de Prado, equation 2](https://davidhbailey.com/dhbpapers/deflated-sharpe.pdf).
/// The expected maximum is zero for one trial. The extreme-value approximation
/// is most useful for many independent trials. The Sharpe uncertainty formula
/// assumes independent observations with finite fourth moments.
///
/// # Arguments
///
/// * `returns` - At least four finite, nonconstant decimal excess returns on
///   the same frequency as the trial Sharpes. Subtract cash period by period.
/// * `spec` - Effective count of independent strategy trials and dispersion
///   of their per-period Sharpes. Include unsuccessful trials.
///
/// # Errors
///
/// Rejects invalid inputs, zero volatility, unresolved uncertainty, excessive
/// workspace and arithmetic outside the representable range.
pub fn deflated_sharpe(returns: &[f64], spec: &DeflatedSharpeSpec) -> Result<DeflatedSharpe> {
    if returns.len() < 4
        || returns.iter().any(|r| !r.is_finite())
        || spec.effective_trials == 0
        || !spec.trial_std_dev.is_finite()
        || spec.trial_std_dev < 0.0
    {
        return Err(Error::Validation(
            "Deflated Sharpe needs four finite returns, positive trial count and nonnegative finite trial dispersion".into(),
        ));
    }
    check_workspace(returns.len())?;
    let n = returns.len() as f64;
    let (sharpe, residuals) = per_period_sharpe(returns)?;
    let skewness = neumaier_sum(residuals.iter().map(|z| elementary::powi(*z, 3)))? / n;
    let kurtosis = neumaier_sum(residuals.iter().map(|z| elementary::powi(*z, 4)))? / n;
    let threshold = if spec.effective_trials == 1 {
        0.0
    } else {
        // Evaluate the lower tails directly to avoid rounding a quantile input to one.
        let tail = 1.0 / spec.effective_trials as f64;
        -spec.trial_std_dev
            * ((1.0 - std::f64::consts::EULER_GAMMA) * standard_normal_inv_cdf(tail)?
                + std::f64::consts::EULER_GAMMA
                    * standard_normal_inv_cdf(tail / std::f64::consts::E)?)
    };
    // E[(z − S(z² − 1)/2)²] equals 1 − skewness S + (kurtosis − 1) S²/4.
    // Squaring before averaging avoids magnifying rounded fourth moments
    // when kurtosis is near one and the sample Sharpe S is very large.
    let variance = neumaier_sum(
        residuals
            .iter()
            .map(|&z| elementary::powi(influence_score(z, sharpe), 2)),
    )? / n;
    if variance <= elementary::powi(64.0 * f64::EPSILON, 2) {
        return Err(Error::Validation(
            "Sharpe variance cannot be resolved".into(),
        ));
    }
    let std_error = (variance / (n - 1.0)).sqrt();
    let statistic = (sharpe - threshold) / std_error;
    if !statistic.is_finite() || !std_error.is_finite() {
        return Err(Error::Computation(
            "Deflated Sharpe arithmetic exceeds finite range".into(),
        ));
    }
    Ok(DeflatedSharpe {
        n_obs: returns.len(),
        spec: *spec,
        sharpe,
        skewness,
        kurtosis,
        threshold,
        std_error,
        statistic,
        probability: norm_cdf(statistic)?,
        p_value: norm_cdf(-statistic)?,
    })
}

// The per-period Sharpe reported by `deflated_sharpe`: sample mean over the
// divisor-(N - 1) sample standard deviation, with the divisor-N standardized residuals it used.
fn per_period_sharpe(returns: &[f64]) -> Result<(f64, Vec<f64>)> {
    let n = returns.len() as f64;
    let (ratio, residuals) = standardized_returns(returns)?;
    Ok((ratio * ((n - 1.0) / n).sqrt(), residuals))
}

/// Cross-trial dispersion of per-period Sharpe ratios for [`deflated_sharpe`].
///
/// Computes each trial's per-period Sharpe exactly as [`deflated_sharpe`]
/// reports it, then their sample standard deviation with divisor T − 1 across
/// the T trials. Pass the result as [`DeflatedSharpeSpec::trial_std_dev`].
///
/// # Arguments
///
/// * `returns` - Decimal excess returns, row-major with one row per period
///   (oldest first) and one column per trial. Every trial needs at least four
///   finite, nonconstant returns on the frequency of the selected strategy.
/// * `trials` - Number T of columns, at least two. Include unsuccessful trials.
///
/// # Errors
///
/// Rejects fewer than two trials, a buffer that is not whole rows of `trials`,
/// fewer than four periods, nonfinite or constant returns and excessive workspace.
pub fn trial_std_dev(returns: &[f64], trials: usize) -> Result<f64> {
    if trials < 2
        || !returns.len().is_multiple_of(trials)
        || returns.len() / trials < 4
        || returns.iter().any(|r| !r.is_finite())
    {
        return Err(Error::Validation(
            "Trial dispersion needs at least two trials of four whole periods each".into(),
        ));
    }
    check_workspace(returns.len())?;
    let sharpes = (0..trials)
        .map(|j| {
            let column: Vec<f64> = returns.iter().skip(j).step_by(trials).copied().collect();
            per_period_sharpe(&column).map(|(sharpe, _)| sharpe)
        })
        .collect::<Result<Vec<_>>>()?;
    finstack_quant_core::math::stats::std_dev(&sharpes)?
        .ok_or_else(|| Error::Internal("Trial dispersion is undefined".into()))
}

/// Aligned strategy names and stationary-bootstrap settings for comparing losses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionSpec {
    /// Distinct nonblank candidate names, in loss-column order.
    pub names: Vec<String>,
    /// Reproducible seed for the row-index stream shared by all candidates.
    pub seed: u32,
    /// Mean geometric block length in periods, from one to the number of observations.
    pub block_length: usize,
    /// Number of joint stationary-bootstrap samples. Minimum two, default 999.
    #[serde(default = "default_replications")]
    pub replications: usize,
}

/// Global test of whether any candidate has lower expected loss than the benchmark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionTest {
    /// Matched consecutive observations per candidate.
    pub n_obs: usize,
    /// Candidate labels, seed, expected block length and bootstrap count.
    pub spec: SelectionSpec,
    /// Mean benchmark loss minus each model's loss in input order. Positive favours the model.
    pub differences: Vec<f64>,
    /// Stationary-bootstrap standard errors of the mean differences for SPA, absent for White.
    pub std_errors: Option<Vec<f64>>,
    /// True for candidates centred at zero under the bootstrap null, in input order.
    pub recentered: Vec<bool>,
    /// White's maximum mean difference times √N or Hansen's nonnegative maximum t statistic.
    pub statistic: f64,
    /// Global upper-tail probability with a plus-one correction and ties included.
    pub p_value: f64,
}

/// Test whether any candidate outperforms the benchmark using White's Reality Check.
///
/// The [Reality Check](https://doi.org/10.1111/1468-0262.00152) uses the
/// largest unstandardized mean improvement and centres every candidate at
/// zero under the null. Supply all strategies examined during the search.
/// Loss differentials should be jointly stationary and weakly dependent.
///
/// # Arguments
///
/// * `benchmark` - Finite losses in chronological order for at least three
///   consecutive periods. For return comparisons, supply negative returns.
/// * `losses` - Candidate losses in the same units and dates, flattened by
///   observation then candidate in the order of `spec.names`. Lower is better.
/// * `spec` - Candidate labels, bootstrap seed, mean block length and draw count.
///   Each draw uses the same dates across all loss columns.
///
/// # Errors
///
/// Rejects mismatched or nonfinite observations, constant differences,
/// invalid settings, excessive work or workspace and unresolved arithmetic.
pub fn reality_check(
    benchmark: &[f64],
    losses: &[f64],
    spec: &SelectionSpec,
) -> Result<SelectionTest> {
    compare_losses(benchmark, losses, spec, false)
}

/// Test for superior predictive ability using Hansen's consistent recentering.
///
/// [Hansen's SPA](https://doi.org/10.1198/073500105000000063) studentizes
/// each mean improvement by its stationary-bootstrap standard error. Models
/// below −√(2 log log N) standard errors retain their negative mean under
/// the bootstrap null. The statistic is floored at zero. Inference assumes
/// jointly stationary, weakly dependent loss differentials.
///
/// # Arguments
///
/// * `benchmark` - Finite losses in chronological order for at least three
///   consecutive periods. For return comparisons, supply negative returns.
/// * `losses` - Candidate losses in the same units and dates, flattened by
///   observation then candidate in the order of `spec.names`. Lower is better.
/// * `spec` - All candidate labels, bootstrap seed, mean block length and
///   draw count. Each draw uses the same dates across all loss columns.
///
/// # Errors
///
/// Rejects mismatched or nonfinite observations, constant or unresolved
/// differences, invalid settings, excessive work or workspace and numerical failure.
pub fn spa_test(benchmark: &[f64], losses: &[f64], spec: &SelectionSpec) -> Result<SelectionTest> {
    compare_losses(benchmark, losses, spec, true)
}

// For centred observations x and continuation probability q, the variance
// of sqrt(N) times a stationary-bootstrap mean is the sum of the circular
// lag covariances weighted by (1-h/N)q^h, counting positive lags twice.
// Maintain both sums of q^h x[t-h] and h q^h x[t-h] over h = 0..N-1.
// Initializing at t = N-1 and removing the term at h = N on each update
// evaluates all lags in linear time and constant scratch space.
fn stationary_se(x: &[f64], q: f64) -> Result<f64> {
    let n = x.len() as f64;
    let mut tail = 1.0;
    let mut weighted = 0.0;
    let mut lagged = 0.0;
    for &value in x {
        lagged = q * (lagged + weighted);
        weighted = value + q * weighted;
        tail *= q;
    }
    let mut total = NeumaierAccumulator::new();
    for &value in x {
        lagged = q * (lagged + weighted) - n * tail * value;
        weighted = (1.0 - tail) * value + q * weighted;
        total.add(value * (2.0 * (weighted - lagged / n) - value))?;
    }
    let se = total.get_total()?.sqrt() / n;
    if !se.is_finite() || se <= 0.0 {
        return Err(Error::Computation(
            "Unresolved stationary bootstrap variance".into(),
        ));
    }
    Ok(se)
}

struct Candidate {
    difference: f64,
    // Multiplying a mean centred draw by this scale gives the null error
    // in loss units times sqrt(N) for White, or in t units for SPA.
    scale: f64,
    observed: f64,
    recenter: bool,
    se: Option<f64>,
}

fn validate_relative_se(relative: f64) -> Result<()> {
    if !relative.is_finite() || relative <= 64.0 * f64::EPSILON {
        return Err(Error::Computation(
            "Unresolved stationary bootstrap dispersion".into(),
        ));
    }
    Ok(())
}

fn prepare(column: &mut [f64], restart: f64, spa: bool) -> Result<Candidate> {
    let (origin, unit) = crate::scale::origin_span(column)?;
    if unit == 0.0 {
        return Err(Error::Validation(
            "Selection tests require nonconstant loss differences".into(),
        ));
    }
    for value in column.iter_mut() {
        *value = (*value - origin) / unit;
    }
    let center = mean(column)?.ok_or_else(|| Error::Validation("Empty losses".into()))?;
    let difference = center.mul_add(unit, origin);
    for value in column.iter_mut() {
        *value -= center;
    }
    let n = column.len() as f64;
    let (observed, scale, se) = if spa {
        let relative = stationary_se(column, 1.0 - restart)?;
        validate_relative_se(relative)?;
        let se = unit * relative;
        if !se.is_finite() || se <= 0.0 {
            return Err(Error::Computation(
                "Loss difference standard error out of range".into(),
            ));
        }
        (difference / se, 1.0 / relative, Some(se))
    } else {
        (difference * n.sqrt(), unit * n.sqrt(), None)
    };
    if !observed.is_finite() || !scale.is_finite() {
        return Err(Error::Computation(
            "Loss statistic exceeds finite range".into(),
        ));
    }
    Ok(Candidate {
        difference,
        scale,
        observed,
        recenter: !spa || observed >= -(2.0 * elementary::log(elementary::log(n))).sqrt(),
        se,
    })
}

fn compare_losses(
    benchmark: &[f64],
    losses: &[f64],
    spec: &SelectionSpec,
    spa: bool,
) -> Result<SelectionTest> {
    let n = benchmark.len();
    let k = spec.names.len();
    let draws = spec.replications;
    if n < 3
        || k == 0
        || n.checked_mul(k) != Some(losses.len())
        || !(1..=n).contains(&spec.block_length)
        || draws < 2
    {
        return Err(Error::Validation(
            "Selection tests need at least three complete rows, named candidates, mean block length in 1..=N and at least two draws".into(),
        ));
    }
    crate::check_work(losses.len().saturating_mul(draws), "Selection bootstrap")?;
    check_workspace(
        losses
            .len()
            .saturating_add(n)
            .saturating_add(k.saturating_mul(16)),
    )?;
    check_names(&spec.names, false)?;
    let restart = 1.0 / spec.block_length as f64;
    let mut centered = vec![0.0; losses.len()];
    let mut column = Vec::with_capacity(n);
    let mut candidates = Vec::with_capacity(k);
    for j in 0..k {
        column.clear();
        for (&base, row) in benchmark.iter().zip(losses.chunks_exact(k)) {
            let difference = base - row[j];
            if !difference.is_finite() {
                return Err(Error::Validation(
                    "Require finite benchmark and candidate loss differences".into(),
                ));
            }
            column.push(difference);
        }
        candidates.push(prepare(&mut column, restart, spa)?);
        for (&value, row) in column.iter().zip(centered.chunks_exact_mut(k)) {
            row[j] = value;
        }
    }

    let floor = if spa { 0.0 } else { f64::NEG_INFINITY };
    let statistic = candidates.iter().map(|c| c.observed).fold(floor, f64::max);
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    let mut sums = vec![NeumaierAccumulator::new(); k];
    let mut extreme = 0usize;
    for _ in 0..draws {
        sums.fill(NeumaierAccumulator::new());
        let mut index = rng.index(n);
        for draw_row in 0..n {
            if draw_row > 0 {
                index = if rng.uniform() < restart {
                    rng.index(n)
                } else {
                    (index + 1) % n
                };
            }
            for (sum, &value) in sums.iter_mut().zip(&centered[index * k..][..k]) {
                sum.add(value)?;
            }
        }
        let mut reaches_maximum = spa && statistic <= 0.0;
        for (candidate, sum) in candidates.iter().zip(&sums) {
            let error = (sum.get_total()? / n as f64) * candidate.scale;
            let value = if candidate.recenter {
                error
            } else {
                error + candidate.observed
            };
            if !value.is_finite() {
                return Err(Error::Computation(
                    "Bootstrap statistic exceeds finite range".into(),
                ));
            }
            // Account for cancellation when a resampled mean is a numerical
            // tie at zero. Each column has its own loss or t-statistic scale.
            let tolerance = 16.0 * f64::EPSILON * statistic.abs().max(candidate.scale);
            reaches_maximum |= statistic - value <= tolerance;
        }
        extreme += usize::from(reaches_maximum);
    }
    Ok(SelectionTest {
        n_obs: n,
        spec: spec.clone(),
        differences: candidates.iter().map(|c| c.difference).collect(),
        std_errors: candidates.iter().map(|c| c.se).collect(),
        recentered: candidates.iter().map(|c| c.recenter).collect(),
        statistic,
        p_value: (extreme + 1) as f64 / (draws + 1) as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETURNS: [f64; 6] = [0.02, -0.01, 0.03, 0.00, 0.01, -0.02];

    fn interleave(a: &[f64], b: &[f64]) -> Vec<f64> {
        a.iter().zip(b).flat_map(|(x, y)| [*x, *y]).collect()
    }

    #[test]
    fn trial_dispersion_is_zero_for_scaled_copies() -> Result<()> {
        let doubled: Vec<f64> = RETURNS.iter().map(|r| 2.0 * r).collect();
        assert_eq!(trial_std_dev(&interleave(&RETURNS, &doubled), 2)?, 0.0);
        Ok(())
    }

    #[test]
    fn trial_dispersion_of_mirrored_trials_spans_both_sharpes() -> Result<()> {
        let mirrored: Vec<f64> = RETURNS.iter().map(|r| -r).collect();
        let spec = DeflatedSharpeSpec {
            effective_trials: 1,
            trial_std_dev: 0.0,
        };
        let sharpe = deflated_sharpe(&RETURNS, &spec)?.sharpe;
        let spread = trial_std_dev(&interleave(&RETURNS, &mirrored), 2)?;
        // Sharpes S and -S have sample deviation sqrt(2) |S|.
        assert!((spread - std::f64::consts::SQRT_2 * sharpe.abs()).abs() < 1e-15);
        Ok(())
    }

    #[test]
    fn trial_dispersion_rejects_ragged_or_single_trials() {
        assert!(trial_std_dev(&RETURNS, 1).is_err());
        assert!(trial_std_dev(&RETURNS[..5], 2).is_err());
        assert!(trial_std_dev(&RETURNS[..6], 3).is_err());
    }

    #[test]
    fn spa_rejects_unresolved_dispersion_before_bootstrap() {
        for unresolved in [0.0, 64.0 * f64::EPSILON, f64::NAN, f64::INFINITY] {
            let err = validate_relative_se(unresolved).unwrap_err();
            assert!(matches!(err, Error::Computation(_)), "{err}");
        }
        assert!(validate_relative_se(65.0 * f64::EPSILON).is_ok());

        let mut exact = vec![1.0, -1.0, 1.0, -1.0];
        let err = prepare(&mut exact, 0.0, true)
            .err()
            .expect("zero q cancels");
        assert!(matches!(err, Error::Computation(_)), "{err}");
    }
}
