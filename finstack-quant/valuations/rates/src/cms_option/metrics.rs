//! CMS option metrics module.
//!
//! Provides greek coverage for CMS options using finite difference methods.
//! Note: Some metrics (delta, convexity adjustment risk) require the CMS pricer
//! to be fully implemented to compute forward swap rates and convexity adjustments.

use crate::cms_common::ConvexityAdjustmentRiskCalculator;
use crate::cms_option::pricer::convexity_adjustment;
use crate::cms_option::types::CmsOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::DayCountContext;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::special_functions::norm_pdf;
use finstack_quant_models::closed_form::d1_d2_black76;
use finstack_quant_valuations_core::metrics::VOL_POINTS_PER_ABSOLUTE_VOL;
use finstack_quant_valuations_core::metrics::bump_discount_curve_parallel;
use finstack_quant_valuations_core::metrics::bump_surface_vol_absolute;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

/// Register CMS option metrics with the registry.
pub(crate) fn register_cms_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CmsOption,
        metrics: [
            (ForwardPv01, ForwardPv01Calculator),
            (Vega, VegaCalculator),
            (Rho, RhoCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (Vanna, VannaCalculator),
            (Volga, VolgaCalculator),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            // Convexity adjustment risk (custom metric)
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
        let base_pv =
            context.reprice_raw(&std::sync::Arc::clone(&context.curves), context.as_of)?;

        // Parallel shift of the curve that drives the forward swap rate.
        let target = context.curves.curve_target(&forward_curve_id)?;
        let curves_bumped = context
            .curves
            .bump([target.into_bump(BumpSpec::parallel_bp(bump_bp))])?;

        let pv_bumped = context.reprice_raw(&curves_bumped, context.as_of)?;

        // PV change per 1bp of the forward curve.
        Ok((pv_bumped - base_pv) / bump_bp)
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
            option.validate()?;
            if !option
                .fixing_dates
                .iter()
                .zip(&option.payment_dates)
                .any(|(&fix, &pay)| pay > as_of && fix > as_of)
            {
                return Ok(0.0);
            }
            option.vol_surface_id.clone()
        };
        let base_pv = context.reprice_raw(&std::sync::Arc::clone(&context.curves), as_of)?;

        // Bump volatility surface by an absolute vol amount (vol points).
        let curves_bumped =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), vol_bump)?;

        // Reprice with bumped vol
        let pv_bumped = context.reprice_raw(&curves_bumped, as_of)?;

        // Vega per **vol point** (consistent with `MetricId::Vega` and the
        // FD/analytic vega used elsewhere): normalize by the bump expressed in
        // vol points (`bump * VOL_POINTS_PER_ABSOLUTE_VOL`), not the raw
        // absolute-vol bump, which would overstate vega by 100×.
        let vega = (pv_bumped - base_pv) / (vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL);

        Ok(vega)
    }
}

// Rho Calculator

/// Rho calculator for CMS options.
pub(crate) struct RhoCalculator;

impl MetricCalculator for RhoCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bump_bp = bump_config::resolve(context)?.rate_bump_bp;
        let as_of = context.as_of;
        let discount_curve_id = {
            let option: &CmsOption = context.instrument_as()?;
            option.validate()?;
            if !option.payment_dates.iter().any(|&pay| pay > as_of) {
                return Ok(0.0);
            }
            option.discount_curve_id.clone()
        };
        let base_pv = context.reprice_raw(&std::sync::Arc::clone(&context.curves), as_of)?;

        // The helper's argument is in basis points (1.0 = 1bp).
        let curves_bumped =
            bump_discount_curve_parallel(&context.curves, &discount_curve_id, bump_bp)?;

        // Reprice with bumped curve
        let pv_bumped = context.reprice_raw(&curves_bumped, as_of)?;

        // Rho per 1bp = (PV(rate + bump) − PV(base)) / bump_bp
        Ok((pv_bumped - base_pv) / bump_bp)
    }
}

// Vanna Calculator

/// Vanna calculator for CMS options.
pub(crate) struct VannaCalculator;

