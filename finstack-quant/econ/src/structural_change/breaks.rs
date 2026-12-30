//! Multiple-break regression on the first-release sample visible at an inclusive cutoff.
//!
//! The best full-sample partition describes historical regimes. The monitor separately
//! tests expanding prefixes, so its first alert can follow the estimated beginning of a new
//! regime.

use crate::{
    Covariance, CusumTest, LinearSpec, check_level, check_workspace, chow_test, cusum_test, linear,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng, special_functions::f_survival, stats::LeastSquares,
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Search for changes in all coefficients of an unweighted regression with an intercept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreaksSpec {
    /// Names of regressors excluding the constant. Empty for a change in mean.
    pub names: Vec<String>,
    /// One row per consecutive period, with columns in name order. Use empty rows for means.
    pub x: Vec<Vec<f64>>,
    /// One finite outcome per observation period in a common unit. Use values observed at first
    /// publication so later revisions cannot change historical monitoring.
    pub y: Vec<f64>,
    /// Consecutive period ordinals from oldest to newest.
    pub periods: Vec<i32>,
    /// Day each row first became complete, measured from 1970-01-01 in nondecreasing order.
    pub available: Vec<i32>,
    /// Inclusive scoring day in days since 1970-01-01. Only rows with `available` on or before
    /// this day enter the visible sample.
    pub as_of: i32,
    /// Minimum observations on each side, strictly more than the coefficient count.
    pub min_segment: usize,
    /// Largest break count compared by BIC, at least one. The visible sample must contain at
    /// least `max_breaks + 1` segments of length `min_segment`.
    pub max_breaks: usize,
    /// Family-wise false alarm probability for the sequential monitor, strictly between 0 and 1.
    pub alpha: f64,
    /// Number of Gaussian bootstrap paths for the single-look supremum F test, at least two.
    /// The sequential alarm uses a separate analytic bound.
    pub replications: usize,
    /// Deterministic PCG seed for the simulated null distribution.
    pub seed: u32,
}

/// First significant change found by monitoring expanding prefixes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreakAlarm {
    /// First period assigned to the new regime as estimated on this prefix.
    pub estimated_period: i32,
    /// Publication day when the prefix first became available.
    pub detected_on: i32,
    /// Number of chronological observations in this prefix.
    pub observations: usize,
    /// Conservative upper bound on a sequential, search-adjusted p-value.
    pub adjusted_p_value: f64,
}

/// Stability diagnostics at the decision cutoff and the first historical alert.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreaksFit {
    /// Number of consecutive first-release rows available on or before the cutoff, shared by
    /// the retrospective fits.
    pub n_obs: usize,
    /// OLS residual CUSUM for the full dated sample.
    pub cusum: CusumTest,
    /// First period after the best single split, irrespective of significance.
    pub split_period: i32,
    /// Largest Chow statistic over all admissible single splits.
    pub sup_f: f64,
    /// Bootstrap upper-tail probability accounting for the search over splits at this cutoff.
    pub p_value: f64,
    /// BIC of the best partition with zero through max_breaks changes.
    pub bic: Vec<f64>,
    /// First period of each new segment in the minimum-BIC partition, in chronological order.
    pub break_periods: Vec<i32>,
    /// Segment coefficients in chronological order, constant then slopes in the supplied units.
    pub coefficients: Vec<Vec<f64>>,
    /// First alert, or null when no prefix clears the repeated-testing threshold.
    pub alarm: Option<BreakAlarm>,
}

