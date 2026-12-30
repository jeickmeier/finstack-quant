//! Fixed-design Gaussian stability tests and pure structural break dating.
//! The restricted score statistic for adding all break interactions is the
//! explained fraction in their residualized span times n. By nested projection
//! this equals n times the proportional reduction in residual sum of squares.
//! Thus every score and Andrews scan uses the same admissible split losses.

use crate::{
    BreaksFit, BreaksSpec, ChowTest, DynamicFactorSpec, check_work, check_workspace, chow_test,
    dynamic_factor, ensure_finite_computation, map_core_numeric, max_abs,
    structural_change::{self, BreakAnalysis},
    with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        special_functions::f_survival,
        stats::{LeastSquares, mean, std_dev},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Test a single observed outcome for breaks in all regression coefficients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StabilitySpec {
    /// Dated first-release outcomes, predictors, trimming, significance level
    /// and Gaussian null simulation settings. Always includes a fitted constant.
    pub data: BreaksSpec,
    /// Optional period code for a prespecified Chow test. It must identify the first
    /// observation of the new regime in the visible sample, leaving positive residual degrees
    /// of freedom on each side.
    #[serde(default)]
    pub known_period: Option<i32>,
    /// Assumed true break count for joint date inference, between one and
    /// max_breaks. Omit to display sets at the BIC count without selection correction.
    #[serde(default)]
    pub confidence_breaks: Option<usize>,
    /// Optional monthly factor archive. Append smoothed scores in model order.
    /// The factor grid and cutoff must match the visible sample. Inference
    /// treats the fitted factors as fixed, so use a separate outcome series.
    #[serde(default)]
    pub factors: Option<DynamicFactorSpec>,
}

/// Upper-tail Monte Carlo test under a stable classical regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StabilityTest {
    /// Observed dimensionless scan summary or recursive path statistic, with larger values
    /// indicating instability.
    pub statistic: f64,
    /// Inclusive upper tail with one added to the exceedances and draw count.
    pub p_value: f64,
    /// Simulated upper critical value for strict exceedance. Null when the
    /// requested significance is below the minimum attainable probability.
    pub critical: Option<f64>,
}

/// Test a coefficient break at an unknown date over the trimmed dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StabilityScan {
    /// Statistic at each candidate in scan_periods order.
    pub values: Vec<f64>,
    /// First new-regime period for the earliest maximizer.
    pub peak_period: i32,
    /// Largest statistic on the trimmed date grid, calibrated against simulated maxima on that
    /// grid.
    pub supremum: StabilityTest,
    /// Equally weighted arithmetic mean over dates.
    pub average: StabilityTest,
    /// Log of the average of the exponential of half each statistic.
    pub exponential: StabilityTest,
}

/// Globally optimal partition for a fixed number of changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreakPartition {
    /// First period after each change, in increasing order.
    pub periods: Vec<i32>,
    /// Sum of squared residuals in squared response units.
    pub rss: f64,
    /// F statistic relative to a stable model, absent at zero changes.
    /// Dates were optimized, so the fixed-date F law does not apply.
    pub f_statistic: Option<f64>,
    /// Bonferroni upper bound on the null tail over all partitions at this
    /// count. Absent for zero changes.
    pub p_upper_bound: Option<f64>,
}

/// Projection of a simultaneous confidence set onto one break date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreakDateSet {
    /// Estimated first period after this change at the chosen count.
    pub estimate: i32,
    /// Admissible first periods for this ordered change.
    pub candidates: Vec<i32>,
    /// Minimum RSS over every admissible partition constrained to each candidate.
    pub profile_rss: Vec<f64>,
    /// Included periods, preserving any holes rather than reporting only endpoints.
    pub periods: Vec<i32>,
}

