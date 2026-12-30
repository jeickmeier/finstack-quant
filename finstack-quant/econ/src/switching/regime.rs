//! Estimate a two-state regression on the training prefix and keep its
//! scaling and parameters for the holdout. The shared lag design also aligns
//! all candidate delays for threshold searches on a common outcome sample.

use crate::{
    check_names, check_workspace,
    checks::map_core_numeric,
    fit::{Chain, fit_intercept_only},
    optimize::{MAX_PARAMETERS, minimize_checked},
    scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::cholesky_pivoted,
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Number of Markov chain parameters (two means, two log variances, two switch logits).
const FIXED_PARAMS: usize = 6;
/// Maximum number of slopes per state fitting within [`MAX_PARAMETERS`].
const MAX_SLOPES: usize = (MAX_PARAMETERS - FIXED_PARAMS) / 2;
/// Maximum post-lag training observations accepted for switching regression.
const MAX_REGIME_OBS: usize = 100_000;

// Both switching models condition on past observations. For SETAR the common
// sample may start later than the AR order to allow several threshold delays.
pub(crate) fn lagged(
    y: &[f64],
    names: &[String],
    x: &[f64],
    lags: usize,
    first: usize,
) -> Result<(Vec<String>, Vec<f64>)> {
    let width = names.len();
    let cols = width.saturating_add(lags);
    if first < lags
        || first >= y.len()
        || y.len().checked_mul(width) != Some(x.len())
        || y.iter().chain(x).any(|v| !v.is_finite())
    {
        return Err(Error::Validation("Expected consecutive finite observations, rectangular predictors and enough history for each lag".into()));
    }
    check_workspace(
        y.len()
            .saturating_mul(cols.saturating_add(2))
            .saturating_mul(16),
    )?;
    let mut terms = names.to_vec();
    terms.extend((1..=lags).map(|i| format!("lag_{i}")));
    check_names(&terms, true)?;
    terms.insert(0, "intercept".into());
    let mut design = Vec::with_capacity((y.len() - first) * cols);
    for i in first..y.len() {
        design.extend_from_slice(&x[i * width..(i + 1) * width]);
        design.extend(y[i - lags..i].iter().rev().copied());
    }
    Ok((terms, design))
}

/// Two-state Gaussian switching regression on one chronological series.
///
/// With `p` supplied predictors plus outcome lags in total, retain at least
/// `max(8, 2p + 6)` training observations after lag conditioning and at most
/// 100,000. The remaining rows update the same two equations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegimeSpec {
    /// Finite consecutive outcomes, oldest first, in one consistent unit.
    pub y: Vec<f64>,
    /// Unique predictor names, excluding the automatic intercept and lag terms.
    pub names: Vec<String>,
    /// Known predictors by date, flattened by row including the initial lag dates.
    /// Supply an empty vector for an intercept-only or autoregressive equation.
    pub x: Vec<f64>,
    /// Number of observed outcome lags in both equations. At most 13 slopes in total.
    pub lags: usize,
    /// Number of initial dates used to estimate all parameters, including lag history.
    /// Later rows update probabilities with the fitted parameters held fixed.
    pub train_rows: usize,
}

/// State-specific regressions ordered by the mean at training-average predictors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegimeFit {
    /// Zero-based first modeled date, equal to the lag order.
    pub first: usize,
    /// Number of initial dates used for fitting, including lag history.
    pub train_rows: usize,
    /// Intercept, supplied variables, then observed outcome lags from newest to oldest.
    pub terms: Vec<String>,
    /// One coefficient vector per state in original units and term order.
    pub coefficients: [Vec<f64>; 2],
    /// State means holding all predictors at their training averages, in outcome units.
    pub means: [f64; 2],
    /// Conditional innovation variances in squared outcome units.
    pub variances: [f64; 2],
    /// Transition probabilities from row state to column state.
    pub transition: [[f64; 2]; 2],
    /// Expected uninterrupted spell lengths in modeled periods, equal to the
    /// reciprocals of the state exit probabilities.
    pub durations: [f64; 2],
    /// State probabilities before observing each modeled outcome, starting at first.
    pub predicted: Vec<[f64; 2]>,
    /// State probabilities after each outcome. Only dates from the training endpoint
    /// onwards avoid using later data to estimate parameters.
    pub filtered: Vec<[f64; 2]>,
    /// Retrospective probabilities using all supplied dates, including holdout rows.
    pub smoothed: Vec<[f64; 2]>,
    /// Conditional log likelihood of training outcomes after the initial lag dates.
    pub log_likelihood: f64,
    /// BFGS iterations polishing the chosen deterministic initialization.
    pub iterations: usize,
}

