//! Symmetric whitening and multivariate normality tests.
//!
//! Keep marginal statistics in the input coordinates. Joint calculations
//! require full-rank whitening, so a degenerate column fails the whole
//! request and preserves the specified dimension of the null.

use crate::{check_work, check_workspace, ensure_finite_computation, scale::Standardized};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cbrt, exp, log, log1p, pow, powi},
        linalg::symmetric_eigen,
        special_functions::{chi_squared_survival, norm_cdf},
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Complete, aligned observations for marginal and joint tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalitySpec {
    /// At least eight finite rows, each containing the same ordered variables.
    pub rows: Vec<Vec<f64>>,
}

/// Dimensionless normality statistic with its nominal asymptotic probability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalityTest {
    /// Test statistic on the indicated reference scale.
    pub statistic: f64,
    /// Degrees of freedom for chi-squared tests, absent for other laws.
    pub df: Option<usize>,
    /// Upper-tail probability, two-sided for Mardia kurtosis.
    pub p_value: f64,
}

/// Marginal and joint evidence against the multivariate Gaussian null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalityFit {
    /// Complete observation count shared by every marginal and joint statistic.
    pub n_obs: usize,
    /// Jarque–Bera statistics on the original variables in input column order.
    pub components: Vec<NormalityTest>,
    /// Sum of Jarque–Bera statistics after symmetric correlation whitening.
    pub joint: NormalityTest,
    /// Sum of transformed squared skewness and kurtosis scores after whitening.
    pub doornik_hansen: NormalityTest,
    /// Mardia skewness times N / 6, with chi-squared reference.
    pub mardia_skewness: NormalityTest,
    /// Mardia kurtosis standardized under its asymptotic Gaussian law.
    pub mardia_kurtosis: NormalityTest,
    /// Henze–Zirkler statistic with lognormal approximation.
    pub henze_zirkler: NormalityTest,
}

fn chi(statistic: f64, df: usize) -> Result<NormalityTest> {
    Ok(NormalityTest {
        statistic,
        df: Some(df),
        p_value: chi_squared_survival(statistic, df)?,
    })
}

fn moments(x: &[f64]) -> Result<(f64, f64)> {
    let n = x.len() as f64;
    Ok((
        neumaier_sum(x.iter().map(|v| v * v * v))? / n,
        neumaier_sum(x.iter().map(|v| powi(*v, 4)))? / n,
    ))
}

fn jb(n: f64, s: f64, k: f64) -> f64 {
    n * (s * s + powi(k - 3., 2) / 4.) / 6.
}

// Doornik and Hansen (2008), signed D'Agostino transform and conditional
// Wilson–Hilferty transform. The kurtosis score depends on sample skewness.
fn dh(n: f64, s: f64, k: f64) -> f64 {
    let b = n * n + 27. * n - 70.;
    let beta = 3. * b * (n + 1.) * (n + 3.) / ((n - 2.) * (n + 5.) * (n + 7.) * (n + 9.));
    let w2 = (2. * (beta - 1.)).sqrt() - 1.;
    let y = s * ((w2 - 1.) * (n + 1.) * (n + 3.) / (12. * (n - 2.))).sqrt();
    // Only z1² enters the test. Rationalize sqrt(1 + y²) - 1 near zero.
    let abs_asinh = log1p(y.abs() + y * y / (1. + (1. + y * y).sqrt()));
    let z1 = abs_asinh * (2. / log(w2)).sqrt();
    let factor = (n + 5.) * (n + 7.) / (6. * (n - 3.) * (n + 1.) * (n * n + 15. * n - 4.));
    let alpha = factor * ((n - 2.) * b + (n - 7.) * (n * n + 2. * n - 5.) * s * s);
    let lambda = factor * (n * n * n + 37. * n * n + 11. * n - 313.) / 2.;
    let z2 = (9. * alpha).sqrt()
        * (cbrt(lambda * (k - 1. - s * s).max(0.) / alpha) - 1. + 1. / (9. * alpha));
    z1 * z1 + z2 * z2
}

// V diag(lambda^(-1/2)) V' acts on standardized columns. Retaining the
// second rotation makes the result independent of eigenvector signs and
// arbitrary rotations of repeated eigenvalues.
fn whiten(columns: &[Vec<f64>], n: usize) -> Result<Vec<f64>> {
    let p = columns.len();
    let mut corr = vec![0.; p * p];
    for (i, a) in columns.iter().enumerate() {
        for (j, b) in columns.iter().enumerate() {
            corr[i * p + j] = scaled_dot(a, b)? / n as f64;
        }
    }
    let (values, v) = symmetric_eigen(&corr, p, f64::EPSILON, 1000)
        .map_err(|e| Error::Computation(format!("correlation decomposition failed: {e}")))?;
    let threshold = 64. * p as f64 * f64::EPSILON * crate::max_abs(&values);
    if values.iter().any(|&s| s <= threshold) {
        return Err(Error::Validation(
            "normality requires nonsingular whitening".into(),
        ));
    }
    let mut z = vec![0.; n * p];
    for i in 0..p {
        for (j, column) in columns.iter().enumerate() {
            let weight =
                neumaier_sum((0..p).map(|k| v[i * p + k] * v[j * p + k] / values[k].sqrt()))?;
            for (r, &x) in column.iter().enumerate() {
                z[r * p + i] += weight * x;
            }
        }
    }
    Ok(z)
}

