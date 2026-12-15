use crate::{
    PValueAdjustment, adjust_p_values, check_workspace, mean_reversion,
    regression::linear::negligible_residual,
    series::{correlogram::bartlett_hac, scaled_levels},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::norm_cdf,
        stats::LeastSquares,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Deterministic component permitted by the stationary null.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KpssRegression {
    /// Fluctuations about a constant level.
    Constant,
    /// Fluctuations about a fitted linear trend.
    Trend,
}

/// Settings for the KPSS stationary-null test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KpssSpec {
    /// Largest included Bartlett lag, between zero and N − 1.
    pub bandwidth: usize,
    /// Deterministic terms removed before calculating partial sums.
    pub regression: KpssRegression,
}

/// Relationship of the true tail probability to a published table endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KpssBound {
    /// The right-tail probability is below 0.01.
    Below,
    /// The right-tail probability exceeds 0.10.
    Above,
}

/// KPSS right-tailed test. Reject stationarity above the selected critical value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KpssTest {
    /// Number of levels in the series.
    pub n_obs: usize,
    /// Largest included Bartlett lag.
    pub bandwidth: usize,
    /// Fitted deterministic component under the null hypothesis.
    pub regression: KpssRegression,
    /// Sum of squared partial sums divided by N² and the long-run variance.
    pub statistic: f64,
    /// Interpolated asymptotic probability, clipped to the published 1–10% range.
    pub p_value: f64,
    /// Direction beyond the table, absent for an in-range statistic.
    pub p_bound: Option<KpssBound>,
    /// Critical value at 1% significance.
    pub critical_1pct: f64,
    /// Critical value at 2.5% significance.
    pub critical_2_5pct: f64,
    /// Critical value at 5% significance.
    pub critical_5pct: f64,
    /// Critical value at 10% significance.
    pub critical_10pct: f64,
}

/// Test level or trend stationarity against a random-walk component.
///
/// Use the same deterministic terms as in a complementary unit-root test.
/// The right tail is linearly interpolated from Table 1 of
/// [Kwiatkowski et al. (1992)](https://doi.org/10.1016/0304-4076(92)90104-Y).
///
/// # Arguments
///
/// * `y` - At least three consecutive finite levels in chronological order,
///   equally spaced and measured in common units such as basis points.
/// * `spec` - Constant or trend null and fixed maximum Bartlett lag in periods.
///   A zero bandwidth uses only contemporaneous residual variance.
///
/// # Errors
///
/// Rejects invalid observations or bandwidth, negligible detrended variation,
/// excessive work or workspace, and unrepresentable long-run variance.
pub fn kpss(y: &[f64], spec: &KpssSpec) -> Result<KpssTest> {
    let n = y.len();
    if spec.bandwidth >= n || n.saturating_mul(spec.bandwidth + 1) > 1_000_000_000 {
        return Err(Error::Validation(
            "Invalid or excessive KPSS bandwidth".into(),
        ));
    }
    let levels = centered(y)?;
    let dates: Vec<_> = (0..n as i64).collect();
    let (residuals, table) = match spec.regression {
        KpssRegression::Constant => (levels, [0.347, 0.463, 0.574, 0.739]),
        KpssRegression::Trend => {
            let trend: Vec<_> = dates.iter().map(|&t| t as f64).collect();
            let fit = LeastSquares::fit(&trend, 1, &levels, true, None)?;
            if negligible_residual(fit.residuals(), &levels, true) {
                return Err(Error::Validation(
                    "KPSS requires detrended variation".into(),
                ));
            }
            (fit.residuals().to_vec(), [0.119, 0.146, 0.176, 0.216])
        }
    };
    let variance = bartlett_hac(&dates, spec.bandwidth + 1, &residuals, None, false)?[0][0];
    let mut partial = NeumaierAccumulator::new();
    let mut squares = NeumaierAccumulator::new();
    for &e in &residuals {
        partial.add(e)?;
        squares.add(partial.get_total()?.powi(2))?;
    }
    let sum = squares.get_total()?;
    let statistic = sum / (n as f64).powi(2) / variance;
    if !statistic.is_finite() || statistic <= 0.0 {
        return Err(Error::Internal("Unresolved KPSS long-run variance".into()));
    }
    let probabilities = [0.10, 0.05, 0.025, 0.01];
    let (p_value, p_bound) = if statistic < table[0] {
        (0.10, Some(KpssBound::Above))
    } else if statistic > table[3] {
        (0.01, Some(KpssBound::Below))
    } else {
        let j = table.partition_point(|&c| c < statistic).max(1);
        let weight = (statistic - table[j - 1]) / (table[j] - table[j - 1]);
        (
            probabilities[j - 1] * (1.0 - weight) + probabilities[j] * weight,
            None,
        )
    };
    Ok(KpssTest {
        n_obs: n,
        bandwidth: spec.bandwidth,
        regression: spec.regression,
        statistic,
        p_value,
        p_bound,
        critical_10pct: table[0],
        critical_5pct: table[1],
        critical_2_5pct: table[2],
        critical_1pct: table[3],
    })
}

