//! Error function, inverse error functions, log-Gamma, and Gaussian distribution functions.

use crate::math::{elementary, stats};
use std::f64::consts::{FRAC_1_SQRT_2, LN_2, PI, SQRT_2};

/// Precomputed `0.5 * ln(2 * pi)` for log-density and asymptotic tail evaluation.
const HALF_LN_2PI: f64 = 0.918_938_533_204_672_7;

/// Precomputed `sqrt(pi) / 2` for inverse error function refinement and small-argument series.
const SQRT_PI_OVER_2: f64 = 0.886_226_925_452_758;

/// Precomputed `sqrt(pi)` for asymptotic `erfcx` refinement.
const SQRT_PI: f64 = 1.772_453_850_905_516;

/// Error function.
///
/// Computes the error function via `libm::erf`.
///
/// # Definition
///
/// ```text
/// erf(x) = (2/√π) ∫₀ˣ e^(-t²) dt
/// ```
///
/// # Arguments
///
/// * `x` - Input value (any real number)
///
/// # Returns
///
/// The error function erf(x) in `[-1, 1]`. Infinite inputs return
/// the corresponding signed unit value.
///
/// # Errors
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::erf;
///
/// // erf(0) ≈ 0
/// assert!(erf(0.0).expect("valid variate").abs() < 1e-6);
///
/// // The error function is odd.
/// let x = 1.5;
/// assert!((erf(-x).expect("valid variate") + erf(x).expect("valid variate")).abs() < 1e-6);
///
/// // erf(∞) → 1
/// assert!((erf(5.0).expect("valid variate") - 1.0).abs() < 1e-5);
/// ```
///
/// # Implementation
///
/// Delegates to `libm::erf` (fdlibm IEEE-754 double-precision kernel).
#[inline]
pub fn erf(x: f64) -> crate::Result<f64> {
    if x.is_nan() {
        return Err(crate::Error::Validation(
            "erf requires a non-NaN variate".into(),
        ));
    }
    Ok(libm::erf(x))
}

/// Natural logarithm of the Gamma function.
///
/// Computes ln(Γ(x)) for x > 0 via `libm::lgamma`.
///
/// # Arguments
///
/// * `x` - Input value (must be positive)
///
/// # Returns
///
/// Real ln(Γ(x)) for finite positive `x`, with exact zero at one and two.
///
/// # Errors
/// Returns a validation error if `x` is non-finite or nonpositive. Returns a
/// computation error if the logarithm exceeds the finite output range.
#[inline]
pub fn ln_gamma(x: f64) -> crate::Result<f64> {
    if !x.is_finite() || x <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "log Gamma requires a finite positive argument, got {x}"
        )));
    }
    if x.to_bits() == 1.0_f64.to_bits() || x.to_bits() == 2.0_f64.to_bits() {
        return Ok(0.0);
    }
    let value = if x < 0.5 {
        libm::lgamma(1.0 + x) - elementary::log(x)
    } else {
        libm::lgamma(x)
    };
    if !value.is_finite() {
        return Err(crate::Error::Internal(
            "log Gamma exceeds the finite output range".into(),
        ));
    }
    Ok(value)
}

/// Cumulative standard normal distribution function Φ(x).
///
/// Computes the probability that a standard normal random variable is less
/// than or equal to x.
///
/// # Definition
///
/// ```text
/// Φ(x) = P(Z ≤ x) where Z ~ N(0,1)
///      = (1/√(2π)) ∫_{-∞}^x e^(-t²/2) dt
///      = (1/2)[1 + erf(x/√2)]
/// ```
///
/// # Arguments
///
/// * `x` - Input value (any real number)
///
/// # Returns
///
/// Cumulative probability Φ(x) ∈ (0, 1)
///
/// # Numerical Stability
///
/// Evaluates `0.5 * libm::erfc(-x / √2)` directly, providing smooth,
/// monotonic IEEE-754 double-precision accuracy across both central and far
/// tail regimes, which is critical for:
/// - Finite-difference option Greeks (delta, gamma)
/// - Value-at-Risk with high confidence (99.9%)
/// - Credit correlation in copula models
/// - Base correlation calibration for CDO tranches
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::norm_cdf;
///
/// // Φ(0) = 0.5 (median of standard normal)
/// assert!((norm_cdf(0.0).expect("valid variate") - 0.5).abs() < 1e-6);
///
/// // Φ(-x) = 1 - Φ(x) (symmetry)
/// let x = 1.96; // 97.5th percentile
/// assert!((norm_cdf(-x).expect("valid variate") + norm_cdf(x).expect("valid variate") - 1.0).abs() < 1e-6);
///
/// // 95% confidence interval: [-1.96, 1.96]
/// assert!((norm_cdf(1.96).expect("valid variate") - 0.975).abs() < 1e-3);
/// assert!((norm_cdf(-1.96).expect("valid variate") - 0.025).abs() < 1e-3);
/// ```
///
/// # Implementation
///
/// Evaluates `0.5 * libm::erfc(-x * FRAC_1_SQRT_2)`.
///
/// # Errors
/// Returns a validation error if `x` is NaN.
#[inline]
pub fn norm_cdf(x: f64) -> crate::Result<f64> {
    validate_normal_variate(x)?;
    Ok(norm_cdf_unchecked(x))
}

