//! One-sided spectral estimates for equally spaced observations.
//! Compute complex cross-products within complete segments, average them
//! and apply smoothing before converting to coherence, gain and phase.

use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation,
    scale::{pow2_exponent, scale_pow2, scaled_levels},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::Complex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Complete segments of regularly sampled observations for a one-sided spectrum.
///
/// Use the full sample and zero smoothing for a raw periodogram. Shorter
/// segments average repeated estimates at coarser frequency resolution.
/// Only complete segments contribute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpectrumSpec {
    /// At least three finite measurements, oldest first.
    pub y: Vec<f64>,
    /// Consecutive increasing integer dates aligned with y. Omit for consecutive rows.
    pub periods: Option<Vec<i32>>,
    /// Optional finite input series X aligned to the response Y for cross spectra.
    pub other: Option<Vec<f64>>,
    /// Remove the arithmetic mean separately in each segment before tapering.
    pub demean: bool,
    /// Fraction in [0, 0.5] tapered at each end. The cosine ramp covers floor(length × taper) rows.
    pub taper: f64,
    /// Welch segment length from three to the sample size. Omit for the full sample.
    pub segment_length: Option<usize>,
    /// Rows shared by consecutive segments, strictly less than segment length.
    pub overlap: usize,
    /// Ordinary circular Daniell half-width in Fourier bins. The odd window must fit one segment.
    pub smooth: usize,
}

/// Equal-weight averages of segment powers at nonnegative Fourier frequencies.
///
/// Every spectrum shares the frequency grid. A missing outer cross-series
/// array indicates a single input. A missing bin within a ratio or angle
/// array signals that the relevant power or cross magnitude was zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpectrumFit {
    /// Input row count including unused trailing rows.
    pub n_obs: usize,
    /// Number of consecutive observations per segment, without zero padding.
    pub segment_length: usize,
    /// Count of complete segments entering the average.
    pub segments: usize,
    /// Unused trailing row count after the last complete segment.
    pub dropped_tail: usize,
    /// Whether each segment's mean was removed.
    pub demean: bool,
    /// Requested cosine taper fraction per end.
    pub taper: f64,
    /// Shared row count between adjacent segments.
    pub overlap: usize,
    /// Circular Daniell half-width in bins before folding.
    pub smooth: usize,
    /// Fourier frequencies in cycles per sampling period from zero through floor(length/2)/length.
    pub frequency: Vec<f64>,
    /// Y power in squared response units per bin. Total power equals mean square for untapered data.
    pub power: Vec<f64>,
    /// X power per bin in squared input units. Absent for a single series.
    pub other_power: Option<Vec<f64>>,
    /// Real part of Y times conjugate X in product units per bin. Absent without X.
    pub cross_real: Option<Vec<f64>>,
    /// Imaginary part of Y times conjugate X in product units per bin. Absent without X.
    pub cross_imag: Option<Vec<f64>>,
    /// Magnitude squared coherence in [0, 1], unavailable if either power vanishes. Absent without X.
    pub coherence: Option<Vec<Option<f64>>>,
    /// Cross magnitude divided by X power, unavailable at zero X power. Absent without X.
    pub gain: Option<Vec<Option<f64>>>,
    /// Cross phase in radians from −π to π. Unavailable at zero cross magnitude. Absent without X.
    pub phase: Option<Vec<Option<f64>>>,
}

