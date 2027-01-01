//! Single-pass mergeable accumulators for moments and covariance.

use super::numerics::pow2_normal;
use super::{MAX_EXACT_COUNT, frexp_exp, ldexp, normalize_zero};
use crate::math::interp::exact_f64_eq;
use crate::math::scaled::ScaledFloat;
use crate::math::special_functions::student_t_inv_cdf;
use crate::math::summation::two_sum;

/// Precompute `(2^exp, 2^-exp)` when both lie in the normal `f64` range
/// `[-1022, 1022]`; otherwise return `(0.0, 0.0)` so updates take the slow path.
#[inline]
fn scale_cache(exp: i32) -> (f64, f64) {
    if (-1022..=1022).contains(&exp)
        && let (Some(limit), Some(inv)) = (pow2_normal(exp), pow2_normal(-exp))
    {
        return (limit, inv);
    }
    (0.0, 0.0)
}

/// Internal shifted and power-of-two scaled per-axis state shared by
/// [`OnlineStats`] and [`OnlineCovariance`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct AxisState {
    count: usize,
    first: f64,
    is_constant: bool,
    origin: f64,
    exp: i32,
    scale_limit: f64,
    inv_scale: f64,
    mean_s: f64,
    m2_s: f64,
}

impl AxisState {
    /// Advance `self` with finite `x` into a candidate `(next_state, delta_in_new_frame,
    /// delta2_in_new_frame, exp_shift_from_old)` without mutating `self`.
    #[inline]
    fn step_candidate(self, x: f64, next_count: usize) -> (Self, f64, f64, i32) {
        if self.count == 0 {
            let first = normalize_zero(x);
            return (
                Self {
                    count: 1,
                    first,
                    is_constant: true,
                    origin: first,
                    exp: 0,
                    scale_limit: 0.0,
                    inv_scale: 0.0,
                    mean_s: 0.0,
                    m2_s: 0.0,
                },
                0.0,
                0.0,
                0,
            );
        }

        // Fast path: non-constant normal-range observation within current 2^exp frame.
        // Note: `d.abs() < self.scale_limit` is false for NaN, Infinity, or when scale_limit == 0.0.
        if !self.is_constant {
            let d = x - self.origin;
            if d.abs() < self.scale_limit {
                let raw_z = d * self.inv_scale;
                let z = if raw_z == 0.0 && d != 0.0 { 0.0 } else { raw_z };
                let delta = z - self.mean_s;
                let new_mean_s = self.mean_s + delta / (next_count as f64);
                let delta2 = z - new_mean_s;
                let new_m2_s = self.m2_s + delta * delta2;
                let next = Self {
                    count: next_count,
                    mean_s: new_mean_s,
                    m2_s: new_m2_s,
                    ..self
                };
                return (next, delta, delta2, 0);
            }
        }

        self.step_candidate_slow(x, next_count)
    }

    #[cold]
    fn step_candidate_slow(self, x: f64, next_count: usize) -> (Self, f64, f64, i32) {
        if self.is_constant && exact_f64_eq(x, self.first) {
            return (
                Self {
                    count: next_count,
                    ..self
                },
                0.0,
                0.0,
                0,
            );
        }

        // Prepare candidate frame `(origin, exp)` with `mean_s`, `m2_s` expressed in it.
        let mut origin = self.origin;
        let mut exp = self.exp;
        let mut mean_s = self.mean_s;
        let mut m2_s = self.m2_s;
        let mut rebased = false;

        let mut d = x - origin;
        if !d.is_finite() {
            // Opposite-sign extreme values overflowed `x - origin`; rebase to `(0.0, 1024)`.
            origin = 0.0;
            let new_exp = 1024;
            mean_s = ldexp(self.origin, -1024)
                + if self.is_constant {
                    0.0
                } else {
                    ldexp(self.mean_s, self.exp - 1024)
                };
            m2_s = if self.is_constant {
                0.0
            } else {
                ldexp(self.m2_s, 2 * (self.exp - 1024))
            };
            exp = new_exp;
            d = x;
            rebased = true;
        }

        if d != 0.0 {
            let d_exp = frexp_exp(d);
            if self.is_constant && !rebased {
                exp = d_exp;
                mean_s = 0.0;
                m2_s = 0.0;
            } else if d_exp > exp {
                let shift = exp - d_exp;
                mean_s = ldexp(mean_s, shift);
                m2_s = ldexp(m2_s, 2 * shift);
                exp = d_exp;
            }
        }

        let z = ldexp(d, -exp);
        let delta = z - mean_s;
        let new_mean_s = mean_s + delta / (next_count as f64);
        let delta2 = z - new_mean_s;
        let new_m2_s = m2_s + delta * delta2;
        let total_shift = if self.is_constant { 0 } else { self.exp - exp };
        let (scale_limit, inv_scale) = scale_cache(exp);

        let next = Self {
            count: next_count,
            first: self.first,
            is_constant: false,
            origin,
            exp,
            scale_limit,
            inv_scale,
            mean_s: new_mean_s,
            m2_s: new_m2_s,
        };
        (next, delta, delta2, total_shift)
    }

