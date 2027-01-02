//! Plain-object JSON/JS serialization and non-finite value restoration.

use super::error::to_js_err;
use finstack_quant_core::wire::{NonFiniteFields, non_finite_f64};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen(module = "/src/utils/maps.mjs")]
extern "C" {
    #[wasm_bindgen(catch, js_name = plainMaps)]
    fn plain_maps(value: JsValue) -> Result<JsValue, JsValue>;
}

/// Serialize a value to a `JsValue` using JSON-compatible conventions.
///
/// The JSON-compatible serializer enforces safe integers and preserves
/// native floating-point values. Collect maps as entries before creating
/// plain objects with `Object.fromEntries`. Direct property assignment
/// invokes the inherited `__proto__` setter and can silently drop predicates.
///
/// # Arguments
///
/// * `value` - Rust data with string map keys. Nested arrays and structs
///   retain their shape. Each map key becomes an own data property.
///
/// Key order: JavaScript enumerates map keys that are canonical array indices
/// (decimal integer strings `"0"`..`"4294967294"`, e.g. position or entity ids
/// like `"10"`) in ascending numeric order before all other keys. Iteration
/// order of such a map can therefore differ from the Rust `IndexMap`
/// insertion order that Python dicts preserve; keyed lookup is unaffected.
/// The object is not byte-identical to the Rust wire JSON either: integral
/// floats print as `1`, not `1.0`, under `JSON.stringify`.
///
/// # Errors
///
/// Returns a structured `JsValue` error if serialization fails.
pub fn to_js_value<T: serde::Serialize>(value: &T) -> Result<JsValue, JsValue> {
    let serializer =
        serde_wasm_bindgen::Serializer::json_compatible().serialize_maps_as_objects(false);
    let entries = value.serialize(&serializer).map_err(to_js_err)?;
    plain_maps(entries)
        .map_err(|error| to_js_err(String::from(js_sys::Error::from(error).message())))
}

/// Serialize JSON-safe results with arbitrary map keys as own data properties.
///
/// The default object serializer assigns through inherited setters and drops
/// `__proto__`. JSON.parse defines every key, including nested dictionary keys.
///
/// # Arguments
///
/// * `value` - A validated wire result with finite numbers or explicit wire
///   sentinels and integers in the JavaScript safe range.
pub(crate) fn keyed_result(value: &impl serde::Serialize) -> Result<JsValue, JsValue> {
    let json = serde_json::to_string(value).map_err(to_js_err)?;
    js_sys::JSON::parse(&json)
}

/// Serialize a validated table while keeping nonfinite float64 results numeric.
///
/// # Arguments
///
/// * `table` - Typed table whose float64 columns may contain intentional
///   unavailable or zero-risk values; string columns retain their exact text.
///
/// # Errors
///
/// Returns a structured JavaScript error for invalid shape or failed property access.
pub(crate) fn to_js_table_numeric(
    table: &finstack_quant_core::table::TableEnvelope,
) -> Result<JsValue, JsValue> {
    use finstack_quant_core::table::TableColumnData;

    table.validate().map_err(to_js_err)?;
    // The JSON-compatible serializer checks i64 and usize against the
    // JavaScript safe-integer range before converting. Never cast table
    // cells to f64 or enable BigInt for this native boundary.
    let js = to_js_value(table)?;
    let columns = js_sys::Reflect::get(&js, &JsValue::from_str("columns"))?;
    let columns = js_sys::Array::from(&columns);
    for (index, column) in table.get_columns().iter().enumerate() {
        // The wire adapter already emits native numbers and null for ordinary
        // cells. Only columns containing a string sentinel need replacement.
        let host_values = match &column.data {
            TableColumnData::Float64(values) if values.iter().any(|x| !x.is_finite()) => {
                to_js_value(values)?
            }
            TableColumnData::NullableFloat64(values)
                if values.iter().flatten().any(|x| !x.is_finite()) =>
            {
                to_js_value(values)?
            }
            _ => continue,
        };
        let host_column = columns.get(
            u32::try_from(index)
                .map_err(|_| to_js_err("table index exceeds the JS array limit"))?,
        );
        let data = js_sys::Reflect::get(&host_column, &JsValue::from_str("data"))?;
        js_sys::Reflect::set(&data, &JsValue::from_str("values"), &host_values)?;
    }
    Ok(js)
}

/// Serialize a result whose Rust type names its non-finite fields, returning
/// those fields as JavaScript numbers.
///
/// The fields listed by [`NonFiniteFields`] serialize through
/// `core::wire::non_finite_f64`, which writes `±∞`/`NaN` as sentinel strings
/// so JSON can round-trip them. JavaScript numbers hold those values natively,
/// so the sentinels are decoded back into numbers here.
///
/// # Errors
///
/// Returns a structured `JsValue` error if serialization or property access
/// fails.
pub(crate) fn to_js_value_numeric<T: serde::Serialize + NonFiniteFields>(
    value: &T,
) -> Result<JsValue, JsValue> {
    let js = to_js_value(value)?;
    restore_non_finite::<T>(&js)?;
    Ok(js)
}

