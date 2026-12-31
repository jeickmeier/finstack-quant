//! Copula specification and copula handle WASM bindings.

//! Exposes copula models, recovery models, and joint probability utilities
//! to JavaScript/TypeScript via `wasm-bindgen`, mirroring the Rust module
//! [`finstack_quant_models::correlation`]. The JS facade nests these exports
//! under `models.correlation`.

use crate::utils::input::{js_f64, js_f64_seq};
use crate::utils::to_js_err;
use finstack_quant_models::correlation::{Copula, CopulaSpec};
use wasm_bindgen::prelude::*;

/// Copula model specification for configuration and deferred construction.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const copula = models.correlation.CopulaSpec.gaussian().build();
/// console.log(copula.modelName, copula.numFactors);
/// ```
#[wasm_bindgen(js_name = CopulaSpec)]
pub struct JsCopulaSpec {
    inner: CopulaSpec,
}

json_round_trip!(JsCopulaSpec, CopulaSpec);

#[wasm_bindgen(js_class = CopulaSpec)]
impl JsCopulaSpec {
    /// Identify the dependence law for a tranche source binding.
    /// @returns The canonical SHA-256 digest including every copula parameter.
    /// @throws Error if the specification is invalid or cannot be encoded.
    #[wasm_bindgen(js_name = fingerprint)]
    pub fn fingerprint(&self) -> Result<String, JsValue> {
        self.inner.fingerprint().map_err(to_js_err)
    }

    /// One-factor Gaussian copula (market standard).
    /// @returns A `CopulaSpec` handle for deferred construction.
    #[wasm_bindgen(js_name = gaussian)]
    pub fn gaussian() -> Self {
        Self {
            inner: CopulaSpec::gaussian(),
        }
    }