impl MetricCalculator for VannaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        if context.pricing_model()
            == Some(finstack_quant_valuations_core::pricer::ModelKey::StaticReplication)
        {
            let cfg = bump_config::resolve(context)?;
            let rate_bump_bp = cfg.rate_bump_bp;
            let vol_bump = cfg.vol_bump_decimal;
            let as_of = context.as_of;
            let (forward_curve_id, vol_surface_id) = {
                let option: &CmsOption = context.instrument_as()?;
                option.validate()?;
                if !option
                    .fixing_dates
                    .iter()
                    .zip(&option.payment_dates)
                    .any(|(&fix, &pay)| pay > as_of && fix > as_of)
                {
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
            let curves_uu =
                bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), vol_bump)?;
            let curves_du =
                bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), vol_bump)?;
            let pv_uu = context.reprice_raw(&curves_uu, as_of)?;
            let pv_du = context.reprice_raw(&curves_du, as_of)?;

            let rate_step = rate_bump_bp * finstack_quant_core::math::units::ONE_BASIS_POINT;
            let vol_step_pts = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;
            if let Ok(curves_ud) =
                bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), -vol_bump)
                && let Ok(curves_dd) =
                    bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), -vol_bump)
                && let Ok(pv_ud) = context.reprice_raw(&curves_ud, as_of)
                && let Ok(pv_dd) = context.reprice_raw(&curves_dd, as_of)
            {
                return Ok((pv_uu - pv_ud - pv_du + pv_dd) / (4.0 * rate_step * vol_step_pts));
            }
            let pv_ru = context.reprice_raw(&curves_ru, as_of)?;
            let pv_rd = context.reprice_raw(&curves_rd, as_of)?;
            return Ok(((pv_uu - pv_ru) - (pv_du - pv_rd)) / (2.0 * rate_step * vol_step_pts));
        }

        let inst = context.instrument_as::<CmsOption>()?;
        let curves = &context.curves;
        let as_of = context.as_of;
        inst.validate()?;
        let strike = inst.strike_f64()?;
        if !strike.is_finite() || strike <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Black CMS option requires positive strike for Vanna".to_owned(),
            ));
        }

        let mut total_vanna = 0.0;
        let discount_curve = curves.get_discount(inst.discount_curve_id.as_ref())?;

        let vol_surface = curves.get_surface(inst.vol_surface_id.as_str())?;

        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];

            if payment_date <= as_of {
                continue;
            }
            // Seasoned period: the pricer values it as intrinsic on the
            // recorded fixing, which has no vol dependence.
            if crate::cms_common::cms_fixing_published(
                curves,
                as_of,
                fixing_date,
                inst.cms_fixing_index_id.as_ref(),
            ) {
                crate::cms_common::historical_cms_fixing(
                    curves,
                    inst.cms_fixing_index_id.as_ref(),
                    &inst.forward_curve_id,
                    inst.index_id.as_ref(),
                    fixing_date,
                )?;
                continue;
            }

            // 1. Calculate Forward Swap Rate
            let reference_swap = inst.reference_swap();
            let swap_tenor_months =
                crate::cms_common::cms_tenor_months(inst.cms_tenor, "CmsOption cms_tenor")?;
            let (swap_start, forward_swap_rate) =
                reference_swap.forward_at_fixing(curves, as_of, fixing_date, swap_tenor_months)?;

            // 2. Volatility and Time
            // Calendar time for the vol axis: ACT/365F, not the accrual day count.
            let time_to_fixing = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
                as_of,
                fixing_date,
                DayCountContext::default(),
            )?;

            if time_to_fixing <= 1e-6 {
                continue;
            }

            // As in the pricer: σ(K) prices the Black payoff, σ(F) drives the
            // convexity adjustment (a property of the swap-rate distribution).
            let vol = finstack_quant_models::volatility::get_surface_vol_clamped(
                &vol_surface,
                time_to_fixing,
                strike,
            )?;
            let atm_vol = finstack_quant_models::volatility::get_surface_vol_clamped(
                &vol_surface,
                time_to_fixing,
                forward_swap_rate,
            )?;

            // 3. Convexity Adjustment Derivative
            // Convexity = 0.5 * σ(F)^2 * T * G(S)
            // where G(S) = swap_tenor / (1 + S * swap_tenor)^2
            // d(Convexity)/dσ(F) = 2 * Convexity / σ(F); a parallel vol shift
            // moves σ(F) and σ(K) equally, so this is also d/dσ.
            let conv_adj = convexity_adjustment(
                atm_vol,
                time_to_fixing,
                inst.cms_tenor.to_years_approx(),
                forward_swap_rate,
                reference_swap.payments_per_year()?,
                crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?,
            );
            let d_conv_d_vol = if atm_vol.abs() > 1e-10 {
                2.0 * conv_adj / atm_vol
            } else {
                0.0
            };

            let adjusted_rate = forward_swap_rate + conv_adj;
            if !adjusted_rate.is_finite() || adjusted_rate <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Black CMS option requires positive convexity-adjusted rate, got {adjusted_rate}"
                )));
            }
            if !vol.is_finite() || vol <= 1e-12 {
                continue;
            }

            // 4. Black-76 Vanna and Gamma
            // Vanna_Black = - N'(d1) * d2 / sigma
            // Gamma_Black = N'(d1) / (F * sigma * sqrt(T))
            // Discount factor uses curve-consistent relative DF
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;

            // Use combined d1_d2 for efficiency
            let (d1, d2) = d1_d2_black76(adjusted_rate, strike, vol, time_to_fixing)?;
            let nd1_prime = norm_pdf(d1)?;

            let sqrt_t = time_to_fixing.sqrt();

            // Vanna_Black (un-discounted relative to payment date)
            let vanna_black = -nd1_prime * d2 / vol;

            // Gamma_Black (un-discounted relative to payment date)
            let gamma_black = if adjusted_rate > 1e-10 {
                nd1_prime / (adjusted_rate * vol * sqrt_t)
            } else {
                0.0
            };

            // Total Vanna for this period
            // Vanna_Total = Discount * [ Gamma_Black * d(Convexity)/d(Vol) + Vanna_Black ]
            let period_vanna =
                df_pay * accrual_fraction * (gamma_black * d_conv_d_vol + vanna_black);

            total_vanna += period_vanna;
        }

        // The Black-76 vanna above is per unit (decimal) vol; report per
        // **vol point** on the σ axis (consistent with vega and
        // `MetricId::Vanna`).
        Ok(total_vanna * inst.notional.amount() / VOL_POINTS_PER_ABSOLUTE_VOL)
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
            option.validate()?;
            if !option
                .fixing_dates
                .iter()
                .zip(&option.payment_dates)
                .any(|(&fix, &pay)| pay > as_of && fix > as_of)
            {
                return Ok(0.0);
            }
            option.vol_surface_id.clone()
        };
        let base_pv = context.reprice_raw(&std::sync::Arc::clone(&context.curves), as_of)?;

        let vol_bump = bump_config::resolve(context)?.vol_bump_decimal;
        let width = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;

        let curves_vol_up =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), vol_bump)?;
        let pv_vol_up = context.reprice_raw(&curves_vol_up, as_of)?;

        if let Ok(curves_vol_down) =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), -vol_bump)
            && let Ok(pv_vol_down) = context.reprice_raw(&curves_vol_down, as_of)
        {
            // Volga per **vol point squared** (consistent with `MetricId::Volga`).
            return Ok((pv_vol_up - 2.0 * base_pv + pv_vol_down) / (width * width));
        }

        // Low-volatility regime where `-vol_bump` fails: fall back to a
        // forward second difference using `+vol_bump` and `+2 * vol_bump`.
        let curves_vol_2up =
            bump_surface_vol_absolute(&context.curves, vol_surface_id.as_str(), 2.0 * vol_bump)?;
        let pv_vol_2up = context.reprice_raw(&curves_vol_2up, as_of)?;
        Ok((pv_vol_2up - 2.0 * pv_vol_up + base_pv) / (width * width))
    }
}