    /// Combine two non-empty `AxisState` values into `(merged_state, delta_s,
    /// eff_n, exp_shift_a, exp_shift_b)` where `delta_s = mean_b_c - mean_a_c`
    /// in the common `(origin, exp)` frame.
    fn merge_candidate(a: Self, b: Self, total_count: usize) -> (Self, f64, f64, i32, i32) {
        if a.is_constant && b.is_constant && exact_f64_eq(a.first, b.first) {
            return (
                Self {
                    count: total_count,
                    ..a
                },
                0.0,
                0.0,
                0,
                0,
            );
        }

        let origin_diff = b.origin - a.origin;
        let (common_origin, common_exp, mean_a_c, mean_b_c) = if origin_diff.is_finite() {
            let mut max_exp = i32::MIN;
            if !a.is_constant {
                max_exp = max_exp.max(a.exp);
            }
            if !b.is_constant {
                max_exp = max_exp.max(b.exp);
            }
            if origin_diff != 0.0 {
                max_exp = max_exp.max(frexp_exp(origin_diff));
            }
            let ce = if max_exp == i32::MIN { 0 } else { max_exp };
            let ma = if a.is_constant {
                0.0
            } else {
                ldexp(a.mean_s, a.exp - ce)
            };
            let mb = ldexp(origin_diff, -ce)
                + if b.is_constant {
                    0.0
                } else {
                    ldexp(b.mean_s, b.exp - ce)
                };
            (a.origin, ce, ma, mb)
        } else {
            let ce = 1024;
            let ma = ldexp(a.origin, -ce)
                + if a.is_constant {
                    0.0
                } else {
                    ldexp(a.mean_s, a.exp - ce)
                };
            let mb = ldexp(b.origin, -ce)
                + if b.is_constant {
                    0.0
                } else {
                    ldexp(b.mean_s, b.exp - ce)
                };
            (0.0, ce, ma, mb)
        };

        let shift_a = if a.is_constant { 0 } else { a.exp - common_exp };
        let shift_b = if b.is_constant { 0 } else { b.exp - common_exp };
        let m2_a_c = if a.is_constant {
            0.0
        } else {
            ldexp(a.m2_s, 2 * shift_a)
        };
        let m2_b_c = if b.is_constant {
            0.0
        } else {
            ldexp(b.m2_s, 2 * shift_b)
        };

        let n_a = a.count as f64;
        let n_b = b.count as f64;
        let w_b = n_b / (total_count as f64);
        let eff_n = n_a * w_b;
        let delta = mean_b_c - mean_a_c;
        let merged_mean_s = mean_a_c + delta * w_b;
        let merged_m2_s = m2_a_c + m2_b_c + delta * delta * eff_n;
        let (scale_limit, inv_scale) = scale_cache(common_exp);

        let merged = Self {
            count: total_count,
            first: a.first,
            is_constant: false,
            origin: common_origin,
            exp: common_exp,
            scale_limit,
            inv_scale,
            mean_s: merged_mean_s,
            m2_s: merged_m2_s,
        };
        (merged, delta, eff_n, shift_a, shift_b)
    }

    fn get_mean(&self) -> crate::Result<Option<f64>> {
        if self.count == 0 {
            return Ok(None);
        }
        if self.is_constant {
            return Ok(Some(self.first));
        }
        let m = self.origin + ldexp(self.mean_s, self.exp);
        if !m.is_finite() {
            return Err(crate::Error::Internal(
                "Online mean overflowed to a non-finite value".into(),
            ));
        }
        Ok(Some(normalize_zero(m)))
    }

    fn get_population_variance(&self) -> crate::Result<Option<f64>> {
        if self.count == 0 {
            return Ok(None);
        }
        if self.count == 1 || self.is_constant {
            return Ok(Some(0.0));
        }
        let v = ldexp(self.m2_s / (self.count as f64), 2 * self.exp);
        if !v.is_finite() || v <= 0.0 {
            return Err(crate::Error::Internal(
                "Population variance overflowed or underflowed out of the positive finite range"
                    .into(),
            ));
        }
        Ok(Some(v))
    }

    fn get_variance(&self) -> crate::Result<Option<f64>> {
        if self.count < 2 {
            return Ok(None);
        }
        if self.is_constant {
            return Ok(Some(0.0));
        }
        let v = ldexp(self.m2_s / ((self.count - 1) as f64), 2 * self.exp);
        if !v.is_finite() || v <= 0.0 {
            return Err(crate::Error::Internal(
                "Sample variance overflowed or underflowed out of the positive finite range".into(),
            ));
        }
        Ok(Some(v))
    }

    fn get_std_dev(&self) -> crate::Result<Option<f64>> {
        if self.count < 2 {
            return Ok(None);
        }
        if self.is_constant {
            return Ok(Some(0.0));
        }
        let s = ldexp((self.m2_s / ((self.count - 1) as f64)).sqrt(), self.exp);
        if !s.is_finite() || s <= 0.0 {
            return Err(crate::Error::Internal(
                "Sample standard deviation overflowed or underflowed out of the positive finite range"
                    .into(),
            ));
        }
        Ok(Some(s))
    }
}

/// Online statistics accumulator using shifted, power-of-two scaled Welford
/// recurrence.
///
/// Updates via [`Self::update`] and merges via [`Self::merge`] are atomic: if an
/// input is non-finite or causes the count limit (`2^53`) to be exceeded, the
/// accumulator state is left unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OnlineStats {
    state: AxisState,
}