/// Estimate a periodogram, Welch average or Daniell-smoothed spectrum.
///
/// Each complex product uses divisor segment length times the discrete sum
/// of squared taper weights. Average products before deriving ratios and
/// angles. A single unsmoothed segment gives unit coherence when both
/// powers are positive. No inference is attached to that identity.
///
/// # Arguments
///
/// * `spec` - Provide [`crate::SpectrumSpec`] with at least three regular
///   measurements in time order. To estimate gain and phase, use `y` as the response
///   and `other` as the aligned input. Choose a segment length from three through N
///   and fewer overlapping rows. Centering and tapering act within segments.
///   Smoothing width counts Fourier bins.
///
/// # Returns
///
/// A [`crate::SpectrumFit`] in cycles per observation interval, starting
/// at zero. Power is reported per frequency bin. With a paired input the
/// cross-spectrum uses response times conjugate input. Inspect `dropped_tail`
/// for dates excluded by the segment grid.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{SpectrumSpec, spectrum};
///
/// let fit = spectrum(&SpectrumSpec {
///     y: vec![1., 3., 2., 4., 2., 5., 4.], periods: None, other: None,
///     demean: true, taper: 0., segment_length: Some(4), overlap: 2, smooth: 0,
/// })?;
/// assert_eq!(fit.segments, 2);
/// assert_eq!(fit.dropped_tail, 1);
/// assert!(fit.coherence.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, mismatched lengths, nonfinite values, invalid windows,
/// excessive direct-transform work or workspace, and unrepresentable powers.
///
/// # References
///
/// - Welch (1967),
///   [The use of fast Fourier transform for the estimation of power spectra: A method based on time averaging over short, modified periodograms](https://doi.org/10.1109/TAU.1967.1161901).
///   Applies to averaging periodograms over segments.
pub fn spectrum(spec: &SpectrumSpec) -> Result<SpectrumFit> {
    let n = spec.y.len();
    let len = spec.segment_length.unwrap_or(n);
    if !(3..=n).contains(&len)
        || spec.overlap >= len
        || spec.smooth > (len - 1) / 2
        || !(0.0..=0.5).contains(&spec.taper)
    {
        return Err(Error::Validation(
            "Invalid spectral segment, overlap, taper or smoothing window".into(),
        ));
    }
    if spec.periods.as_ref().is_some_and(|dates| {
        dates.len() != n
            || dates
                .windows(2)
                .any(|pair| pair[0].checked_add(1) != Some(pair[1]))
    }) {
        return Err(Error::Validation(
            "Spectra require consecutive increasing periods aligned with y".into(),
        ));
    }
    if spec.other.as_ref().is_some_and(|x| x.len() != n) {
        return Err(Error::Validation(
            "Spectral input and response lengths differ".into(),
        ));
    }
    let step = len - spec.overlap;
    let segments = 1 + (n - len) / step;
    let bins = len / 2 + 1;
    let width = 2 * spec.smooth + 1;
    let series = if spec.other.is_some() { 2 } else { 1 };
    let transforms = len.saturating_mul(segments).saturating_mul(series);
    check_work(
        bins.saturating_mul(transforms.saturating_add(width)),
        "Spectral estimation",
    )?;
    check_workspace(
        n.saturating_mul(series)
            .saturating_add(len.saturating_mul(28)),
    )?;
    // Validate even the unused tail, but keep its scale out of every estimate.
    let dropped_tail = (n - len) % step;
    let included = n - dropped_tail;
    let prepare = |v: &[f64]| {
        check_finite(&v[included..])?;
        scaled_levels(&v[..included])
    };
    let (y, sy) = prepare(&spec.y)?;
    let (x, sx) = match &spec.other {
        Some(x) => prepare(x)?,
        None => (Vec::new(), 1.0),
    };
    let weights = taper(len, spec.taper);
    let energy = neumaier_sum(weights.iter().map(|w| w * w))?;
    let roots: Vec<_> = (0..len).map(|k| root(k, len)).collect();
    let mut totals = vec![[NeumaierAccumulator::new(); 4]; bins];
    for start in (0..=n - len).step_by(step) {
        let a = tapered(&y[start..start + len], &weights, spec.demean)?;
        let b = if x.is_empty() {
            Vec::new()
        } else {
            tapered(&x[start..start + len], &weights, spec.demean)?
        };
        for (k, sum) in totals.iter_mut().enumerate() {
            let response = transform(&a, &roots, k)?;
            let input = transform(&b, &roots, k)?;
            let cross = response * input.conj();
            sum[0].add(response.norm_sqr())?;
            sum[1].add(input.norm_sqr())?;
            sum[2].add(cross.re)?;
            sum[3].add(cross.im)?;
        }
    }
    let divisor = segments as f64 * len as f64 * energy * width as f64;
    let mut grid = Vec::with_capacity(bins);
    for k in 0..bins {
        let sum = smooth(&totals, k, len, spec.smooth)?;
        let fold = if k == 0 || 2 * k == len { 1.0 } else { 2.0 };
        grid.push(sum.map(|v| v * fold / divisor));
    }
    let mut fit = SpectrumFit {
        n_obs: n,
        segment_length: len,
        segments,
        dropped_tail,
        demean: spec.demean,
        taper: spec.taper,
        overlap: spec.overlap,
        smooth: spec.smooth,
        frequency: (0..bins).map(|k| k as f64 / len as f64).collect(),
        power: column(&grid, 0, 2 * pow2_exponent(sy)?)?,
        other_power: None,
        cross_real: None,
        cross_imag: None,
        coherence: None,
        gain: None,
        phase: None,
    };
    if !x.is_empty() {
        fit.paired(&grid, pow2_exponent(sy)?, pow2_exponent(sx)?)?;
    }
    Ok(fit)
}

type Bin = [f64; 4];