/// Parameter stability, calibrated scan paths and multiple-break confidence sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StabilityFit {
    /// Null restrictions shared by the stability tests.
    pub null: String,
    /// Direction of rejection for the reported test statistics.
    pub tail: String,
    /// Reference laws, empirical calibration and date-set construction.
    pub reference: String,
    /// Chronological periods available at the specified cutoff.
    pub periods: Vec<i32>,
    /// Intercept then the supplied regressors and any appended factors.
    pub terms: Vec<String>,
    /// There is no lag search. Predictor columns are taken as supplied.
    pub lag_search: String,
    /// Per-test nominal size and joint date-set error bound.
    pub alpha: f64,
    /// Number of null draws used in each simulated comparison.
    pub replications: usize,
    /// Seed used to repeat the fixed-design Gaussian simulation at the reported replication
    /// count.
    pub seed: u32,
    /// BIC-optimal segment estimates, OLS CUSUM and single-split diagnostics.
    /// Historical monitoring is suppressed for smoothed-factor regressions.
    pub fit: BreaksFit,
    /// Classical Chow test for the prespecified first period of a new regime, absent when no
    /// known date was supplied.
    pub chow: Option<ChowTest>,
    /// First new-regime period for each admissible split.
    pub scan_periods: Vec<i32>,
    /// Andrews F statistics for all-coefficient changes.
    pub andrews: StabilityScan,
    /// Restricted Gaussian score statistics for the same change dates.
    pub score: StabilityScan,
    /// Twice the profiled Gaussian log-likelihood gain at each split.
    pub likelihood_ratio: StabilityScan,
    /// Periods following the initial full-rank estimation block.
    pub recursive_periods: Vec<i32>,
    /// Standardized one-step recursive forecast errors, in response units.
    pub recursive_residuals: Vec<f64>,
    /// Cumulative recursive residuals divided by their sample standard
    /// deviation and the square root of their count.
    pub cusum_path: Vec<f64>,
    /// Cumulative fraction of total recursive residual energy.
    pub squared_path: Vec<f64>,
    /// Largest absolute CUSUM divided by the linear boundary 1 + 2r.
    pub recursive_cusum: StabilityTest,
    /// Largest absolute deviation of squared_path from elapsed fraction r.
    pub cusum_squared: StabilityTest,
    /// Optimal partitions in order from zero through the maximum count.
    pub partitions: Vec<BreakPartition>,
    /// Unweighted double maximum of the optimized F statistic across counts.
    pub udmax: f64,
    /// Upper tail bound accounting for the search over counts and partitions.
    pub udmax_p_upper_bound: f64,
    /// Number of changes assumed for the date sets, zero if BIC found none.
    pub confidence_breaks: usize,
    /// Simultaneous projections in chronological order, empty at zero changes.
    pub date_sets: Vec<BreakDateSet>,
    /// Smoothed monthly scores by period and factor if an archive was supplied.
    pub factor_scores: Option<Vec<Vec<f64>>>,
    /// Sensitivities by BIC-selected segment and then by smoothed factor in
    /// model order. Absent without a factor archive. The regression treats
    /// the estimated scores as fixed, excluding first-stage uncertainty.
    pub factor_loadings: Option<Vec<Vec<f64>>>,
    /// Cautions on the assumed break count, calibration and treatment of any estimated factors
    /// as fixed regressors.
    pub warnings: Vec<String>,
}

// Use the last residual in each expanding regression. The deletion identity
// makes e_t / sqrt(1-h_tt) the standardized forecast error from rows before t.
fn recursive_errors(x: &[f64], y: &[f64], k: usize) -> Result<Vec<f64>> {
    (k..y.len())
        .map(|t| {
            let fit = LeastSquares::fit(&x[..(t + 1) * (k - 1)], k - 1, &y[..=t], true, None)
                .map_err(|e| map_core_numeric("Recursive stability regression", e))?;
            let left = 1. - fit.leverage()[t];
            if left <= 16. * f64::EPSILON * (t + 1) as f64 {
                return Err(Error::Validation(
                    "Recursive residuals require a full-rank initial block".into(),
                ));
            }
            ensure_finite_computation(
                fit.residuals()[t] / left.sqrt(),
                "Unresolved recursive residual",
            )
        })
        .collect()
}

struct Recursive {
    path: Vec<f64>,
    squared: Vec<f64>,
    cusum: f64,
    cusum_sq: f64,
}

fn recursive_statistics(errors: &[f64]) -> Result<Recursive> {
    let scale = max_abs(errors);
    if scale <= 0. {
        return Err(Error::Validation(
            "Recursive residuals have zero scale".into(),
        ));
    }
    let values: Vec<_> = errors.iter().map(|r| r / scale).collect();
    let sd = std_dev(&values)?.unwrap_or_default();
    if sd <= 32. * f64::EPSILON {
        return Err(Error::Validation(
            "Recursive CUSUM needs varying forecast errors".into(),
        ));
    }
    let total = neumaier_sum(values.iter().map(|e| e * e))?;
    let n = errors.len() as f64;
    let (mut sum, mut sum_sq) = (NeumaierAccumulator::new(), NeumaierAccumulator::new());
    let mut out = Recursive {
        path: Vec::with_capacity(errors.len()),
        squared: Vec::with_capacity(errors.len()),
        cusum: 0.,
        cusum_sq: 0.,
    };
    for (i, e) in values.iter().enumerate() {
        sum.add(*e)?;
        sum_sq.add(e * e)?;
        let position = (i + 1) as f64 / n;
        let path = sum.get_total()? / (n.sqrt() * sd);
        let fraction = sum_sq.get_total()? / total;
        out.path.push(path);
        out.squared.push(fraction);
        out.cusum = out.cusum.max(path.abs() / (1. + 2. * position));
        out.cusum_sq = out.cusum_sq.max((fraction - position).abs());
    }
    Ok(out)
}

