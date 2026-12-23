//! Stochastic default specification.
//!
//! Provides a serializable specification enum for stochastic default models,
//! enabling configuration and deferred construction.

use super::{
    CopulaBasedDefault, FactorCorrelatedDefault, IntensityProcessDefault, StochasticDefault,
};
use crate::correlation::CopulaSpec;
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_core::wire::{ClosedUnitIntervalF64Wire, NonNegativeF64Wire};
use serde::Deserialize;

/// Stochastic default model specification.
///
/// Allows default model selection and configuration without
/// constructing the full model.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum StochasticDefaultSpec {
    /// Use deterministic default model (no stochastic component).
    Deterministic(DefaultModelSpec),

    /// Copula-based default correlation model.
    ///
    /// Uses Li (2000) framework with specified copula.
    Copula {
        /// Unconditional annual default probability in [0, 1].
        #[serde(deserialize_with = "deserialize_unit_interval")]
        #[schemars(with = "ClosedUnitIntervalF64Wire")]
        base_cdr: f64,
        /// Copula specification
        copula_spec: CopulaSpec,
        /// Latent asset correlation in [0, 1].
        #[serde(deserialize_with = "deserialize_unit_interval")]
        #[schemars(with = "ClosedUnitIntervalF64Wire")]
        correlation: f64,
    },

    /// Intensity process (Cox model) for default.
    ///
    /// Mean-reverting intensity with factor loading.
    IntensityProcess {
        /// Finite nonnegative intensity per year, with no probability upper bound.
        #[serde(deserialize_with = "deserialize_base_hazard")]
        #[schemars(range(min = 0.0))]
        base_hazard: f64,
        /// Loading (β) on the systematic factor, clamped to [-1, 1]
        factor_loading: f64,
        /// Mean reversion speed
        mean_reversion: f64,
        /// Intensity volatility
        volatility: f64,
        /// Asset correlation
        #[serde(default = "default_correlation")]
        correlation: f64,
    },

    /// Factor-correlated CDR model.
    ///
    /// Simple model that shocks base CDR by systematic factor.
    FactorCorrelated {
        /// Base deterministic default specification
        base_spec: DefaultModelSpec,
        /// Factor loading
        factor_loading: f64,
        /// CDR volatility
        cdr_volatility: f64,
    },
}

fn deserialize_unit_interval<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<f64, D::Error> {
    ClosedUnitIntervalF64Wire::deserialize(deserializer).map(ClosedUnitIntervalF64Wire::into_inner)
}

fn deserialize_base_hazard<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<f64, D::Error> {
    NonNegativeF64Wire::deserialize(deserializer).map(NonNegativeF64Wire::into_inner)
}

fn default_correlation() -> f64 {
    0.20
}

impl Default for StochasticDefaultSpec {
    fn default() -> Self {
        StochasticDefaultSpec::Deterministic(DefaultModelSpec::Constant { cdr: 0.02 })
    }
}

impl StochasticDefaultSpec {
    /// Create a copula-based default spec with Gaussian copula.
    ///
    /// # Arguments
    /// * `base_cdr` - Unconditional annual default probability in [0, 1], validated on build.
    /// * `correlation` - Latent asset correlation in [0, 1], validated on build.
    pub fn gaussian_copula(base_cdr: f64, correlation: f64) -> Self {
        StochasticDefaultSpec::Copula {
            base_cdr,
            copula_spec: CopulaSpec::Gaussian,
            correlation,
        }
    }

    /// Create a copula-based default spec with Student-t copula.
    ///
    /// # Arguments
    /// * `base_cdr` - Unconditional annual default probability in [0, 1], validated on build.
    /// * `correlation` - Latent asset correlation in [0, 1], validated on build.
    /// * `degrees_of_freedom` - Shared Student-t scale degrees of freedom in (2, 1e8].
    pub fn student_t_copula(base_cdr: f64, correlation: f64, degrees_of_freedom: f64) -> Self {
        StochasticDefaultSpec::Copula {
            base_cdr,
            copula_spec: CopulaSpec::StudentT { degrees_of_freedom },
            correlation,
        }
    }

