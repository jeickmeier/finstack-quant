//! Lo–MacKinlay (1988), Chow–Denning (1993), Wright (2000) and Kim (2006).
//!
//! The individual and maximum tests share each set of fixed horizons. Wright tests replace
//! increments with ranks or signs, while the optional Kim bootstrap reweights centered
//! increments and recomputes all horizons on each path.

use super::simulation::{SimulatedTail, sign, simulated_tail, validate};
use crate::{
    check_work, check_workspace, normal_critical, regression::bootstrap::default_level,
    scale::scaled_levels, variance_ratio,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{expm1, log, log1p},
        random::Pcg64Rng,
        special_functions::{norm_cdf, standard_normal_inv_cdf},
        stats::{RankedOrder, mean, midrank, open_percentile},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Independent Kim wild-bootstrap multiplier for each demeaned increment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VarianceWild {
    /// Multiply each centered increment by a fresh standard Gaussian draw.
    Normal,
    /// Preserve each centered increment’s magnitude and randomize its sign with equal
    /// probability.
    Rademacher,
}

/// Settings for overlapping variance-ratio tests at several fixed horizons.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceTestsSpec {
    /// At least four finite, consecutive, equally spaced levels, oldest first. Use log prices
    /// to analyze log returns.
    pub y: Vec<f64>,
    /// Signed date of the first level, increasing one unit per observation. Defaults to zero.
    #[serde(default)]
    pub first: i32,
    /// Nonempty list of distinct overlapping holding periods from two through `y.len() - 2`.
    /// The joint test spans all supplied horizons.
    pub horizons: Vec<usize>,
    /// Upper critical probability in (0, B / (B+1)], default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Optional multiplier distribution for the Kim bootstrap. Omit to skip the individual and
    /// joint wild tests while retaining rank and sign tests.
    #[serde(default)]
    pub wild: Option<VarianceWild>,
    /// Number B of simulated paths for each simulated law, at least two.
    pub replications: usize,
    /// PCG64 seed from zero through 2^53 − 1.
    pub seed: u64,
}

/// Wright score transformation and its null randomization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WrightScore {
    /// Centered pooled midranks, permuted under exchangeability.
    R1,
    /// Centered inverse normal scores at midrank / (n+1), permuted under exchangeability.
    R2,
    /// Positive versus nonpositive increments, simulated under independent fair signs.
    S1,
    /// Above versus at or below the sample mean, permuted under exchangeability.
    S2,
}

/// One of the four rank or sign tests at a specified horizon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WrightRatio {
    /// Rank or sign transformation and the null randomization used for its simulated tail.
    pub score: WrightScore,
    /// Sum of squared overlapping score sums divided by q times the score sum of squares.
    pub ratio: f64,
    /// Signed standardized departure of the score ratio from one.
    pub statistic: f64,
    /// Conditional permutation or random-sign inference on the absolute statistic.
    pub test: SimulatedTail,
}

/// Variance ratios and rank and sign tests at one overlapping holding horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceHorizon {
    /// Number of one-step increments in each overlapping change at this horizon.
    pub horizon: usize,
    /// Date of the first usable difference at this horizon.
    pub first_response: i32,
    /// Debiased sample variance ratio of q-period to one-period changes.
    pub ratio: f64,
    /// Signed deviation from a ratio of one, standardized under constant increment variance.
    pub statistic: f64,
    /// Two-sided normal probability for the homoskedastic statistic.
    pub p_value: f64,
    /// Signed deviation from a ratio of one, standardized allowing time-varying increment
    /// variance.
    pub robust_statistic: f64,
    /// Unadjusted two-sided normal probability for the robust statistic.
    pub robust_p_value: f64,
    /// Optional simulated absolute robust statistic test with drift refitted in each draw.
    pub wild_test: Option<SimulatedTail>,
    /// Wright tests in R1, R2, S1, S2 order.
    pub wright: Vec<WrightRatio>,
}

