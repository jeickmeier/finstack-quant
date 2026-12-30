//! Test location, dispersion or association for complete samples.
//!
//! The method determines whether columns are independent groups or paired
//! by row. Validation happens before dispatch to prevent ignored nulls,
//! unsupported alternatives and silent truncation. Rank tests share the
//! same result type, including the reference law actually used.

use super::ranks;
use crate::{
    Alternative, check_finite, check_level, check_workspace, ensure_finite_computation,
    map_core_numeric, normal_critical, regression::bootstrap::default_level, scale::origin_span,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log, log1p, powi, tanh},
        special_functions::{
            chi_squared_survival, f_survival_fractional, student_t_cdf, student_t_inv_cdf,
        },
        stats::{CenterScale, RankedOrder, correlation, variance},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null hypothesis, sampling design and test statistic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonMethod {
    /// Test one sample mean against the specified location using estimated variance.
    OneSampleT,
    /// Test the mean of aligned first-minus-second differences against the null.
    PairedT,
    /// Independent mean difference with common variance.
    PooledT,
    /// Independent mean difference with Welch–Satterthwaite degrees of freedom.
    WelchT,
    /// Equal means under a common variance.
    Anova,
    /// Compare independent means with inverse-variance weights and Welch's F correction.
    WelchAnova,
    /// First sample's U from pooled midranks.
    MannWhitney,
    /// Sum of positive signed ranks for one sample or paired differences.
    Wilcoxon,
    /// Equality of distributions via pooled midranks.
    KruskalWallis,
    /// Equality of distributions via inverse normal scores of pooled midranks.
    VanDerWaerden,
    /// Mood's pooled median contingency test without Yates correction.
    Median,
    /// Equality of two variances, first divided by second.
    VarianceRatio,
    /// Bartlett's test of equal normal population variances.
    Bartlett,
    /// Equal dispersion using absolute deviations from group means.
    Levene,
    /// Equal dispersion using absolute deviations from group medians.
    BrownForsythe,
    /// Dispersion test with common location. Smaller ranks indicate greater spread.
    SiegelTukey,
    /// Test zero linear correlation between two aligned series with a t reference.
    Pearson,
    /// Test zero correlation of paired midranks with a t approximation.
    Spearman,
    /// Test zero Kendall tau-b on paired observations, accounting for ties in either margin.
    Kendall,
}

/// Treatment of values equal to the pooled median in Mood's median test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MedianTies {
    /// Count median ties with observations below the median. This is the default.
    #[default]
    Below,
    /// Count median ties with observations above the median.
    Above,
    /// Drop ties from the contingency table and count them in `excluded`.
    Discard,
}

/// Complete observations and conventions for [`crate::compare_groups()`].
///
/// Group order fixes the sign of location contrasts and the numerator
/// of the variance ratio. Keep paired samples in matching observation
/// order even when a method will internally rank the values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComparisonSpec {
    /// Selects the null hypothesis, required number of groups and pairing rules.
    pub method: ComparisonMethod,
    /// One nonempty, finite vector per sample. For paired tests and
    /// correlations supply equal lengths. Independent groups may differ
    /// in length. No missing observations are dropped.
    pub groups: Vec<Vec<f64>>,
    /// Direction for differences, U, signed ranks, ratios or associations.
    /// Defaults to two-sided, required for omnibus tests.
    #[serde(default)]
    pub alternative: Alternative,
    /// Finite hypothesized location in sample units for t and signed-rank
    /// tests. With two samples the direction is first minus second.
    /// Defaults to zero. Leave zero for all other tests.
    #[serde(default)]
    pub null: f64,
    /// Central confidence probability in (0, 1), default 0.95. Validated
    /// for all methods, used for mean and Pearson intervals.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Classification of observations equal to the pooled median. Use
    /// the default `Below` for every method except the median test.
    #[serde(default)]
    pub median_ties: MedianTies,
}

/// Distribution used to evaluate a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonLaw {
    /// Student t, including the correlation transform for Pearson and Spearman.
    StudentT,
    /// Fisher F with separate numerator and denominator degrees of freedom.
    FisherF,
    /// Upper-tail chi-squared probability for a nonnegative omnibus statistic.
    ChiSquared,
    /// Finite permutation or sign distribution with inclusive tails.
    Exact,
    /// Large-sample normal approximation with tie-adjusted variance.
    Normal,
}