struct Scan {
    values: Vec<f64>,
    peak: usize,
    summary: [f64; 3],
}

impl Scan {
    fn new(values: Vec<f64>) -> Result<Self> {
        let peak =
            (1..values.len()).fold(0, |best, i| if values[i] > values[best] { i } else { best });
        let largest = values[peak];
        let avg = mean(&values)?.ok_or_else(|| Error::Validation("No admissible dates".into()))?;
        let exp_avg = largest * 0.5
            + log(
                neumaier_sum(values.iter().map(|&v| exp(0.5 * (v - largest))))?
                    / values.len() as f64,
            );
        Ok(Self {
            values,
            peak,
            summary: [largest, avg, exp_avg],
        })
    }

    fn calibrate(
        self,
        periods: &[i32],
        draws: &[[f64; 11]],
        alpha: f64,
        offset: usize,
    ) -> StabilityScan {
        let test = |i: usize| calibrated(self.summary[i], draws, alpha, offset + i);
        StabilityScan {
            peak_period: periods[self.peak],
            values: self.values,
            supremum: test(0),
            average: test(1),
            exponential: test(2),
        }
    }
}

fn scans(pooled: f64, split: &[f64], n: usize, k: usize) -> Result<[Scan; 3]> {
    let mut f = Vec::with_capacity(split.len());
    let mut score = Vec::with_capacity(split.len());
    let mut lr = Vec::with_capacity(split.len());
    for &rss in split {
        if rss <= 0. || pooled <= 0. {
            return Err(Error::Validation(
                "Stability scans require positive residual variation".into(),
            ));
        }
        let gain = (pooled - rss).max(0.);
        f.push(ensure_finite_computation(
            (gain / k as f64) / (rss / (n - 2 * k) as f64),
            "Unresolved Andrews F",
        )?);
        score.push(n as f64 * (gain / pooled));
        lr.push(n as f64 * (log(pooled) - log(rss)).max(0.));
    }
    Ok([Scan::new(f)?, Scan::new(score)?, Scan::new(lr)?])
}

// Null recursive errors are iid standard normal after the orthonormal
// recursive transform. A fresh normal vector therefore calibrates their
// marginal tests directly. No joint law across tests is asserted.
fn simulate(y: &[f64], pooled: f64, split: &[f64], k: usize) -> Result<[f64; 11]> {
    let [f, score, lr] = scans(pooled, split, y.len(), k)?;
    let recursive = recursive_statistics(&y[k..])?;
    let mut row = [0.; 11];
    row[..3].copy_from_slice(&f.summary);
    row[3..6].copy_from_slice(&score.summary);
    row[6..9].copy_from_slice(&lr.summary);
    row[9] = recursive.cusum;
    row[10] = recursive.cusum_sq;
    Ok(row)
}

fn calibrated(value: f64, draws: &[[f64; 11]], alpha: f64, col: usize) -> StabilityTest {
    let mut sample: Vec<_> = draws.iter().map(|row| row[col]).collect();
    let exceeded = sample.iter().filter(|&&x| x >= value).count();
    let total = (draws.len() + 1) as f64;
    let tail = ((alpha * total).floor() as usize).min(draws.len());
    let critical = if tail == 0 {
        None
    } else {
        Some(
            *sample
                .select_nth_unstable_by(draws.len() - tail, f64::total_cmp)
                .1,
        )
    };
    StabilityTest {
        statistic: value,
        p_value: (exceeded + 1) as f64 / total,
        critical,
    }
}

