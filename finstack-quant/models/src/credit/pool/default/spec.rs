//! Stochastic default specification.
//!
//! Provides a serializable specification enum for stochastic default models,
//! enabling configuration and deferred construction.

use super::{CopulaBasedDefault, FactorCorrelatedDefault, LognormalIntensity, StochasticDefault};
use crate::correlation::CopulaSpec;
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_core::wire::{ClosedUnitIntervalF64Wire, NonNegativeF64Wire};
use serde::Deserialize;

/// Stochastic default model specification.
///
/// Allows default model selection and configuration without
/// constructing the full model.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    remote = "Self",
    tag = "model",
    rename_all = "snake_case",
    deny_unknown_fields
)]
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

    /// Compensated lognormal annual intensity driven by a product factor.
    LognormalIntensity {
        /// Nonnegative base intensity in inverse years.
        #[serde(deserialize_with = "deserialize_base_hazard")]
        #[schemars(range(min = 0.0))]
        base_hazard: f64,
        /// Signed log-intensity response to a one-sigma adverse factor move.
        log_loading: f64,
        /// Stationary product factor reversion in inverse years. Zero selects persistence.
        #[serde(deserialize_with = "deserialize_base_hazard")]
        #[schemars(range(min = 0.0))]
        mean_reversion: f64,
    },
    /// Multiplicative shock to a conditional monthly default curve.
    FactorCorrelated {
        /// Conditional CDR assumption, excluding original-balance targets.
        base_spec: DefaultModelSpec,
        /// Signed log-rate loading. Positive values increase default at low factors.
        log_loading: f64,
        /// Explicit maximum monthly conditional default probability.
        #[serde(deserialize_with = "deserialize_unit_interval")]
        #[schemars(with = "ClosedUnitIntervalF64Wire")]
        monthly_cap: f64,
    },
}

