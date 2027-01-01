//! First-order generic finite-difference Greek calculators (`Delta`, `Vega`).

use super::bump::{
    Axis, cached_spot_and_surfaces, central_prices, current_spot, effective_spot_bump,
    ensure_finite, eval_raw_with_scratch_bumps, seeded_base,
};
#[cfg(doc)]
use crate::instruments::Instrument;
use crate::metrics::finite_difference::VOL_POINTS_PER_ABSOLUTE_VOL;
use crate::metrics::sensitivities::bump_config;
use crate::metrics::{MetricCalculator, MetricContext};
use finstack_quant_core::Result;

/// Generic delta calculator using finite differences.
///
/// Calculates delta (price sensitivity to underlying spot) using the central
/// finite difference method. Works with any instrument that implements the
/// required trait: [`Instrument`]. The instrument must expose its instrument overrides
/// through [`Instrument::get_instrument_pricing_overrides_mut`].
///
/// # Mathematical Foundation
///
/// Delta is computed using the central finite difference formula:
/// ```text
/// Δ = (PV(S + h) - PV(S - h)) / (2h)
/// ```
/// where `S` is the spot price and `h` is the bump size.
#[derive(Default)]
pub struct GenericFdDelta;

impl MetricCalculator for GenericFdDelta {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let defaults = bump_config::resolve_greek_bumps(context)?;
        let bump_fraction = defaults.spot_bump_decimal;
        let active_model = context
            .pricing_model()
            .unwrap_or_else(|| context.instrument.default_model());
        if active_model.is_monte_carlo()
            && let Some(estimate) = context.instrument.paired_mc_spot_greek(
                &context.curves,
                context.as_of,
                active_model,
                bump_fraction,
                finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit::CurrencyPerSpot,
            )?
        {
            let mean = ensure_finite(estimate.mean, "fd_delta")?;
            crate::instruments::pricing::monte_carlo::attach_paired_fd_diagnostics(
                context, "delta", &estimate,
            )?;
            return Ok(mean);
        }

        let setup = cached_spot_and_surfaces(context, true, false, "delta")?;
        let seeded_instrument = setup.seeded;
        let spot_id = setup.spot_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument missing spot_id for delta calculation".into(),
            )
        })?;
        let current_spot = current_spot(&context.curves, &spot_id, "delta")?;

        // Use the actual represented upper and lower widths in the denominator.
        let bump = effective_spot_bump(current_spot, bump_fraction)?;

        let (pv_up, pv_down) = central_prices(
            context,
            seeded_instrument.as_ref(),
            Axis::Spot(&spot_id),
            bump.relative,
        )?;

        // Endpoint secant: delta = (PV_up - PV_down) / (a + c).
        let delta = crate::metrics::finite_difference::central_diff_by_width(
            pv_up,
            pv_down,
            bump.up_width + bump.down_width,
        )?;

        ensure_finite(delta, "fd_delta")
    }
}

/// Generic vega calculator using finite differences on a volatility surface.
///
/// Works with any instrument that has an associated volatility surface.
#[derive(Default)]
pub struct GenericFdVega;

impl MetricCalculator for GenericFdVega {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let defaults = bump_config::resolve_greek_bumps(context)?;

        let setup = cached_spot_and_surfaces(context, false, true, "vega")?;
        let seeded_instrument = setup.seeded;
        let vol_surface_ids = setup.vol_surface_ids.unwrap_or_default();
        let min_vol = setup.min_vol.flatten();
        // Fixed bump size from `FinstackConfig` (user-facing, reproducible).
        // Interpreted as an **absolute** implied vol bump in decimal units (e.g., 0.01 = +1 vol point).
        let bump_abs = defaults.vol_bump_decimal;

        // The additive down-bump `σ - h` is clamped at zero wherever `σ < h`
        // (VolSurface `Bumpable`). When that clamp triggers, the down-bumped
        // surface does NOT represent a uniform `-h` move, so a central
        // difference divided by the full `2h` is asymmetric and biased.
        //
        let clamp_active = min_vol.map(|m| m <= bump_abs).unwrap_or(false);

        let vega = if clamp_active {
            tracing::warn!(
                instrument_id = %context.instrument.id(),
                vol_surface_ids = ?vol_surface_ids,
                min_vol = min_vol,
                bump_abs = bump_abs,
                "vega down-bump would reach or breach σ <= 0; using one-sided forward difference"
            );
            let pv_up = context.with_market_scratch(|context, scratch| {
                eval_raw_with_scratch_bumps(
                    context,
                    scratch,
                    seeded_instrument.as_ref(),
                    as_of,
                    None,
                    Some((&vol_surface_ids, bump_abs)),
                )
            })?;
            let pv_base = seeded_base(context, seeded_instrument.as_ref())?;
            crate::metrics::finite_difference::central_diff_by_width(
                pv_up,
                pv_base,
                bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL,
            )?
        } else {
            let (pv_up, pv_down) = central_prices(
                context,
                seeded_instrument.as_ref(),
                Axis::Vol(&vol_surface_ids),
                bump_abs,
            )?;
            crate::metrics::finite_difference::central_diff_by_width(
                pv_up,
                pv_down,
                2.0 * bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL,
            )?
        };

        // MetricId::Vega is reported per 1 vol point (0.01 absolute vol), not per 1.00 vol.
        ensure_finite(vega, "fd_vega")
    }
}
