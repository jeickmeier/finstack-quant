//! Commodity swap metrics module.
//!
//! Provides metric calculators specific to `CommoditySwap`, split into focused files.
//! The calculators compose with the shared metrics framework and are registered
//! via `register_commodity_swap_metrics`.
//!
//! Exposed metrics:
//! - commodity delta (sensitivity to floating index)
//! - theta (time decay)
//! - DV01 (interest rate sensitivity)

use crate::commodity::commodity_swap::CommoditySwap;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register all CommoditySwap metrics with the registry.
pub(crate) fn register_commodity_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CommoditySwap,
        metrics: [
            (Delta, DeltaCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_discount_only())),
        ]
    }
    Ok(())
}

/// Delta calculator for commodity swaps (per 1.0 unit of floating price).
///
/// Uses `df_between_dates(as_of, payment_date)` for base-date-safe discounting,
/// consistent with the swap's NPV calculation.
///
/// Delta measures the sensitivity of the swap's NPV to changes in the floating price.
/// For each payment period:
///
/// Delta contribution = sign × Q × DF(as_of → payment_date)
///
/// Uses `df_between_dates(as_of, payment_date)` for base-date-safe discounting.
pub(crate) struct DeltaCalculator;

impl MetricCalculator for DeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap: &CommoditySwap = context.instrument_as()?;
        swap.validate()?;
        let is_business_day = crate::commodity::averaging::business_day_filter(
            swap.effective_observation_calendar_id()?,
        )?;
        let known = context.curves.get_information_date(context.as_of);
        let fixed_dates: std::collections::BTreeSet<finstack_quant_core::dates::Date> =
            swap.past_fixings.iter().map(|(d, _)| *d).collect();
        let float_sign = match swap.side {
            PayReceive::Pay => 1.0,
            PayReceive::Receive => -1.0,
        };
        let mut delta = 0.0;
        let mut any_projected = false;
        let mut cached_disc = None;
        for (idx, period) in swap.periods()?.into_iter().enumerate() {
            let pay_date = period.get_payment_date();
            if !swap.period_is_open(pay_date, context.as_of)? {
                continue;
            }
            let (obs_start, obs_end) = swap.shifted_observation_window(&period)?;
            let (projected, total) = crate::commodity::averaging::business_day_observation_weights(
                &is_business_day,
                |date| date > known || (date == known && !fixed_dates.contains(&date)),
                obs_start,
                obs_end,
                swap.period_includes_end(&period),
            )?;
            if projected == 0 {
                continue;
            }
            any_projected = true;
            let df_pay = if pay_date == context.as_of {
                1.0
            } else {
                let disc = match &cached_disc {
                    Some(d) => d,
                    None => cached_disc.insert(
                        context
                            .curves
                            .get_discount(swap.discount_curve_id.as_str())?,
                    ),
                };
                disc.df_between_dates(context.as_of, pay_date)?
            };
            delta +=
                float_sign * swap.period_quantity(idx) * df_pay * (projected as f64 / total as f64);
        }
        if any_projected {
            let _ = context
                .curves
                .get_price_curve(swap.forward_curve_id.as_str())?;
        }
        Ok(delta)
    }
}
