//! Gaussian changes of measure for the two distinct accumulation laws.

use super::hull_white::{
    HullWhiteParams, TermCapletPeriod, affine_loading, checked_positive, scaled_exp2,
};
use finstack_quant_core::math::scaled::ScaledFloat as Scaled;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
use finstack_quant_core::{Error, Result};
use num_traits::Signed;
use std::f64::consts::{LOG2_E, SQRT_2, TAU};

/// Floating coupon law selected by the schedule owner.
#[derive(Clone, Copy, Debug)]
pub enum CouponAccumulation {
    /// A single in-advance term fixing.
    Term {
        /// Fixing in model years, between valuation and index start inclusive.
        fixing: f64,
    },
    /// Exponential of the short-rate integral over the entire accrual period.
    Continuous,
}

fn validate_dates(v: f64, f: f64, s: f64, e: f64, p: f64) -> Result<()> {
    if ![v, f, s, e, p].iter().all(|t| t.is_finite())
        || v < 0.0
        || f < v
        || s < f
        || e <= s
        || p < s
    {
        return Err(Error::Validation(
            "invalid term caplet or coupon times".into(),
        ));
    }
    Ok(())
}

impl HullWhiteParams {
    // Covariance J(v,t) of endpoint and integral noise. Factor the difference
    // B(l,t)^2 - B(r,t)^2 to retain short intervals far from the endpoint.
    pub(crate) fn integral_covariance(&self, v: f64, t: f64) -> Result<Scaled> {
        let times = self.get_times();
        let mut sum = Scaled::new(0.0);
        for (i, &sigma) in self.get_values().iter().enumerate() {
            let l = times[i].max(v);
            if l >= t {
                break;
            }
            let r = times.get(i + 1).copied().unwrap_or(t).min(t);
            if r <= l || sigma == 0.0 {
                continue;
            }
            let decay = -self.kappa() * (t - r);
            // No binary64 sigma, loading and subsequent unit conversion
            // can restore a segment beyond this binary exponent range.
            if decay * LOG2_E < -16384.0 {
                continue;
            }
            let diff = scaled_exp2(decay * LOG2_E)?.mul_scaled(Scaled::new(affine_loading(
                self.kappa(),
                l,
                r,
            )));
            let total = Scaled::new(affine_loading(self.kappa(), l, t))
                .add_scaled(Scaled::new(affine_loading(self.kappa(), r, t)));
            let s = Scaled::new(sigma);
            sum = sum.add_scaled(
                s.mul_scaled(s)
                    .mul_scaled(diff)
                    .mul_scaled(total)
                    .mul_scaled(Scaled::new(0.5)),
            );
        }
        Ok(sum)
    }

    pub(super) fn log2_loading(&self, fixing: f64, start: f64, end: f64) -> f64 {
        (-self.kappa() * (start - fixing))
            .mul_add(LOG2_E, affine_loading(self.kappa(), start, end).log2())
    }

    pub(super) fn term_shift(
        &self,
        log2_variance: f64,
        fixing: f64,
        start: f64,
        end: f64,
        payment: f64,
    ) -> f64 {
        if payment - end == 0.0 {
            return 0.0;
        }
        let magnitude = (log2_variance
            + self.log2_loading(fixing, start, end)
            + self.log2_loading(fixing, payment.min(end), payment.max(end)))
        .exp2();
        magnitude.copysign(end - payment)
    }
}