/// Test results in input group order. All probabilities are on `[0,1]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComparisonFit {
    /// Method used to compute the observed statistic and select its reference law.
    pub method: ComparisonMethod,
    /// Original sample counts before any zero or median exclusions.
    pub group_sizes: Vec<usize>,
    /// Requested direction. Omnibus tests use the upper tail.
    pub alternative: Alternative,
    /// t, F, chi-square, U, positive rank sum or correlation coefficient.
    pub statistic: f64,
    /// Null probability of an outcome at least as extreme.
    pub p_value: f64,
    /// Reference law used to compute the probability, including exact or approximate rank tails.
    pub law: ComparisonLaw,
    /// Student t, numerator F or chi-square degrees of freedom. Absent
    /// for exact and normal reference laws. Welch t permits fractional values.
    pub df: Option<f64>,
    /// Denominator degrees of freedom for F tests only, possibly fractional.
    pub denominator_df: Option<f64>,
    /// Sample mean or mean difference, variance ratio or correlation, when applicable.
    pub estimate: Option<f64>,
    /// Estimated standard error in sample units, only for a mean or mean difference.
    pub standard_error: Option<f64>,
    /// Central lower and upper bounds for a mean or mean difference,
    /// or back-transformed Fisher z bounds for Pearson with more than
    /// three pairs. Absent otherwise. A one-sided test keeps a central interval.
    pub interval: Option<[f64; 2]>,
    /// Sizes of nonsingleton tie runs in sorted order for pooled or absolute
    /// ranks. For rank correlations, one vector per margin. For Mood, the
    /// count at the median. Empty for methods without tie adjustments.
    pub ties: Vec<Vec<usize>>,
    /// Zero differences removed before ranking, or median observations discarded.
    pub excluded: usize,
    /// Whether the normal approximation uses a half-unit continuity correction.
    pub continuity_correction: bool,
}

pub(super) fn invalid() -> Error {
    Error::Validation("comparison needs sufficient observations and nondegenerate variation".into())
}

pub(super) fn positive(value: f64) -> Result<f64> {
    if value > 0.0 && value.is_finite() {
        Ok(value)
    } else {
        Err(invalid())
    }
}

pub(super) fn tail(alt: Alternative, lower: f64, upper: f64) -> f64 {
    match alt {
        Alternative::Less => lower,
        Alternative::Greater => upper,
        Alternative::TwoSided => (2.0 * lower.min(upper)).min(1.0),
    }
}

impl ComparisonFit {
    fn student(&mut self, statistic: f64, df: f64) -> Result<()> {
        self.law = ComparisonLaw::StudentT;
        self.df = Some(df);
        self.p_value = tail(
            self.alternative,
            student_t_cdf(statistic, df)?,
            student_t_cdf(-statistic, df)?,
        );
        Ok(())
    }

    fn fisher(&mut self, statistic: f64, d1: f64, d2: f64) -> Result<()> {
        self.statistic = statistic;
        self.df = Some(d1);
        self.denominator_df = Some(d2);
        self.law = ComparisonLaw::FisherF;
        self.p_value = f_survival_fractional(statistic, d1, d2)?;
        Ok(())
    }

    pub(super) fn chi(&mut self, statistic: f64, df: usize) -> Result<()> {
        self.statistic = statistic;
        self.df = Some(df as f64);
        self.law = ComparisonLaw::ChiSquared;
        self.p_value = chi_squared_survival(statistic, df)?;
        Ok(())
    }
}

