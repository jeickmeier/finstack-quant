//! Stochastic prepayment specification.
//!
//! Provides a serializable specification enum for stochastic prepayment models,
//! enabling configuration and deferred construction.

use super::{
    FactorCorrelatedPrepay, RegimeSwitchingPrepay, RichardRollPrepay, StochasticPrepayment,
};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;

/// Stochastic prepayment model specification.
///
/// Allows prepayment model selection and configuration without
/// constructing the full model, enabling serialization and deferred construction.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "model", deny_unknown_fields)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum StochasticPrepaySpec {
    /// Use deterministic prepayment model (no stochastic component).
    Deterministic(PrepaymentModelSpec),

    /// Factor-correlated prepayment model.
    ///
    /// Simple stochastic model that shocks base CPR by systematic factor.
    FactorCorrelated {
        /// Base deterministic prepayment specification
        base_spec: PrepaymentModelSpec,
        /// Factor loading (typical: 0.3-0.5)
        factor_loading: f64,
        /// CPR volatility (typical: 0.15-0.30)
        cpr_volatility: f64,
    },

    /// Richard-Roll prepayment model for RMBS.
    ///
    /// Full stochastic model with refinancing incentive, seasoning and
    /// burnout.
    RichardRoll {
        /// Base CPR at full seasoning
        base_cpr: f64,
        /// Refinancing sensitivity (gamma)
        refi_sensitivity: f64,
        /// AssetPool weighted average coupon
        pool_coupon: f64,
        /// Burnout decay rate
        burnout_rate: f64,
        /// Factor loading for correlation
        #[serde(default = "default_factor_loading")]
        factor_loading: f64,
        /// CPR volatility
        #[serde(default = "default_cpr_volatility")]
        cpr_volatility: f64,
    },

    /// Regime-switching prepayment model.
    ///
    /// Two-state Markov model, initially in the low regime at origination.
    /// Every simulated month transitions before computing its monthly rate.
    /// Latent transition draws are independent of the systematic CPR shock.
    RegimeSwitching {
        /// CPR in low prepayment regime
        low_cpr: f64,
        /// CPR in high prepayment regime
        high_cpr: f64,
        /// Transition probability: low -> high (per month)
        transition_up: f64,
        /// Transition probability: high -> low (per month)
        transition_down: f64,
        /// Factor loading for systematic prepayment shocks.
        #[serde(default = "default_factor_loading")]
        factor_loading: f64,
        /// CPR volatility for systematic prepayment shocks.
        #[serde(default = "default_cpr_volatility")]
        cpr_volatility: f64,
    },
}

fn default_factor_loading() -> f64 {
    0.4
}

fn default_cpr_volatility() -> f64 {
    0.20
}

impl Default for StochasticPrepaySpec {
    fn default() -> Self {
        StochasticPrepaySpec::Deterministic(PrepaymentModelSpec::Psa {
            speed_multiplier: 1.0,
        })
    }
}

impl StochasticPrepaySpec {
    /// Create a factor-correlated prepayment spec.
    ///
    /// # Arguments
    ///
    /// * `base_spec` - Deterministic prepayment curve validated by [`Self::build`].
    ///   The first monthly prepayment rate is at seasoning one.
    /// * `factor_loading` - Systematic loading clamped to `[-1, 1]`. A positive
    ///   loading raises prepayments when the factor rises.
    /// * `cpr_volatility` - Scale of the lognormal shock to the annual
    ///   prepayment rate, clamped to `[0, 1]`.
    pub fn factor_correlated(
        base_spec: PrepaymentModelSpec,
        factor_loading: f64,
        cpr_volatility: f64,
    ) -> Self {
        StochasticPrepaySpec::FactorCorrelated {
            base_spec,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cpr_volatility: cpr_volatility.clamp(0.0, 1.0),
        }
    }

    /// Create a Richard-Roll prepayment spec.
    pub fn richard_roll(
        base_cpr: f64,
        refi_sensitivity: f64,
        pool_coupon: f64,
        burnout_rate: f64,
    ) -> Self {
        StochasticPrepaySpec::RichardRoll {
            base_cpr: base_cpr.clamp(0.0, 1.0),
            refi_sensitivity: refi_sensitivity.clamp(0.0, 10.0),
            pool_coupon,
            burnout_rate: burnout_rate.clamp(0.0, 1.0),
            factor_loading: 0.4,
            cpr_volatility: 0.20,
        }
    }

    /// Create a regime-switching prepayment spec.
    ///
    /// Starts in the low regime at origination, with one transition before
    /// each monthly prepayment observation.
    ///
    /// # Arguments
    ///
    /// * `low_cpr` - Annual conditional prepayment rate in the low regime as a
    ///   decimal fraction, clamped to `[0, 1]`.
    /// * `high_cpr` - Annual conditional prepayment rate in the high regime as a
    ///   decimal fraction, clamped to `[0, 1]`.
    /// * `transition_up` - Monthly probability of switching from low to high,
    ///   clamped to `[0, 1]`.
    /// * `transition_down` - Monthly probability of switching from high to low,
    ///   clamped to `[0, 1]`.
    pub fn regime_switching(
        low_cpr: f64,
        high_cpr: f64,
        transition_up: f64,
        transition_down: f64,
    ) -> Self {
        StochasticPrepaySpec::RegimeSwitching {
            low_cpr: low_cpr.clamp(0.0, 1.0),
            high_cpr: high_cpr.clamp(0.0, 1.0),
            transition_up: transition_up.clamp(0.0, 1.0),
            transition_down: transition_down.clamp(0.0, 1.0),
            factor_loading: default_factor_loading(),
            cpr_volatility: default_cpr_volatility(),
        }
    }