/// Payment-measure multiplier on the inception gross accumulation.
///
/// # Arguments
///
/// * `params` - Checked one-factor state, including the volatility schedule.
/// * `valuation_time` - Nonnegative observation in model years.
/// * `start` - Index start on the model clock at or after observation.
/// * `end` - Index maturity in model years, strictly after start.
/// * `payment` - Payment in model years, at or after start for a term coupon
///   or maturity for continuous accumulation.
/// * `law` - Term fixing or continuous short-rate integral. Contractual
///   overnight observation shifts and cutoffs require their own model.
pub fn hw1f_delayed_coupon_adjustment(
    params: &HullWhiteParams,
    valuation_time: f64,
    start: f64,
    end: f64,
    payment: f64,
    law: CouponAccumulation,
) -> Result<f64> {
    let shift = match law {
        CouponAccumulation::Term { fixing } => {
            validate_dates(valuation_time, fixing, start, end, payment)?;
            let Some(v) = params.log2_state_variance_between(valuation_time, fixing)? else {
                return Ok(1.0);
            };
            params.term_shift(v, fixing, start, end, payment)
        }
        CouponAccumulation::Continuous => {
            validate_dates(valuation_time, start, start, end, payment)?;
            if payment < end {
                return Err(Error::Validation(
                    "continuous accumulation cannot pay before maturity".into(),
                ));
            }
            if payment - end == 0.0 {
                return Ok(1.0);
            }
            let mut cov = params.integral_covariance(start, end)?;
            if let Some(v) = params.log2_state_variance_between(valuation_time, start)? {
                let log = v - params.kappa() * (end - start) * LOG2_E
                    + affine_loading(params.kappa(), start, end).log2();
                if log >= -16384.0 {
                    cov = cov.add_scaled(scaled_exp2(log)?);
                }
            }
            -cov.mul_scaled(Scaled::new(affine_loading(params.kappa(), end, payment)))
                .to_f64()?
        }
    };
    checked_positive(shift.exp(), "payment adjustment")
}

/// Return the exact decimal-rate bias to subtract from a simple futures rate.
///
/// # Arguments
///
/// * `params` - Gaussian model with absolute annual short-rate volatility.
/// * `valuation_time` - Nonnegative observation on the common model clock.
/// * `t_settle` - Fixing and index start in model years, at or after observation.
/// * `t_end` - Index maturity in model years, strictly after fixing.
/// * `accrual` - Finite positive contractual index year fraction.
/// * `futures_rate` - Finite signed simple decimal quote with positive gross accumulation.
pub fn hw1f_convexity_adjustment(
    params: &HullWhiteParams,
    valuation_time: f64,
    t_settle: f64,
    t_end: f64,
    accrual: f64,
    futures_rate: f64,
) -> Result<f64> {
    validate_dates(valuation_time, t_settle, t_settle, t_end, t_end)?;
    if !accrual.is_finite() || accrual <= 0.0 || !futures_rate.is_finite() {
        return Err(Error::Validation("invalid futures accrual or quote".into()));
    }
    let tau = rational(accrual)?;
    let gross = rational(1.0)? + &tau * rational(futures_rate)?;
    if !gross.is_positive() {
        return Err(Error::Validation(
            "futures accumulation must be positive".into(),
        ));
    }
    let Some(log_v) = params.log2_state_variance_between(valuation_time, t_settle)? else {
        return Ok(0.0);
    };
    let b = Scaled::new(affine_loading(params.kappa(), t_settle, t_end));
    let z = b.mul_scaled(
        params
            .integral_covariance(valuation_time, t_settle)?
            .add_scaled(b.mul_scaled(scaled_exp2(log_v)?)),
    );
    let fraction = match z.to_f64() {
        Ok(value) if value < f64::MIN_POSITIVE => z.to_rational()?,
        Ok(value) => rational(-(-value).exp_m1())?,
        // z is positive. A value above the binary64 range saturates 1-exp(-z).
        Err(_) => rational(1.0)?,
    };
    checked_positive(rational_to_f64(&(gross * fraction / tau))?, "futures bias")
}

