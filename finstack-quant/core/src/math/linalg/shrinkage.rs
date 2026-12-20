//! Scaled-identity Ledoit–Wolf covariance estimator.

use super::square_len;
use crate::math::scaled::ScaledFloat;
use crate::math::stats::{MAX_EXACT_COUNT, frexp_exp, ldexp};
use crate::math::summation::NeumaierAccumulator;
use crate::{Error, Result};

/// Two-term expansions retain the leading rounding residual when a Frobenius
/// energy is subtracted from a nearly equal competing energy at the cap.
#[derive(Clone, Copy, Default)]
struct Pair {
    hi: f64,
    lo: f64,
}

impl Pair {
    fn sum(a: f64, b: f64) -> Self {
        let hi = a + b;
        let z = hi - a;
        Self {
            hi,
            lo: (a - (hi - z)) + (b - z),
        }
    }

    fn product(a: f64, b: f64) -> Self {
        let hi = a * b;
        Self {
            hi,
            lo: a.mul_add(b, -hi),
        }
    }

    fn sub(self, rhs: Self) -> Self {
        let d = Self::sum(self.hi, -rhs.hi);
        Self::sum(d.hi, d.lo + (self.lo - rhs.lo))
    }

    fn scaled(self, exponent: i32) -> Self {
        Self {
            hi: ldexp(self.hi, exponent),
            lo: ldexp(self.lo, exponent),
        }
    }

    fn divided_by(self, value: f64) -> Self {
        let q = self.hi / value;
        Self::sum(q, ((-q).mul_add(value, self.hi) + self.lo) / value)
    }

    fn from_acc(acc: NeumaierAccumulator) -> Self {
        let (hi, lo) = acc.sum_and_compensation();
        Self::sum(hi, lo)
    }
}

/// Compensated sum of squares in units of 2^(2*exponent).
#[derive(Default)]
struct ScaledSquares {
    exponent: Option<i32>,
    sum: NeumaierAccumulator,
}

impl ScaledSquares {
    fn add(&mut self, value: Pair, units: i32, multiplicity: f64) -> Result<()> {
        if value.hi == 0.0 {
            return Ok(());
        }
        let exponent = units + frexp_exp(value.hi);
        let previous = *self.exponent.get_or_insert(exponent);
        if exponent > previous {
            let rescaled = Pair::from_acc(self.sum).scaled(2 * (previous - exponent));
            self.sum = NeumaierAccumulator::new();
            self.sum.add(rescaled.hi)?;
            self.sum.add(rescaled.lo)?;
            self.exponent = Some(exponent);
        }
        let v = value.scaled(units - exponent.max(previous));
        let sq = Pair::product(v.hi, v.hi);
        self.sum.add(multiplicity * sq.hi)?;
        self.sum.add(multiplicity * (sq.lo + 2.0 * v.hi * v.lo))
    }
}

/// Compare B²/T² and D² in common exponent units, preserving a small complement.
fn weights(b: ScaledSquares, d: ScaledSquares, rows: f64) -> Result<(f64, f64)> {
    let (Some(be), Some(de)) = (b.exponent, d.exponent) else {
        // An isotropic sample or identical row outer products yields the sample.
        return Ok((0.0, 1.0));
    };
    let b2 = Pair::from_acc(b.sum).divided_by(rows).divided_by(rows);
    let d2 = Pair::from_acc(d.sum);
    let shift = 2 * (be - de);
    let power_gap = frexp_exp(b2.hi) + shift - frexp_exp(d2.hi);
    if power_gap > 1 {
        return Ok((1.0, 0.0));
    }
    let ratio = ldexp(b2.hi / d2.hi, shift);
    if ratio == 0.0 {
        return Err(Error::Internal(
            "positive shrinkage intensity underflowed".into(),
        ));
    }
    if power_gap < -1 {
        return Ok((ratio, 1.0 - ratio));
    }
    let difference = d2.sub(b2.scaled(shift)).hi;
    if difference <= 0.0 {
        return Ok((1.0, 0.0));
    }
    let sample = difference / d2.hi;
    Ok((if ratio >= 0.5 { 1.0 - sample } else { ratio }, sample))
}

