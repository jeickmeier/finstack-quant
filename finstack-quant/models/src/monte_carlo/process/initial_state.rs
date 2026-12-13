//! Domain checks shared by processes with the same opening state layout.
//! The process trait checks dimensions and finite coordinates first.

use finstack_quant_core::{Error, Result};

pub(super) fn validate_initial_spots(state: &[f64]) -> Result<()> {
    if state.iter().any(|&spot| spot <= 0.0) {
        return Err(Error::Validation(
            "initial_state spots must be strictly positive".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_heston_state(state: &[f64], v0: f64) -> Result<()> {
    if !matches!(state, [spot, v] if *spot > 0.0 && *v >= 0.0 && v.to_bits() == v0.to_bits()) {
        return Err(Error::Validation(
            "initial_state must contain a strictly positive spot and model variance v0".into(),
        ));
    }
    Ok(())
}