fn offset(x: &[f64], parameters: &[f64], width: usize, t: usize) -> Result<[f64; 2]> {
    let row = &x[t * width..(t + 1) * width];
    let (left, right) = parameters[FIXED_PARAMS..].split_at(width);
    Ok([scaled_dot(row, left)?, scaled_dot(row, right)?])
}

// The pooled design has unit-scale columns. Retain that scale in both
// states so a predictor supported only in the opposite state cannot be
// amplified into an apparently informative column. Include the intercept.
fn supported(x: &[f64], p: usize, smooth: &[[f64; 2]], state: usize) -> bool {
    let k = p + 1;
    let mut gram = vec![0.; k * k];
    let mut weighted = vec![0.; k];
    for (row, prob) in x.chunks_exact(p).zip(smooth) {
        weighted[0] = prob[state].sqrt();
        for (j, v) in row.iter().enumerate() {
            weighted[j + 1] = weighted[0] * v;
        }
        for (i, a) in weighted.iter().enumerate() {
            for (g, b) in gram[i * k..(i + 1) * k].iter_mut().zip(&weighted) {
                *g += a * b;
            }
        }
    }
    gram[0] > k as f64
        && cholesky_pivoted(&gram, k, 0.0).is_ok_and(|c| {
            c.rank == k && c.pivots[k - 1] > c.pivots[0] * smooth.len() as f64 * f64::EPSILON
        })
}

// Fit the state-specific slopes as part of the likelihood. Start at the
// pooled equation with state-dependent residual means or opposite slopes.
fn estimate(y: &[f64], x: &[f64], p: usize) -> Result<(Chain, [Vec<f64>; 2], usize)> {
    if p == 0 {
        let (chain, iterations) = fit_intercept_only(y)?;
        return Ok((chain, [vec![], vec![]], iterations));
    }
    let fit = LeastSquares::fit(x, p, y, true, None)
        .map_err(|err| map_core_numeric("Regime switching pooled regression failed", err))?;
    let variance = neumaier_sum(fit.residuals().iter().map(|r| r * r))
        .map_err(|err| map_core_numeric("Regime switching variance sum overflowed", err))?
        / y.len() as f64;
    let slopes = &fit.coefficients()[1..];
    let mut best = None;
    let mut minimum = f64::INFINITY;
    for (separation, spread, ratio) in [
        (0.8, 0., 1.),
        (0., 0., 0.2),
        (0.2, 0.6, 1.),
        (0.2, -0.6, 1.),
    ] {
        let delta = separation * variance.sqrt();
        let chain = Chain {
            means: [fit.coefficients()[0] - delta, fit.coefficients()[0] + delta],
            variances: [variance * ratio, variance],
            switch: [0.1, 0.1],
        };
        let mut start = chain.parameters().to_vec();
        for sign in [-1., 1.] {
            start.extend(
                slopes
                    .iter()
                    .map(|b| b + sign * spread * variance.sqrt() / (p as f64).sqrt()),
            );
        }
        let Ok(optimum) = minimize_checked(&start, |z| {
            Ok(-Chain::from_parameters(z).filter_with(y, |t| offset(x, z, p, t), None)?)
        }) else {
            continue;
        };
        let z = &optimum.point;
        let chain = Chain::from_parameters(z);
        if optimum.value >= minimum
            || !optimum.value.is_finite()
            || chain.variances.iter().any(|v| *v <= 1e-10)
            || chain.switch.iter().any(|v| !(1e-8..1. - 1e-8).contains(v))
        {
            continue;
        }
        let slopes = [
            z[FIXED_PARAMS..FIXED_PARAMS + p].to_vec(),
            z[FIXED_PARAMS + p..].to_vec(),
        ];
        if (chain.means[0] - chain.means[1]).abs() < 1e-6
            && (chain.variances[0] - chain.variances[1]).abs() < 1e-6
            && slopes[0]
                .iter()
                .zip(&slopes[1])
                .all(|(a, b)| (a - b).abs() < 1e-6)
        {
            continue;
        }
        let mut path = vec![[0.; 2]; y.len()];
        chain.filter_with(y, |t| offset(x, z, p, t), Some(&mut path))?;
        let mut smooth = path.clone();
        chain.smooth(&path, &mut smooth);
        if [0, 1].iter().any(|&i| !supported(x, p, &smooth, i)) {
            continue;
        }
        minimum = optimum.value;
        best = Some((chain, slopes, optimum.iterations));
    }
    best.ok_or_else(|| {
        Error::Computation(
            "No converged switching regression with two supported, full-rank state designs".into(),
        )
    })
}

