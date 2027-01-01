//! WASM bindings for the credit factor hierarchy: calibration, level and
//! period decomposition, and covariance forecasts.
//!
//! Exposed through the `models.factor.credit` facade namespace.
//!
//! Forecasts use an explicit finite nonnegative fraction of a year.

use crate::utils::input::{from_js_json, js_f64, js_string, js_uint, opt_from_js_json};
use crate::utils::wire::{js_date, label};
use crate::utils::{keyed_result, to_js_err, to_js_value};

use wasm_bindgen::prelude::*;

/// Calibrated credit factor hierarchy artifact.
///
/// Produced by `CreditCalibrator` or loaded from JSON via
/// `CreditFactorModel.fromJson`. Calibrated artifacts carry the original decimal
/// inputs and effective configuration under `source.calibrated_v1`. Restoration
/// replays them and rejects inconsistent loadings, covariance or diagnostics.
/// Externally authored models use `source: "supplied"` and cannot claim calibrated covariance diagnostics.
///
/// @example
/// ```typescript
/// import init, { models, type JsonInput } from "finstack-quant-wasm";
/// await init();
/// const schema = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_factor_model.schema.json");
/// const [example] = schema.examples as JsonInput[];
/// const model = models.factor.credit.CreditFactorModel.fromJson(example);
/// console.log(model.nFactors, model.issuerIds()); // 1 ["ACME", "BOREAS", "CYGNUS"]
/// model.free();
/// ```
#[wasm_bindgen(js_name = CreditFactorModel)]
pub struct JsCreditFactorModel {
    /// Underlying Rust value (not exposed to JS).
    pub(crate) inner: finstack_quant_factor::credit::hierarchy::CreditFactorModel,
}

json_round_trip!(JsCreditFactorModel, CreditFactorModel, rust_json finstack_quant_factor::credit::hierarchy::CreditFactorModel);

wasm_getters!(JsCreditFactorModel, CreditFactorModel |s| {
    /// Return the exact namespaced contract marker.
    ///
    /// @returns The string `"finstack_quant.credit_factor_model/1"`.
    schema -> String = s.inner.schema.as_str().to_owned();
    /// Calibration date of the model, in ISO-8601 form.
    as_of as asOf -> String = s.inner.as_of.to_string();
    /// First and last date of the calibration window, as `[start, end]` ISO-8601 strings.
    calibration_window as calibrationWindow -> Vec<String> = vec![
        s.inner.calibration_window.start.to_string(),
        s.inner.calibration_window.end.to_string(),
    ];
    /// Issuer-beta policy the model was calibrated with: `"dynamic"` or `"globally_off"`.
    policy -> String = s.inner.policy.kind().to_owned();
    /// Sampling frequency of the calibration panel, as its canonical label.
    panel_frequency as panelFrequency -> Result<String, JsValue> = label(&s.inner.panel_frequency);
    /// Bucket weighting used for the level returns, as its canonical label.
    bucket_weighting as bucketWeighting -> Result<String, JsValue> = label(&s.inner.bucket_weighting);
    /// Factor-model configuration (factors, covariance, matching, risk measure) as a `FactorModelConfig` object.
    config returns "FactorModelConfig" -> Result<JsValue, JsValue> = keyed_result(&s.inner.config);
    /// Calibrated factor covariance as a `FactorCovarianceMatrix` object (`factor_ids`, row-major `data`).
    covariance returns "FactorCovarianceMatrix" -> Result<JsValue, JsValue> = to_js_value(&s.inner.config.covariance);
    /// Fold records and covariance diagnostics, including the estimator and any repair or shrinkage.
    diagnostics returns "generated.factor.CreditCalibrationDiagnostics" -> Result<JsValue, JsValue> = keyed_result(&s.inner.diagnostics);
    /// Correlations from the final annual covariance after any ridge or shrinkage. Zero-variance axes have null entries.
    static_correlation as staticCorrelation returns "generated.factor.FactorCorrelationMatrix" -> Result<JsValue, JsValue> = to_js_value(&s.inner.static_correlation);
    /// Number of hierarchy levels.
    n_levels as nLevels -> usize = s.inner.hierarchy.levels.len();
    /// Number of calibrated issuers.
    n_issuers as nIssuers -> usize = s.inner.issuer_betas.len();
    /// Number of factors in the model configuration.
    n_factors as nFactors -> usize = s.inner.config.factors.len();
});