// Count weak compositions of the spare observations into m + 1 segments.
// A missing count yields a conservative unit upper bound. Work limits keep
// every segment dimension small, but the number of partitions can be huge.
fn partition_count(n: usize, h: usize, m: usize) -> Option<f64> {
    let spare = n - (m + 1) * h;
    let mut count = 1_u64;
    for i in 1..=m {
        count = count.checked_mul((spare + i) as u64)? / i as u64;
        if count > (1_u64 << 53) - 1 {
            return None;
        }
    }
    Some(count as f64)
}

fn search_bound(statistic: f64, n: usize, k: usize, h: usize, m: usize) -> Result<f64> {
    let Some(count) = partition_count(n, h, m) else {
        return Ok(1.);
    };
    Ok((count * f_survival(statistic, m * k, n - (m + 1) * k)?).min(1.))
}

fn partitions(data: &BreaksSpec, analysis: &BreakAnalysis) -> Result<Vec<BreakPartition>> {
    let n = analysis.fit.n_obs;
    let k = data.names.len() + 1;
    let pooled = analysis.cost[0][n];
    analysis
        .path
        .endpoints
        .iter()
        .enumerate()
        .map(|(m, endpoints)| {
            let rss = analysis.path.rss[m][n];
            let f_statistic = if m == 0 {
                None
            } else {
                Some(ensure_finite_computation(
                    ((pooled - rss).max(0.) / (m * k) as f64) / (rss / (n - (m + 1) * k) as f64),
                    "Unresolved multi-break F",
                )?)
            };
            let periods = endpoints[1..endpoints.len() - 1]
                .iter()
                .map(|&i| data.periods[i])
                .collect();
            Ok(BreakPartition {
                periods,
                rss,
                f_statistic,
                p_upper_bound: f_statistic
                    .map(|f| search_bound(f, n, k, data.min_segment, m))
                    .transpose()?,
            })
        })
        .collect()
}

// For a proposed true partition C with m breaks, augment its design with
// each competing m-break model P. This adds at most mk columns, and the
// augmented RSS cannot exceed RSS(P). The worst-rank nested F reference
// and a union bound over P thus dominate the optimized profile gain.
// Project the joint acceptance set by conditioning on each ordered date.
// This avoids enumerating the combinatorial number of partitions.
fn date_sets(
    data: &BreaksSpec,
    analysis: &BreakAnalysis,
    m: usize,
    warnings: &mut Vec<String>,
) -> Result<Vec<BreakDateSet>> {
    if m == 0 {
        return Ok(vec![]);
    }
    let n = analysis.fit.n_obs;
    let h = data.min_segment;
    let k = data.names.len() + 1;
    let reverse = structural_change::segmentation(data, &analysis.cost, true);
    let best = analysis.path.rss[m][n];
    let df1 = m * k;
    let df2 = n.saturating_sub((2 * m + 1) * k);
    let count = partition_count(n, h, m);
    let uninformative = df2 == 0 || count.is_none();
    let choices = count.unwrap_or(1.);
    if uninformative {
        warnings.push(
            "The joint F bound is uninformative at this count. All admissible dates are retained."
                .into(),
        );
    }
    let mut sets = Vec::with_capacity(m);
    for j in 1..=m {
        let mut set = BreakDateSet {
            estimate: data.periods[analysis.path.endpoints[m][j]],
            candidates: Vec::new(),
            profile_rss: Vec::new(),
            periods: Vec::new(),
        };
        for split in j * h..=n - (m + 1 - j) * h {
            let rss = analysis.path.rss[j - 1][split] + reverse.rss[m - j][n - split];
            set.candidates.push(data.periods[split]);
            set.profile_rss.push(ensure_finite_computation(
                rss,
                "Unresolved constrained partition",
            )?);
            let retained = if uninformative || choices <= 1. {
                true
            } else {
                let gain = ((rss - best).max(0.) / df1 as f64) / (best / df2 as f64);
                f_survival(gain, df1, df2)? * (choices - 1.) > data.alpha
            };
            if retained {
                set.periods.push(data.periods[split]);
            }
        }
        sets.push(set);
    }
    Ok(sets)
}

