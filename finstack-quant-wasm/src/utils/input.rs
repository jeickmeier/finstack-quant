//! Strict conversion of JavaScript arguments at the WASM boundary.
//!
//! wasm-bindgen's primitive parameter glue checks nothing at runtime: a `&str`
//! parameter traps the instance (and leaks) when handed a non-string, integer
//! parameters go through `ToInt32` (so `"2025-01-15"`, `NaN` and `1.5` become
//! `0` or `1`), `bool` goes through truthiness, `f64` through `ToNumber` (so
//! `null` becomes `0` and `"5"` becomes `5`), and `&[f64]`/`Vec<f64>` through
//! typed-array glue (a string becomes `NaN`s, `{}` becomes `[]`). Bindings
//! therefore take `JsValue` and convert here, so a wrong argument throws a
//! `TypeError` with `kind: "invalid_type"` instead.
//!
//! Structured JSON inputs go through [`json_text`]: a JSON string is used as
//! is, and a plain object or array is written to canonical JSON text by a
//! strict walker, then parsed by `serde_json` like any other JSON input, so
//! every `#[serde(deny_unknown_fields)]` in the Rust types applies. The walker
//! keeps object key order, writes integral numbers without a fraction,
//! drops `undefined` object properties (as `JSON.stringify` does) and rejects
//! everything JSON cannot represent exactly: non-finite numbers, `BigInt`
//! values (a 64-bit seed is a decimal string), array holes, functions, symbols and
//! non-plain objects such as `Map`, `Date` or wasm-bindgen handles.

use finstack_quant_core::dates::Date;
use finstack_quant_core::table::TableEnvelope;
use js_sys::{Array, Function, Object, Reflect};
use serde::de::DeserializeOwned;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Largest integer a JavaScript `number` represents exactly (`2^53 - 1`).
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Nesting depth beyond which a structured input is rejected.
const MAX_DEPTH: usize = 256;

/// Build the `TypeError` (with `kind: "invalid_type"`) thrown for a wrong
/// argument type or shape.
///
/// # Arguments
///
/// * `label` - The parameter's camelCase JavaScript name, as its `js_name` declares it.
/// * `problem` - What was expected and what was found.
pub fn invalid_type(label: &str, problem: &str) -> JsValue {
    let message = format!("{label}: {problem}");
    #[cfg(target_arch = "wasm32")]
    {
        let error = js_sys::TypeError::new(&message);
        let _ = js_sys::Reflect::set(
            &error,
            &JsValue::from("kind"),
            &JsValue::from("invalid_type"),
        );
        error.into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = message;
        JsValue::NULL
    }
}

/// An optional argument with `null` and `undefined` read as absent.
pub(crate) fn present<V: std::borrow::Borrow<JsValue>>(value: Option<V>) -> Option<V> {
    value.filter(|value| {
        let value = value.borrow();
        !value.is_null() && !value.is_undefined()
    })
}

// wasm-bindgen replaces lone UTF-16 surrogates with U+FFFD. Reject those
// lossy conversions without rejecting a genuine replacement character.
fn exact_string(value: &JsValue) -> Result<Option<String>, &'static str> {
    let text = value.as_string();
    if let Some(text) = &text
        && text.contains('\u{fffd}')
        && value != &JsValue::from_str(text)
    {
        return Err("unpaired UTF-16 surrogate");
    }
    Ok(text)
}

/// A required string argument.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a string.
pub fn js_string(value: &JsValue, label: &str) -> Result<String, JsValue> {
    exact_string(value)
        .map_err(|problem| invalid_type(label, problem))?
        .ok_or_else(|| {
            invalid_type(
                label,
                &format!("expected a string, got {}", type_name(value)),
            )
        })
}

/// A required ISO-4217 currency code, in any ASCII case (Rust `Currency`'s
/// `FromStr`).
///
/// Unlike [`super::wire::js_wire`], which follows the strict upper-case serde
/// form, this accepts `"usd"` as `new Currency("usd")` does.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a string
/// and a validation error when it is not a known ISO-4217 code.
pub fn js_currency(
    value: &JsValue,
    label: &str,
) -> Result<finstack_quant_core::currency::Currency, JsValue> {
    js_string(value, label)?.parse().map_err(super::to_js_err)
}

