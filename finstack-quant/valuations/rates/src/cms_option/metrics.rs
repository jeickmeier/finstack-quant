//! CMS option metrics module.
//!
//! Provides selected-method risk metrics for CMS options:
//! - `Dv01`: combined parallel rate sensitivity (signed per positive bp)
//! - `Pv01`: per-curve parallel rate sensitivity (`pv01::{curve}`, signed per positive bp)
//! - `BucketedDv01`: triangular key-rate sensitivities
//! - `ForwardPv01`: projection-only parallel rate sensitivity
//! - `Vega`: surface parallel volatility sensitivity (per 0.01 sigma)
//! - `Volga`: second-order volatility sensitivity (per 0.01^2 sigma)
//! - `Vanna`: full-reprice mixed projection-rate / volatility derivative
//! - `CrossGammaRatesVol`: four-corner mixed projection-rate / volatility derivative
//! - `ConvexityAdjustmentRisk`: `PV(full) - PV(linear)` on `Black76` only
//!
//! `Rho` is retired in favor of typed `Pv01` per curve.

use crate::cms_common::{
    CmsCrossGammaTarget, ConvexityAdjustmentRiskCalculator, CrossGammaRatesVolCalculator,
};
use crate::cms_option::types::CmsOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::VOL_POINTS_PER_ABSOLUTE_VOL;
use finstack_quant_valuations_core::metrics::bump_surface_vol_absolute;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

impl CmsCrossGammaTarget for CmsOption {
    fn projection_curve_id(&self) -> &CurveId {
        &self.forward_curve_id
    }

    fn vol_surface_id(&self) -> &CurveId {
        &self.vol_surface_id
    }

    fn has_live_option_period(&self, market: &MarketContext, as_of: Date) -> Result<bool> {
        self.validate()?;
        Ok(self
            .fixing_dates
            .iter()
            .zip(&self.payment_dates)
            .any(|(&fix, &pay)| {
                pay > as_of
                    && !crate::cms_common::cms_fixing_published(
                        market,
                        as_of,
                        fix,
                        self.cms_fixing_index_id.as_ref(),
                    )
            }))
    }
}

/// Register CMS option metrics with the registry.
pub(crate) fn register_cms_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CmsOption,
        metrics: [
            (ForwardPv01, ForwardPv01Calculator),
            (Vega, VegaCalculator),
            (Dv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())),
            (Pv01, UnifiedDv01Calculator::new(
                Dv01CalculatorConfig::parallel_per_curve()
                    .with_series_id(MetricId::Pv01),
            )),
            (Vanna, VannaCalculator),
            (CrossGammaRatesVol, CrossGammaRatesVolCalculator::<CmsOption>(std::marker::PhantomData)),
            (Volga, VolgaCalculator),
            (BucketedDv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())),
            // Convexity adjustment risk (Black76 approximation only)
            (ConvexityAdjustmentRisk, ConvexityAdjustmentRiskCalculator::<CmsOption>(std::marker::PhantomData)),
        ]
    }

    Ok(())
}

// Forward PV01 Calculator

/// Projection-only rate sensitivity of a CMS option: the PV change per 1bp
/// parallel shift of the curve that drives the forward swap rate.
pub(crate) struct ForwardPv01Calculator;

impl MetricCalculator for ForwardPv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bump_bp = bump_config::resolve(context)?.rate_bump_bp;
        let forward_curve_id = context
            .instrument_as::<CmsOption>()?
            .forward_curve_id
            .clone();

        // Central two-sided parallel shift of the curve that drives the forward swap rate.
        let target = context.curves.curve_target(&forward_curve_id)?;
        let curves_up = context
            .curves
            .bump([target.clone().into_bump(BumpSpec::parallel_bp(bump_bp))])?;
        let curves_down = context
            .curves
            .bump([target.into_bump(BumpSpec::parallel_bp(-bump_bp))])?;

        let pv_up = context.reprice_raw(&curves_up, context.as_of)?;
        let pv_down = context.reprice_raw(&curves_down, context.as_of)?;

        finstack_quant_valuations_core::metrics::sensitivity_central_diff(pv_up, pv_down, bump_bp)
    }
}

// Vega Calculator

/// Vega calculator for CMS options.
pub(crate) struct VegaCalculator;

impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let vol_bump = bump_config::resolve(context)?.vol_bump_decimal;
        let as_of = context.as_of;
        let vol_surface_id = {
            let option: &CmsOption = context.instrument_as()?;
            if !option.has_live_option_period(&context.curves, as_of)? {
                return Ok(0.0);
            }
            option.vol_surface_id.clone()
        };
        let surface = context.curves.get_surface(vol_surface_id.as_str())?;
        let min_vol = surface
            .grid_points()
            .map(|(_, _, vol)| vol)
            .fold(f64::INFINITY, f64::min);

        let curves_up =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), vol_bump)?;
        let pv_up = context.reprice_raw(&curves_up, as_of)?;
        let denom_points = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;

        // Central two-sided difference on interior sigmas; one-sided only at the
        // zero-sigma boundary, propagating every pricing/strip/support error.
        if min_vol > vol_bump {
            let curves_down =
                bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), -vol_bump)?;
            let pv_down = context.reprice_raw(&curves_down, as_of)?;
            return Ok((pv_up - pv_down) / (2.0 * denom_points));
        }

        let base_pv = context.reprice_raw(&std::sync::Arc::clone(&context.curves), as_of)?;
        Ok((pv_up - base_pv) / denom_points)
    }
}

