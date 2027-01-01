//! Soft-call trigger admission and evaluation on the convertible lattice.
//!
//! Under Rec 02 §5, the one-factor equity lattice admits only single-observation
//! spot triggers (`observation_days == 1` and `required_days_above == 1`),
//! evaluated deterministically at each node as `spot >= level`. Unresolved
//! rolling-count history (`observation_days > 1` or `required_days_above > 1`)
//! fails model admission rather than substituting a driftless Markov
//! approximation.

use crate::PriceTrigger;
use finstack_quant_core::{Error, Result};

/// Admitted soft-call trigger condition evaluated at each lattice node.
#[derive(Debug, Clone, Copy)]
pub(super) struct SoftCallCondition {
    /// Trigger level `H` in currency per share.
    level: f64,
}

impl SoftCallCondition {
    /// Validate model admission for a soft-call trigger on the one-factor
    /// convertible lattice.
    ///
    /// # Arguments
    ///
    /// * `trigger` - Trigger terms: level as a percent of the conversion price
    ///   and the `required_days_above` of `observation_days` rule.
    /// * `conversion_price` - Effective conversion price in currency per share;
    ///   the trigger level is `conversion_price × threshold_pct / 100`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `observation_days > 1` or
    /// `required_days_above > 1` (unresolved rolling observation-count history
    /// is not admitted on the one-factor binomial lattice per Rec 02 §5), or
    /// when `conversion_price` is not finite and positive.
    pub(super) fn new(trigger: &PriceTrigger, conversion_price: f64) -> Result<Self> {
        trigger.validate("soft_call_trigger")?;
        if !conversion_price.is_finite() || conversion_price <= 0.0 {
            return Err(Error::Validation(format!(
                "soft-call trigger requires a finite positive conversion price, got {conversion_price}"
            )));
        }
        if trigger.observation_days > 1 || trigger.required_days_above > 1 {
            return Err(Error::Validation(format!(
                "convertible soft-call trigger requires {} of {} trading days; unresolved \
                 rolling-count price history is not admitted on the one-factor binomial lattice \
                 (Rec 02 §5). Only single-observation spot triggers (observation_days == 1, \
                 required_days_above == 1) are supported",
                trigger.required_days_above, trigger.observation_days
            )));
        }
        Ok(Self {
            level: trigger.level(conversion_price),
        })
    }

    /// Indicator (`1.0` or `0.0`) that the single-observation trigger is met at
    /// a node with share price `spot`.
    ///
    /// # Arguments
    ///
    /// * `spot` - Node share price in currency per share.
    pub(super) fn at_spot(self, spot: f64) -> f64 {
        if spot >= self.level { 1.0 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_observation_trigger_is_exact_spot_comparison() {
        let trigger = PriceTrigger {
            threshold_pct: 130.0,
            observation_days: 1,
            required_days_above: 1,
        };
        let cond = SoftCallCondition::new(&trigger, 100.0).expect("single observation admitted");
        assert_eq!(cond.at_spot(129.99), 0.0);
        assert_eq!(cond.at_spot(130.0), 1.0);
        assert_eq!(cond.at_spot(150.0), 1.0);
    }

    #[test]
    fn rolling_count_soft_call_trigger_fails_model_admission() {
        let trigger = PriceTrigger {
            threshold_pct: 130.0,
            observation_days: 30,
            required_days_above: 20,
        };
        let err = SoftCallCondition::new(&trigger, 100.0)
            .expect_err("rolling-count trigger must fail admission");
        let msg = err.to_string();
        assert!(
            msg.contains("rolling-count") && msg.contains("20 of 30"),
            "{msg}"
        );

        let two_day = PriceTrigger {
            threshold_pct: 130.0,
            observation_days: 2,
            required_days_above: 1,
        };
        assert!(SoftCallCondition::new(&two_day, 100.0).is_err());
    }
}
