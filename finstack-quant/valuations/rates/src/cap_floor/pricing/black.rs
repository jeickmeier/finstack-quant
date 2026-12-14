//! Apply the caplet accrual, discount factor and notional to the unit
//! Black or shifted Black premium.

use super::CapletFloorletInputs;
use finstack_quant_models::closed_form::{black_shifted_price, black76_price};
use finstack_quant_models::types::OptionType;

/// Discount a single unit Black premium, preserving the original rate and strike.
pub(crate) fn price_caplet_floorlet_raw(
    inputs: CapletFloorletInputs,
    shift: Option<f64>,
) -> finstack_quant_core::Result<f64> {
    let side = OptionType::from(inputs.is_cap);
    let t = inputs.time_to_fixing;
    let unit = match shift {
        Some(s) => black_shifted_price(inputs.forward, inputs.strike, inputs.sigma, t, s, side)?,
        None => black76_price(inputs.forward, inputs.strike, inputs.sigma, t, side)?,
    };
    let pv = inputs.discount_factor * inputs.accrual_year_fraction * inputs.notional * unit;
    finstack_quant_core::validation::validate_f64_finite(pv, "discounted Black caplet premium")?;
    Ok(pv)
}