/// Result of Ledoit-Wolf covariance shrinkage.
///
/// See [`ledoit_wolf_shrinkage`].
#[derive(Debug, Clone, PartialEq)]
pub struct LedoitWolfResult {
    /// Row-major `n × n` shrunk covariance matrix `Σ* = δ*·μ·I + (1 − δ*)·S`.
    pub covariance: Vec<f64>,
    /// Estimated shrinkage intensity `δ* ∈ [0, 1]`.
    pub shrinkage: f64,
}

struct CenteredGram {
    n: usize,
    t: usize,
    exponents: Vec<i32>,
    /// Row-major `n × n` matrix of compensated sums Σ (x̃_i * x̃_j) in units of `2^(e_i + e_j)`.
    sums: Vec<Pair>,
    b: ScaledSquares,
}

fn validate_panel(observations: &[f64], t: usize, n: usize, label: &str) -> Result<()> {
    if n == 0 {
        return Err(Error::Validation(format!("{label}: n must be >= 1")));
    }
    if t < 2 {
        return Err(Error::Validation(format!(
            "{label}: need at least 2 observations, got {t}"
        )));
    }
    if t.checked_mul(n) != Some(observations.len()) {
        return Err(Error::Validation(format!(
            "{label}: {} observations do not form a {t}x{n} panel",
            observations.len()
        )));
    }
    if square_len(n).is_none() {
        return Err(Error::Validation(format!(
            "{label}: a {n}x{n} covariance matrix does not fit in memory"
        )));
    }
    if let Some(bad) = observations.iter().find(|v| !v.is_finite()) {
        return Err(Error::Validation(format!(
            "{label}: non-finite observation {bad}"
        )));
    }
    if t > MAX_EXACT_COUNT || n > MAX_EXACT_COUNT {
        return Err(Error::Validation(format!(
            "{label}: panel dimension exceeds exact count limit"
        )));
    }
    Ok(())
}

