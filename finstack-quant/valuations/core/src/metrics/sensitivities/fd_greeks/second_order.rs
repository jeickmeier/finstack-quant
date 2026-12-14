//! Second-order generic finite-difference Greek calculators (`Gamma`, `Volga`, `Vanna`).

use super::bump::{
    Axis, cached_spot_and_surfaces, central_prices, current_spot, effective_spot_bump,
    ensure_finite, eval_raw_with_scratch_bumps, is_expired, seeded_base,
};
use crate::metrics::finite_difference::VOL_POINTS_PER_ABSOLUTE_VOL;
use crate::metrics::sensitivities::bump_config;
use crate::metrics::{MetricCalculator, MetricContext};
use finstack_quant_core::Result;

fn symmetric_step_from_min(min_vol: Option<f64>, requested: f64) -> Result<f64> {
    match min_vol {
        Some(volatility) if volatility.is_finite() && volatility > 0.0 => {
            Ok(requested.min(volatility * 0.5))
        }
        _ => Err(finstack_quant_core::Error::Validation(
            "Central volatility Greeks require positive active volatility".into(),
        )),
    }
}

/// Generic gamma calculator using finite differences.
///
/// Computes gamma as the second derivative with respect to spot price:
/// Gamma = [Delta(spot + bump) - Delta(spot - bump)] / (2 * bump_size)
#[derive(Default)]
pub struct GenericFdGamma;

impl MetricCalculator for GenericFdGamma {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let defaults = bump_config::resolve_greek_bumps(context)?;

        let setup = cached_spot_and_surfaces(context, true, false, "gamma")?;
        let seeded_instrument = setup.seeded;
        let spot_id = setup.spot_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument missing spot_id for gamma calculation".into(),
            )
        })?;
        let current_spot = current_spot(&context.curves, &spot_id, "gamma")?;

        // Fixed bump size from `FinstackConfig` (user-facing, reproducible).
        let bump_fraction = defaults.spot_bump_decimal;

        // Use the same effective bump in the market and denominator.
        let bump = effective_spot_bump(current_spot, bump_fraction);

        // Use the 3-point central difference formula directly:
        //
        //   Γ ≈ (PV(S+h) - 2 PV(S) + PV(S-h)) / h²
        //
        // This avoids "bump-of-bump" scaling artifacts when bumps are applied multiplicatively
        // (percentage bumps) and yields exact results for quadratic payoffs.

        let base_pv = seeded_base(context, seeded_instrument.as_ref())?;
        let (pv_up, pv_down) = central_prices(
            context,
            seeded_instrument.as_ref(),
            Axis::Spot(&spot_id),
            bump.relative,
        )?;

        let gamma = (pv_up - 2.0 * base_pv + pv_down) / (bump.absolute * bump.absolute);

        ensure_finite(gamma, "fd_gamma")
    }
}

/// Generic volga (∂²V/∂σ²) via central differences on a volatility surface.
#[derive(Default)]
pub struct GenericFdVolga;

impl MetricCalculator for GenericFdVolga {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let defaults = bump_config::resolve_greek_bumps(context)?;

        // If expired, volga is zero — mirror vanna's guard. On an expired
        // option, vega ≈ 0, so volga = (vega(σ+h) - vega(σ-h))/h^2 amplifies
        // near-zero noise into NaN/garbage.
        if is_expired(context.instrument.as_ref(), as_of)? {
            return Ok(0.0);
        }

        let setup = cached_spot_and_surfaces(context, false, true, "volga")?;
        let seeded_instrument = setup.seeded;
        let vol_surface_ids = setup.vol_surface_ids.unwrap_or_default();
        let min_vol = setup.min_vol.flatten();

        // Absolute implied vol bump (vol points).
        let bump_abs = symmetric_step_from_min(min_vol, defaults.vol_bump_decimal)?;

        let base_pv = seeded_base(context, seeded_instrument.as_ref())?;
        let (pv_up, pv_down) = central_prices(
            context,
            seeded_instrument.as_ref(),
            Axis::Vol(&vol_surface_ids),
            bump_abs,
        )?;

        // Report volga per **vol point squared** (consistent with vega, which
        // is per vol point — see the vega path above and `MetricId::Volga`).
        // The central second difference is taken in absolute-vol units, so the
        // normalizing width is the bump expressed in vol points
        // (`bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL`), squared. Dividing by the
        // raw `bump_abs²` instead would overstate volga by `100² = 10,000×`.
        let width = bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
        let volga = (pv_up - 2.0 * base_pv + pv_down) / (width * width);

        ensure_finite(volga, "fd_volga")
    }
}

/// Generic vanna (∂²V/∂S∂σ) via central mixed differences on spot and vol.
#[derive(Default)]
pub struct GenericFdVanna;

impl MetricCalculator for GenericFdVanna {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let defaults = bump_config::resolve_greek_bumps(context)?;

        // If expired, vanna is zero (avoid bumping / repricing beyond expiry).
        if is_expired(context.instrument.as_ref(), as_of)? {
            return Ok(0.0);
        }

        let setup = cached_spot_and_surfaces(context, true, true, "vanna")?;
        let seeded_instrument = setup.seeded;
        let spot_id = setup.spot_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument missing spot_id for vanna calculation".into(),
            )
        })?;
        let vol_surface_ids = setup.vol_surface_ids.unwrap_or_default();
        let min_vol = setup.min_vol.flatten();

        // Spot level for bump sizing
        let current_spot = current_spot(&context.curves, &spot_id, "vanna")?;

        // Bump sizes with minimum floor for numerical stability
        let (spot_bump_decimal, vol_bump_abs) =
            (defaults.spot_bump_decimal, defaults.vol_bump_decimal);

        let spot_bump = effective_spot_bump(current_spot, spot_bump_decimal);
        let h_abs = spot_bump.absolute; // absolute spot change
        let k_abs = symmetric_step_from_min(min_vol, vol_bump_abs)?;

        let (v_pp, v_pm, v_mp, v_mm) = context.with_market_scratch(|context, scratch| {
            let v_pp = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, spot_bump.relative)),
                Some((&vol_surface_ids, k_abs)),
            )?;
            let v_pm = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, spot_bump.relative)),
                Some((&vol_surface_ids, -k_abs)),
            )?;
            let v_mp = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, -spot_bump.relative)),
                Some((&vol_surface_ids, k_abs)),
            )?;
            let v_mm = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, -spot_bump.relative)),
                Some((&vol_surface_ids, -k_abs)),
            )?;
            Ok((v_pp, v_pm, v_mp, v_mm))
        })?;

        // Report vanna per **vol point** on the σ axis (consistent with vega
        // and `MetricId::Vanna`). The mixed difference is taken in absolute-vol
        // units, so the vol-axis width is the bump expressed in vol points
        // (`k_abs * VOL_POINTS_PER_ABSOLUTE_VOL`); the spot axis is unchanged.
        let vanna =
            (v_pp - v_pm - v_mp + v_mm) / (4.0 * h_abs * k_abs * VOL_POINTS_PER_ABSOLUTE_VOL);

        ensure_finite(vanna, "fd_vanna")
    }
}
