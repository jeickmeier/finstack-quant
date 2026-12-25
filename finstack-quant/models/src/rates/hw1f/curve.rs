//! Conditional bond and coupon-rate reconstruction on the fitted discount curve.

use crate::rates::clock::ModelDiscountCurve;
use crate::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams, hw_b};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};

/// Per-event HW1F bond-reconstruction coefficients for a coupon period.
///
/// Precomputed once per coupon/observation event; the payoff turns a simulated
/// short rate `r(t)` into the period simple forward with a single `exp`.
#[derive(Debug, Clone, Copy)]
pub struct PeriodForwardCoeffs {
    /// `B(t, t+τ) = (1 − e^{−κτ}) / κ`.
    b: f64,
    /// `ln A(t, t+τ)` for the HW1F affine bond price.
    ln_a: f64,
    /// Accrual fraction τ of the coupon period (years).
    tau: f64,
    /// Deterministic projection-basis spread over the discount-curve forward.
    spread: f64,
}

impl PeriodForwardCoeffs {
    /// Reconstruct the period simple forward rate from a simulated short rate.
    ///
    /// ```text
    /// L = (1/P(t,t+τ) − 1) / τ,   P(t,t+τ) = A·exp(−B·r)
    ///   = (exp(B·r − ln A) − 1) / τ
    /// ```
    ///
    /// # Arguments
    ///
    /// * `short_rate` - Simulated instantaneous short rate at the period start,
    ///   expressed as a decimal annual rate.
    #[inline]
    #[must_use]
    pub fn simple_forward(&self, short_rate: f64) -> f64 {
        if self.tau <= 0.0 {
            return 0.0;
        }
        let inv_p = (self.b * short_rate - self.ln_a).exp();
        (inv_p - 1.0) / self.tau + self.spread
    }

    /// Zero-coupon bond price `P(t, t+τ) = A·exp(−B·r)` implied by a
    /// simulated short rate, i.e. the path discount factor over the period.
    ///
    /// # Arguments
    ///
    /// * `short_rate` - Simulated instantaneous short rate at the period
    ///   start, as a decimal annual rate.
    #[inline]
    #[must_use]
    pub fn discount_factor(&self, short_rate: f64) -> f64 {
        (self.ln_a - self.b * short_rate).exp()
    }

    /// Degenerate coefficients that reproduce a *fixed* simple forward `rate`
    /// over an accrual `tau`, independent of the short rate (`B = 0`).
    ///
    /// Used for a supplied deterministic fixing and for payoff-mechanics tests.
    /// Required curves for stochastic reconstruction must be resolved separately.
    ///
    /// # Arguments
    ///
    /// * `rate` - Supplied annual decimal simple rate held fixed on every path.
    /// * `tau` - Coupon accrual year fraction; a non-positive value makes
    ///   [`Self::simple_forward`] return zero.
    #[must_use]
    pub fn from_flat_rate(rate: f64, tau: f64) -> Self {
        // simple_forward(r) = (exp(0·r − ln_a) − 1)/τ = (exp(−ln_a) − 1)/τ.
        // Set exp(−ln_a) = 1 + rate·τ ⇒ ln_a = −ln(1 + rate·τ).
        let one_plus = (1.0 + rate * tau).max(f64::MIN_POSITIVE);
        Self {
            b: 0.0,
            ln_a: -one_plus.ln(),
            tau,
            spread: 0.0,
        }
    }

    /// Add a deterministic projection-basis spread to the reconstructed rate.
    ///
    /// # Arguments
    ///
    /// * `spread` - Annual decimal spread added to the simple forward on every simulated path.
    #[must_use]
    pub fn with_additive_spread(mut self, spread: f64) -> Self {
        self.spread = spread;
        self
    }
}

/// Builds HW1F term-forward reconstructions from the calibrated process and the
/// initial discount curve (defect M7 fix).
///
/// Holds κ, σ, and the concrete curve normalized to the model clock. For each coupon period the
/// caller asks for [`Self::period_coeffs`], which yields a [`PeriodForwardCoeffs`]
/// that the payoff stores and evaluates per path.
pub struct Hw1fTermForward<'a> {
    params: HullWhiteParams,
    discount_curve: ModelDiscountCurve<'a>,
}