impl serde::Serialize for StochasticDefaultSpec {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for StochasticDefaultSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spec = Self::deserialize(deserializer)?;
        spec.build().map_err(serde::de::Error::custom)?;
        Ok(spec)
    }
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

    /// Prepare a lognormal intensity spec with product-owned factor dynamics.
    ///
    /// # Arguments
    /// * `base_hazard` - Nonnegative annual continuous intensity, in inverse years.
    /// * `log_loading` - Finite signed response to a one-sigma adverse factor move.
    /// * `mean_reversion` - Nonnegative annual reversion of the product factor, zero for persistent paths.
    pub fn lognormal_intensity(
        base_hazard: f64,
        log_loading: f64,
        mean_reversion: f64,
    ) -> finstack_quant_core::Result<Self> {
        LognormalIntensity::new(base_hazard, log_loading)?;
        finstack_quant_core::validation::validate_f64_non_negative(
            mean_reversion,
            "mean_reversion",
        )?;
        Ok(Self::LognormalIntensity {
            base_hazard,
            log_loading,
            mean_reversion,
        })
    }

    /// Select a multiplicatively shocked monthly default curve.
    ///
    /// # Arguments
    /// * `base_spec` - Conditional default curve starting at month one.
    /// * `log_loading` - Signed log-rate response to an adverse standard-normal factor move.
    /// * `monthly_cap` - Maximum conditional monthly rate in `[0, 1]`, validated on build.
    pub fn factor_correlated(
        base_spec: DefaultModelSpec,
        log_loading: f64,
        monthly_cap: f64,
    ) -> Self {
        Self::FactorCorrelated {
            base_spec,
            log_loading,
            monthly_cap,
        }
    }

    /// Build the selected monthly rate model, including a deterministic election.
    pub fn build(&self) -> finstack_quant_core::Result<Box<dyn StochasticDefault>> {
        Ok(match self {
            Self::Deterministic(base) => {
                base.validate()?;
                Box::new(base.clone())
            }
            Self::Copula {
                base_cdr,
                copula_spec,
                correlation,
            } => Box::new(CopulaBasedDefault::new(
                *base_cdr,
                copula_spec.clone(),
                *correlation,
            )?),
            Self::LognormalIntensity {
                base_hazard,
                log_loading,
                mean_reversion,
            } => {
                finstack_quant_core::validation::validate_f64_non_negative(
                    *mean_reversion,
                    "mean_reversion",
                )?;
                Box::new(LognormalIntensity::new(*base_hazard, *log_loading)?)
            }
            Self::FactorCorrelated {
                base_spec,
                log_loading,
                monthly_cap,
            } => Box::new(FactorCorrelatedDefault::new(
                base_spec.clone(),
                *log_loading,
                *monthly_cap,
            )?),
        })
    }

    /// Check if this is a stochastic specification.
    pub fn is_stochastic(&self) -> bool {
        !matches!(self, StochasticDefaultSpec::Deterministic(_))
    }

    /// Return a literal pair correlation only for a selected copula law.
    pub fn correlation(&self) -> Option<f64> {
        match self {
            Self::Copula { correlation, .. } => Some(*correlation),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gaussian_copula_spec() {
        let spec = StochasticDefaultSpec::gaussian_copula(0.02, 0.20);

        assert!(spec.is_stochastic());
        assert_eq!(spec.correlation(), Some(0.20));

        spec.build().expect("valid Gaussian copula spec");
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
            let spec = StochasticDefaultSpec::lognormal_intensity(hazard, 0.0, 0.0)
                .expect("valid intensity");
            let wire = serde_json::to_value(&spec).expect("serialize");
            assert_eq!(wire["base_hazard"], hazard);
            let restored: StochasticDefaultSpec = serde_json::from_value(wire).expect("restore");
            let model = restored.build().expect("build");

            assert_eq!(model.conditional_mdr(0, &[0.0]).unwrap(), expected);
            assert_eq!(model.expected_mdr(0, None).expect("mean").rate, expected);
        }

        for invalid in [-0.1, f64::NAN, f64::INFINITY] {
            assert!(StochasticDefaultSpec::lognormal_intensity(invalid, 0.0, 0.0).is_err());
            assert!(
                StochasticDefaultSpec::LognormalIntensity {
                    base_hazard: invalid,
                    log_loading: 0.0,
                    mean_reversion: 0.0,
                }
                .build()
                .is_err()
            );
        }
        let invalid_wire = serde_json::json!({"model":"lognormal_intensity","base_hazard":-0.1,
            "log_loading":0.0,"mean_reversion":0.0});
        assert!(serde_json::from_value::<StochasticDefaultSpec>(invalid_wire).is_err());
    }

    #[test]
    fn test_lognormal_intensity_spec() {
        let spec =
            StochasticDefaultSpec::lognormal_intensity(0.02, 0.5, 0.5).expect("valid intensity");

        assert!(spec.is_stochastic());

        let model = spec.build().expect("valid spec");
        assert!(format!("{model:?}").starts_with("LognormalIntensity"));
    }

    #[test]
    fn lognormal_intensity_log_loading_preserves_signed_magnitude() {
        let spec =
            StochasticDefaultSpec::lognormal_intensity(0.02, 1.5, 0.5).expect("valid intensity");
        let StochasticDefaultSpec::LognormalIntensity { log_loading, .. } = spec else {
            panic!("expected an intensity-process spec");
        };
        assert_eq!(log_loading, 1.5);
    }

    #[test]
    fn lognormal_intensity_log_loading_round_trips() {
        let spec =
            StochasticDefaultSpec::lognormal_intensity(0.02, 0.5, 0.5).expect("valid intensity");
        let json = serde_json::to_value(&spec).expect("serializes");
        assert_eq!(json["log_loading"], 0.5);
        let back: StochasticDefaultSpec = serde_json::from_value(json).expect("round-trips");
        assert_eq!(back, spec);
    }

    #[test]
    // schema-rejection-test
    fn lognormal_intensity_rejects_retired_factor_sensitivity_key() {
        let legacy = serde_json::json!({
            "model": "lognormal_intensity",
            "base_hazard": 0.02,
            "factor_sensitivity": 0.5,
            "mean_reversion": 0.5,
            "log_loading": 0.3,
        });
        assert!(serde_json::from_value::<StochasticDefaultSpec>(legacy).is_err());
    }

    #[test]
    fn factor_correlated_default_rejects_bad_curves_and_preserves_zero() {
        assert!(DefaultModelSpec::constant_cdr(-0.01).is_err());
        assert!(DefaultModelSpec::vector(vec![]).is_err());
        let model = StochasticDefaultSpec::factor_correlated(
            DefaultModelSpec::constant_cdr(0.0).expect("valid model"),
            0.08,
            0.5,
        )
        .build()
        .unwrap();
        assert_eq!(model.conditional_mdr(1, &[-2.0]).unwrap(), 0.0);
        assert_eq!(model.expected_mdr(1, None).unwrap().rate, 0.0);
        assert!(model.conditional_mdr(0, &[]).is_err());
        assert!(model.expected_mdr(0, None).is_err());
    }

    #[test]
    fn test_factor_correlated_spec_builds_model() {
        let spec = StochasticDefaultSpec::factor_correlated(
            DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
            0.08,
            0.5,
        );

        assert!(spec.is_stochastic());
        assert_eq!(spec.correlation(), None);

        let model = spec.build().expect("valid spec");
        assert!(format!("{model:?}").starts_with("FactorCorrelatedDefault"));
        // Canonical convention: low factor = stress, so a negative factor
        // realization must raise the conditional MDR above its expectation.
        assert!(
            model.conditional_mdr(12, &[-2.0]).unwrap()
                > model.expected_mdr(12, None).unwrap().rate
        );
    }

    #[test]
    fn original_balance_targets_require_observed_availability() {
        // A 2.5% first-month loss at 50% severity is 5% of original par.
        // With a quarter of par left the target consumes one fifth.
        let curve = DefaultModelSpec::cumulative_loss(vec![2.5], 0.50).unwrap();
        let target = StochasticDefaultSpec::Deterministic(curve.clone())
            .build()
            .unwrap();
        assert_eq!(target.target_mdr(1, 0.25).unwrap(), 0.20);
        assert!(target.conditional_mdr(1, &[]).is_err());
        assert!(target.target_mdr(1, 0.01).is_err());
        assert!(
            StochasticDefaultSpec::factor_correlated(curve, 0.1, 1.0)
                .build()
                .is_err()
        );
        let conditional =
            StochasticDefaultSpec::Deterministic(DefaultModelSpec::constant_cdr(0.1).unwrap())
                .build()
                .unwrap();
        assert!(conditional.target_mdr(1, 0.25).is_err());
        assert!(conditional.conditional_mdr(1, &[1.0]).is_err());
    }

    #[test]
    fn deterministic_build_delegates_to_cashflows() {
        let spec = StochasticDefaultSpec::Deterministic(
            DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
        );

        assert!(!spec.is_stochastic());
        let model = spec.build().expect("deterministic spec is valid");
        assert_eq!(
            model.conditional_mdr(1, &[]).unwrap(),
            0.0016821425527395345
        );
        assert!(
            serde_json::from_value::<StochasticDefaultSpec>(
                serde_json::json!({"model":"deterministic","curve":"constant","cdr":-0.01})
            )
            .is_err()
        );
    }
}
