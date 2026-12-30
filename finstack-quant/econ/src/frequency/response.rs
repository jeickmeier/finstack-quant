//! Transfer functions and spectra of conditionally fitted autoregressions.
//! Conditional least squares and Burg estimation share one response evaluator.
//! It reports density per cycle per observation without folding negative
//! frequencies into the positive half of the spectrum.

use super::periodogram::regular_grid;
use crate::{
    ArimaSpec, arima, check_finite, check_work, check_workspace, ensure_finite_computation,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, summation::neumaier_sum},
};
use nalgebra::Complex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Linear time-invariant filter driven by a scalar white-noise input.
///
/// The numerator starts at lag zero while autoregressive feedback starts at
/// lag one. A single unit numerator with empty feedback passes the input
/// through unchanged. Use [`crate::transfer()`] for direct evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferSpec {
    /// Nonempty finite input weights in lag order, starting with impact.
    pub numerator: Vec<f64>,
    /// Stable feedback coefficients in lag order starting at one. Empty for a finite filter.
    pub ar: Vec<f64>,
    /// Positive finite input variance in squared input units per observation.
    pub variance: f64,
    /// Nonempty, strictly increasing frequencies in cycles per observation from zero through 0.5.
    pub frequency: Vec<f64>,
}

/// Complex frequency response and implied power density, in frequency order.
///
/// The arrays share a common nonnegative frequency axis. The two-sided
/// density is continuous in frequency. For one-sided empirical powers per
/// bin see [`crate::spectrum()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferFit {
    /// Strictly increasing evaluation grid in cycles per observation.
    pub frequency: Vec<f64>,
    /// In-phase part of the transfer function, in output units per input unit.
    pub real: Vec<f64>,
    /// Quadrature part under the negative Fourier exponent, in output units per input unit.
    pub imaginary: Vec<f64>,
    /// Amplitude response in output units per input unit.
    pub gain: Vec<f64>,
    /// Signed response angle in radians from −π through π. Absent at unresolved transfer zeros.
    pub phase: Vec<Option<f64>>,
    /// Two-sided density in squared output units per cycle per observation, evaluated on the nonnegative grid.
    pub density: Vec<f64>,
    /// Largest modulus of a feedback companion root, zero without feedback.
    pub spectral_radius: f64,
}

/// Conditional autoregressive spectrum on a caller-selected frequency grid.
///
/// The first `order` observations initialize the recursion. The fit uses
/// the remaining rows and must be stationary to define a spectrum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArSpectrumSpec {
    /// Finite levels in increasing time order. Leave positive residual degrees of freedom.
    pub y: Vec<f64>,
    /// Consecutive integer periods in input order. Omit for equally spaced observations.
    pub periods: Option<Vec<i32>>,
    /// Positive fixed autoregressive order in observation periods.
    pub order: usize,
    /// Estimate a level equation constant if true. Otherwise constrain it to zero.
    pub intercept: bool,
    /// Nonempty, strictly increasing frequencies from zero to 0.5 cycles per observation.
    pub frequency: Vec<f64>,
}

/// Conditional AR fit with the implied second-order stationary spectrum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArSpectrumFit {
    /// Number of scored response rows after conditioning on the initial AR lags.
    pub n_obs: usize,
    /// Estimated constant in response units. Absent if constrained to zero.
    pub intercept: Option<f64>,
    /// Estimated feedback coefficients in lag order, excluding any intercept.
    pub ar: Vec<f64>,
    /// Conditional sum of squared innovations divided by n_obs.
    pub variance: f64,
    /// Transfer from innovations to the stationary centered process.
    pub response: TransferFit,
}

pub(super) fn validate_grid(frequencies: &[f64]) -> Result<()> {
    if frequencies.is_empty()
        || frequencies.iter().any(|f| !(0.0..=0.5).contains(f))
        || frequencies.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(Error::Validation(
            "Expected increasing frequencies between zero and 0.5 cycles per observation".into(),
        ));
    }
    Ok(())
}

