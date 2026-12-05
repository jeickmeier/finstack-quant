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
    /// at `fixing_t` (years from `as_of`) and *accrues* for `tau` years.
    ///
    /// The simple forward applies to the bond `P(fixing_t, fixing_t + tau)`.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Finite coupon fixing time in years from the curve `as_of` date; negative values
    ///   are clamped to 0.
    /// * `tau` - Finite accrual year fraction of the coupon period; non-positive values are clamped to 0.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid times or discount factors, or a
    /// computation error for a non-finite bond-reconstruction coefficient.
    pub fn period_coeffs(&self, fixing_t: f64, tau: f64) -> Result<PeriodForwardCoeffs> {
        if !fixing_t.is_finite() || !tau.is_finite() {
            return Err(Error::Validation(
                "Hull-White fixing time and accrual must be finite".into(),
            ));
        }
        let t = fixing_t.max(0.0);
        let big_t = t + tau.max(0.0);
        let (ln_a, b) = self.bond_coeffs(t, big_t)?;
        Ok(PeriodForwardCoeffs {
            b,
            ln_a,
            tau,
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
    /// `[fixing_t, fixing_t + tau]`, on the same model clock and re-based
    /// curve as [`Self::period_coeffs`].
    ///
    /// This is the rate the reconstruction returns in expectation, so a
    /// projection-curve basis must be measured against it.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Finite fixing time in ACT/365F years from `as_of`; negative
    ///   values are clamped to 0.
    /// * `tau` - Positive finite rate tenor in years.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid times or discount factors, or a
    /// computation error if the simple forward is non-finite.
    pub fn curve_forward(&self, fixing_t: f64, tau: f64) -> Result<f64> {
        if !fixing_t.is_finite() || !tau.is_finite() || tau <= 0.0 {
            return Err(Error::Validation(
                "Hull-White curve forward requires a finite fixing time and positive finite tenor"
                    .into(),
            ));
        }
        let t = fixing_t.max(0.0);
        let forward =
            (self.discount_curve.get_df(t)? / self.discount_curve.get_df(t + tau)? - 1.0) / tau;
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

    /// Flat-curve discount factor closure for analytical cross-checks.
    fn flat_curve(as_of: Date, rate: f64) -> DiscountCurve {
        DiscountCurve::builder("FLAT")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (1.0, (-rate).exp()),
                (5.0, (-rate * 5.0).exp()),
                (10.0, (-rate * 10.0).exp()),
            ])
            .build()
            .expect("flat discount curve")
    }

    struct InvalidAfterAnchor {
        id: finstack_quant_core::types::CurveId,
        as_of: Date,
        valid_until: f64,
        invalid: f64,
    }

    impl Discounting for InvalidAfterAnchor {
        fn id(&self) -> &finstack_quant_core::types::CurveId {
            &self.id
        }
        fn base_date(&self) -> Date {
            self.as_of
        }
        fn df(&self, time: f64) -> finstack_quant_core::Result<f64> {
            Ok(if time <= self.valid_until {
                (-0.03 * time).exp()
            } else {
                self.invalid
            })
        }
        fn instantaneous_forward(&self, time: f64) -> finstack_quant_core::Result<f64> {
            Ok(if time <= self.valid_until {
                0.03
            } else {
                self.invalid
            })
        }
    }

    #[test]
    fn initial_rate_and_period_coefficients_propagate_post_anchor_curve_failures() {
        let as_of = date(2025, Month::January, 1);
        let hw = HullWhiteCalibrationParams::new(0.1, 0.01).expect("HW parameters");
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
            let curve = InvalidAfterAnchor {
                id: "BROKEN".into(),
                as_of,
                valid_until: 0.0,
                invalid,
            };
            // The anchor is valid; failure must be detected at actual forward queries.
            assert!(ModelDiscountCurve::new(&curve, as_of).is_ok());
            let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("valid anchor");
            assert!(reconstruction.period_coeffs(1.0, 0.5).is_err());
            assert!(reconstruction.curve_forward(1.0, 0.5).is_err());
            let later_failure = InvalidAfterAnchor {
                valid_until: 1.25,
                ..curve
            };
            let reconstruction =
                Hw1fTermForward::new(hw, &later_failure, as_of).expect("valid anchor");
            assert!(reconstruction.period_coeffs(1.0, 0.5).is_err());
            assert!(reconstruction.curve_forward(1.0, 0.5).is_err());
        }
    }

    #[test]
    fn period_coefficients_keep_finite_negative_fixing_and_zero_tenor_policy() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of, 0.03);
        let hw = HullWhiteCalibrationParams {
            kappa: 0.0,
            sigma: 0.01,
        };
        let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("Ho-Lee limit");
        let negative = reconstruction
            .period_coeffs(-1.0, 0.5)
            .expect("clamped fixing");
        let zero = reconstruction.period_coeffs(0.0, 0.5).expect("zero fixing");
        assert_eq!(negative.simple_forward(0.03), zero.simple_forward(0.03));
        assert_eq!(
            reconstruction
                .period_coeffs(1.0, 0.0)
                .expect("zero tenor")
                .simple_forward(0.03),
            0.0
        );
        assert!(reconstruction.period_coeffs(f64::NAN, 0.5).is_err());
        assert!(reconstruction.curve_forward(1.0, 0.0).is_err());
    }

    /// On a *flat* curve the HW1F term forward must equal the curve's own
    /// simple forward (≈ the continuously-compounded flat rate, up to the
    /// simple-vs-continuous and HW1F-convexity corrections), when evaluated at
    /// the short rate equal to that flat rate.
    #[test]
    fn term_forward_on_flat_curve_matches_flat_rate() {
        let as_of = date(2025, Month::January, 1);
        let rate = 0.03_f64;
        let curve = flat_curve(as_of, rate);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");

        // 6-month period fixing at t = 1y. On a flat curve r(t) ≡ rate keeps
        // the bond at its forward value; the simple forward over [1, 1.5] is
        // (e^{rate·0.5} − 1)/0.5 ≈ 3.02%.
        let tau = 0.5_f64;
        let coeffs = recon
            .period_coeffs(1.0, tau)
            .expect("valid curve coefficients");
        let fwd = coeffs.simple_forward(rate);
        let expected_simple = ((rate * tau).exp() - 1.0) / tau;
        assert!(
            (fwd - expected_simple).abs() < 5e-4,
            "flat-curve term forward {fwd:.6} should match simple forward {expected_simple:.6}"
        );
    }

    #[test]
    fn term_forward_zero_tau_is_zero() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of, 0.03);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let coeffs = recon
            .period_coeffs(1.0, 0.0)
            .expect("valid curve coefficients");
        assert!((coeffs.simple_forward(0.05)).abs() < 1e-12);
    }

    /// The reconstructed forward rises with the short rate (B(t,T) > 0 ⇒
    /// 1/P is monotone increasing in r).
    #[test]
    fn term_forward_is_increasing_in_short_rate() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of, 0.03);
        let hw = HullWhiteCalibrationParams::new(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let coeffs = recon
            .period_coeffs(1.0, 0.5)
            .expect("valid curve coefficients");
        let lo = coeffs.simple_forward(0.01);
        let hi = coeffs.simple_forward(0.06);
        assert!(hi > lo, "forward must increase with r: lo={lo}, hi={hi}");
    }
}