// Vanna Calculator

/// Full-reprice mixed projection-rate / volatility sensitivity for CMS options.
///
/// Evaluates the active model at all four central corners
/// `(r +/- dr, sigma +/- dsigma)` so convexity adjustment, ATM smile lookup at
/// the bumped forward, strike volatility, and discounting are all
/// differentiated consistently. Reports currency per unit decimal rate change
/// per volatility point (`0.01` sigma).
pub(crate) struct VannaCalculator;

impl MetricCalculator for VannaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cfg = bump_config::resolve(context)?;
        let rate_bump_bp = cfg.rate_bump_bp;
        let vol_bump = cfg.vol_bump_decimal;
        if !rate_bump_bp.is_finite() || rate_bump_bp <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS Vanna requires positive finite rate_bump_bp, got {rate_bump_bp}"
            )));
        }
        if !vol_bump.is_finite() || vol_bump <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS Vanna requires positive finite vol_bump_decimal, got {vol_bump}"
            )));
        }
        let as_of = context.as_of;
        let (forward_curve_id, vol_surface_id) = {
            let option: &CmsOption = context.instrument_as()?;
            if !option.has_live_option_period(&context.curves, as_of)? {
                return Ok(0.0);
            }
            (
                option.forward_curve_id.clone(),
                option.vol_surface_id.clone(),
            )
        };
        let target = context.curves.curve_target(&forward_curve_id)?;
        let curves_ru = context.curves.bump([target
            .clone()
            .into_bump(BumpSpec::parallel_bp(rate_bump_bp))])?;
        let curves_rd = context
            .curves
            .bump([target.into_bump(BumpSpec::parallel_bp(-rate_bump_bp))])?;
        let curves_uu = bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), vol_bump)?;
        let curves_ud = bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), -vol_bump)?;
        let curves_du = bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), vol_bump)?;
        let curves_dd = bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), -vol_bump)?;
        let pv_uu = context.reprice_raw(&curves_uu, as_of)?;
        let pv_ud = context.reprice_raw(&curves_ud, as_of)?;
        let pv_du = context.reprice_raw(&curves_du, as_of)?;
        let pv_dd = context.reprice_raw(&curves_dd, as_of)?;

        let rate_step = rate_bump_bp * finstack_quant_core::math::units::ONE_BASIS_POINT;
        let vol_step_pts = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;
        let vanna = (pv_uu - pv_ud - pv_du + pv_dd) / (4.0 * rate_step * vol_step_pts);
        if !vanna.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "CMS Vanna produced a non-finite value".into(),
            ));
        }
        Ok(vanna)
    }
}

// Volga Calculator

/// Volga calculator for CMS options.
pub(crate) struct VolgaCalculator;

impl MetricCalculator for VolgaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let vol_surface_id = {
            let option: &CmsOption = context.instrument_as()?;
            if !option.has_live_option_period(&context.curves, as_of)? {
                return Ok(0.0);
            }
            option.vol_surface_id.clone()
        };
        let base_pv = context.reprice_raw(&std::sync::Arc::clone(&context.curves), as_of)?;

        let vol_bump = bump_config::resolve(context)?.vol_bump_decimal;
        let width = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;
        let surface = context.curves.get_surface(vol_surface_id.as_str())?;
        let min_vol = surface
            .grid_points()
            .map(|(_, _, vol)| vol)
            .fold(f64::INFINITY, f64::min);

        let curves_vol_up =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), vol_bump)?;
        let pv_vol_up = context.reprice_raw(&curves_vol_up, as_of)?;

        // Use central difference on interior sigmas, propagating every error
        // unconditionally (never mask StaticReplication strip/support failures).
        if min_vol > vol_bump {
            let curves_vol_down =
                bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), -vol_bump)?;
            let pv_vol_down = context.reprice_raw(&curves_vol_down, as_of)?;
            // Volga per **vol point squared** (consistent with `MetricId::Volga`).
            return Ok((pv_vol_up - 2.0 * base_pv + pv_vol_down) / (width * width));
        }

        // Zero-sigma domain boundary (`min_vol <= vol_bump`): forward second difference.
        let curves_vol_2up =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), 2.0 * vol_bump)?;
        let pv_vol_2up = context.reprice_raw(&curves_vol_2up, as_of)?;
        Ok((pv_vol_2up - 2.0 * pv_vol_up + base_pv) / (width * width))
    }
}