impl OnlineStats {
    /// Create a new empty statistics accumulator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Incorporate a finite observation into the accumulator atomically.
    ///
    /// On error, the running state is left unchanged.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation to incorporate into the running sample
    ///   moments.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `value` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if adding the observation would
    ///   exceed the exact binary64 count limit (`2^53`).
    #[inline]
    pub fn update(&mut self, value: f64) -> crate::Result<()> {
        if !value.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(value),
            }
            .into());
        }
        let next_count = self.state.count + 1;
        if next_count > MAX_EXACT_COUNT {
            return Err(crate::Error::Validation(format!(
                "OnlineStats observation count exceeds maximum exact count {MAX_EXACT_COUNT}"
            )));
        }
        if !self.state.is_constant {
            let d = value - self.state.origin;
            if d.abs() < self.state.scale_limit {
                let raw_z = d * self.state.inv_scale;
                let z = if raw_z == 0.0 && d != 0.0 { 0.0 } else { raw_z };
                let delta = z - self.state.mean_s;
                let new_mean_s = self.state.mean_s + delta / (next_count as f64);
                let delta2 = z - new_mean_s;
                self.state.count = next_count;
                self.state.mean_s = new_mean_s;
                self.state.m2_s += delta * delta2;
                return Ok(());
            }
        }
        self.update_slow(value, next_count);
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn update_slow(&mut self, value: f64, next_count: usize) {
        let (next, _, _, _) = self.state.step_candidate(value, next_count);
        self.state = next;
    }

    /// Merge another statistics accumulator into `self` atomically using
    /// shifted, power-of-two scaled Chan parallel combination.
    ///
    /// On error (e.g., count overflow or exceeding `2^53`), `self` is unchanged.
    ///
    /// # Arguments
    ///
    /// * `other` - Second accumulator whose observations are merged into `self`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if the combined count overflows
    ///   `usize` or exceeds `2^53`.
    pub fn merge(&mut self, other: &Self) -> crate::Result<()> {
        if other.state.count == 0 {
            return Ok(());
        }
        let total_count = self
            .state
            .count
            .checked_add(other.state.count)
            .filter(|&n| n <= MAX_EXACT_COUNT)
            .ok_or_else(|| {
                crate::Error::Validation(format!(
                    "Merged OnlineStats count exceeds maximum exact count {MAX_EXACT_COUNT}"
                ))
            })?;
        if self.state.count == 0 {
            self.state = other.state;
            return Ok(());
        }
        let (merged, _, _, _, _) = AxisState::merge_candidate(self.state, other.state, total_count);
        self.state = merged;
        Ok(())
    }

    /// Number of observations accumulated so far.
    #[must_use]
    pub fn get_count(&self) -> usize {
        self.state.count
    }

    /// Sample arithmetic mean, or `Ok(None)` when no observations are recorded.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if the reconstructed mean is non-finite.
    pub fn get_mean(&self) -> crate::Result<Option<f64>> {
        self.state.get_mean()
    }

    /// Sample variance (unbiased `n - 1` denominator), or `Ok(None)` when `count < 2`.
    ///
    /// Returns `Ok(Some(0.0))` for constant samples with `count >= 2`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if variance of a non-constant sample
    ///   overflows or underflows out of the positive finite range.
    pub fn get_variance(&self) -> crate::Result<Option<f64>> {
        self.state.get_variance()
    }

    /// Population variance (`n` denominator), or `Ok(None)` when `count == 0`.
    ///
    /// Returns `Ok(Some(0.0))` when `count == 1` or all observations are identical.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if variance of a non-constant sample
    ///   overflows or underflows out of the positive finite range.
    pub fn get_population_variance(&self) -> crate::Result<Option<f64>> {
        self.state.get_population_variance()
    }

    /// Sample standard deviation directly from scaled moments, or `Ok(None)` when
    /// `count < 2`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if standard deviation of a
    ///   non-constant sample overflows or underflows out of the positive finite range.
    pub fn get_std_dev(&self) -> crate::Result<Option<f64>> {
        self.state.get_std_dev()
    }

    /// Standard error of the mean (`s / sqrt(n)`) directly from scaled moments,
    /// without materializing variance or standard deviation first.
    ///
    /// Returns `Ok(None)` when `count < 2`, and `Ok(Some(0.0))` for constant samples.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if the standard error of a
    ///   non-constant sample overflows or underflows out of the positive finite range.
    pub fn get_stderr(&self) -> crate::Result<Option<f64>> {
        let n = self.state.count;
        if n < 2 {
            return Ok(None);
        }
        if self.state.is_constant {
            return Ok(Some(0.0));
        }
        let se = ldexp(
            ((self.state.m2_s / ((n - 1) as f64)) / (n as f64)).sqrt(),
            self.state.exp,
        );
        if !se.is_finite() || se <= 0.0 {
            return Err(crate::Error::Internal(
                "Standard error overflowed or underflowed out of the positive finite range".into(),
            ));
        }
        Ok(Some(se))
    }

    /// Half-width of the symmetric two-sided `(1 - alpha)` Student-t confidence
    /// interval for an equally weighted sample mean.
    ///
    /// Validates `alpha` in `(0, 1)` before checking sample count or constant-sample
    /// shortcuts. Returns `Ok(None)` when `count < 2`, and `Ok(Some(0.0))` for a
    /// constant sample without invoking inverse-t tail arithmetic.
    ///
    /// # Arguments
    ///
    /// * `alpha` - Finite two-sided significance probability strictly in
    ///   `(0.0, 1.0)`; for example, `0.05` yields the 95% interval half-width.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if `alpha` is non-finite or
    ///   outside `(0.0, 1.0)`.
    /// * Returns [`crate::Error::Internal`] if standard error cannot be
    ///   represented, `alpha / 2.0` underflows to zero, Student-t lower-tail
    ///   inversion fails, or the half-width overflows/underflows out of `(0, inf)`.
    pub fn get_ci_half_width(&self, alpha: f64) -> crate::Result<Option<f64>> {
        if !alpha.is_finite() || alpha <= 0.0 || alpha >= 1.0 {
            return Err(crate::Error::Validation(format!(
                "Confidence interval significance alpha must be finite and in (0, 1), got {alpha}"
            )));
        }
        if self.state.count < 2 {
            return Ok(None);
        }
        if self.state.is_constant {
            return Ok(Some(0.0));
        }
        let Some(se) = self.get_stderr()? else {
            return Err(crate::Error::Internal(
                "Standard error unexpectedly unavailable for confidence half-width".into(),
            ));
        };
        let half_alpha = alpha * 0.5;
        if !half_alpha.is_finite() || half_alpha <= 0.0 {
            return Err(crate::Error::Internal(
                "Confidence interval tail probability alpha / 2 underflowed to zero".into(),
            ));
        }
        let df = (self.state.count - 1) as f64;
        let t_low = student_t_inv_cdf(half_alpha, df)
            .map_err(|err| crate::Error::Internal(format!("Student-t tail failure: {err}")))?;
        if !t_low.is_finite() || t_low >= 0.0 {
            return Err(crate::Error::Internal(format!(
                "Invalid lower Student-t critical value {t_low} for alpha={alpha}, df={df}"
            )));
        }
        let h = (-t_low) * se;
        if !h.is_finite() || h <= 0.0 {
            return Err(crate::Error::Internal(
                "Confidence half-width overflowed or underflowed out of the positive finite range"
                    .into(),
            ));
        }
        Ok(Some(h))
    }
}

/// Online covariance accumulator using shifted, power-of-two scaled Welford/Chan
/// recurrences.
///
/// Updates via [`Self::update`] and merges via [`Self::merge`] are atomic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OnlineCovariance {
    x: AxisState,
    y: AxisState,
    c_s: f64,
}

