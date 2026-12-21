//! Jump-to-default on a convertible bond priced on the defaultable-equity tree.
//!
//! The `tree` model prices default as an event: at default the share price
//! jumps to zero, which extinguishes the conversion right and the coupons, and
//! the holder is paid the instrument's `recovery_rate` times the outstanding
//! principal at once, with no accrued interest. `jump_to_default` applies that
//! same event now. The `tsiveriotis_fernandes` model has no default event (it
//! puts recovery inside a blended discount spread), and a convertible without
//! a `credit_curve_id` has no default risk; asking for the metric on either is
//! an error, not a zero. A convertible's notional is positive, so a short is a
//! position with negative quantity, which flips the sign.

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{ConvertibleModel, recoverable_principal};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// `jump_to_default`: value on immediate issuer default less current value, in
/// currency, for the whole notional, from the holder's perspective.
///
/// ```text
/// jump_to_default = R × recoverable principal(as_of) − PV(as_of)
/// ```
///
/// `R` is the convertible's `recovery_rate`, the same one the tree pays. The
/// recoverable principal is the outstanding principal after events dated
/// `as_of` (capitalized PIK included, prior amortization excluded), the
/// `recovery_basis` of a recorded exercise awaiting delivery, or the pending
/// redemption of a matured contract. The shares are worth zero after default,
/// so the conversion value adds nothing. `PV` is the current value of the
/// valuation. Negative for a convertible worth more than its recovery.
pub(super) struct ConvertibleJumpToDefaultCalculator;

impl MetricCalculator for ConvertibleJumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let model = super::model::selected_model(context)?;
        let (Some(_), Some(recovery), ConvertibleModel::DefaultableEquity) =
            (&bond.credit_curve_id, bond.recovery_rate, model)
        else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "jump_to_default for convertible '{}' requires default pricing: a \
                 credit_curve_id, a recovery_rate and the 'tree' model",
                bond.id.as_str()
            )));
        };
        let principal = recoverable_principal(bond, &context.curves, context.as_of)?;
        Ok(recovery * principal - context.base_value.amount())
    }
}