#[wasm_bindgen(js_class = CreditFactorModel)]
impl JsCreditFactorModel {
    /// Names of the hierarchy levels, broadest first.
    /// @returns Dimension keys such as `"rating"`, `"region"`, `"sector"` or a custom dimension key — the same keys as the issuer tags and the serialized model.
    #[wasm_bindgen(js_name = levelNames)]
    pub fn level_names(&self) -> Vec<String> {
        self.inner.level_names()
    }

    /// Identifiers of the calibrated issuers, in issuer-beta row order.
    /// @returns The issuer identifiers.
    #[wasm_bindgen(js_name = issuerIds)]
    pub fn issuer_ids(&self) -> Vec<String> {
        self.inner.issuer_ids()
    }

    /// Identifiers of the factors, in covariance order.
    /// @returns The factor identifiers.
    #[wasm_bindgen(js_name = factorIds)]
    pub fn factor_ids(&self) -> Vec<String> {
        self.inner.factor_ids()
    }
}

/// Deterministic calibrator that produces a `CreditFactorModel`.
///
/// Configuration and inputs are passed as JSON strings or plain objects.
///
/// @example
/// ```typescript
/// import init, { models, type JsonInput } from "finstack-quant-wasm";
/// await init();
/// const [inputs] = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_calibration_inputs.schema.json").examples as JsonInput[];
/// const [config] = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_calibration_config.schema.json").examples as JsonInput[];
/// const calibrator = new models.factor.credit.CreditCalibrator(JSON.stringify(config));
/// const model = calibrator.calibrate(JSON.stringify(inputs));
/// console.log(model.nIssuers, model.factorIds());
/// model.free();
/// calibrator.free();
/// ```
#[wasm_bindgen(js_name = CreditCalibrator)]
pub struct JsCreditCalibrator {
    inner: finstack_quant_factor::credit::calibration::CreditCalibrator,
}

#[wasm_bindgen(js_class = CreditCalibrator)]
impl JsCreditCalibrator {
    /// Construct a calibrator from a JSON-serialized `CreditCalibrationConfig`.
    ///
    /// An unavailable dynamic fit needs `allow_unit_beta_proxy: true`. Residual
    /// peer estimates require `min_residual_peers` of at least two historical
    /// issuers. Global pooling also requires `allow_global_residual_proxy: true`.
    /// Omitted settings authorize neither proxy.
    ///
    /// # Errors
    /// Throws if `config` is not a valid `CreditCalibrationConfig`.
    /// @param config - Required JSON or object specifying calendar and sampling, peel, weighting, estimators, level thresholds and repair controls.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "generated.factor.CreditCalibrationConfig | string")]
        config: JsValue,
    ) -> Result<JsCreditCalibrator, JsValue> {
        let config: finstack_quant_factor::credit::calibration::CreditCalibrationConfig =
            from_js_json(&config, "config")?;
        Ok(Self {
            inner: finstack_quant_factor::credit::calibration::CreditCalibrator::new(config),
        })
    }

    /// Run the full calibration pipeline and return a `CreditFactorModel`.
    ///
    /// `inputs` must be a JSON-serialized or plain `CreditCalibrationInputs`.
    /// Generic and issuer observations must specify the same nonblank observation_cut.
    /// Spreads are decimal. An explicit `idiosyncratic_overrides` entry
    /// is decimal spread volatility per square-root year, including zero.
    ///
    /// # Errors
    /// Throws if inputs are structurally invalid or calibration fails.
    /// @param inputs - Credit-factor calibration input JSON or plain object containing issuers, spreads, and observations.
    /// @returns A calibrated `CreditFactorModel` handle.
    pub fn calibrate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.factor.CreditCalibrationInputs | string")]
        inputs: JsValue,
    ) -> Result<JsCreditFactorModel, JsValue> {
        let inputs: finstack_quant_factor::credit::calibration::CreditCalibrationInputs =
            from_js_json(&inputs, "inputs")?;
        let model = self.inner.calibrate(inputs).map_err(to_js_err)?;
        Ok(JsCreditFactorModel { inner: model })
    }
}