fn centered_gram(
    observations: &[f64],
    t: usize,
    n: usize,
    compute_shrinkage_b: bool,
    label: &str,
) -> Result<CenteredGram> {
    validate_panel(observations, t, n, label)?;
    let tf = t as f64;
    let mut col_lo = vec![f64::INFINITY; n];
    let mut col_hi = vec![f64::NEG_INFINITY; n];
    let mut x_cols = Vec::new();
    x_cols
        .try_reserve_exact(observations.len())
        .map_err(|_| Error::Validation(format!("{label}: panel exceeds available storage")))?;
    x_cols.resize(observations.len(), 0.0);
    for (row_idx, row) in observations.chunks_exact(n).enumerate() {
        for (col, &v) in row.iter().enumerate() {
            if v < col_lo[col] {
                col_lo[col] = v;
            }
            if v > col_hi[col] {
                col_hi[col] = v;
            }
            x_cols[col * t + row_idx] = v;
        }
    }

    let mut exponents = vec![0; n];
    for (col, column_exp) in exponents.iter_mut().enumerate() {
        let lo = col_lo[col];
        let hi = col_hi[col];
        let col_slice = &mut x_cols[col * t..(col + 1) * t];
        let origin = 0.0_f64.clamp(lo, hi);
        let spread = (lo - origin).abs().max((hi - origin).abs());
        if spread == 0.0 {
            col_slice.fill(0.0);
            continue;
        }
        let exp = frexp_exp(spread);
        *column_exp = exp;
        let inv_scale = crate::math::stats::pow2_normal(-exp);
        let mut sum_acc = NeumaierAccumulator::new();
        for slot in col_slice.iter_mut() {
            let shifted = match inv_scale {
                Some(inv) => {
                    let diff = *slot - origin;
                    let y = diff * inv;
                    if y == 0.0 && diff != 0.0 { 0.0 } else { y }
                }
                None => ldexp(*slot - origin, -exp),
            };
            *slot = shifted;
            sum_acc.add(shifted)?;
        }
        let center = sum_acc.get_total()? / tf;
        for slot in col_slice.iter_mut() {
            *slot -= center;
        }
    }

    let mut sums = Vec::new();
    sums.try_reserve_exact(n * n)
        .map_err(|_| Error::Validation(format!("{label}: covariance exceeds available storage")))?;
    sums.resize(n * n, Pair::default());
    let mut prod_buf = Vec::new();
    if compute_shrinkage_b {
        prod_buf.try_reserve_exact(t).map_err(|_| {
            Error::Validation(format!("{label}: scratch exceeds available storage"))
        })?;
        prod_buf.resize(t, Pair::default());
    }

    let mut b = ScaledSquares::default();
    for i in 0..n {
        let col_i = &x_cols[i * t..(i + 1) * t];
        for j in i..n {
            let col_j = &x_cols[j * t..(j + 1) * t];
            let mut sum = NeumaierAccumulator::new();
            if compute_shrinkage_b {
                for ((slot, &xi), &xj) in prod_buf.iter_mut().zip(col_i).zip(col_j) {
                    let product = Pair::product(xi, xj);
                    *slot = product;
                    sum.add(product.hi)?;
                    sum.add(product.lo)?;
                }
            } else {
                for (&xi, &xj) in col_i.iter().zip(col_j) {
                    let product = Pair::product(xi, xj);
                    sum.add(product.hi)?;
                    sum.add(product.lo)?;
                }
            }
            let total = Pair::from_acc(sum);
            sums[i * n + j] = total;
            sums[j * n + i] = total;
            if compute_shrinkage_b {
                let mean = total.divided_by(tf);
                let multiplicity = if i == j { 1.0 } else { 2.0 };
                let pair_exp = exponents[i] + exponents[j];
                for &prod in &prod_buf {
                    let deviation = prod.sub(mean);
                    b.add(deviation, pair_exp, multiplicity)?;
                }
            }
        }
    }

    Ok(CenteredGram {
        n,
        t,
        exponents,
        sums,
        b,
    })
}

fn materialize_covariance(gram: &CenteredGram, denom: f64, label: &str) -> Result<Vec<f64>> {
    let n = gram.n;
    let mut covariance = Vec::new();
    covariance
        .try_reserve_exact(n * n)
        .map_err(|_| Error::Validation(format!("{label}: covariance exceeds available storage")))?;
    covariance.resize(n * n, 0.0);

    for i in 0..n {
        for j in i..n {
            let sum = gram.sums[i * n + j];
            if sum.hi == 0.0 {
                continue;
            }
            let pair_exp = gram.exponents[i] + gram.exponents[j];
            let mean = sum.divided_by(denom);
            let value = ldexp(mean.hi, pair_exp);
            if !value.is_finite() || (value == 0.0 && mean.hi != 0.0) {
                return Err(Error::Internal(format!(
                    "{label}: covariance entry outside representable binary64 range"
                )));
            }
            covariance[i * n + j] = value;
            covariance[j * n + i] = value;
        }
    }
    Ok(covariance)
}

