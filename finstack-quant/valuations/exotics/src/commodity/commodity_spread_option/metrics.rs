//! Commodity spread option metrics module.
//!
//! Provides risk sensitivities for commodity spread options:
//! - **Delta (leg 1)**: Sensitivity to leg 1 forward price (bump-and-reprice on PriceCurve)
//! - **Vega**: Volatility sensitivity (bump-and-reprice on both leg vol surfaces)
//! - **DV01**: Interest rate sensitivity (discount curve bump)
//! - **Theta**: Time decay

use crate::commodity::bump_price_curve_fraction;
use crate::commodity::commodity_spread_option::CommoditySpreadOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricRegistry, VOL_POINTS_PER_ABSOLUTE_VOL,
};
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Delta calculator for one spread leg's forward price.
struct SpreadDeltaCalculator {
    leg: u8,
}

impl MetricCalculator for SpreadDeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let inst: &CommoditySpreadOption = context.instrument_as()?;
        let known = context.curves.get_information_date(context.as_of);
        if inst.active_fixing(known, context.as_of).is_some()
            || context.as_of > inst.expiry
            || !inst.cash_is_payable(context.as_of)?
        {
            return Ok(0.0);
        }

        let bump_fraction = bump_config::resolve(context)?.spot_bump_decimal;

        let curve_id = match self.leg {
            1 => &inst.leg1_forward_curve_id,
            2 => &inst.leg2_forward_curve_id,
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid spread leg".into(),
                ));
            }
        };

        let market_up =
            bump_price_curve_fraction(&context.curves, curve_id.as_str(), bump_fraction)?;
        let market_down =
            bump_price_curve_fraction(&context.curves, curve_id.as_str(), -bump_fraction)?;
        let f_up = inst.leg_forward(&market_up, curve_id)?;
        let f_down = inst.leg_forward(&market_down, curve_id)?;
        let span = f_up - f_down;
        if !span.is_finite() || span <= 0.0 {
            return Ok(0.0);
        }

        let pv_up = inst.value_raw(&market_up, context.as_of)?;
        let pv_down = inst.value_raw(&market_down, context.as_of)?;

        Ok((pv_up - pv_down) / span)
    }
}

/// Vega calculator for one spread leg's volatility surface, or both.
///
/// Bumps the leg surface (`Some(leg)`) or each distinct leg surface once
/// (`None`, the headline `Vega`) by the resolved vol bump (default 1 vol
/// point) and reports the result per vol point. The Kirk pricer reads the
/// surfaces directly, so the surfaces are bumped even when an implied-vol
/// override is set (the core `GenericFdVega` would bump that unused quote).
struct SpreadVegaCalculator {
    leg: Option<u8>,
}

impl MetricCalculator for SpreadVegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let inst: &CommoditySpreadOption = context.instrument_as()?;
        let known = context.curves.get_information_date(context.as_of);
        if inst.active_fixing(known, context.as_of).is_some()
            || context.as_of >= inst.expiry
            || !inst.cash_is_payable(context.as_of)?
        {
            return Ok(0.0);
        }

        let vol_bump = bump_config::resolve(context)?.vol_bump_decimal;

        let bump = finstack_quant_valuations_core::metrics::bump_surface_vol_absolute;
        let bump_market = |amount: f64| match self.leg {
            Some(1) => bump(&context.curves, inst.leg1_vol_surface_id.as_str(), amount),
            Some(2) => bump(&context.curves, inst.leg2_vol_surface_id.as_str(), amount),
            None => {
                let first = bump(&context.curves, inst.leg1_vol_surface_id.as_str(), amount)?;
                if inst.leg1_vol_surface_id == inst.leg2_vol_surface_id {
                    Ok(first)
                } else {
                    bump(&first, inst.leg2_vol_surface_id.as_str(), amount)
                }
            }
            Some(_) => Err(finstack_quant_core::Error::Validation(
                "invalid spread-option vega leg".into(),
            )),
        };
        let pv_up = inst.value(&bump_market(vol_bump)?, context.as_of)?.amount();
        let surface_is_low = |id: &str| -> finstack_quant_core::Result<bool> {
            let surface = context.curves.get_surface(id)?;
            Ok(
                finstack_quant_valuations_core::metrics::min_grid_vol(&surface)?
                    .is_some_and(|v| v <= vol_bump),
            )
        };
        let low_vol = match self.leg {
            Some(1) => surface_is_low(inst.leg1_vol_surface_id.as_str())?,
            Some(2) => surface_is_low(inst.leg2_vol_surface_id.as_str())?,
            None => {
                surface_is_low(inst.leg1_vol_surface_id.as_str())?
                    || surface_is_low(inst.leg2_vol_surface_id.as_str())?
            }
            Some(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid spread-option vega leg".into(),
                ));
            }
        };
        if low_vol {
            let pv_base = context.base_value.amount();
            return Ok((pv_up - pv_base) / (vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL));
        }
        let pv_dn = inst
            .value(&bump_market(-vol_bump)?, context.as_of)?
            .amount();

        // Report cash P&L per one-vol-point move: normalise by the bump width
        // expressed in vol points (2.0 at the 1 vol-point default).
        Ok((pv_up - pv_dn) / (2.0 * vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL))
    }
}