wasm_getters!(JsCreditCalibrator, CreditCalibrator |s| {
    /// Calibration configuration in canonical JSON form, as a `CreditCalibrationConfig` object.
    config returns "generated.factor.CreditCalibrationConfig" -> Result<JsValue, JsValue> = keyed_result(s.inner.config());
});

// LevelsAtDate  (opaque handle — not exposed as a JS class, just passed through)

/// Snapshot of all hierarchy-level factor values at a single date.
///
/// Produced by `decomposeLevels`. Pass to `decomposePeriod` to compute
/// period-over-period changes.  The full data is available via `toJson`.
///
/// @example
/// ```typescript
/// import init, { models, type JsonInput } from "finstack-quant-wasm";
/// await init();
/// const schema = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_factor_model.schema.json");
/// const [example] = schema.examples as JsonInput[];
/// const model = models.factor.credit.CreditFactorModel.fromJson(example);
/// const spreads = { ACME: 0.012, BOREAS: 0.013, CYGNUS: 0.014 };
/// const levels = models.factor.credit.decomposeLevels(model, spreads, 0.01, "2024-06-03");
/// console.log(JSON.parse(levels.toJson()).generic);
/// levels.free();
/// model.free();
/// ```
#[wasm_bindgen(js_name = LevelsAtDate)]
pub struct JsLevelsAtDate {
    /// Underlying Rust value (not exposed to JS).
    pub(crate) inner: finstack_quant_factor::credit::decomposition::LevelsAtDate,
}

json_round_trip!(JsLevelsAtDate, LevelsAtDate, rust_json finstack_quant_factor::credit::decomposition::LevelsAtDate);

wasm_getters!(JsLevelsAtDate, LevelsAtDate |s| {
    /// Observation date as an ISO-8601 string.
    date -> String = s.inner.date.to_string();
    /// Generic factor level in basis points.
    generic -> f64 = s.inner.generic;
    /// Number of hierarchy levels in this snapshot.
    n_levels as nLevels -> usize = s.inner.by_level.len();
});

#[wasm_bindgen(js_class = LevelsAtDate)]
impl JsLevelsAtDate {
    /// Return the bucket-value map for one zero-based hierarchy level.
    ///
    /// # Arguments
    ///
    /// * `level_index` - Zero-based hierarchy level index, which must be less
    ///   than `nLevels`.
    ///
    /// # Errors
    ///
    /// Throws when `level_index` is non-finite, fractional, negative, exceeds the
    /// wasm32 integer range, is outside the available levels, or the map
    /// cannot be converted to a JavaScript object.
    /// @returns A bucket-name to factor-level mapping in basis points.
    /// @param levelIndex - Zero-based hierarchy level index, which must be less than `nLevels`.
    #[wasm_bindgen(js_name = levelValues, unchecked_return_type = "Record<string, number>")]
    pub fn level_values(
        &self,
        #[wasm_bindgen(js_name = "levelIndex", unchecked_param_type = "number")]
        level_index: JsValue,
    ) -> Result<JsValue, JsValue> {
        let level_index: usize = js_uint(&level_index, "levelIndex")?;
        let level = self.inner.level(level_index).map_err(to_js_err)?;
        keyed_result(&level.values)
    }

    /// Return per-issuer residual adders in basis points.
    ///
    /// # Errors
    ///
    /// Throws when the mapping cannot be converted to a JavaScript object.
    /// @returns An issuer-ID to residual-adder mapping.
    #[wasm_bindgen(js_name = adder, unchecked_return_type = "Record<string, number>")]
    pub fn adder(&self) -> Result<JsValue, JsValue> {
        keyed_result(&self.inner.adder)
    }
}