fn column(grid: &[Bin], i: usize, exp: i32) -> Result<Vec<f64>> {
    grid.iter()
        .map(|bin| {
            let value = scale_pow2(bin[i], exp);
            if value == 0.0 && bin[i] != 0.0 {
                return Err(Error::Computation("Spectral estimate underflowed".into()));
            }
            ensure_finite_computation(value, "Spectral estimate overflowed")
        })
        .collect()
}

impl SpectrumFit {
    fn paired(&mut self, grid: &[Bin], y: i32, x: i32) -> Result<()> {
        self.other_power = Some(column(grid, 1, 2 * x)?);
        self.cross_real = Some(column(grid, 2, x + y)?);
        self.cross_imag = Some(column(grid, 3, x + y)?);
        let mut coherence = Vec::with_capacity(grid.len());
        let mut gain = Vec::with_capacity(grid.len());
        let mut phase = Vec::with_capacity(grid.len());
        for &[yy, xx, re, im] in grid {
            let magnitude = elementary::hypot(re, im);
            coherence.push(if yy > 0.0 && xx > 0.0 {
                // Factor |Sxy|²/(Syy Sxx) into two ratios. This avoids
                // underflow in the power product and two rounded square roots.
                Some(((magnitude / yy) * (magnitude / xx)).min(1.0))
            } else {
                None
            });
            gain.push(if xx > 0.0 {
                Some(ensure_finite_computation(
                    scale_pow2(magnitude / xx, y - x),
                    "Spectral gain overflowed",
                )?)
            } else {
                None
            });
            phase.push((magnitude > 0.0).then(|| elementary::atan2(im, re)));
        }
        self.coherence = Some(coherence);
        self.gain = Some(gain);
        self.phase = Some(phase);
        Ok(())
    }
}

fn taper(len: usize, fraction: f64) -> Vec<f64> {
    let m = (len as f64 * fraction).floor() as usize;
    let mut weights = vec![1.0; len];
    for j in 0..m {
        let angle = PI * (j as f64 + 0.5) / m as f64;
        weights[j] = 0.5 * (1.0 - elementary::cos(angle));
        weights[len - 1 - j] = weights[j];
    }
    weights
}

fn tapered(sample: &[f64], weights: &[f64], demean: bool) -> Result<Vec<f64>> {
    let origin = if demean { sample[0] } else { 0.0 };
    let mean = if demean {
        neumaier_sum(sample.iter().map(|v| v - origin))? / sample.len() as f64
    } else {
        0.0
    };
    Ok(sample
        .iter()
        .zip(weights)
        .map(|(v, w)| (v - origin - mean) * w)
        .collect())
}

pub(crate) fn root(k: usize, len: usize) -> Complex<f64> {
    if 2 * k > len {
        return root(len - k, len).conj();
    }
    if 2 * k == len {
        return Complex::new(-1.0, 0.0);
    }
    if 4 * k == len {
        return Complex::new(0.0, -1.0);
    }
    let angle = TAU * k as f64 / len as f64;
    Complex::new(elementary::cos(angle), -elementary::sin(angle))
}

// Direct DFT using precomputed roots. Bound residual cancellation against
// the sum of absolute term magnitudes to avoid reporting spurious phase.
pub(crate) fn transform(values: &[f64], roots: &[Complex<f64>], k: usize) -> Result<Complex<f64>> {
    let mut re = NeumaierAccumulator::new();
    let mut im = NeumaierAccumulator::new();
    let mut magnitude = 0.0;
    let mut j = 0;
    for &v in values {
        re.add(v * roots[j].re)?;
        im.add(v * roots[j].im)?;
        magnitude += v.abs();
        j = (j + k) % roots.len();
    }
    let z = Complex::new(re.get_total()?, im.get_total()?);
    if elementary::hypot(z.re, z.im) <= 8.0 * f64::EPSILON * magnitude {
        return Ok(Complex::new(0.0, 0.0));
    }
    Ok(z)
}

// Negative frequencies are conjugate mirrors of the positive grid.
fn smooth(totals: &[[NeumaierAccumulator; 4]], k: usize, len: usize, radius: usize) -> Result<Bin> {
    let mut sum = [NeumaierAccumulator::new(); 4];
    for offset in 0..=2 * radius {
        let j = (k + len - radius + offset) % len;
        let bin = &totals[j.min(len - j)];
        for (i, acc) in sum.iter_mut().enumerate() {
            let value = bin[i].get_total()?;
            acc.add(if i == 3 && 2 * j > len { -value } else { value })?;
        }
    }
    Ok([
        sum[0].get_total()?,
        sum[1].get_total()?,
        sum[2].get_total()?,
        sum[3].get_total()?,
    ])
}