/// Estimate two Gaussian regressions and update state probabilities on subsequent data.
///
/// Hamilton filtering uses stationary initial weights. All coefficients and the
/// innovation variance switch with the current state. Lagged outcomes are observed
/// regressors, without centering on previous hidden states. This matches
/// [MarkovRegression](https://www.statsmodels.org/stable/generated/statsmodels.tsa.regime_switching.markov_regression.MarkovRegression.html)
/// with switching slopes and variances. State labels use increasing conditional
/// means at training-average inputs, with variance breaking exact ties.
/// Use [`crate::markov_switching()`] for centered autoregressive errors,
/// more states or equations supplied by the caller.
///
/// # Arguments
///
/// * `spec` - [`crate::RegimeSpec`] combines finite consecutive outcomes with
///   known predictors flattened by date then name, including lag history.
///   Use empty names and predictor values when only the intercept and
///   outcome lags enter. Limit predictors plus lags to 13. Set `train_rows`
///   to the initial sample length including those lags. Later observations
///   update state probabilities at fixed parameters. For decision replay,
///   use filtered probabilities at or after the final training date and
///   exclude the smoother, which sees the entire holdout.
///
/// # Returns
///
/// The fitted equations in state order, transition matrix and expected
/// durations. Each probability path starts at `first` and includes holdout
/// dates. Predicted weights precede the current observation, filtered
/// weights include it and smoothed weights use all observations.
///
/// # Errors
///
/// Rejects malformed designs, too few training observations, singular predictors,
/// unidentified or unconverged states, excessive workspace and arithmetic overflow.
///
/// # Examples
///
/// Fit two location regimes and update their probabilities on two later outcomes.
///
/// ```
/// use finstack_quant_econ::{RegimeSpec, regime};
///
/// let fit = regime(&RegimeSpec {
///     y: vec![
///         -2.0, -1.4, -1.8, -2.1, 1.4, 1.9, 2.3, 1.7, -2.3,
///         -1.8, -1.6, -1.9, 2.3, 1.8, 1.6, 2.1, 1.7, -1.9,
///     ],
///     names: vec![], x: vec![], lags: 0, train_rows: 16,
/// })?;
/// assert_eq!(fit.filtered.len(), 18);
/// assert_eq!(fit.train_rows, 16);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Hamilton (1989), [A New Approach to the Economic Analysis of Nonstationary Time Series and the Business Cycle](https://doi.org/10.2307/1912559).
///   This two-state regression uses raw lagged outcomes as regressors.
pub fn regime(spec: &RegimeSpec) -> Result<RegimeFit> {
    let p = spec.names.len().saturating_add(spec.lags);
    let n = spec.train_rows.saturating_sub(spec.lags);
    if p > MAX_SLOPES
        || n < 8.max(2 * p + FIXED_PARAMS)
        || n > MAX_REGIME_OBS
        || spec.train_rows > spec.y.len()
    {
        return Err(Error::Validation(format!(
            "Regime fit needs up to {MAX_SLOPES} slopes and max(8, 2*slopes+{FIXED_PARAMS}) to {MAX_REGIME_OBS} training rows after lags"
        )));
    }
    let (terms, mut x) = lagged(&spec.y, &spec.names, &spec.x, spec.lags, spec.lags)?;
    let y = &spec.y[spec.lags..];
    let response = Standardized::new(&y[..n])?;
    let mut scales = Vec::with_capacity(p);
    for j in 0..p {
        let column: Vec<_> = x.chunks_exact(p).take(n).map(|r| r[j]).collect();
        let scale = Standardized::new(&column)?;
        for row in x.chunks_exact_mut(p) {
            row[j] = scale.apply(row[j])?;
        }
        scales.push(scale);
    }
    let (mut chain, mut slopes, iterations) = estimate(&response.values, &x[..n * p], p)?;
    if chain.means[0] > chain.means[1]
        || (chain.means[0].partial_cmp(&chain.means[1]) == Some(std::cmp::Ordering::Equal)
            && chain.variances[0] > chain.variances[1])
    {
        chain.means.swap(0, 1);
        chain.variances.swap(0, 1);
        chain.switch.swap(0, 1);
        slopes.swap(0, 1);
    }
    let mut z = chain.parameters().to_vec();
    z.extend(slopes.iter().flatten().copied());
    let means = [
        response.inverse(chain.means[0])?,
        response.inverse(chain.means[1])?,
    ];
    let variances = chain.variances.map(|v| v * response.scale * response.scale);
    let mut coefficients = [vec![means[0]], vec![means[1]]];
    for i in 0..2 {
        for (&b, scale) in slopes[i].iter().zip(&scales) {
            let slope = b * response.scale / scale.scale;
            coefficients[i][0] -= slope * scale.location;
            coefficients[i].push(slope);
        }
    }
    let mut path = response.values.clone();
    for &v in &y[n..] {
        path.push(response.apply(v)?);
    }
    let mut filtered = vec![[0.; 2]; y.len()];
    let mut smoothed = filtered.clone();
    let offsets = |t| offset(&x, &z, p, t);
    let (train_ll, ll) = chain.filter_with_cutoff(&path, n, offsets, Some(&mut filtered))?;
    let log_likelihood = train_ll - n as f64 * response.log_scale();
    let durations = chain.switch.map(f64::recip);
    if !log_likelihood.is_finite()
        || !ll.is_finite()
        || variances.iter().any(|&v| v <= 0. || !v.is_finite())
        || chain.switch.iter().any(|&s| s <= 0. || !s.is_finite())
        || durations.iter().any(|&d| d <= 0. || !d.is_finite())
        || coefficients
            .iter()
            .flatten()
            .chain(&means)
            .any(|x| !x.is_finite())
    {
        return Err(Error::Computation(
            "Unrepresentable regime likelihood or moments".into(),
        ));
    }
    chain.smooth(&filtered, &mut smoothed);
    let transition = chain.transition();
    let [a, b] = chain.switch;
    let mut predicted = vec![[b / (a + b), a / (a + b)]];
    predicted.extend(
        filtered[..filtered.len() - 1]
            .iter()
            .map(|r| [0, 1].map(|j| r[0] * transition[0][j] + r[1] * transition[1][j])),
    );
    Ok(RegimeFit {
        first: spec.lags,
        train_rows: spec.train_rows,
        terms,
        coefficients,
        means,
        variances,
        transition,
        durations,
        predicted,
        filtered,
        smoothed,
        log_likelihood,
        iterations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_compensates_catastrophic_cancellation() {
        let x = [1.0e16, 1.0, -1.0e16];
        let params = [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, // chain parameters
            1.0, 1.0, 1.0, // state 0 slopes
            -1.0, -1.0, -1.0, // state 1 slopes
        ];
        assert_eq!(offset(&x, &params, 3, 0).unwrap(), [1.0, -1.0]);
    }

    #[test]
    fn offset_handles_overflowing_products_in_both_states() {
        let x = [f64::MAX, 1., -f64::MAX];
        let params = [0., 0., 0., 0., 0., 0., 2., 1., 2., -2., 3., -2.];
        assert_eq!(offset(&x, &params, 3, 0).unwrap(), [1., 3.]);
        assert!(offset(&x, &params[..11], 3, 0).is_err());
    }
}