/// Individual and family-level evidence against random-walk variance scaling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceTestsFit {
    /// Original level count, one greater than the number of increments.
    pub n_obs: usize,
    /// Integer period of the initial level, before the first usable difference at any horizon.
    pub first: i32,
    /// Last level and common final response date.
    pub last: i32,
    /// Variance-scaling null. Wright tests make additional exchangeability or sign assumptions.
    pub null: String,
    /// Two-sided tests at each horizon, maximum absolute statistics for joint tests.
    pub tail: String,
    /// Constant drift estimated from the one-period increments for the variance ratios.
    pub deterministic: String,
    /// Fixed caller-specified horizons, shared across null draws and the observed sample.
    pub lag_selection: String,
    /// Asymptotic reference distributions for individual and joint tests.
    pub critical_source: String,
    /// Critical probability for individual and joint thresholds.
    pub level: f64,
    /// Number of replications per simulated null.
    pub replications: usize,
    /// Seed for rank permutations, signs and wild multipliers on independent PCG64 streams.
    pub seed: u64,
    /// Kim multiplier law, absent when no wild tests were requested. Wright tests still use
    /// simulation.
    pub wild: Option<VarianceWild>,
    /// Critical absolute statistic for each individual Lo–MacKinlay test.
    pub normal_critical: f64,
    /// Maximum absolute homoskedastic test across supplied horizons.
    pub chow_denning: f64,
    /// Asymptotic joint probability from the studentized maximum modulus bound.
    pub chow_denning_p_value: f64,
    /// Maximum absolute robust test across supplied horizons.
    pub robust_chow_denning: f64,
    /// Corresponding asymptotic joint probability for the robust statistic.
    pub robust_chow_denning_p_value: f64,
    /// Shared Šidák critical value for both maximum tests.
    pub joint_critical: f64,
    /// Optional wild calibration of the maximum absolute robust statistic.
    pub joint_wild_test: Option<SimulatedTail>,
    /// One set of ratio, rank and sign tests per supplied horizon, in input order.
    pub tests: Vec<VarianceHorizon>,
}

fn standard_error(q: usize, n: usize) -> f64 {
    let q = q as f64;
    (2. * (2. * q - 1.) * (q - 1.) / (3. * q * n as f64)).sqrt()
}

fn joint_probability(maximum: f64, m: usize) -> Result<f64> {
    let p = 2. * norm_cdf(-maximum)?;
    Ok(-expm1(m as f64 * log1p(-p)))
}

fn scores(changes: &[f64], drift: f64) -> Result<[Vec<f64>; 4]> {
    let n = changes.len();
    let mut rank = vec![0.; n];
    let mut normal = vec![0.; n];
    let order = RankedOrder::new(changes)?;
    for block in order.tie_groups() {
        let r = midrank(block.start, block.end) - (n - 1) as f64 * 0.5;
        let z = standard_normal_inv_cdf(open_percentile(block.start, block.end, n))?;
        for &(i, _) in &order.entries()[block.start..block.end] {
            rank[i] = r;
            normal[i] = z;
        }
    }
    // With asymmetric ties, inverse normal scores need explicit centering.
    let center = mean(&normal)?.ok_or_else(|| Error::Validation("empty score sample".into()))?;
    for x in &mut normal {
        *x -= center;
    }
    let signs = |threshold| {
        changes
            .iter()
            .map(|&v| if v > threshold { 1. } else { -1. })
            .collect()
    };
    Ok([rank, normal, signs(0.), signs(drift)])
}

fn score_ratios(scores: &[f64], horizons: &[usize]) -> Result<Vec<(f64, f64)>> {
    let total = neumaier_sum(scores.iter().map(|x| x * x))?;
    if total <= 0. {
        return Err(Error::Validation(
            "Wright score variation is unresolved".into(),
        ));
    }
    horizons
        .iter()
        .map(|&q| {
            let mut rolling = NeumaierAccumulator::new();
            let mut sum = NeumaierAccumulator::new();
            for (i, &v) in scores.iter().enumerate() {
                if i >= q {
                    rolling.add(-scores[i - q])?;
                }
                rolling.add(v)?;
                if i + 1 >= q {
                    let x = rolling.get_total()?;
                    sum.add(x * x)?;
                }
            }
            let ratio = sum.get_total()? / (q as f64 * total);
            Ok((ratio, (ratio - 1.) / standard_error(q, scores.len())))
        })
        .collect()
}

fn simulation_storage(spec: &VarianceTestsSpec) -> Vec<Vec<f64>> {
    spec.horizons
        .iter()
        .map(|_| Vec::with_capacity(spec.replications))
        .collect()
}

