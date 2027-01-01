//! Default01 calculator for StructuredCredit.
//!
//! Computes Default01 (default rate sensitivity) using finite differences.
//! Default01 is the PV change per 1bp (0.0001) move in the default rate
//! (CDR), in currency.
//!
//! Vector curves are shifted by a common admissible amplitude across all
//! entries (two-sided when both sides remain inside `[0, 1]`, or one full
//! admissible side against base when the opposite side crosses a bound), never
//! entrywise clamped or normalized by the maximum coordinate move (Record 21
//! item 4).

use finstack_quant_cashflows::builder::{DefaultCurve, DefaultModelSpec};
use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard default bump: 1bp (0.0001) of annual CDR.
const DEFAULT_BUMP_CDR: f64 = 0.0001;

/// Shift a bounded `[0, 1]` vector by a common admissible amplitude `step`.
///
/// Uses both sides `±step` when every entry stays in `[0, 1]`, else uses one
/// full side against the unbumped base when only one side fits in `[0, 1]`,
/// and returns `Error::Validation` when neither full side fits.
pub(crate) fn shift_unit_interval_vector(
    values: &[f64],
    step: f64,
    label: &str,
) -> Result<(Vec<f64>, Vec<f64>, f64)> {
    if values.is_empty() || !step.is_finite() || step <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} requires a non-empty vector and positive finite bump step"
        )));
    }
    let can_up = values.iter().all(|&v| v.is_finite() && v + step <= 1.0);
    let can_down = values.iter().all(|&v| v.is_finite() && v - step >= 0.0);
    match (can_up, can_down) {
        (true, true) => Ok((
            values.iter().map(|&v| v + step).collect(),
            values.iter().map(|&v| v - step).collect(),
            2.0 * step,
        )),
        (true, false) => Ok((
            values.iter().map(|&v| v + step).collect(),
            values.to_vec(),
            step,
        )),
        (false, true) => Ok((
            values.to_vec(),
            values.iter().map(|&v| v - step).collect(),
            step,
        )),
        (false, false) => Err(finstack_quant_core::Error::Validation(format!(
            "{label} has no common admissible vector bump of width {step} within [0, 1]"
        ))),
    }
}

/// Shift a single bounded `[0, 1]` coordinate by `step` using two-sided or
/// full one-sided stepping without crossing `[0, 1]`.
pub(crate) fn shift_unit_interval_scalar(
    value: f64,
    step: f64,
    label: &str,
) -> Result<(f64, f64, f64)> {
    if !value.is_finite() || !step.is_finite() || step <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} requires finite base value and positive bump step"
        )));
    }
    let can_up = value + step <= 1.0;
    let can_down = value - step >= 0.0;
    match (can_up, can_down) {
        (true, true) => Ok((value + step, value - step, 2.0 * step)),
        (true, false) => Ok((value + step, value, step)),
        (false, true) => Ok((value, value - step, step)),
        (false, false) => Err(finstack_quant_core::Error::Validation(format!(
            "{label} has no admissible bump of width {step} within [0, 1]"
        ))),
    }
}

/// Build up/down bumped specs and the achieved common bump width in annual-CDR terms.
fn bumped_default_specs(
    spec: &DefaultModelSpec,
) -> Result<(DefaultModelSpec, DefaultModelSpec, f64)> {
    let (up, down, bump) = match spec.curve() {
        DefaultCurve::SdaAge { speed_multiplier } => {
            let sda_peak_cdr = finstack_quant_cashflows::builder::SDA_PEAK_CDR;
            let mult_bump = DEFAULT_BUMP_CDR / sda_peak_cdr;
            let mult_up = speed_multiplier + mult_bump;
            let mult_down = if *speed_multiplier >= mult_bump {
                speed_multiplier - mult_bump
            } else {
                *speed_multiplier
            };
            let up = DefaultCurve::SdaAge {
                speed_multiplier: mult_up,
            };
            let down = DefaultCurve::SdaAge {
                speed_multiplier: mult_down,
            };
            let achieved = (mult_up - mult_down) * sda_peak_cdr;
            (up, down, achieved)
        }
        DefaultCurve::Vector { annual_cdr } => {
            let (up_vec, down_vec, achieved) =
                shift_unit_interval_vector(annual_cdr, DEFAULT_BUMP_CDR, "Default01 vector")?;
            (
                DefaultCurve::Vector { annual_cdr: up_vec },
                DefaultCurve::Vector {
                    annual_cdr: down_vec,
                },
                achieved,
            )
        }
        DefaultCurve::CumulativeLoss {
            cumulative_net_loss_pct,
            severity,
        } => {
            let last = cumulative_net_loss_pct.len() - 1;
            let terminal = cumulative_net_loss_pct[last];
            if terminal <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Default01 on CumulativeLoss requires a positive authored timing profile"
                        .into(),
                ));
            }
            let delta_pct = DEFAULT_BUMP_CDR * severity * 100.0;
            let max_terminal = severity * 100.0;
            let can_up = terminal + delta_pct <= max_terminal;
            let can_down = terminal - delta_pct >= 0.0;
            let (target_up, target_down) = match (can_up, can_down) {
                (true, true) => (terminal + delta_pct, terminal - delta_pct),
                (true, false) => (terminal + delta_pct, terminal),
                (false, true) => (terminal, terminal - delta_pct),
                (false, false) => {
                    return Err(finstack_quant_core::Error::Validation(
                        "Default01 CumulativeLoss has no admissible magnitude shock".into(),
                    ));
                }
            };
            let scale = |target: f64| -> Vec<f64> {
                let factor = target / terminal;
                cumulative_net_loss_pct
                    .iter()
                    .map(|loss| loss * factor)
                    .collect()
            };
            let up_vec = scale(target_up);
            let down_vec = scale(target_down);
            let achieved = (up_vec[last] - down_vec[last]) / severity / 100.0;
            (
                DefaultCurve::CumulativeLoss {
                    cumulative_net_loss_pct: up_vec,
                    severity: *severity,
                },
                DefaultCurve::CumulativeLoss {
                    cumulative_net_loss_pct: down_vec,
                    severity: *severity,
                },
                achieved,
            )
        }
        DefaultCurve::Timing {
            cumulative_default_rate,
            annual_weights,
        } => {
            let (rate_up, rate_down, achieved) = shift_unit_interval_scalar(
                *cumulative_default_rate,
                DEFAULT_BUMP_CDR,
                "Default01 timing",
            )?;
            (
                DefaultCurve::Timing {
                    cumulative_default_rate: rate_up,
                    annual_weights: annual_weights.clone(),
                },
                DefaultCurve::Timing {
                    cumulative_default_rate: rate_down,
                    annual_weights: annual_weights.clone(),
                },
                achieved,
            )
        }
        DefaultCurve::Constant { cdr } => {
            let (up, down, achieved) =
                shift_unit_interval_scalar(*cdr, DEFAULT_BUMP_CDR, "Default01 constant")?;
            (
                DefaultCurve::Constant { cdr: up },
                DefaultCurve::Constant { cdr: down },
                achieved,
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

        let default01 = (pv_up - pv_down) / achieved_bump * ONE_BASIS_POINT;

        Ok(default01)
    }
}