fn hz(statistic: f64, b2: f64, p: f64) -> Result<NormalityTest> {
    let a = 1. + 2. * b2;
    let w = (1. + b2) * (1. + 3. * b2);
    let h = b2 / a;
    let u = b2 * b2 / w;
    let mu = 1. - pow(a, -p / 2.) * (1. + p * h + p * (p + 2.) * h * h / 2.);
    let variance = 2. * pow(1. + 4. * b2, -p / 2.)
        + 2. * pow(a, -p) * (1. + 2. * p * h * h + 0.75 * p * (p + 2.) * powi(h, 4))
        - 4. * pow(w, -p / 2.) * (1. + 1.5 * p * u + 0.5 * p * (p + 2.) * u * u);
    if mu <= 0. || variance <= 0. || statistic <= 0. {
        return Err(Error::Computation(
            "unresolved Henze-Zirkler reference".into(),
        ));
    }
    let log_var = log1p(variance / (mu * mu));
    let z = ensure_finite_computation(
        (log(statistic) - log(mu) + log_var / 2.) / log_var.sqrt(),
        "unresolved Henze-Zirkler score",
    )?;
    Ok(NormalityTest {
        statistic,
        df: None,
        p_value: norm_cdf(-z)?,
    })
}

/// Test marginal and joint normality using population moment divisors.
///
/// Joint moment tests use symmetric inverse-square-root whitening of the
/// correlation matrix. Mardia and Henze–Zirkler use the corresponding
/// Mahalanobis inner products. The reference probabilities are asymptotic.
///
/// # Arguments
///
/// * `spec` - Use [`crate::NormalitySpec`] with one complete finite row per
///   independent observation and the same variable order and units throughout.
///   Include at least eight rows and at least one variable, with fewer variables than
///   rows. Every column needs variation and the correlation matrix must have full
///   rank for joint whitening.
///
/// # Returns
///
/// One marginal Jarque–Bera result per input column and joint tests
/// using the common complete sample. Interpret each probability under
/// its own reference law. Mardia kurtosis uses a two-sided probability.
///
/// # Errors
///
/// Rejects ragged rows, constant or linearly dependent columns, unresolved
/// whitening or reference laws, and excessive pairwise work or workspace.
///
/// # References
///
/// Mardia (1970), [Measures of multivariate skewness and kurtosis with
/// applications](https://doi.org/10.1093/biomet/57.3.519) gives the joint
/// moment measures. The result reports their test-scale transformations.
pub fn normality(spec: &NormalitySpec) -> Result<NormalityFit> {
    let n_obs = spec.rows.len();
    let width = spec.rows.first().map_or(0, Vec::len);
    if n_obs < 8 || width == 0 || width >= n_obs || spec.rows.iter().any(|row| row.len() != width) {
        return Err(Error::Validation(
            "normality requires at least eight complete rows and fewer variables than rows".into(),
        ));
    }
    check_work(
        n_obs.saturating_mul(n_obs).saturating_mul(width),
        "normality",
    )?;
    check_workspace(n_obs.saturating_mul(width).saturating_mul(16))?;
    let n = n_obs as f64;
    let p = width as f64;
    let mut columns = Vec::with_capacity(width);
    let mut components = Vec::with_capacity(width);
    for j in 0..width {
        let raw: Vec<_> = spec.rows.iter().map(|row| row[j]).collect();
        let column = Standardized::new(&raw)?.values;
        let (s, k) = moments(&column)?;
        components.push(chi(jb(n, s, k), 2)?);
        columns.push(column);
    }
    let z = whiten(&columns, n_obs)?;
    let (mut joint, mut doornik) = (0., 0.);
    for j in 0..width {
        let column: Vec<_> = z.chunks_exact(width).map(|row| row[j]).collect();
        let (s, k) = moments(&column)?;
        joint += jb(n, s, k);
        doornik += dh(n, s, k);
    }
    let b2 = 0.5 * pow((2. * p + 1.) * n / 4., 2. / (p + 4.));
    let mut kernel = NeumaierAccumulator::new();
    let mut radial = NeumaierAccumulator::new();
    let mut cubes = NeumaierAccumulator::new();
    let mut fourth = NeumaierAccumulator::new();
    for (i, row) in z.chunks_exact(width).enumerate() {
        let dii = scaled_dot(row, row)?;
        fourth.add(dii * dii)?;
        radial.add(exp(-0.5 * b2 * dii / (1. + b2)))?;
        for (j, other) in z.chunks_exact(width).take(i + 1).enumerate() {
            let weight = if i == j { 1. } else { 2. };
            cubes.add(weight * powi(scaled_dot(row, other)?, 3))?;
            let dist = neumaier_sum(row.iter().zip(other).map(|(a, b)| powi(a - b, 2)))?;
            kernel.add(weight * exp(-0.5 * b2 * dist))?;
        }
    }
    let hz_stat = kernel.get_total()? / n - 2. * pow(1. + b2, -p / 2.) * radial.get_total()?
        + n * pow(1. + 2. * b2, -p / 2.);
    let kurtosis = (fourth.get_total()? / n - p * (p + 2.)) / (8. * p * (p + 2.) / n).sqrt();
    Ok(NormalityFit {
        n_obs,
        components,
        joint: chi(joint, 2 * width)?,
        doornik_hansen: chi(doornik, 2 * width)?,
        mardia_skewness: chi(
            cubes.get_total()?.max(0.) / (6. * n),
            width * (width + 1) * (width + 2) / 6,
        )?,
        mardia_kurtosis: NormalityTest {
            statistic: kurtosis,
            df: None,
            p_value: 2. * norm_cdf(-kurtosis.abs())?,
        },
        henze_zirkler: hz(hz_stat, b2, p)?,
    })
}
