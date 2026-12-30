//! WASM bindings for `finstack_quant_core::config`: `RoundingMode` and
//! `FinstackConfig`.

use crate::utils::input::{js_currency, js_json_value, js_opt_string, js_string, js_uint};
use crate::utils::wire::js_parse;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::config::{FinstackConfig, RoundingMode};
use finstack_quant_core::currency::Currency;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

/// Decimal rounding mode used when amounts are scaled for ingest or output.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// core.RoundingMode.bankers().toString(); // "bankers"
/// core.RoundingMode.fromName("midpoint_away_from_zero").toJson(); // "\"midpoint_away_from_zero\""
/// ```
#[wasm_bindgen(js_name = RoundingMode)]
#[derive(Clone, Copy, Debug)]
pub struct JsRoundingMode {
    pub(crate) inner: RoundingMode,
}

impl JsRoundingMode {
    pub(crate) const fn from_inner(inner: RoundingMode) -> Self {
        Self { inner }
    }
}

enum_factories!(JsRoundingMode, RoundingMode, RoundingMode {
    /// Round half to even (banker's rounding).
    ///
    /// @returns The `bankers` mode (exact midpoint to even).
    bankers => Bankers,
    /// Round an exact midpoint away from zero; other fractions to nearest.
    ///
    /// @returns The `midpoint_away_from_zero` mode.
    midpoint_away_from_zero as midpointAwayFromZero => MidpointAwayFromZero,
    /// Truncate toward zero.
    ///
    /// @returns The `toward_zero` mode.
    toward_zero as towardZero => TowardZero,
    /// Round toward negative infinity.
    ///
    /// @returns The `floor` mode.
    floor => Floor,
    /// Round toward positive infinity.
    ///
    /// @returns The `ceil` mode.
    ceil => Ceil,
});

#[wasm_bindgen(js_class = RoundingMode)]
impl JsRoundingMode {
    /// Parse a rounding-mode name (Rust `RoundingMode::from_str`).
    ///
    /// @returns The matching `RoundingMode`.
    /// @throws `TypeError` (kind `invalid_type`) if `name` is not a string;
    /// `FinstackError` (kind `validation`) if no mode matches.
    /// @param name - Lowercase mode name: `"bankers"`, `"midpoint_away_from_zero"`, `"toward_zero"`, `"floor"` or `"ceil"`.
    #[wasm_bindgen(js_name = fromName)]
    pub fn from_name(
        #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
    ) -> Result<JsRoundingMode, JsValue> {
        js_parse(&name, "name").map(Self::from_inner)
    }

    /// Lowercase name of the mode, such as `"bankers"`.
    ///
    /// @returns The name accepted by `fromName`.
    #[wasm_bindgen(js_name = toString)]
    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        self.inner.to_string()
    }
}

/// Currency-keyed scale overrides as a plain `{ code: scale }` object.
fn scale_overrides(overrides: &BTreeMap<Currency, u32>) -> Result<JsValue, JsValue> {
    let by_code: BTreeMap<String, u32> = overrides
        .iter()
        .map(|(currency, scale)| (currency.to_string(), *scale))
        .collect();
    to_js_value(&by_code)
}

/// Rounding mode, per-currency scales and versioned extension sections.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const config = new core.FinstackConfig("midpoint_away_from_zero").withOutputScale("JPY", 2);
/// config.getOutputScale("JPY"); // 2
/// config.getOutputScale("USD"); // 2 (the ISO-4217 minor units)
/// const copy = core.FinstackConfig.fromJson(config.toJson());
/// copy.getRoundingMode()?.toString(); // "midpoint_away_from_zero"
/// ```
#[wasm_bindgen(js_name = FinstackConfig)]
#[derive(Clone, Debug)]
pub struct JsFinstackConfig {
    pub(crate) inner: FinstackConfig,
}