fn factor_design(spec: &StabilitySpec, n: usize) -> Result<Cow<'_, BreaksSpec>> {
    let data = &spec.data;
    let Some(model) = &spec.factors else {
        return Ok(Cow::Borrowed(data));
    };
    if model.cutoff != data.as_of
        || model.first_month != data.periods[0]
        || model.last_month != data.periods[n - 1]
        || data.min_segment
            <= data
                .names
                .len()
                .saturating_add(model.factors)
                .saturating_add(1)
    {
        return Err(Error::Validation("Factor grid, estimation cutoff and segment degrees of freedom must match the visible outcome sample".into()));
    }
    let scores = dynamic_factor(model)?.smoothed;
    let mut names = data.names.clone();
    names.extend((1..=model.factors).map(|i| format!("factor_{i}")));
    let x = data.x[..n]
        .iter()
        .zip(scores)
        .map(|(row, scores)| {
            let mut merged = row.clone();
            merged.extend(scores);
            merged
        })
        .collect();
    Ok(Cow::Owned(BreaksSpec {
        names,
        x,
        y: data.y[..n].to_vec(),
        periods: data.periods[..n].to_vec(),
        available: data.available[..n].to_vec(),
        as_of: data.as_of,
        min_segment: data.min_segment,
        max_breaks: data.max_breaks,
        alpha: data.alpha,
        replications: data.replications,
        seed: data.seed,
    }))
}