/// Component-wise difference between two `LevelsAtDate` snapshots.
///
/// Produced by `decomposePeriod`.
///
/// @example
/// ```typescript
/// import init, { models, type JsonInput } from "finstack-quant-wasm";
/// await init();
/// const schema = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_factor_model.schema.json");
/// const [example] = schema.examples as JsonInput[];
/// const model = models.factor.credit.CreditFactorModel.fromJson(example);
/// const spreads = { ACME: 0.012, BOREAS: 0.013, CYGNUS: 0.014 };
/// const levels = models.factor.credit.decomposeLevels(model, spreads, 0.01, "2024-06-03");
/// const wider = { ACME: 0.013, BOREAS: 0.014, CYGNUS: 0.015 };
/// const later = models.factor.credit.decomposeLevels(model, wider, 0.011, "2024-07-01");
/// const period = models.factor.credit.decomposePeriod(levels, later);
/// console.log(JSON.parse(period.toJson()).d_generic);
/// period.free();
/// later.free();
/// levels.free();
/// model.free();
/// ```
#[wasm_bindgen(js_name = PeriodDecomposition)]
pub struct JsPeriodDecomposition {
    /// Underlying Rust value (not exposed to JS).
    pub(crate) inner: finstack_quant_factor::credit::decomposition::PeriodDecomposition,
}

json_round_trip!(JsPeriodDecomposition, PeriodDecomposition, rust_json finstack_quant_factor::credit::decomposition::PeriodDecomposition);

wasm_getters!(JsPeriodDecomposition, PeriodDecomposition |s| {
    /// Earlier snapshot date as an ISO-8601 string.
    from_date as fromDate -> String = s.inner.from.to_string();
    /// Later snapshot date as an ISO-8601 string.
    to_date as toDate -> String = s.inner.to.to_string();
    /// Change in the generic factor in basis points.
    d_generic as dGeneric -> f64 = s.inner.d_generic;
    /// Number of hierarchy levels in this decomposition.
    n_levels as nLevels -> usize = s.inner.by_level.len();
});

#[wasm_bindgen(js_class = PeriodDecomposition)]
impl JsPeriodDecomposition {
    /// Return the bucket-delta map for one zero-based hierarchy level.
    ///
    /// # Arguments
    ///
    /// * `level_index` - Zero-based hierarchy level index, which must be less
    ///   than `nLevels`.
    ///
    /// # Errors
    ///
    /// Throws when `level_index` is non-finite, fractional, negative, exceeds the
    /// wasm32 integer range, is outside the available levels, or the map
    /// cannot be converted to a JavaScript object.
    /// @returns A bucket-name to factor-change mapping in basis points.
    /// @param levelIndex - Zero-based hierarchy level index, which must be less than `nLevels`.
    #[wasm_bindgen(js_name = levelDeltas, unchecked_return_type = "Record<string, number>")]
    pub fn level_deltas(
        &self,
        #[wasm_bindgen(js_name = "levelIndex", unchecked_param_type = "number")]
        level_index: JsValue,
    ) -> Result<JsValue, JsValue> {
        let level_index: usize = js_uint(&level_index, "levelIndex")?;
        let level = self.inner.level(level_index).map_err(to_js_err)?;
        keyed_result(&level.deltas)
    }

    /// Return per-issuer residual-adder deltas in basis points.
    ///
    /// # Errors
    ///
    /// Throws when the mapping cannot be converted to a JavaScript object.
    /// @returns An issuer-ID to residual-adder-change mapping.
    #[wasm_bindgen(js_name = dAdder, unchecked_return_type = "Record<string, number>")]
    pub fn d_adder(&self) -> Result<JsValue, JsValue> {
        keyed_result(&self.inner.d_adder)
    }
}

// decompose_levels  (free function)