fn wright(
    spec: &VarianceTestsSpec,
    changes: &[f64],
    drift: f64,
    tests: &mut [VarianceHorizon],
) -> Result<()> {
    let series = scores(changes, drift)?;
    let types = [
        WrightScore::R1,
        WrightScore::R2,
        WrightScore::S1,
        WrightScore::S2,
    ];
    for (score, values) in types.into_iter().zip(series) {
        let actual = score_ratios(&values, &spec.horizons)?;
        let mut samples = simulation_storage(spec);
        // Rewind the permutation stream for each score to preserve the
        // matching of all exchangeable score vectors within each draw.
        let mut rng = Pcg64Rng::new(spec.seed, if score == WrightScore::S1 { 2 } else { 1 });
        let mut draw = vec![0.; values.len()];
        for _ in 0..spec.replications {
            if score == WrightScore::S1 {
                for x in &mut draw {
                    *x = sign(&mut rng);
                }
            } else {
                draw.copy_from_slice(&values);
                for i in (1..draw.len()).rev() {
                    draw.swap(i, rng.index(i + 1));
                }
            }
            for (sample, (_, z)) in samples.iter_mut().zip(score_ratios(&draw, &spec.horizons)?) {
                sample.push(z.abs());
            }
        }
        for ((row, (ratio, statistic)), sample) in tests.iter_mut().zip(actual).zip(&mut samples) {
            row.wright.push(WrightRatio {
                score,
                ratio,
                statistic,
                test: simulated_tail(statistic.abs(), sample, spec.level),
            });
        }
    }
    Ok(())
}

fn kim(
    spec: &VarianceTestsSpec,
    changes: &[f64],
    drift: f64,
    wild: VarianceWild,
    maximum: f64,
    tests: &mut [VarianceHorizon],
) -> Result<SimulatedTail> {
    let mut rng = Pcg64Rng::new(spec.seed, 3);
    let mut samples = simulation_storage(spec);
    let mut maxima = Vec::with_capacity(spec.replications);
    let mut levels = vec![0.; changes.len() + 1];
    for draw in 0..spec.replications {
        for (i, &r) in changes.iter().enumerate() {
            let weight = match wild {
                VarianceWild::Normal => rng.normal(0., 1.)?,
                VarianceWild::Rademacher => sign(&mut rng),
            };
            levels[i + 1] = levels[i] + (r - drift) * weight;
        }
        let fit = variance_ratio(&levels, &spec.horizons)
            .map_err(|e| Error::Computation(format!("Kim wild path {draw} failed: {e}")))?;
        let mut max = 0.0_f64;
        for (row, sample) in fit.tests.iter().zip(&mut samples) {
            let statistic = row.statistic.abs();
            sample.push(statistic);
            max = max.max(statistic);
        }
        maxima.push(max);
    }
    for (row, sample) in tests.iter_mut().zip(&mut samples) {
        row.wild_test = Some(simulated_tail(
            row.robust_statistic.abs(),
            sample,
            spec.level,
        ));
    }
    Ok(simulated_tail(maximum, &mut maxima, spec.level))
}