/// Price-equivalent ATM annual Normal volatility for a term-index coupon.
///
/// # Arguments
///
/// * `params` - Checked mean reversion and absolute volatility schedule.
/// * `period` - Positive fixing time and qualified projection factors on
///   the valuation clock. The payment discount cancels from the replay.
/// * `price_abs_tol` - Nonnegative absolute tolerance in undiscounted premium per unit notional.
/// * `price_rel_tol` - Strictly between zero and one, relative to the same Black premium.
pub fn hw1f_caplet_forward_rate_normal_vol(
    params: &HullWhiteParams,
    period: &TermCapletPeriod,
    price_abs_tol: f64,
    price_rel_tol: f64,
) -> Result<f64> {
    let &TermCapletPeriod {
        pf_start,
        pf_end,
        pd_pay,
        t_fix,
        t_start,
        t_end,
        t_pay,
        accrual,
    } = period;
    validate_dates(0.0, t_fix, t_start, t_end, t_pay)?;
    if t_fix <= 0.0
        || ![pf_start, pf_end, pd_pay, accrual]
            .iter()
            .all(|x| x.is_finite() && *x > 0.0)
        || !price_abs_tol.is_finite()
        || price_abs_tol < 0.0
        || !(price_rel_tol > 0.0 && price_rel_tol < 1.0)
    {
        return Err(Error::Validation(
            "invalid ATM caplet fixing, factors, accrual or replay tolerances".into(),
        ));
    }
    let Some(v) = params.log2_state_variance_between(0.0, t_fix)? else {
        return Ok(0.0);
    };
    let shift = params.term_shift(v, t_fix, t_start, t_end, t_pay);
    let q_log = 0.5 * v + params.log2_loading(t_fix, t_start, t_end);
    let sqrt_tau = rational(TAU.sqrt())?;
    let fraction = if q_log < -27.0 {
        // The first omitted relative term q²/24 is below binary64 precision.
        scaled_exp2(q_log)?.to_rational()? / &sqrt_tau
    } else {
        rational(libm::erf(q_log.exp2() * (0.5 / SQRT_2)))?
    };
    let target = rational(pf_start)? / rational(pf_end)?
        * scaled_exp2(shift * LOG2_E)?.to_rational()?
        * fraction;
    let scale = rational(accrual)? * rational(t_fix.sqrt())? / sqrt_tau;
    let candidate = checked_positive(
        rational_to_f64(&(&target / &scale))?,
        "ATM Normal volatility",
    )?;
    let residual = (rational(candidate)? * scale - &target).abs();
    if residual > rational(price_abs_tol)? || residual > target * rational(price_rel_tol)? {
        return Err(Error::Internal("ATM Normal premium failed replay".into()));
    }
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Offline Decimal(90) integration of the OU kernels, explicitly
    // differencing the two B values and integrating each volatility segment.
    #[test]
    fn term_and_continuous_payment_measures_are_distinct() {
        let model = HullWhiteParams::constant(0.07, 0.025).unwrap();
        let term = CouponAccumulation::Term { fixing: 2.0 };
        for (payment, reference) in [
            (2.5, 1.0000103237747557),
            (2.52, 1.0),
            (2.72, 0.9998975590784231),
        ] {
            let adjustment =
                hw1f_delayed_coupon_adjustment(&model, 0.0, 2.02, 2.52, payment, term).unwrap();
            assert!((adjustment - reference).abs() < 1e-15);
        }
        let integral = CouponAccumulation::Continuous;
        let adjustment =
            hw1f_delayed_coupon_adjustment(&model, 0.5, 2.02, 2.52, 2.72, integral).unwrap();
        assert!((adjustment - 0.9999043864324954).abs() < 1e-15);
        assert!(hw1f_delayed_coupon_adjustment(&model, 0.5, 2.02, 2.52, 2.50, integral).is_err());
        assert!(hw1f_delayed_coupon_adjustment(&model, 2.01, 2.02, 2.52, 2.52, term).is_err());
    }

    #[test]
    fn scheduled_futures_integrate_all_segments() {
        let model = HullWhiteParams::piecewise(
            0.18,
            vec![0.0, 0.4, 1.7, 3.1],
            vec![0.006, 0.022, 0.011, 0.016],
        )
        .unwrap();
        let adjustment = hw1f_convexity_adjustment(&model, 0.0, 5.0, 5.25, 0.25, 0.06).unwrap();
        assert!((adjustment - 0.0015671461856781956).abs() < 1e-15);
    }
}