// Input rows already use their first releases. Never use revised rows to
// infer which historical prefix first revealed the instability.
pub(crate) fn validate(spec: &BreaksSpec) -> Result<usize> {
    let total = spec.y.len();
    let k = spec.names.len() + 1;
    if spec.available.len() != total
        || spec.periods.len() != total
        || spec.x.len() != total
        || spec
            .periods
            .windows(2)
            .any(|p| p[0].checked_add(1) != Some(p[1]))
        || spec.available.windows(2).any(|p| p[1] < p[0])
        || spec
            .x
            .iter()
            .any(|r| r.len() != spec.names.len() || r.iter().any(|v| !v.is_finite()))
        || spec.y.iter().any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "Break search requires aligned finite rows and chronological releases".into(),
        ));
    }
    check_level(spec.alpha)?;
    let n = spec.available.partition_point(|&t| t <= spec.as_of);
    if spec.min_segment <= k
        || spec.max_breaks == 0
        || spec.max_breaks >= n / spec.min_segment
        || spec.replications < 2
    {
        return Err(Error::Validation("Break search needs two bootstrap draws and full segments with positive residual degrees of freedom".into()));
    }
    check_workspace(
        n.saturating_add(1)
            .saturating_pow(2)
            .saturating_mul(4)
            .saturating_add(n.saturating_mul(k).saturating_mul(40)),
    )?;
    crate::checks::check_work(
        n.saturating_pow(2)
            .saturating_mul(k.saturating_pow(2))
            .saturating_mul(n.saturating_add(spec.replications)),
        "Break search",
    )?;
    Ok(n)
}

struct Design {
    x: Vec<f64>,
    slopes: usize,
}

impl Design {
    fn fit(&self, y: &[f64], start: usize, end: usize) -> Result<LeastSquares> {
        LeastSquares::fit(
            &self.x[start * self.slopes..end * self.slopes],
            self.slopes,
            &y[start..end],
            true,
            None,
        )
    }

    fn rss(&self, y: &[f64], start: usize, end: usize) -> Result<f64> {
        let solution = self.fit(y, start, end)?;
        if crate::regression::linear::negligible_residual(
            solution.residuals(),
            &y[start..end],
            true,
        ) {
            // An exact fit has no residual scale for an alarm or BIC. Keep
            // sub-ULP solve noise from masquerading as evidence of a break.
            return Ok(0.);
        }
        neumaier_sum(solution.residuals().iter().map(|v| v * v))
    }
}

// Under fixed X and iid Gaussian errors, the null coefficients and variance
// cancel from the F statistic. Simulate fresh standard normals and repeat
// the entire trimmed split search on each draw.
fn bootstrap(
    spec: &BreaksSpec,
    design: &Design,
    n: usize,
    observed: f64,
    mut visit: impl FnMut(&[f64], f64, &[f64]) -> Result<()>,
) -> Result<f64> {
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    let h = spec.min_segment;
    let k = design.slopes + 1;
    let mut y = vec![0.; n];
    let mut tail = 0;
    let mut split_rss = Vec::with_capacity(n - 2 * h + 1);
    for _ in 0..spec.replications {
        for v in &mut y {
            *v = rng.normal(0., 1.)?;
        }
        let pooled = design.rss(&y, 0, n)?;
        split_rss.clear();
        for split in h..=n - h {
            split_rss.push(design.rss(&y, 0, split)? + design.rss(&y, split, n)?);
        }
        visit(&y, pooled, &split_rss)?;
        let best = split_rss.iter().copied().fold(f64::INFINITY, f64::min);
        let statistic = ((pooled - best).max(0.) / k as f64) / (best / (n - 2 * k) as f64);
        if !statistic.is_finite() {
            return Err(Error::Computation(
                "Unresolved bootstrap break statistic".into(),
            ));
        }
        tail += usize::from(statistic >= observed);
    }
    Ok((tail + 1) as f64 / (spec.replications + 1) as f64)
}

fn best_split(cost: &[Vec<f64>], h: usize, end: usize) -> usize {
    let rss = |s: usize| cost[0][s] + cost[s][end];
    (h + 1..=end - h).fold(h, |best, s| if rss(s) < rss(best) { s } else { best })
}

fn first_alarm(spec: &BreaksSpec, cost: &[Vec<f64>]) -> Result<Option<BreakAlarm>> {
    let h = spec.min_segment;
    let k = spec.names.len() + 1;
    for end in 2 * h..cost.len() {
        let s = best_split(cost, h, end);
        let rss = cost[0][s] + cost[s][end];
        if rss == 0. {
            continue;
        }
        let df = end - 2 * k;
        let f = ((cost[0][end] - rss).max(0.) / k as f64) / (rss / df as f64);
        // Look j tests j splits. Allocate alpha/[j(j+1)] to that look,
        // whose sum over any monitoring lifetime cannot exceed alpha.
        let j = (end - 2 * h + 1) as f64;
        let adjusted = f_survival(f, k, df)? * j * j * (j + 1.);
        if adjusted <= spec.alpha {
            return Ok(Some(BreakAlarm {
                estimated_period: spec.periods[s],
                detected_on: spec.available[end - 1],
                observations: end,
                adjusted_p_value: adjusted,
            }));
        }
    }
    Ok(None)
}

