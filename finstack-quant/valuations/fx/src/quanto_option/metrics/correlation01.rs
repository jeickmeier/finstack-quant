//! Correlation sensitivity calculator for quanto options.
//!
//! Uses a symmetric boundary-aware central finite difference across interior
//! correlations `(-1, 1)` (scaled to one correlation percentage point) and the
//! exact analytic inward derivative at the `ρ = ±1` boundaries where a two-sided
//! bump cannot remain in `[-1, 1]`.

use crate::quanto_option::QuantoOption;
use crate::quanto_option::pricer::{collect_quanto_inputs, payoff_scale};
use finstack_quant_core::Result;
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{CORRELATION_BUMP, MetricCalculator, MetricContext};

/// Correlation01 calculator for quanto options.
pub struct Correlation01Calculator;

impl MetricCalculator for Correlation01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &QuantoOption = context.instrument_as()?;
        let as_of = context.as_of;

        if crate::market_inputs::greeks_expired(option.day_count, as_of, option.expiry)? {
            return Ok(0.0);
        }

        let rho = option.correlation;
        if !rho.is_finite() || !(-1.0..=1.0).contains(&rho) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption {}: correlation must be in [-1, 1], got {rho}",
                option.id
            )));
        }

        // Symmetric, boundary-aware bump: shrink the half-width so both bumped
        // correlations remain within [-1, 1]. The denominator below matches.
        let half_bump = CORRELATION_BUMP.min(1.0 - rho).min(1.0 + rho).max(0.0);
        if half_bump <= 0.0 {
            // Exact analytic inward derivative at ρ = ±1:
            // F_q = S * exp(foreign_log_carry - ρ σ_E σ_FX T)
            // Call: ∂V/∂ρ = -σ_E σ_FX T * DF_d * F_q * N(d1)
            // Put:  ∂V/∂ρ = +σ_E σ_FX T * DF_d * F_q * N(-d1)
            let (params, _, _) = collect_quanto_inputs(option, &context.curves, as_of)?;
            let sigma_eq = params.volatility;
            let sigma_fx = params.fx_volatility;
            let t = params.time;
            if sigma_eq == 0.0 || sigma_fx == 0.0 || t == 0.0 {
                return Ok(0.0);
            }
            let log_fwd =
                params.spot.ln() + params.foreign_log_carry - rho * sigma_eq * sigma_fx * t;
            let fwd = log_fwd.exp();
            let sd = sigma_eq * t.sqrt();
            let d1 = (log_fwd - params.strike.ln() + 0.5 * sd * sd) / sd;
            let dv_drho = match params.option_type {
                OptionType::Call => {
                    -sigma_eq * sigma_fx * t * params.payment_df * fwd * norm_cdf(d1)?
                }
                OptionType::Put => {
                    sigma_eq * sigma_fx * t * params.payment_df * fwd * norm_cdf(-d1)?
                }
            };
            return Ok(option.position.sign() * dv_drho * payoff_scale(option)? * CORRELATION_BUMP);
        }

        let mut option_up = option.clone();
        option_up.correlation = rho + half_bump;
        let pv_up = option_up.value(&context.curves, as_of)?.amount();

        let mut option_down = option.clone();
        option_down.correlation = rho - half_bump;
        let pv_down = option_down.value(&context.curves, as_of)?.amount();

        // Report the PV change for one correlation percentage point. Near a
        // boundary the actual bump can be smaller, so recover the local
        // derivative and rescale it to the public one-point unit.
        Ok((pv_up - pv_down) / (2.0 * half_bump) * CORRELATION_BUMP)
    }
}