impl OnlineCovariance {
    /// Create a new empty covariance accumulator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update with a finite sample pair `(x, y)` atomically.
    ///
    /// On error, the running state is untouched.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation of the first variable.
    /// * `y` - Finite paired observation of the second variable.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when either `x` or `y` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if adding the observation exceeds
    ///   the exact binary64 count limit (`2^53`).
    pub fn update(&mut self, x: f64, y: f64) -> crate::Result<()> {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        if !y.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(y),
            }
            .into());
        }
        let next_count = self
            .x
            .count
            .checked_add(1)
            .filter(|&n| n <= MAX_EXACT_COUNT)
            .ok_or_else(|| {
                crate::Error::Validation(format!(
                    "OnlineCovariance observation count exceeds maximum exact count {MAX_EXACT_COUNT}"
                ))
            })?;

        let (next_x, dx, _, shift_x) = self.x.step_candidate(x, next_count);
        let (next_y, _, d2y, shift_y) = self.y.step_candidate(y, next_count);
        let new_c_s = if next_x.is_constant || next_y.is_constant {
            0.0
        } else {
            let scaled_c = if self.x.is_constant || self.y.is_constant {
                0.0
            } else {
                ldexp(self.c_s, shift_x + shift_y)
            };
            scaled_c + dx * d2y
        };
        self.x = next_x;
        self.y = next_y;
        self.c_s = new_c_s;
        Ok(())
    }

    /// Merge another covariance accumulator into `self` atomically.
    ///
    /// On error (e.g., count overflow or exceeding `2^53`), `self` is unchanged.
    ///
    /// # Arguments
    ///
    /// * `other` - Second covariance accumulator whose paired observations are
    ///   merged into `self`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if the combined count overflows
    ///   `usize` or exceeds `2^53`.
    pub fn merge(&mut self, other: &Self) -> crate::Result<()> {
        if other.x.count == 0 {
            return Ok(());
        }
        let total_count = self
            .x
            .count
            .checked_add(other.x.count)
            .filter(|&n| n <= MAX_EXACT_COUNT)
            .ok_or_else(|| {
                crate::Error::Validation(format!(
                    "Merged OnlineCovariance count exceeds maximum exact count {MAX_EXACT_COUNT}"
                ))
            })?;
        if self.x.count == 0 {
            *self = *other;
            return Ok(());
        }

        let (merged_x, delta_x, eff_n, shift_xa, shift_xb) =
            AxisState::merge_candidate(self.x, other.x, total_count);
        let (merged_y, delta_y, _, shift_ya, shift_yb) =
            AxisState::merge_candidate(self.y, other.y, total_count);

        let new_c_s = if merged_x.is_constant || merged_y.is_constant {
            0.0
        } else {
            let c_a = if self.x.is_constant || self.y.is_constant {
                0.0
            } else {
                ldexp(self.c_s, shift_xa + shift_ya)
            };
            let c_b = if other.x.is_constant || other.y.is_constant {
                0.0
            } else {
                ldexp(other.c_s, shift_xb + shift_yb)
            };
            c_a + c_b + delta_x * (delta_y * eff_n)
        };

        self.x = merged_x;
        self.y = merged_y;
        self.c_s = new_c_s;
        Ok(())
    }

    /// Number of paired samples accumulated so far.
    #[must_use]
    pub fn get_count(&self) -> usize {
        self.x.count
    }

    /// Sample mean of `x`, or `Ok(None)` when empty.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if the reconstructed mean is non-finite.
    pub fn get_mean_x(&self) -> crate::Result<Option<f64>> {
        self.x.get_mean()
    }

    /// Sample mean of `y`, or `Ok(None)` when empty.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if the reconstructed mean is non-finite.
    pub fn get_mean_y(&self) -> crate::Result<Option<f64>> {
        self.y.get_mean()
    }

    /// Sample variance of `x` (unbiased), or `Ok(None)` when `count < 2`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if variance of a non-constant series
    ///   overflows or underflows out of the positive finite range.
    pub fn get_variance_x(&self) -> crate::Result<Option<f64>> {
        self.x.get_variance()
    }

    /// Sample variance of `y` (unbiased), or `Ok(None)` when `count < 2`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if variance of a non-constant series
    ///   overflows or underflows out of the positive finite range.
    pub fn get_variance_y(&self) -> crate::Result<Option<f64>> {
        self.y.get_variance()
    }

    /// Sample covariance (unbiased `n - 1` denominator), or `Ok(None)` when `count < 2`.
    ///
    /// Returns `Ok(Some(0.0))` when either series is constant with `count >= 2`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if a nonzero co-moment overflows or
    ///   underflows out of the nonzero finite range.
    pub fn get_covariance(&self) -> crate::Result<Option<f64>> {
        if self.x.count < 2 {
            return Ok(None);
        }
        if self.x.is_constant || self.y.is_constant || self.c_s == 0.0 {
            return Ok(Some(0.0));
        }
        let raw = self.c_s / ((self.x.count - 1) as f64);
        let Some(exp_sum) = self.x.exp.checked_add(self.y.exp) else {
            return Err(crate::Error::Internal(
                "Covariance exponent sum overflowed".into(),
            ));
        };
        let cov = ldexp(raw, exp_sum);
        if !cov.is_finite() || cov == 0.0 {
            return Err(crate::Error::Internal(
                "Sample covariance overflowed or underflowed out of the nonzero finite range"
                    .into(),
            ));
        }
        Ok(Some(normalize_zero(cov)))
    }

    /// Pearson correlation coefficient without degenerate zero/clamp defaults.
    ///
    /// Returns `Ok(None)` when `count < 2` or either series is constant.
    /// Never clamps numerical excursions outside `[-1.0, 1.0]`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if numerical evaluation yields a
    ///   non-finite value or a correlation outside `[-1.0, 1.0]`.
    pub fn get_correlation(&self) -> crate::Result<Option<f64>> {
        if self.x.count < 2 || self.x.is_constant || self.y.is_constant {
            return Ok(None);
        }
        let denom = self.x.m2_s.sqrt() * self.y.m2_s.sqrt();
        let r = if denom.is_finite() && denom > 0.0 {
            self.c_s / denom
        } else {
            f64::NAN
        };
        if r.is_finite() && (-1.0..=1.0).contains(&r) {
            return Ok(Some(normalize_zero(r)));
        }
        if !self.x.m2_s.is_finite()
            || self.x.m2_s <= 0.0
            || !self.y.m2_s.is_finite()
            || self.y.m2_s <= 0.0
            || !self.c_s.is_finite()
        {
            return Err(crate::Error::Internal(
                "Pearson correlation denominator failed to remain positive and finite".into(),
            ));
        }
        if self.c_s == 0.0 {
            return Ok(Some(0.0));
        }
        let hx = frexp_exp(self.x.m2_s).div_euclid(2);
        let hy = frexp_exp(self.y.m2_s).div_euclid(2);
        let mx = ldexp(self.x.m2_s, -2 * hx);
        let my = ldexp(self.y.m2_s, -2 * hy);
        let cn = ldexp(self.c_s, -(hx + hy));
        if !cn.is_finite() {
            return Err(crate::Error::Internal(format!(
                "Pearson correlation {r} escaped the valid [-1, 1] range"
            )));
        }
        let c2_hi = cn * cn;
        let c2_lo = cn.mul_add(cn, -c2_hi);
        let p_hi = mx * my;
        let p_lo = mx.mul_add(my, -p_hi);
        let cauchy_exceeded = match c2_hi.total_cmp(&p_hi) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => c2_lo > p_lo,
        };
        if cauchy_exceeded {
            return Err(crate::Error::Internal(format!(
                "Pearson correlation {r} escaped the valid [-1, 1] range"
            )));
        }
        let q_hi = c2_hi / p_hi;
        let rem = (-q_hi).mul_add(p_hi, c2_hi) + c2_lo - q_hi * p_lo;
        let q = q_hi + rem / p_hi;
        let mag = q.sqrt();
        if !mag.is_finite() || !(0.0..=1.0).contains(&mag) {
            return Err(crate::Error::Internal(
                "Pearson correlation escaped the valid [-1, 1] range".into(),
            ));
        }
        Ok(Some(normalize_zero(cn.signum() * mag)))
    }

    /// Optimal beta coefficient `Cov(X, Y) / Var(Y)` for control-variate
    /// adjustment `X - beta * (Y - E[Y])`.
    ///
    /// Returns `Ok(None)` when `count < 2` or `Y` is constant, and `Ok(Some(0.0))`
    /// when `X` is constant and `Y` varies.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Internal`] if a nonzero coefficient overflows
    ///   or underflows out of the nonzero finite range.
    pub fn get_optimal_beta(&self) -> crate::Result<Option<f64>> {
        if self.x.count < 2 || self.y.is_constant {
            return Ok(None);
        }
        if self.x.is_constant || self.c_s == 0.0 {
            return Ok(Some(0.0));
        }
        let raw = self.c_s / self.y.m2_s;
        let Some(exp_diff) = self.x.exp.checked_sub(self.y.exp) else {
            return Err(crate::Error::Internal(
                "Control beta exponent difference overflowed".into(),
            ));
        };
        let beta = ldexp(raw, exp_diff);
        if !beta.is_finite() || beta == 0.0 {
            return Err(crate::Error::Internal(
                "Control beta overflowed or underflowed out of the nonzero finite range".into(),
            ));
        }
        Ok(Some(normalize_zero(beta)))
    }
}

