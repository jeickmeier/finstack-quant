//! Explicit monthly prepayment elections, checked on build and restoration.

use super::{
    FactorCorrelatedPrepay, RefinancingBurnout, RegimeSwitchingPrepay, StochasticPrepayment,
};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_unit_interval,
};

/// Initial regime immediately before the first simulated month.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RegimeInitialization {
    /// Start Low at origination and use the chain's age distribution without survivor information.
    AgeOnly,
    /// A previously observed Low regime at the supplied completed age.
    KnownLow,
    /// A previously observed High regime at the supplied positive completed age.
    KnownHigh,
}

/// Product-owned prepayment scenario applied once per model month.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    remote = "Self",
    tag = "model",
    rename_all = "snake_case",
    deny_unknown_fields
)]
#[non_exhaustive]
pub enum StochasticPrepaySpec {
    /// Apply the unshocked cashflow curve.
    Deterministic(PrepaymentModelSpec),
    /// Shock the annual CPR before conversion to monthly mortality.
    FactorCorrelated {
        /// Conditional CPR curve. ABS count benchmarks cannot be shocked.
        base_spec: PrepaymentModelSpec,
        /// Signed log-CPR response to a one-sigma common factor move.
        log_loading: f64,
    },
    /// Rate-sensitive refinancing with feedback against baseline monthly speed.
    RefinancingBurnout {
        /// Full-season annual CPR in `[0, 1]`.
        base_cpr: f64,
        /// Nonnegative amplitude of the refinancing response.
        refi_sensitivity: f64,
        /// Nonnegative arctangent slope per unit decimal rate.
        refi_slope: f64,
        /// Annual decimal weighted average coupon.
        pool_coupon: f64,
        /// Monthly feedback coefficient in `[0, 1]`.
        burnout_rate: f64,
        /// Remaining prepayment propensity in `[0, 1]` at the start of the first simulation month.
        initial_burnout: f64,
        /// Required for a nonzero stochastic burnout baseline. Bounds all
        /// Gaussian integration work for one monthly baseline calculation.
        baseline_controls: Option<super::super::MonthlyControls>,
        /// Signed log-CPR response to a one-sigma common factor move.
        log_loading: f64,
    },
    /// Low-origin two-state model with monthly transitions before each observation.
    RegimeSwitching {
        /// Observed prior regime or explicit age-only initialization from Low.
        initialization: RegimeInitialization,
        /// Lower annual CPR in `[0, 1]`.
        low_cpr: f64,
        /// Upper annual CPR in `[low_cpr, 1]`.
        high_cpr: f64,
        /// Monthly probability of switching from low to high.
        transition_up: f64,
        /// Monthly probability of switching from high to low.
        transition_down: f64,
        /// Signed log-CPR response to a one-sigma common factor move.
        log_loading: f64,
    },
}

impl serde::Serialize for StochasticPrepaySpec {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for StochasticPrepaySpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spec = Self::deserialize(deserializer)?;
        spec.build().map_err(serde::de::Error::custom)?;
        Ok(spec)
    }
}

impl StochasticPrepaySpec {
    /// Select a signed shock to the annual CPR.
    ///
    /// # Arguments
    /// * `base_spec` - Cashflow curve supplying the annual CPR at each applied model month.
    /// * `log_loading` - Finite change in log annual CPR per one-sigma factor move.
    pub fn factor_correlated(base_spec: PrepaymentModelSpec, log_loading: f64) -> Self {
        Self::FactorCorrelated {
            base_spec,
            log_loading,
        }
    }

