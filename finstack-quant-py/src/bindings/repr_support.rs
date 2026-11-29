//! Uniform `__repr__` rendering for value-object wrappers.
//!
//! Most `Py*` value objects wrap a `Serialize` Rust type, so the fields worth
//! showing are exactly the fields the wire format already names. Rendering the
//! repr from that one source keeps every class's repr consistent — and keeps it
//! correct when a field is added, because there is no second list to update.
//!
//! Collections are summarised rather than expanded: a repr is an identification
//! aid, and a hundred-element vector in a notebook cell is noise. Use
//! `to_json()` or a DataFrame exit when the contents matter.

use serde_json::Value;

/// Maximum number of object fields rendered before the tail is elided.
const MAX_FIELDS: usize = 6;

/// Render a boolean as a Python literal.
pub(crate) fn py_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// Render an optional string for Python repr.
pub(crate) fn py_opt_str(value: Option<&str>) -> String {
    match value {
        Some(text) => format!("'{text}'"),
        None => "None".to_string(),
    }
}

/// Render an `Option<T: Debug-ish>` the Python way (`None` instead of `None`/`Some(..)`).
///
/// # Arguments
///
/// * `value` - Optional display value rendered with `Display`.
pub(crate) fn opt_repr<T: std::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(v) => v.to_string(),
        None => "None".to_string(),
    }
}

/// Render a Rust date as the Python `datetime.date(y, m, d)` literal.
///
/// # Arguments
///
/// * `date` - Calendar date to render.
pub(crate) fn date_repr(date: finstack_quant_core::dates::Date) -> String {
    format!(
        "datetime.date({}, {}, {})",
        date.year(),
        date.month() as u8,
        date.day()
    )
}

/// Render `Money` the way `Money.__repr__` does (`Money(100.0, 'USD')`).
///
/// # Arguments
///
/// * `value` - Amount to render; the currency code is single-quoted.
pub(crate) fn money_repr(value: finstack_quant_core::money::Money) -> String {
    format!("Money({}, '{}')", value.amount_decimal(), value.currency())
}

/// Render an `f64` the way Python's `repr(float)` does for integral values
/// (`1.0`, not `1`).
///
/// # Arguments
///
/// * `value` - Number to render.
pub(crate) fn float_repr(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// Render `Name(field=value, ...)` from a value's serde representation.
///
/// Falls back to `Name(...)` when the value does not serialize to a JSON
/// object, so a repr can never fail or panic.
pub(crate) fn repr_from_serde<T: serde::Serialize>(type_name: &str, value: &T) -> String {
    let Ok(Value::Object(map)) = serde_json::to_value(value) else {
        return format!("{type_name}(...)");
    };
    format!("{type_name}({})", render_fields(&map))
}

/// Render `Name(id=..., field=value, ...)`: as [`repr_from_serde`], with the
/// `id` field first when the value has one.
///
/// The wire form orders its fields by name, so on a wide value the `id` would
/// fall behind the field cap; it is what identifies an instrument or a spec.
pub(crate) fn repr_id_first_from_serde<T: serde::Serialize>(type_name: &str, value: &T) -> String {
    let Ok(Value::Object(mut map)) = serde_json::to_value(value) else {
        return format!("{type_name}(...)");
    };
    let Some(id) = map.remove("id") else {
        return format!("{type_name}({})", render_fields(&map));
    };
    let rest = render_capped(&map, MAX_FIELDS - 1);
    if rest.is_empty() {
        format!("{type_name}(id={})", render(&id))
    } else {
        format!("{type_name}(id={}, {rest})", render(&id))
    }
}

/// Render an externally tagged enum as its Python constructor call.
pub(crate) fn constructor_repr_from_serde<T: serde::Serialize>(
    type_name: &str,
    value: &T,
) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(tag)) => format!("{type_name}.{tag}()"),
        Ok(Value::Object(map)) => {
            let Some((tag, fields)) = map.iter().next().filter(|_| map.len() == 1) else {
                return format!("{type_name}(...)");
            };
            let fields = fields
                .as_object()
                .map_or_else(|| "...".to_string(), render_fields);
            format!("{type_name}.{tag}({fields})")
        }
        _ => format!("{type_name}(...)"),
    }
}

/// Render externally tagged enums using the same bounded field renderer.
pub(crate) fn enum_repr_from_serde<T: serde::Serialize>(type_name: &str, value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(variant)) => format!("{type_name}.{}", variant.to_ascii_uppercase()),
        Ok(Value::Object(map)) => {
            let Some((variant, payload)) = map.iter().next().filter(|_| map.len() == 1) else {
                return format!("{type_name}(...)");
            };
            let fields = match payload {
                Value::Object(fields) => render_fields(fields),
                other => render(other),
            };
            format!("{type_name}.{variant}({fields})")
        }
        _ => format!("{type_name}(...)"),
    }
}

fn render_fields(map: &serde_json::Map<String, Value>) -> String {
    render_capped(map, MAX_FIELDS)
}

/// Render the first `cap` fields, with `...` when more follow.
fn render_capped(map: &serde_json::Map<String, Value>, cap: usize) -> String {
    let mut parts: Vec<String> = map
        .iter()
        .take(cap)
        .map(|(k, v)| format!("{k}={}", render(v)))
        .collect();
    if map.len() > cap {
        parts.push("...".to_string());
    }
    parts.join(", ")
}

/// Render one field value, summarising anything unbounded.
fn render(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(b) => py_bool(*b).to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("{s:?}"),
        Value::Array(items) => format!("[<{} items>]", items.len()),
        Value::Object(fields) => format!("{{<{} fields>}}", fields.len()),
    }
}