fn finish_ledoit_wolf(gram: CenteredGram, multiplier: f64) -> Result<LedoitWolfResult> {
    let n = gram.n;
    let tf = gram.t as f64;
    let s: Vec<Pair> = gram.sums.iter().map(|sum| sum.divided_by(tf)).collect();

    let mut covariance = Vec::new();
    covariance.try_reserve_exact(n * n).map_err(|_| {
        Error::Validation("Ledoit-Wolf covariance exceeds available storage".into())
    })?;
    covariance.resize(n * n, 0.0);
    let Some(mu_exp) = (0..n)
        .filter(|&i| s[i * n + i].hi > 0.0)
        .map(|i| 2 * gram.exponents[i] + frexp_exp(s[i * n + i].hi))
        .max()
    else {
        return Ok(LedoitWolfResult {
            covariance,
            shrinkage: 0.0,
        });
    };
    let diagonal = |i: usize| s[i * n + i].scaled(2 * gram.exponents[i] - mu_exp);
    let mut trace = NeumaierAccumulator::new();
    for i in 0..n {
        let var = diagonal(i);
        trace.add(var.hi)?;
        trace.add(var.lo)?;
    }
    let mu = Pair::from_acc(trace).divided_by(n as f64);
    let mut d = ScaledSquares::default();
    for i in 0..n {
        d.add(diagonal(i).sub(mu), mu_exp, 1.0)?;
        for j in 0..i {
            d.add(s[i * n + j], gram.exponents[i] + gram.exponents[j], 2.0)?;
        }
    }
    let (shrinkage, sample_weight) = weights(gram.b, d, tf)?;
    // The target contributes only to the diagonal. Keep both positive
    // contributions scaled until after addition and conversion to output
    // units. Each contribution alone can be below the subnormal floor.
    let target = ScaledFloat::normalize(mu.hi, mu_exp).mul_scaled(ScaledFloat::new(shrinkage));
    let sample_weight = ScaledFloat::new(sample_weight);
    let multiplier = ScaledFloat::new(multiplier);
    for i in 0..n {
        for j in i..n {
            let exp = gram.exponents[i] + gram.exponents[j];
            let mut entry = ScaledFloat::normalize(s[i * n + j].hi, exp).mul_scaled(sample_weight);
            if i == j {
                entry = entry.add_scaled(target);
            }
            let value = entry.mul_scaled(multiplier).checked_value()?;
            covariance[i * n + j] = value;
            covariance[j * n + i] = value;
        }
    }
    Ok(LedoitWolfResult {
        covariance,
        shrinkage,
    })
}

/// Sample covariance matrix `XᵀX / (t - ddof)` using shifted power-of-two scaling
/// and compensated product summation.
///
/// # Arguments
///
/// * `observations` - Row-major `t × n` panel of finite observations.
/// * `t` - Observation count (`t >= 2`).
/// * `n` - Variable count (`n >= 1`).
/// * `ddof` - Delta degrees of freedom (`0` for MLE/population `1/t`, `1` for unbiased `1/(t - 1)`), must satisfy `ddof < t`.
///
/// # Errors
///
/// Returns [`Error::Validation`] if dimensions are invalid, `ddof >= t`, any observation is
/// non-finite, or buffer allocation exceeds storage limits; returns [`Error::Internal`] if a
/// nonzero covariance entry overflows or underflows binary64.
pub fn sample_covariance_matrix(
    observations: &[f64],
    t: usize,
    n: usize,
    ddof: usize,
) -> Result<Vec<f64>> {
    if ddof >= t {
        return Err(Error::Validation(format!(
            "sample_covariance_matrix: ddof ({ddof}) must be strictly less than observation count ({t})"
        )));
    }
    let gram = centered_gram(observations, t, n, false, "sample_covariance_matrix")?;
    let denom = (t - ddof) as f64;
    materialize_covariance(&gram, denom, "sample_covariance_matrix")
}

/// Compute both the population sample covariance (`1 / t`) and the Ledoit–Wolf (2004)
/// identity-target shrunk covariance in a single centered Gram pass.
///
/// Used when a caller evaluates both unshrunk and shrunk estimators on the same training
/// prefix so centering and `O(t·n²)` outer products are formed once.
///
/// # Arguments
///
/// * `observations` - Row-major `t × n` observation matrix (`t >= 2`, `n >= 1`).
/// * `t` - Number of observations (`t >= 2`).
/// * `n` - Number of variables (`n >= 1`).
///
/// # Errors
///
/// Returns the same validation and numerical range errors as [`ledoit_wolf_shrinkage`] and
/// [`sample_covariance_matrix`].
pub fn sample_and_ledoit_wolf_covariance(
    observations: &[f64],
    t: usize,
    n: usize,
) -> Result<(Vec<f64>, LedoitWolfResult)> {
    let gram = centered_gram(observations, t, n, true, "ledoit_wolf_shrinkage")?;
    let sample = materialize_covariance(&gram, t as f64, "sample_covariance_matrix")?;
    let lw = finish_ledoit_wolf(gram, 1.0)?;
    Ok((sample, lw))
}