/// Register commodity spread option metrics with the registry.
pub(crate) fn register_commodity_spread_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CommoditySpreadOption,
        metrics: [
            (Vega, SpreadVegaCalculator { leg: None }),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_discount_only())),
        ],
        custom: [
            ("delta::leg1", SpreadDeltaCalculator { leg: 1 }),
            ("delta::leg2", SpreadDeltaCalculator { leg: 2 }),
            ("vega::leg1", SpreadVegaCalculator { leg: Some(1) }),
            ("vega::leg2", SpreadVegaCalculator { leg: Some(2) }),
        ]
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    #[test]
    fn spread_option_low_vol_uses_forward_difference_vega() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2025 - 07 - 01);
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let p1 = PriceCurve::builder("LEG1")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 80.0), (1.0, 82.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("p1");
        let p2 = PriceCurve::builder("LEG2")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 70.0), (1.0, 72.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("p2");
        let low_vol = VolSurface::from_grid(
            "V1",
            &[0.1, 1.0],
            &[50.0, 100.0],
            &[0.005; 4],
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("v1");
        let v2 = VolSurface::from_grid(
            "V2",
            &[0.1, 1.0],
            &[50.0, 100.0],
            &[0.20; 4],
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("v2");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(p1)
            .expect("p1")
            .insert(p2)
            .expect("p2")
            .insert_surface(low_vol)
            .insert_surface(v2);

        let opt = CommoditySpreadOption::builder()
            .id(finstack_quant_core::types::InstrumentId::new(
                "SPREAD-LOW-VOL",
            ))
            .currency(Currency::USD)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .strike(10.0)
            .quantity(100.0)
            .leg1_forward_curve_id(finstack_quant_core::types::CurveId::new("LEG1"))
            .leg2_forward_curve_id(finstack_quant_core::types::CurveId::new("LEG2"))
            .leg1_vol_surface_id(finstack_quant_core::types::CurveId::new("V1"))
            .leg2_vol_surface_id(finstack_quant_core::types::CurveId::new("V2"))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .correlation(0.5)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("spread");
        let res = opt
            .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
            .expect("low-vol vega must succeed");
        let vega = res.metric(MetricId::Vega).expect("vega");
        assert!(vega.is_finite() && vega >= 0.0, "vega={vega}");
    }

    #[test]
    fn spread_option_above_low_vol_threshold_uses_central_difference_vega() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2025 - 07 - 01);
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
        let p1 = PriceCurve::builder("LEG1")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 80.0), (1.0, 82.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("p1");
        let p2 = PriceCurve::builder("LEG2")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 70.0), (1.0, 72.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("p2");
        let opts = finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        };
        let v1 = VolSurface::from_grid("V1", &[0.1, 1.0], &[50.0, 100.0], &[0.015; 4], opts, None)
            .expect("v1");
        let v2 = VolSurface::from_grid("V2", &[0.1, 1.0], &[50.0, 100.0], &[0.20; 4], opts, None)
            .expect("v2");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(p1)
            .expect("p1")
            .insert(p2)
            .expect("p2")
            .insert_surface(v1)
            .insert_surface(v2);

        let opt = CommoditySpreadOption::builder()
            .id(finstack_quant_core::types::InstrumentId::new(
                "SPREAD-CENTRAL-DIFF",
            ))
            .currency(Currency::USD)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .strike(10.0)
            .quantity(100.0)
            .leg1_forward_curve_id(finstack_quant_core::types::CurveId::new("LEG1"))
            .leg2_forward_curve_id(finstack_quant_core::types::CurveId::new("LEG2"))
            .leg1_vol_surface_id(finstack_quant_core::types::CurveId::new("V1"))
            .leg2_vol_surface_id(finstack_quant_core::types::CurveId::new("V2"))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .correlation(0.5)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("spread");
        let res = opt
            .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
            .expect("above-threshold vega must succeed");
        let vega = res.metric(MetricId::Vega).expect("vega");
        // Offline Kirk central-difference reference at 1 vol-point bump (forward diff is ~10.2957).
        let expected = 9.835_543_548_122_615;
        assert!(
            (vega - expected).abs() < 1e-8,
            "expected central-diff vega {expected}, got {vega}"
        );
    }
}
