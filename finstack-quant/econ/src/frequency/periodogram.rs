//! Historical full-grid Fourier projection and tests for Gaussian white noise.
//! A projection retains the requested bins, including endpoints when selected.
//! The tests instead normalize only interior positive frequencies after centering.

use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation,
    regression::inference::bridge_survival,
    scale::{center_scaled, scale_pow2},
    series::spectrum::{root, transform},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Inclusive pass band for historical discrete Fourier reconstruction.
///
/// The grid is fixed by the sample length. At least one bin must lie
/// between the cutoffs. A zero lower cutoff includes the mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FourierFilterSpec {
    /// At least three finite observations in increasing time order.
    pub y: Vec<f64>,
    /// Consecutive integer periods. Omit for regularly spaced rows.
    pub periods: Option<Vec<i32>>,
    /// Lower cutoff from zero through high, in cycles per observation.
    pub low: f64,
    /// Upper cutoff through 0.5 cycles per observation.
    pub high: f64,
}

/// Full-sample decomposition under periodic extension at both endpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FourierFilterFit {
    /// Retained nonnegative Fourier bin indexes. Zero is the mean.
    pub bins: Vec<usize>,
    /// Retained frequencies in cycles per observation.
    pub frequency: Vec<f64>,
    /// Pass-band reconstruction in input units and row order.
    pub component: Vec<f64>,
    /// Excluded frequencies in input units and row order.
    pub remainder: Vec<f64>,
}

/// Observations for testing the Gaussian white-noise null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PeriodogramTestSpec {
    /// Five or more finite measurements from oldest to newest.
    pub y: Vec<f64>,
    /// Optional consecutive increasing dates. Omit for regularly spaced rows.
    pub periods: Option<Vec<i32>>,
}

/// Fisher and Bartlett statistics from an untapered, unpadded periodogram.
///
/// Fisher's statistic isolates a single dominant bin. The other statistics
/// measure the shape of cumulative power. Their reference distributions
/// assume independent Gaussian observations with a constant mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PeriodogramTestFit {
    /// Length of the original sample, including all calendar rows.
    pub n_obs: usize,
    /// Positive frequencies strictly below Nyquist, in cycles per observation.
    pub frequency: Vec<f64>,
    /// Proportions of interior power at or below each frequency, ending at one.
    pub cumulative: Vec<f64>,
    /// Frequency of the first maximum, in cycles per observation.
    pub peak_frequency: f64,
    /// Largest interior power divided by the sum of all interior powers.
    pub fisher_g: f64,
    /// Finite-sample upper-tail probability under independent Gaussian white noise.
    pub fisher_p_value: f64,
    /// Maximum absolute difference between cumulative power and the fraction of bins visited.
    pub grid_d: f64,
    /// Asymptotic bridge upper tail for grid_d with the interior bin count as sample size.
    pub grid_p_value: f64,
    /// Two-sided uniform empirical CDF distance of all cumulative ordinates except the last.
    pub bartlett_d: f64,
    /// Asymptotic bridge upper-tail probability with sample size equal to interior bin count minus one.
    pub bartlett_p_value: f64,
}

pub(crate) fn regular_grid(y: &[f64], periods: Option<&[i32]>) -> Result<()> {
    if periods.is_some_and(|p| {
        p.len() != y.len() || p.windows(2).any(|w| w[0].checked_add(1) != Some(w[1]))
    }) {
        return Err(Error::Validation(
            "Regular series require consecutive increasing periods aligned with observations"
                .into(),
        ));
    }
    check_finite(y)
}

