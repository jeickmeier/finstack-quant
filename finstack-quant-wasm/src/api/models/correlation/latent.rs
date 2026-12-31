//! Latent-factor correlation model WASM handles.

//! Exposes copula models, recovery models, and joint probability utilities
//! to JavaScript/TypeScript via `wasm-bindgen`, mirroring the Rust module
//! [`finstack_quant_models::correlation`]. The JS facade nests these exports
//! under `models.correlation`.

use crate::utils::input::{js_f64, js_f64_seq, js_string_seq};
use crate::utils::to_js_err;
use finstack_quant_models::correlation::{
    LatentFactorKind, LatentFactorSpec, LatentMultiFactor, LatentSingleFactor, LatentTwoFactor,
};
use wasm_bindgen::prelude::*;

/// Latent-factor model specification for deferred construction.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const spec = models.correlation.LatentFactorSpec.twoFactor(0.2, 0.25, -0.3);
/// const kind = spec.build();
/// console.log(kind.modelName, kind.numFactors, kind.volatilities);
/// ```
#[wasm_bindgen(js_name = LatentFactorSpec)]
pub struct JsLatentFactorSpec {
    inner: LatentFactorSpec,
}

json_round_trip!(JsLatentFactorSpec, LatentFactorSpec);

#[wasm_bindgen(js_class = LatentFactorSpec)]
impl JsLatentFactorSpec {
    /// One scaled systematic factor.
    /// @param volatility - Annualized factor volatility as a decimal; non-negative.
    /// @returns The single-factor specification.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number, or a `validation`
    /// error if a model input is non-finite or outside its documented range.
    #[wasm_bindgen(js_name = singleFactor)]
    pub fn single_factor(
        #[wasm_bindgen(unchecked_param_type = "number")] volatility: JsValue,
    ) -> Result<JsLatentFactorSpec, JsValue> {
        Ok(Self {
            inner: LatentFactorSpec::single_factor(js_f64(&volatility, "volatility")?)
                .map_err(to_js_err)?,
        })
    }

    /// Correlated prepayment and credit factors.
    /// @param prepayVol - Annualized prepayment-factor volatility as a decimal; non-negative.
    /// @param creditVol - Annualized credit-factor volatility as a decimal; non-negative.
    /// @param correlation - Correlation between the two factors, from -1 through 1.
    /// @returns The two-factor specification.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number, or a `validation`
    /// error if a model input is non-finite or outside its documented range.
    #[wasm_bindgen(js_name = twoFactor)]
    pub fn two_factor(
        #[wasm_bindgen(js_name = "prepayVol", unchecked_param_type = "number")] prepay_vol: JsValue,
        #[wasm_bindgen(js_name = "creditVol", unchecked_param_type = "number")] credit_vol: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
    ) -> Result<JsLatentFactorSpec, JsValue> {
        Ok(Self {
            inner: LatentFactorSpec::two_factor(
                js_f64(&prepay_vol, "prepayVol")?,
                js_f64(&credit_vol, "creditVol")?,
                js_f64(&correlation, "correlation")?,
            )
            .map_err(to_js_err)?,
        })
    }

    /// Number of systematic factors the specification describes.
    #[wasm_bindgen(getter, js_name = numFactors)]
    pub fn num_factors(&self) -> usize {
        self.inner.num_factors()
    }

    /// Build the concrete latent-factor model.
    /// @returns The `LatentFactorKind` handle.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the specification contains an invalid
    /// volatility, correlation, count or matrix.
    pub fn build(&self) -> Result<JsLatentFactorKind, JsValue> {
        self.inner
            .build()
            .map(|inner| JsLatentFactorKind { inner })
            .map_err(to_js_err)
    }
}

/// Concrete latent-factor model built from a `LatentFactorSpec`.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const kind = models.correlation.LatentFactorSpec.twoFactor(0.2, 0.25, -0.3).build();
/// console.log(kind.modelName, kind.numFactors);
/// kind.free();
/// ```
#[wasm_bindgen(js_name = LatentFactorKind)]
pub struct JsLatentFactorKind {
    inner: LatentFactorKind,
}

wasm_getters!(JsLatentFactorKind, LatentFactorKind |s| {
    /// Number of systematic factors.
    num_factors as numFactors -> usize = s.inner.num_factors();
    /// Factor correlation matrix, flat row-major (`numFactors * numFactors`).
    correlation_matrix as correlationMatrix -> Box<[f64]> = s.inner.correlation_matrix().into();
    /// Annualized factor volatilities, one per factor.
    volatilities -> Box<[f64]> = s.inner.volatilities().into();
    /// Descriptive factor names, one per factor.
    factor_names as factorNames -> Vec<String> = s
        .inner
        .factor_names()
        .into_iter()
        .map(str::to_owned)
        .collect();
    /// Model name for diagnostics.
    model_name as modelName -> String = s.inner.model_name().to_string();
});