    /// Student-t copula with degrees of freedom in `(2, 1e8]`.
    /// @param degreesOfFreedom - Student-t degrees of freedom controlling tail thickness; finite and in `(2, 1e8]`.
    ///
    /// # Errors
    ///
    /// Throws a JavaScript exception if `degreesOfFreedom` is nonfinite or outside `(2, 1e8]`.
    /// @returns A `CopulaSpec` handle for deferred construction.
    #[wasm_bindgen(js_name = studentT)]
    pub fn student_t(
        #[wasm_bindgen(js_name = "degreesOfFreedom", unchecked_param_type = "number")]
        degrees_of_freedom: JsValue,
    ) -> Result<JsCopulaSpec, JsValue> {
        let degrees_of_freedom = js_f64(&degrees_of_freedom, "degreesOfFreedom")?;
        CopulaSpec::student_t(degrees_of_freedom)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Random Factor Loading copula with stochastic correlation.
    /// @param loadingVol - Factor-loading volatility (standard deviation of the loading) in `[0, 0.5]`, typically 0.05 to 0.20.
    /// @returns A `CopulaSpec` handle for deferred construction.
    /// @throws Error - If loading volatility is outside the finite interval [0, 0.5].
    #[wasm_bindgen(js_name = randomFactorLoading)]
    pub fn random_factor_loading(
        #[wasm_bindgen(js_name = "loadingVol", unchecked_param_type = "number")]
        loading_vol: JsValue,
    ) -> Result<Self, JsValue> {
        let loading_vol = js_f64(&loading_vol, "loadingVol")?;
        CopulaSpec::random_factor_loading(loading_vol)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Global-plus-sector Gaussian pair with explicit shared variance allocation.
    /// @param sectorShare - Fraction of common variance allocated to the sector in [0, 1].
    /// @returns A validated specification for deferred construction.
    /// @throws Error - If the share is nonfinite or outside [0, 1].
    #[wasm_bindgen(js_name = twoFactorGaussian)]
    pub fn two_factor_gaussian(
        #[wasm_bindgen(js_name = "sectorShare", unchecked_param_type = "number")]
        sector_share: JsValue,
    ) -> Result<Self, JsValue> {
        CopulaSpec::two_factor_gaussian(js_f64(&sector_share, "sectorShare")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Build a concrete copula from this specification.
    ///
    /// @throws Error - If Student-t degrees of freedom, random loading volatility or the sector share are outside their qualified ranges.
    /// @returns A concrete `Copula` handle.
    #[wasm_bindgen(js_name = build)]
    pub fn build(&self) -> Result<JsCopula, JsValue> {
        self.inner
            .build()
            .map(|inner| JsCopula { inner })
            .map_err(to_js_err)
    }
}

wasm_getters!(JsCopulaSpec, CopulaSpec |s| {
    /// True if this is a Gaussian spec.
    is_gaussian as isGaussian -> bool = s.inner.is_gaussian();
    /// True if this is a Student-t spec.
    is_student_t as isStudentT -> bool = s.inner.is_student_t();
    /// True if this is a Random Factor Loading spec.
    is_rfl as isRfl -> bool = s.inner.is_rfl();
    /// True if this is a two-factor Gaussian specification.
    is_two_factor_gaussian as isTwoFactorGaussian -> bool = s.inner.is_two_factor_gaussian();
});

/// Concrete copula model for portfolio default correlation.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const copula = models.correlation.CopulaSpec.gaussian().build();
/// console.log(copula.modelName, copula.numFactors);
/// copula.free();
/// ```
#[wasm_bindgen(js_name = Copula)]
pub struct JsCopula {
    inner: Copula,
}

wasm_getters!(JsCopula, Copula |s| {
    /// Number of systematic factors in the model.
    num_factors as numFactors -> usize = s.inner.num_factors();
    /// Model name for diagnostics.
    model_name as modelName -> String = s.inner.model_name().to_string();
});

#[wasm_bindgen(js_class = Copula)]
impl JsCopula {
    /// Conditional default probability given factor realization(s).
    /// @param marginalPd - Unconditional default probability for this period in [0, 1].
    /// @param factorRealization - Full coordinates `[Z]`, `[Z,W]` with positive W, `[Z,η]`, or `[global,sector]` for Gaussian, Student-t, RFL and two-factor Gaussian respectively.
    /// @param correlation - Asset correlation as a decimal in `[0, 1]`; values outside this range throw.
    ///
    /// @throws Error - If inputs are nonfinite, probabilities or correlation lie outside [0, 1], factors have the wrong layout, or numerical evaluation fails.
    /// @returns Conditional default probability in `[0, 1]`.
    #[wasm_bindgen(js_name = conditionalDefaultProb)]
    pub fn conditional_default_prob(
        &self,
        #[wasm_bindgen(js_name = "marginalPd", unchecked_param_type = "number")]
        marginal_pd: JsValue,
        #[wasm_bindgen(js_name = "factorRealization", unchecked_param_type = "number[]")]
        factor_realization: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
    ) -> Result<f64, JsValue> {
        let marginal_pd = js_f64(&marginal_pd, "marginalPd")?;
        let factor_realization: &[f64] = &js_f64_seq(&factor_realization, "factorRealization")?;
        let correlation = js_f64(&correlation, "correlation")?;
        self.inner
            .conditional_default_prob(marginal_pd, factor_realization, correlation)
            .map_err(to_js_err)
    }

    /// Conditional default probabilities along a grid of the first common factor.
    /// @param marginalPd - Unconditional default probability for this period in [0, 1].
    /// @param factorValues - Values of the first common factor (economy `Z` or global factor), in output order.
    /// @param otherFactors - Remaining coordinates held fixed: `[]` for Gaussian, `[W]` for Student-t, `[η]` for random loading, `[sector]` for two-factor Gaussian.
    /// @param correlation - Asset correlation as a decimal in `[0, 1]`.
    /// @returns One conditional default probability in `[0, 1]` per factor value.
    /// @throws Error - If inputs are nonfinite, the probability or correlation lies outside [0, 1], the factors have the wrong layout, or numerical evaluation fails.
    #[wasm_bindgen(js_name = conditionalDefaultCurve)]
    pub fn conditional_default_curve(
        &self,
        #[wasm_bindgen(js_name = "marginalPd", unchecked_param_type = "number")]
        marginal_pd: JsValue,
        #[wasm_bindgen(js_name = "factorValues", unchecked_param_type = "number[]")]
        factor_values: JsValue,
        #[wasm_bindgen(js_name = "otherFactors", unchecked_param_type = "number[]")]
        other_factors: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let marginal_pd = js_f64(&marginal_pd, "marginalPd")?;
        let factor_values = js_f64_seq(&factor_values, "factorValues")?;
        let other_factors = js_f64_seq(&other_factors, "otherFactors")?;
        let correlation = js_f64(&correlation, "correlation")?;
        self.inner
            .conditional_default_curve(marginal_pd, &factor_values, &other_factors, correlation)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Strict lower-tail dependence coefficient `λ_L` at the given
    /// correlation.
    ///
    /// Random Factor Loading returns the mass at unit loading under its
    /// calibrated clipped-normal loading distribution. Gaussian models have
    /// zero tail dependence except at perfect correlation.
    /// @param correlation - Finite latent pair correlation in [0, 1].
    /// @returns Lower-tail dependence `λ_L` in `[0, 1]` for valid inputs.
    /// @throws Error - If correlation is nonfinite or outside [0, 1], or loading calibration fails.
    #[wasm_bindgen(js_name = tailDependence)]
    pub fn tail_dependence(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
    ) -> Result<f64, JsValue> {
        let correlation = js_f64(&correlation, "correlation")?;
        self.inner.tail_dependence(correlation).map_err(to_js_err)
    }
}
