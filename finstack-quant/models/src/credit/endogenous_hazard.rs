//! Endogenous (leverage-dependent) hazard rate model.
//!
//! Maps debt-to-assets leverage to an annual decimal intensity. PIK
//! accretion can change the leverage used by any of the three maps:
//!
//! - **Power law**: `lambda(L) = lambda_0 * (L / L_0)^beta`
//! - **Exponential**: `lambda(L) = lambda_0 * exp(beta * (L - L_0))`
//! - **Tabular**: Linear interpolation of supplied hazards, with exact knots
//!   and flat extrapolation at the edges.
//!
//! Positive parametric intensities outside the representable range are errors.

use finstack_quant_core::math::{interp::Interpolator, scale_mul_exp, stable_positive_log_ratio};
use finstack_quant_core::{Error, InputError, Result};
use serde::{Deserialize, Serialize};

/// Map from leverage to hazard rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LeverageHazardMap {
    /// `lambda(t) = lambda_0 * (L(t) / L_0)^beta`
    PowerLaw {
        /// Power-law exponent (`beta`).
        exponent: f64,
    },
    /// `lambda(t) = lambda_0 * exp(beta * (L(t) - L_0))`
    Exponential {
        /// Exponential sensitivity (`beta`).
        sensitivity: f64,
    },
    /// Tabular: linear interpolation from empirical calibration.
    Tabular {
        /// Leverage breakpoints (must be sorted ascending).
        leverage_points: Vec<f64>,
        /// Corresponding hazard rates at each breakpoint.
        hazard_points: Vec<f64>,
    },
}

/// Specification for endogenous (leverage-dependent) hazard rate.
///
/// Models the relationship between a firm's leverage and its instantaneous
/// hazard rate, allowing PIK accretion to change the hazard through the
/// updated debt balance.
/// Deserialization validates the parameters and rejects incomplete or
/// inconsistent tabular calibrations before they can be evaluated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
// Deserialization runs the validating constructors (see `RawEndogenousHazardSpec`),
// so a spec loaded from JSON satisfies the same invariants as one built in
// Rust.
#[serde(try_from = "RawEndogenousHazardSpec")]
pub struct EndogenousHazardSpec {
    /// Base (reference) hazard rate `lambda_0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    base_hazard_rate: Option<f64>,
    /// Base (reference) leverage level `L_0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    base_leverage: Option<f64>,
    /// Mapping function from leverage to hazard rate.
    leverage_hazard_map: LeverageHazardMap,
}

/// Unvalidated wire representation of an [`EndogenousHazardSpec`].
///
/// Exists solely so `#[serde(try_from = ...)]` can funnel deserialization
/// through the validating constructors. Field names and types mirror
/// [`EndogenousHazardSpec`] exactly, so the JSON representation is identical.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "EndogenousHazardSpec")]
#[serde(deny_unknown_fields)]
struct RawEndogenousHazardSpec {
    /// Base (reference) hazard rate `lambda_0`.
    #[serde(default, deserialize_with = "deserialize_reference")]
    base_hazard_rate: Option<f64>,
    /// Base (reference) leverage level `L_0`.
    #[serde(default, deserialize_with = "deserialize_reference")]
    base_leverage: Option<f64>,
    /// Mapping function from leverage to hazard rate.
    leverage_hazard_map: LeverageHazardMap,
}

fn deserialize_reference<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<f64>, D::Error> {
    f64::deserialize(d).map(Some)
}

impl TryFrom<RawEndogenousHazardSpec> for EndogenousHazardSpec {
    type Error = Error;

    fn try_from(raw: RawEndogenousHazardSpec) -> Result<Self> {
        match (
            raw.leverage_hazard_map,
            raw.base_hazard_rate,
            raw.base_leverage,
        ) {
            (LeverageHazardMap::PowerLaw { exponent }, Some(h), Some(l)) => {
                Self::power_law(h, l, exponent)
            }
            (LeverageHazardMap::Exponential { sensitivity }, Some(h), Some(l)) => {
                Self::exponential(h, l, sensitivity)
            }
            (
                LeverageHazardMap::Tabular {
                    leverage_points,
                    hazard_points,
                },
                None,
                None,
            ) => Self::tabular(leverage_points, hazard_points),
            _ => Err(Error::Validation(
                "reference hazard and leverage are required only for parametric hazard maps".into(),
            )),
        }
    }
}