fn validate_ewma_alpha(alpha: f64) -> crate::Result<()> {
    if !(alpha > 0.0 && alpha <= 1.0) {
        return Err(crate::Error::Validation(format!(
            "EWMA alpha must be finite and in (0, 1], got {alpha}"
        )));
    }
    Ok(())
}

fn span_weights(span: f64) -> crate::Result<(f64, f64)> {
    if !span.is_finite() || span < 1.0 {
        return Err(crate::Error::Validation(
            "EWMA span must be finite and at least one".into(),
        ));
    }
    // Compute the smaller weight first. Deriving it by subtraction can
    // erase memory just above span one, or erase new data at large spans.
    if span < 3.0 {
        let retained = (span - 1.0) / (span + 1.0);
        Ok((retained, 1.0 - retained))
    } else {
        let added = 2.0 / (span + 1.0);
        Ok((1.0 - added, added))
    }
}

/// Centered exponentially weighted mean and biased standard deviation state.
///
/// Stores the compensated mean and standard deviation in independent
/// power-of-two frames as in [`EwmaCorrelation`]. Scores use these frames
/// before rounding to observation units. A shared hypot limits target differences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EwmaMoments {
    axis: EwmaAxis,
    vol: Option<f64>,
}

impl EwmaMoments {
    /// Initialize EWMA state from the first finite observation.
    ///
    /// Sets the mean to `value` and leaves volatility unavailable so
    /// callers can distinguish this state from a mature zero dispersion.
    ///
    /// # Arguments
    ///
    /// * `value` - First finite observation in native units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   if `value` is `NaN` or infinite.
    pub fn first(value: f64) -> crate::Result<Self> {
        Ok(Self {
            axis: EwmaAxis::first(value)?,
            vol: None,
        })
    }

    /// Advance the EWMA state with explicit retained prior and added observation
    /// weights summing to `1.0`.
    ///
    /// Supports both constant-span EWMA (`retained = 1 - alpha`,
    /// `added = alpha`) and calendar-gap-aged EWMA where weights remain normalized.
    ///
    /// # Arguments
    ///
    /// * `value` - Next finite observation in native units.
    /// * `retained` - Normalized weight on the prior state in `[0.0, 1.0]`.
    /// * `added` - Normalized weight on `value` in `[0.0, 1.0]`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `value` is non-finite.
    /// * Returns [`crate::Error::Validation`] when either weight is non-finite or
    ///   outside the unit interval, or the weights do not sum to one within
    ///   binary64 rounding.
    /// * Returns [`crate::Error::Internal`] if the updated mean or standard
    ///   deviation overflows finite binary64 range.
    pub fn update_with_weights(self, value: f64, retained: f64, added: f64) -> crate::Result<Self> {
        if !(0.0..=1.0).contains(&retained)
            || !(0.0..=1.0).contains(&added)
            || (retained + added - 1.0).abs() > f64::EPSILON
        {
            return Err(crate::Error::Validation(
                "EWMA weights must be finite, nonnegative and sum to one".into(),
            ));
        }
        self.advance(value, retained, added, None)
    }

