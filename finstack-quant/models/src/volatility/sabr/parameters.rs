//! Immutable SABR model data.
use finstack_quant_core::Result;
use finstack_quant_core::market_data::surfaces::SabrParameterData;
use schemars::JsonSchema;

/// A checked SABR backbone with optional signed displacement.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SabrParameters(SabrParameterData);

impl From<SabrParameterData> for SabrParameters {
    fn from(node: SabrParameterData) -> Self {
        Self(node)
    }
}

impl SabrParameters {
    /// Construct the backbone using the same validation as a stored cube node.
    ///
    /// # Arguments
    ///
    /// * `alpha` - Positive scale in underlying units raised to 1−beta per square root of a model year.
    /// * `beta` - Literal CEV exponent in the closed unit interval.
    /// * `nu` - Nonnegative volatility of volatility per square root of a model year.
    /// * `rho` - Driver correlation strictly between −1 and 1.
    /// * `shift` - Optional finite signed displacement in underlying units. Explicit zero denotes a displaced model.
    pub fn new(alpha: f64, beta: f64, nu: f64, rho: f64, shift: Option<f64>) -> Result<Self> {
        SabrParameterData::new(alpha, beta, nu, rho, shift).map(Self)
    }

    /// Positive stochastic scale at inception.
    pub fn alpha(&self) -> f64 {
        self.0.alpha()
    }
    /// Literal CEV exponent.
    pub fn beta(&self) -> f64 {
        self.0.beta()
    }
    /// Volatility of volatility per square root of a model year.
    pub fn nu(&self) -> f64 {
        self.0.nu()
    }
    /// Instantaneous driver correlation.
    pub fn rho(&self) -> f64 {
        self.0.rho()
    }
    /// Signed model displacement, preserving explicitly supplied zero.
    pub fn shift(&self) -> Option<f64> {
        self.0.shift()
    }
    /// Whether an explicit displacement was supplied.
    pub fn is_shifted(&self) -> bool {
        self.shift().is_some()
    }

    pub(super) fn with_fit_coordinates(&self, alpha: f64, nu: f64, rho: f64) -> Result<Self> {
        Self::new(alpha, self.beta(), nu, rho, self.shift())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serde_and_validation_reject_the_same_invalid_parameters() {
        assert!(
            serde_json::from_str::<SabrParameters>(
                r#"{"alpha":0.01,"alpha":0.02,"beta":0.5,"nu":0.3,"rho":0}"#
            )
            .is_err()
        );
        assert!(SabrParameters::new(0.01, 0.5, 0.3, 0.0, Some(f64::INFINITY)).is_err());
        for value in [
            json!({"alpha": -0.1, "beta": 0.5, "nu": 0.3, "rho": 0.0}),
            json!({"alpha": 0.02, "beta": 1.1, "nu": 0.3, "rho": 0.0}),
            json!({"alpha": 0.02, "beta": 0.5, "nu": -0.1, "rho": 0.0}),
            json!({"alpha": 0.02, "beta": 0.5, "nu": 0.3, "rho": 1.1}),
            json!({"alpha": 0.02, "beta": 0.5, "nu": 0.3, "rho": -1.0, "shift": 0.0}),
            json!({"alpha": 0.02, "beta": 0.5, "nu": 0.3, "rho": 0.0, "extra": true}),
        ] {
            assert!(serde_json::from_value::<SabrParameters>(value).is_err());
        }
    }

    #[test]
    fn generated_schema_carries_all_sabr_bounds() {
        let schema =
            serde_json::to_value(schemars::schema_for!(SabrParameters)).expect("SABR schema");
        assert_eq!(schema["$ref"], "#/$defs/SabrParameterData");
        let node = &schema["$defs"]["SabrParameterData"];
        assert_eq!(node["additionalProperties"], false);
        assert_eq!(node["properties"]["alpha"]["exclusiveMinimum"], 0.0);
        assert_eq!(node["properties"]["beta"]["minimum"], 0.0);
        assert_eq!(node["properties"]["beta"]["maximum"], 1.0);
        assert_eq!(node["properties"]["nu"]["minimum"], 0.0);
        assert_eq!(node["properties"]["rho"]["exclusiveMinimum"], -1.0);
        assert_eq!(node["properties"]["rho"]["exclusiveMaximum"], 1.0);
    }
}
