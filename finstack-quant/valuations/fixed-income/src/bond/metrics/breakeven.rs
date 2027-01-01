//! Bond breakeven calculator with quote-compounding Z-spread bumping.
//!
//! For plain rate bonds (`credit_curve_id.is_none()`) targeting
//! [`BreakevenTarget::ZSpread`], both Linear horizon slope `m_H` and Iterative
//! breakeven bump the bond's periodic `quote_compounding` Z-spread through
//! [`BondZSpreadPricingKernel`] rather than shifting continuous zero rates via
//! `bump_discount_curve_parallel` (VALUATIONS-BONDS-19). All other targets
//! delegate directly to [`BreakevenCalculator`].

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::BondZSpreadPricingKernel;
use finstack_quant_core::Result;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_valuations_core::instruments::{BreakevenMode, BreakevenTarget};
use finstack_quant_valuations_core::metrics::sensitivities::breakeven::BreakevenCalculator;
use finstack_quant_valuations_core::metrics::sensitivities::theta::calculate_theta_date;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::borrow::Cow;

fn uses_bond_z_spread_kernel(context: &MetricContext, target: BreakevenTarget) -> bool {
    target == BreakevenTarget::ZSpread
        && context
            .instrument_as::<Bond>()
            .is_ok_and(|bond| bond.credit_curve_id.is_none() && !bond.has_exercise_rights())
}

fn reject_option_bearing_plain_rate_z_spread(
    context: &MetricContext,
    target: BreakevenTarget,
) -> Result<()> {
    if target == BreakevenTarget::ZSpread
        && let Ok(bond) = context.instrument_as::<Bond>()
        && bond.credit_curve_id.is_none()
        && bond.has_exercise_rights()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Breakeven target ZSpread is unavailable for option-bearing plain-rate bond '{}' \
             (use OAS instead, matching BondCs01Calculator and bond_breakeven_ladder)",
            bond.id.as_str()
        )));
    }
    Ok(())
}

/// Compute the matched horizon slope `m_H` (currency per bp) at the held-market
/// horizon date, using the bond's `quote_compounding` Z-spread kernel for
/// plain-rate `ZSpread` targets.
pub(crate) fn try_horizon_slope(
    context: &MetricContext,
    target: BreakevenTarget,
) -> Result<Option<f64>> {
    reject_option_bearing_plain_rate_z_spread(context, target)?;
    if !uses_bond_z_spread_kernel(context, target) {
        return finstack_quant_valuations_core::metrics::sensitivities::breakeven::try_horizon_slope(
            context, target,
        );
    }
    let bond: &Bond = context.instrument_as()?;
    let period =
        finstack_quant_valuations_core::metrics::sensitivities::theta::theta_period(context);
    let expiry_date = context
        .instrument
        .last_payment_date(&context.curves, context.as_of)?;
    let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
    if rolled_date <= context.as_of {
        return Ok(None);
    }
    let held_market = context
        .fixings_held_market(rolled_date)?
        .condition_from(context.as_of, rolled_date)?;
    let base_z = bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread
        .or_else(|| context.computed.get(&MetricId::ZSpread).copied())
        .unwrap_or(0.0);
    let kernel = BondZSpreadPricingKernel::new(bond, &held_market, rolled_date)?;
    let pv_at_horizon = |z: f64| -> Result<f64> {
        let dirty_q = kernel.price(z)?;
        crate::bond::pricing::settlement::quote_dirty_at_as_of(
            bond,
            &held_market,
            rolled_date,
            kernel.quote_date,
            dirty_q,
        )
    };
    let bump_bp =
        finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve(context)?
            .rate_bump_bp;
    let dz = bump_bp / 10_000.0;
    let pv_up = pv_at_horizon(base_z + dz)?;
    let pv_down = pv_at_horizon(base_z - dz)?;
    let slope = (pv_up - pv_down) / (2.0 * bump_bp);
    if !slope.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Bond Z-spread breakeven horizon slope m_H is non-finite: {slope}"
        )));
    }
    Ok(Some(slope))
}