    /// Advance using a span in observations, keeping the original span
    /// through mean calculation to preserve cancellation before division.
    ///
    /// # Arguments
    ///
    /// * `value` - Next finite observation in native units.
    /// * `span` - Finite observation span of at least one, with smoothing
    ///   weight `2 / (span + 1)` on the new observation.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid span, an input error for
    /// a nonfinite observation or a calculation error for state overflow.
    pub fn update_with_span(self, value: f64, span: f64) -> crate::Result<Self> {
        let (retained, added) = span_weights(span)?;
        self.advance(value, retained, added, Some(span))
    }

    fn advance(
        self,
        value: f64,
        retained: f64,
        added: f64,
        span: Option<f64>,
    ) -> crate::Result<Self> {
        // The SD here is projected back into observation units. At the
        // range limits separately rounded roots can turn sqrt(1/4) into
        // 0.5000000000000001, overflowing MAX or crossing a subnormal tie.
        let level = self.mean().abs().max(value.abs()).max(self.std_dev());
        let cross = if (level >= f64::MAX / 2.0 || level <= f64::MIN_POSITIVE)
            && retained * added >= f64::MIN_POSITIVE
        {
            (retained * added).sqrt()
        } else {
            retained.sqrt() * added.sqrt()
        };
        let (axis, _, _) = self.axis.update(value, retained, added, cross, span)?;
        axis.mean.to_f64()?;
        let vol = if let Some(span) = span
            && (-1075..=f64::MIN_EXP).contains(&axis.std_dev.exponent())
        {
            // The projection rounds on the subnormal grid. Keep the scaled
            // state itself for subsequent updates and scores.
            self.subnormal_vol(value, span)?
        } else {
            axis.std_dev.to_f64()?
        };
        Ok(Self {
            axis,
            vol: Some(vol),
        })
    }

    /// A binary64 approximation to the square root can land on the wrong
    /// side of a subnormal midpoint. Apply the original span weights to the
    /// stored state as fractions and round the root just once.
    #[cold]
    fn subnormal_vol(&self, value: f64, span: f64) -> crate::Result<f64> {
        use super::exact::{rational, rational_sqrt};

        let one = rational(1.0)?;
        let span = rational(span)?;
        let total = &span + &one;
        let retained = (&span - one) / &total;
        let added = rational(2.0)? / total;
        let gap =
            rational(value)? - self.axis.mean.to_rational()? - self.axis.carry.to_rational()?;
        let old = self.axis.std_dev.to_rational()?;
        let variance = retained * (&old * &old + added * &gap * gap);
        // Ties at half of the minimum subnormal round to even zero.
        // checked_vol rejects this projection for nonzero dispersion.
        let half_unit = ScaledFloat::normalize(0.5, -1074).to_rational()?;
        if variance <= &half_unit * &half_unit {
            return Ok(0.0);
        }
        rational_sqrt(&variance)
    }

    /// Advance the EWMA state with fixed decay parameter `alpha`.
    ///
    /// Uses `retained = 1.0 - alpha` and `added = alpha`.
    ///
    /// # Arguments
    ///
    /// * `value` - Next finite observation in native units.
    /// * `alpha` - Smoothing factor in `(0.0, 1.0]`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if `alpha` is not in `(0.0, 1.0]`.
    /// * Propagates errors from [`Self::update_with_weights`].
    pub fn update(self, value: f64, alpha: f64) -> crate::Result<Self> {
        validate_ewma_alpha(alpha)?;
        self.update_with_weights(value, 1.0 - alpha, alpha)
    }

    /// Current exponentially weighted mean rounded to observation units.
    /// Use [`Self::checked_mean`] to reject nonzero estimates rounded to zero.
    #[must_use]
    pub fn mean(&self) -> f64 {
        // At a subnormal midpoint the sign of the compensated low part
        // decides which neighboring unit is closer. An exact tie retains
        // ordinary nearest-even rounding.
        if self.axis.mean.exponent() < f64::MIN_EXP && !self.axis.carry.is_zero() {
            let units = self.axis.mean.at_exponent(-1074);
            if exact_f64_eq(units.fract().abs(), 0.5) {
                let rounded = if self.axis.carry.significand() > 0.0 {
                    units.ceil()
                } else {
                    units.floor()
                };
                return normalize_zero(ldexp(rounded, -1074));
            }
        }
        normalize_zero(self.axis.mean.at_exponent(0))
    }

    /// Current biased exponentially weighted standard deviation (`0.0` before
    /// the second finite observation).
    #[must_use]
    pub fn std_dev(&self) -> f64 {
        self.vol.unwrap_or(0.0)
    }

    /// Biased EWMA volatility once mature. The first observation yields
    /// `None`. Use [`Self::checked_vol`] to reject nonzero dispersion rounded
    /// to zero.
    #[must_use]
    pub fn vol(&self) -> Option<f64> {
        self.vol
    }

    /// Current mean in input units, failing if a nonzero mean rounds to zero.
    pub fn checked_mean(&self) -> crate::Result<f64> {
        let mean = self.mean();
        if mean == 0.0 && !self.axis.mean.is_zero() {
            return Err(crate::Error::Internal("EWMA mean underflowed".into()));
        }
        Ok(mean)
    }

    /// Mature biased volatility in input units, failing if a nonzero
    /// dispersion rounds to zero. The first observation gives `None`.
    pub fn checked_vol(&self) -> crate::Result<Option<f64>> {
        if self.vol == Some(0.0) && !self.axis.std_dev.is_zero() {
            return Err(crate::Error::Internal("EWMA volatility underflowed".into()));
        }
        Ok(self.vol)
    }

