//! How and when a claim ends: called, put, defaulted or repaid at maturity.
//!
//! The figures are rolled back through a lattice beside the price and use the
//! decision the price already made at each node, so the two cannot disagree.
//! At each node:
//!
//! - a call or put ends the claim there. A call with chance `p`
//!   ([`CallExercise::Rate`](super::tree_framework::CallExercise::Rate)) ends
//!   that share of it and leaves `1 - p` outstanding;
//! - what is still outstanding defaults over the next step with chance
//!   `1 - exp(-hazard * dt)`, and otherwise moves to the next nodes;
//! - at the last step the rest is repaid at maturity.
//!
//! The chances are not discounted and belong to the pricing measure: they say
//! what the model price assumes and are not forecasts.

use super::tree_framework::NodeClaim;

/// Chance of each way a claim can end, and when it ends.
///
/// The four chances exclude each other and add to one. Times are in the units
/// of the lattice's time grid, measured from its first step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClaimOutcomes {
    /// Chance that the issuer calls.
    pub call: f64,
    /// Chance that the holder puts.
    pub put: f64,
    /// Chance of default before any call, put or maturity.
    pub default: f64,
    /// Chance that the claim is repaid at maturity.
    pub maturity: f64,
    /// Expected time until the claim ends, whichever way it ends. It is not
    /// weighted by principal, so it differs from a weighted average life when
    /// principal amortizes.
    pub life: f64,
    /// Time of each call weighted by its chance.
    weighted_call_time: f64,
}

impl ClaimOutcomes {
    /// Expected time of the call given that the issuer calls; `None` when the
    /// issuer never does.
    #[must_use]
    pub fn call_time(&self) -> Option<f64> {
        (self.call > 0.0).then(|| self.weighted_call_time / self.call)
    }

    /// Repaid at the last step.
    pub(crate) fn matured() -> Self {
        Self {
            maturity: 1.0,
            ..Self::default()
        }
    }

    /// Outcomes of a claim held over one step of `dt` years with a constant
    /// `hazard`, from the outcomes at the next nodes and the chance of each.
    pub(crate) fn held(branches: [(f64, Self); 4], hazard: f64, dt: f64) -> Self {
        let mut next = Self::default();
        for (chance, node) in branches {
            next.add(chance, &node);
        }
        let default = -(-hazard * dt).exp_m1();
        let mut held = Self {
            default,
            // Expected part of the step that passes before a default.
            life: if hazard > 0.0 { default / hazard } else { dt },
            ..Self::default()
        };
        held.add(1.0 - default, &next);
        held
    }

    /// Apply the holder's put, then the issuer's call, taken in `claim` at
    /// `time` to the outcomes of holding on.
    pub(crate) fn exercised(self, claim: &NodeClaim, time: f64) -> Self {
        let held_value = claim.held();
        let held = if held_value > claim.hold {
            Self {
                put: 1.0,
                ..Self::default()
            }
        } else {
            self
        };
        let Some(cap) = claim.cap else {
            return held;
        };
        let call = cap.call_probability(held_value);
        let mut outcomes = Self {
            call,
            weighted_call_time: call * time,
            ..Self::default()
        };
        outcomes.add(1.0 - call, &held);
        outcomes
    }

    fn add(&mut self, chance: f64, other: &Self) {
        self.call += chance * other.call;
        self.put += chance * other.put;
        self.default += chance * other.default;
        self.maturity += chance * other.maturity;
        self.life += chance * other.life;
        self.weighted_call_time += chance * other.weighted_call_time;
    }
}