pub(crate) struct PartitionPath {
    pub(crate) rss: Vec<Vec<f64>>,
    pub(crate) endpoints: Vec<Vec<usize>>,
}

// Bai–Perron pure structural change. Each endpoint considers all admissible
// preceding segments. A reverse pass gives suffix costs for date profiles.
pub(crate) fn segmentation(spec: &BreaksSpec, cost: &[Vec<f64>], reverse: bool) -> PartitionPath {
    let n = cost.len() - 1;
    let h = spec.min_segment;
    let loss = |a: usize, b: usize| {
        if reverse {
            cost[n - b][n - a]
        } else {
            cost[a][b]
        }
    };
    let mut rss = vec![(0..=n).map(|end| loss(0, end)).collect::<Vec<_>>()];
    let mut parents = Vec::new();
    let mut endpoints = vec![vec![0, n]];
    for m in 1..=spec.max_breaks {
        let mut next = vec![f64::INFINITY; n + 1];
        let mut split = vec![0; n + 1];
        for end in (m + 1) * h..=n {
            for (s, &prefix) in rss[m - 1].iter().enumerate().take(end - h + 1).skip(m * h) {
                let candidate = prefix + loss(s, end);
                if candidate < next[end] {
                    next[end] = candidate;
                    split[end] = s;
                }
            }
        }
        parents.push(split);
        rss.push(next);
        let mut path = vec![n];
        let mut end = n;
        for row in parents.iter().rev() {
            end = row[end];
            path.push(end);
        }
        path.push(0);
        path.reverse();
        endpoints.push(path);
    }
    PartitionPath { rss, endpoints }
}

fn select_partition(
    spec: &BreaksSpec,
    path: &PartitionPath,
    n: usize,
) -> Result<(Vec<f64>, usize)> {
    let k = spec.names.len() + 1;
    let mut bic = Vec::new();
    let mut selected = 0;
    for (m, losses) in path.rss.iter().enumerate() {
        let sample = n as f64;
        let penalty = ((m + 1) * k + m + 1) as f64;
        let score = sample
            * (elementary::log(std::f64::consts::TAU) + 1. + elementary::log(losses[n])
                - elementary::log(sample))
            + penalty * elementary::log(sample);
        if !score.is_finite() {
            return Err(Error::Validation(
                "Break BIC requires positive residual variance in the partition".into(),
            ));
        }
        if m > 0 && score < bic[selected] {
            selected = m;
        }
        bic.push(score);
    }
    Ok((bic, selected))
}

pub(crate) struct BreakAnalysis {
    pub(crate) fit: BreaksFit,
    pub(crate) path: PartitionPath,
    pub(crate) cost: Vec<Vec<f64>>,
    pub(crate) ols: LinearSpec,
    pub(crate) x: Vec<f64>,
}