impl<'a> Hw1fTermForward<'a> {
    /// Construct from the HW1F parameters and the same discount curve used to
    /// fit the short-rate dynamics.
    ///
    /// # Arguments
    ///
    /// * `hw_params` - Mean reversion per model year and absolute short-rate
    ///   volatility per square-root model year used for affine reconstruction.
    /// * `discount_curve` - Borrowed curve whose base date and day count are
    ///   mapped to the ACT/365F model clock; the borrow is retained by this object.
    /// * `as_of` - Valuation date defining model time zero and the normalization anchor.
    ///
    /// # Errors
    ///
    /// Returns an error if the curve cannot be re-based to `as_of`.
    pub fn new(
        hw_params: HullWhiteCalibrationParams,
        discount_curve: &'a dyn Discounting,
        as_of: Date,
    ) -> Result<Self> {
        let discount_curve = ModelDiscountCurve::new(discount_curve, as_of)?;
        Ok(Self {
            params: hw_params.try_into()?,
            discount_curve,
        })
    }

    /// Compute the reconstruction coefficients for a coupon period that *fixes*
    /// at `fixing_t` (years from `as_of`), spans `model_tau` years on the
    /// ACT/365F model clock, and *accrues* for `accrual_tau` years.
    ///
    /// The bond price is `P(fixing_t, fixing_t + model_tau)` on the ACT/365F
    /// model clock, while the simple forward divides `(1/P − 1)` by
    /// `accrual_tau` under the index day count.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Finite coupon fixing time in ACT/365F years from `as_of`;
    ///   negative values are clamped to 0.
    /// * `model_tau` - Finite bond maturity span in ACT/365F years from the
    ///   fixing date to the index end date; non-positive values are clamped to 0.
    /// * `accrual_tau` - Finite contractual accrual year fraction used as the
    ///   simple-forward denominator under the index day count; a non-positive
    ///   value makes [`PeriodForwardCoeffs::simple_forward`] return zero.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid times or discount factors, or a
    /// computation error for a non-finite bond-reconstruction coefficient.
    pub fn period_coeffs(
        &self,
        fixing_t: f64,
        model_tau: f64,
        accrual_tau: f64,
    ) -> Result<PeriodForwardCoeffs> {
        if !fixing_t.is_finite() || !model_tau.is_finite() || !accrual_tau.is_finite() {
            return Err(Error::Validation(
                "Hull-White fixing time, model tenor, and accrual must be finite".into(),
            ));
        }
        let t = fixing_t.max(0.0);
        let big_t = t + model_tau.max(0.0);
        let (ln_a, b) = self.bond_coeffs(t, big_t)?;
        Ok(PeriodForwardCoeffs {
            b,
            ln_a,
            tau: accrual_tau,
            spread: 0.0,
        })
    }

    /// Compute the affine coefficients `(ln A, B)` of the conditional zero-coupon bond
    /// `P(t,T) = exp(ln A − B r(t))`, using the same instantaneous forward as the fitted short rate.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite, nonnegative observation time in ACT/365F years after valuation.
    /// * `maturity` - Finite bond maturity on the same clock, at or after the observation time.
    pub fn bond_coeffs(&self, t: f64, maturity: f64) -> Result<(f64, f64)> {
        if !t.is_finite() || t < 0.0 || !maturity.is_finite() || maturity < t {
            return Err(Error::Validation(
                "Hull–White bond requires finite times with 0 ≤ observation ≤ maturity".into(),
            ));
        }
        let b = hw_b(self.params.kappa, t, maturity);
        // P(t,T) = D(T)/D(t) exp[B(f0(t)-r(t)) - B² Var(x_t)/2].
        let state_variance = self.params.state_variance(t)?;
        let ln_a = self.discount_curve.get_df(maturity)?.ln() - self.discount_curve.get_df(t)?.ln()
            + b * self.discount_curve.instantaneous_forward(t)?
            - 0.5 * b * b * state_variance;
        if !ln_a.is_finite() {
            return Err(Error::Internal(
                "non-finite fitted Hull–White bond coefficient".into(),
            ));
        }
        Ok((ln_a, b))
    }