/// Standard-normal cumulative probability for a validated variate.
///
/// # Arguments
/// * `x` - A non-NaN standard-deviation variate from a validated model path.
#[doc(hidden)]
#[inline]
pub fn norm_cdf_unchecked(x: f64) -> f64 {
    0.5 * libm::erfc(-x * FRAC_1_SQRT_2)
}

/// Logarithm of a positive lower-tail probability at most one half.
/// Center the significand around one so m − 1 is exact. Restore the
/// exponent using both parts of ln(2) before rounding the final sum.
#[inline]
fn log_lower_probability(p: f64) -> f64 {
    let (mut m, mut k) = stats::frexp(p);
    if m < FRAC_1_SQRT_2 {
        m *= 2.0;
        k -= 1;
    }
    let k = f64::from(k);
    k.mul_add(
        LN_2,
        k.mul_add(elementary::LN_2_TAIL, elementary::log1p(m - 1.0)),
    )
}

/// Natural logarithm of the standard normal cumulative probability.
///
/// Evaluates `ln(P(Z <= x))` without first forming a probability that can
/// underflow in the negative tail. Positive arguments use the complementary
/// tail with `ln_1p` to retain probabilities close to one.
///
/// # Arguments
///
/// * `x` - Standardized, dimensionless normal variate. Any finite real value
///   or infinity is accepted.
///
/// # Returns
///
/// Log probability in `[-infinity, 0]`. Negative infinity maps to negative
/// infinity and positive infinity maps to zero.
///
/// # Errors
/// Returns a validation error for NaN. Returns a computation error for
/// finite `x` whose log probability exceeds the representable range.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::special_functions::log_norm_cdf;
/// assert!((log_norm_cdf(0.0).expect("valid variate") + 2.0_f64.ln()).abs() < 1e-14);
/// assert!(log_norm_cdf(-40.0).expect("valid variate").is_finite());
/// ```
///
/// # Numerical method
///
/// Uses the existing normal CDF in the central region and the asymptotic
/// Mills-ratio expansion beyond ten standard deviations. For positive real
/// arguments the omitted remainder is bounded by the first omitted term;
/// see <https://dlmf.nist.gov/7.12.E1>.
pub fn log_norm_cdf(x: f64) -> crate::Result<f64> {
    validate_normal_variate(x)?;
    let value = if x >= 0.0 {
        elementary::log1p(-norm_cdf_unchecked(-x))
    } else if x > -10.0 {
        log_lower_probability(norm_cdf_unchecked(x))
    } else {
        // Phi(-a) = phi(a)/a * (1 - 1/a² + 3/a⁴ - 15/a⁶ + ...).
        // At a >= 10 the terms reach machine precision well before their
        // asymptotic growth starts. Stop before growth even for future changes
        // to the switching point.
        let inv_x = 1.0 / x;
        let inverse_square = inv_x * inv_x;
        let mut term = 1.0_f64;
        let mut sum = 1.0_f64;
        for order in 1..100 {
            let next = -term * f64::from(2 * order - 1) * inverse_square;
            if next.abs() >= term.abs() {
                break;
            }
            sum += next;
            if next.abs() <= f64::EPSILON * sum.abs() {
                break;
            }
            term = next;
        }
        -0.5 * x * x - elementary::log(-x) - HALF_LN_2PI + elementary::log(sum)
    };
    if x.is_finite() && !value.is_finite() {
        return Err(crate::Error::Internal(
            "normal log probability exceeds the finite output range".into(),
        ));
    }
    Ok(value)
}