/// Ledoit-Wolf (2004) shrinkage of a sample covariance matrix toward a scaled
/// identity target, with the estimated shrinkage intensity.
///
/// Given `t` observations of `n` variables (row-major `observations`, one
/// observation per row), columns are demeaned, the sample covariance
/// `S = XᵀX/T` is formed, and the estimator
///
/// ```text
/// Σ* = δ*·μ·I + (1 − δ*)·S
///
/// μ   = tr(S)/n                       (⟨S, I⟩ under ⟨A,B⟩ = tr(ABᵀ)/n)
/// d²  = ‖S − μI‖²                     (‖A‖² = tr(AAᵀ)/n)
/// b̄²  = (1/T²)·Σ_t ‖x_t x_tᵀ − S‖²
/// b²  = min(b̄², d²)
/// δ*  = b²/d²                          (δ* = 0 when d² = 0, i.e. S = μI)
/// ```
///
/// is returned. `Σ*` is a convex combination of the PSD `S` and the PSD `μI`,
/// hence positive semidefinite in real arithmetic.
/// Separate binary exponents preserve the relative units of the centered columns
/// and keep the Frobenius norm ratio stable under common rescaling.
/// The computation is a deterministic serial fold: identical inputs produce
/// bit-identical outputs. Complexity: O(t·n²) time, O(t·n + n²) space.
///
/// # Arguments
///
/// * `observations` - Row-major `t × n` observation matrix (row = one date)
/// * `t` - Number of observations (rows); must be ≥ 2
/// * `n` - Number of variables (columns); must be ≥ 1
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `t < 2`, `n == 0`, any entry is
/// non-finite, `observations.len() != t * n`, the `n * n` covariance size
/// overflows `usize`. A numerical error is returned if a required result
/// cannot be represented or the intensity cannot be resolved.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::linalg::ledoit_wolf_shrinkage;
///
/// // 4 observations of 2 zero-mean variables (row-major).
/// let x = [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0];
/// let result = ledoit_wolf_shrinkage(&x, 4, 2).unwrap();
/// assert!((result.shrinkage - 17.0 / 18.0).abs() < 1e-14);
/// assert!((result.covariance[1] - (-1.0 / 12.0)).abs() < 1e-13);
/// ```
///
/// # References
///
/// - Ledoit, O., & Wolf, M. (2004). "A well-conditioned estimator for
///   large-dimensional covariance matrices." *Journal of Multivariate
///   Analysis*, 88(2), 365–411. Lemmas 3.2–3.4. `docs/REFERENCES.md#ledoitwolf2004`
pub fn ledoit_wolf_shrinkage(
    observations: &[f64],
    t: usize,
    n: usize,
) -> crate::Result<LedoitWolfResult> {
    ledoit_wolf_shrinkage_with_multiplier(observations, t, n, 1.0)
}

/// Apply a positive multiplier to the final Ledoit–Wolf covariance before
/// restoring its binary exponent. The estimated shrinkage intensity is unchanged.
///
/// # Arguments
///
/// * `observations` - Complete, finite observations in row-major order.
/// * `t` - Number of observations (rows), at least two.
/// * `n` - Number of variables (columns), at least one.
/// * `multiplier` - Positive finite factor converting covariance units, such as
///   the number of observation intervals per year for annualized covariance.
///
/// # Errors
///
/// Rejects invalid inputs, excessive workspace and an unrepresentable result.
pub fn ledoit_wolf_shrinkage_with_multiplier(
    observations: &[f64],
    t: usize,
    n: usize,
    multiplier: f64,
) -> Result<LedoitWolfResult> {
    if !multiplier.is_finite() || multiplier <= 0.0 {
        return Err(Error::Validation(
            "Ledoit-Wolf covariance multiplier must be positive and finite".into(),
        ));
    }
    let gram = centered_gram(observations, t, n, true, "ledoit_wolf_shrinkage")?;
    finish_ledoit_wolf(gram, multiplier)
}
