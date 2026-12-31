//! Shared Dividend01 finite difference for equity instruments.
//!
//! Dividend01 is the change in PV for a 1bp (0.0001) absolute move in the
//! dividend-yield scalar, computed as a central difference with the downside
//! bump clamped at zero.
//!
//! # One-sided degradation near zero dividend yield
//!
//! When the baseline yield `q0 < ONE_BASIS_POINT` the clamp engages and
//! `actual_width < 2 * dq`, so the difference is no longer centred on `q0`.
//! `scaled_central_diff_by_width` rescales by the true width, so the `$/bp`
//! magnitude is correct, but the Greek silently degrades to a one-sided
//! (forward) difference. This is an accepted approximation.
//!
//! The dividend-yield scalar may be stored as either a unitless
//! [`MarketScalar`](finstack_quant_core::market_data::scalars::MarketScalar) or a price
//! [`MarketScalar`](finstack_quant_core::market_data::scalars::MarketScalar); both are read through `scalar_numeric_value`.

use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::types::PriceId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{
    MetricContext, replace_scalar_value, scalar_numeric_value, scaled_central_diff_by_width,
};

/// Central-difference Dividend01 of `instrument` with respect to the
/// `div_yield_id` scalar in `context.curves`.
///
/// # Arguments
///
/// * `instrument` - Instrument revalued via `Instrument::value` at each bump.
/// * `div_yield_id` - Dividend-yield scalar to bump; `None` means no dividend
///   exposure and yields `0.0`.
/// * `context` - Metric context supplying the base market and valuation date.
pub(crate) fn dividend01_central_diff(
    instrument: &dyn Instrument,
    div_yield_id: Option<&PriceId>,
    context: &MetricContext,
) -> Result<f64> {
    let Some(div_yield_id) = div_yield_id else {
        return Ok(0.0);
    };
    let as_of = context.as_of;
    let current_scalar = context.curves.get_price(div_yield_id)?;
    let q0 = scalar_numeric_value(current_scalar);
    let q_up_val = q0 + ONE_BASIS_POINT;
    let q_down_val = q0 - ONE_BASIS_POINT;
    let actual_width = q_up_val - q_down_val;
    if !(q_up_val > q0 && q0 > q_down_val) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "dividend01 bump around {q0} is not strictly ordered in f64 ({q_down_val}, {q0}, {q_up_val})"
        )));
    }

    let curves_up = replace_scalar_value(
        &context.curves,
        div_yield_id.as_str(),
        current_scalar,
        q_up_val,
    )?;
    let pv_up = context.reprice_instrument_raw(instrument, &curves_up, as_of)?;
    let curves_down = replace_scalar_value(
        &context.curves,
        div_yield_id.as_str(),
        current_scalar,
        q_down_val,
    )?;
    let pv_down = context.reprice_instrument_raw(instrument, &curves_down, as_of)?;

    // MetricId contract: Dividend01 is $/bp (dPV for a 1bp absolute q move).
    // The up-bump always lifts the width by `ONE_BASIS_POINT`, so it is
    // non-degenerate; a degenerate width surfaces as an `Err`.
    scaled_central_diff_by_width(pv_up, pv_down, actual_width, ONE_BASIS_POINT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equity_option::EquityOption;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{
        context::MarketContext,
        scalars::MarketScalar,
        surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::DiscountCurve,
    };
    use finstack_quant_models::types::OptionType;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn dividend01_of_a_european_call_uses_the_available_bump_width() {
        let as_of = date!(2025 - 01 - 01);
        let mut call = EquityOption::european(crate::equity_option::EquityOptionParams {
            id: "DIV".into(),
            ticker: "EQ".into(),
            strike: 100.0,
            expiry: date!(2026 - 01 - 01),
            quantity: 1.0,
            currency: Currency::USD,
            option_type: OptionType::Call,
            discount_curve_id: "USD-OIS".into(),
        })
        .expect("European option");
        call.div_yield_id = Some(PriceId::new("EQ-DIV"));
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("curve"))
            .expect("discount market")
            .insert_surface(
                VolSurface::flat(
                    "EQ-VOL",
                    0.2,
                    VolSurfaceAxis::Strike,
                    VolQuoteType::BlackLognormal,
                )
                .expect("surface")
                .with_expiry_clock(
                    finstack_quant_valuations_test_support::volatility::act365f_clock(as_of),
                ),
            )
            .insert_price("EQ-SPOT", MarketScalar::unitless(100.0).expect("spot"));

        // Offline QuantLib 1.43 BlackCalculator USD changes per bp for signed
        // two-sided yield endpoints [q-1bp, q+1bp]. Zero is not floored.
        for (q, expected) in [
            (0.02, -0.004900993439876296),
            (0.00003, -0.0053975210700656),
            (0.0, -0.0053982784313895),
            (-0.005, -0.005524938046280944),
        ] {
            let curves = market
                .clone()
                .insert_price("EQ-DIV", MarketScalar::unitless(q).expect("yield"));
            let pv = call.value(&curves, as_of).expect("premium");
            let ctx = MetricContext::new(
                Arc::new(call.clone()),
                Arc::new(curves),
                as_of,
                pv,
                MetricContext::default_config(),
            );
            let actual = dividend01_central_diff(&call, call.div_yield_id.as_ref(), &ctx)
                .expect("Dividend01");
            assert!(
                (actual - expected).abs() < 1e-10,
                "yield {q}, Dividend01 {actual}"
            );
        }
    }
}
