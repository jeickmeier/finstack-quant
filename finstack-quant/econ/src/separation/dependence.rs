//! Dependence objectives and exchangeability-based permutation diagnostics.
//!
//! The permutation reference breaks contemporaneous alignment between
//! columns. It requires exchangeable dates and leaves fitted directions
//! unchanged. Normality screening uses a separate asymptotic reference.
use super::{
    common::{Matrix, failure, invalid, rotate, standardized, validate},
    diagonal::Rotation,
};
use crate::{NormalitySpec, NormalityTest, check_level, check_work, normality};
use finstack_quant_core::{
    Result,
    math::{elementary::exp, random::Pcg64Rng},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Structural innovations for independent-component diagnostics.
///
/// Use aligned shock realizations after identification. Serially dependent
/// dates may violate the permutation assumption. The size controls only
/// the Holm screen for marginal normality.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockTestsSpec {
    /// Unique shock labels in column order.
    pub names: Vec<String>,
    /// Flat date-major shock matrix with at least eight rows and two to five columns.
    pub shocks: Vec<f64>,
    /// Number of independent column permutations from 1 to 10000.
    pub permutations: usize,
    /// PCG64 stream-zero seed for replicating the column permutations.
    pub seed: u32,
    /// Familywise marginal normality test size strictly between zero and one.
    pub level: f64,
}

/// Permutation reference conditional on the supplied component observations.
///
/// Ties count toward the upper tail. The observed assignment is included
/// once in the probability calculation, so a finite permutation run cannot
/// report a zero probability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockStatistic {
    /// Sample dependence measure, zero under exact empirical independence.
    pub statistic: f64,
    /// Permuted draws at least as extreme as the observed statistic.
    pub exceedances: usize,
    /// Upper-tail probability counting ties and the observed assignment once.
    pub p_value: f64,
}

/// Pairwise dependence diagnostics on marginally standardized shocks.
///
/// The three measures describe one pair without separate permutation
/// probabilities. Inspect them alongside the joint tests because dependence
/// can involve three or more components.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockPair {
    /// Lower zero-based component index in the supplied shock order.
    pub first: usize,
    /// Higher zero-based component index in the supplied shock order.
    pub second: usize,
    /// Biased squared distance covariance between the two standardized shocks.
    pub distance_covariance: f64,
    /// Biased Gaussian-kernel Hilbert–Schmidt independence criterion.
    pub hsic: f64,
    /// Mean squared joint versus product empirical CDF discrepancy.
    pub cramer_von_mises: f64,
}

/// Marginal Gaussianity and joint independence evidence for supplied shocks.
///
/// Use `retained` to locate marginal nonrejections. A large joint
/// dependence p-value alone does not establish the structural assumptions
/// used to estimate the shocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockTestsFit {
    /// Number of complete shock rows used in every test.
    pub n_obs: usize,
    /// Component order used throughout the diagnostics.
    pub names: Vec<String>,
    /// Simulated reference sample size per test.
    pub permutations: usize,
    /// Sum of squared distance covariances against all later columns as a block.
    pub distance_covariance: ShockStatistic,
    /// Joint dHSIC using a unit-bandwidth Gaussian kernel on each standardized component.
    pub hsic: ShockStatistic,
    /// Empirical CDF discrepancy integrated over the joint empirical measure.
    pub cramer_von_mises: ShockStatistic,
    /// One descriptive row per unordered pair in lexicographic column order.
    pub pairs: Vec<ShockPair>,
    /// Asymptotic Jarque–Bera tests in shock order.
    pub normality: Vec<NormalityTest>,
    /// Zero-based component indices whose marginal Gaussian null survives Holm correction.
    pub retained: Vec<usize>,
    /// Number of nonrejections, a screening diagnostic rather than a structural rank estimate.
    pub gaussian_count: usize,
}

#[derive(Clone, Copy)]
pub(super) enum Measure {
    Distance,
    Hsic,
    Cvm,
}