    /// Build the stochastic prepayment model from this specification.
    ///
    /// Returns `Ok(None)` for deterministic specs. The caller uses the
    /// validated underlying prepayment curve directly.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid base curve. Month-specific
    /// curve checks run at evaluation.
    pub fn build(&self) -> finstack_quant_core::Result<Option<Box<dyn StochasticPrepayment>>> {
        Ok(match self {
            StochasticPrepaySpec::Deterministic(base) => {
                base.validate()?;
                None
            }

            StochasticPrepaySpec::FactorCorrelated {
                base_spec,
                factor_loading,
                cpr_volatility,
            } => Some(Box::new(FactorCorrelatedPrepay::new(
                base_spec.clone(),
                *factor_loading,
                *cpr_volatility,
            )?)),

            StochasticPrepaySpec::RichardRoll {
                base_cpr,
                refi_sensitivity,
                pool_coupon,
                burnout_rate,
                factor_loading,
                cpr_volatility,
            } => Some(Box::new(RichardRollPrepay::new(
                *base_cpr,
                *refi_sensitivity,
                *pool_coupon,
                *burnout_rate,
                *factor_loading,
                *cpr_volatility,
            ))),

            StochasticPrepaySpec::RegimeSwitching {
                low_cpr,
                high_cpr,
                transition_up,
                transition_down,
                factor_loading,
                cpr_volatility,
            } => Some(Box::new(RegimeSwitchingPrepay::new(
                *low_cpr,
                *high_cpr,
                *transition_up,
                *transition_down,
                *factor_loading,
                *cpr_volatility,
            ))),
        })
    }

    /// Check if this is a stochastic specification.
    pub fn is_stochastic(&self) -> bool {
        !matches!(self, StochasticPrepaySpec::Deterministic(_))
    }

    /// Get the factor loading if this is a stochastic model.
    pub fn factor_loading(&self) -> Option<f64> {
        match self {
            StochasticPrepaySpec::Deterministic(_) => None,
            StochasticPrepaySpec::FactorCorrelated { factor_loading, .. }
            | StochasticPrepaySpec::RichardRoll { factor_loading, .. }
            | StochasticPrepaySpec::RegimeSwitching { factor_loading, .. } => Some(*factor_loading),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spec_default() {
        let spec = StochasticPrepaySpec::default();
        assert!(!spec.is_stochastic());
    }

    #[test]
    fn factor_correlated_prepayment_rejects_bad_curves_and_preserves_zero() {
        for base in [
            PrepaymentModelSpec::Constant { cpr: 1.01 },
            PrepaymentModelSpec::Vector {
                monthly_cpr: vec![],
            },
        ] {
            assert!(
                StochasticPrepaySpec::factor_correlated(base, 0.4, 0.2)
                    .build()
                    .is_err()
            );
        }
        let model = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model"),
            0.4,
            0.2,
        )
        .build()
        .unwrap()
        .unwrap();
        let mut state = model.initial_state(0, 0.5);
        assert_eq!(
            model
                .sample_smm(1, &[2.0], 0.05, 1.0, &mut state, 0.5)
                .unwrap(),
            0.0
        );
        assert_eq!(model.expected_smm(1).unwrap(), 0.0);
        assert!(model.conditional_smm(0, &[], 0.05, 1.0).is_err());
        assert!(
            model
                .sample_smm(0, &[], 0.05, 1.0, &mut state, 0.5)
                .is_err()
        );
        assert!(model.expected_smm(0).is_err());
    }

    #[test]
    fn test_factor_correlated_spec() {
        let spec = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::psa(1.0).expect("valid model"),
            0.4,
            0.20,
        );

        assert!(spec.is_stochastic());
        assert_eq!(spec.factor_loading(), Some(0.4));

        let model = spec.build().unwrap();
        assert!(model.is_some());
    }

    #[test]
    fn test_richard_roll_spec() {
        let spec = StochasticPrepaySpec::richard_roll(0.06, 2.0, 0.045, 0.10);

        assert!(spec.is_stochastic());
        assert!(spec.factor_loading().is_some());

        let model = spec.build().unwrap();
        assert!(model.is_some());

        let model = model.expect("Should build Richard-Roll model");
        assert!(format!("{model:?}").starts_with("RichardRollPrepay"));
    }

    #[test]
    fn test_regime_switching_spec_builds_model() {
        let spec = StochasticPrepaySpec::regime_switching(0.04, 0.18, 0.10, 0.20);

        assert!(spec.is_stochastic());
        assert!(spec.factor_loading().is_some());

        let model = spec
            .build()
            .unwrap()
            .expect("regime-switching model should build");
        assert!(format!("{model:?}").starts_with("RegimeSwitchingPrepay"));
        assert!(
            model.conditional_smm(24, &[2.0], 0.05, 1.0).unwrap() > model.expected_smm(24).unwrap()
        );
    }

    #[test]
    fn test_deterministic_build_returns_none() {
        let spec = StochasticPrepaySpec::Deterministic(
            PrepaymentModelSpec::psa(1.0).expect("valid model"),
        );

        assert!(!spec.is_stochastic());
        assert!(spec.build().unwrap().is_none());
        assert!(
            StochasticPrepaySpec::Deterministic(PrepaymentModelSpec::Constant { cpr: 1.1 })
                .build()
                .is_err()
        );
    }

    #[test]
    fn test_clamping() {
        // Factor loading should be clamped to [-1, 1]
        let spec = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::psa(1.0).expect("valid model"),
            5.0, // Too high
            2.0, // Too high
        );

        assert_eq!(spec.factor_loading(), Some(1.0));
    }
}