/// Test for breaks, including changes in fitted factor sensitivities.
///
/// Split indices always designate the first row in a new regime. Every
/// candidate and every simulated draw is evaluated on the same trimmed
/// sample. Each simulation test is marginal over its own search statistic.
/// Date inference uses a simultaneous F bound over alternative partitions
/// at a fixed count, with separate projections for each ordered break.
///
/// # Arguments
///
/// * `spec` - [`crate::StabilitySpec`] embeds first-release observations and an inclusive
///   publication cutoff in [`crate::BreaksSpec`]. The initial block of as many rows as
///   coefficients must span the fitted design. Supply a known period for a fixed-date Chow
///   test or omit it for the scans alone. A prespecified break count fixes the date-set
///   dimension. Any appended monthly factors must match the visible grid and cutoff.
///
/// # Returns
///
/// Dated scan paths, recursive diagnostics, optimal partitions by count and projected
/// confidence sets conditional on the assumed count. A prespecified date also produces a
/// Chow test. See [`crate::breaks()`] for a workflow comparing historical dating with
/// fixed-date evidence.
///
/// # Errors
///
/// Rejects impossible trimming, missing dates, rank deficiency, unresolved
/// residual scales, mismatched factor vintages and excessive simulation work.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BreaksSpec, StabilitySpec, stability};
///
/// let fit = stability(&StabilitySpec {
///     data: BreaksSpec {
///         names: vec![], x: vec![vec![]; 12],
///         y: vec![2., 3., 1., 2., 5., 4., 6., 7., 5., 8., 6., 9.],
///         periods: (100..112).collect(), available: (200..212).collect(), as_of: 211,
///         min_segment: 4, max_breaks: 1, alpha: 0.05, replications: 99, seed: 8,
///     },
///     known_period: None, confidence_breaks: Some(1), factors: None,
/// })?;
/// assert!(fit.chow.is_none()); // No date was prespecified.
/// assert_eq!(fit.date_sets.len(), 1); // Conditional on one change.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Andrews (1993). [Tests for Parameter Instability and Structural Change With Unknown Change
///   Point](https://doi.org/10.2307/2951764). The unknown-date scans use fixed-design
///   simulation here.
/// * Bai and Perron (2003). [Computation and Analysis of Multiple Structural Change
///   Models](https://doi.org/10.1002/jae.659). Multiple-change partitions are optimized for
///   each allowed count.
pub fn stability(spec: &StabilitySpec) -> Result<StabilityFit> {
    let n = structural_change::validate(&spec.data)?;
    if spec
        .confidence_breaks
        .is_some_and(|m| m == 0 || m > spec.data.max_breaks)
    {
        return Err(Error::Validation(
            "Confidence count must lie in 1..=max_breaks".into(),
        ));
    }
    let data = factor_design(spec, n)?;
    let k = data.names.len() + 1;
    let h = data.min_segment;
    let fixed = spec
        .known_period
        .map(|p| {
            data.periods[..n].binary_search(&p).map_err(|_| {
                Error::Validation("Known break period must be observed by the cutoff".into())
            })
        })
        .transpose()?;
    if fixed.is_some_and(|s| s <= k || n - s <= k) {
        return Err(Error::Validation(
            "Fixed split requires positive residual degrees of freedom on both sides".into(),
        ));
    }
    check_workspace(
        n.saturating_pow(2)
            .saturating_mul(8)
            .saturating_add(data.replications.saturating_mul(13))
            .saturating_add(n.saturating_mul(k).saturating_mul(50)),
    )?;
    check_work(
        n.saturating_mul(data.replications).saturating_mul(24),
        "Stability scans",
    )?;
    let mut draws = Vec::with_capacity(data.replications);
    let analysis =
        structural_change::analyze(&data, spec.factors.is_none(), |y, pooled, split| {
            draws.push(simulate(y, pooled, split, k)?);
            Ok(())
        })?;
    let y = &data.y[..n];
    let chow = fixed
        .map(|s| chow_test(&analysis.x, y, s, &analysis.ols))
        .transpose()?;
    let recursive_residuals = recursive_errors(&analysis.x, y, k)?;
    let recursive = recursive_statistics(&recursive_residuals)?;
    let scan_periods = data.periods[h..=n - h].to_vec();
    let mut warnings = vec![];
    let split: Vec<_> = (h..=n - h)
        .map(|s| analysis.cost[0][s] + analysis.cost[s][n])
        .collect();
    let [f, score, lr] = scans(analysis.cost[0][n], &split, n, k)?;
    let confidence_breaks = spec
        .confidence_breaks
        .unwrap_or(analysis.fit.break_periods.len());
    if spec.confidence_breaks.is_none() && confidence_breaks > 0 {
        warnings.push(
            "Date sets assume the selected count is correct. They do not adjust for BIC selection."
                .into(),
        );
    }
    let partitions = partitions(&data, &analysis)?;
    let date_sets = date_sets(&data, &analysis, confidence_breaks, &mut warnings)?;
    let udmax = partitions
        .iter()
        .filter_map(|p| p.f_statistic)
        .fold(0., f64::max);
    let mut udmax_p_upper_bound = 0.;
    for m in 1..=data.max_breaks {
        udmax_p_upper_bound += search_bound(udmax, n, k, h, m)?;
    }
    let udmax_p_upper_bound = udmax_p_upper_bound.min(1.);
    if partitions
        .iter()
        .enumerate()
        .any(|(m, _)| partition_count(n, h, m).is_none())
    {
        warnings.push("Some partition counts exceed exact integer precision. Their multiple-break upper bounds are set to one.".into());
    }
    let offset = spec.data.names.len();
    let factor_scores = spec
        .factors
        .as_ref()
        .map(|_| data.x.iter().map(|r| r[offset..].to_vec()).collect());
    let factor_loadings = spec.factors.as_ref().map(|_| {
        analysis
            .fit
            .coefficients
            .iter()
            .map(|c| c[offset + 1..].to_vec())
            .collect()
    });
    if spec.factors.is_some() {
        warnings.push("Retrospective factor loadings condition on the smoothed vintage scores and omit first-stage uncertainty. No historical alarm is reported.".into());
    }
    if data.alpha * ((data.replications + 1) as f64) < 1. {
        warnings
            .push("Requested size is below the minimum simulated upper-tail probability.".into());
    }
    let reference = concat!(
        "Fixed-date Chow uses exact F. OLS CUSUM uses a Brownian bridge. ",
        "Single-break scans and recursive tests use seeded Gaussian Monte Carlo. ",
        "Multiple-break tests and date sets use Bonferroni bounds on nested F gains."
    );
    let null = "Stable intercept, slopes and innovation variance under independent Gaussian errors with fixed predictors";
    Ok(StabilityFit {
        null: null.into(),
        tail: "Upper tail after absolute deviations for two-sided cumulative tests".into(),
        reference: reference.into(),
        lag_search: "None. All supplied terms are held fixed.".into(),
        periods: data.periods[..n].to_vec(),
        terms: with_intercept_name(&data.names, true),
        alpha: data.alpha,
        replications: data.replications,
        seed: data.seed,
        fit: analysis.fit,
        chow,
        andrews: f.calibrate(&scan_periods, &draws, data.alpha, 0),
        score: score.calibrate(&scan_periods, &draws, data.alpha, 3),
        likelihood_ratio: lr.calibrate(&scan_periods, &draws, data.alpha, 6),
        scan_periods,
        recursive_periods: data.periods[k..n].to_vec(),
        recursive_residuals,
        cusum_path: recursive.path,
        squared_path: recursive.squared,
        recursive_cusum: calibrated(recursive.cusum, &draws, data.alpha, 9),
        cusum_squared: calibrated(recursive.cusum_sq, &draws, data.alpha, 10),
        partitions,
        udmax,
        udmax_p_upper_bound,
        confidence_breaks,
        date_sets,
        factor_scores,
        factor_loadings,
        warnings,
    })
}