// V-statistic expansions avoid n-by-n allocation. For distance covariance
// use the partition (column j, all later columns) for every j.
fn distance(x: &Matrix) -> f64 {
    let n = x.nrows() as f64;
    let mut sum = 0.;
    for split in 0..x.ncols() - 1 {
        let (mut ab, mut a, mut b, mut cross) = (0., 0., 0., 0.);
        for i in 0..x.nrows() {
            let (mut sa, mut sb) = (0., 0.);
            for j in 0..x.nrows() {
                let u = (x[(i, split)] - x[(j, split)]).abs();
                let v = (split + 1..x.ncols())
                    .map(|q| {
                        let d = x[(i, q)] - x[(j, q)];
                        d * d
                    })
                    .sum::<f64>()
                    .sqrt();
                ab += u * v;
                sa += u;
                sb += v;
            }
            a += sa;
            b += sb;
            cross += sa * sb;
        }
        sum += ((ab - 2. * cross / n + a * b / (n * n)) / (n * n)).max(0.);
    }
    sum
}

fn hsic(x: &Matrix) -> f64 {
    let (n, k) = x.shape();
    let mut average = vec![0.; k];
    let mut joint = 0.;
    let mut cross = 0.;
    for i in 0..n {
        let mut means = vec![0.; k];
        for j in 0..n {
            let mut product = 1.;
            for (q, mean) in means.iter_mut().enumerate() {
                let d = x[(i, q)] - x[(j, q)];
                let value = exp(-0.5 * d * d);
                product *= value;
                *mean += value / n as f64;
            }
            joint += product;
        }
        cross += means.iter().product::<f64>();
        for (avg, m) in average.iter_mut().zip(means) {
            *avg += m / n as f64;
        }
    }
    (joint / (n as f64 * n as f64) - 2. * cross / n as f64 + average.iter().product::<f64>())
        .max(0.)
}

fn cvm(x: &Matrix) -> f64 {
    let (n, k) = x.shape();
    let mut sum = 0.;
    for i in 0..n {
        let mut counts = vec![0.; k];
        let mut joint = 0.;
        for j in 0..n {
            let mut all = true;
            for (q, count) in counts.iter_mut().enumerate() {
                if x[(j, q)] <= x[(i, q)] {
                    *count += 1.;
                } else {
                    all = false;
                }
            }
            if all {
                joint += 1.;
            }
        }
        let d = joint / n as f64 - counts.iter().map(|c| c / n as f64).product::<f64>();
        sum += d * d;
    }
    sum / n as f64
}

fn measures(x: &Matrix) -> [f64; 3] {
    [distance(x), hsic(x), cvm(x)]
}

pub(super) fn minimize(
    x: &Matrix,
    start: &Matrix,
    measure: Measure,
    starts: usize,
) -> Result<Rotation> {
    let (n, k) = x.shape();
    let criterion = match measure {
        Measure::Distance => distance,
        Measure::Hsic => hsic,
        Measure::Cvm => cvm,
    };
    let work = n.saturating_mul(n).saturating_mul(k * k * starts);
    check_work(work, "initial independence criterion")?;
    let mut calls = 1usize;
    let mut c = start.clone();
    let mut objective = criterion(&(x * &c));
    let mut step = std::f64::consts::FRAC_PI_4;
    for iterations in 1..=120 {
        let before = objective;
        for i in 0..k {
            for j in i + 1..k {
                let base = c.clone();
                for angle in [-step, step] {
                    let mut trial = base.clone();
                    rotate(&mut trial, i, j, angle);
                    calls += 1;
                    check_work(work.saturating_mul(calls), "rotational independence search")?;
                    let loss = criterion(&(x * &trial));
                    if loss + 64. * f64::EPSILON < objective {
                        c = trial;
                        objective = loss;
                    }
                }
            }
        }
        if before - objective <= 64. * f64::EPSILON {
            step *= 0.5;
        }
        if step < 1e-7 || objective < 64. * f64::EPSILON {
            return Ok(Rotation {
                c,
                objective,
                iterations,
            });
        }
    }
    Err(failure("independence rotation did not converge"))
}

