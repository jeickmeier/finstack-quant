//! Matrix exponentiation: P(t) = exp(Q · t).
//!
//! Implements the scaling-and-squaring method with \[13/13\] Padé approximation
//! as described in Higham (2005). For small matrices (N ≤ 20, i.e. all credit
//! rating scales), this method is both fast and highly accurate.
//!
//! # Algorithm
//!
//! Given a generator matrix Q and time horizon t:
//!
//! 1. Form A = Q · t.
//! 2. Choose scaling factor s = max(0, ⌈log₂(‖A‖₁ / θ₁₃)⌉) where θ₁₃ = 5.371920…
//! 3. Compute the \[13/13\] Padé approximant r₁₃(A / 2^s) ≈ exp(A / 2^s).
//! 4. Square s times: P = r₁₃(A / 2^s)^{2^s}.
//! 5. Measure row corrections and reject changes above the absolute L1 budget.
//!
//! # References
//!
//! - Higham, N. J. (2005). "The Scaling and Squaring Method for the Matrix
//!   Exponential Revisited." *SIAM Journal on Matrix Analysis and Applications*,
//!   26(4), 1179-1193. `docs/REFERENCES.md#higham-accuracy-and-stability`
//! - Moler, C., & Van Loan, C. (2003). "Nineteen Dubious Ways to Compute the
//!   Exponential of a Matrix, Twenty-Five Years Later." *SIAM Review*, 45(1), 3-49.

use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

use super::{generator::GeneratorMatrix, matrix::TransitionMatrix};

/// Compute P(t) = exp(Q · t) using the default algorithm.
///
/// For matrices up to 20×20 (all standard rating scales), uses the \[13/13\]
/// Padé scaling-and-squaring method. The result is a validated [`TransitionMatrix`].
///
/// # Errors
///
/// Returns a validation error if `t < 0` or a computation error if matrix
/// inversion fails.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::migration::{RatingScale, GeneratorMatrix, project};
///
/// // 2-state generator: AAA→D at rate 0.1
/// let scale = RatingScale::custom(vec!["AAA".to_string(), "D".to_string()], Some("D"))
///     .expect("valid scale");
/// let generator = GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0])
///     .expect("valid generator");
///
/// // 1-year projection
/// let p1 = project(&generator, 1.0).expect("valid projection");
/// assert!(p1.probability("AAA", "D").unwrap() > 0.0);
/// ```
///
/// # Arguments
///
/// * `generator` - Valid continuous-time rating-transition generator whose
///   scale determines the output state ordering.
/// * `t` - Nonnegative projection horizon in years used in `exp(Q * t)`.
pub fn project(generator: &GeneratorMatrix, t: f64) -> Result<TransitionMatrix> {
    if !t.is_finite() || t < 0.0 {
        return Err(Error::Validation(format!(
            "horizon must be nonnegative, got {t}"
        )));
    }
    let n = generator.n_states();
    let result = if t == 0.0 || generator.data.iter().all(|&rate| rate == 0.0) {
        DMatrix::identity(n, n)
    } else {
        let a = generator.data.scale(t);
        check_scaled(&generator.data, &a)?;
        pade_expm(&a)?
    };
    TransitionMatrix::computed(generator.scale.clone(), result, t, |i| {
        generator.data[(i, i)] == 0.0
    })
}

fn check_scaled(raw: &DMatrix<f64>, scaled: &DMatrix<f64>) -> Result<()> {
    if raw
        .iter()
        .zip(scaled.iter())
        .any(|(&x, &y)| !y.is_finite() || (x != 0.0 && y == 0.0))
    {
        return Err(Error::Computation(
            "migration scaling lost an intensity".into(),
        ));
    }
    Ok(())
}

// Padé [13/13] scaling-and-squaring

/// Pade [13/13] threshold from Higham (2005), Table 1.
const THETA_13: f64 = 5.371_920_351_148_152;

/// Padé [13/13] numerator/denominator coefficients.
///
/// `b[k]` is the coefficient of `A^k` in the Padé numerator p(A).
/// The denominator uses `(-1)^k b[k]`.
///
/// Source: Higham (2005), Table 1.
#[rustfmt::skip]
const PADE_COEFF: [f64; 14] = [
    64_764_752_532_480_000.0,
    32_382_376_266_240_000.0,
     7_771_770_303_897_600.0,
     1_187_353_796_428_800.0,
       129_060_195_264_000.0,
        10_559_470_521_600.0,
           670_442_572_800.0,
            33_522_128_640.0,
             1_323_241_920.0,
                40_840_800.0,
                   960_960.0,
                    16_380.0,
                       182.0,
                         1.0,
];

/// Compute exp(A) via Padé \[13/13\] scaling and squaring.
///
fn pade_expm(a: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    let n = a.nrows();
    let mut norm = one_norm(a)?;
    let mut s = 0;
    while norm > THETA_13 {
        if s == 64 {
            return Err(Error::Computation(
                "migration exponential exceeds 64 halvings".into(),
            ));
        }
        norm *= 0.5;
        s += 1;
    }
    let a_scaled = a.scale(2.0_f64.powi(-s));
    check_scaled(a, &a_scaled)?;

    let identity = DMatrix::identity(n, n);
    let a2 = &a_scaled * &a_scaled;
    let a4 = &a2 * &a2;
    let a6 = &a2 * &a4;

    let b = &PADE_COEFF;

    // U = A_scaled * (A6*(b13*A6 + b11*A4 + b9*A2) + b7*A6 + b5*A4 + b3*A2 + b1*I)
    let u_inner = &a6 * (b[13] * &a6 + b[11] * &a4 + b[9] * &a2)
        + b[7] * &a6
        + b[5] * &a4
        + b[3] * &a2
        + b[1] * &identity;
    let u = &a_scaled * u_inner;

    // V = A6*(b12*A6 + b10*A4 + b8*A2) + b6*A6 + b4*A4 + b2*A2 + b0*I
    let v = &a6 * (b[12] * &a6 + b[10] * &a4 + b[8] * &a2)
        + b[6] * &a6
        + b[4] * &a4
        + b[2] * &a2
        + b[0] * &identity;

    // Padé approximant: r = (V - U)^{-1} (V + U)
    let p = &v + &u;
    let q = &v - &u;

    let r = q.clone().lu().solve(&p).ok_or_else(|| {
        Error::Computation(
            "matrix is singular or numerically degenerate; cannot compute inverse".to_string(),
        )
    })?;

    let residual = one_norm(&(&q * &r - &p))?;
    let scale = one_norm(&q)?.mul_add(one_norm(&r)?, one_norm(&p)?);
    if !scale.is_finite() || scale <= 0.0 || residual / scale > 1e-12 {
        return Err(Error::Computation(
            "migration Padé solve failed its residual bound".into(),
        ));
    }
    // Squaring: r = r^{2^s}
    let mut result = r;
    for _ in 0..s {
        result = &result * &result;
        if !result.iter().all(|entry| entry.is_finite()) {
            return Err(Error::Computation("nonfinite migration squaring".into()));
        }
    }

    Ok(result)
}

/// Maximum absolute column sum.
fn one_norm(m: &DMatrix<f64>) -> Result<f64> {
    m.column_iter().try_fold(0.0_f64, |norm, col| {
        Ok(norm.max(finstack_quant_core::math::summation::neumaier_sum(
            col.iter().map(|x| x.abs()),
        )?))
    })
}
