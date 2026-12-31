//! Default01 calculator for StructuredCredit.
//!
//! Computes Default01 (default rate sensitivity) using finite differences.
//! Default01 is the PV change per 1bp (0.0001) move in the default rate
//! (CDR), in currency.
//!
//! # Formula
//! ```text
//! Default01 = (PV(CDR + 1bp) - PV(CDR - 1bp)) / achieved_bump × 1bp
//! ```
//! Where the nominal bump is 1bp (0.0001) of annual CDR and `achieved_bump`
//! is the realized two-sided width after clamping at zero.
//!
//! For the `SdaAge` curve the bump targets `speed_multiplier` so that the
//! peak CDR (0.60% at 100% SDA) shifts by 1bp. `Constant` bumps `cdr` directly.

use finstack_quant_cashflows::builder::{DefaultCurve, DefaultModelSpec};
use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard default bump: 1bp (0.0001) of annual CDR
const DEFAULT_BUMP_CDR: f64 = 0.0001;

/// Build up/down bumped specs and the achieved bump width in annual-CDR terms.
fn bumped_default_specs(
    spec: &DefaultModelSpec,
) -> Result<(DefaultModelSpec, DefaultModelSpec, f64)> {
    let (up, down, bump) = match spec.curve() {
        DefaultCurve::SdaAge { speed_multiplier } => {
            // The SDA curve derives CDR from `speed_multiplier` alone; bump the
            // multiplier so the peak CDR moves by 1bp: Δmult = bump / peak.
            let sda_peak_cdr = finstack_quant_cashflows::builder::SDA_PEAK_CDR;
            let mult_bump = DEFAULT_BUMP_CDR / sda_peak_cdr;
            let mult_up = speed_multiplier + mult_bump;
            let mult_down = (speed_multiplier - mult_bump).max(0.0);
            let up = DefaultCurve::SdaAge {
                speed_multiplier: mult_up,
            };
            let down = DefaultCurve::SdaAge {
                speed_multiplier: mult_down,
            };
            let achieved = (mult_up - mult_down) * sda_peak_cdr;
            (up, down, achieved)
        }
        // Explicit vectors are bumped additively, entry by entry.
        DefaultCurve::Vector { annual_cdr } => {
            let shifted = |delta: f64| -> Vec<f64> {
                annual_cdr
                    .iter()
                    .map(|cdr| (cdr + delta).clamp(0.0, 1.0))
                    .collect()
            };
            let up_vec = shifted(DEFAULT_BUMP_CDR);
            let down_vec = shifted(-DEFAULT_BUMP_CDR);
            let achieved = up_vec
                .iter()
                .zip(&down_vec)
                .map(|(u, d)| u - d)
                .fold(0.0_f64, f64::max);
            let up = DefaultCurve::Vector { annual_cdr: up_vec };
            let down = DefaultCurve::Vector {
                annual_cdr: down_vec,
            };
            (up, down, achieved)
        }
        // Lifetime curves state defaults as a share of the original balance,
        // so the bump is 1bp of *lifetime* cumulative defaults: the loss
        // curve is scaled so its terminal default fraction moves by the bump.
        DefaultCurve::CumulativeLoss {
            cumulative_net_loss_pct,
            severity,
        } => {
            let last = cumulative_net_loss_pct.len() - 1;
            let terminal = cumulative_net_loss_pct[last];
            let delta_pct = DEFAULT_BUMP_CDR * severity * 100.0;
            let scaled = |delta: f64| -> Vec<f64> {
                if terminal > 0.0 {
                    let factor = (terminal + delta).max(0.0) / terminal;
                    cumulative_net_loss_pct
                        .iter()
                        .map(|loss| loss * factor)
                        .collect()
                } else {
                    cumulative_net_loss_pct
                        .iter()
                        .map(|loss| (loss + delta).max(0.0))
                        .collect()
                }
            };
            let up_vec = scaled(delta_pct);
            let down_vec = scaled(-delta_pct);
            let achieved = (up_vec[last] - down_vec[last]) / severity / 100.0;
            let up = DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: up_vec,
                severity: *severity,
            };
            let down = DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: down_vec,
                severity: *severity,
            };
            (up, down, achieved)
        }
        DefaultCurve::Timing {
            cumulative_default_rate,
            annual_weights,
        } => {
            let rate_up = (cumulative_default_rate + DEFAULT_BUMP_CDR).min(1.0);
            let rate_down = (cumulative_default_rate - DEFAULT_BUMP_CDR).max(0.0);
            let up = DefaultCurve::Timing {
                cumulative_default_rate: rate_up,
                annual_weights: annual_weights.clone(),
            };
            let down = DefaultCurve::Timing {
                cumulative_default_rate: rate_down,
                annual_weights: annual_weights.clone(),
            };
            (up, down, rate_up - rate_down)
        }
        DefaultCurve::Constant { cdr } => {
            let up = (cdr + DEFAULT_BUMP_CDR).max(0.0);
            let down = (cdr - DEFAULT_BUMP_CDR).max(0.0);
            (
                DefaultCurve::Constant { cdr: up },
                DefaultCurve::Constant { cdr: down },
                up - down,
            )
        }
    };
    if !bump.is_finite() || bump <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Default01 has no representable positive bump width".into(),
        ));
    }
    Ok((up.try_into()?, down.try_into()?, bump))
}

/// Default01 calculator for StructuredCredit.
pub(crate) struct Default01Calculator;

impl MetricCalculator for Default01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let instrument =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let as_of = context.as_of;

        let (default_up, default_down, achieved_bump) =
            bumped_default_specs(&instrument.credit_model.default_spec)?;

        let mut inst_up = instrument.clone();
        inst_up.credit_model.default_spec = default_up;
        let pv_up = super::super::reprice_in_scope(context, &inst_up, as_of)?;

        let mut inst_down = instrument;
        inst_down.credit_model.default_spec = default_down;
        let pv_down = super::super::reprice_in_scope(context, &inst_down, as_of)?;

        // Near CDR ≈ 0 the down bump clamps and the move becomes one-sided,
        // so divide by the achieved width rather than the nominal 2·bump.
        // Quant review Note: rescale the per-unit slope to the documented
        // `$ per 1bp` convention used by model-parameter attribution.
        let default01 = (pv_up - pv_down) / achieved_bump * ONE_BASIS_POINT;

        Ok(default01)
    }
}