impl EndogenousHazardSpec {
    /// Validate base parameters common to all parametric models.
    fn validate(base_hazard: f64, base_leverage: f64) -> Result<()> {
        if !base_hazard.is_finite() || base_hazard < 0.0 {
            return Err(InputError::NegativeValue.into());
        }
        if !base_leverage.is_finite() || base_leverage <= 0.0 {
            return Err(InputError::NonPositiveValue.into());
        }
        Ok(())
    }

    /// Create a power-law endogenous hazard spec.
    ///
    /// `lambda(L) = base_hazard * (L / base_leverage)^exponent`
    ///
    /// # Arguments
    ///
    /// * `base_hazard` - Finite non-negative reference annual default intensity.
    /// * `base_leverage` - Finite positive reference debt-to-assets ratio.
    /// * `exponent` - Finite non-negative hazard elasticity to leverage; zero
    ///   gives a constant hazard rate.
    ///
    /// # Errors
    ///
    /// Returns an error for non-finite inputs, a negative hazard or exponent,
    /// or a non-positive reference leverage.
    pub fn power_law(base_hazard: f64, base_leverage: f64, exponent: f64) -> Result<Self> {
        Self::validate(base_hazard, base_leverage)?;
        if !exponent.is_finite() || exponent < 0.0 {
            return Err(Error::Validation(
                "hazard power-law exponent must be finite and non-negative".into(),
            ));
        }
        Ok(Self {
            base_hazard_rate: Some(base_hazard),
            base_leverage: Some(base_leverage),
            leverage_hazard_map: LeverageHazardMap::PowerLaw { exponent },
        })
    }

    /// Create an exponential endogenous hazard spec.
    ///
    /// `lambda(L) = base_hazard * exp(sensitivity * (L - base_leverage))`
    ///
    /// # Arguments
    ///
    /// * `base_hazard` - Finite non-negative reference annual default intensity.
    /// * `base_leverage` - Finite positive reference debt-to-assets ratio.
    /// * `sensitivity` - Finite non-negative log-hazard change per unit increase
    ///   in debt-to-assets leverage; zero gives a constant hazard rate.
    ///
    /// # Errors
    ///
    /// Returns an error for non-finite inputs, a negative hazard or sensitivity,
    /// or a non-positive reference leverage.
    pub fn exponential(base_hazard: f64, base_leverage: f64, sensitivity: f64) -> Result<Self> {
        Self::validate(base_hazard, base_leverage)?;
        if !sensitivity.is_finite() || sensitivity < 0.0 {
            return Err(Error::Validation(
                "exponential hazard sensitivity must be finite and non-negative".into(),
            ));
        }
        Ok(Self {
            base_hazard_rate: Some(base_hazard),
            base_leverage: Some(base_leverage),
            leverage_hazard_map: LeverageHazardMap::Exponential { sensitivity },
        })
    }

    /// Create a tabular endogenous hazard spec from empirical calibration.
    ///
    /// Uses linear interpolation between the given points and flat
    /// extrapolation beyond the edges. `base_hazard_rate` and `base_leverage`
    /// are derived from the first tabular point.
    ///
    /// # Arguments
    ///
    /// * `leverage_points` - Non-empty finite non-negative debt-to-assets
    ///   ratios in strictly increasing order; zero leverage is permitted.
    /// * `hazard_points` - Corresponding finite non-negative annual default
    ///   intensities, with exactly one value per leverage point.
    ///
    /// # Errors
    ///
    /// Returns an error for empty or misaligned vectors, invalid entries, or
    /// a leverage axis that is not strictly increasing.
    pub fn tabular(leverage_points: Vec<f64>, hazard_points: Vec<f64>) -> Result<Self> {
        if leverage_points.is_empty() || leverage_points.len() != hazard_points.len() {
            return Err(InputError::DimensionMismatch.into());
        }
        if let Some(bad) = hazard_points
            .iter()
            .find(|h| !(h.is_finite() && **h >= 0.0))
        {
            return Err(Error::Validation(format!(
                "tabular: hazard points must be finite and >= 0, got {bad}"
            )));
        }
        if let Some(bad) = leverage_points.iter().find(|l| !l.is_finite() || **l < 0.0) {
            return Err(Error::Validation(format!(
                "tabular: leverage points must be finite and non-negative, got {bad}"
            )));
        }
        if leverage_points.windows(2).any(|w| w[1] <= w[0]) {
            return Err(Error::Validation(
                "tabular: leverage points must be strictly increasing — \
                 interpolation assumes an ascending axis"
                    .to_string(),
            ));
        }
        Ok(Self {
            base_hazard_rate: None,
            base_leverage: None,
            leverage_hazard_map: LeverageHazardMap::Tabular {
                leverage_points,
                hazard_points,
            },
        })
    }

