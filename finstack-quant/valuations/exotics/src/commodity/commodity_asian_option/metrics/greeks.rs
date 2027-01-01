//! Forward-delta calculator for commodity Asian options.
//!
//! Bump-and-reprice (central finite difference), since there are no
//! closed-form analytical greeks for arithmetic Asian options: the forward
//! price curve (PriceCurve) is bumped by ±`spot_bump_decimal` (default 1%) in
//! parallel. Vega is the core `GenericFdVega`.
//!
//! Bump sizes resolve from `metric_pricing_overrides.bump_config` and the
//! `valuations.sensitivities.v1` config extension.

use crate::commodity::bump_price_curve_fraction;
use crate::commodity::commodity_asian_option::CommodityAsianOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Delta calculator for commodity Asian options (forward curve sensitivity).
///
/// Uses central finite difference on the forward price curve:
/// ```text
/// Delta = (PV_up - PV_down) / (2 * bump_size)
/// ```
/// where `bump_size` is the resolved spot bump (default 1%) of the average
/// forward price, and the PriceCurve is bumped by the same relative amount.
pub(super) struct AsianDeltaCalculator;

impl MetricCalculator for AsianDeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let asian: &CommodityAsianOption = context.instrument_as()?;
        if !asian.cash_is_payable(context.as_of)? {
            return Ok(0.0);
        }
        let known = context.curves.get_information_date(context.as_of);
        let future_count = asian
            .fixing_dates
            .iter()
            .filter(|date| **date > known)
            .count();
        if future_count == 0 {
            return Ok(0.0);
        }

        let bump_fraction = bump_config::resolve(context)?.spot_bump_decimal;
        let curve_id = asian.forward_curve_id.as_str();
        let market_up = bump_price_curve_fraction(&context.curves, curve_id, bump_fraction)?;
        let market_down = bump_price_curve_fraction(&context.curves, curve_id, -bump_fraction)?;

        let (sum_up, cnt_up) = asian.future_forwards(&market_up, context.as_of)?;
        let (sum_dn, cnt_dn) = asian.future_forwards(&market_down, context.as_of)?;
        if cnt_up == 0 || cnt_up != cnt_dn {
            return Ok(0.0);
        }
        let mean_span = (sum_up / cnt_up as f64) - (sum_dn / cnt_dn as f64);
        if !mean_span.is_finite() || mean_span <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityAsianOption '{}' delta requires an ordered positive forward bump span, got {mean_span}",
                asian.id
            )));
        }

        let pv_up = asian.value_raw(&market_up, context.as_of)?;
        let pv_down = asian.value_raw(&market_down, context.as_of)?;

        // Directional secant: signed dPV / d(mean pending forward).
        Ok((pv_up - pv_down) / mean_span)
    }
}
