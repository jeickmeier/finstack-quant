//! Generalized spectral and external-information diagnostics.
//!
//! The spectrum uses the full input history. Auxiliary regressions drop
//! initial rows to form the factor lags and use the same remaining rows
//! in their restricted and unrestricted fits.
use crate::{check_finite, check_work, check_workspace, ensure_finite_computation};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::exp,
        special_functions::{f_survival, norm_cdf},
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Spectral and lagged-information checks on supplied Wold innovations.
///
/// Use prewhitened innovations, preserving their scale for the kernel.
/// To test additional information, supply factors aligned by date without
/// lagging them first. Omit factors and set lags to zero for the spectrum alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundamentalnessSpec {
    /// Centered innovations, chronological rows by shock, in the units used by the Gaussian kernel.
    pub innovations: Vec<Vec<f64>>,
    /// Integer Bartlett bandwidth in (1, T). The largest positive weight is at lag one.
    pub bandwidth: usize,
    /// Optional external information factors, one row per innovation, factors in columns.
    pub factors: Option<Vec<Vec<f64>>>,
    /// Number L of consecutive factor lags starting at one. With m factors,
    /// T − L must exceed m × L + 1. Use zero only when factors are absent.
    pub lags: usize,
}

/// Joint lagged-factor test for a single shock.
///
/// The joint null sets all external factor lag coefficients to zero.
/// The unrestricted regression includes a constant and uses only dates
/// with a complete factor lag history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationTest {
    /// F statistic against the intercept-only regression.
    pub statistic: f64,
    /// Joint restrictions, the number of factors times the lag count.
    pub numerator_df: usize,
    /// Residual degrees of freedom of the unrestricted fit.
    pub denominator_df: usize,
    /// Classical upper-tail F probability, without multiplicity correction.
    pub p_value: f64,
}

/// Chen–Choi–Escanciano generalized spectrum and Forni–Gambetti tests.
///
/// The spectral probability is a joint diagnostic. External information
/// probabilities are marginal by innovation. A nonrejection on one test
/// does not rule out predictability detected by the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundamentalnessFit {
    /// Number of Wold innovation rows before lag alignment.
    pub n_obs: usize,
    /// Integrated squared generalized spectral distance using the requested Bartlett bandwidth.
    pub distance: f64,
    /// Estimated null mean of the spectral distance.
    pub centering: f64,
    /// Estimated null variance of the spectral distance.
    pub variance: f64,
    /// Spectral distance standardized using its estimated null mean and variance.
    pub statistic: f64,
    /// Asymptotic standard normal upper-tail probability for the joint spectral test.
    pub p_value: f64,
    /// One factor-predictability test per innovation column, empty if factors were omitted.
    pub information: Vec<InformationTest>,
}

fn information(spec: &FundamentalnessSpec, k: usize) -> Result<Vec<InformationTest>> {
    let Some(factors) = &spec.factors else {
        if spec.lags > 0 {
            return Err(Error::Validation(
                "positive information lags require factors".into(),
            ));
        }
        return Ok(vec![]);
    };
    let n = spec.innovations.len();
    let m = factors.first().map_or(0, Vec::len);
    let width = m.saturating_mul(spec.lags);
    let count = n.saturating_sub(spec.lags);
    if factors.len() != n
        || factors.iter().any(|v| v.len() != m)
        || width == 0
        || count <= width.saturating_add(1)
    {
        return Err(Error::Validation(
            "unaligned information factors or insufficient lagged rows".into(),
        ));
    }
    check_finite(factors.iter().flatten())?;
    check_workspace(count.saturating_mul(width).saturating_mul(12))?;
    check_work(
        count
            .saturating_mul(width)
            .saturating_mul(width)
            .saturating_mul(k),
        "information regressions",
    )?;
    let mut x = Vec::with_capacity(count * width);
    for i in spec.lags..n {
        for row in factors[i - spec.lags..i].iter().rev() {
            x.extend_from_slice(row);
        }
    }
    let df = count - width - 1;
    (0..k)
        .map(|j| {
            let y = spec.innovations[spec.lags..]
                .iter()
                .map(|v| v[j])
                .collect::<Vec<_>>();
            let fit = LeastSquares::fit(&x, width, &y, true, None)?;
            let null = LeastSquares::fit(&[], 0, &y, true, None)?;
            let rss = neumaier_sum(fit.residuals().iter().map(|r| r * r))?;
            let tss = neumaier_sum(null.residuals().iter().map(|r| r * r))?;
            if rss <= f64::EPSILON * tss {
                return Err(Error::Validation(
                    "information regression has no residual variation".into(),
                ));
            }
            let statistic = ((tss - rss) / rss).max(0.) * df as f64 / width as f64;
            Ok(InformationTest {
                statistic,
                numerator_df: width,
                denominator_df: df,
                p_value: f_survival(statistic, width, df)?,
            })
        })
        .collect()
}

// Double centering of the Gaussian Gram matrix on the common time
// window. For a pair of lags each kernel has a different start.
struct Centered<'a> {
    gram: &'a DMatrix<f64>,
    start: usize,
    means: Vec<f64>,
    mean: f64,
}
impl<'a> Centered<'a> {
    fn new(gram: &'a DMatrix<f64>, start: usize, m: usize) -> Self {
        let means = gram
            .view((start, start), (m, m))
            .row_iter()
            .map(|r| r.sum() / m as f64)
            .collect::<Vec<_>>();
        let mean = means.iter().sum::<f64>() / m as f64;
        Self {
            gram,
            start,
            means,
            mean,
        }
    }
    fn at(&self, i: usize, j: usize) -> f64 {
        self.gram[(self.start + i, self.start + j)] - self.means[i] - self.means[j] + self.mean
    }
}