/// Compare sample location, scale or association using complete observations.
///
/// Rank sums and nonzero signed ranks use exact tails through 50 untied
/// observations, Kendall through 30 untied pairs. Other rank-sum and
/// signed-rank tests apply a half-unit normal continuity correction.
///
/// # References
///
/// Welch (1947), [The Generalization of Student's Problem when Several Different Population Variances Are Involved](https://doi.org/10.1093/biomet/34.1-2.28).
/// For the rank conventions see the R documentation on [rank tests](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/wilcox.test.html)
/// and [association tests](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/cor.test.html).
/// The exact-tail cutoffs here are fixed by this API.
///
/// # Arguments
///
/// * `spec` - A [`crate::ComparisonSpec`] with one nonempty finite vector
///   per sample. Choose a [`crate::ComparisonMethod`] suited to the sampling
///   design. Supply one sample for one-sample t, one or two for signed
///   ranks, two for pairwise comparisons and at least two for omnibus tests.
///   Use common units for differences and scale tests. Align paired or
///   associated observations by position with equal lengths. Correlations
///   need at least three pairs. Variance estimates need at least two observations
///   per sample. Set the null location only for mean or signed-rank tests.
///   Omnibus tests require the two-sided setting. Use the default median
///   tie rule except when specifying how Mood's test should treat ties.
///
/// # Returns
///
/// Observed statistic, tail probability and the law used to compute it,
/// plus method-specific estimates, tie counts and exclusions. Input group
/// sizes are retained before exclusions. The sign of a mean difference and
/// the order of a variance ratio both follow the supplied group order.
///
/// # Errors
///
/// Rejects invalid shapes or settings, non-finite values, excessive workspace,
/// undefined test statistics and unresolved numerical results.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     Alternative, ComparisonLaw, ComparisonMethod, ComparisonSpec, MedianTies, compare_groups,
/// };
///
/// let fit = compare_groups(&ComparisonSpec {
///     method: ComparisonMethod::WelchT,
///     groups: vec![vec![1., 3., 2., 5.], vec![2., 4., 9., 6.]],
///     alternative: Alternative::TwoSided, null: 0., level: 0.95,
///     median_ties: MedianTies::Below,
/// })?;
/// assert_eq!(fit.law, ComparisonLaw::StudentT);
/// assert_eq!(fit.group_sizes, [4, 4]);
/// assert!(fit.interval.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn compare_groups(spec: &ComparisonSpec) -> Result<ComparisonFit> {
    use ComparisonMethod::*;
    let groups = &spec.groups;
    let k = groups.len();
    let method = spec.method;
    let omnibus = matches!(
        method,
        Anova
            | WelchAnova
            | KruskalWallis
            | VanDerWaerden
            | Median
            | Bartlett
            | Levene
            | BrownForsythe
    );
    let valid = match method {
        OneSampleT => k == 1,
        Wilcoxon => k == 1 || k == 2,
        _ if omnibus => k >= 2 && spec.alternative == Alternative::TwoSided,
        _ => k == 2,
    };
    if !valid
        || groups.iter().any(Vec::is_empty)
        || (k == 2
            && matches!(method, PairedT | Wilcoxon | Pearson | Spearman | Kendall)
            && groups[0].len() != groups[1].len())
        || (matches!(method, Pearson | Spearman | Kendall) && groups[0].len() < 3)
    {
        return Err(Error::Validation(
            "incompatible sample dimensions or alternative for comparison".into(),
        ));
    }
    if !spec.null.is_finite()
        || (spec.null != 0.0
            && !matches!(method, OneSampleT | PairedT | PooledT | WelchT | Wilcoxon))
        || (spec.median_ties != MedianTies::Below && method != Median)
    {
        return Err(Error::Validation(
            "incompatible null location or median tie setting".into(),
        ));
    }
    check_level(spec.level)?;
    let n = groups.iter().fold(0usize, |a, g| a.saturating_add(g.len()));
    check_workspace(n.saturating_mul(16))?;
    check_finite(groups.iter().flatten())?;
    let mut fit = ComparisonFit {
        method,
        group_sizes: groups.iter().map(Vec::len).collect(),
        alternative: spec.alternative,
        statistic: 0.,
        p_value: 0.,
        law: ComparisonLaw::StudentT,
        df: None,
        denominator_df: None,
        estimate: None,
        standard_error: None,
        interval: None,
        ties: vec![],
        excluded: 0,
        continuity_correction: false,
    };
    match method {
        OneSampleT | PairedT | PooledT | WelchT => means(spec, &mut fit),
        Anova | WelchAnova | VarianceRatio | Bartlett | Levene | BrownForsythe => {
            dispersion(groups, &mut fit)
        }
        Median => mood(spec, &mut fit),
        Pearson => association(&groups[0], &groups[1], spec.level, &mut fit),
        MannWhitney | Wilcoxon | SiegelTukey => ranks::rank_sum(spec, &mut fit),
        KruskalWallis | VanDerWaerden => ranks::omnibus(groups, &mut fit),
        Spearman | Kendall => ranks::association(spec, &mut fit),
    }
    .map_err(|error| map_core_numeric("group comparison", error))?;
    for value in [fit.statistic, fit.p_value]
        .into_iter()
        .chain(fit.estimate)
        .chain(fit.standard_error)
        .chain(fit.interval.into_iter().flatten())
    {
        ensure_finite_computation(value, "nonfinite comparison result")?;
    }
    Ok(fit)
}