// Precomputed 1/√(2π) for direct norm_pdf evaluation.
const INV_SQRT_2PI: f64 = 0.398_942_280_401_432_7;

/// Standard normal probability density function φ(x).
///
/// Computes the probability density of the standard normal distribution at x.
///
/// # Definition
///
/// ```text
/// φ(x) = (1/√(2π)) e^(-x²/2)
/// ```
///
/// # Arguments
///
/// * `x` - Input value (any real number)
///
/// # Returns
///
/// Probability density φ(x) ∈ [0, 1/√(2π)]
/// Maximum value occurs at x = 0: φ(0) = 1/√(2π) ≈ 0.3989
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::norm_pdf;
///
/// // Maximum at x = 0
/// let max_density = norm_pdf(0.0).expect("valid variate");
/// assert!((max_density - 0.3989).abs() < 1e-4);
///
/// // Symmetric: φ(-x) = φ(x)
/// let x = 1.5;
/// assert!((norm_pdf(-x).expect("valid variate") - norm_pdf(x).expect("valid variate")).abs() < 1e-6);
///
/// // Approximately zero in tails (φ(5.0) ≈ 1.49e-6)
/// assert!(norm_pdf(5.0).expect("valid variate") < 2e-6);
/// ```
///
/// # Use Cases
///
/// - Option Greeks (vega, gamma) in Black-Scholes
/// - Maximum likelihood estimation
/// - Kernel density estimation
/// - Heat kernel in diffusion processes
///
/// # Implementation
///
/// Direct computation using the formula φ(x) = (1/√(2π)) × e^(-x²/2) with a
/// precomputed constant.
///
/// # Errors
/// Returns a validation error if `x` is NaN.
#[inline]
pub fn norm_pdf(x: f64) -> crate::Result<f64> {
    validate_normal_variate(x)?;
    Ok(norm_pdf_unchecked(x))
}

#[inline]
/// Standard-normal density for a validated quadrature node.
///
/// # Arguments
/// * `x` - Non-NaN standard-deviation variate from a validated integration grid.
#[doc(hidden)]
pub fn norm_pdf_unchecked(x: f64) -> f64 {
    INV_SQRT_2PI * elementary::exp(-0.5 * x * x)
}

fn validate_normal_variate(x: f64) -> crate::Result<()> {
    if x.is_nan() {
        return Err(crate::Error::Validation("x must not be NaN".into()));
    }
    Ok(())
}

fn standardize_normal(x: f64, mean: f64, std_dev: f64) -> crate::Result<f64> {
    if !std_dev.is_finite() || std_dev <= 0.0 {
        return Err(crate::Error::Validation(
            "std_dev must be finite and positive".into(),
        ));
    }
    if !mean.is_finite() {
        return Err(crate::Error::Validation(format!(
            "mean must be finite, got {mean}"
        )));
    }
    validate_normal_variate(x)?;
    if !x.is_finite() {
        return Ok(x);
    }
    let diff = x - mean;
    Ok(if diff.is_finite() {
        diff / std_dev
    } else {
        (x / std_dev) - (mean / std_dev)
    })
}

/// General normal cumulative distribution function.
///
/// Computes the CDF of `N(mean, std_dev^2)` by standardizing into the standard
/// normal and delegating to [`norm_cdf`]:
/// `Φ((x - mean) / std_dev)`.
///
/// `std_dev` is the standard deviation in the same units as `x` and `mean`,
/// not the variance. Infinite `x` values evaluate to their `0.0` / `1.0` tail
/// limits; `NaN` `x` or non-finite `mean` returns a validation error.
///
/// # Arguments
///
/// * `x` - Point at which to evaluate the normal CDF (`±∞` accepted, `NaN` rejected).
/// * `mean` - Finite mean of the normal distribution, in the same units as `x`.
/// * `std_dev` - Strictly positive finite standard deviation, in the same units as
///   `x` and `mean`; this is not the variance.
///
/// # Errors
///
/// Returns an error if `std_dev` is non-finite or not strictly positive, `mean`
/// is non-finite, or `x` is `NaN`.
pub fn norm_cdf_with_params(x: f64, mean: f64, std_dev: f64) -> crate::Result<f64> {
    let z = standardize_normal(x, mean, std_dev)?;
    Ok(norm_cdf_unchecked(z))
}