    /// Compute the annual decimal hazard rate at a given leverage level.
    ///
    /// # Arguments
    ///
    /// * `leverage` - Finite non-negative debt-to-assets ratio; may exceed one.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid leverage or an unrepresentable hazard,
    /// including a mathematically positive parametric hazard lost to zero.
    pub fn hazard_at_leverage(&self, leverage: f64) -> Result<f64> {
        if !leverage.is_finite() || leverage < 0.0 {
            return Err(Error::Validation(
                "hazard leverage must be finite and non-negative".into(),
            ));
        }
        let (h, log_multiplier) = match (
            &self.leverage_hazard_map,
            self.base_hazard_rate,
            self.base_leverage,
        ) {
            (
                LeverageHazardMap::Tabular {
                    leverage_points,
                    hazard_points,
                },
                None,
                None,
            ) => return tabular_interpolate(leverage_points, hazard_points, leverage),
            (LeverageHazardMap::PowerLaw { exponent }, Some(h), Some(l)) => {
                if h == 0.0
                    || *exponent == 0.0
                    || leverage.partial_cmp(&l) == Some(std::cmp::Ordering::Equal)
                {
                    return Ok(h);
                }
                if leverage == 0.0 {
                    return Ok(0.0);
                }
                (h, exponent * stable_positive_log_ratio(leverage, l)?)
            }
            (LeverageHazardMap::Exponential { sensitivity }, Some(h), Some(l)) => {
                if h == 0.0
                    || *sensitivity == 0.0
                    || leverage.partial_cmp(&l) == Some(std::cmp::Ordering::Equal)
                {
                    return Ok(h);
                }
                (h, sensitivity * (leverage - l))
            }
            _ => return Err(Error::Internal("inconsistent hazard reference pair".into())),
        };
        scale_mul_exp(h, log_multiplier)
    }

    /// Compute the hazard rate after PIK accrual changes the notional.
    ///
    /// Leverage is computed as `accreted_notional / asset_value`. If the
    /// balance covers only part of issuer debt, this is an instrument
    /// leverage proxy, not the issuer's total debt-to-assets ratio.
    ///
    /// # Arguments
    ///
    /// * `accreted_notional` - Finite non-negative debt outstanding after PIK
    ///   accrual, in the same monetary units as the asset value.
    /// * `asset_value` - Finite positive current firm assets, used as the
    ///   leverage denominator.
    ///
    /// # Errors
    ///
    /// Returns an error if either amount is invalid or the leverage or
    /// hazard falls outside its representable range.
    pub fn hazard_after_pik_accrual(
        &self,
        accreted_notional: f64,
        asset_value: f64,
    ) -> Result<f64> {
        if !accreted_notional.is_finite() || accreted_notional < 0.0 {
            return Err(Error::Validation(
                "PIK-accreted notional must be finite and non-negative".into(),
            ));
        }
        if !asset_value.is_finite() || asset_value <= 0.0 {
            return Err(Error::Validation(
                "asset value must be finite and positive".into(),
            ));
        }
        let leverage = accreted_notional / asset_value;
        if !leverage.is_finite() || (accreted_notional > 0.0 && leverage == 0.0) {
            return Err(Error::Validation(
                "post-PIK leverage is not representable".into(),
            ));
        }
        self.hazard_at_leverage(leverage)
    }

    /// Returns the reference hazard rate for parametric maps only.
    pub fn base_hazard_rate(&self) -> Option<f64> {
        self.base_hazard_rate
    }