/// Project a series onto a band of Fourier modes using the complete history.
///
/// This two-sided, circular projection uses future samples. Do not use it
/// to construct signals available at individual forecast origins.
///
/// # Arguments
///
/// * `spec` - In [`crate::FourierFilterSpec`], supply at least three finite, equally
///   spaced measurements in time order. Optional integer dates must increase by one.
///   Set inclusive cutoffs in cycles per observation with `0 ≤ low ≤ high ≤ 0.5` and
///   at least one Fourier bin in the band. Starting at zero keeps the mean.
///
/// # Returns
///
/// A [`crate::FourierFilterFit`] with retained nonnegative bins and their
/// frequencies. Both component and remainder have one entry per input date.
/// The mean belongs to the component only when the band includes zero.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{fourier_filter, FourierFilterSpec};
///
/// let fit = fourier_filter(&FourierFilterSpec {
///     y: vec![2., 4., 1., 3.], periods: None, low: 0.25, high: 0.25,
/// })?;
/// assert_eq!(fit.bins, [1]);
/// assert_eq!(fit.component.len(), 4);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid or empty bands, gaps, nonfinite observations, unresolved
/// reconstructions and requests exceeding the common work or memory limits.
///
/// # References
///
/// - Brockwell and Davis (2016),
///   [Introduction to Time Series and Forecasting](https://doi.org/10.1007/978-3-319-29854-2).
///   Chapter 4 covers spectra and linear filtering.
pub fn fourier_filter(spec: &FourierFilterSpec) -> Result<FourierFilterFit> {
    regular_grid(&spec.y, spec.periods.as_deref())?;
    let n = spec.y.len();
    if n < 3 || !(0.0..=0.5).contains(&spec.high) || !(0.0..=spec.high).contains(&spec.low) {
        return Err(Error::Validation(
            "Fourier projection needs at least three rows and ordered cutoffs in [0, 0.5]".into(),
        ));
    }
    check_workspace(n.saturating_mul(12))?;
    let band = spec.low..=spec.high;
    let bins: Vec<_> = (0..=n / 2)
        .filter(|&k| band.contains(&(k as f64 / n as f64)))
        .collect();
    if bins.is_empty() {
        return Err(Error::Validation(
            "The requested band contains no Fourier bin".into(),
        ));
    }
    check_work(
        n.saturating_mul(bins.len()).saturating_mul(2),
        "Fourier projection",
    )?;
    let frequency = bins.iter().map(|&k| k as f64 / n as f64).collect();
    let (y, level, exponent) = center_scaled(&spec.y)?;
    let mut projection = vec![NeumaierAccumulator::new(); n];
    let roots: Vec<_> = (0..n).map(|k| root(k, n)).collect();
    for &k in &bins {
        if k == 0 {
            continue;
        }
        let factor = if k * 2 == n { 1.0 } else { 2.0 };
        let coefficient = transform(&y, &roots, k)? * (factor / n as f64);
        let mut j = 0;
        for value in &mut projection {
            value.add((coefficient * roots[j].conj()).re)?;
            j = (j + k) % n;
        }
    }
    let mut component = Vec::with_capacity(n);
    let mut remainder = Vec::with_capacity(n);
    let restore = |v: f64, include_mean: bool| {
        let level = if include_mean { level } else { 0.0 };
        ensure_finite_computation(
            level + scale_pow2(v, exponent),
            "Fourier component outside representable range",
        )
    };
    for (value, acc) in y.into_iter().zip(projection) {
        let projected = acc.get_total()?;
        component.push(restore(projected, bins[0] == 0)?);
        remainder.push(restore(value - projected, bins[0] != 0)?);
    }
    Ok(FourierFilterFit {
        bins,
        frequency,
        component,
        remainder,
    })
}