/// An optional ISO-4217 currency code; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws as [`js_currency`] does for a supplied value.
pub fn js_opt_currency(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<finstack_quant_core::currency::Currency>, JsValue> {
    present(value).map(|v| js_currency(v, label)).transpose()
}

/// An optional string argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is present but
/// not a string.
pub fn js_opt_string(value: Option<&JsValue>, label: &str) -> Result<Option<String>, JsValue> {
    present(value).map(|v| js_string(v, label)).transpose()
}

/// A required boolean argument (no truthiness coercion).
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a boolean.
pub fn js_bool(value: &JsValue, label: &str) -> Result<bool, JsValue> {
    value.as_bool().ok_or_else(|| {
        invalid_type(
            label,
            &format!("expected a boolean, got {}", type_name(value)),
        )
    })
}

/// An optional boolean argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is present but
/// not a boolean.
pub fn js_opt_bool(value: Option<&JsValue>, label: &str) -> Result<Option<bool>, JsValue> {
    present(value).map(|v| js_bool(v, label)).transpose()
}

/// A required `number` argument (no `ToNumber` coercion).
///
/// `NaN` and `±Infinity` are numbers and pass through unchanged: the Rust
/// function being called owns finiteness validation, as it does for Python
/// callers passing `float('nan')`.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a
/// `number` (`null`, `undefined`, strings, booleans, `BigInt`, arrays and
/// objects all throw).
pub fn js_f64(value: &JsValue, label: &str) -> Result<f64, JsValue> {
    value.as_f64().ok_or_else(|| {
        invalid_type(
            label,
            &format!("expected a number, got {}", type_name(value)),
        )
    })
}

/// An optional `number` argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`js_f64`], for a present value.
pub fn js_opt_f64(value: Option<&JsValue>, label: &str) -> Result<Option<f64>, JsValue> {
    present(value).map(|v| js_f64(v, label)).transpose()
}

/// A non-negative integer argument.
///
/// # Arguments
///
/// * `value` - The JavaScript argument; must be a `number`.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a finite
/// whole `number` in `0..=2^53 - 1` or does not fit `T`.
pub fn js_uint<T: TryFrom<u64>>(value: &JsValue, label: &str) -> Result<T, JsValue> {
    let number = js_f64(value, label)?;
    if !number.is_finite() || number.fract() != 0.0 || !(0.0..=MAX_SAFE_INTEGER).contains(&number) {
        return Err(invalid_type(
            label,
            &format!("expected a non-negative whole number, got {number}"),
        ));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = number as u64;
    T::try_from(whole).map_err(|_| invalid_type(label, &format!("{number} is out of range")))
}

/// An optional non-negative integer argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`js_uint`], for a present value.
pub fn js_opt_uint<T: TryFrom<u64>>(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<T>, JsValue> {
    present(value).map(|v| js_uint(v, label)).transpose()
}

/// A signed integer argument.
///
/// # Arguments
///
/// * `value` - The JavaScript argument; must be a `number`.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a finite
/// whole `number` within `±(2^53 - 1)` or does not fit `T`.
pub fn js_int<T: TryFrom<i64>>(value: &JsValue, label: &str) -> Result<T, JsValue> {
    let number = js_f64(value, label)?;
    if !number.is_finite() || number.fract() != 0.0 || number.abs() > MAX_SAFE_INTEGER {
        return Err(invalid_type(
            label,
            &format!("expected a whole number, got {number}"),
        ));
    }
    #[allow(clippy::cast_possible_truncation)]
    let whole = number as i64;
    T::try_from(whole).map_err(|_| invalid_type(label, &format!("{number} is out of range")))
}

/// An optional signed integer argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`js_int`], for a present value.
pub fn js_opt_int<T: TryFrom<i64>>(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<T>, JsValue> {
    present(value).map(|v| js_int(v, label)).transpose()
}

/// An unsigned 64-bit integer argument: a safe-integer `number`, or the
/// canonical decimal string a result carries its seed as.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is neither a
/// non-negative safe integer nor a string of ASCII digits without a leading
/// zero whose value fits 64 bits; a `BigInt` throws.
pub fn js_u64(value: &JsValue, label: &str) -> Result<u64, JsValue> {
    if value.as_f64().is_some() {
        return js_uint(value, label);
    }
    let Some(text) = value.as_string() else {
        return Err(invalid_type(
            label,
            &format!(
                "expected a number or a decimal string, got {}",
                type_name(value)
            ),
        ));
    };
    let canonical = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    text.parse::<u64>()
        .ok()
        .filter(|_| canonical)
        .ok_or_else(|| {
            invalid_type(
                label,
                &format!("'{text}' is not an unsigned 64-bit integer"),
            )
        })
}

/// An optional unsigned 64-bit integer argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`js_u64`], for a present value.
pub fn js_opt_u64(value: Option<&JsValue>, label: &str) -> Result<Option<u64>, JsValue> {
    present(value).map(|v| js_u64(v, label)).transpose()
}

/// A calendar date given as integer epoch days (days since 1970-01-01).
///
/// # Arguments
///
/// * `value` - The JavaScript argument; must be a whole `number`.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not a whole
/// `number` (an ISO string, `NaN` or a fraction), and a validation error when
/// it is outside the supported date range.
pub fn js_epoch_days(value: &JsValue, label: &str) -> Result<Date, JsValue> {
    let days: i32 = js_int(value, label)?;
    finstack_quant_core::dates::date_from_epoch_days(days).map_err(|_| {
        super::to_js_err(format!(
            "{label}: {days} epoch days is outside the supported date range"
        ))
    })
}

/// An optional array of strings; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when a present value is not
/// an array or holds a non-string item.
pub fn js_opt_string_seq(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<Vec<String>>, JsValue> {
    present(value).map(|v| js_string_seq(v, label)).transpose()
}

/// A required array of strings.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not an array
/// or holds a non-string item.
pub fn js_string_seq(value: &JsValue, label: &str) -> Result<Vec<String>, JsValue> {
    sequence(value, label, "strings")?
        .iter()
        .enumerate()
        .map(|(index, item)| js_string(&item, &format!("{label}[{index}]")))
        .collect()
}

/// JSON text for a structured argument: a JSON string as is, or a plain
/// object/array written to JSON by the strict walker described in the module
/// docs.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is neither a
/// string nor a plain object/array, or when it contains a value JSON cannot
/// represent exactly.
pub fn json_text(value: &JsValue, label: &str) -> Result<String, JsValue> {
    json_text_with_field(value, label, None, NonFinite::Reject)
}

/// Read a feature request. Only the top-level observation array may
/// encode non-finite JavaScript numbers as missing cells. Result columns,
/// keys and parameters stay subject to the strict JSON conversion.
pub(crate) fn panel_spec_json(value: &JsValue, label: &str) -> Result<String, JsValue> {
    json_text_with_field(value, label, None, NonFinite::Panel)
}

fn json_text_with_field(
    value: &JsValue,
    label: &str,
    float_field: Option<&str>,
    non_finite: NonFinite,
) -> Result<String, JsValue> {
    if let Some(text) = exact_string(value).map_err(|problem| invalid_type(label, problem))? {
        return Ok(text);
    }
    if !value.is_object() {
        return Err(invalid_type(
            label,
            &format!("expected a JSON string or object, got {}", type_name(value)),
        ));
    }
    let mut out = String::new();
    write_json(
        value,
        &mut out,
        label,
        0,
        float_field,
        float_field.is_none(),
        non_finite,
    )
    .map_err(|problem| invalid_type(label, &problem))?;
    Ok(out)
}

/// Any JSON-representable JavaScript value as a `serde_json::Value`.
///
/// Unlike [`json_text`], a string argument is a JSON *string value*, not JSON
/// text to parse; use this where the argument is itself the value to store.
///
/// # Arguments
///
/// * `value` - The JavaScript argument: `null`, a boolean, finite number,
///   string, array, typed array or plain object.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` (or anything
/// nested in it) is `undefined`, non-finite, or not JSON-representable.
pub fn js_json_value(value: &JsValue, label: &str) -> Result<serde_json::Value, JsValue> {
    let mut out = String::new();
    write_json(value, &mut out, label, 0, None, true, NonFinite::Reject)
        .map_err(|problem| invalid_type(label, &problem))?;
    finstack_quant_core::contract::parse_json_value(out.as_bytes(), &Default::default()).map_err(
        |error| {
            super::to_js_err(finstack_quant_core::Error::Validation(format!(
                "{label}: {error}"
            )))
        },
    )
}

/// Deserialize a structured argument (JSON string or plain object/array)
/// through `serde_json`, so the target type's `deny_unknown_fields` and
/// validating `Deserialize` impls apply exactly as for JSON text.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) as [`json_text`] does, and a
/// validation error naming `label` when the JSON does not match `T`.
pub fn from_js_json<T: DeserializeOwned>(value: &JsValue, label: &str) -> Result<T, JsValue> {
    from_js_json_with_field(value, label, None)
}

/// Deserialize through the same strict walker, retaining signed zero under a floating-point field.
///
/// # Arguments
///
/// * `value` - JavaScript input in the forms accepted by [`from_js_json`].
/// * `label` - Argument name for validation messages.
/// * `float_field` - Top-level numeric array key whose elements are floats. Other fields
///   retain the ordinary integral representation, including index fields.
pub(crate) fn from_js_json_with_field<T: DeserializeOwned>(
    value: &JsValue,
    label: &str,
    float_field: Option<&str>,
) -> Result<T, JsValue> {
    let text = json_text_with_field(value, label, float_field, NonFinite::Reject)?;
    finstack_quant_core::wire::parse_json(&text, label).map_err(super::to_js_err)
}

/// A table from a native `TableEnvelope` object or from its JSON text.
///
/// Native inputs follow the same strict shape checks as JSON text. Only
/// declared float columns may carry native nonfinite numbers. Encode these
/// through the Rust wire vocabulary before restoring the validated envelope.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is neither an
/// object nor a string, and a validation error naming `label` when it does
/// not have the shape of a table.
pub(crate) fn js_table(value: JsValue, label: &str) -> Result<TableEnvelope, JsValue> {
    if value.is_string() {
        return from_js_json(&value, label);
    }
    if !value.is_object() {
        return Err(invalid_type(
            label,
            "expected a TableEnvelope object or its JSON text",
        ));
    }
    let mut text = String::new();
    write_json(&value, &mut text, label, 0, None, true, NonFinite::Table)
        .map_err(|problem| invalid_type(label, &problem))?;
    finstack_quant_core::wire::parse_json(&text, label).map_err(super::to_js_err)
}

/// Parse `json` (object or JSON text) as `T`, run `validate`, and return the
/// canonical JSON text of the validated value.
///
/// Backs every `validate*Json` export.
///
/// # Arguments
///
/// * `json` - Plain JavaScript value or JSON text to decode as `T`.
/// * `validate` - Canonical Rust validator run before serializing the value.
///
/// # Errors
///
/// Returns the structured decoding, validation, or serialization error.
pub(crate) fn validated_json<T, E>(
    json: &JsValue,
    validate: impl FnOnce(&T) -> Result<(), E>,
) -> Result<String, JsValue>
where
    T: serde::Serialize + DeserializeOwned,
    E: crate::utils::IntoJsError,
{
    let value: T = from_js_json(json, "json")?;
    validate(&value).map_err(super::to_js_err)?;
    serde_json::to_string(&value).map_err(super::to_js_err)
}

/// An optional structured argument: `undefined`/`null`/absent → `None`,
/// otherwise as [`from_js_json`].
///
/// # Arguments
///
/// * `value` - The optional JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`from_js_json`], for a present value.
pub fn opt_from_js_json<T: DeserializeOwned>(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<T>, JsValue> {
    present(value).map(|v| from_js_json(v, label)).transpose()
}

/// A sequence of numbers: an array of `number`s or a numeric typed array.
///
/// A plain array's items are type-checked, not `ToNumber`-coerced. A
/// `Float64Array` is copied in bulk without per-item checks and is the fast
/// path for large inputs; a plain array of finite numbers is checked with one
/// `Array.prototype.every(Number.isFinite)` call and copied in bulk, and any
/// other array is checked item by item.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not an array
/// or typed array, or holds a non-number item. `NaN` items are numbers and
/// pass through for Rust to validate.
pub fn js_f64_seq(value: &JsValue, label: &str) -> Result<Vec<f64>, JsValue> {
    if let Some(typed) = value.dyn_ref::<js_sys::Float64Array>() {
        return Ok(typed.to_vec());
    }
    if let Some(array) = value.dyn_ref::<Array>()
        && all_finite_numbers(array)
    {
        let values = js_sys::Float64Array::new(array).to_vec();
        // `every` skips holes, which the copy turns into NaN; those arrays
        // take the per-item path and throw there.
        if !values.iter().any(|v| v.is_nan()) {
            return Ok(values);
        }
    }
    sequence(value, label, "numbers")?
        .iter()
        .enumerate()
        .map(|(index, item)| {
            item.as_f64().ok_or_else(|| {
                invalid_type(
                    &format!("{label}[{index}]"),
                    &format!("expected a number, got {}", type_name(&item)),
                )
            })
        })
        .collect()
}

/// An optional numeric sequence argument; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument, if supplied; an array of numbers or a
///   `Float64Array`.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`js_f64_seq`], for a present value.
pub fn js_opt_f64_seq(value: Option<&JsValue>, label: &str) -> Result<Option<Vec<f64>>, JsValue> {
    present(value).map(|v| js_f64_seq(v, label)).transpose()
}

/// A sequence of optional numbers: `null` and `undefined` items are missing
/// values (`None`); every other item must be a `number`.
///
/// # Arguments
///
/// * `value` - The JavaScript argument; an array or numeric typed array.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` is not an array
/// or typed array, or holds an item that is neither a number nor missing.
pub fn js_nullable_f64_seq(value: &JsValue, label: &str) -> Result<Vec<Option<f64>>, JsValue> {
    if let Some(typed) = value.dyn_ref::<js_sys::Float64Array>() {
        return Ok(typed.to_vec().into_iter().map(Some).collect());
    }
    sequence(value, label, "numbers or nulls")?
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let Some(item) = present(Some(item)) else {
                return Ok(None);
            };
            item.as_f64().map(Some).ok_or_else(|| {
                invalid_type(
                    &format!("{label}[{index}]"),
                    &format!("expected a number or null, got {}", type_name(&item)),
                )
            })
        })
        .collect()
}

/// Read a square matrix from a flat row-major array or nested numeric rows.
///
/// # Arguments
///
/// * `value` - Numeric array of entries or one numeric array per row.
/// * `n` - Required row and column count for nested input. The calling
///   matrix constructor checks the length of flat inputs.
/// * `label` - Public argument name for diagnostics.
///
/// # Errors
///
/// Throws for malformed numeric sequences or inconsistent nested dimensions.
pub(crate) fn js_square_matrix(
    value: &JsValue,
    n: usize,
    label: &str,
) -> Result<Vec<f64>, JsValue> {
    if let Some(rows) = value.dyn_ref::<Array>() {
        let first = rows.get(0);
        if Array::is_array(&first) || js_sys::ArrayBuffer::is_view(&first) {
            return finstack_quant_core::math::linalg::flatten_square_matrix(
                js_f64_matrix(value, label)?,
                n,
                label,
            )
            .map_err(crate::utils::to_js_err);
        }
    }
    js_f64_seq(value, label)
}

/// A matrix of numbers: an array of rows, each accepted by [`js_f64_seq`].
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` or a row is not
/// an array or typed array, or a row holds a non-number item.
pub fn js_f64_matrix(value: &JsValue, label: &str) -> Result<Vec<Vec<f64>>, JsValue> {
    sequence(value, label, "rows")?
        .iter()
        .enumerate()
        .map(|(index, row)| js_f64_seq(&row, &format!("{label}[{index}]")))
        .collect()
}

/// A matrix of optional numbers: an array of rows, each accepted by
/// [`js_nullable_f64_seq`].
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) when `value` or a row is not
/// an array or typed array, or a row holds an item that is neither a number
/// nor missing.
pub fn js_nullable_f64_matrix(
    value: &JsValue,
    label: &str,
) -> Result<Vec<Vec<Option<f64>>>, JsValue> {
    sequence(value, label, "rows")?
        .iter()
        .enumerate()
        .map(|(index, row)| js_nullable_f64_seq(&row, &format!("{label}[{index}]")))
        .collect()
}

/// Optional JSON text; `null` and `undefined` mean absent.
///
/// # Arguments
///
/// * `value` - The JavaScript argument.
/// * `label` - The camelCase argument name, used in the error message.
///
/// # Errors
///
/// As [`json_text`], for a present value.
pub fn opt_json_text(value: Option<&JsValue>, label: &str) -> Result<Option<String>, JsValue> {
    present(value).map(|v| json_text(v, label)).transpose()
}

/// The items of an array or typed-array argument.
fn sequence(value: &JsValue, label: &str, items: &str) -> Result<Array, JsValue> {
    if Array::is_array(value) || js_sys::ArrayBuffer::is_view(value) {
        return Ok(Array::from(value));
    }
    Err(invalid_type(
        label,
        &format!("expected an array of {items}, got {}", type_name(value)),
    ))
}

/// Whether every item of `array` is a finite `number`, checked in one call to
/// `Array.prototype.every` with `Number.isFinite` (which never coerces).
///
/// This is the fast path of [`js_f64_seq`] for plain arrays: when it holds,
/// the items are copied in bulk through a `Float64Array`, whose `ToNumber`
/// conversion is then the identity. Arrays with `NaN`, `±Infinity` or a
/// non-number item take the per-item path, which accepts the non-finite
/// numbers and names the first bad item.
fn all_finite_numbers(array: &Array) -> bool {
    thread_local! {
        static EVERY_FINITE: Option<(js_sys::Function, js_sys::Function)> = {
            let every = js_sys::Reflect::get(&Array::new(), &JsValue::from("every")).ok();
            let number = js_sys::Reflect::get(&js_sys::global(), &JsValue::from("Number")).ok();
            let is_finite =
                number.and_then(|n| js_sys::Reflect::get(&n, &JsValue::from("isFinite")).ok());
            match (every, is_finite) {
                (Some(every), Some(is_finite)) => Some((every.unchecked_into(), is_finite.unchecked_into())),
                _ => None,
            }
        };
    }
    EVERY_FINITE.with(|functions| {
        functions.as_ref().is_some_and(|(every, is_finite)| {
            every
                .call1(array, is_finite)
                .is_ok_and(|result| result.as_bool() == Some(true))
        })
    })
}

// Tags work across realms. Check the returned value as well, since a plain
// function can wrap a deferred operation without running its body.
pub(crate) fn call_sync(
    callback: &Function,
    name: &str,
    argument: Option<&JsValue>,
) -> Result<JsValue, JsValue> {
    let deferred = || invalid_type(name, "asynchronous and generator callbacks are unsupported");
    let key = js_sys::Symbol::to_string_tag();
    let tag = Reflect::get(callback, &key)?;
    if tag == "AsyncFunction" || tag == "GeneratorFunction" || tag == "AsyncGeneratorFunction" {
        return Err(deferred());
    }
    let value = match argument {
        Some(arg) => callback.call1(&JsValue::UNDEFINED, arg)?,
        None => callback.call0(&JsValue::UNDEFINED)?,
    };
    if !value.is_object() && !value.is_function() {
        return Ok(value);
    }
    if Reflect::get(&value, &"then".into())?.is_function() {
        // The synchronous error below is the caller's only failure channel.
        // Keep the rejection handler alive until any returned promise settles.
        thread_local! {
            static ON_REJECTION: Closure<dyn FnMut(JsValue)> = Closure::new(|_: JsValue| {});
        }
        ON_REJECTION.with(|handler| {
            drop(js_sys::Promise::resolve(&value).catch(handler));
        });
        return Err(deferred());
    }
    let tag = Reflect::get(&value, &key)?;
    if tag == "Generator" || tag == "AsyncGenerator" {
        return Err(deferred());
    }
    Ok(value)
}

fn type_name(value: &JsValue) -> String {
    value
        .js_typeof()
        .as_string()
        .unwrap_or_else(|| "unknown".to_string())
}

/// Validate and return a live wasm-bindgen handle identified by prototype.
///
/// Returns `Ok(None)` when `value` is not an instance of the cached prototype;
/// returns `Err` when a matching wrapper has already been freed (`__wbg_ptr == 0`).
pub(crate) fn wasm_handle_object<T: Into<JsValue>>(
    value: &JsValue,
    label: &str,
    cache: &'static std::thread::LocalKey<std::cell::OnceCell<js_sys::Object>>,
    sample: impl FnOnce() -> Result<T, JsValue>,
) -> Result<Option<js_sys::Object>, JsValue> {
    use wasm_bindgen::JsCast as _;

    let Some(obj) = value.dyn_ref::<js_sys::Object>() else {
        return Ok(None);
    };
    let is_cached = cache.with(|slot| slot.get().is_some());
    if !is_cached {
        let sample_val: JsValue = sample()?.into();
        let proto = js_sys::Object::get_prototype_of(&sample_val);
        if let Ok(free) = js_sys::Reflect::get(&sample_val, &JsValue::from_str("free"))
            && let Some(free_fn) = free.dyn_ref::<js_sys::Function>()
        {
            let _ = free_fn.call0(&sample_val);
        }
        cache.with(|slot| {
            let _ = slot.set(proto);
        });
    }
    let matches = cache.with(|slot| {
        slot.get().is_some_and(|proto| {
            // Walk the prototype chain so thin JS subclasses (e.g. test/worker wrappers) match too.
            let mut cur: JsValue = js_sys::Object::get_prototype_of(obj).into();
            for _ in 0..16 {
                if cur.is_null() || !cur.is_object() {
                    break;
                }
                if js_sys::Object::is(&cur, proto) {
                    return true;
                }
                cur = js_sys::Object::get_prototype_of(&cur).into();
            }
            false
        })
    });
    if !matches {
        return Ok(None);
    }
    let ptr = js_sys::Reflect::get(obj, &JsValue::from_str("__wbg_ptr"))
        .ok()
        .and_then(|v| v.as_f64());
    if ptr.is_none_or(|addr| addr == 0.0) {
        return Err(invalid_type(
            label,
            "expected a live handle (already freed)",
        ));
    }
    Ok(Some(obj.clone()))
}

/// Extract a string representation from a live wasm-bindgen handle identified by prototype.
///
/// Returns `Ok(None)` when `value` is not an instance of the cached prototype;
/// returns `Err` when a matching wrapper has already been freed (`__wbg_ptr == 0`).
pub(crate) fn wasm_handle_string<T: Into<JsValue>>(
    value: &JsValue,
    label: &str,
    cache: &'static std::thread::LocalKey<std::cell::OnceCell<js_sys::Object>>,
    sample: impl FnOnce() -> Result<T, JsValue>,
    method: &str,
) -> Result<Option<String>, JsValue> {
    use wasm_bindgen::JsCast as _;

    let Some(obj) = wasm_handle_object(value, label, cache, sample)? else {
        return Ok(None);
    };
    let func_val = js_sys::Reflect::get(&obj, &JsValue::from_str(method))?;
    let func = func_val
        .dyn_ref::<js_sys::Function>()
        .ok_or_else(|| invalid_type(label, &format!("missing `{method}()` method on handle")))?;
    let out = func.call0(&obj)?;
    js_string(&out, &format!("{label}.{method}()")).map(Some)
}

/// Match all own keys, including symbols and non-enumerable properties, against
/// a fixed list of distinct field names.
pub(crate) fn has_exact_fields(value: &JsValue, fields: &[&str]) -> Result<bool, JsValue> {
    let keys = js_sys::Reflect::own_keys(value)?;
    Ok(keys.length() as usize == fields.len()
        && fields.iter().all(|name| {
            let key = js_sys::JsString::from(*name);
            keys.includes(key.as_ref(), 0)
        }))
}

pub(crate) fn js_object_prop(obj: &js_sys::Object, prop: &str) -> Result<JsValue, JsValue> {
    js_sys::Reflect::get(obj, &JsValue::from_str(prop))
}

pub(crate) fn js_set_object_prop(obj: &Object, prop: &str, value: &JsValue) -> Result<(), JsValue> {
    use finstack_quant_core::Error;

    match js_sys::Reflect::set(obj, &JsValue::from(prop), value) {
        Ok(true) => Ok(()),
        Ok(false) => Err(super::to_js_err(Error::Internal(format!(
            "could not set JavaScript response property '{prop}'"
        )))),
        Err(error) => Err(super::to_js_err(Error::Internal(format!(
            "could not set JavaScript response property '{prop}': {error:?}"
        )))),
    }
}

pub(crate) fn is_plain_object(value: &JsValue) -> bool {
    let Some(object) = value.dyn_ref::<Object>() else {
        return false;
    };
    let proto = Object::get_prototype_of(object);
    proto.is_null() || proto == Object::get_prototype_of(&Object::new())
}

fn write_number(number: f64, path: &str, out: &mut String) -> Result<(), String> {
    if !number.is_finite() {
        return Err(format!("{path} is {number}, which JSON cannot represent"));
    }
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
        #[allow(clippy::cast_possible_truncation)]
        out.push_str(&(number as i64).to_string());
    } else {
        let json = serde_json::Number::from_f64(number)
            .ok_or_else(|| format!("{path} is not a finite number"))?;
        out.push_str(&json.to_string());
    }
    Ok(())
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum NonFinite {
    Reject,
    Table,
    Panel,
}

fn write_json(
    value: &JsValue,
    out: &mut String,
    path: &str,
    depth: usize,
    target_key: Option<&str>,
    preserve_neg_zero: bool,
    non_finite: NonFinite,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{path} nests deeper than {MAX_DEPTH} levels"));
    }
    if value.is_null() {
        out.push_str("null");
    } else if let Some(flag) = value.as_bool() {
        out.push_str(if flag { "true" } else { "false" });
    } else if let Some(number) = value.as_f64() {
        if non_finite == NonFinite::Panel && depth == 2 && !number.is_finite() {
            out.push_str("null");
        } else if non_finite == NonFinite::Table && depth == 5 && !number.is_finite() {
            let encoded = finstack_quant_core::wire::NonFiniteF64Wire::from(number);
            out.push_str(&serde_json::to_string(&encoded).map_err(|e| e.to_string())?);
        } else if preserve_neg_zero && number == 0.0 && number.is_sign_negative() {
            out.push_str("-0.0");
        } else {
            write_number(number, path, out)?;
        }
    } else if let Some(text) =
        exact_string(value).map_err(|problem| format!("{path}: {problem}"))?
    {
        out.push_str(&serde_json::to_string(&text).map_err(|e| e.to_string())?);
    } else if value.is_bigint() {
        return Err(format!(
            "{path} is a BigInt; pass a number, or a decimal string for a 64-bit seed"
        ));
    } else if Array::is_array(value)
        || (js_sys::ArrayBuffer::is_view(value) && value.dyn_ref::<js_sys::DataView>().is_none())
    {
        let items = Array::from(value);
        out.push('[');
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let item_path = format!("{path}[{index}]");
            if item.is_undefined() {
                return Err(format!(
                    "{item_path} is undefined (array holes are not JSON)"
                ));
            }
            write_json(
                &item,
                out,
                &item_path,
                depth + 1,
                None,
                preserve_neg_zero,
                match (non_finite, depth) {
                    (NonFinite::Table, 1 | 4) | (NonFinite::Panel, 1) => non_finite,
                    _ => NonFinite::Reject,
                },
            )?;
        }
        out.push(']');
    } else if is_plain_object(value) {
        let object = Object::from(value.clone());
        out.push('{');
        let mut first = true;
        for key in Object::keys(&object).iter() {
            let name = exact_string(&key)
                .map_err(|problem| format!("{path}: {problem}"))?
                .ok_or_else(|| format!("{path} has a non-string key"))?;
            let item = js_sys::Reflect::get(&object, &key)
                .map_err(|_| format!("{path}.{name} could not be read"))?;
            if item.is_undefined() {
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&serde_json::to_string(&name).map_err(|e| e.to_string())?);
            out.push(':');
            let child_preserve =
                preserve_neg_zero || (depth == 0 && target_key.is_some_and(|key| key == name));
            // Only panel values[i] and float table columns[i].data.values[j]
            // have an explicit wire representation for non-finite numbers.
            let child = match (non_finite, depth, name.as_str()) {
                (NonFinite::Panel, 0, "values") => NonFinite::Panel,
                (NonFinite::Table, 0, "columns") | (NonFinite::Table, 2, "data") => {
                    NonFinite::Table
                }
                (NonFinite::Table, 3, "values") => {
                    let kind = js_sys::Reflect::get(&object, &JsValue::from_str("type"))
                        .map_err(|_| format!("{path}.type could not be read"))?;
                    match kind.as_string().as_deref() {
                        Some("float64" | "nullable_float64") => NonFinite::Table,
                        _ => NonFinite::Reject,
                    }
                }
                _ => NonFinite::Reject,
            };
            write_json(
                &item,
                out,
                &format!("{path}.{name}"),
                depth + 1,
                None,
                child_preserve,
                child,
            )?;
        }
        out.push('}');
    } else {
        return Err(format!(
            "{path} is a {} that JSON cannot represent (expected a plain object, array, string, number, boolean or null)",
            type_name(value)
        ));
    }
    Ok(())
}