/// Check Wold martingale differences and external factor predictability.
///
/// Under serially and cross-sectionally independent non-Gaussian structural
/// shocks, remaining conditional-mean predictability is evidence against
/// fundamentalness. These tests assume adequately prewhitened inputs.
///
/// # Arguments
///
/// * `spec` - [`crate::FundamentalnessSpec`] supplies T complete chronological
///   rows of centered Wold innovations in consistent units. Each column
///   represents one shock. The Gaussian kernel uses the supplied scale.
///   Choose an integer Bartlett bandwidth strictly between one and T.
///   For external predictability tests, provide T matching rows of unlagged
///   factors and a positive common lag count. Leave enough aligned rows for
///   the intercept and all lagged factor columns plus residual variation.
///   Omit factors and set `lags` to zero for the spectral test alone.
///
/// # Returns
///
/// [`crate::FundamentalnessFit`] reports the spectral statistic and its
/// null calibration over all innovation rows. With factors, `information`
/// contains one lagged-factor test per innovation column in input order.
///
/// # References
///
/// - Chen, Choi and Escanciano (2017), [Testing for fundamental vector moving average representations](https://doi.org/10.3982/QE393),
///   for the generalized spectral test.
/// - Forni and Gambetti (2014), [Sufficient information in structural VARs](https://doi.org/10.1016/j.jmoneco.2014.04.005),
///   for predictability checks against additional information. Here the
///   caller supplies the factors directly.
///
/// # Examples
///
/// Run the spectral diagnostic without an external information set.
///
/// ```
/// use finstack_quant_econ::{FundamentalnessSpec, fundamentalness};
///
/// let fit = fundamentalness(&FundamentalnessSpec {
///     innovations: vec![vec![1.], vec![-1.], vec![1.], vec![-1.],
///                       vec![1.], vec![-1.], vec![1.], vec![-1.]],
///     bandwidth: 2, factors: None, lags: 0,
/// })?;
/// assert_eq!(fit.n_obs, 8);
/// assert!(fit.information.is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects missing or unaligned rows, invalid lags, excessive work, singular
/// auxiliary designs, zero variance and nonfinite results.
pub fn fundamentalness(spec: &FundamentalnessSpec) -> Result<FundamentalnessFit> {
    let n = spec.innovations.len();
    let k = spec.innovations.first().map_or(0, Vec::len);
    let h = spec.bandwidth;
    if k == 0 || spec.innovations.iter().any(|r| r.len() != k) || h <= 1 || h >= n {
        return Err(Error::Validation(
            "fundamentalness requires complete innovations and bandwidth in (1,T)".into(),
        ));
    }
    check_finite(spec.innovations.iter().flatten())?;
    let pairs = n.saturating_mul(n);
    check_workspace(pairs.saturating_mul(3))?;
    check_work(
        pairs.saturating_mul(k.saturating_add(h.saturating_mul(h))),
        "fundamentalness spectrum",
    )?;
    let tests = information(spec, k)?;
    let mut inner = DMatrix::zeros(n, n);
    let mut gram = DMatrix::zeros(n, n);
    for (i, a) in spec.innovations.iter().enumerate() {
        for (j, b) in spec.innovations[..=i].iter().enumerate() {
            let dot = scaled_dot(a, b)?;
            let distance = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f64>();
            inner[(i, j)] = dot;
            inner[(j, i)] = dot;
            gram[(i, j)] = exp(-0.5 * distance);
            gram[(j, i)] = gram[(i, j)];
        }
    }
    let weight = |lag: usize| {
        let w = 1. - lag as f64 / h as f64;
        w * w
    };
    let (mut distance, mut centering, mut variance) = (0., 0., 0.);
    for j in 1..h {
        let m = n - j;
        let kernel = Centered::new(&gram, 0, m);
        let w = weight(j) / m as f64;
        for a in 0..m {
            centering += w * inner[(j + a, j + a)] * kernel.at(a, a);
            for b in 0..m {
                distance += w * inner[(j + a, j + b)] * kernel.at(a, b);
            }
        }
        // Chen, Choi and Escanciano (2017), eq. (3.10): squared
        // cross-kernel covariance, summed over all component pairs.
        for l in 1..=j {
            let other = Centered::new(&gram, j - l, m);
            let mut sum = 0.;
            for a in 0..m {
                for b in 0..m {
                    let dot = inner[(j + a, j + b)];
                    sum += dot * dot * kernel.at(a, b) * other.at(a, b);
                }
            }
            let symmetry = if j == l { 1. } else { 2. };
            variance += 2. * symmetry * w * weight(l) * sum / m as f64;
        }
    }
    if !variance.is_finite() || variance <= 0. {
        return Err(Error::Validation(
            "degenerate generalized spectral variance".into(),
        ));
    }
    let statistic = ensure_finite_computation(
        (distance - centering) / variance.sqrt(),
        "nonfinite generalized spectrum",
    )?;
    Ok(FundamentalnessFit {
        n_obs: n,
        distance,
        centering,
        variance,
        statistic,
        p_value: norm_cdf(-statistic)?,
        information: tests,
    })
}