/// Estimate the continuous spectrum of a stable scalar AR process.
///
/// Uses the fixed-order conditional least squares path of the ARIMA estimator.
/// Spectral density excludes any point mass from the level mean.
///
/// # Arguments
///
/// * `spec` - Use [`crate::ArSpectrumSpec`] for finite regular levels in time order.
///   Choose a positive AR order and leave more rows after lagging than fitted slopes
///   plus any intercept. Evaluate on a nonempty, strictly increasing grid in cycles
///   per observation between zero and 0.5 inclusive.
///
/// # Returns
///
/// A [`crate::ArSpectrumFit`] with the estimated coefficients, conditional
/// innovation variance and [`crate::TransferFit`] on the supplied grid. The
/// variance divisor is the number of observations left after lag conditioning.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ArSpectrumSpec, ar_spectrum};
///
/// let fit = ar_spectrum(&ArSpectrumSpec {
///     y: vec![2., 4., 3., 5., 8., 7., 4., 3., 6.], periods: None,
///     order: 1, intercept: true, frequency: vec![0., 0.125, 0.25, 0.5],
/// })?;
/// assert_eq!(fit.n_obs, 8);
/// assert_eq!(fit.response.density.len(), 4);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, invalid grids, nonpositive orders and invalid, degenerate or unstable fits.
///
/// # References
///
/// - Brockwell and Davis (2016),
///   [Introduction to Time Series and Forecasting](https://doi.org/10.1007/978-3-319-29854-2).
///   Chapter 4 covers spectra and linear filtering.
pub fn ar_spectrum(spec: &ArSpectrumSpec) -> Result<ArSpectrumFit> {
    regular_grid(&spec.y, spec.periods.as_deref())?;
    validate_grid(&spec.frequency)?;
    if spec.order == 0 {
        return Err(Error::Validation(
            "AR spectrum requires positive order".into(),
        ));
    }
    let fit = arima(
        &spec.y,
        &ArimaSpec {
            p: spec.order,
            d: 0,
            q: 0,
            intercept: spec.intercept,
            select_p: false,
            horizon: 1,
        },
    )?;
    let ar = fit.coefficients[usize::from(spec.intercept)..].to_vec();
    let response = evaluate(&[1.], &ar, fit.variance, &spec.frequency, fit.ar_radius)?;
    Ok(ArSpectrumFit {
        n_obs: fit.n_obs,
        intercept: spec.intercept.then(|| fit.coefficients[0]),
        ar,
        variance: fit.variance,
        response,
    })
}

/// Evaluate B(z)/(1 − φ₁z − ⋯ − φₚzᵖ) at z = exp(−2πif).
///
/// The output density is the driving white-noise variance times squared
/// gain. It has no doubling, taper correction or bin-width factor.
///
/// # Arguments
///
/// * `spec` - In [`crate::TransferSpec`], supply a nonempty list of finite input
///   weights starting at lag zero. List stable feedback coefficients from lag one or
///   leave them empty for a finite filter. A positive white-noise variance in
///   squared input units scales the density. Frequencies must form a nonempty,
///   strictly increasing grid in [0, 0.5] cycles per observation.
///
/// # Returns
///
/// A [`crate::TransferFit`] in the supplied frequency order, including gain,
/// phase and two-sided density. Phase is absent at unresolved transfer
/// zeros. The density remains in squared output units per cycle per observation.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{transfer, TransferSpec};
///
/// let response = transfer(&TransferSpec {
///     numerator: vec![1.], ar: vec![0.5], variance: 2.,
///     frequency: vec![0., 0.25, 0.5],
/// })?;
/// assert_eq!(response.gain.len(), 3);
/// assert_eq!(response.density.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid grids, empty numerators, nonfinite parameters, nonpositive
/// variance, unstable feedback, unresolved poles or excessive work.
///
/// # References
///
/// - Brockwell and Davis (2016),
///   [Introduction to Time Series and Forecasting](https://doi.org/10.1007/978-3-319-29854-2).
///   Chapter 4 covers spectra and linear filtering.
pub fn transfer(spec: &TransferSpec) -> Result<TransferFit> {
    validate_grid(&spec.frequency)?;
    check_finite(&spec.ar)?;
    check_finite(&spec.numerator)?;
    if spec.numerator.is_empty() || !spec.variance.is_finite() || spec.variance <= 0.0 {
        return Err(Error::Validation(
            "Transfer functions require a numerator and positive input variance".into(),
        ));
    }
    check_work(spec.ar.len().saturating_pow(3), "Transfer stability check")?;
    let radius = ar_radius(&spec.ar)?;
    evaluate(
        &spec.numerator,
        &spec.ar,
        spec.variance,
        &spec.frequency,
        radius,
    )
}

fn polynomial(values: &[f64], z: Complex<f64>) -> Complex<f64> {
    values
        .iter()
        .rev()
        .fold(Complex::new(0.0, 0.0), |value, &weight| value * z + weight)
}