    /// Create a pool default specification from an annual hazard intensity.
    ///
    /// # Arguments
    ///
    /// * `base_hazard` - Finite nonnegative annual default intensity in inverse years.
    /// * `factor_loading` - Systematic loading, clamped to the interval [-1, 1].
    /// * `mean_reversion` - Annual factor reversion speed, clamped to [0, 10].
    /// * `volatility` - Intensity shock volatility, clamped to [0, 2].
    ///
    /// # Errors
    ///
    /// Returns a validation error for a negative or nonfinite base intensity.
    pub fn intensity_process(
        base_hazard: f64,
        factor_loading: f64,
        mean_reversion: f64,
        volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        let base_hazard = NonNegativeF64Wire::try_from(base_hazard)?.into_inner();
        Ok(StochasticDefaultSpec::IntensityProcess {
            base_hazard,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            mean_reversion: mean_reversion.clamp(0.0, 10.0),
            volatility: volatility.clamp(0.0, 2.0),
            correlation: 0.20,
        })
    }

    /// Create a factor-correlated default spec.
    ///
    /// # Arguments
    ///
    /// * `base_spec` - Deterministic default curve validated by [`Self::build`].
    ///   The first monthly default probability is at seasoning one.
    /// * `factor_loading` - Systematic loading clamped to `[-1, 1]`. A positive
    ///   loading raises conditional defaults when the credit factor falls.
    /// * `cdr_volatility` - Scale of the lognormal shock to the monthly
    ///   default rate, clamped to `[0, 1]`.
    pub fn factor_correlated(
        base_spec: DefaultModelSpec,
        factor_loading: f64,
        cdr_volatility: f64,
    ) -> Self {
        StochasticDefaultSpec::FactorCorrelated {
            base_spec,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cdr_volatility: cdr_volatility.clamp(0.0, 1.0),
        }
    }

    /// Build the stochastic default model from this specification.
    ///
    /// Returns `Ok(None)` for deterministic specs.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid base curve, intensity or copula
    /// configuration. Month-specific curve checks run at evaluation.
    pub fn build(&self) -> finstack_quant_core::Result<Option<Box<dyn StochasticDefault>>> {
        Ok(match self {
            StochasticDefaultSpec::Deterministic(base) => {
                base.validate()?;
                None
            }

            StochasticDefaultSpec::Copula {
                base_cdr,
                copula_spec,
                correlation,
            } => Some(Box::new(CopulaBasedDefault::new(
                *base_cdr,
                copula_spec.clone(),
                *correlation,
            )?)),

            StochasticDefaultSpec::IntensityProcess {
                base_hazard,
                factor_loading,
                mean_reversion: _,
                volatility,
                correlation,
            } => Some(Box::new(
                IntensityProcessDefault::new(*base_hazard, *factor_loading, *volatility)?
                    .with_correlation(*correlation),
            )),

            StochasticDefaultSpec::FactorCorrelated {
                base_spec,
                factor_loading,
                cdr_volatility,
            } => Some(Box::new(FactorCorrelatedDefault::new(
                base_spec.clone(),
                *factor_loading,
                *cdr_volatility,
            )?)),
        })
    }

    /// Check if this is a stochastic specification.
    pub fn is_stochastic(&self) -> bool {
        !matches!(self, StochasticDefaultSpec::Deterministic(_))
    }