    /// Standardized difference `(value - mean) / std_dev` in scaled coordinates
    /// with the low part of the mean retained.
    ///
    /// Returns `Ok(None)` when not yet mature (`count < 2`), and `Ok(Some(0.0))`
    /// when mature with exact zero dispersion.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation to standardize against the current state.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `value` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if standardization overflows or
    ///   a nonzero score underflows binary64 range.
    pub fn standardized_diff(&self, value: f64) -> crate::Result<Option<f64>> {
        let value = EwmaAxis::observation(value)?;
        if self.vol.is_none() {
            return Ok(None);
        }
        if self.axis.std_dev.is_zero() {
            return Ok(Some(0.0));
        }
        let (gap, tail) = self.axis.gap(value);
        let z = gap
            .add_scaled(tail)
            .div_scaled(self.axis.std_dev)
            .checked_value()?;
        Ok(Some(normalize_zero(z)))
    }
}

/// Add two terms, retaining the rounding error even when it is far below
/// binary64 range in the leading term's units.
fn scaled_two_sum(a: ScaledFloat, b: ScaledFloat) -> (ScaledFloat, ScaledFloat) {
    if a.is_zero() || b.is_zero() {
        return (a.add_scaled(b), ScaledFloat::new(0.0));
    }
    let (large, small) = if a.exponent() >= b.exponent() {
        (a, b)
    } else {
        (b, a)
    };
    let exp = large.exponent();
    // Beyond 54 bits even a power-of-two leading term rounds back to
    // itself. Avoid aligning and underflowing the entire residual.
    if exp.saturating_sub(small.exponent()) > 54 {
        return (large, small);
    }
    let (sum, rest) = two_sum(large.significand(), small.at_exponent(exp));
    (
        ScaledFloat::normalize(sum, exp),
        ScaledFloat::normalize(rest, exp),
    )
}

/// Independent exponents keep the low part of the mean when the next
/// observation or the dispersion is much larger. Even a mean adjustment
/// below binary64 range can give a representable score after division.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EwmaAxis {
    mean: ScaledFloat,
    carry: ScaledFloat,
    std_dev: ScaledFloat,
}

impl EwmaAxis {
    fn observation(value: f64) -> crate::Result<ScaledFloat> {
        if !value.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(value),
            }
            .into());
        }
        Ok(ScaledFloat::new(value))
    }

    fn first(value: f64) -> crate::Result<Self> {
        Ok(Self {
            mean: Self::observation(value)?,
            carry: ScaledFloat::new(0.0),
            std_dev: ScaledFloat::new(0.0),
        })
    }

    fn gap(self, value: ScaledFloat) -> (ScaledFloat, ScaledFloat) {
        let (gap, rest) = scaled_two_sum(value, self.mean.neg_scaled());
        (gap, rest.add_scaled(self.carry.neg_scaled()))
    }

    /// Form a correction from the smaller weight times the observation
    /// gap. Dividing at the end preserves two-to-one cancellations at
    /// span two. The gap keeps changes at extreme spans separate from
    /// rounding errors in the level itself.
    fn span_step(span: f64, gap: ScaledFloat, tail: ScaledFloat) -> (ScaledFloat, ScaledFloat) {
        // For span < 3 the base is the new observation and the step
        // points toward the previous mean. Otherwise the base is the
        // previous mean and the step points toward the new observation.
        let numerator = ScaledFloat::new(if span < 3.0 { 1.0 - span } else { 2.0 });
        let (total, total_tail) = two_sum(span, 1.0);
        let total = ScaledFloat::new(total);
        let [product, product_tail] = numerator.mul_exact(gap);
        let change = product.div_scaled(total);
        let [fitted, residual] = change.mul_exact(total);
        let remainder = product
            .add_scaled(fitted.neg_scaled())
            .add_scaled(residual.neg_scaled())
            .add_scaled(product_tail)
            .add_scaled(change.mul_scaled(ScaledFloat::new(-total_tail)))
            .add_scaled(numerator.mul_scaled(tail));
        (change, remainder.div_scaled(total))
    }

    /// The next state, and the shares of its deviation that come from this state
    /// and from `value`. They are the sides of a right triangle of hypotenuse
    /// one, or both zero while the series is constant.
    fn update(
        self,
        value: f64,
        retained: f64,
        alpha: f64,
        cross: f64,
        span: Option<f64>,
    ) -> crate::Result<(Self, ScaledFloat, ScaledFloat)> {
        let zero = ScaledFloat::new(0.0);
        if retained == 0.0 {
            return Ok((Self::first(value)?, zero, zero));
        }
        let value = Self::observation(value)?;
        let (gap, tail) = self.gap(value);
        let (base, low, step) = if alpha <= retained {
            (self.mean, self.carry, ScaledFloat::new(alpha))
        } else {
            (value, zero, ScaledFloat::new(-retained))
        };
        let (change, correction) = if let Some(span) = span {
            Self::span_step(span, gap, tail)
        } else {
            let [change, error] = step.mul_exact(gap);
            (change, error.add_scaled(step.mul_scaled(tail)))
        };
        let (mean, remainder) = scaled_two_sum(base, change);
        let (mean, carry) = scaled_two_sum(mean, remainder.add_scaled(low.add_scaled(correction)));
        let kept = self.std_dev.mul_scaled(ScaledFloat::new(retained.sqrt()));
        let added = gap.add_scaled(tail).mul_scaled(ScaledFloat::new(cross));
        // Scale only the hypot inputs together. Each share retains its
        // own exponent even if it is negligible in this norm.
        let std_dev = if kept.is_zero() {
            added.abs()
        } else if added.is_zero() {
            kept
        } else {
            let exp = kept.exponent().max(added.exponent());
            let norm =
                crate::math::elementary::hypot(kept.at_exponent(exp), added.at_exponent(exp));
            ScaledFloat::normalize(norm, exp)
        };
        let next = Self {
            mean,
            carry,
            std_dev,
        };
        if std_dev.is_zero() {
            return Ok((next, zero, zero));
        }
        Ok((next, kept.div_scaled(std_dev), added.div_scaled(std_dev)))
    }
}