#[wasm_bindgen(js_class = LatentFactorKind)]
impl JsLatentFactorKind {
    /// Transform all innovations with the checked correlation and scale law.
    /// @param independentZ - One finite standard normal per factor. For a pair supply credit then independent prepayment residual.
    /// @returns Scaled values in factorNames order, prepayment then credit for a pair.
    /// @throws TypeError for invalid numbers or FinstackError for invalid shape or numerical failure.
    #[wasm_bindgen(js_name=generateCorrelatedFactors)]
    pub fn generate_correlated_factors(
        &self,
        #[wasm_bindgen(js_name = "independentZ", unchecked_param_type = "NumericArray")]
        independent_z: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .generate_correlated_factors(&js_f64_seq(&independent_z, "independentZ")?)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }
    /// Evaluate standardized systematic variance before scale application.
    /// @param loadings - Finite weights in factorNames order, one per factor.
    /// @returns The quadratic form of the weights and correlation matrix.
    /// @throws TypeError for invalid numbers or FinstackError for invalid shape or numerical failure.
    #[wasm_bindgen(js_name=systematicVariance)]
    pub fn systematic_variance(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] loadings: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .systematic_variance(&js_f64_seq(&loadings, "loadings")?)
            .map_err(to_js_err)
    }
}

/// Single scaled latent factor.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const factor = new models.correlation.LatentSingleFactor(0.25);
/// console.log(factor.volatility, factor.numFactors);
/// factor.free();
/// ```
#[wasm_bindgen(js_name = LatentSingleFactor)]
pub struct JsLatentSingleFactor {
    inner: LatentSingleFactor,
}

#[wasm_bindgen(js_class = LatentSingleFactor)]
impl JsLatentSingleFactor {
    /// Single-factor model; inputs are validated by Rust.
    /// @param volatility - Annualized factor volatility as a decimal; non-negative.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number, or a `validation`
    /// error if a model input is non-finite or outside its documented range.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] volatility: JsValue,
    ) -> Result<JsLatentSingleFactor, JsValue> {
        Ok(Self {
            inner: LatentSingleFactor::new(js_f64(&volatility, "volatility")?)
                .map_err(to_js_err)?,
        })
    }
}

wasm_getters!(JsLatentSingleFactor, LatentSingleFactor |s| {
    /// Annualized factor volatility, as a decimal.
    volatility -> f64 = s.inner.volatility();
    /// Number of systematic factors (always 1).
    num_factors as numFactors -> usize = s.inner.num_factors();
});

/// Correlated prepayment and credit latent factors.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const factors = new models.correlation.LatentTwoFactor(0.2,0.25,-0.3);
/// console.log(factors.prepayVol, factors.creditVol, factors.correlation, factors.choleskyL11);
/// factors.free();
/// ```
#[wasm_bindgen(js_name = LatentTwoFactor)]
pub struct JsLatentTwoFactor {
    inner: LatentTwoFactor,
}

#[wasm_bindgen(js_class = LatentTwoFactor)]
impl JsLatentTwoFactor {
    /// Two-factor model; inputs are validated by Rust.
    /// @param prepayVol - Annualized prepayment-factor volatility as a decimal; non-negative.
    /// @param creditVol - Annualized credit-factor volatility as a decimal; non-negative.
    /// @param correlation - Correlation between the two factors, from -1 through 1.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number, or a `validation`
    /// error if a model input is non-finite or outside its documented range.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = "prepayVol", unchecked_param_type = "number")] prepay_vol: JsValue,
        #[wasm_bindgen(js_name = "creditVol", unchecked_param_type = "number")] credit_vol: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
    ) -> Result<JsLatentTwoFactor, JsValue> {
        Ok(Self {
            inner: LatentTwoFactor::new(
                js_f64(&prepay_vol, "prepayVol")?,
                js_f64(&credit_vol, "creditVol")?,
                js_f64(&correlation, "correlation")?,
            )
            .map_err(to_js_err)?,
        })
    }

    /// Loadings of a name on the two independent shocks, given its asset correlation.
    ///
    /// Credit is the first innovation and the second loading is zero.
    /// @param assetCorrelation - Pairwise asset correlation through the credit factor, a decimal from 0 through 1.
    /// @returns The two factor loadings, on the first and second independent shock.
    /// @throws TypeError when the argument is not a number. Throws FinstackError when it is nonfinite or outside [0, 1].
    #[wasm_bindgen(js_name = creditLoadings)]
    pub fn credit_loadings(
        &self,
        #[wasm_bindgen(js_name = assetCorrelation, unchecked_param_type = "number")]
        asset_correlation: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let loadings = self
            .inner
            .credit_loadings(js_f64(&asset_correlation, "assetCorrelation")?)
            .map_err(to_js_err)?;
        Ok(Box::new(loadings))
    }
}