/// Decompose observed issuer spreads at a point in time into per-level factor
/// values and per-issuer residual adders.
///
/// Callers pass **decimal** spreads (`0.012` = 120 bp). Returned factor
/// levels and adders are **bp**.
///
/// # Arguments
///
/// * `model` - Calibrated credit factor hierarchy used for the peel.
/// * `observed_spreads` - JSON or plain `{issuer_id: spread}` map in decimal
///   (`0.012` = 120 bp). Values that look like bp (e.g. `100.0`) are rejected.
/// * `observed_generic` - Generic (PC) factor value at `as_of`, same decimal
///   convention as the spreads.
/// * `as_of` - ISO-8601 valuation date for the snapshot.
/// * `proxies` - Optional issuer-ID map of explicit tags, betas and sources
///   for names absent from the model. Calibrated rows take precedence.
///
/// # Errors
///
/// Throws `not_found` for an issuer with neither a model row nor a proxy.
/// Invalid dates, decimal spreads, proxies or DTS weights throw `validation`.
/// An inconsistent model throws `computation`.
/// @param model - Calibrated credit factor hierarchy used for the peel.
/// @param observedSpreads - JSON or plain `{issuer_id: spread}` map in decimal (`0.012` = 120 bp). Values that look like bp (e.g. `100.0`) are rejected.
/// @param observedGeneric - Generic (PC) factor value at `as_of`, same decimal convention as the spreads.
/// @param asOf - ISO-8601 valuation date for the snapshot.
/// @param proxies - Optional JSON or plain issuer-ID map of `{tags, betas: {pc, levels}, source, spread_duration}`. New names need a source, declared factor axes and finite loadings. DTS weighting requires positive duration in years. Omit for calibrated names and proxies already in the matching configuration. Conflicting authorizations fail.
/// @returns Per-level factor values and residual adders at the requested date, in bp.
#[wasm_bindgen(js_name = decomposeLevels)]
pub fn decompose_levels(
    model: &JsCreditFactorModel,
    #[wasm_bindgen(js_name = "observedSpreads", unchecked_param_type = "JsonInput")]
    observed_spreads: JsValue,
    #[wasm_bindgen(js_name = "observedGeneric", unchecked_param_type = "number")] observed_generic: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "Record<string, generated.factor.IssuerProxy> | string | null"
    )]
    proxies: Option<JsValue>,
) -> Result<JsLevelsAtDate, JsValue> {
    let observed_generic = js_f64(&observed_generic, "observedGeneric")?;
    let observed_spreads: std::collections::BTreeMap<finstack_quant_core::types::IssuerId, f64> =
        from_js_json(&observed_spreads, "observedSpreads")?;
    let date = js_date(&as_of, "asOf")?;

    let proxies: Option<
        std::collections::BTreeMap<
            finstack_quant_core::types::IssuerId,
            finstack_quant_factor::credit::hierarchy::IssuerProxy,
        >,
    > = opt_from_js_json(proxies.as_ref(), "proxies")?;

    let inner = finstack_quant_factor::credit::decomposition::decompose_levels(
        &model.inner,
        &observed_spreads,
        observed_generic,
        date,
        proxies.as_ref(),
    )
    .map_err(to_js_err)?;

    Ok(JsLevelsAtDate { inner })
}

// decompose_period  (free function)

/// Difference two `LevelsAtDate` snapshots component-wise.
///
/// Deltas cover common issuers and buckets on a single model basis. The JSON
/// output also reports entries, exits and changes in bucket membership.
///
/// # Errors
/// Throws if `from_levels.date > to_levels.date` or the snapshots disagree
/// on the model basis, hierarchy or continuing issuer definitions.
/// @param fromLevels - Credit-factor levels at the start of the attribution period.
/// @param toLevels - Credit-factor levels at the end of the attribution period.
/// @returns Component-wise change between two hierarchy-level snapshots.
#[wasm_bindgen(js_name = decomposePeriod)]
pub fn decompose_period(
    #[wasm_bindgen(js_name = "fromLevels")] from_levels: &JsLevelsAtDate,
    #[wasm_bindgen(js_name = "toLevels")] to_levels: &JsLevelsAtDate,
) -> Result<JsPeriodDecomposition, JsValue> {
    let inner = finstack_quant_factor::credit::decomposition::decompose_period(
        &from_levels.inner,
        &to_levels.inner,
    )
    .map_err(to_js_err)?;
    Ok(JsPeriodDecomposition { inner })
}

/// Vol-forecast view over a calibrated `CreditFactorModel`.
///
/// Both Sample and EWMA estimates use flat annual variance rates.
///
/// @example
/// ```typescript
/// import init, { models, type JsonInput } from "finstack-quant-wasm";
/// await init();
/// const schema = models.factor.schema.get("https://finstack_quant.dev/schemas/factor_model/1/credit_factor_model.schema.json");
/// const [example] = schema.examples as JsonInput[];
/// const model = models.factor.credit.CreditFactorModel.fromJson(example);
/// const forecast = new models.factor.credit.FactorCovarianceForecast(model);
/// console.log(forecast.covarianceAt(10 / 252).factor_ids);
/// forecast.free();
/// model.free();
/// ```
#[wasm_bindgen(js_name = FactorCovarianceForecast)]
pub struct JsFactorCovarianceForecast {
    /// Store the model by value so `FactorCovarianceForecast<'a>` lifetime
    /// requirements don't escape the WASM boundary.
    model: finstack_quant_factor::credit::hierarchy::CreditFactorModel,
}