fn evaluate(
    numerator: &[f64],
    ar: &[f64],
    variance: f64,
    frequency: &[f64],
    radius: f64,
) -> Result<TransferFit> {
    if radius >= ROOT_LIMIT {
        return Err(Error::Validation(
            "Transfer denominator must be stable".into(),
        ));
    }
    let n = frequency.len();
    check_work(
        n.saturating_mul(numerator.len().saturating_add(ar.len())),
        "Transfer evaluation",
    )?;
    check_workspace(n.saturating_mul(7))?;
    let mut fit = TransferFit {
        frequency: frequency.to_vec(),
        real: Vec::with_capacity(n),
        imaginary: Vec::with_capacity(n),
        gain: Vec::with_capacity(n),
        phase: Vec::with_capacity(n),
        density: Vec::with_capacity(n),
        spectral_radius: radius,
    };
    let tol = |coeff: &[f64]| -> Result<f64> {
        let size = neumaier_sum(coeff.iter().map(|x| x.abs()))
            .map_err(|e| crate::map_core_numeric("Filter coefficient scale", e))?;
        Ok(8. * f64::EPSILON * coeff.len() as f64 * size)
    };
    let min_gain = tol(numerator)?;
    let min_den = 8. * f64::EPSILON + tol(ar)?;
    for &f in frequency {
        let z = match f {
            0.0 => Complex::new(1., 0.),
            0.25 => Complex::new(0., -1.),
            0.5 => Complex::new(-1., 0.),
            _ => Complex::new(elementary::cos(TAU * f), -elementary::sin(TAU * f)),
        };
        let b = polynomial(numerator, z);
        let a = Complex::new(1., 0.) - z * polynomial(ar, z);
        let norm = elementary::hypot(a.re, a.im);
        if !norm.is_finite() || norm <= min_den {
            return Err(Error::Computation(
                "Unresolved frequency response denominator".into(),
            ));
        }
        let h = if elementary::hypot(b.re, b.im) <= min_gain {
            Complex::new(0., 0.)
        } else {
            (b / norm) * (a.conj() / norm)
        };
        let gain =
            ensure_finite_computation(elementary::hypot(h.re, h.im), "Unrepresentable gain")?;
        let density =
            ensure_finite_computation(variance * gain * gain, "Unrepresentable spectral density")?;
        if gain > 0. && density == 0. {
            return Err(Error::Computation("Spectral density underflowed".into()));
        }
        fit.real.push(h.re);
        fit.imaginary.push(h.im);
        fit.gain.push(gain);
        fit.phase
            .push((gain > 0.).then(|| elementary::atan2(h.im, h.re)));
        fit.density.push(density);
    }
    Ok(fit)
}

/// Burg spectral estimation for a centered series.
///
/// Supply the original observations. The estimator centers the full sample
/// before the forward and backward recursions. The evaluation grid may include
/// frequencies between the sample Fourier bins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BurgSpectrumSpec {
    /// Finite, nonconstant observations in chronological order.
    pub y: Vec<f64>,
    /// Optional consecutive increasing integer observation dates.
    pub periods: Option<Vec<i32>>,
    /// Positive fixed order or maximum candidate order, below sample size.
    pub order: usize,
    /// Select minimum AIC among orders zero through order. False fits the fixed order.
    pub aic: bool,
    /// Nonempty, strictly increasing grid from zero through 0.5 cycles per observation.
    pub frequency: Vec<f64>,
}

/// Centered Burg autoregression under recursive innovation scaling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BurgSpectrumFit {
    /// Number of retained AR slopes, possibly zero with AIC selection.
    pub order: usize,
    /// Feedback coefficients starting at lag one.
    pub ar: Vec<f64>,
    /// Recursively updated innovation variance in squared observation units.
    pub variance: f64,
    /// AIC above the minimum for every order from zero through the requested
    /// maximum, even when using a fixed order.
    pub aic_difference: Vec<f64>,
    /// Innovation response and two-sided spectral density.
    pub response: TransferFit,
}

