//! Cash sensitivities of projected coupons under a fixed volatility quote.

use crate::cap_floor::CapFloor;
use crate::cap_floor::pricing::pricer::resolve_caplet_volatility;
use crate::cap_floor::pricing::projection::{UnpaidCaplet, unpaid_caplets};
use finstack_quant_core::math::special_functions::log_norm_cdf;
use finstack_quant_core::validation::{validate_f64_finite, validate_f64_positive};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_valuations_core::metrics::MetricContext;

/// One live coupon. Only the requested cash derivative needs to be representable.
/// Keep the projection and contract scales inside the Gaussian tail calculation.
pub(super) struct CapletInputs {
    d: f64,
    side: f64,
    log_weight: f64,
    log_level: f64,
    log_sd: f64,
    sqrt_time: f64,
    vega_increment: f64,
    forward_sensitivity: f64,
    forward_second_sensitivity: f64,
}

impl CapletInputs {
    fn log_weighted_density(&self) -> f64 {
        self.log_weight - 0.5 * self.d * self.d - 0.5 * std::f64::consts::TAU.ln()
    }

    fn projected_delta(&self, sensitivity: f64) -> Result<f64> {
        if sensitivity == 0.0 {
            return Ok(0.0);
        }
        let log_delta =
            log_norm_cdf(self.side * self.d)? + self.log_weight + sensitivity.abs().ln();
        Ok(log_delta.exp().copysign(self.side * sensitivity))
    }

    pub(super) fn delta(&self) -> Result<f64> {
        self.projected_delta(self.forward_sensitivity)
    }

    pub(super) fn gamma(&self) -> Result<f64> {
        // Second derivative of premium(F(x)), including the curvature
        // of compounded overnight coupons under a parallel projection bump.
        let log_gamma = self.log_weighted_density() - self.log_level - self.log_sd
            + 2.0 * self.forward_sensitivity.abs().ln();
        Ok(log_gamma.exp() + self.projected_delta(self.forward_second_sensitivity)?)
    }

    pub(super) fn vega(&self) -> Result<f64> {
        // Explicit reporting increment: 1 bp (0.0001) for Normal vol, 1 vol point (0.01)
        // for Black / shifted Black (Rec 06 Cl. 4).
        let vega = (self.log_weighted_density()
            + self.log_level
            + (self.vega_increment * self.sqrt_time).ln())
        .exp();
        validate_f64_finite(vega, "caplet cash vega")?;
        Ok(vega)
    }
}

/// Sum a single requested cash sensitivity across all live coupons.
///
/// Coupon, fixing, and payment inputs come from the same canonical projection
/// used by pricing and implied-volatility inversion. For term indices this uses
/// the reset date; for compounded overnight coupons it uses the last distinct
/// contractual observation after lookback, observation shift, or cutoff.
pub(super) fn aggregate_over_caplets(
    option: &CapFloor,
    context: &MetricContext,
    measure: fn(&CapletInputs) -> Result<f64>,
) -> Result<f64> {
    let side = if option.rate_option_type.is_cap() {
        1.0
    } else {
        -1.0
    };
    let log_notional = option.notional.amount().ln();
    let mut sum = 0.0;
    for caplet in unpaid_caplets(option, context.curves.as_ref(), context.as_of)? {
        let UnpaidCaplet {
            inputs: resolved_inputs,
            forward,
            strike,
        } = caplet?;
        let projection = &resolved_inputs.coupon;
        if projection.payment_date <= context.as_of {
            continue;
        }
        if projection.fixing_date <= context.as_of {
            continue;
        }

        let time_to_fixing = resolved_inputs.time_to_fixing;
        let df = resolved_inputs.discount_factor;
        let quote =
            resolve_caplet_volatility(option, context.curves.as_ref(), time_to_fixing, strike)?;
        let (level, exercise) = quote.model_rates(forward, strike)?;
        if quote.sigma == 0.0 || time_to_fixing == 0.0 {
            return Err(Error::Validation(
                "live caplet quote Greeks are unavailable at zero volatility or expiry".into(),
            ));
        }
        let sqrt_time = time_to_fixing.sqrt();
        let sd = quote.sigma * sqrt_time;
        validate_f64_positive(sd, "caplet standard deviation")?;
        let (d, log_level) = match quote.convention {
            VolatilityConvention::Normal => ((forward - strike) / sd, 0.0),
            VolatilityConvention::Lognormal | VolatilityConvention::ShiftedLognormal { .. } => {
                validate_f64_finite(level, "caplet displaced forward")?;
                validate_f64_finite(exercise, "caplet displaced strike")?;
                // Keep the original spread when displacement rounds the legs together.
                let relative = (forward - strike) / exercise;
                let m = if relative.abs() < 0.5 {
                    relative.ln_1p()
                } else {
                    level.ln() - exercise.ln()
                };
                (m / sd + 0.5 * sd, level.ln())
            }
        };
        let vega_increment = match quote.convention {
            VolatilityConvention::Normal => finstack_quant_core::math::units::ONE_BASIS_POINT,
            VolatilityConvention::Lognormal | VolatilityConvention::ShiftedLognormal { .. } => 0.01,
        };
        sum += measure(&CapletInputs {
            d,
            side,
            log_weight: log_notional + projection.accrual_year_fraction.ln() + df.ln(),
            log_level,
            log_sd: sd.ln(),
            sqrt_time,
            vega_increment,
            forward_sensitivity: projection.parallel_forward_sensitivity,
            forward_second_sensitivity: projection.parallel_forward_second_sensitivity,
        })?;
    }
    validate_f64_finite(sum, "aggregated cap/floor cash sensitivity")?;
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_tail_is_scaled_before_rounding_cash_sensitivity() {
        // At z = -38.6 both Φ(z) and φ(z) round to zero in binary64.
        // References use the analytical density and the Gaussian Mills ratio
        // evaluated at 55 decimal digits before applying the cash weight.
        let coupon = CapletInputs {
            d: -38.6,
            side: 1.0,
            log_weight: 1e20_f64.ln(),
            log_level: 0.0,
            log_sd: 0.0,
            sqrt_time: 1.0,
            vega_increment: 0.01,
            forward_sensitivity: 1.0,
            forward_second_sensitivity: 0.0,
        };
        for (actual, expected) in [
            (coupon.delta().unwrap(), 2.973_915_604_469_817e-306),
            (coupon.gamma().unwrap(), 1.148_700_837_054_442_5e-304),
            (coupon.vega().unwrap(), 1.148_700_837_054_442_6e-306),
        ] {
            assert!((actual / expected - 1.0).abs() < 1e-11);
        }
        let deep_itm = CapletInputs { d: 58.36, ..coupon };
        assert!((deep_itm.delta().unwrap() / 1e20 - 1.0).abs() < 1e-12);
        assert_eq!(deep_itm.gamma().unwrap().to_bits(), 0);
        assert_eq!(deep_itm.vega().unwrap().to_bits(), 0);
    }
}
