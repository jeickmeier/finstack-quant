//! Correlated recovery specification and model WASM handles.

//! Exposes copula models, recovery models, and joint probability utilities
//! to JavaScript/TypeScript via `wasm-bindgen`, mirroring the Rust module
//! [`finstack_quant_models::correlation`]. The JS facade nests these exports
//! under `models.correlation`.

use crate::utils::input::{js_f64, js_f64_seq};
use crate::utils::to_js_err;
use finstack_quant_models::correlation::{self as corr, RecoveryModel};
use wasm_bindgen::prelude::*;

/// Recovery model specification for configuration and deferred construction.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const recovery = models.correlation.RecoverySpec.constant(0.4).build();
/// console.log(recovery.expectedRecovery, recovery.lgd);
/// ```
#[wasm_bindgen(js_name = RecoverySpec)]
pub struct JsRecoverySpec {
    inner: corr::RecoverySpec,
}

json_round_trip!(JsRecoverySpec, RecoverySpec);

#[wasm_bindgen(js_class = RecoverySpec)]
impl JsRecoverySpec {
    /// Constant recovery rate.
    /// @param rate - Constant recovery rate expressed as a fraction from 0 through 1.
    ///
    /// # Errors
    ///
    /// Throws a JavaScript exception if `rate` is not finite or lies outside
    /// `[0, 1]`.
    /// @returns A `RecoverySpec` handle for deferred construction.
    #[wasm_bindgen(js_name = constant)]
    pub fn constant(
        #[wasm_bindgen(unchecked_param_type = "number")] rate: JsValue,
    ) -> Result<JsRecoverySpec, JsValue> {
        let rate = js_f64(&rate, "rate")?;
        corr::RecoverySpec::constant(rate)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Select logistic-normal recovery with independent Gaussian shocks.
    /// @param center - Decimal median and zero-shock recovery in (0, 1).
    /// @param logitScale - Positive finite standard deviation of the recovery log odds.
    /// @param systematicLoading - Signed loading on the common factor in [-1, 1].
    /// @returns A validated specification for deferred model construction.
    /// @throws Error - Throws a validation error if a parameter is nonfinite or outside its domain.
    #[wasm_bindgen(js_name = logisticNormal)]
    pub fn logistic_normal(
        #[wasm_bindgen(unchecked_param_type = "number")] center: JsValue,
        #[wasm_bindgen(js_name = logitScale, unchecked_param_type = "number")] logit_scale: JsValue,
        #[wasm_bindgen(js_name = systematicLoading, unchecked_param_type = "number")]
        systematic_loading: JsValue,
    ) -> Result<JsRecoverySpec, JsValue> {
        corr::RecoverySpec::logistic_normal(
            js_f64(&center, "center")?,
            js_f64(&logit_scale, "logitScale")?,
            js_f64(&systematic_loading, "systematicLoading")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Build a concrete recovery model from this specification.
    /// @returns The validated recovery-model handle.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for invalid recovery inputs, or a
    /// `computation` error if expected-recovery integration fails.
    #[wasm_bindgen(js_name = build)]
    pub fn build(&self) -> Result<JsRecoveryModel, JsValue> {
        self.inner
            .build()
            .map(|inner| JsRecoveryModel { inner })
            .map_err(to_js_err)
    }
}

/// Concrete recovery model for credit portfolio pricing.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const recovery = models.correlation.RecoverySpec.constant(0.4).build();
/// console.log(recovery.expectedRecovery, recovery.lgd); // 0.4 0.6
/// recovery.free();
/// ```
#[wasm_bindgen(js_name = RecoveryModel)]
pub struct JsRecoveryModel {
    inner: RecoveryModel,
}

#[wasm_bindgen(js_class = RecoveryModel)]
impl JsRecoveryModel {
    /// Expected recovery conditional on the systematic market factor, integrating the independent obligor shock.
    /// @returns Conditional mean recovery in `[0, 1]`.
    /// @throws Throws a `validation` error for a non-finite factor or a `computation` error if integration fails.
    /// @param marketFactor - Realized standardized market factor used to condition recovery or loss given default.
    #[wasm_bindgen(js_name = conditionalRecovery)]
    pub fn conditional_recovery(
        &self,
        #[wasm_bindgen(js_name = "marketFactor", unchecked_param_type = "number")]
        market_factor: JsValue,
    ) -> Result<f64, JsValue> {
        let market_factor = js_f64(&market_factor, "marketFactor")?;
        self.inner
            .conditional_recovery(market_factor)
            .map_err(to_js_err)
    }

    /// Conditional recovery rates along a grid of the market factor.
    /// @param marketFactors - Realized standardized market factors, in output order; low values represent stress.
    /// @returns One conditional mean recovery in `[0, 1]` per factor value.
    /// @throws Throws a `validation` error for a non-finite factor or a `computation` error if integration fails.
    #[wasm_bindgen(js_name = conditionalRecoveryCurve)]
    pub fn conditional_recovery_curve(
        &self,
        #[wasm_bindgen(js_name = "marketFactors", unchecked_param_type = "number[]")]
        market_factors: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let market_factors = js_f64_seq(&market_factors, "marketFactors")?;
        self.inner
            .conditional_recovery_curve(&market_factors)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Conditional expected LGD given the systematic market factor.
    /// @returns One minus conditional mean recovery.
    /// @throws Throws a `validation` error for a non-finite factor or a `computation` error if integration fails.
    /// @param marketFactor - Realized standardized market factor used to condition recovery or loss given default.
    #[wasm_bindgen(js_name = conditionalLgd)]
    pub fn conditional_lgd(
        &self,
        #[wasm_bindgen(js_name = "marketFactor", unchecked_param_type = "number")]
        market_factor: JsValue,
    ) -> Result<f64, JsValue> {
        let market_factor = js_f64(&market_factor, "marketFactor")?;
        self.inner.conditional_lgd(market_factor).map_err(to_js_err)
    }

    /// Sample bounded recovery from the canonical logistic-normal law.
    /// @param marketFactor - Finite systematic standard-normal shock; low values represent credit stress.
    /// @param idiosyncraticNormal - Finite independent obligor standard-normal shock; ignored for constant or perfectly systematic models.
    /// @returns Sampled recovery as a decimal fraction of notional in `[0, 1]`.
    /// @throws Throws a `validation` error if either shock is non-finite.
    #[wasm_bindgen(js_name = sampleRecovery)]
    pub fn sample_recovery(
        &self,
        #[wasm_bindgen(js_name = "marketFactor", unchecked_param_type = "number")]
        market_factor: JsValue,
        #[wasm_bindgen(js_name = "idiosyncraticNormal", unchecked_param_type = "number")]
        idiosyncratic_normal: JsValue,
    ) -> Result<f64, JsValue> {
        let market_factor = js_f64(&market_factor, "marketFactor")?;
        let idiosyncratic_normal = js_f64(&idiosyncratic_normal, "idiosyncraticNormal")?;
        self.inner
            .sample_recovery(market_factor, idiosyncratic_normal)
            .map_err(to_js_err)
    }
}

wasm_getters!(JsRecoveryModel, RecoveryModel |s| {
    /// Expected (unconditional) recovery rate.
    expected_recovery as expectedRecovery -> f64 = s.inner.expected_recovery();
    /// Loss given default (1 − recovery).
    lgd -> f64 = s.inner.lgd();
    /// Whether sampling needs an independent obligor recovery draw.
    has_idiosyncratic_dispersion as hasIdiosyncraticDispersion -> bool = s.inner.has_idiosyncratic_dispersion();
    /// Standard deviation of recovery log odds, zero for a constant law.
    logit_scale as logitScale -> f64 = s.inner.get_logit_scale();
    /// Whether the recovery distribution is nonconstant, including obligor-only variation.
    is_stochastic as isStochastic -> bool = s.inner.is_stochastic();
    /// Model name for diagnostics.
    model_name as modelName -> String = s.inner.model_name().to_string();
});