pub(super) fn differences(groups: &[Vec<f64>]) -> Vec<f64> {
    groups[0]
        .iter()
        .zip(&groups[1])
        .map(|(x, y)| x - y)
        .collect()
}

struct Sample {
    n: f64,
    avg: f64,
    shifted: f64,
    var: f64,
}

// Compare means relative to a common origin. Rounding two physical means
// before subtraction can lose the entire contrast on high-level series.
fn sample(x: &[f64], origin: f64) -> Result<Sample> {
    let center = CenterScale::fit(x)?;
    Ok(Sample {
        n: x.len() as f64,
        avg: center.mean(),
        shifted: if origin == 0. {
            center.mean()
        } else {
            -center.centered(origin)?
        },
        var: variance(x)?.ok_or_else(invalid)?,
    })
}

fn means(spec: &ComparisonSpec, fit: &mut ComparisonFit) -> Result<()> {
    use ComparisonMethod::*;
    let (effect, contrast, variance, df) = if matches!(spec.method, PooledT | WelchT) {
        let (origin, _) = origin_span(&spec.groups[0])?;
        let x = sample(&spec.groups[0], origin)?;
        let y = sample(&spec.groups[1], origin)?;
        let effect = x.shifted - y.shifted;
        let (v, df) = if spec.method == PooledT {
            let df = x.n + y.n - 2.;
            let pooled = ((x.n - 1.) * x.var + (y.n - 1.) * y.var) / df;
            (pooled * (1. / x.n + 1. / y.n), df)
        } else {
            let (a, b) = (x.var / x.n, y.var / y.n);
            let v = positive(a + b)?;
            let df = (powi(a / v, 2) / (x.n - 1.) + powi(b / v, 2) / (y.n - 1.)).recip();
            (v, df)
        };
        (effect, effect - spec.null, v, df)
    } else {
        let x = if spec.method == PairedT {
            sample(&differences(&spec.groups), spec.null)?
        } else {
            sample(&spec.groups[0], spec.null)?
        };
        (x.avg, x.shifted, x.var / x.n, x.n - 1.)
    };
    let se = positive(variance)?.sqrt();
    let width = -student_t_inv_cdf((1. - spec.level) * 0.5, df)? * se;
    fit.estimate = Some(effect);
    fit.standard_error = Some(se);
    fit.interval = Some([effect - width, effect + width]);
    fit.statistic = contrast / se;
    fit.student(fit.statistic, df)
}

pub(super) fn association(x: &[f64], y: &[f64], level: f64, fit: &mut ComparisonFit) -> Result<()> {
    let r = correlation(x, y)?.ok_or_else(invalid)?;
    let n = x.len() as f64;
    fit.statistic = r;
    fit.estimate = Some(r);
    if fit.method == ComparisonMethod::Pearson && n > 3. {
        let h = normal_critical(level)? / (n - 3.).sqrt();
        let z = 0.5 * (log1p(r) - log1p(-r));
        fit.interval = Some([tanh(z - h), tanh(z + h)]);
    }
    if r.abs() >= 1. {
        fit.df = Some(n - 2.);
        fit.p_value = tail(fit.alternative, f64::from(r > 0.), f64::from(r < 0.));
        return Ok(());
    }
    fit.student(r * ((n - 2.) / ((1. - r) * (1. + r))).sqrt(), n - 2.)
}

// Keep both order statistics. Rounding their midpoint may create a spurious
// median tie or distort an absolute deviation by half a unit in the last place.
fn middle(x: &[f64]) -> Result<(f64, f64)> {
    let order = RankedOrder::new(x)?;
    let sorted = order.entries();
    Ok((sorted[(x.len() - 1) / 2].1, sorted[x.len() / 2].1))
}