    /// Returns the reference leverage for parametric maps only.
    pub fn base_leverage(&self) -> Option<f64> {
        self.base_leverage
    }

    /// Returns a reference to the leverage-to-hazard mapping.
    pub fn leverage_hazard_map(&self) -> &LeverageHazardMap {
        &self.leverage_hazard_map
    }
}

/// Linear interpolation between tabular points with flat extrapolation at
/// the edges.
///
/// Construction validates that both slices are non-empty, aligned, and
/// finite, with a strictly increasing leverage axis.
fn tabular_interpolate(xs: &[f64], ys: &[f64], x: f64) -> Result<f64> {
    let n = xs.len();
    if x <= xs[0] {
        return Ok(ys[0]);
    }
    if x >= xs[n - 1] {
        return Ok(ys[n - 1]);
    }
    let upper = xs.partition_point(|point| *point <= x);
    let lower = upper - 1;
    Interpolator::linear_segment((xs[lower], ys[lower]), (xs[upper], ys[upper]), x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tabular constructor must reject invalid tables up front instead
    /// of silently zero-clamping negative hazards at compute time or
    /// interpolating over an unsorted leverage axis.
    #[test]
    fn tabular_rejects_invalid_hazards_and_unsorted_leverage() {
        assert!(
            EndogenousHazardSpec::tabular(vec![1.0, 2.0], vec![0.02, -0.01]).is_err(),
            "negative hazard point must be rejected"
        );
        assert!(
            EndogenousHazardSpec::tabular(vec![1.0, 2.0], vec![0.02, f64::NAN]).is_err(),
            "non-finite hazard point must be rejected"
        );
        assert!(
            EndogenousHazardSpec::tabular(vec![2.0, 1.0], vec![0.02, 0.03]).is_err(),
            "non-increasing leverage points must be rejected"
        );
        assert!(
            EndogenousHazardSpec::tabular(vec![1.0, 2.0], vec![0.02, 0.03]).is_ok(),
            "a valid ascending table must be accepted"
        );
    }

    #[test]
    fn power_law_at_base_leverage_returns_base_hazard() {
        let spec = EndogenousHazardSpec::power_law(0.10, 1.5, 2.5).unwrap();
        assert_eq!(spec.hazard_at_leverage(1.5).unwrap(), 0.10);
    }

    #[test]
    fn power_law_increases_with_leverage() {
        let spec = EndogenousHazardSpec::power_law(0.10, 1.5, 2.5).unwrap();
        let h_low = spec.hazard_at_leverage(1.5).unwrap();
        let h_high = spec.hazard_at_leverage(2.0).unwrap();
        assert!(h_high > h_low, "h_low={h_low}, h_high={h_high}");
    }

    #[test]
    fn exponential_at_base_returns_base() {
        let spec = EndogenousHazardSpec::exponential(0.10, 1.5, 5.0).unwrap();
        assert_eq!(spec.hazard_at_leverage(1.5).unwrap(), 0.10);
    }

    #[test]
    fn exponential_increases_with_leverage() {
        let spec = EndogenousHazardSpec::exponential(0.10, 1.5, 5.0).unwrap();
        let h_low = spec.hazard_at_leverage(1.5).unwrap();
        let h_high = spec.hazard_at_leverage(2.0).unwrap();
        assert!(h_high > h_low);
    }

    #[test]
    fn pik_accrual_increases_hazard() {
        // Credit record 05: debt grows from 50 to 60 against assets of 100.
        let spec = EndogenousHazardSpec::power_law(0.03, 0.5, 2.0).unwrap();
        assert_eq!(spec.hazard_after_pik_accrual(50.0, 100.0).unwrap(), 0.03);
        assert!((spec.hazard_after_pik_accrual(60.0, 100.0).unwrap() - 0.0432).abs() < 1e-16);
    }

    #[test]
    fn tabular_interpolates() {
        let spec =
            EndogenousHazardSpec::tabular(vec![1.0, 1.5, 2.0, 3.0], vec![0.02, 0.05, 0.12, 0.30])
                .unwrap();
        let h = spec.hazard_at_leverage(1.75).unwrap();
        assert!(h > 0.05 && h < 0.12, "h={h}");
    }

    #[test]
    fn tabular_flat_extrapolation() {
        let spec = EndogenousHazardSpec::tabular(vec![1.0, 2.0], vec![0.05, 0.15]).unwrap();
        let h_below = spec.hazard_at_leverage(0.5).unwrap();
        let h_above = spec.hazard_at_leverage(5.0).unwrap();
        assert!(
            (h_below - 0.05).abs() < 1e-10,
            "Below range: flat extrapolation"
        );
        assert!(
            (h_above - 0.15).abs() < 1e-10,
            "Above range: flat extrapolation"
        );
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(EndogenousHazardSpec::power_law(-0.10, 1.5, 2.5).is_err());
        assert!(EndogenousHazardSpec::power_law(0.10, 0.0, 2.5).is_err());
        assert!(EndogenousHazardSpec::exponential(0.10, -1.0, 5.0).is_err());
        assert!(EndogenousHazardSpec::tabular(vec![], vec![]).is_err());
        assert!(EndogenousHazardSpec::tabular(vec![1.0], vec![0.05, 0.10]).is_err());
    }

    #[test]
    fn tabular_map_has_no_parametric_reference() {
        let spec = EndogenousHazardSpec::tabular(vec![0.0, 0.5, 1.0], vec![0.1, 0.3, 0.2]).unwrap();
        assert_eq!(spec.base_leverage(), None);
        assert_eq!(spec.base_hazard_rate(), None);
        let wire = serde_json::to_value(spec).unwrap();
        assert!(wire.get("base_hazard_rate").is_none());
        assert!(wire.get("base_leverage").is_none());
        assert!(serde_json::from_str::<EndogenousHazardSpec>(r#"{"base_hazard_rate":0.1,"base_leverage":0.0,"leverage_hazard_map":{"tabular":{"leverage_points":[0.0],"hazard_points":[0.1]}}}"#).is_err());
    }

    #[test]
    fn deserialization_rejects_empty_tabular_instead_of_zeroing_hazard() {
        let json = r#"{
            "leverage_hazard_map": { "tabular": {
                "leverage_points": [],
                "hazard_points": []
            }}
        }"#;
        assert!(serde_json::from_str::<EndogenousHazardSpec>(json).is_err());
    }

    #[test]
    fn deserialization_rejects_mismatched_tabular() {
        let json = r#"{
            "leverage_hazard_map": { "tabular": {
                "leverage_points": [1.0, 2.0, 3.0],
                "hazard_points": [0.05]
            }}
        }"#;
        assert!(serde_json::from_str::<EndogenousHazardSpec>(json).is_err());
    }

    /// Deserialization runs the constructors, so JSON cannot build a table
    /// or parametric spec the constructors reject.
    #[test]
    fn deserialize_routes_through_constructors() {
        for bad in [
            // empty and mismatched tables
            r#"{"base_hazard_rate":0.05,"base_leverage":1.5,
                "leverage_hazard_map":{"tabular":{"leverage_points":[],"hazard_points":[]}}}"#,
            r#"{"base_hazard_rate":0.05,"base_leverage":1.0,
                "leverage_hazard_map":{"tabular":{"leverage_points":[1.0,2.0,3.0],"hazard_points":[0.05]}}}"#,
            // base fields that disagree with the table's first point
            r#"{"base_hazard_rate":0.07,"base_leverage":1.0,
                "leverage_hazard_map":{"tabular":{"leverage_points":[1.0,2.0],"hazard_points":[0.05,0.1]}}}"#,
            // negative base hazard / non-positive base leverage
            r#"{"base_hazard_rate":-0.1,"base_leverage":1.5,
                "leverage_hazard_map":{"power_law":{"exponent":2.0}}}"#,
            r#"{"base_hazard_rate":0.1,"base_leverage":0.0,
                "leverage_hazard_map":{"exponential":{"sensitivity":2.0}}}"#,
        ] {
            assert!(
                serde_json::from_str::<EndogenousHazardSpec>(bad).is_err(),
                "{bad} must be rejected"
            );
        }
        for spec in [
            EndogenousHazardSpec::power_law(0.05, 1.5, 2.0).unwrap(),
            EndogenousHazardSpec::exponential(0.05, 1.5, 2.0).unwrap(),
            EndogenousHazardSpec::tabular(vec![1.0, 2.0], vec![0.05, 0.1]).unwrap(),
        ] {
            let json = serde_json::to_string(&spec).unwrap();
            let back: EndogenousHazardSpec = serde_json::from_str(&json).unwrap();
            assert_eq!(back, spec);
        }
        assert!(EndogenousHazardSpec::power_law(0.05, 1.5, f64::NAN).is_err());
        assert!(EndogenousHazardSpec::exponential(f64::NAN, 1.5, 2.0).is_err());
    }

    #[test]
    fn deserialization_rejects_invalid_hazard_parameters_and_reference_values() {
        for (base_hazard_rate, base_leverage, leverage_hazard_map) in [
            (
                -0.1,
                1.0,
                serde_json::json!({"power_law": {"exponent": 2.0}}),
            ),
            (
                0.1,
                0.0,
                serde_json::json!({"power_law": {"exponent": 2.0}}),
            ),
            (
                0.1,
                1.0,
                serde_json::json!({"power_law": {"exponent": -2.0}}),
            ),
            (
                0.1,
                1.0,
                serde_json::json!({"exponential": {"sensitivity": -2.0}}),
            ),
            (
                0.1,
                1.0,
                serde_json::json!({"tabular": {
                    "leverage_points": [1.0, 2.0], "hazard_points": [0.1, -0.2]
                }}),
            ),
            (
                0.1,
                1.0,
                serde_json::json!({"tabular": {
                    "leverage_points": [2.0, 1.0], "hazard_points": [0.1, 0.2]
                }}),
            ),
            (
                0.1,
                2.0,
                serde_json::json!({"tabular": {
                    "leverage_points": [1.0, 2.0], "hazard_points": [0.1, 0.2]
                }}),
            ),
            (
                0.2,
                1.0,
                serde_json::json!({"tabular": {
                    "leverage_points": [1.0, 2.0], "hazard_points": [0.1, 0.2]
                }}),
            ),
        ] {
            let json = serde_json::json!({
                "base_hazard_rate": base_hazard_rate,
                "base_leverage": base_leverage,
                "leverage_hazard_map": leverage_hazard_map
            });
            assert!(serde_json::from_value::<EndogenousHazardSpec>(json).is_err());
        }
    }

    #[test]
    fn parametric_constructors_reject_non_finite_parameters() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(EndogenousHazardSpec::power_law(invalid, 1.0, 2.0).is_err());
            assert!(EndogenousHazardSpec::power_law(0.1, invalid, 2.0).is_err());
            assert!(EndogenousHazardSpec::power_law(0.1, 1.0, invalid).is_err());
            assert!(EndogenousHazardSpec::exponential(0.1, 1.0, invalid).is_err());
        }
    }

    #[test]
    fn valid_models_round_trip_without_changing_hazard() {
        for spec in [
            EndogenousHazardSpec::power_law(0.1, 1.0, 2.0).expect("power"),
            EndogenousHazardSpec::exponential(0.1, 1.0, 2.0).expect("exponential"),
            EndogenousHazardSpec::tabular(vec![0.0, 2.0], vec![0.0, 0.2]).expect("table"),
        ] {
            let restored: EndogenousHazardSpec = serde_json::from_value(
                serde_json::to_value(&spec).expect("serialize valid hazard"),
            )
            .expect("deserialize valid hazard");
            assert_eq!(restored, spec);
            assert!(
                (restored.hazard_at_leverage(1.5).unwrap() - spec.hazard_at_leverage(1.5).unwrap())
                    .abs()
                    < f64::EPSILON
            );
        }
    }

    #[test]
    fn zero_hazard_and_zero_sensitivity_do_not_create_nan_on_overflow() {
        let power = EndogenousHazardSpec::power_law(0.0, 1.0, 10.0).expect("zero power");
        let exponential = EndogenousHazardSpec::exponential(0.0, 1.0, 10.0).expect("zero exp");
        assert_eq!(power.hazard_at_leverage(f64::MAX).unwrap(), 0.0);
        assert_eq!(exponential.hazard_at_leverage(f64::MAX).unwrap(), 0.0);
        let constant_power = EndogenousHazardSpec::power_law(0.1, 1.0, 0.0).unwrap();
        let constant_exp = EndogenousHazardSpec::exponential(0.1, 1.0, 0.0).unwrap();
        for constant in [constant_power, constant_exp] {
            assert_eq!(constant.hazard_at_leverage(0.0).unwrap(), 0.1);
            for invalid in [-1.0, f64::INFINITY, f64::NAN] {
                assert!(constant.hazard_at_leverage(invalid).is_err());
            }
        }
        assert_eq!(
            EndogenousHazardSpec::power_law(0.1, 1.0, 2.0)
                .unwrap()
                .hazard_at_leverage(0.0)
                .unwrap(),
            0.0
        );
    }

    #[test]
    fn evaluates_complete_parametric_hazard_without_a_cap() {
        // Credit record 05, with more digits from a 60-digit scalar evaluation
        // of 1e-300 × exp(800); tolerance covers binary64 rounding.
        let spec = EndogenousHazardSpec::exponential(1e-300, 1.0, 800.0).unwrap();
        assert!((spec.hazard_at_leverage(2.0).unwrap() - 2.726_374_572_112_566_4e47).abs() < 1e33);
        assert!(spec.hazard_at_leverage(3.0).is_err());
        assert!(spec.hazard_at_leverage(0.0).is_err());

        // The ratio by itself overflows, but the full product is exactly 1e20
        // in decimal arithmetic. Logarithmic evaluation adds rounding.
        let power = EndogenousHazardSpec::power_law(1e-300, 1e-160, 1.0).unwrap();
        assert!((power.hazard_at_leverage(1e160).unwrap() - 1e20).abs() < 3e7);
    }

    #[test]
    fn power_law_retains_near_anchor_leverage_changes() {
        let spec = EndogenousHazardSpec::power_law(0.03, 1e12, 1e16).unwrap();
        // One binary64 step above the anchor. A 65-digit Decimal evaluation
        // supplies the target; the tolerance covers binary64 log and exp.
        let hazard = spec.hazard_at_leverage(1_000_000_000_000.000_1).unwrap();
        assert!((hazard - 0.101_687_105_624_394_52).abs() < 1e-15);
    }

    #[test]
    fn uncapped_tabular_hazard_preserves_nonmonotone_authored_knots_and_edges() {
        let spec =
            EndogenousHazardSpec::tabular(vec![0.0, 1.0, 2.0], vec![0.03, 1e8, 0.05]).unwrap();
        assert_eq!(spec.hazard_at_leverage(1.0).unwrap(), 1e8);
        assert_eq!(spec.hazard_at_leverage(1.5).unwrap(), 50_000_000.025);
        assert_eq!(spec.hazard_at_leverage(4.0).unwrap(), 0.05);
    }

    #[test]
    fn uncapped_hazard_reaches_interval_default_probability() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use time::macros::date;

        let spec = EndogenousHazardSpec::tabular(vec![0.0, 1.0], vec![0.03, 1e8]).unwrap();
        let intensity = spec.hazard_at_leverage(1.0).unwrap();
        let curve = HazardCurve::builder("UNCAPPED")
            .base_date(date!(2026 - 03 - 01))
            .day_count(DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(1e-8, intensity)])
            .build()
            .unwrap();
        // Credit record 05: unit integrated hazard gives 0.63212056.
        let probability = curve.conditional_default_prob(0.0, 1e-8).unwrap();
        assert!((probability - 0.632_120_558_828_557_7).abs() < 1e-15);
    }

    #[test]
    fn post_pik_validates_amounts_and_quotient_before_mapping() {
        let spec = EndogenousHazardSpec::tabular(vec![0.0], vec![0.03]).unwrap();
        assert_eq!(spec.hazard_after_pik_accrual(0.0, 100.0).unwrap(), 0.03);
        for (debt, assets) in [
            (-5.0, 100.0),
            (f64::NAN, 100.0),
            (10.0, 0.0),
            (10.0, f64::INFINITY),
            (f64::MAX, 0.5),
            (f64::MIN_POSITIVE, f64::MAX),
        ] {
            assert!(spec.hazard_after_pik_accrual(debt, assets).is_err());
        }
    }
}