/// General normal probability density function.
///
/// Computes the PDF of `N(mean, std_dev^2)` by standardizing into the standard
/// normal and applying the Jacobian scaling factor:
/// `φ((x - mean) / std_dev) / std_dev`.
///
/// `std_dev` is the standard deviation in the same units as `x` and `mean`,
/// not the variance. Infinite `x` values return `0.0`; `NaN` `x`, non-finite
/// `mean`, or invalid scale returns a validation error.
///
/// # Arguments
///
/// * `x` - Point at which to evaluate the normal density (`±∞` accepted, `NaN` rejected).
/// * `mean` - Finite mean of the normal distribution, in the same units as `x`.
/// * `std_dev` - Strictly positive finite standard deviation, in the same units as
///   `x` and `mean`; this is not the variance.
///
/// # Errors
///
/// Returns a validation error if `std_dev` is non-finite or not strictly
/// positive, `mean` is non-finite, or `x` is NaN. Density overflow returns a
/// computation error.
pub fn norm_pdf_with_params(x: f64, mean: f64, std_dev: f64) -> crate::Result<f64> {
    let z = standardize_normal(x, mean, std_dev)?;
    if !z.is_finite() {
        return Ok(0.0);
    }
    let standard_density = norm_pdf_unchecked(z);
    let direct = standard_density / std_dev;
    if standard_density.is_normal() && direct.is_normal() {
        return Ok(direct);
    }
    let log_density = -HALF_LN_2PI - elementary::log(std_dev) - 0.5 * z * z;
    let density = elementary::exp(log_density);
    if density.is_finite() {
        Ok(density)
    } else {
        Err(crate::Error::Internal(
            "normal density overflowed finite f64 range".to_string(),
        ))
    }
}