#[wasm_bindgen(js_class = FinstackConfig)]
impl JsFinstackConfig {
    /// Return the explicitly selected rounding mode.
    /// @returns The mode, or `undefined` for no financial rounding selection.
    #[wasm_bindgen(js_name = getRoundingMode)]
    pub fn get_rounding_mode(&self) -> Option<JsRoundingMode> {
        self.inner
            .get_rounding_mode()
            .map(JsRoundingMode::from_inner)
    }
    /// Create a configuration from the Rust defaults.
    ///
    /// @returns A new `FinstackConfig`.
    /// @throws `TypeError` (kind `invalid_type`) for a mistyped argument;
    /// `FinstackError` (kind `validation`) for an unknown rounding mode.
    /// @param roundingMode - Lowercase rounding-mode name (for example `"bankers"`, or `mode.toString()` of a `RoundingMode`); omitted selects no mode (there is no default financial mode, so an ingest scale override then cannot be applied).
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(
            js_name = "roundingMode",
            unchecked_optional_param_type = "string | null"
        )]
        rounding_mode: Option<JsValue>,
    ) -> Result<JsFinstackConfig, JsValue> {
        let mut inner = FinstackConfig::default();
        if let Some(name) = js_opt_string(rounding_mode.as_ref(), "roundingMode")? {
            inner = inner
                .with_rounding_mode(Some(name.parse().map_err(to_js_err)?))
                .map_err(to_js_err)?;
        }
        Ok(Self { inner })
    }

    /// Decimal places used when formatting amounts in a currency (Rust
    /// `FinstackConfig::get_output_scale`).
    ///
    /// @returns The override for that currency, or its ISO-4217 minor units.
    /// @throws `TypeError` if `currency` is not a string; `FinstackError`
    /// (kind `validation`) if it is not a supported currency code.
    /// @param currency - ISO-4217 alphabetic code, such as `"USD"`.
    #[wasm_bindgen(js_name = getOutputScale)]
    pub fn get_output_scale(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    ) -> Result<u32, JsValue> {
        Ok(self
            .inner
            .get_output_scale(js_currency(&currency, "currency")?))
    }

    /// Configured ingest decimal places for a currency (Rust
    /// `FinstackConfig::get_ingest_scale`).
    ///
    /// @returns The override for that currency, or `undefined` when none is
    /// set, which means no ingest rounding.
    /// @throws `TypeError` if `currency` is not a string; `FinstackError`
    /// (kind `validation`) if it is not a supported currency code.
    /// @param currency - ISO-4217 alphabetic code, such as `"USD"`.
    #[wasm_bindgen(js_name = getIngestScale)]
    pub fn get_ingest_scale(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    ) -> Result<Option<u32>, JsValue> {
        Ok(self
            .inner
            .get_ingest_scale(js_currency(&currency, "currency")?))
    }

    /// Copy the configuration with a different rounding mode.
    /// @param mode - Exact lowercase rounding label, such as bankers. Null clears the mode.
    /// @returns An independent copy with the selected mode.
    /// @throws TypeError for a mistyped argument or FinstackError for an unknown rounding label or clearing the mode with ingest overrides.
    #[wasm_bindgen(js_name = withRoundingMode)]
    pub fn with_rounding_mode(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string | null")] mode: JsValue,
    ) -> Result<JsFinstackConfig, JsValue> {
        let mode = js_opt_string(Some(&mode), "mode")?
            .map(|name| name.parse())
            .transpose()
            .map_err(to_js_err)?;
        Ok(Self {
            inner: self.inner.with_rounding_mode(mode).map_err(to_js_err)?,
        })
    }

    /// Copy the configuration with one currency-specific output scale.
    /// @param currency - ISO-4217 alphabetic currency code.
    /// @param scale - Number of output decimal places from 0 through 28.
    /// @returns An independent copy with one updated output scale.
    /// @throws TypeError for mistyped arguments or FinstackError for invalid currency codes or scales.
    #[wasm_bindgen(js_name = withOutputScale)]
    pub fn with_output_scale(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] scale: JsValue,
    ) -> Result<JsFinstackConfig, JsValue> {
        self.inner
            .with_output_scale(
                js_currency(&currency, "currency")?,
                js_uint(&scale, "scale")?,
            )
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Copy the configuration with one currency-specific ingest scale.
    /// @param currency - ISO-4217 alphabetic currency code.
    /// @param scale - Number of ingest decimal places from 0 through 28. Requires an explicit rounding mode.
    /// @returns An independent copy with one updated ingest scale.
    /// @throws TypeError for mistyped arguments or FinstackError for invalid currency codes, invalid scales or a missing mode.
    #[wasm_bindgen(js_name = withIngestScale)]
    pub fn with_ingest_scale(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] scale: JsValue,
    ) -> Result<JsFinstackConfig, JsValue> {
        self.inner
            .with_ingest_scale(
                js_currency(&currency, "currency")?,
                js_uint(&scale, "scale")?,
            )
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Update a versioned extension with JSON merge-patch semantics.
    /// @param key - Versioned extension key such as core.rating_scales.v1.
    /// @param patch - Native JSON data. Object members merge recursively and null members remove fields. Other patches replace the section value. Strings are literal.
    /// @throws TypeError for mistyped or unrepresentable data or FinstackError for an invalid extension key.
    #[wasm_bindgen(js_name = patchExtension)]
    pub fn patch_extension(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
        #[wasm_bindgen(unchecked_param_type = "unknown")] patch: JsValue,
    ) -> Result<(), JsValue> {
        let key = js_string(&key, "key")?;
        self.inner
            .patch_extension(&key, js_json_value(&patch, "patch")?)
            .map_err(to_js_err)
    }

    /// Per-currency output-scale overrides.
    ///
    /// @returns A plain object mapping ISO-4217 code to decimal places; empty
    /// when no override is set.
    /// @throws If the map cannot be converted (not expected).
    #[wasm_bindgen(js_name = outputScaleOverrides, unchecked_return_type = "Record<string, number>")]
    pub fn output_scale_overrides(&self) -> Result<JsValue, JsValue> {
        scale_overrides(self.inner.output_scale_overrides())
    }

    /// Per-currency ingest-scale overrides.
    ///
    /// @returns A plain object mapping ISO-4217 code to decimal places; empty
    /// when no override is set.
    /// @throws If the map cannot be converted (not expected).
    #[wasm_bindgen(js_name = ingestScaleOverrides, unchecked_return_type = "Record<string, number>")]
    pub fn ingest_scale_overrides(&self) -> Result<JsValue, JsValue> {
        scale_overrides(self.inner.ingest_scale_overrides())
    }

    /// Store a versioned extension section (Rust `ConfigExtensions::insert`).
    ///
    /// @throws `TypeError` (kind `invalid_type`) if `key` is not a string or
    /// `value` is not JSON-representable; `FinstackError` (kind `validation`)
    /// if `key` does not match the required pattern.
    /// @param key - Extension key of the form `{crate}.{domain}.v{N}`, such as `"core.rating_scales.v1"`: lowercase identifiers and a version suffix.
    /// @param value - The section itself: any JSON-representable value (plain object, array, string, finite number, boolean or `null`). A string is stored as a string, not parsed as JSON text.
    #[wasm_bindgen(js_name = setExtension)]
    pub fn set_extension(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
        #[wasm_bindgen(unchecked_param_type = "unknown")] value: JsValue,
    ) -> Result<(), JsValue> {
        let key = js_string(&key, "key")?;
        let value = js_json_value(&value, "value")?;
        self.inner.set_extension(&key, value).map_err(to_js_err)
    }

    /// Remove an extension section.
    ///
    /// @returns `true` if a section was stored under `key`.
    /// @throws `TypeError` if `key` is not a string.
    /// @param key - Extension key to remove.
    #[wasm_bindgen(js_name = removeExtension)]
    pub fn remove_extension(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
    ) -> Result<bool, JsValue> {
        Ok(self.inner.remove_extension(&js_string(&key, "key")?))
    }

    /// Keys of the stored extension sections.
    ///
    /// @returns Extension keys in sorted order.
    #[wasm_bindgen(js_name = extensionKeys)]
    pub fn extension_keys(&self) -> Vec<String> {
        self.inner.extension_keys().map(str::to_string).collect()
    }

    /// One extension section as a plain value.
    ///
    /// @returns The stored section (plain object, array or primitive), or
    /// `undefined` if none is stored under `key`.
    /// @throws `TypeError` if `key` is not a string.
    /// @param key - Extension key to read.
    #[wasm_bindgen(js_name = getExtension, unchecked_return_type = "unknown")]
    pub fn get_extension(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
    ) -> Result<JsValue, JsValue> {
        match self.inner.get_extension(&js_string(&key, "key")?) {
            Some(value) => to_js_value(value),
            None => Ok(JsValue::UNDEFINED),
        }
    }
}

json_round_trip!(JsRoundingMode, RoundingMode, string);
json_round_trip!(JsFinstackConfig, FinstackConfig);

thread_local! {
    static CONFIG_PROTOTYPE: std::cell::OnceCell<js_sys::Object> = const { std::cell::OnceCell::new() };
}

/// Extract an optional borrowed `FinstackConfig` from a JS argument without
/// consuming the caller's WASM handle.
///
/// Accepts `None`, `null`, or `undefined` as `Ok(None)`; validates exact
/// `FinstackConfig` prototype identity and a live (`__wbg_ptr != 0`) handle
/// before reading the canonical config JSON.
pub(crate) fn js_opt_finstack_config(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<FinstackConfig>, JsValue> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() || value.is_undefined() {
        return Ok(None);
    }
    let json = crate::utils::input::wasm_handle_string(
        value,
        label,
        &CONFIG_PROTOTYPE,
        || JsFinstackConfig::new(None),
        "toJson",
    )?
    .ok_or_else(|| {
        crate::utils::input::invalid_type(label, "expected a FinstackConfig instance")
    })?;
    serde_json::from_str::<FinstackConfig>(&json)
        .map(Some)
        .map_err(to_js_err)
}
