//! Downturn LGD adjustments.
//!
//! Provides a stressed-LGD approximation and an add-on and floor method for
//! computing downturn LGD from base (through-the-cycle) estimates.
//!
//! # Methodology Note
//!
//! The stressed method here is a **proprietary mean-plus-multiple-of-
//! Bernoulli-standard-deviation approximation**: it adds
//! `sensitivity · sqrt(rho) · Phi⁻¹(q) · sqrt(LGD·(1−LGD))` to the base LGD,
//! where `sqrt(LGD·(1−LGD))` is the standard deviation of a Bernoulli loss
//! indicator with mean LGD. It is **not** the Frye-Jacobs (2012) model: the
//! true F-J LGD function is `cLGD = Φ(Φ⁻¹(cDR) − k) / cDR`, which links
//! conditional LGD to the conditional default rate through a single
//! "LGD risk index" k — that model is not implemented here.
//!
//! # Related Literature
//!
//! - Frye, J. & Jacobs, M. (2012). "Credit Loss and Systematic Loss Given
//!   Default." Journal of Credit Risk, 8(1), 109-140. (Related literature
//!   only; see Methodology Note above.)

use finstack_quant_core::InputError;
use finstack_quant_core::Result;
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;

/// Method for computing downturn LGD from base (through-the-cycle) LGD.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DownturnMethod {
    /// Proprietary stressed-LGD approximation (mean plus a multiple of the
    /// Bernoulli standard deviation).
    ///
    /// ```text
    /// LGD_downturn = LGD_base + sensitivity * sqrt(asset_correlation)
    ///              * Phi_inv(stress_quantile) * sqrt(LGD_base * (1 - LGD_base))
    ///   ```
    ///
    /// `sqrt(LGD_base * (1 - LGD_base))` is the standard deviation of a
    /// Bernoulli loss indicator with mean `LGD_base`. The adjustment captures
    /// the systematic component heuristically: in downturns, recoveries fall
    /// because the same macro factor driving defaults also depresses asset
    /// values.
    ///
    /// This is *not* the Frye-Jacobs (2012) model (whose LGD function is
    /// `cLGD = Φ(Φ⁻¹(cDR) − k) / cDR`); Frye & Jacobs (2012) is related
    /// literature only. See the module-level Methodology Note.
    StressedApproximation {
        /// Asset correlation in [0, 1].
        asset_correlation: f64,
        /// Nonnegative LGD sensitivity to the systematic factor.
        lgd_sensitivity: f64,
        /// Stress quantile for the downturn scenario in [0.5, 1).
        stress_quantile: f64,
    },

    /// Explicit scenario floor and additive increment, capped at unit LGD.
    AddOnAndFloor {
        /// Additive LGD increment in [0, 1].
        add_on: f64,
        /// Absolute LGD floor in [0, 1].
        floor: f64,
    },
}

/// Downturn LGD adjuster.
///
/// Wraps a base LGD estimate and applies a downturn adjustment method
/// to produce a stressed LGD for capital calculations.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "DownturnInput")]
pub struct DownturnLgd {
    /// Downturn adjustment method.
    method: DownturnMethod,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct DownturnInput {
    method: DownturnMethod,
}

impl TryFrom<DownturnInput> for DownturnLgd {
    type Error = finstack_quant_core::Error;
    fn try_from(input: DownturnInput) -> Result<Self> {
        let model = Self {
            method: input.method,
        };
        model.validate()?;
        Ok(model)
    }
}

impl DownturnLgd {
    /// Create a stressed-LGD downturn adjuster (proprietary mean-plus-
    /// multiple-of-Bernoulli-stdev approximation; see
    /// [`DownturnMethod::StressedApproximation`] for the formula).
    ///
    /// # Arguments
    ///
    /// * `asset_correlation` - Correlation in [0, 1] for the stress scenario.
    /// * `lgd_sensitivity` - Finite nonnegative multiplier on systematic stress.
    /// * `stress_quantile` - Downturn scenario probability in [0.5, 1).
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `asset_correlation` is not in [0, 1]
    /// - `lgd_sensitivity` is negative
    /// - `stress_quantile` is not in [0.5, 1)
    pub fn stressed(
        asset_correlation: f64,
        lgd_sensitivity: f64,
        stress_quantile: f64,
    ) -> Result<Self> {
        let dt = Self {
            method: DownturnMethod::StressedApproximation {
                asset_correlation,
                lgd_sensitivity,
                stress_quantile,
            },
        };
        dt.validate()?;
        Ok(dt)
    }

    /// Create an add-on and floor downturn adjuster.
    ///
    /// # Arguments
    ///
    /// * `add_on` - Additive increment over base LGD in [0, 1].
    /// * `floor` - Absolute scenario LGD floor in [0, 1].
    ///
    /// # Errors
    ///
    /// Rejects either parameter outside the finite unit interval.
    pub fn add_on_and_floor(add_on: f64, floor: f64) -> Result<Self> {
        let dt = Self {
            method: DownturnMethod::AddOnAndFloor { add_on, floor },
        };
        dt.validate()?;
        Ok(dt)
    }