/// Acklam (2000) rational approximation to Φ⁻¹(p) for `p` in `(0, 0.5]`.
///
/// Achieves relative error `< 1.15e-9` across the normal probability range,
/// providing a seed for one cubic-convergent Halley refinement step.
#[inline]
fn acklam_lower_norm_inv(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_69e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];

    if p >= 0.024_25 {
        let q = p - 0.5;
        let r = q * q;
        let num = ((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5];
        let den = ((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0;
        (num * q) / den
    } else {
        let q = (-2.0 * log_lower_probability(p)).sqrt();
        let num = ((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5];
        let den = (((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0;
        num / den
    }
}

/// Asymptotic expansion for `erfcx(x) = exp(x^2) * erfc(x)` for large `x >= 25`.
#[inline]
fn erfcx_asymptotic(x: f64) -> f64 {
    let inv_2x2 = 0.5 / (x * x);
    let mut term = 1.0_f64;
    let mut sum = 1.0_f64;
    for k in 1..20_u32 {
        let next = -term * f64::from(2 * k - 1) * inv_2x2;
        if next.abs() >= term.abs() {
            break;
        }
        sum += next;
        if next.abs() <= f64::EPSILON * sum.abs() {
            break;
        }
        term = next;
    }
    sum / (SQRT_PI * x)
}

/// Solve `erf(x) = y` for `|y| <= 0.5` with `<= 2 ULP` accuracy.
#[inline]
fn erf_inv_central(y: f64) -> f64 {
    let abs_y = y.abs();
    if abs_y <= 1e-8 {
        return SQRT_PI_OVER_2 * y;
    }
    let mut x = -acklam_lower_norm_inv(0.5 * (1.0 - abs_y)) * FRAC_1_SQRT_2;
    let u = (libm::erf(x) - abs_y) * SQRT_PI_OVER_2 * elementary::exp(x * x);
    x -= u / (1.0 + x * u);
    x.copysign(y)
}

/// Solve `erfc(x) = q` for `0 < q < 0.5` with `<= 2 ULP` accuracy,
/// including extreme subnormal tails down to `f64::from_bits(1)`.
#[inline]
fn erfc_inv_tail(q: f64) -> f64 {
    if q >= 1e-290 {
        let mut x = -acklam_lower_norm_inv(0.5 * q) * FRAC_1_SQRT_2;
        let u = (libm::erfc(x) - q) * SQRT_PI_OVER_2 / elementary::exp(-x * x);
        x += u / (1.0 - x * u);
        x
    } else {
        let ln_q = elementary::log(q);
        let w = -ln_q;
        let mut x = (w - 0.5 * elementary::log(PI * w)).sqrt();
        for _ in 0..3 {
            let ex = erfcx_asymptotic(x);
            let g = (-x).mul_add(x, -ln_q) + elementary::log(ex);
            let dx = g * SQRT_PI_OVER_2 * ex;
            x += dx;
            if dx.abs() <= f64::EPSILON * x {
                break;
            }
        }
        x
    }
}

/// Inverse error function `erf⁻¹(y)`.
///
/// Computes the real value `x` such that `erf(x) = y` for `y` in `[-1, 1]`.
///
/// # Arguments
///
/// * `y` - Error-function value in `[-1.0, 1.0]`. Exact endpoints map to
///   `±∞`; `0.0` maps to `0.0`.
///
/// # Returns
///
/// Real value `x` such that `erf(x) = y`, accurate to `<= 2 ULP` across the
/// full finite domain.
///
/// # Errors
///
/// Returns `Error::Validation` if `y` is `NaN` or outside `[-1.0, 1.0]`.
/// Returns `Error::Internal` if an interior value cannot be resolved in the
/// finite `f64` range.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::{erf, erf_inv};
///
/// assert_eq!(erf_inv(0.0)?, 0.0);
/// assert_eq!(erf_inv(1.0)?, f64::INFINITY);
/// assert_eq!(erf_inv(-1.0)?, f64::NEG_INFINITY);
/// let x = erf_inv(0.5)?;
/// assert!((erf(x)? - 0.5).abs() < 1e-15);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn erf_inv(y: f64) -> crate::Result<f64> {
    if !(-1.0..=1.0).contains(&y) {
        return Err(crate::Error::Validation(format!(
            "erf_inv requires argument in [-1, 1], got {y}"
        )));
    }
    if y == 0.0 {
        return Ok(0.0);
    }
    if y.to_bits() == 1.0_f64.to_bits() {
        return Ok(f64::INFINITY);
    }
    if y.to_bits() == (-1.0_f64).to_bits() {
        return Ok(f64::NEG_INFINITY);
    }
    let abs_y = y.abs();
    let x = if abs_y <= 0.5 {
        erf_inv_central(y)
    } else {
        erfc_inv_tail(1.0 - abs_y).copysign(y)
    };
    if !x.is_finite() || x == 0.0 {
        return Err(crate::Error::Internal(
            "erf_inv cannot be resolved in the finite output range".into(),
        ));
    }
    Ok(x)
}

/// Inverse complementary error function `erfc⁻¹(p)`.
///
/// Computes the real value `x` such that `erfc(x) = p` for `p` in `[0, 2]`.
/// Preserves precision in the upper tail `p -> 0` where `1 - p` would lose
/// significant bits.
///
/// # Arguments
///
/// * `p` - Complementary error-function value in `[0.0, 2.0]`. Exact
///   endpoints map to `+∞` (`p == 0.0`) and `-∞` (`p == 2.0`); `1.0` maps to
///   `0.0`.
///
/// # Returns
///
/// Real value `x` such that `erfc(x) = p`, accurate to `<= 2 ULP` across the
/// full representable domain (including subnormal tails down to `5e-324`).
///
/// # Errors
///
/// Returns `Error::Validation` if `p` is `NaN` or outside `[0.0, 2.0]`.
/// Returns `Error::Internal` if an interior value cannot be resolved in the
/// finite `f64` range.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::{erf, erfc_inv};
///
/// assert_eq!(erfc_inv(1.0)?, 0.0);
/// assert_eq!(erfc_inv(0.0)?, f64::INFINITY);
/// assert_eq!(erfc_inv(2.0)?, f64::NEG_INFINITY);
/// let x = erfc_inv(0.25)?;
/// assert!(((1.0 - erf(x)?) - 0.25).abs() < 1e-15);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn erfc_inv(p: f64) -> crate::Result<f64> {
    if !(0.0..=2.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "erfc_inv requires argument in [0, 2], got {p}"
        )));
    }
    if p == 0.0 {
        return Ok(f64::INFINITY);
    }
    if p.to_bits() == 2.0_f64.to_bits() {
        return Ok(f64::NEG_INFINITY);
    }
    if p.to_bits() == 1.0_f64.to_bits() {
        return Ok(0.0);
    }
    let x = if p < 0.5 {
        erfc_inv_tail(p)
    } else if p <= 1.5 {
        erf_inv_central(1.0 - p)
    } else {
        -erfc_inv_tail(2.0 - p)
    };
    if !x.is_finite() || x == 0.0 {
        return Err(crate::Error::Internal(
            "erfc_inv cannot be resolved in the finite output range".into(),
        ));
    }
    Ok(x)
}

/// Inverse standard normal cumulative distribution function.
///
/// Computes the inverse of the standard normal CDF, returning the value x
/// such that Φ(x) = p. This function is particularly critical for:
/// - Base correlation calibration where tail behavior impacts conditional default probabilities
/// - Value-at-Risk calculations
/// - Implied volatility solving
///
/// # Arguments
/// * `p` - Probability in `[0, 1]`
///
/// # Returns
/// x such that Φ(x) = p
///
/// # Domain-edge convention
///
/// Exact boundary probabilities map to signed infinity, while strictly
/// out-of-domain inputs return a validation error:
/// - `p == 0.0` → `f64::NEG_INFINITY`
/// - `p == 1.0` → `f64::INFINITY`
/// - `p < 0.0`, `p > 1.0`, or `p.is_nan()` → validation error
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::{standard_normal_inv_cdf, norm_cdf};
///
/// // Inverse of median should be zero
/// assert!((standard_normal_inv_cdf(0.5).expect("valid probability") - 0.0).abs() < 1e-6);
///
/// // Round-trip test
/// let x = standard_normal_inv_cdf(0.84).expect("valid probability");
/// let p_back = norm_cdf(x).expect("valid variate");
/// assert!((p_back - 0.84).abs() < 1e-6);
///
/// // Exact domain edges map to ±∞; out-of-domain inputs return errors
/// assert_eq!(standard_normal_inv_cdf(0.0).expect("valid probability"), f64::NEG_INFINITY);
/// assert_eq!(standard_normal_inv_cdf(1.0).expect("valid probability"), f64::INFINITY);
/// assert!(standard_normal_inv_cdf(-0.1).is_err());
/// assert!(standard_normal_inv_cdf(f64::NAN).is_err());
/// ```
///
/// # Implementation
///
/// Evaluates `±√2 · erfc⁻¹(2·min(p, 1-p))` in the tails and
/// `√2 · erf⁻¹(2p - 1)` on `[0.25, 0.75]` using Acklam's rational seed with
/// Halley refinement against `libm::erf` / `libm::erfc` (and asymptotic
/// log-`erfcx` refinement below `1e-290`), delivering `<= 2 ULP` quantile
/// accuracy across the full IEEE-754 double-precision domain.
///
/// # Errors
///
/// Returns `Error::Validation` if `p` is `NaN` or outside `[0, 1]`. Returns
/// `Error::Internal` if an interior probability cannot be resolved in the
/// finite `f64` range.
#[inline]
pub fn standard_normal_inv_cdf(p: f64) -> crate::Result<f64> {
    if !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "normal quantile requires probability in [0, 1], got {p}"
        )));
    }
    if p == 0.0 {
        return Ok(f64::NEG_INFINITY);
    }
    if p.to_bits() == 1.0_f64.to_bits() {
        return Ok(f64::INFINITY);
    }
    if p.to_bits() == 0.5_f64.to_bits() {
        return Ok(0.0);
    }
    let quantile = if p < 0.25 {
        -SQRT_2 * erfc_inv_tail(2.0 * p)
    } else if p <= 0.75 {
        SQRT_2 * erf_inv_central(2.0 * p - 1.0)
    } else {
        SQRT_2 * erfc_inv_tail(2.0 * (1.0 - p))
    };
    if !quantile.is_finite() || quantile == 0.0 {
        return Err(crate::Error::Internal(
            "normal quantile cannot be resolved in the finite output range".into(),
        ));
    }
    Ok(quantile)
}

#[cfg(test)]
mod tests {
    #[test]
    fn gaussian_tail_seed_logarithms() {
        // Independent 100- and 170-digit natural logs of the exact binary64
        // marginal and its neighbors in the 125-name tranche control.
        for (probability, expected) in [
            (0x3f89_d67d_0528_daff, 0xc011_7db9_b33f_ba49),
            (0x3f89_d67d_0528_db00, 0xc011_7db9_b33f_ba49),
            (0x3f89_d67d_0528_db01, 0xc011_7db9_b33f_ba48),
        ] {
            assert_eq!(
                super::log_lower_probability(f64::from_bits(probability)).to_bits(),
                expected
            );
        }
    }
}
