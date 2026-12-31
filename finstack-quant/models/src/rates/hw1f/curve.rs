//! Conditional bond and coupon-rate reconstruction on the fitted discount curve.

use crate::rates::clock::ModelDiscountCurve;
use crate::rates::hull_white::{HullWhiteParams, hw_b};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};

/// Either a literal known fixing or an affine log accumulation prepared
/// for the actual index interval and a particular discount curve.
#[derive(Debug, Clone, Copy)]
pub struct PeriodForwardCoeffs(Fixing);

#[derive(Debug, Clone, Copy)]
enum Fixing {
    Known(f64),
    Live {
        loading: f64,
        forward: f64,
        log_gross: f64,
        tau: f64,
    },
}

impl PeriodForwardCoeffs {
    /// Reconstruct an annual decimal simple fixing, preserving the positive gross boundary.
    ///
    /// # Arguments
    ///
    /// * `short_rate` - Finite instantaneous annual decimal rate on this path at fixing.
    ///   Ignored for a literal known fixing.
    pub fn simple_forward(&self, short_rate: f64) -> Result<f64> {
        match self.0 {
            Fixing::Known(rate) => Ok(rate),
            Fixing::Live {
                loading,
                forward,
                log_gross,
                tau,
            } => {
                if !short_rate.is_finite() {
                    return Err(Error::Validation("nonfinite fixing short rate".into()));
                }
                simple_rate(loading.mul_add(short_rate - forward, log_gross), tau)
            }
        }
    }

    /// Retain an observed fixing directly, without constructing a synthetic discount bond.
    ///
    /// # Arguments
    ///
    /// * `rate` - Finite signed annual decimal index rate.
    pub fn known(rate: f64) -> Result<Self> {
        if !rate.is_finite() {
            return Err(Error::Validation("nonfinite known term fixing".into()));
        }
        Ok(Self(Fixing::Known(rate)))
    }
}

