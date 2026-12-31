//! Dividend risk calculator for equity options.
//!
//! Dividend01 is the change in PV for a 1bp (0.0001) move in dividend yield;
//! see [`crate::dividend01`] for the finite-difference
//! contract. For options, dividend yield affects the forward price
//! `F = S * exp((r - q) * T)`: a higher yield reduces the forward, making
//! calls less valuable and puts more valuable. For cash schedules, a basis-point
//! shock moves the prepaid-forward-equivalent yield and proportionally scales
//! future cash dividends while preserving dates.

use crate::dividend01::dividend01_central_diff;
use crate::equity_option::EquityOption;
use finstack_quant_core::Result;

use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Dividend risk calculator for equity options.
pub(crate) struct DividendRiskCalculator;

impl MetricCalculator for DividendRiskCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &EquityOption = context.instrument_as()?;
        if option.div_yield_id.is_none() {
            if super::super::pricing::has_future_discrete_dividends(option, context.as_of) {
                return Err(finstack_quant_core::Error::Validation(
                    "Dividend01 requires an active continuous div_yield_id; discrete-only schedules are not converted to a synthetic yield".into(),
                ));
            }
            return Ok(0.0);
        }
        dividend01_central_diff(option, option.div_yield_id.as_ref(), context)
    }
}
