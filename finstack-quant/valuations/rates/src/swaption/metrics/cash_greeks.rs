//! Shared quote Greeks in cash units for the current valuation.

use super::config;
use crate::swaption::{GreekInputs, Swaption};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::MetricContext;

#[derive(Clone, Copy, Default)]
pub(super) struct CashGreeks {
    pub(super) delta: f64,
    pub(super) gamma: f64,
    pub(super) vega: f64,
}

/// Resolve quote Greeks only when requested. A price can be valid even when
/// its quote Greeks are undefined (for example, with zero volatility).
pub(super) fn cash_greeks(context: &mut MetricContext) -> Result<CashGreeks> {
    if let Some(greeks) = context.ext::<CashGreeks>() {
        return Ok(*greeks);
    }
    let option = context.instrument_as::<Swaption>()?;
    let inputs = match context.ext::<GreekInputs>() {
        Some(inputs) => Some(*inputs),
        None => option.greek_inputs(&context.curves, context.as_of)?,
    };
    let Some(inputs) = inputs else {
        return Ok(CashGreeks::default());
    };
    #[cfg(test)]
    crate::swaption::metric_reuse::QUOTE_GREEKS.with(|n| n.set(n.get() + 1));
    let greeks = inputs.quote().greeks(
        inputs.forward,
        option.strike_f64()?,
        inputs.time_to_expiry,
        option.option_type,
    )?;
    let notional = option.notional.amount();
    let (a_prime, a_double_prime) = if option.settlement
        == finstack_quant_valuations_core::instruments::SettlementType::Cash
        && option.cash_settlement_method == crate::swaption::CashSettlementMethod::ParYield
    {
        let disc = context
            .curves
            .get_discounting(option.get_discount_curve_id().as_ref())?;
        let df = finstack_quant_core::market_data::traits::Discounting::df_between_dates(
            disc.as_ref(),
            context.as_of,
            option.get_underlying_start_date(),
        )?;
        let (_, ap, app) = option.cash_annuity_par_yield_with_derivatives(inputs.forward)?;
        (ap * df, app * df)
    } else {
        (0.0, 0.0)
    };
    let unit_u = if a_prime != 0.0 || a_double_prime != 0.0 {
        option.price_quote_at_raw(inputs)? / (notional * inputs.annuity)
    } else {
        0.0
    };
    let cash = CashGreeks {
        delta: notional * (inputs.annuity * greeks.get_delta() + a_prime * unit_u),
        gamma: notional
            * (inputs.annuity * greeks.get_gamma()
                + 2.0 * a_prime * greeks.get_delta()
                + a_double_prime * unit_u),
        vega: greeks.get_vega() / config::VOL_PCT_SCALE * notional * inputs.annuity,
    };
    context.set_ext(cash);
    Ok(cash)
}