fn dispersion(groups: &[Vec<f64>], fit: &mut ComparisonFit) -> Result<()> {
    use ComparisonMethod::*;
    let (origin, _) = origin_span(&groups[0])?;
    let summaries = groups
        .iter()
        .map(|g| match fit.method {
            Levene => {
                let center = CenterScale::fit(g)?;
                let dev = g
                    .iter()
                    .map(|&x| center.centered(x).map(f64::abs))
                    .collect::<Result<Vec<_>>>()?;
                sample(&dev, 0.)
            }
            BrownForsythe => {
                let (lo, hi) = middle(g)?;
                let dev = g
                    .iter()
                    .map(|x| (x - lo).midpoint(x - hi).abs())
                    .collect::<Vec<_>>();
                sample(&dev, 0.)
            }
            Anova | WelchAnova => sample(g, origin),
            _ => sample(g, 0.),
        })
        .collect::<Result<Vec<_>>>()?;
    let k = groups.len();
    let d1 = (k - 1) as f64;
    let d2 = neumaier_sum(summaries.iter().map(|s| s.n - 1.))?;
    if fit.method == VarianceRatio {
        let (x, y) = (&summaries[0], &summaries[1]);
        let f = positive(x.var / positive(y.var)?)?;
        fit.fisher(f, x.n - 1., y.n - 1.)?;
        fit.estimate = Some(f);
        fit.p_value = tail(
            fit.alternative,
            f_survival_fractional(f.recip(), y.n - 1., x.n - 1.)?,
            fit.p_value,
        );
        return Ok(());
    }
    if fit.method == WelchAnova {
        let weights = summaries
            .iter()
            .map(|s| positive(s.n / s.var))
            .collect::<Result<Vec<_>>>()?;
        let total = neumaier_sum(weights.iter().copied())?;
        let center = neumaier_sum(
            summaries
                .iter()
                .zip(&weights)
                .map(|(s, w)| s.shifted * (w / total)),
        )?;
        let between = neumaier_sum(
            summaries
                .iter()
                .zip(&weights)
                .map(|(s, w)| w * powi(s.shifted - center, 2)),
        )?;
        let correction = neumaier_sum(
            summaries
                .iter()
                .zip(&weights)
                .map(|(s, w)| powi(1. - w / total, 2) / (s.n - 1.)),
        )? / (d1 * (d1 + 2.));
        return fit.fisher(
            between / d1 / (1. + 2. * (d1 - 1.) * correction),
            d1,
            (3. * correction).recip(),
        );
    }
    let pooled = positive(neumaier_sum(summaries.iter().map(|s| (s.n - 1.) * s.var))? / d2)?;
    if fit.method == Bartlett {
        if summaries.iter().any(|s| s.var <= 0.) {
            return Err(invalid());
        }
        let numerator = neumaier_sum(
            summaries
                .iter()
                .map(|s| (s.n - 1.) * (log(pooled) - log(s.var))),
        )?;
        let c =
            1. + (neumaier_sum(summaries.iter().map(|s| 1. / (s.n - 1.)))? - 1. / d2) / (3. * d1);
        return fit.chi(numerator.max(0.) / c, k - 1);
    }
    let center = neumaier_sum(
        summaries
            .iter()
            .map(|s| s.shifted * (s.n / (d2 + k as f64))),
    )?;
    let between = neumaier_sum(summaries.iter().map(|s| s.n * powi(s.shifted - center, 2)))?;
    fit.fisher(between / d1 / pooled, d1, d2)
}

fn mood(spec: &ComparisonSpec, fit: &mut ComparisonFit) -> Result<()> {
    let pooled: Vec<_> = spec.groups.iter().flatten().copied().collect();
    let (lower, upper) = middle(&pooled)?;
    let mut at_median = 0;
    let mut counts = Vec::new();
    let mut total = 0.;
    let mut below = 0.;
    for group in &spec.groups {
        let mut low = 0.;
        let mut high = 0.;
        for &x in group {
            if x < upper {
                low += 1.;
            } else if x > lower {
                high += 1.;
            } else {
                at_median += 1;
                match spec.median_ties {
                    MedianTies::Below => low += 1.,
                    MedianTies::Above => high += 1.,
                    MedianTies::Discard => fit.excluded += 1,
                }
            }
        }
        counts.push((low, positive(low + high)?));
        total += low + high;
        below += low;
    }
    fit.ties.push(vec![at_median]);
    let p = below / total;
    let v = positive(p * (1. - p))?;
    fit.chi(
        neumaier_sum(
            counts
                .iter()
                .map(|&(low, n)| powi(low - n * p, 2) / (n * v)),
        )?,
        counts.len() - 1,
    )
}
