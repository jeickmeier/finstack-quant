//! Interest rate convexity and cross-gamma calculators for interest rate swaps.
//!
//! # IR Convexity (Parallel Gamma)
//!
//! Second derivative of PV with respect to parallel rate curve shifts:
//! ```text
//! IR Convexity = d²PV / dr² ≈ (PV(+h) + PV(-h) - 2×PV_base) / h²
//! ```
//!
//! # Cross-Gamma (Discount vs Forward)
//!
//! Mixed second derivative measuring how DV01 changes when the other curve moves:
//! ```text
//! CrossGamma = d²PV / (dr_disc × dr_fwd)
//!            ≈ (PV(d+,f+) - PV(d+,f-) - PV(d-,f+) + PV(d-,f-)) / (4 × h_d × h_f)
//! ```
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives*. Chapter 7. `docs/REFERENCES.md#hull-options-futures`
//! - Tuckman, B., & Serrat, A. (2011). *Fixed Income Securities*. Chapter 5. `docs/REFERENCES.md#tuckman-serrat-fixed-income`

use crate::irs::InterestRateSwap;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Parallel IR convexity (second-order rate sensitivity).
pub(crate) struct IrConvexityCalculator;

impl MetricCalculator for IrConvexityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let irs: &InterestRateSwap = context.instrument_as()?;
        let as_of = context.as_of;
        let bump_bp = bump_config::resolve(context)?.rate_bump_bp;

        let base_pv = irs.value_raw(context.curves.as_ref(), as_of)?;

        let curves = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
            .collect_curves(irs, &context.curves)?;
        if curves.is_empty() {
            return Ok(0.0);
        }

        let mut scratch = context.curves.as_ref().clone();
        let mut shifted_pv = |shift_bp| -> Result<f64> {
            let spec = BumpSpec::parallel_bp(shift_bp);
            let mut tokens = Vec::with_capacity(curves.len());
            for (id, _) in &curves {
                tokens.push(scratch.apply_curve_bump_in_place(id, spec)?);
            }
            let pv = irs.value_raw(&scratch, as_of)?;
            for token in tokens.into_iter().rev() {
                scratch.revert_scratch_bump(token)?;
            }
            Ok(pv)
        };
        let pv_up = shifted_pv(bump_bp)?;
        let pv_down = shifted_pv(-bump_bp)?;

        let h = bump_bp * 1e-4;
        let convexity = (pv_up + pv_down - 2.0 * base_pv) / (h * h);

        Ok(convexity)
    }
}

/// Cross-gamma between discount and forward curves.
///
/// Uses central mixed finite differences:
/// `d²PV/(dr_disc × dr_fwd) ≈ (PV(d+,f+) - PV(d+,f-) - PV(d-,f+) + PV(d-,f-)) / (4hk)`
///
/// Returns 0.0 when the swap is single-curve (discount == forward) since the
/// mixed derivative is not meaningful in that case.
pub(crate) struct CrossGammaCalculator;

impl MetricCalculator for CrossGammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let irs: &InterestRateSwap = context.instrument_as()?;
        let as_of = context.as_of;
        let bump_bp = bump_config::resolve(context)?.rate_bump_bp;

        if irs.fixed_leg.discount_curve_id == irs.float_leg.forward_curve_id {
            return Ok(0.0);
        }

        let disc_id = &irs.fixed_leg.discount_curve_id;
        let fwd_id = &irs.float_leg.forward_curve_id;

        let disc_exists = context.curves.get_discount(disc_id.as_str()).is_ok();
        let fwd_exists = context.curves.get_forward(fwd_id.as_str()).is_ok();
        if !disc_exists || !fwd_exists {
            return Ok(0.0);
        }

        let bump_disc_up = vec![MarketBump::DiscountCurve {
            id: disc_id.clone(),
            spec: BumpSpec::parallel_bp(bump_bp),
        }];
        let bump_disc_down = vec![MarketBump::DiscountCurve {
            id: disc_id.clone(),
            spec: BumpSpec::parallel_bp(-bump_bp),
        }];
        let bump_fwd_up = MarketBump::ForwardCurve {
            id: fwd_id.clone(),
            spec: BumpSpec::parallel_bp(bump_bp),
        };
        let bump_fwd_down = MarketBump::ForwardCurve {
            id: fwd_id.clone(),
            spec: BumpSpec::parallel_bp(-bump_bp),
        };

        let ctx_disc_up = context.curves.bump(bump_disc_up)?;
        let ctx_disc_down = context.curves.bump(bump_disc_down)?;

        let pv_du_fu = irs.value_raw(&ctx_disc_up.bump(vec![bump_fwd_up.clone()])?, as_of)?;
        let pv_du_fd = irs.value_raw(&ctx_disc_up.bump(vec![bump_fwd_down.clone()])?, as_of)?;
        let pv_dd_fu = irs.value_raw(&ctx_disc_down.bump(vec![bump_fwd_up])?, as_of)?;
        let pv_dd_fd = irs.value_raw(&ctx_disc_down.bump(vec![bump_fwd_down])?, as_of)?;

        let h = bump_bp * 1e-4;
        let cross_gamma = (pv_du_fu - pv_du_fd - pv_dd_fu + pv_dd_fd) / (4.0 * h * h);

        Ok(cross_gamma)
    }
}
