//! Bachelier (normal) model helpers for interest rate caplets/floorlets.
//!
//! This pricing path is used when cap/floor volatility is quoted in normal terms
//! (absolute rate units), which is common in low/negative-rate environments.

use super::CapletFloorletInputs;
use finstack_quant_models::closed_form::bachelier_price;

use finstack_quant_models::types::OptionType;

/// Price a caplet/floorlet using Bachelier's normal model.
pub(crate) fn price_caplet_floorlet_raw(
    inputs: CapletFloorletInputs,
) -> finstack_quant_core::Result<f64> {
    let is_cap = inputs.is_cap;
    let notional = inputs.notional;
    let strike = inputs.strike;
    let forward = inputs.forward;
    let df = inputs.discount_factor;
    let sigma = finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma(
        inputs.sigma,
    )?;
    let t_fix = inputs.time_to_fixing;
    let tau = inputs.accrual_year_fraction;

    if !forward.is_finite()
        || !strike.is_finite()
        || !sigma.is_finite()
        || !t_fix.is_finite()
        || !tau.is_finite()
        || !df.is_finite()
        || !notional.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "Normal cap/floor pricing received non-finite input".to_string(),
        ));
    }

    if tau < 0.0 || df < 0.0 || notional < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Normal cap/floor pricing requires non-negative notional, discount factor, and accrual"
                .to_string(),
        ));
    }

    let annuity = notional * tau * df;
    let option_type = if is_cap {
        OptionType::Call
    } else {
        OptionType::Put
    };

    let pv = annuity * bachelier_price(forward, strike, sigma, t_fix.max(0.0), option_type)?;
    if !pv.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Normal cap/floor pricing produced non-finite PV: forward={}, strike={}, sigma={}, t={}",
            forward, strike, sigma, t_fix
        )));
    }

    Ok(pv)
}