wasm_getters!(JsLatentTwoFactor, LatentTwoFactor |s| {
    /// Annualized prepayment-factor volatility, as a decimal.
    prepay_vol as prepayVol -> f64 = s.inner.prepay_vol();
    /// Annualized credit-factor volatility, as a decimal.
    credit_vol as creditVol -> f64 = s.inner.credit_vol();
    /// Correlation between the prepayment and credit factors.
    correlation -> f64 = s.inner.correlation();
    /// Number of systematic factors (always 2).
    num_factors as numFactors -> usize = s.inner.num_factors();
    /// Off-diagonal Cholesky entry `L[1,0]`, equal to the correlation.
    cholesky_l10 as choleskyL10 -> f64 = s.inner.cholesky_l10();
    /// Diagonal Cholesky entry `L[1,1]`, equal to `sqrt(1 - correlation^2)`.
    cholesky_l11 as choleskyL11 -> f64 = s.inner.cholesky_l11();
});

/// General correlated latent-factor model with a Cholesky factorization.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.correlation.LatentMultiFactor(["A","B"],1e-10, [0.2, 0.3], [1, 0.5, 0.5, 1]);
/// console.log(model.generateCorrelatedFactors([1, -1]));
/// model.free();
/// ```
#[wasm_bindgen(js_name = LatentMultiFactor)]
pub struct JsLatentMultiFactor {
    inner: LatentMultiFactor,
}

wasm_getters!(JsLatentMultiFactor, LatentMultiFactor |s| {
    /// Variable and innovation labels in matrix order.
    factor_names as factorNames -> Vec<String> = s.inner.factor_names().to_vec();
    /// Number of systematic factors.
    num_factors as numFactors -> usize = s.inner.num_factors();
    /// Factor correlation matrix, flat row-major.
    correlation_matrix as correlationMatrix -> Box<[f64]> = s.inner.correlation_matrix().into();
    /// Annualized factor volatilities, one per factor.
    volatilities -> Box<[f64]> = s.inner.volatilities().into();
});

#[wasm_bindgen(js_class = LatentMultiFactor)]
impl JsLatentMultiFactor {
    /// Multi-factor model from volatilities and a correlation matrix.
    /// @param labels - Unique nonblank names in input and output order.
    /// @param psdTolerance - Finite nonnegative numerical tolerance for factorization.
    /// @param volatilities - Annualized factor volatilities, one per factor; non-negative.
    /// @param correlations - Flat row-major `numFactors * numFactors` correlation matrix; symmetric, unit diagonal, positive semidefinite.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for non-string labels or non-numeric inputs.
    /// Throws a `validation` error if the lengths disagree with `labels`,
    /// a volatility is negative or non-finite, or the matrix is not a valid
    /// correlation matrix.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] labels: JsValue,
        #[wasm_bindgen(js_name = "psdTolerance", unchecked_param_type = "number")]
        psd_tolerance: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] volatilities: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] correlations: JsValue,
    ) -> Result<JsLatentMultiFactor, JsValue> {
        LatentMultiFactor::new(
            js_string_seq(&labels, "labels")?,
            js_f64(&psd_tolerance, "psdTolerance")?,
            js_f64_seq(&volatilities, "volatilities")?,
            js_f64_seq(&correlations, "correlations")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Model with independent factors (identity correlation).
    /// @param labels - Unique nonblank names in input and output order.
    /// @param psdTolerance - Finite nonnegative numerical tolerance for factorization.
    /// @param volatilities - Annualized factor volatilities, one per factor; must be finite, non-negative and match the factor count.
    /// @returns The uncorrelated multi-factor model.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `labels` is not an array of strings, `psdTolerance` is not numeric
    /// or `volatilities` is not an array of numbers. Throws a validation error for a zero factor count, a length mismatch, or negative or non-finite volatility.
    pub fn uncorrelated(
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] labels: JsValue,
        #[wasm_bindgen(js_name = "psdTolerance", unchecked_param_type = "number")]
        psd_tolerance: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] volatilities: JsValue,
    ) -> Result<JsLatentMultiFactor, JsValue> {
        LatentMultiFactor::uncorrelated(
            js_string_seq(&labels, "labels")?,
            js_f64(&psd_tolerance, "psdTolerance")?,
            js_f64_seq(&volatilities, "volatilities")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Turn independent standard normal draws into correlated, volatility-scaled factors.
    /// @param independentZ - Independent standard normal draws, exactly one per factor.
    /// @returns The correlated factor values, one per factor.
    ///
    /// # Errors
    ///
    /// @throws A `validation` error for a nonfinite draw or a length different from
    /// `numFactors`. A `computation` error indicates overflow in the transform or scaling.
    #[wasm_bindgen(js_name = generateCorrelatedFactors)]
    pub fn generate_correlated_factors(
        &self,
        #[wasm_bindgen(js_name = "independentZ", unchecked_param_type = "NumericArray")]
        independent_z: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .generate_correlated_factors(&js_f64_seq(&independent_z, "independentZ")?)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }
}