    /// Get the correlation if this is a stochastic model.
    ///
    /// For `FactorCorrelated` this returns the factor loading as a proxy —
    /// the model has no separate asset-correlation parameter (see
    /// `FactorCorrelatedDefault::correlation`).
    pub fn correlation(&self) -> Option<f64> {
        match self {
            StochasticDefaultSpec::Deterministic(_) => None,
            StochasticDefaultSpec::Copula { correlation, .. }
            | StochasticDefaultSpec::IntensityProcess { correlation, .. } => Some(*correlation),
            StochasticDefaultSpec::FactorCorrelated { factor_loading, .. } => Some(*factor_loading),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spec_default() {
        let spec = StochasticDefaultSpec::default();
        assert!(!spec.is_stochastic());
    }

    #[test]
    fn test_gaussian_copula_spec() {
        let spec = StochasticDefaultSpec::gaussian_copula(0.02, 0.20);

        assert!(spec.is_stochastic());
        assert_eq!(spec.correlation(), Some(0.20));

        let model = spec.build().expect("valid Gaussian copula spec");
        assert!(model.is_some());
    }

    #[test]
    fn restored_copula_rates_match_build_bounds() {
        let valid = StochasticDefaultSpec::gaussian_copula(0.02, 0.2);
        for field in ["base_cdr", "correlation"] {
            for value in [-0.01, 0.0, 1.0, 1.01] {
                let mut wire = serde_json::to_value(&valid).unwrap();
                wire[field] = serde_json::json!(value);
                let restored = serde_json::from_value::<StochasticDefaultSpec>(wire);
                if (0.0..=1.0).contains(&value) {
                    assert!(restored.unwrap().build().is_ok());
                } else {
                    assert!(restored.is_err(), "{field}={value}");
                }
            }
        }
    }

    #[test]
    fn test_invalid_student_t_dof_is_rejected() {
        let err = serde_json::from_str::<StochasticDefaultSpec>(
            r#"{
                "model": "copula",
                "base_cdr": 0.02,
                "copula_spec": {"type": "student_t", "degrees_of_freedom": 2.0},
                "correlation": 0.20
            }"#,
        )
        .expect_err("Student-t dof <= 2 must be rejected on deserialize");
        assert!(
            err.to_string().contains("degrees of freedom"),
            "unexpected error: {err}"
        );
        let direct = StochasticDefaultSpec::Copula {
            base_cdr: 0.02,
            copula_spec: CopulaSpec::StudentT {
                degrees_of_freedom: 2.0,
            },
            correlation: 0.20,
        };
        assert!(
            direct.build().is_err(),
            "Student-t dof <= 2 must be a hard error, not a Gaussian fallback"
        );
    }

    #[test]
    fn annual_intensity_round_trips_above_one_and_rejects_invalid_inputs() {
        // Independent one-month continuous-intensity survival complements.
        for (hazard, expected) in [
            (0.0, 0.0),
            (1e-18, 8.333333333333334e-20),
            (2.0, 0.15351827510938593),
            (12.0, 0.6321205588285577),
        ] {
            let spec = StochasticDefaultSpec::intensity_process(hazard, 0.0, 0.0, 0.0)
                .expect("valid intensity");
            let wire = serde_json::to_value(&spec).expect("serialize");
            assert_eq!(wire["base_hazard"], hazard);
            let restored: StochasticDefaultSpec = serde_json::from_value(wire).expect("restore");
            let model = restored.build().expect("build").expect("intensity model");

            assert_eq!(model.conditional_mdr(0, &[0.0]).unwrap(), expected);
            assert_eq!(model.expected_mdr(0).expect("mean"), expected);
        }

        for invalid in [-0.1, f64::NAN, f64::INFINITY] {
            assert!(StochasticDefaultSpec::intensity_process(invalid, 0.0, 0.0, 0.0).is_err());
            assert!(
                StochasticDefaultSpec::IntensityProcess {
                    base_hazard: invalid,
                    factor_loading: 0.0,
                    mean_reversion: 0.0,
                    volatility: 0.0,
                    correlation: 0.2,
                }
                .build()
                .is_err()
            );
        }
        let invalid_wire = serde_json::json!({"model":"intensity_process","base_hazard":-0.1,
            "factor_loading":0.0,"mean_reversion":0.0,"volatility":0.0});
        assert!(serde_json::from_value::<StochasticDefaultSpec>(invalid_wire).is_err());
    }

    #[test]
    fn test_intensity_process_spec() {
        let spec = StochasticDefaultSpec::intensity_process(0.02, 0.5, 0.5, 0.30)
            .expect("valid intensity");

        assert!(spec.is_stochastic());

        let model = spec
            .build()
            .expect("valid spec")
            .expect("Should build intensity process model");
        assert!(format!("{model:?}").starts_with("IntensityProcessDefault"));
    }

    /// Every stochastic default/prepay variant clamps its systematic-factor
    /// loading to the same documented range, [-1, 1].
    #[test]
    fn intensity_process_factor_loading_clamps_to_unit_range() {
        let spec = StochasticDefaultSpec::intensity_process(0.02, 1.5, 0.5, 0.30)
            .expect("valid intensity");
        let StochasticDefaultSpec::IntensityProcess { factor_loading, .. } = spec else {
            panic!("expected an intensity-process spec");
        };
        assert_eq!(factor_loading, 1.0);
    }

    #[test]
    fn intensity_process_factor_loading_round_trips() {
        let spec = StochasticDefaultSpec::intensity_process(0.02, 0.5, 0.5, 0.30)
            .expect("valid intensity");
        let json = serde_json::to_value(&spec).expect("serializes");
        assert_eq!(json["factor_loading"], 0.5);
        let back: StochasticDefaultSpec = serde_json::from_value(json).expect("round-trips");
        assert_eq!(back, spec);
    }

    #[test]
    // schema-rejection-test
    fn intensity_process_rejects_retired_factor_sensitivity_key() {
        let legacy = serde_json::json!({
            "model": "intensity_process",
            "base_hazard": 0.02,
            "factor_sensitivity": 0.5,
            "mean_reversion": 0.5,
            "volatility": 0.3,
        });
        assert!(serde_json::from_value::<StochasticDefaultSpec>(legacy).is_err());
    }

    #[test]
    fn factor_correlated_default_rejects_bad_curves_and_preserves_zero() {
        for base in [
            DefaultModelSpec::Constant { cdr: -0.01 },
            DefaultModelSpec::Vector {
                monthly_cdr: vec![],
            },
        ] {
            assert!(
                StochasticDefaultSpec::factor_correlated(base, 0.4, 0.2)
                    .build()
                    .is_err()
            );
        }
        let model = StochasticDefaultSpec::factor_correlated(
            DefaultModelSpec::constant_cdr(0.0).expect("valid model"),
            0.4,
            0.2,
        )
        .build()
        .unwrap()
        .unwrap();
        assert_eq!(model.conditional_mdr(1, &[-2.0]).unwrap(), 0.0);
        assert_eq!(model.expected_mdr(1).unwrap(), 0.0);
        assert!(model.conditional_mdr(0, &[]).is_err());
        assert!(model.expected_mdr(0).is_err());
    }

    #[test]
    fn test_factor_correlated_spec_builds_model() {
        let spec = StochasticDefaultSpec::factor_correlated(
            DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
            0.4,
            0.2,
        );

        assert!(spec.is_stochastic());
        assert_eq!(spec.correlation(), Some(0.4));

        let model = spec
            .build()
            .expect("valid spec")
            .expect("factor-correlated model should build");
        assert!(format!("{model:?}").starts_with("FactorCorrelatedDefault"));
        // Canonical convention: low factor = stress, so a negative factor
        // realization must raise the conditional MDR above its expectation.
        assert!(model.conditional_mdr(12, &[-2.0]).unwrap() > model.expected_mdr(12).unwrap());
    }

    #[test]
    fn test_deterministic_build_returns_none() {
        let spec = StochasticDefaultSpec::Deterministic(
            DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
        );

        assert!(!spec.is_stochastic());
        assert!(spec.build().expect("deterministic spec is valid").is_none());
        assert!(
            StochasticDefaultSpec::Deterministic(DefaultModelSpec::Constant { cdr: -0.01 })
                .build()
                .is_err()
        );
    }
}