/// One overlapping variance ratio and its random-walk test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceRatio {
    /// Number of periods per overlapping difference.
    pub horizon: usize,
    /// Debiased horizon variance divided by horizon times one-period variance.
    pub ratio: f64,
    /// Signed heteroskedasticity-robust normal statistic against a ratio of one.
    pub statistic: f64,
    /// Unadjusted two-sided asymptotic normal probability.
    pub p_value: f64,
    /// Holm-adjusted probability over the requested horizons.
    pub adjusted_p_value: f64,
}

/// Jointly reported variance ratios with multiplicity correction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceRatioTest {
    /// Number of original levels, one more than the number of increments.
    pub n_obs: usize,
    /// Results in the supplied horizon order.
    pub tests: Vec<VarianceRatio>,
}

/// Test random-walk variance scaling with estimated drift at several horizons.
///
/// The [Lo–MacKinlay](https://www.nber.org/papers/w2168) statistic uses
/// overlapping debiased variances and a heteroskedasticity-robust null law.
/// Ratios below one suggest negatively correlated changes. They alone cannot
/// establish stationary levels.
///
/// # Arguments
///
/// * `y` - Equally spaced, consecutive finite levels, oldest first. Use log
///   prices when one-period changes should be continuously compounded returns.
/// * `horizons` - Nonempty list of distinct integer holding periods from two
///   to the number of levels minus two. Together these form one Holm family.
///
/// # Errors
///
/// Rejects invalid horizons, nonfinite data, constant changes, unresolved
/// robust variance, excessive work or workspace and numerical failure.
pub fn variance_ratio(y: &[f64], horizons: &[usize]) -> Result<VarianceRatioTest> {
    let n = y.len().saturating_sub(1);
    let max = horizons.iter().copied().max().unwrap_or_default();
    if max < 2 || max >= n || horizons.len() > max || n.saturating_mul(max) > 1_000_000_000 {
        return Err(Error::Validation(
            "Invalid or excessive variance-ratio horizons".into(),
        ));
    }
    let x = centered(y)?;
    let mut seen = vec![false; max + 1];
    for &h in horizons {
        if h < 2 || std::mem::replace(&mut seen[h], true) {
            return Err(Error::Validation(
                "Variance-ratio horizons must be distinct and at least two".into(),
            ));
        }
    }
    let drift = (x[n] - x[0]) / n as f64;
    let squares: Vec<_> = x
        .windows(2)
        .map(|w| (w[1] - w[0] - drift).powi(2))
        .collect();
    let total = neumaier_sum(squares.iter().copied())?;
    if total <= n as f64 * (f64::EPSILON * 8.).powi(2) {
        return Err(Error::Validation(
            "Variance ratios require varying increments".into(),
        ));
    }
    let mut deltas = Vec::with_capacity(max - 1);
    for lag in 1..max {
        let products = squares[lag..].iter().zip(&squares).map(|(a, b)| a * b);
        deltas.push(neumaier_sum(products)? / total.powi(2));
    }
    let mut tests = Vec::with_capacity(horizons.len());
    for &horizon in horizons {
        let q = horizon as f64;
        let sum = neumaier_sum(
            x[horizon..]
                .iter()
                .zip(&x)
                .map(|(a, b)| (a - b - q * drift).powi(2)),
        )?;
        let divisor = q * (n + 1 - horizon) as f64 * (1.0 - q / n as f64);
        let ratio = (sum / divisor) / (total / (n - 1) as f64);
        let variance = neumaier_sum(
            deltas[..horizon - 1]
                .iter()
                .enumerate()
                .map(|(j, d)| d * (2.0 * (1.0 - (j + 1) as f64 / q)).powi(2)),
        )?;
        let statistic = (ratio - 1.0) / variance.sqrt();
        if !statistic.is_finite() {
            return Err(Error::Validation(
                "Variance-ratio robust variance is unresolved".into(),
            ));
        }
        tests.push(VarianceRatio {
            horizon,
            ratio,
            statistic,
            p_value: 2.0 * norm_cdf(-statistic.abs())?,
            adjusted_p_value: 0.0,
        });
    }
    let raw: Vec<_> = tests.iter().map(|t| t.p_value).collect();
    for (test, p) in tests
        .iter_mut()
        .zip(adjust_p_values(&raw, PValueAdjustment::Holm)?)
    {
        test.adjusted_p_value = p;
    }
    Ok(VarianceRatioTest {
        n_obs: y.len(),
        tests,
    })
}