    /// Validate the full election and prepare the stochastic transformation.
    /// A deterministic election delegates directly to the cashflow curve.
    pub fn build(&self) -> finstack_quant_core::Result<Option<Box<dyn StochasticPrepayment>>> {
        Ok(match self {
            Self::Deterministic(base) => {
                base.validate()?;
                None
            }
            Self::FactorCorrelated {
                base_spec,
                log_loading,
            } => Some(Box::new(FactorCorrelatedPrepay::new(
                base_spec.clone(),
                *log_loading,
            )?)),
            Self::RefinancingBurnout {
                base_cpr,
                refi_sensitivity,
                refi_slope,
                pool_coupon,
                burnout_rate,
                initial_burnout,
                baseline_controls,
                log_loading,
            } => {
                validate_f64_unit_interval(*base_cpr, "base_cpr")?;
                validate_f64_non_negative(*refi_sensitivity, "refi_sensitivity")?;
                validate_f64_non_negative(*refi_slope, "refi_slope")?;
                validate_f64_finite(*pool_coupon, "pool_coupon")?;
                validate_f64_unit_interval(*burnout_rate, "burnout_rate")?;
                validate_f64_unit_interval(*initial_burnout, "initial_burnout")?;
                validate_f64_finite(*log_loading, "log_loading")?;
                if *base_cpr > 0.0 && *burnout_rate > 0.0 && *log_loading != 0.0 {
                    baseline_controls
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "stochastic burnout requires baseline_controls".into(),
                            )
                        })?
                        .omitted_mass()?;
                } else if let Some(controls) = baseline_controls {
                    controls.omitted_mass()?;
                }
                Some(Box::new(RefinancingBurnout::new(
                    *base_cpr,
                    *refi_sensitivity,
                    *pool_coupon,
                    *burnout_rate,
                    *log_loading,
                    *refi_slope,
                )))
            }
            Self::RegimeSwitching {
                initialization,
                low_cpr,
                high_cpr,
                transition_up,
                transition_down,
                log_loading,
            } => {
                validate_f64_unit_interval(*low_cpr, "low_cpr")?;
                validate_f64_unit_interval(*high_cpr, "high_cpr")?;
                validate_f64_unit_interval(*transition_up, "transition_up")?;
                validate_f64_unit_interval(*transition_down, "transition_down")?;
                validate_f64_finite(*log_loading, "log_loading")?;
                if low_cpr > high_cpr {
                    return Err(finstack_quant_core::Error::Validation(
                        "low_cpr must not exceed high_cpr".into(),
                    ));
                }
                Some(Box::new(RegimeSwitchingPrepay::new(
                    *low_cpr,
                    *high_cpr,
                    *transition_up,
                    *transition_down,
                    *log_loading,
                    *initialization,
                )))
            }
        })
    }

    /// Whether a systematic shock or latent prepayment regime is selected.
    pub fn is_stochastic(&self) -> bool {
        !matches!(self, Self::Deterministic(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factor_correlated_prepayment_rejects_bad_curves_and_preserves_zero() {
        assert!(PrepaymentModelSpec::constant_cpr(1.01).is_err());
        assert!(PrepaymentModelSpec::vector(vec![]).is_err());
        let model = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model"),
            0.08,
        )
        .build()
        .unwrap()
        .unwrap();
        let mut state = model.initial_state(0, None).expect("initial state");
        assert_eq!(
            model
                .sample_smm(1, &[2.0], 0.05, 1.0, &mut state, None)
                .unwrap(),
            0.0
        );
        assert_eq!(
            model
                .expected_smm(1, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate,
            0.0
        );
        assert!(model.conditional_smm(0, &[], 0.05, 1.0).is_err());
        assert!(
            model
                .sample_smm(0, &[], 0.05, 1.0, &mut state, None)
                .is_err()
        );
        assert!(model.expected_smm(0, None).is_err());
    }

    #[test]
    fn test_factor_correlated_spec() {
        let spec = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::psa(1.0).expect("valid model"),
            0.08,
        );

        assert!(spec.is_stochastic());

        let model = spec.build().unwrap();
        assert!(model.is_some());
    }

    #[test]
    fn test_refinancing_burnout_spec() {
        let spec = StochasticPrepaySpec::RefinancingBurnout {
            base_cpr: 0.06,
            refi_sensitivity: 2.0,
            pool_coupon: 0.045,
            burnout_rate: 0.10,
            refi_slope: 20.0,
            initial_burnout: 1.0,
            baseline_controls: Some(crate::credit::pool::smm::TEST_CONTROLS),
            log_loading: 0.08,
        };

        assert!(spec.is_stochastic());

        let model = spec.build().unwrap();
        assert!(model.is_some());

        let model = model.expect("Should build RefinancingBurnout model");
        assert!(format!("{model:?}").starts_with("RefinancingBurnout"));
    }

    #[test]
    fn test_regime_switching_spec_builds_model() {
        let spec = StochasticPrepaySpec::RegimeSwitching {
            initialization: RegimeInitialization::AgeOnly,
            low_cpr: 0.04,
            high_cpr: 0.18,
            transition_up: 0.10,
            transition_down: 0.20,
            log_loading: 0.08,
        };

        assert!(spec.is_stochastic());

        let model = spec
            .build()
            .unwrap()
            .expect("regime-switching model should build");
        assert!(format!("{model:?}").starts_with("RegimeSwitchingPrepay"));
        assert!(
            model.conditional_smm(24, &[2.0], 0.05, 1.0).unwrap()
                > model
                    .expected_smm(24, Some(crate::credit::pool::smm::TEST_CONTROLS))
                    .unwrap()
                    .rate
        );
    }

    #[test]
    fn test_deterministic_build_returns_none() {
        let spec = StochasticPrepaySpec::Deterministic(
            PrepaymentModelSpec::psa(1.0).expect("valid model"),
        );

        assert!(!spec.is_stochastic());
        assert!(spec.build().unwrap().is_none());
        assert!(PrepaymentModelSpec::constant_cpr(1.1).is_err());
    }

    #[test]
    fn rejects_invalid_scenarios_on_build_and_restore() {
        let spec = StochasticPrepaySpec::RegimeSwitching {
            initialization: RegimeInitialization::AgeOnly,
            low_cpr: 0.8,
            high_cpr: 0.2,
            transition_up: 0.2,
            transition_down: 0.3,
            log_loading: 0.1,
        };
        assert!(spec.build().is_err());
        let wire = serde_json::to_value(spec).unwrap();
        assert!(serde_json::from_value::<StochasticPrepaySpec>(wire).is_err());
        let abs = PrepaymentModelSpec::abs(0.1).unwrap();
        assert!(
            StochasticPrepaySpec::factor_correlated(abs, 0.3)
                .build()
                .is_err()
        );
    }
}