/// Test a dominant frequency and overall departure from a flat noise spectrum.
///
/// Under i.i.d. Gaussian noise the normalized interior powers are uniform
/// simplex spacings. The cumulative sums before the final one are therefore
/// uniform order statistics. Bartlett's probability is asymptotic and can
/// be inaccurate with few bins. Fisher's probability uses the exact law.
///
/// # Arguments
///
/// * `spec` - Provide [`crate::PeriodogramTestSpec`] with at least five finite
///   measurements on a regular grid, oldest first. Optional dates must be
///   consecutive and aligned. The test removes a constant mean and requires nonzero
///   power strictly between zero frequency and Nyquist. Supply untapered
///   observations without padding.
///
/// # Returns
///
/// The [`crate::PeriodogramTestFit`] lists positive interior frequencies and
/// cumulative fractions in ascending order. The first largest bin identifies
/// the peak. The grid distance uses every interior bin and Bartlett's
/// uniformity distance excludes the final cumulative fraction of one.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{PeriodogramTestSpec, periodogram_test};
///
/// let test = periodogram_test(&PeriodogramTestSpec {
///     y: vec![3., 5., 1., 4., 6., 2., 4., 5.], periods: None,
/// })?;
/// assert_eq!(test.frequency, [0.125, 0.25, 0.375]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects misaligned observations, fewer than two interior frequencies,
/// zero resolved interior power or excessive direct-transform work.
///
/// # References
///
/// - Fisher (1929),
///   [Tests of significance in harmonic analysis](https://doi.org/10.1098/rspa.1929.0151).
/// - SAS Institute,
///   [The SPECTRA Procedure, White Noise Test](https://support.sas.com/documentation/cdl/en/etsug/68148/HTML/default/etsug_spectra_details05.htm).
///   Describes Fisher’s peak statistic and Bartlett’s cumulative periodogram test.
pub fn periodogram_test(spec: &PeriodogramTestSpec) -> Result<PeriodogramTestFit> {
    regular_grid(&spec.y, spec.periods.as_deref())?;
    let n = spec.y.len();
    if n < 5 {
        return Err(Error::Validation(
            "Periodogram tests need at least five rows".into(),
        ));
    }
    let m = (n - 1) / 2;
    check_workspace(n.saturating_mul(10))?;
    check_work(
        n.saturating_mul(m).saturating_add(m.saturating_mul(m)),
        "Periodogram tests",
    )?;
    let (y, _, _) = center_scaled(&spec.y)?;
    let roots: Vec<_> = (0..n).map(|k| root(k, n)).collect();
    let mut cumulative = Vec::with_capacity(m);
    let mut total = NeumaierAccumulator::new();
    let mut peak = 0.0;
    let mut peak_bin = 0;
    for k in 1..=m {
        let power = transform(&y, &roots, k)?.norm_sqr();
        if power > peak {
            peak_bin = k;
            peak = power;
        }
        total.add(power)?;
        cumulative.push(total.get_total()?);
    }
    let sum = total.get_total()?;
    if sum <= 0.0 {
        return Err(Error::Validation(
            "No resolved power between DC and Nyquist".into(),
        ));
    }
    let count = (m - 1) as f64;
    let mut d = 0.0_f64;
    let mut grid_d = 0.0_f64;
    for (i, value) in cumulative.iter_mut().enumerate() {
        *value /= sum;
        grid_d = grid_d.max((*value - (i + 1) as f64 / m as f64).abs());
        if i < m - 1 {
            d = d
                .max(*value - i as f64 / count)
                .max((i + 1) as f64 / count - *value);
        }
    }
    let g = peak / sum;
    Ok(PeriodogramTestFit {
        n_obs: n,
        frequency: (1..=m).map(|k| k as f64 / n as f64).collect(),
        cumulative,
        peak_frequency: peak_bin as f64 / n as f64,
        fisher_g: g,
        fisher_p_value: fisher_tail(m, g)?,
        grid_d,
        grid_p_value: bridge_survival((m as f64).sqrt() * grid_d),
        bartlett_d: d,
        bartlett_p_value: bridge_survival(count.sqrt() * d),
    })
}

// P(max spacing > g). For small tails use Fisher's inclusion-exclusion
// directly. The first term bounds the tail and here all terms decrease.
fn fisher_tail(m: usize, g: f64) -> Result<f64> {
    if g >= 1.0 {
        return Ok(0.0);
    }
    if g <= 1.0 / m as f64 {
        return Ok(1.0);
    }
    let first = m as f64 * elementary::exp((m - 1) as f64 * elementary::log1p(-g));
    if first <= 1.0 {
        let mut log_choose = 0.0;
        let p = neumaier_sum((1..=m).take_while(|&j| (j as f64) * g < 1.0).map(|j| {
            log_choose += elementary::log((m + 1 - j) as f64 / j as f64);
            let term =
                elementary::exp(log_choose + (m - 1) as f64 * elementary::log1p(-(j as f64) * g));
            if j % 2 == 0 { -term } else { term }
        }))?;
        return Ok(p.clamp(0., 1.));
    }
    // When alternating terms can grow large, evaluate the complementary
    // simplex volume by a nonnegative cardinal B-spline recurrence.
    // F_k(x) = P(max of k spacings <= 1/x) = (k-1)! B_k(x)/x^(k-1).
    // F_k(x) = F_{k-1}(x) + (k/x-1)(1-1/x)^(k-2) F_{k-1}(x-1),
    // with value one for x<=1 and zero for x>=k. Update increasing j so
    // x-1 at j+1 is always from the previous row.
    let x = 1.0 / g;
    let terms = x.ceil() as usize - 1;
    let mut cdf = vec![0.; terms + 1];
    cdf[terms] = 1.;
    let mut powers = vec![1.; terms];
    for k in 2..=m {
        for j in 0..terms {
            let t = x - j as f64;
            if (k as f64) > t {
                let lower = cdf[j + 1];
                cdf[j] += (k as f64 / t - 1.) * powers[j] * lower;
            }
            powers[j] *= 1. - 1. / t;
        }
    }
    Ok((1. - cdf[0]).clamp(0., 1.))
}