fn iterative_z_spread_breakeven(
    context: &MetricContext,
    carry_total: f64,
    sensitivity_hint: Option<f64>,
) -> Result<f64> {
    if !carry_total.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "breakeven carry_total must be finite, got {carry_total}"
        )));
    }
    let bond: &Bond = context.instrument_as()?;
    let period =
        finstack_quant_valuations_core::metrics::sensitivities::theta::theta_period(context);
    let expiry_date = context
        .instrument
        .last_payment_date(&context.curves, context.as_of)?;
    let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
    if rolled_date <= context.as_of {
        if carry_total == 0.0 {
            return Ok(0.0);
        }
        return Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative horizon ({rolled_date}) is on or before valuation date ({}) with non-zero carry ({carry_total})",
            context.as_of
        )));
    }
    let held_market = context
        .fixings_held_market(rolled_date)?
        .condition_from(context.as_of, rolled_date)?;
    let base_z = bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread
        .or_else(|| context.computed.get(&MetricId::ZSpread).copied())
        .unwrap_or(0.0);
    let kernel = BondZSpreadPricingKernel::new(bond, &held_market, rolled_date)?;
    let pv_at_horizon = |z: f64| -> Result<f64> {
        let dirty_q = kernel.price(z)?;
        crate::bond::pricing::settlement::quote_dirty_at_as_of(
            bond,
            &held_market,
            rolled_date,
            kernel.quote_date,
            dirty_q,
        )
    };
    let base_pv = pv_at_horizon(base_z)?;
    if pv_at_horizon(base_z + 1e-4)?.to_bits() == base_pv.to_bits()
        && pv_at_horizon(base_z - 1e-4)?.to_bits() == base_pv.to_bits()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative cannot move ZSpread for '{}': shifting by ±1 bp leaves horizon PV unchanged ({base_pv}).",
            bond.id.as_str()
        )));
    }
    if carry_total == 0.0 {
        return Ok(0.0);
    }

    let initial_guess = sensitivity_hint
        .filter(|s| s.is_finite() && *s != 0.0)
        .map(|s| -carry_total / s)
        .filter(|g| g.is_finite())
        .unwrap_or(0.0);
    let objective = |delta_bp: f64| -> Result<f64> {
        let pv = pv_at_horizon(base_z + delta_bp / 10_000.0)?;
        Ok(carry_total + pv - base_pv)
    };
    let half_width = (initial_guess.abs() * 0.01).max(0.01);
    let max_bound = (initial_guess.abs() * 100.0).max(1.0e8);
    let coord_tol = sensitivity_hint
        .filter(|s| s.is_finite())
        .map(|s| (1e-10_f64).min(1e-9 / s.abs().max(1.0)).max(1e-13))
        .unwrap_or(1e-10);
    let solved = BrentSolver::new(coord_tol, 60)?.solve(
        objective,
        initial_guess,
        -max_bound,
        max_bound,
        half_width,
        30,
    )?;
    let residual = objective(solved)?;
    let cash_tolerance = 1.0e-6 * base_pv.abs().max(carry_total.abs()).max(1.0);
    if !residual.is_finite() || residual.abs() > cash_tolerance {
        return Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative for ZSpread failed post-solve cash residual gate: \
             residual={residual}, tolerance={cash_tolerance}, shift={solved}"
        )));
    }
    Ok(solved)
}

/// Bond breakeven calculator delegating plain-rate `ZSpread` shifts to
/// [`BondZSpreadPricingKernel`] in `bond.quote_compounding`.
pub(crate) struct BondBreakevenCalculator;

impl MetricCalculator for BondBreakevenCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let Some(config) = context
            .get_metric_pricing_overrides()
            .and_then(|o| o.breakeven_config)
        else {
            return BreakevenCalculator.calculate(context);
        };
        reject_option_bearing_plain_rate_z_spread(context, config.target)?;
        if !uses_bond_z_spread_kernel(context, config.target) {
            return BreakevenCalculator.calculate(context);
        }
        let carry_total = context.computed_metric(&MetricId::CarryTotal)?;
        let sensitivity_id = MetricId::Cs01;
        let sensitivity_hint = context.computed.get(&sensitivity_id).copied();
        match config.mode {
            BreakevenMode::Iterative => {
                iterative_z_spread_breakeven(context, carry_total, sensitivity_hint)
            }
            BreakevenMode::Linear => {
                let slope = match try_horizon_slope(context, config.target)? {
                    Some(horizon_slope) => horizon_slope,
                    None => sensitivity_hint.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "Breakeven target ZSpread requires {sensitivity_id}, unavailable for {}",
                            context.instrument.id()
                        ))
                    })?,
                };
                if !slope.is_finite() || slope == 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Breakeven for ZSpread is undefined: sensitivity is {slope} (must be finite and non-zero)."
                    )));
                }
                let result = -carry_total / slope;
                if !result.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Breakeven for ZSpread produced non-finite shift: {result}"
                    )));
                }
                Ok(result)
            }
        }
    }

    fn dependencies(&self) -> &[MetricId] {
        BreakevenCalculator.dependencies()
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        BreakevenCalculator.dynamic_dependencies(context)
    }
}