/// Date multiple coefficient breaks and monitor expanding samples for instability.
///
/// Use first releases only. Fit an intercept and all slopes separately in
/// each segment following Bai and Perron (2003).
/// BIC charges one parameter per break and one common residual variance.
/// The Gaussian bootstrap repeats the full single-split search. The sequential
/// alarm separately uses Bonferroni over splits and spends alpha / (j × (j + 1))
/// at the jth eligible prefix. Both tests assume fixed predictors and independent
/// Gaussian errors of common variance. The CUSUM diagnostic uses a Brownian bridge.
///
/// # Arguments
///
/// * `spec` - [`crate::BreaksSpec`] aligns finite first-release outcomes and predictor rows
///   on consecutive observation periods. Record publication days separately and set the
///   inclusive cutoff on that day scale. Choose the minimum segment length and break cap so
///   every segment can be fitted in the visible sample. `alpha` controls sequential false
///   alarms, while seeded Gaussian draws calibrate the single-look split search.
///
/// # Returns
///
/// The BIC path by break count, selected segment coefficients, one-break test and CUSUM
/// diagnostic. `break_periods` dates the fitted historical changes. The optional `alarm`
/// records the first eligible alert from prefix monitoring.
///
/// # Errors
///
/// Rejects gaps, deficient segments, zero unrestricted variance, invalid
/// timing, insufficient history or excessive workspace or search work.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BreaksSpec, StabilitySpec, breaks, stability};
///
/// let data = BreaksSpec {
///     names: vec![], x: vec![vec![]; 18], // Intercept-only changes in mean.
///     y: vec![1., 2., 1., 2., 1., 2., 11., 12., 11., 12., 11., 12., 4., 5., 4., 5., 4., 5.],
///     periods: (100..118).collect(), available: (200..218).collect(), as_of: 217,
///     min_segment: 4, max_breaks: 2, alpha: 0.05, replications: 49, seed: 8,
/// };
/// let dated = breaks(&data)?;
/// assert_eq!(dated.bic.len(), 3); // Zero, one or two breaks.
/// let tests = stability(&StabilitySpec {
///     data, known_period: Some(106), confidence_breaks: Some(2), factors: None,
/// })?;
/// assert!(tests.chow.is_some());
/// assert_eq!(tests.date_sets.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Bai and Perron (2003). [Computation and Analysis of Multiple Structural Change
///   Models](https://doi.org/10.1002/jae.659). Segmented least squares motivates the
///   retrospective partition. The prefix alert uses its own error-spending rule.
pub fn breaks(spec: &BreaksSpec) -> Result<BreaksFit> {
    Ok(analyze(spec, true, |_, _, _| Ok(()))?.fit)
}

// Supply each null draw and all single-split losses to extended scans, so
// their null samples and the sup-F reference remain exactly aligned.
pub(crate) fn analyze(
    spec: &BreaksSpec,
    monitor: bool,
    visit: impl FnMut(&[f64], f64, &[f64]) -> Result<()>,
) -> Result<BreakAnalysis> {
    let n = validate(spec)?;
    let h = spec.min_segment;
    let y = &spec.y[..n];
    let design = Design {
        x: spec.x[..n].iter().flatten().copied().collect(),
        slopes: spec.names.len(),
    };
    let ols = LinearSpec {
        names: spec.names.clone(),
        intercept: true,
        covariance: Covariance::Classical,
        level: 0.95,
        weights: None,
        periods: None,
        clusters: None,
        other_clusters: None,
    };
    let pooled = linear(&design.x, y, &ols)?;
    let cusum = cusum_test(&pooled)?;
    let mut cost = vec![vec![f64::INFINITY; n + 1]; n + 1];
    for (start, row) in cost.iter_mut().enumerate().take(n - h + 1) {
        if start != 0 && start < h {
            continue;
        }
        for (end, value) in row.iter_mut().enumerate().skip(start + h) {
            *value = design.rss(y, start, end)?;
        }
    }
    let split = best_split(&cost, h, n);
    let sup_f = chow_test(&design.x, y, split, &ols)?.statistic;
    let path = segmentation(spec, &cost, false);
    let (bic, selected) = select_partition(spec, &path, n)?;
    let endpoints = &path.endpoints[selected];
    // Full-vintage smoothed factor estimates do not exist at earlier prefixes.
    let alarm = if monitor {
        first_alarm(spec, &cost)?
    } else {
        None
    };
    let coefficients = endpoints
        .windows(2)
        .map(|w| {
            design
                .fit(y, w[0], w[1])
                .map(|fit| fit.coefficients().to_vec())
        })
        .collect::<Result<_>>()?;
    let fit = BreaksFit {
        n_obs: n,
        cusum,
        split_period: spec.periods[split],
        sup_f,
        p_value: bootstrap(spec, &design, n, sup_f, visit)?,
        bic,
        break_periods: endpoints[1..endpoints.len() - 1]
            .iter()
            .map(|&s| spec.periods[s])
            .collect(),
        coefficients,
        alarm,
    };
    Ok(BreakAnalysis {
        fit,
        path,
        cost,
        ols,
        x: design.x,
    })
}