fn simple_rate(log_gross: f64, tau: f64) -> Result<f64> {
    let growth = log_gross.exp_m1();
    let rate = if growth.is_finite() {
        growth / tau
    } else {
        (log_gross - tau.ln()).exp() - 1.0 / tau
    };
    if !rate.is_finite()
        || growth <= -1.0
        || rate.mul_add(tau, 1.0) <= 0.0
        || (rate == 0.0 && log_gross != 0.0)
    {
        return Err(Error::Internal(
            "Hull-White curve forward is non-finite or outside the positive gross domain".into(),
        ));
    }
    Ok(rate)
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
    ///   volatility schedule per square-root model year used for affine reconstruction.
    /// * `discount_curve` - Borrowed curve whose base date and day count are
    ///   mapped to the ACT/365F model clock; the borrow is retained by this object.
    /// * `as_of` - Valuation date defining model time zero and the normalization anchor.
    ///
    /// # Errors
    ///
    /// Returns an error if the curve cannot be re-based to `as_of`.
    pub fn new(
        hw_params: HullWhiteParams,
        discount_curve: &'a dyn Discounting,
        as_of: Date,
    ) -> Result<Self> {
        let discount_curve = ModelDiscountCurve::new(discount_curve, as_of)?;
        Ok(Self {
            params: hw_params,
            discount_curve,
        })
    }

    /// Prepare an in-advance single-curve observation whose fixing is at index start.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Nonnegative fixing and effective time in ACT/365F years.
    /// * `maturity` - Actual index maturity in ACT/365F years, strictly after fixing.
    /// * `accrual_tau` - Positive contractual index accrual under the index day count.
    pub fn period_coeffs(
        &self,
        fixing_t: f64,
        maturity: f64,
        accrual_tau: f64,
    ) -> Result<PeriodForwardCoeffs> {
        let gross = self.discount_curve.log_ratio(fixing_t, maturity)?;
        self.prepare(fixing_t, fixing_t, maturity, accrual_tau, gross)
    }

    /// Prepare a live term fixing using a multiplicative basis on gross accumulation.
    ///
    /// # Arguments
    ///
    /// * `fixing` - Nonnegative observation time on the ACT/365F model clock.
    /// * `start` - Actual index effective time on that clock, at or after fixing.
    /// * `end` - Actual index maturity in model years, strictly after start.
    /// * `accrual` - Positive contractual index year fraction, independent of coupon accrual.
    /// * `projection` - Positive inception projection factors at index start and end,
    ///   admitted by the index curve on its own date clock.
    pub fn projected_period(
        &self,
        fixing: f64,
        start: f64,
        end: f64,
        accrual: f64,
        projection: (f64, f64),
    ) -> Result<PeriodForwardCoeffs> {
        let gross =
            finstack_quant_core::math::stable_positive_log_ratio(projection.0, projection.1)?;
        self.prepare(fixing, start, end, accrual, gross)
    }

    fn prepare(
        &self,
        fixing: f64,
        start: f64,
        end: f64,
        tau: f64,
        gross: f64,
    ) -> Result<PeriodForwardCoeffs> {
        if ![fixing, start, end, tau].iter().all(|t| t.is_finite())
            || fixing < 0.0
            || start < fixing
            || end <= start
            || tau <= 0.0
        {
            return Err(Error::Validation(
                "invalid Hull-White fixing, index interval or accrual".into(),
            ));
        }
        let k = self.params.kappa;
        let loading = (-k * (start - fixing)).exp() * hw_b(k, start, end)?;
        let forward = self.discount_curve.instantaneous_forward(fixing)?;
        let sum = hw_b(k, fixing, start)? + hw_b(k, fixing, end)?;
        let log_gross = (0.5 * loading * sum).mul_add(self.params.state_variance(fixing)?, gross);
        if loading <= 0.0 || !log_gross.is_finite() || !forward.is_finite() {
            return Err(Error::Internal(
                "non-finite fitted Hull–White term coefficient or lost loading".into(),
            ));
        }
        Ok(PeriodForwardCoeffs(Fixing::Live {
            loading,
            forward,
            log_gross,
            tau,
        }))
    }

    /// Conditional discount bond price per unit face on the original short-rate coordinate.
    ///
    /// # Arguments
    ///
    /// * `t` - Nonnegative observation in ACT/365F model years.
    /// * `maturity` - Bond payment time in model years at or after observation.
    /// * `short_rate` - Finite observed instantaneous annual decimal rate.
    pub fn bond_price(&self, t: f64, maturity: f64, short_rate: f64) -> Result<f64> {
        if !short_rate.is_finite()
            || !t.is_finite()
            || t < 0.0
            || !maturity.is_finite()
            || maturity < t
        {
            return Err(Error::Validation(
                "invalid Hull-White bond observation or maturity".into(),
            ));
        }
        let ratio = self.discount_curve.log_ratio(maturity, t)?;
        if maturity - t == 0.0 {
            return Ok(1.0);
        }
        let q = self.params.bond_vol(0.0, t, maturity)?;
        let price = hw_b(self.params.kappa, t, maturity)?
            .mul_add(
                self.discount_curve.instantaneous_forward(t)? - short_rate,
                ratio - 0.5 * q * q,
            )
            .exp();
        if !price.is_finite() || price <= 0.0 {
            return Err(Error::Internal(
                "conditional bond outside numerical range".into(),
            ));
        }
        Ok(price)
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
        let b = hw_b(self.params.kappa, t, maturity)?;
        // P(t,T) = D(T)/D(t) exp[B(f0(t)-r(t)) - B² Var(x_t)/2].
        let ratio = self.discount_curve.log_ratio(maturity, t)?;
        if maturity - t == 0.0 {
            return Ok((0.0, 0.0));
        }
        let q = self.params.bond_vol(0.0, t, maturity)?;
        let ln_a = b.mul_add(
            self.discount_curve.instantaneous_forward(t)?,
            ratio - 0.5 * q * q,
        );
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
    /// This is the payment-at-end expectation under the end-forward measure.
    ///
    /// # Arguments
    ///
    /// * `fixing_t` - Finite nonnegative fixing time in ACT/365F years from `as_of`.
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
        let end = fixing_t + model_tau;
        if end <= fixing_t {
            return Err(Error::Validation("nonpositive index time span".into()));
        }
        simple_rate(self.discount_curve.log_ratio(fixing_t, end)?, accrual_tau)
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
        let hw = HullWhiteParams::constant(0.1, 0.01).expect("HW parameters");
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
            let reconstruction =
                Hw1fTermForward::new(hw.clone(), &curve, as_of).expect("valid anchor");
            assert!(reconstruction.period_coeffs(1.0, 1.5, 0.5).is_err());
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
        let hw = HullWhiteParams::constant(0.1, 0.01).expect("HW parameters");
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
                let reconstruction =
                    Hw1fTermForward::new(hw.clone(), &curve, as_of).expect("valid anchor");
                let coefficients = reconstruction
                    .period_coeffs(1.0, 1.5, 0.5)
                    .and_then(|c| c.simple_forward(0.03));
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
        let hw = HullWhiteParams::constant(0.1, 0.01).expect("HW parameters");
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let curve = InvalidAfter {
                curve: &flat,
                valid_until: 0.0,
                df: None,
                forward: Some(invalid),
            };
            let reconstruction =
                Hw1fTermForward::new(hw.clone(), &curve, as_of).expect("valid anchor");
            let failed = reconstruction
                .period_coeffs(1.0, 1.5, 0.5)
                .and_then(|c| c.simple_forward(0.03));
            assert!(
                matches!(&failed, Err(Error::Internal(msg))
                    if msg.contains("non-finite fitted Hull–White term coefficient")),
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
    fn period_coefficients_reject_negative_fixings_and_empty_periods() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteParams::constant(0.0, 0.01).unwrap();
        let reconstruction = Hw1fTermForward::new(hw, &curve, as_of).expect("Ho-Lee limit");
        assert!(reconstruction.period_coeffs(-1.0, 0.5, 0.5).is_err());
        assert!(reconstruction.period_coeffs(1.0, 1.0, 0.5).is_err());
        let zero = reconstruction.period_coeffs(0.0, 0.5, 0.5).unwrap();
        assert!((zero.simple_forward(0.03).unwrap() - 0.030226129231437956).abs() < 1e-14);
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
        let hw = HullWhiteParams::constant(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let coeffs = recon
            .period_coeffs(1.0, 1.5, 0.5)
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
            assert!((recon.bond_price(1.0, 1.5, rate).unwrap() - bond).abs() < 1e-13);
            assert!((coeffs.simple_forward(rate).unwrap() - simple).abs() < 1e-13);
        }
    }

    #[test]
    fn term_forward_separates_model_clock_from_accrual_day_count() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteParams::constant(0.15, 0.01).expect("hw");
        let recon = Hw1fTermForward::new(hw, &curve, as_of).expect("recon");
        let model_tau = 184.0 / 365.0;
        let accrual_tau = 184.0 / 360.0;
        let coeffs = recon
            .period_coeffs(1.0, 1.5041095890410958, accrual_tau)
            .expect("split clock coeffs");
        let curve_forward = recon
            .curve_forward(1.0, model_tau, accrual_tau)
            .expect("split clock forward");
        // Independently computed on the 3% ACT/365F log-linear knots [1, 5] for
        // P(1, 1 + 184/365) with simple-forward denominator 184/360.
        assert!((curve_forward - 0.029813915067248627).abs() < 1e-14);
        assert!(
            (recon.bond_price(1.0, 1.5041095890410958, 0.03).unwrap() - 0.9849804649521529).abs()
                < 1e-14
        );
        assert!((coeffs.simple_forward(0.03).unwrap() - 0.029834141770691644).abs() < 1e-14);
    }

    #[test]
    fn lagged_term_fixing_uses_multiplicative_basis_and_contractual_accrual() {
        let as_of = date(2025, Month::January, 1);
        let curve = flat_curve(as_of);
        let hw = HullWhiteParams::constant(0.07, 0.025).unwrap();
        let recon = Hw1fTermForward::new(hw, &curve, as_of).unwrap();
        // Record 24, independent conditional bond ratio with two-day fixing lag.
        let projection = recon
            .projected_period(
                2.0,
                2.0054794520547947,
                2.254794520547945,
                0.25277777777777777,
                (1.0088472222222222, 1.0),
            )
            .unwrap();
        let rate = projection.simple_forward(0.041088473894012364).unwrap();
        assert!((rate - 0.046087477245).abs() < 1e-12);
        assert!(projection.simple_forward(f64::NAN).is_err());
        assert!(projection.simple_forward(-1e3).is_err());
        assert!(recon.period_coeffs(1.0, 1.5, 0.0).is_err());
        assert!(PeriodForwardCoeffs::known(f64::INFINITY).is_err());
        assert_eq!(
            PeriodForwardCoeffs::known(-2.0)
                .unwrap()
                .simple_forward(0.0)
                .unwrap(),
            -2.0
        );
    }
}