/// Serialize a slice of results as a JavaScript array, returning each row's
/// non-finite fields as numbers (see [`to_js_value_numeric`]).
///
/// # Errors
///
/// Returns a structured `JsValue` error if serialization or property access
/// fails.
pub(crate) fn to_js_rows_numeric<T: serde::Serialize + NonFiniteFields>(
    rows: &[T],
) -> Result<JsValue, JsValue> {
    let js = to_js_value(&rows)?;
    restore_non_finite_rows::<T>(&js)?;
    Ok(js)
}

/// Decode the sentinel strings in each element of an already serialized
/// array of `T` rows (for a result that nests `T` rows under one key).
///
/// # Errors
///
/// Returns the `Reflect` failure if a property cannot be read or written.
pub(crate) fn restore_non_finite_rows<T: NonFiniteFields>(rows: &JsValue) -> Result<(), JsValue> {
    let rows = js_sys::Array::from(rows);
    for row in rows.iter() {
        restore_non_finite::<T>(&row)?;
    }
    Ok(())
}

/// Replace each `T::NON_FINITE_FIELDS` sentinel string on `object` with the
/// number it encodes, using the Rust-owned sentinel vocabulary.
fn restore_non_finite<T: NonFiniteFields>(object: &JsValue) -> Result<(), JsValue> {
    for &field in T::NON_FINITE_FIELDS {
        let key = JsValue::from_str(field);
        let value = js_sys::Reflect::get(object, &key)?;
        if let Some(number) = value
            .as_string()
            .and_then(|text| non_finite_f64::parse_sentinel(&text))
        {
            js_sys::Reflect::set(object, &key, &JsValue::from_f64(number))?;
        }
    }
    Ok(())
}

/// Decode the `T::NON_FINITE_FIELDS` sentinels of the `T` object nested under
/// `key` on an already serialized result.
///
/// # Errors
///
/// Returns the `Reflect` failure if a property cannot be read or written.
pub(crate) fn restore_non_finite_at<T: NonFiniteFields>(
    object: &JsValue,
    key: &str,
) -> Result<(), JsValue> {
    restore_non_finite::<T>(&js_sys::Reflect::get(object, &JsValue::from_str(key))?)
}

/// Decode the sentinel strings among the values of the map stored under
/// `key` on an already serialized object (a map whose values use
/// `core::wire::non_finite_f64`, such as optimization constraint slacks).
///
/// # Errors
///
/// Returns the `Reflect` failure if a property cannot be read or written.
pub(crate) fn restore_non_finite_map(object: &JsValue, key: &str) -> Result<(), JsValue> {
    let map = js_sys::Reflect::get(object, &JsValue::from_str(key))?;
    if !map.is_object() {
        return Ok(());
    }
    for entry in js_sys::Object::keys(&js_sys::Object::from(map.clone())).iter() {
        let value = js_sys::Reflect::get(&map, &entry)?;
        if let Some(number) = value
            .as_string()
            .and_then(|text| non_finite_f64::parse_sentinel(&text))
        {
            js_sys::Reflect::set(&map, &entry, &JsValue::from_f64(number))?;
        }
    }
    Ok(())
}

/// The inverse of [`to_js_value_numeric`] for a result passed back in: a
/// shallow copy of `object` whose `T::NON_FINITE_FIELDS`, and the values of
/// each map named in `maps`, carry non-finite numbers as the Rust-owned
/// sentinel strings, so the copy serializes to JSON the Rust type reads.
///
/// A non-object `object` (JSON text) is returned unchanged.
///
/// # Errors
///
/// Returns the `Reflect` failure if a property cannot be read or written.
pub(crate) fn encode_non_finite<T: NonFiniteFields>(
    object: &JsValue,
    maps: &[&str],
) -> Result<JsValue, JsValue> {
    fn sentinel(value: &JsValue) -> Result<Option<JsValue>, JsValue> {
        #[derive(serde::Serialize)]
        struct Wire(#[serde(with = "finstack_quant_core::wire::non_finite_f64")] f64);
        match value.as_f64() {
            Some(number) if !number.is_finite() => to_js_value(&Wire(number)).map(Some),
            _ => Ok(None),
        }
    }
    fn shallow_copy(value: &JsValue) -> Result<JsValue, JsValue> {
        let entries = js_sys::Object::entries(&js_sys::Object::from(value.clone()));
        js_sys::Object::from_entries(&entries).map(JsValue::from)
    }

    if !object.is_object() || js_sys::Array::is_array(object) {
        return Ok(object.clone());
    }
    let copy = shallow_copy(object)?;
    for &field in T::NON_FINITE_FIELDS {
        let key = JsValue::from_str(field);
        if let Some(text) = sentinel(&js_sys::Reflect::get(&copy, &key)?)? {
            js_sys::Reflect::set(&copy, &key, &text)?;
        }
    }
    for &field in maps {
        let key = JsValue::from_str(field);
        let map = js_sys::Reflect::get(&copy, &key)?;
        if !map.is_object() {
            continue;
        }
        let map = shallow_copy(&map)?;
        for entry in js_sys::Object::keys(&js_sys::Object::from(map.clone())).iter() {
            if let Some(text) = sentinel(&js_sys::Reflect::get(&map, &entry)?)? {
                js_sys::Reflect::set(&map, &entry, &text)?;
            }
        }
        js_sys::Reflect::set(&copy, &key, &map)?;
    }
    Ok(copy)
}
