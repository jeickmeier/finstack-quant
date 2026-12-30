//! Portable binary64 primitives for calculations shared by native and wasm32.
//!
//! These approximate elementary functions follow the locked Rust `libm`
//! algorithms. Callers requiring correctly rounded growth use [super::growth].
//! Keep square roots and explicitly fused multiply-adds as Rust intrinsics.

/// Rounded difference between exact ln(2) and the binary64 constant `LN_2`.
pub(super) const LN_2_TAIL: f64 = 2.319_046_813_846_299_6e-17;

/// Natural logarithm of one plus a change, preserving small changes and signed zero.
///
/// # Arguments
/// * `x` - Relative change above −1. Returns negative infinity at −1 and NaN below it.
#[inline]
#[must_use]
pub fn log1p(x: f64) -> f64 {
    libm::log1p(x)
}

/// Natural exponential minus one, preserving small increments and signed zero.
///
/// # Arguments
/// * `x` - Logarithmic increment. Large negative values saturate at −1 and overflow yields positive infinity.
#[inline]
#[must_use]
pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}

/// Natural logarithm of a positive number.
///
/// # Arguments
/// * `x` - Positive scale or ratio. Either zero returns negative infinity and negative values return NaN.
#[inline]
#[must_use]
pub fn log(x: f64) -> f64 {
    libm::log(x)
}

/// Natural exponential with gradual underflow.
///
/// # Arguments
/// * `x` - Real exponent. Out-of-range results round to positive zero or positive infinity.
#[inline]
#[must_use]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

/// Real power using the same range reduction on native and wasm32.
///
/// # Arguments
/// * `x` - Real base. A negative finite nonzero base requires an integral finite exponent for a real finite result.
/// * `y` - Real exponent. Either zero returns one, including for a NaN base.
#[inline]
#[must_use]
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// Integral power without forming a potentially overflowing positive power first.
///
/// # Arguments
/// * `x` - Real base. Negative signs are retained for odd exponents, including for negative zero.
/// * `n` - Signed exponent, represented exactly by binary64 over the entire i32 range.
#[inline]
#[must_use]
pub fn powi(x: f64, n: i32) -> f64 {
    pow(x, f64::from(n))
}

/// Euclidean length with scaling to protect both intermediate squares.
///
/// # Arguments
/// * `x` - First signed component. An infinite component takes precedence over NaN.
/// * `y` - Second signed component in the same units as `x`.
#[inline]
#[must_use]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

/// Common logarithm of a positive number.
///
/// # Arguments
/// * `x` - Positive scale or ratio. Either zero returns negative infinity and negative values return NaN.
#[inline]
#[must_use]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// Cube root using the same implementation on native and wasm32.
///
/// # Arguments
/// * `x` - Real input; preserves sign, signed zero, and infinities.
#[inline]
#[must_use]
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}

/// Hyperbolic sine using the same implementation on native and wasm32.
///
/// # Arguments
/// * `x` - Real input; preserves signed zero and small-argument accuracy.
#[inline]
#[must_use]
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}

/// Hyperbolic tangent using the same implementation on native and wasm32.
///
/// # Arguments
/// * `x` - Real input; saturates smoothly to `±1.0` for large magnitudes.
#[inline]
#[must_use]
pub fn tanh(x: f64) -> f64 {
    libm::tanh(x)
}
/// Sine using the portable binary64 implementation.
///
/// # Arguments
/// * `x` - Finite angle in radians.
#[inline]
#[must_use]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Cosine using the portable binary64 implementation.
///
/// # Arguments
/// * `x` - Finite angle in radians.
#[inline]
#[must_use]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// Inverse sine in radians using the portable binary64 implementation.
///
/// # Arguments
/// * `x` - Dimensionless sine in the closed interval from −1 to 1. Returns NaN outside it.
#[inline]
#[must_use]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}

/// Signed angle of a Cartesian vector from the positive horizontal axis, in radians.
///
/// # Arguments
/// * `y` - Vertical component, in the same units as the horizontal component.
/// * `x` - Horizontal component. Its sign selects the quadrant in the range −π through π.
#[inline]
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