// Remove a common offset before taking the average. This preserves small
// variations in series with a large baseline, then scales to unit range.
pub(super) fn centered(y: &[f64]) -> Result<Vec<f64>> {
    if y.len() < 3 || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "Expected at least three finite levels".into(),
        ));
    }
    check_workspace(y.len().saturating_mul(64))?;
    let (mut x, _) = scaled_levels(y)?;
    let first = x[0];
    let shift = neumaier_sum(x.iter().map(|v| v - first))? / x.len() as f64;
    let mut scale = 0.0_f64;
    for v in &mut x {
        *v = (*v - first) - shift;
        scale = scale.max(v.abs());
    }
    if scale == 0.0 {
        return Err(Error::Validation(
            "Levels must have positive variation".into(),
        ));
    }
    for v in &mut x {
        *v /= scale;
    }
    Ok(x)
}

/// Conditional Gaussian fit of a continuous-time Ornstein–Uhlenbeck process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OuFit {
    /// Number of one-step transitions.
    pub n_obs: usize,
    /// Elapsed time per sample, in the caller's chosen unit.
    pub time_step: f64,
    /// Fitted one-step persistence, strictly between zero and one.
    pub phi: f64,
    /// Positive speed of reversion per time unit.
    pub speed: f64,
    /// Estimated long-run mean in level units.
    pub equilibrium: f64,
    /// Instantaneous diffusion in level units per square root of time.
    pub diffusion: f64,
    /// Long-run marginal standard deviation in level units.
    pub stationary_volatility: f64,
    /// Time for the conditional mean deviation to halve, in time units.
    pub half_life: f64,
}

/// Calibrate an Ornstein–Uhlenbeck process using its exact Gaussian transition.
///
/// The conditional maximum likelihood estimate divides the one-step
/// residual sum of squares by the number of transitions. The model uses
/// `dX = speed × (equilibrium − X) dt + diffusion dW`.
///
/// # Arguments
///
/// * `y` - At least four chronological, equally spaced finite levels,
///   for example spreads in basis points with no missing observations.
/// * `time_step` - Positive finite time per observation. Use 1 for periods
///   or 1/252 for annual units with 252 equally spaced trading observations.
///
/// # Errors
///
/// Rejects nonpositive or unstable persistence, zero residual variance,
/// invalid observations or time steps, and unrepresentable parameters.
pub fn ou_fit(y: &[f64], time_step: f64) -> Result<OuFit> {
    if y.len() < 4 || !time_step.is_finite() || time_step <= 0.0 {
        return Err(Error::Validation(
            "OU needs four or more levels and a positive time step".into(),
        ));
    }
    let fit = mean_reversion(y)?;
    let phi = fit.phi;
    let Some(equilibrium) = fit.equilibrium.filter(|_| phi > 0.0) else {
        return Err(Error::Validation("An OU fit needs 0 < phi < 1".into()));
    };
    let (mut x, scale) = scaled_levels(y)?;
    let origin = x[0];
    for v in &mut x {
        *v -= origin;
    }
    let residuals = innovations(&x, phi)?;
    let sd = (neumaier_sum(residuals.iter().map(|e| e * e))? / fit.n_obs as f64).sqrt();
    let speed = -phi.ln() / time_step;
    let stationary_volatility = sd / ((1. - phi) * (1. + phi)).sqrt() * scale;
    let diffusion = stationary_volatility * speed.sqrt() * std::f64::consts::SQRT_2;
    let half_life = std::f64::consts::LN_2 / speed;
    if [speed, stationary_volatility, diffusion, half_life]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0)
    {
        return Err(Error::Internal(
            "OU parameters exceed the finite range".into(),
        ));
    }
    Ok(OuFit {
        n_obs: fit.n_obs,
        time_step,
        phi,
        speed,
        equilibrium,
        diffusion,
        stationary_volatility,
        half_life,
    })
}

pub(super) fn innovations(y: &[f64], phi: f64) -> Result<Vec<f64>> {
    let mut residuals: Vec<_> = y.windows(2).map(|w| (-phi).mul_add(w[0], w[1])).collect();
    let shift = neumaier_sum(residuals.iter().copied())? / residuals.len() as f64;
    for e in &mut residuals {
        *e -= shift;
    }
    if negligible_residual(&residuals, &y[1..], true) {
        return Err(Error::Validation(
            "AR(1) innovations have negligible variation".into(),
        ));
    }
    Ok(residuals)
}