    /// Time-zero simple forward of the discount curve over
    /// `[fixing_t, fixing_t + model_tau]` on the ACT/365F model clock,
    /// annualized by `accrual_tau` on the same re-based curve as
    /// [`Self::period_coeffs`].
    ///
    /// This is the rate the reconstruction returns in expectation, so a
    /// projection-curve basis must be measured against it.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Finite fixing time in ACT/365F years from `as_of`; negative
    ///   values are clamped to 0.
    /// * `model_tau` - Positive finite bond maturity span in ACT/365F years from
    ///   the fixing date to the index end date.
    /// * `accrual_tau` - Positive finite contractual accrual year fraction used
    ///   as the simple-forward denominator under the index day count.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid times or discount factors, or a
    /// computation error if the simple forward is non-finite.
    pub fn curve_forward(&self, fixing_t: f64, model_tau: f64, accrual_tau: f64) -> Result<f64> {
        if !fixing_t.is_finite()
            || !model_tau.is_finite()
            || model_tau <= 0.0
            || !accrual_tau.is_finite()
            || accrual_tau <= 0.0
        {
            return Err(Error::Validation(
                "Hull-White curve forward requires a finite fixing time and positive finite model tenor and accrual"
                    .into(),
            ));
        }
        let t = fixing_t.max(0.0);
        let forward =
            (self.discount_curve.get_df(t)? / self.discount_curve.get_df(t + model_tau)? - 1.0)
                / accrual_tau;
        if !forward.is_finite() {
            return Err(Error::Internal(
                "Hull-White curve forward is non-finite".into(),
            ));
        }
        Ok(forward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::Month;

    fn date(y: i32, m: Month, d: u8) -> Date {
        Date::from_calendar_date(y, m, d).expect("valid date")
    }

    /// Three percent continuous, ACT/365F, discounts rounded once to binary64.
    fn flat_curve(as_of: Date) -> DiscountCurve {
        DiscountCurve::builder("FLAT")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (1.0, 0.9704455335485082),
                (5.0, 0.8607079764250578),
                (10.0, 0.7408182206817179),
            ])
            .build()
            .expect("flat discount curve")
    }