/// Test joint independence and count marginal Gaussian nonrejections.
///
/// # Arguments
///
/// * `spec` - [`crate::ShockTestsSpec`] supplies at least eight exchangeable
///   dates of structural shocks for two to five nonconstant components.
///   Flatten by date in `names` order. Margins are standardized internally.
///   Choose 1 to 10,000 permutations and a reproducible seed. Components
///   are permuted separately with identification held fixed. Set `level`
///   strictly between zero and one for the Holm familywise normality screen.
///   It does not set a rejection rule for the joint dependence tests.
///
/// # Returns
///
/// [`crate::ShockTestsFit`] contains three joint permutation tests,
/// one row of descriptive measures per unordered pair and one normality
/// test per component. The retained indices refer to the input columns.
///
/// # References
///
/// Pfister, Bühlmann, Schölkopf and Peters (2018), [Kernel-based tests for joint independence](https://doi.org/10.1111/rssb.12235).
/// The joint dHSIC test uses Gaussian kernels on standardized shocks
/// and an independently permuted reference distribution.
///
/// # Examples
///
/// Screen two already identified shock histories.
///
/// ```
/// use finstack_quant_econ::{ShockTestsSpec, shock_tests};
///
/// let tests = shock_tests(&ShockTestsSpec {
///     names: vec!["a".into(), "b".into()],
///     shocks: vec![-1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.],
///     permutations: 31, seed: 97, level: 0.05,
/// })?;
/// assert_eq!(tests.normality.len(), 2);
/// assert_eq!(tests.permutations, 31);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dimensions, constant components, nonfinite observations,
/// invalid probabilities, permutation counts and excessive pairwise work.
pub fn shock_tests(spec: &ShockTestsSpec) -> Result<ShockTestsFit> {
    let (n, k) = validate(&spec.names, &spec.shocks)?;
    if !(1..=10000).contains(&spec.permutations) {
        return Err(invalid("use 1 to 10000 shock permutations"));
    }
    check_level(spec.level)?;
    check_work(
        n.saturating_mul(n)
            .saturating_mul(k * k)
            .saturating_mul(spec.permutations + 4),
        "shock permutations",
    )?;
    let (x, _, _) = standardized(&spec.shocks, k)?;
    let observed = measures(&x);
    let mut counts = [0usize; 3];
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    for _ in 0..spec.permutations {
        let mut draw = x.clone();
        for mut column in draw.column_iter_mut().skip(1) {
            for i in (1..n).rev() {
                let j = (rng.uniform() * (i + 1) as f64) as usize;
                column.swap_rows(i, j);
            }
        }
        for ((v, ref_value), count) in measures(&draw).into_iter().zip(observed).zip(&mut counts) {
            if v + 128. * f64::EPSILON >= ref_value {
                *count += 1;
            }
        }
    }
    let test = |i: usize| ShockStatistic {
        statistic: observed[i],
        exceedances: counts[i],
        p_value: (counts[i] + 1) as f64 / (spec.permutations + 1) as f64,
    };
    let mut pairs = Vec::new();
    let mut normals = Vec::new();
    for i in 0..k {
        let rows = x.column(i).iter().map(|v| vec![*v]).collect();
        normals.push(normality(&NormalitySpec { rows })?.components[0].clone());
        for j in i + 1..k {
            let y = Matrix::from_columns(&[x.column(i).into_owned(), x.column(j).into_owned()]);
            pairs.push(ShockPair {
                first: i,
                second: j,
                distance_covariance: distance(&y),
                hsic: hsic(&y),
                cramer_von_mises: cvm(&y),
            });
        }
    }
    let mut retained: Vec<_> = (0..k).collect();
    retained.sort_by(|&a, &b| normals[a].p_value.total_cmp(&normals[b].p_value));
    let reject = retained
        .iter()
        .enumerate()
        .take_while(|&(i, &j)| normals[j].p_value <= spec.level / (k - i) as f64)
        .count();
    retained.drain(..reject);
    retained.sort_unstable();
    Ok(ShockTestsFit {
        n_obs: n,
        names: spec.names.clone(),
        permutations: spec.permutations,
        distance_covariance: test(0),
        hsic: test(1),
        cramer_von_mises: test(2),
        pairs,
        normality: normals,
        gaussian_count: retained.len(),
        retained,
    })
}