    /// Validate the invariants of the configured downturn method's parameters.
    ///
    /// # Errors
    ///
    /// Rejects invalid probabilities, correlations, sensitivity, add-on and floor.
    pub fn validate(&self) -> Result<()> {
        match self.method {
            DownturnMethod::StressedApproximation {
                asset_correlation,
                lgd_sensitivity,
                stress_quantile,
            } => {
                if !(0.0..=1.0).contains(&asset_correlation) {
                    return Err(finstack_quant_core::Error::Validation(
                        "downturn_lgd.asset_correlation must be finite and in [0, 1]".into(),
                    ));
                }
                if !lgd_sensitivity.is_finite() || lgd_sensitivity < 0.0 {
                    return Err(InputError::NegativeValue.into());
                }
                if !(0.5..1.0).contains(&stress_quantile) {
                    return Err(finstack_quant_core::Error::Validation(
                        "stress_quantile must be finite and in [0.5, 1)".into(),
                    ));
                }
            }
            DownturnMethod::AddOnAndFloor { add_on, floor } => {
                if !(0.0..=1.0).contains(&add_on) {
                    return Err(finstack_quant_core::Error::Validation(
                        "add-on must be finite and in [0, 1]".into(),
                    ));
                }
                if !floor.is_finite() || !(0.0..=1.0).contains(&floor) {
                    return Err(finstack_quant_core::Error::Validation(
                        "scenario LGD floor must be finite and in [0, 1]".to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Apply downturn adjustment to a base LGD.
    ///
    /// The result is clamped to \[0, 1\].
    ///
    /// # Arguments
    ///
    /// * `base_lgd` - Through-the-cycle LGD estimate in \[0, 1\].
    ///
    /// # Errors
    ///
    /// Returns an error if `base_lgd` is not in \[0, 1\].
    pub fn adjust(&self, base_lgd: f64) -> Result<f64> {
        if !base_lgd.is_finite() || !(0.0..=1.0).contains(&base_lgd) {
            return Err(finstack_quant_core::Error::Validation(
                "base_lgd must be finite and in [0, 1]".to_string(),
            ));
        }
        let adjusted = match self.method {
            DownturnMethod::StressedApproximation {
                asset_correlation,
                lgd_sensitivity,
                stress_quantile,
            } => {
                if base_lgd == 0.0
                    || base_lgd.to_bits() == 1.0f64.to_bits()
                    || stress_quantile.to_bits() == 0.5f64.to_bits()
                    || asset_correlation == 0.0
                    || lgd_sensitivity == 0.0
                {
                    return Ok(base_lgd);
                }
                let z = standard_normal_inv_cdf(stress_quantile)?;
                let dispersion = (base_lgd * (1.0 - base_lgd)).sqrt();
                // Reduce the sensitivity by both bounded factors before applying the quantile.
                let scale = (lgd_sensitivity * asset_correlation.sqrt()) * dispersion;
                if scale > (1.0 - base_lgd) / z {
                    return Ok(1.0);
                }
                let stress = scale * z;
                if stress == 0.0 || !stress.is_finite() {
                    return Err(finstack_quant_core::Error::Computation(
                        "unrepresentable LGD stress".into(),
                    ));
                }
                base_lgd + stress
            }
            DownturnMethod::AddOnAndFloor { add_on, floor } => (base_lgd + add_on).max(floor),
        };
        Ok(adjusted.min(1.0))
    }

    /// The downturn method in use.
    pub fn method(&self) -> &DownturnMethod {
        &self.method
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stressed_increases_lgd() {
        let dt = DownturnLgd::stressed(0.15, 0.4, 0.999).expect("valid params");
        let base = 0.45;
        let adjusted = dt.adjust(base).expect("valid base");
        assert!(
            adjusted > base,
            "downturn LGD {} should exceed base {}",
            adjusted,
            base
        );
        assert!(adjusted <= 1.0);
    }

    #[test]
    fn stressed_result_in_range() {
        let dt = DownturnLgd::stressed(0.15, 0.4, 0.999).expect("valid params");
        for &base in &[0.0, 0.10, 0.30, 0.50, 0.70, 0.90, 1.0] {
            let adj = dt.adjust(base).expect("valid base");
            assert!(
                (0.0..=1.0).contains(&adj),
                "adjusted {} out of [0,1] for base {}",
                adj,
                base
            );
        }
    }

    #[test]
    fn add_on_and_floor_add_on() {
        let dt = DownturnLgd::add_on_and_floor(0.08, 0.25).expect("valid params");

        // base 0.30 + 0.08 = 0.38, max(0.38, 0.25) = 0.38
        let adj = dt.adjust(0.30).expect("valid");
        assert!((adj - 0.38).abs() < 1e-12, "expected 0.38, got {}", adj);
    }

    #[test]
    fn add_on_and_floor_binding() {
        let dt = DownturnLgd::add_on_and_floor(0.08, 0.25).expect("valid params");

        // base 0.10 + 0.08 = 0.18, max(0.18, 0.25) = 0.25
        let adj = dt.adjust(0.10).expect("valid");
        assert!((adj - 0.25).abs() < 1e-12, "expected 0.25, got {}", adj);
    }

    #[test]
    fn downturn_monotonicity() {
        let dt = DownturnLgd::stressed(0.15, 0.4, 0.999).expect("valid params");
        let bases = [0.10, 0.20, 0.30, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90];
        let adjusted: Vec<f64> = bases
            .iter()
            .map(|&b| dt.adjust(b).expect("valid"))
            .collect();

        for i in 1..adjusted.len() {
            assert!(
                adjusted[i] >= adjusted[i - 1],
                "monotonicity violated: adj[{}]={} < adj[{}]={}",
                i,
                adjusted[i],
                i - 1,
                adjusted[i - 1]
            );
        }
    }

    #[test]
    fn downturn_validation_rejects_invalid() {
        // asset_correlation out of range
        assert_eq!(
            DownturnLgd::stressed(0.0, 0.4, 0.999)
                .unwrap()
                .adjust(0.1)
                .unwrap(),
            0.1
        );
        assert_eq!(
            DownturnLgd::stressed(1.0, 0.4, 0.5)
                .unwrap()
                .adjust(0.1)
                .unwrap(),
            0.1
        );
        assert_eq!(
            DownturnLgd::stressed(1.0, f64::MAX, 0.999)
                .unwrap()
                .adjust(0.4)
                .unwrap(),
            1.0
        );
        assert!(DownturnLgd::stressed(0.15, 0.4, 0.49).is_err());
        assert!(DownturnLgd::add_on_and_floor(1.1, 0.1).is_err());
        assert!(DownturnLgd::stressed(-0.1, 0.4, 0.999).is_err());

        // negative sensitivity
        assert!(DownturnLgd::stressed(0.15, -0.1, 0.999).is_err());

        // stress_quantile out of range
        assert!(DownturnLgd::stressed(0.15, 0.4, 0.0).is_err());
        assert!(DownturnLgd::stressed(0.15, 0.4, 1.0).is_err());

        // scenario floor: negative add_on
        assert!(DownturnLgd::add_on_and_floor(-0.01, 0.25).is_err());

        // scenario floor: floor out of range
        assert!(DownturnLgd::add_on_and_floor(0.05, -0.1).is_err());
        assert!(DownturnLgd::add_on_and_floor(0.05, 1.1).is_err());
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(DownturnLgd::stressed(bad, 0.4, 0.999).is_err());
            assert!(DownturnLgd::stressed(0.15, bad, 0.999).is_err());
            assert!(DownturnLgd::stressed(0.15, 0.4, bad).is_err());
            assert!(DownturnLgd::add_on_and_floor(bad, 0.25).is_err());
            assert!(DownturnLgd::add_on_and_floor(0.05, bad).is_err());
        }
    }

    #[test]
    fn downturn_adjust_rejects_invalid_base() {
        let dt = DownturnLgd::stressed(0.15, 0.4, 0.999).expect("valid");
        assert!(dt.adjust(-0.1).is_err());
        assert!(dt.adjust(1.1).is_err());
        assert!(dt.adjust(f64::NAN).is_err());
    }

    #[test]
    fn explicit_scenario_adjustments() {
        let secured = DownturnLgd::add_on_and_floor(0.08, 0.10).expect("valid");
        let unsecured = DownturnLgd::add_on_and_floor(0.05, 0.25).expect("valid");

        // Both should adjust a moderate base LGD
        let adj_s = secured.adjust(0.20).expect("valid");
        let adj_u = unsecured.adjust(0.20).expect("valid");

        // Secured: max(0.20 + 0.08, 0.10) = 0.28
        assert!((adj_s - 0.28).abs() < 1e-12);
        // Unsecured: max(0.20 + 0.05, 0.25) = 0.25
        assert!((adj_u - 0.25).abs() < 1e-12);
    }

    #[test]
    fn validate_rejects_deserialized_negative_correlation() {
        let json = r#"{"method":{"stressed_approximation":{"asset_correlation":-0.5,"lgd_sensitivity":0.4,"stress_quantile":0.999}}}"#;
        assert!(serde_json::from_str::<DownturnLgd>(json).is_err());
    }

    #[test]
    fn validate_rejects_deserialized_unit_stress_quantile() {
        // stress_quantile = 1.0 pins Phi^-1(q) at +infinity, which would
        // silently propagate through `adjust` as LGD = 1.0 for any base.
        let json = r#"{"method":{"stressed_approximation":{"asset_correlation":0.15,"lgd_sensitivity":0.4,"stress_quantile":1.0}}}"#;
        assert!(serde_json::from_str::<DownturnLgd>(json).is_err());
    }

    #[test]
    fn downturn_serialization_roundtrip() {
        let dt = DownturnLgd::stressed(0.15, 0.4, 0.999).expect("valid");
        let json = serde_json::to_string(&dt).expect("serialize");
        let dt2: DownturnLgd = serde_json::from_str(&json).expect("deserialize");

        let base = 0.45;
        assert!((dt.adjust(base).expect("ok") - dt2.adjust(base).expect("ok")).abs() < 1e-12);
    }
}
