//! Historical VaR configuration and method wire types.
//!
//! Full Historical VaR calculation (`calculate_var`, `VarResult`) lives in
//! `finstack_quant_valuations::metrics::risk::var_calculator`.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;

/// VaR calculation method.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum VarMethod {
    /// Full revaluation of instrument under each historical scenario.
    ///
    /// Most accurate method - reprices the instrument under each historical
    /// market scenario. Captures all non-linearities and path dependencies.
    FullRevaluation,

    /// Taylor approximation using sensitivities (Greeks).
    ///
    /// Computes first and second directional derivatives by selected-model
    /// repricing along each exact historical shock. Curve interpolation support,
    /// quote calibration, surface nodes, and reporting-currency FX all remain
    /// part of the direction. It may be inaccurate for large nonlinear shocks
    /// and need not be faster than full revaluation. When explicitly opted in
    /// via [`VarConfig::allow_vol_edge_stencil`], an irregular cubic Newton
    /// forward stencil replaces the central stencil on a volatility boundary.
    TaylorApproximation,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Configuration for VaR calculation.
///
/// Requires explicit `confidence_level` and `method` (no silent defaults).
/// The historical window/observation count is derived from
/// [`crate::metrics::risk::MarketHistory`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[schemars(!try_from, deny_unknown_fields)]
#[serde(try_from = "RawVarConfig")]
pub struct VarConfig {
    /// Confidence level strictly in `(0.5, 1)` (e.g., 0.95 for 95% VaR, 0.99 for 99% VaR)
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_tail_confidence_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_tail_confidence_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::TailConfidenceF64Wire")]
    pub confidence_level: f64,

    /// VaR calculation method
    pub method: VarMethod,

    /// Optional reporting currency for portfolio aggregation.
    ///
    /// When omitted, same-currency portfolios use their natural currency.
    /// Mixed-currency portfolios must set this explicitly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporting_currency: Option<Currency>,

    /// Explicit dimensionless step amplitude `0 < h <= 1` for
    /// [`VarMethod::TaylorApproximation`] along each joint scenario vector.
    ///
    /// Required when `method` is [`VarMethod::TaylorApproximation`]. No
    /// automatic normalizing scale or boundary shrinking is applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taylor_step: Option<f64>,

    /// Opt-in flag allowing the cubic Newton forward volatility-edge stencil
    /// at amplitudes `h/3, 2h/3, h` when the negative Taylor step lies outside
    /// a volatility `>= 0` boundary and all three positive amplitudes qualify.
    #[serde(default, skip_serializing_if = "is_false")]
    pub allow_vol_edge_stencil: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVarConfig {
    #[serde(deserialize_with = "finstack_quant_core::wire::deserialize_tail_confidence_f64")]
    confidence_level: f64,
    method: VarMethod,
    #[serde(default)]
    reporting_currency: Option<Currency>,
    #[serde(default)]
    taylor_step: Option<f64>,
    #[serde(default)]
    allow_vol_edge_stencil: bool,
}

impl TryFrom<RawVarConfig> for VarConfig {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawVarConfig) -> Result<Self> {
        let config = Self {
            confidence_level: raw.confidence_level,
            method: raw.method,
            reporting_currency: raw.reporting_currency,
            taylor_step: raw.taylor_step,
            allow_vol_edge_stencil: raw.allow_vol_edge_stencil,
        };
        config.validate()?;
        Ok(config)
    }
}

impl VarConfig {
    /// Create a new VaR configuration with explicit confidence level and method.
    ///
    /// # Arguments
    ///
    /// * `confidence_level` - Confidence level strictly in `(0.5, 1)` (e.g., 0.95, 0.99).
    /// * `method` - Revaluation method (`FullRevaluation` or `TaylorApproximation`).
    pub fn new(confidence_level: f64, method: VarMethod) -> Self {
        Self {
            confidence_level,
            method,
            reporting_currency: None,
            taylor_step: None,
            allow_vol_edge_stencil: false,
        }
    }

    /// Set the calculation method.
    ///
    /// # Arguments
    ///
    /// * `method` - Revaluation method (`FullRevaluation` or `TaylorApproximation`).
    pub fn with_method(mut self, method: VarMethod) -> Self {
        self.method = method;
        self
    }

    /// Set the reporting currency for portfolio aggregation.
    ///
    /// # Arguments
    ///
    /// * `currency` - Currency in which scenario P&Ls, VaR, and ES are reported.
    pub fn with_reporting_currency(mut self, currency: Currency) -> Self {
        self.reporting_currency = Some(currency);
        self
    }