    #[test]
    fn period_coefficients_propagate_post_anchor_curve_failures() {
        let as_of = date(2025, Month::January, 1);
        let hw = HullWhiteCalibrationParams::new(0.1, 0.01).expect("HW parameters");
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
            assert!(
                DiscountCurve::builder("INVALID")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (1.0, invalid)])
                    .build()
                    .is_err()
            );
        }
        // The first curve ends before fixing and the second before payment.
        // Both have a valid origin and reject out-of-support queries.
        for end in [(0.5, 0.9851119396030626), (1.25, 0.9631944177208218)] {
            let curve = DiscountCurve::builder("LIMITED")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
                .knots([(0.0, 1.0), end])
                .build()
                .expect("bounded curve");
            let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("valid anchor");
            assert!(reconstruction.period_coeffs(1.0, 0.5, 0.5).is_err());
            assert!(reconstruction.curve_forward(1.0, 0.5, 0.5).is_err());
        }
    }

    /// `Discounting` is a public trait, so a caller's own curve can return
    /// values the builder rejects. The anchor stays valid; the failure must
    /// surface at the forward queries through the model-clock guard.
    #[test]
    fn caller_curve_invalid_after_anchor_fails_at_forward_queries() {
        use crate::test_discounting::InvalidAfter;
        let as_of = date(2025, Month::January, 1);
        let flat = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams::new(0.1, 0.01).expect("HW parameters");
        let model_clock_guard = |result: &finstack_quant_core::Result<f64>| {
            matches!(result, Err(Error::Validation(msg))
                if msg.contains("invalid model discount factor at t="))
        };
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
            // Invalid from just after the anchor, then only after the fixing.
            for valid_until in [0.0, 1.25] {
                let curve = InvalidAfter {
                    curve: &flat,
                    valid_until,
                    df: Some(invalid),
                    forward: Some(invalid),
                };
                let clock = ModelDiscountCurve::new(&curve, as_of).expect("valid anchor");
                assert!(model_clock_guard(&clock.get_df(1.5)));
                let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("valid anchor");
                let coefficients = reconstruction.period_coeffs(1.0, 0.5, 0.5).map(|c| c.ln_a);
                assert!(
                    model_clock_guard(&coefficients),
                    "invalid={invalid} valid_until={valid_until}: {coefficients:?}"
                );
                let forward = reconstruction.curve_forward(1.0, 0.5, 0.5);
                assert!(
                    model_clock_guard(&forward),
                    "invalid={invalid} valid_until={valid_until}: {forward:?}"
                );
            }
        }
    }

    /// Valid discount factors do not excuse the remaining inputs: a
    /// non-finite instantaneous forward or an unrepresentable discount ratio
    /// from a caller's curve is reported by the reconstruction's own guards.
    #[test]
    fn caller_curve_non_finite_forward_and_ratio_are_reported() {
        use crate::test_discounting::InvalidAfter;
        let as_of = date(2025, Month::January, 1);
        let flat = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams::new(0.1, 0.01).expect("HW parameters");
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let curve = InvalidAfter {
                curve: &flat,
                valid_until: 0.0,
                df: None,
                forward: Some(invalid),
            };
            let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("valid anchor");
            let failed = reconstruction.period_coeffs(1.0, 0.5, 0.5).map(|c| c.ln_a);
            assert!(
                matches!(&failed, Err(Error::Internal(msg))
                    if msg.contains("non-finite fitted Hull–White bond coefficient")),
                "forward={invalid}: {failed:?}"
            );
        }
        // The smallest positive binary64 is an admissible discount factor
        // whose reciprocal overflows.
        let curve = InvalidAfter {
            curve: &flat,
            valid_until: 1.25,
            df: Some(f64::from_bits(1)),
            forward: None,
        };
        let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("valid anchor");
        let failed = reconstruction.curve_forward(1.0, 0.5, 0.5);
        assert!(
            matches!(&failed, Err(Error::Internal(msg))
                if msg.contains("Hull-White curve forward is non-finite")),
            "{failed:?}"
        );
    }

    #[test]
    fn period_coefficients_keep_finite_negative_fixing_and_zero_tenor_policy() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams {
            kappa: 0.0,
            sigma: 0.01,
        };
        let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("Ho-Lee limit");
        let negative = reconstruction
            .period_coeffs(-1.0, 0.5, 0.5)
            .expect("clamped fixing");
        let zero = reconstruction
            .period_coeffs(0.0, 0.5, 0.5)
            .expect("zero fixing");
        for coefficients in [negative, zero] {
            assert!((coefficients.simple_forward(0.03) - 0.030226129231437956).abs() < 1e-14);
        }
        assert_eq!(
            reconstruction
                .period_coeffs(1.0, 0.0, 0.0)
                .expect("zero tenor")
                .simple_forward(0.03),
            0.0
        );
        assert!(reconstruction.period_coeffs(f64::NAN, 0.5, 0.5).is_err());
        assert!(reconstruction.period_coeffs(1.0, f64::NAN, 0.5).is_err());
        assert!(reconstruction.period_coeffs(1.0, 0.5, f64::NAN).is_err());
        assert!(reconstruction.curve_forward(1.0, 0.0, 0.5).is_err());
        assert!(reconstruction.curve_forward(1.0, 0.5, 0.0).is_err());
    }

    #[test]
    fn term_forward_on_flat_curve_includes_state_convexity() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let coeffs = recon
            .period_coeffs(1.0, 0.5, 0.5)
            .expect("six month accrual");
        // Offline conditional Gaussian integration of the bank account and corresponding
        // half-year simple rates on a 3% FlatForward. Allow binary64 rounding.
        let curve_forward = recon.curve_forward(1.0, 0.5, 0.5).expect("curve forward");
        assert!((curve_forward - 0.030226129231437956).abs() < 1e-14);
        for (rate, bond, simple) in [
            (0.01, 0.9946386020720086, 0.010780594915223762),
            (0.03, 0.9851020652622833, 0.030246479553872607),
            (0.06, 0.9709684278015703, 0.05979920946381734),
        ] {
            assert!((coeffs.discount_factor(rate) - bond).abs() < 1e-13);
            assert!((coeffs.simple_forward(rate) - simple).abs() < 1e-13);
        }
    }

    #[test]
    fn term_forward_separates_model_clock_from_accrual_day_count() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let model_tau = 184.0 / 365.0;
        let accrual_tau = 184.0 / 360.0;
        let coeffs = recon
            .period_coeffs(1.0, model_tau, accrual_tau)
            .expect("split clock coeffs");
        let curve_forward = recon
            .curve_forward(1.0, model_tau, accrual_tau)
            .expect("split clock forward");
        // Independently computed on the 3% ACT/365F log-linear knots [1, 5] for
        // P(1, 1 + 184/365) with simple-forward denominator 184/360.
        assert!((curve_forward - 0.029813915067248627).abs() < 1e-14);
        assert!((coeffs.discount_factor(0.03) - 0.9849804649521529).abs() < 1e-14);
        assert!((coeffs.simple_forward(0.03) - 0.029834141770691644).abs() < 1e-14);
    }

    #[test]
    fn term_forward_zero_tau_is_zero() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let coeffs = recon
            .period_coeffs(1.0, 0.0, 0.0)
            .expect("valid curve coefficients");
        assert!((coeffs.simple_forward(0.05)).abs() < 1e-12);
    }
}