/// Test random-walk variance scaling at fixed horizons and jointly.
///
/// # Arguments
///
/// * `spec` - [`crate::VarianceTestsSpec`] defines a finite series of consecutive levels and
///   fixed overlapping horizons, measured in increments. Use log prices for additive log
///   changes. Choose a critical probability and enough seeded draws to attain it. The
///   optional Kim bootstrap reweights centered increments jointly across horizons.
///   Lo–MacKinlay ratios estimate constant drift with a finite-sample divisor correction.
///   Chow–Denning uses the infinite-df studentized maximum modulus bound. Wright R1, R2 and
///   S2 assume exchangeability of scores, while S1 assumes independent fair signs around a
///   known zero median.
///
/// # Returns
///
/// Individual horizon results, two Chow–Denning maximum tests and their shared critical
/// value. Selecting `wild` also supplies a simulated robust test at every horizon and for
/// their joint maximum.
///
/// # Errors
///
/// Rejects inadequate samples, non-finite values, unsafe periods or seeds,
/// invalid horizons, unresolved variances or excessive work or workspace.
/// A degenerate bootstrap draw fails the request.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{VarianceTestsSpec, VarianceWild, variance_tests};
///
/// let fit = variance_tests(&VarianceTestsSpec {
///     y: vec![8., 8.5, 8.1, 8.4, 7.6, 8.2, 8.3, 8.9, 8.7, 9., 8.6, 8.1],
///     first: 0, horizons: vec![2, 4], level: 0.95,
///     wild: Some(VarianceWild::Normal), replications: 99, seed: 6,
/// })?;
/// assert_eq!(fit.tests[1].wright.len(), 4);
/// assert!(fit.joint_wild_test.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Lo and MacKinlay (1987). [Stock Market Prices Do Not Follow Random Walks: Evidence From a
///   Simple Specification Test](https://www.nber.org/papers/w2168). Overlapping variance
///   ratios.
/// * Chow and Denning (1993). [A Simple Multiple Variance Ratio
///   Test](https://doi.org/10.1016/0304-4076(93)90051-6). Maximum across horizons.
/// * Wright (2000). [Alternative Variance-Ratio Tests Using Ranks and
///   Signs](https://doi.org/10.1080/07350015.2000.10524842). Rank and sign transformations.
/// * Kim (2006). [Wild Bootstrapping Variance Ratio
///   Tests](https://doi.org/10.1016/j.econlet.2006.01.007). Optional wild resampling.
pub fn variance_tests(spec: &VarianceTestsSpec) -> Result<VarianceTestsFit> {
    let b = spec.replications;
    let last = validate(&spec.y, spec.first, spec.seed, b, spec.level)?;
    let n = spec.y.len() - 1;
    let m = spec.horizons.len();
    let max = spec.horizons.iter().copied().max().unwrap_or_default();
    if m == 0 || m >= n || max >= n {
        return Err(Error::Validation(
            "variance tests require horizons between two and the increment count minus one".into(),
        ));
    }
    let per_draw = if spec.wild.is_some() {
        max.saturating_add(m)
    } else {
        0
    };
    let work = n
        .saturating_mul(
            4usize
                .saturating_mul(m.saturating_add(2))
                .saturating_add(per_draw),
        )
        .saturating_mul(b.saturating_add(1));
    check_work(work, "variance ratio simulations")?;
    check_workspace(
        n.saturating_mul(144)
            .saturating_add(b.saturating_mul(m + 1)),
    )?;
    let fit = variance_ratio(&spec.y, &spec.horizons)?;
    let mut tests = Vec::with_capacity(m);
    let mut maximum = 0.0_f64;
    let mut robust = 0.0_f64;
    for row in fit.tests {
        let statistic = (row.ratio - 1.) / standard_error(row.horizon, n);
        maximum = maximum.max(statistic.abs());
        robust = robust.max(row.statistic.abs());
        tests.push(VarianceHorizon {
            horizon: row.horizon,
            first_response: spec.first + row.horizon as i32,
            ratio: row.ratio,
            statistic,
            p_value: 2. * norm_cdf(-statistic.abs())?,
            robust_statistic: row.statistic,
            robust_p_value: row.p_value,
            wild_test: None,
            wright: Vec::with_capacity(4),
        });
    }
    let (levels, _) = scaled_levels(&spec.y)?;
    let changes: Vec<_> = levels.windows(2).map(|w| w[1] - w[0]).collect();
    let drift = (levels[n] - levels[0]) / n as f64;
    wright(spec, &changes, drift, &mut tests)?;
    let joint_wild_test = spec
        .wild
        .map(|method| kim(spec, &changes, drift, method, robust, &mut tests))
        .transpose()?;
    Ok(VarianceTestsFit {
        n_obs: n + 1,
        first: spec.first,
        last,
        null: "random_walk_variance_scaling".into(),
        tail: "two_sided".into(),
        deterministic: "estimated_constant_drift".into(),
        lag_selection: "fixed_horizons".into(),
        critical_source: "normal_and_infinite_df_studentized_maximum_modulus".into(),
        level: spec.level,
        replications: b,
        seed: spec.seed,
        wild: spec.wild,
        normal_critical: normal_critical(spec.level)?,
        chow_denning: maximum,
        chow_denning_p_value: joint_probability(maximum, m)?,
        robust_chow_denning: robust,
        robust_chow_denning_p_value: joint_probability(robust, m)?,
        joint_critical: -standard_normal_inv_cdf(-0.5 * expm1(log(spec.level) / m as f64))?,
        joint_wild_test,
        tests,
    })
}