    /// Set the explicit dimensionless directional step amplitude `h` in `(0, 1]`
    /// for [`VarMethod::TaylorApproximation`].
    ///
    /// # Arguments
    ///
    /// * `step` - Finite dimensionless step amplitude strictly greater than `0`
    ///   and at most `1`.
    pub fn with_taylor_step(mut self, step: f64) -> Self {
        self.taylor_step = Some(step);
        self
    }

    /// Permit or disallow the opt-in cubic Newton forward stencil on a
    /// volatility `>= 0` boundary during directional Taylor evaluation.
    ///
    /// # Arguments
    ///
    /// * `allow` - `true` to opt in to the forward volatility-edge stencil when
    ///   the negative stencil step lies outside the volatility boundary.
    pub fn with_vol_edge_stencil(mut self, allow: bool) -> Self {
        self.allow_vol_edge_stencil = allow;
        self
    }

    /// Validate that this VaR configuration is numerically well-defined.
    ///
    /// # Errors
    ///
    /// Returns an error when `confidence_level` is not finite or is outside
    /// the open interval `(0.5, 1)`, when `taylor_step` is missing for
    /// [`VarMethod::TaylorApproximation`] or outside `(0, 1]`, or when
    /// `allow_vol_edge_stencil` is set for a non-Taylor method.
    pub fn validate(&self) -> Result<()> {
        finstack_quant_core::validation::validate_tail_confidence(
            self.confidence_level,
            "VaR confidence level",
        )?;
        if let Some(step) = self.taylor_step
            && (!step.is_finite() || step <= 0.0 || step > 1.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VaR taylor_step must be finite and in (0, 1], got {step}"
            )));
        }
        if self.method == VarMethod::TaylorApproximation && self.taylor_step.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "VarMethod::TaylorApproximation requires an explicit finite taylor_step in (0, 1]"
                    .to_string(),
            ));
        }
        if self.method != VarMethod::TaylorApproximation && self.allow_vol_edge_stencil {
            return Err(finstack_quant_core::Error::Validation(
                "allow_vol_edge_stencil is only valid with VarMethod::TaylorApproximation"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn var_config_wire_contract_is_strict_and_bounded() {
        for confidence_level in [0.0, 0.25, 0.5, 1.0, -0.01, 1.01] {
            let value = serde_json::json!({
                "confidence_level": confidence_level,
                "method": "full_revaluation"
            });
            assert!(
                serde_json::from_value::<VarConfig>(value).is_err(),
                "confidence level {confidence_level} must be rejected"
            );
        }
        assert!(
            serde_json::from_value::<VarConfig>(serde_json::json!({
                "confidence_level": 0.95
            }))
            .is_err(),
            "omitted method must be rejected"
        );
        assert!(
            serde_json::from_value::<VarConfig>(serde_json::json!({
                "method": "full_revaluation"
            }))
            .is_err(),
            "omitted confidence_level must be rejected"
        );
        assert!(
            serde_json::from_value::<VarConfig>(serde_json::json!({
                "confidence_level": 0.95,
                "method": "full_revaluation",
                "unexpected": true
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<VarConfig>(serde_json::json!({
                "confidence_level": 0.95,
                "method": "taylor_approximation"
            }))
            .is_err(),
            "taylor_approximation without taylor_step must fail at wire deserialization"
        );
        for bad_step in [0.0, -0.1, 1.1] {
            assert!(
                serde_json::from_value::<VarConfig>(serde_json::json!({
                    "confidence_level": 0.95,
                    "method": "taylor_approximation",
                    "taylor_step": bad_step
                }))
                .is_err(),
                "out-of-range taylor_step {bad_step} must fail at wire deserialization"
            );
        }
        assert!(
            serde_json::from_value::<VarConfig>(serde_json::json!({
                "confidence_level": 0.95,
                "method": "full_revaluation",
                "allow_vol_edge_stencil": true
            }))
            .is_err(),
            "allow_vol_edge_stencil on full_revaluation must fail at wire deserialization"
        );

        let schema =
            serde_json::to_value(schemars::schema_for!(VarConfig)).expect("VaR config schema");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(
            schema["$defs"]["TailConfidenceF64Wire"]["exclusiveMinimum"],
            0.5
        );
        assert_eq!(
            schema["$defs"]["TailConfidenceF64Wire"]["exclusiveMaximum"],
            1.0
        );
    }
}