/// Exponentially weighted correlation of two series, means removed.
///
/// Keeps the mean and deviation of each side in its own scale, and the
/// correlation between them. A covariance would overflow or vanish at scales
/// where the correlation is well defined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EwmaCorrelation {
    x: EwmaAxis,
    y: EwmaAxis,
    rho: ScaledFloat,
}

impl EwmaCorrelation {
    /// Initialize the state from the first pair.
    ///
    /// # Arguments
    ///
    /// * `x` - First finite observation of the first series, in its own units.
    /// * `y` - First finite observation of the second series, in its own units.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    /// if either observation is `NaN` or infinite.
    pub fn first(x: f64, y: f64) -> crate::Result<Self> {
        Ok(Self {
            x: EwmaAxis::first(x)?,
            y: EwmaAxis::first(y)?,
            rho: ScaledFloat::new(0.0),
        })
    }

    /// Advance the state by one pair with fixed decay parameter `alpha`.
    ///
    /// # Arguments
    ///
    /// * `x` - Next finite observation of the first series.
    /// * `y` - Next finite observation of the second series.
    /// * `alpha` - Smoothing factor in `(0.0, 1.0]`, shared by both series.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if `alpha` is not in `(0.0, 1.0]`.
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   if either observation is `NaN` or infinite.
    pub fn update(self, x: f64, y: f64, alpha: f64) -> crate::Result<Self> {
        validate_ewma_alpha(alpha)?;
        self.advance(x, y, 1.0 - alpha, alpha, None)
    }

    /// Advance using the original observation span for both axes.
    ///
    /// # Arguments
    ///
    /// * `x` - Next finite observation of the first series in its own units.
    /// * `y` - Next finite observation of the second series in its own units.
    /// * `span` - Finite pair count of at least one, with smoothing weight
    ///   `2 / (span + 1)` on each new complete pair.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid span or an input error
    /// for a nonfinite observation.
    pub fn update_with_span(self, x: f64, y: f64, span: f64) -> crate::Result<Self> {
        let (retained, added) = span_weights(span)?;
        self.advance(x, y, retained, added, Some(span))
    }

    fn advance(
        self,
        x: f64,
        y: f64,
        retained: f64,
        added: f64,
        span: Option<f64>,
    ) -> crate::Result<Self> {
        // Correlation stays in scaled units. Use the same cross term on
        // both axes regardless of the units of the two series.
        let cross = retained.sqrt() * added.sqrt();
        let (next_x, kept_x, new_x) = self.x.update(x, retained, added, cross, span)?;
        let (next_y, kept_y, new_y) = self.y.update(y, retained, added, cross, span)?;
        let rho = kept_x
            .mul_scaled(kept_y)
            .mul_scaled(self.rho)
            .add_scaled(new_x.mul_scaled(new_y));
        Ok(Self {
            x: next_x,
            y: next_y,
            // Rounding can pass one by a few units in the last place, and the
            // data that would settle it are gone.
            rho: if rho.exponent() > 0 {
                ScaledFloat::new(rho.significand().signum())
            } else {
                rho
            },
        })
    }

    /// Current correlation in `[-1, 1]`, or `None` while either series has been
    /// constant. Use [`Self::checked_correlation`] to reject a nonzero result
    /// rounded to zero.
    #[must_use]
    pub fn correlation(&self) -> Option<f64> {
        (!self.x.std_dev.is_zero() && !self.y.std_dev.is_zero())
            .then(|| normalize_zero(self.rho.at_exponent(0)))
    }

    /// Correlation when both series vary, failing if a nonzero result
    /// underflows the binary64 range. The state keeps its full exponent
    /// even during warm-up, before a caller asks for this projection.
    pub fn checked_correlation(&self) -> crate::Result<Option<f64>> {
        if self.x.std_dev.is_zero() || self.y.std_dev.is_zero() {
            return Ok(None);
        }
        self.rho.checked_value().map(normalize_zero).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::OnlineCovariance;

    #[test]
    fn ewma_requires_normalized_weights_and_preserves_a_zero_weight_update() {
        use super::{EwmaCorrelation, EwmaMoments};

        // A weight of one on the history leaves the observation unchanged.
        let state = EwmaMoments::first(5e-324).unwrap();
        let kept = state.update_with_weights(f64::MAX, 1.0, 0.0).unwrap();
        assert_eq!(kept.checked_mean().unwrap(), 5e-324);
        assert_eq!(kept.checked_vol().unwrap(), Some(0.0));

        let pair = EwmaCorrelation::first(1.0, 2.0).unwrap();
        for (retained, added) in [(0.0, 0.0), (0.5, 0.8), (-0.25, 1.25)] {
            let moment_error = state.update_with_weights(1.0, retained, added).unwrap_err();
            assert_eq!(moment_error.kind(), crate::ErrorKind::Validation);
        }
        for span in [0.0, 0.9, f64::NAN, f64::INFINITY] {
            let pair_error = pair.update_with_span(3.0, 4.0, span).unwrap_err();
            let moment_error = state.update_with_span(1.0, span).unwrap_err();
            assert_eq!(moment_error.kind(), crate::ErrorKind::Validation);
            assert_eq!(pair_error.kind(), crate::ErrorKind::Validation);
        }
    }

    #[test]
    fn online_covariance_preserves_extreme_variance() {
        let mut seq = OnlineCovariance::new();
        for v in [0.0, 6e153, 6e153, 6e153] {
            seq.update(v, v).unwrap();
        }
        assert!((seq.get_variance_x().unwrap().unwrap() - 9e306).abs() / 9e306 < 1e-12);

        let mut left = OnlineCovariance::new();
        left.update(0.0, 0.0).unwrap();
        left.update(6e153, 6e153).unwrap();
        let mut right = OnlineCovariance::new();
        right.update(6e153, 6e153).unwrap();
        right.update(6e153, 6e153).unwrap();
        left.merge(&right).unwrap();
        assert!((left.get_variance_x().unwrap().unwrap() - 9e306).abs() / 9e306 < 1e-12);
    }
}