/// Estimate a Burg spectrum by minimizing forward and backward prediction error.
///
/// The recursion subtracts the sample mean internally. AIC selection
/// compares every candidate including white noise at order zero. For a
/// conditional least-squares estimate use [`crate::ar_spectrum()`].
///
/// # Arguments
///
/// * `spec` - Provide [`crate::BurgSpectrumSpec`] with finite, nonconstant
///   observations on a regular chronological grid. Set a positive order below the
///   sample size. With AIC enabled this bounds the search starting at order zero.
///   Otherwise the order is fixed. Supply at least one frequency in [0, 0.5] cycles
///   per observation, in strictly increasing order.
///
/// # Returns
///
/// The selected or fixed [`crate::BurgSpectrumFit`] with feedback slopes,
/// innovation variance and two-sided density. AIC differences use order
/// as the zero-based index. Selection favors the first minimum.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BurgSpectrumSpec, burg_spectrum};
///
/// let fit = burg_spectrum(&BurgSpectrumSpec {
///     y: vec![2., 4., 3., 5., 8., 7., 4., 3., 6.], periods: None,
///     order: 2, aic: false, frequency: vec![0., 0.125, 0.25, 0.5],
/// })?;
/// assert_eq!(fit.order, 2);
/// assert_eq!(fit.ar.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, invalid grids, constant series, invalid orders and unresolved
/// or unstable recursion steps. Bounds work and storage before estimation.
///
/// # References
///
/// - Burg (1975),
///   [Maximum Entropy Spectral Analysis](https://sep.sites.stanford.edu/publications/theses/maximum-entropy-spectral-analysis-sep-6-1975).
pub fn burg_spectrum(spec: &BurgSpectrumSpec) -> Result<BurgSpectrumFit> {
    regular_grid(&spec.y, spec.periods.as_deref())?;
    validate_grid(&spec.frequency)?;
    let n = spec.y.len();
    if spec.order == 0 || spec.order >= n {
        return Err(Error::Validation(
            "Burg order must be positive and below sample size".into(),
        ));
    }
    check_work(
        n.saturating_mul(spec.order)
            .saturating_add(spec.order.saturating_pow(3)),
        "Burg spectrum",
    )?;
    check_workspace(
        n.saturating_mul(8)
            .saturating_add(spec.order.saturating_pow(2).saturating_mul(4))
            .saturating_add(spec.frequency.len().saturating_mul(7)),
    )?;
    let (mut forward, _, exp) = crate::scale::center_scaled(&spec.y)?;
    let mut backward = forward.clone();
    let mut variance = neumaier_sum(forward.iter().map(|v| v * v))? / n as f64;
    if variance <= 0. {
        return Err(Error::Validation("Burg spectrum requires variation".into()));
    }
    let mut scores = vec![n as f64 * elementary::log(variance)];
    let mut best = 0;
    let mut selected = Vec::new();
    let mut selected_variance = variance;
    let mut ar = Vec::new();
    for p in 1..=spec.order {
        let pairs = forward[p..].iter().zip(&backward[p - 1..n - 1]);
        let cross = neumaier_sum(pairs.clone().map(|(u, v)| u * v))?;
        let energy = neumaier_sum(pairs.map(|(u, v)| u * u + v * v))?;
        let rho = 2. * cross / energy;
        if !rho.is_finite() || rho.abs() >= ROOT_LIMIT {
            return Err(Error::Validation(
                "Degenerate Burg reflection coefficient".into(),
            ));
        }
        for t in (p..n).rev() {
            let (u, v) = (forward[t], backward[t - 1]);
            forward[t] = u - rho * v;
            backward[t] = v - rho * u;
        }
        let previous = ar.clone();
        for (a, b) in ar.iter_mut().zip(previous.iter().rev()) {
            *a -= rho * b;
        }
        ar.push(rho);
        variance *= (1. - rho) * (1. + rho);
        scores.push(ensure_finite_computation(
            n as f64 * elementary::log(variance) + 2. * p as f64,
            "Unresolved Burg AIC",
        )?);
        if scores[p] < scores[best] {
            best = p;
        }
        if (spec.aic && p == best) || (!spec.aic && p == spec.order) {
            selected.clone_from(&ar);
            selected_variance = variance;
        }
    }
    let minimum = scores[best];
    let variance = crate::scale::scale_pow2(selected_variance, 2 * exp);
    if !variance.is_finite() || variance <= 0. {
        return Err(Error::Computation(
            "Burg variance outside floating-point range".into(),
        ));
    }
    let response = evaluate(
        &[1.],
        &selected,
        variance,
        &spec.frequency,
        ar_radius(&selected)?,
    )?;
    Ok(BurgSpectrumFit {
        order: selected.len(),
        ar: selected,
        variance,
        aic_difference: scores.into_iter().map(|s| s - minimum).collect(),
        response,
    })
}
