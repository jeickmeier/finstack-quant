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
    let cash = CashGreeks {
        delta: greeks.get_delta() * notional * inputs.annuity,
        gamma: greeks.get_gamma() * notional * inputs.annuity,
        vega: greeks.get_vega() / config::VOL_PCT_SCALE * notional * inputs.annuity,
    };
    context.set_ext(cash);
    Ok(cash)
}