#[wasm_bindgen(js_class = FactorCovarianceForecast)]
impl JsFactorCovarianceForecast {
    /// Wrap a `CreditFactorModel` for vol forecasting.
    /// @param model - Calibrated CreditFactorModel used to produce the covariance forecast.
    #[wasm_bindgen(constructor)]
    pub fn new(model: &JsCreditFactorModel) -> JsFactorCovarianceForecast {
        Self {
            model: model.inner.clone(),
        }
    }

    /// Scale the annual covariance while preserving its ridge or shrinkage estimator.
    ///
    /// @param years - Finite nonnegative year fraction. Use 10 / 252 for ten business days on a 252-day basis.
    /// @returns Horizon covariance with ordered factor axes and row-major data.
    /// @throws If `years` is not a number (kind `invalid_type`), or if the horizon, calibration or scaled covariance is invalid (kind `validation`).
    #[wasm_bindgen(js_name = covarianceAt, unchecked_return_type = "FactorCovarianceMatrix")]
    pub fn covariance_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] years: JsValue,
    ) -> Result<JsValue, JsValue> {
        let years = js_f64(&years, "years")?;
        let forecast = finstack_quant_factor::credit::FactorCovarianceForecast::new(&self.model);
        let cov = forecast.covariance_at(years).map_err(to_js_err)?;
        crate::utils::to_js_value(&cov)
    }

    /// Scale annual issuer variance and return the square root.
    ///
    /// @param issuerId - Identifier of an issuer in the calibrated residual variance state.
    /// @param years - Finite nonnegative year fraction applied to the annual variance.
    /// @returns Residual spread standard deviation in basis points over the requested horizon.
    /// @throws If the arguments have the wrong type (kind `invalid_type`), or if the issuer is unknown, the horizon is invalid or the variance is invalid (kind `validation`).
    #[wasm_bindgen(js_name = idiosyncraticVol)]
    pub fn idiosyncratic_vol(
        &self,
        #[wasm_bindgen(js_name = "issuerId", unchecked_param_type = "string")] issuer_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] years: JsValue,
    ) -> Result<f64, JsValue> {
        let issuer_id: &str = &js_string(&issuer_id, "issuerId")?;
        let years = js_f64(&years, "years")?;
        let id = finstack_quant_core::types::IssuerId::new(issuer_id);
        let forecast = finstack_quant_factor::credit::FactorCovarianceForecast::new(&self.model);
        forecast.idiosyncratic_vol(&id, years).map_err(to_js_err)
    }

    /// Build the checked configuration for portfolio risk at the requested horizon.
    ///
    /// @param years - Finite nonnegative year fraction for systematic and issuer residual variances.
    /// @param riskMeasure - Required `RiskMeasure` wire value such as `"variance"`, `"volatility"` or `{ var: { confidence: 0.99 } }`.
    /// @returns Configuration with horizon covariance, annual issuer volatilities and `horizon_years` for scaling residual variance once.
    /// @throws If `years` is not a number or `riskMeasure` is absent (kind `invalid_type`), or if the horizon, measure, annual issuer state or resulting configuration is invalid (kind `validation`).
    #[wasm_bindgen(js_name = factorModelAt, unchecked_return_type = "FactorModelConfig")]
    pub fn factor_model_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] years: JsValue,
        #[wasm_bindgen(
            js_name = "riskMeasure",
            unchecked_param_type = "generated.factor.RiskMeasure | string"
        )]
        risk_measure: JsValue,
    ) -> Result<JsValue, JsValue> {
        let years = js_f64(&years, "years")?;
        // `js_wire`: the unit variants are bare wire strings (`"variance"`),
        // which are not JSON text.
        let measure: finstack_quant_factor::RiskMeasure =
            crate::utils::wire::js_wire(&risk_measure, "riskMeasure")?;
        let forecast = finstack_quant_factor::credit::FactorCovarianceForecast::new(&self.model);
        let config = forecast
            .factor_model_at(years, measure)
            .map_err(to_js_err)?;
        keyed_result(&config)
    }
}
