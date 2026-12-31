//! Product-owned dated cash booked away from lattice nodes.

use finstack_quant_core::{
    Error, Result,
    math::{Compounding, scale_mul_exp, summation::NeumaierAccumulator},
};
use finstack_quant_models::trees::tree_framework::tree_oas_shift;

/// Amount already moved to the grid on the base curve, event time minus
/// node time in years, and dated event DF divided by node DF.
pub(crate) type DatedPiece = (f64, f64, f64);

/// Apply a continuous timing shift or convert periodic OAS on the
/// actual event-to-node forward at the terminal boundary.
pub(crate) fn dated_amount(pieces: &[DatedPiece], spread: f64, basis: Compounding) -> Result<f64> {
    let mut total = NeumaierAccumulator::new();
    for &(amount, offset, factor) in pieces {
        if amount == 0.0 || offset == 0.0 || spread == 0.0 {
            total.add(amount)?;
            continue;
        }
        let shift = if basis == Compounding::Continuous {
            spread
        } else {
            if !factor.is_finite() || factor <= 0.0 {
                return Err(Error::Validation(
                    "invalid dated cash discount ratio".into(),
                ));
            }
            tree_oas_shift(-factor.ln() / offset, spread, basis)?
        };
        total.add(scale_mul_exp(amount.abs(), -shift * offset)?.copysign(amount))?;
    }
    total.get_total()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dated_cash_preserves_the_quoted_spread_basis() -> Result<()> {
        // Decision 003 independent controls. A unit payment 0.75 model years
        // after the node, Simple base 12%, with a 200 bp quote. The amount
        // is already moved to the node at the unshifted factor.
        let payment = [(0.9174311926605505, 0.75, 0.9174311926605505)];
        for (basis, expected) in [
            (Compounding::Continuous, 0.9037724216541859),
            (Compounding::SEMI_ANNUAL, 0.9045897380164029),
        ] {
            let actual = dated_amount(&payment, 0.02, basis)?;
            assert!((actual - expected).abs() < 1e-14);
        }
        Ok(())
    }
}
