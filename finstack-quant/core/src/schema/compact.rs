//! Schema-position traversal shared by the compact and bundled views.
use crate::{Error, Result};
use serde_json::{Map, Value};

const VIEW: &str = "x-finstack-view";
const SOURCE: &str = "x-finstack-canonical-id";

// Visit only Draft 2020-12 schema locations. In particular, literal values,
// extension payloads and schema-map member names have no keyword semantics.
macro_rules! schema_visitor {
    ($name:ident, $iter:ident, $values:ident, $($mut:tt)?) => {
        pub(super) fn $name(value: &$($mut)? Value, visit: &mut impl FnMut(&$($mut)? Map<String,Value>)) {
            let Value::Object(object) = value else { return };
            visit(object);
            for (keyword, child) in object.$iter() {
                match keyword.as_str() {
                    "properties" | "patternProperties" | "dependentSchemas" | "$defs" => {
                        if let Value::Object(map) = child {
                            for sub in map.$values() { $name(sub, visit); }
                        }
                    }
                    "prefixItems" | "allOf" | "anyOf" | "oneOf" => {
                        if let Value::Array(items) = child {
                            for sub in items { $name(sub, visit); }
                        }
                    }
                    "if" | "then" | "else" | "items" | "additionalProperties" | "contains"
                    | "contentSchema" | "not" | "propertyNames" | "unevaluatedProperties"
                    | "unevaluatedItems" => $name(child, visit),
                    _ => {}
                }
            }
        }
    };
}
schema_visitor!(for_each_object, iter, values,);
schema_visitor!(for_each_object_mut, iter_mut, values_mut, mut);

pub(super) fn check_source(schema: &Value) -> Result<()> {
    let mut invalid = false;
    for_each_object(schema, &mut |object| {
        invalid |= object.contains_key(VIEW)
            || object.contains_key(SOURCE)
            || object
                .get("$schema")
                .is_some_and(|v| v != super::JSON_SCHEMA_DIALECT)
            || object.get("$vocabulary").is_some_and(|v| {
                v.as_object().is_none_or(|map| {
                    map.iter().any(|(key, required)| {
                        !required.is_boolean()
                            || (required == true
                                && !matches!(
                                    key.strip_prefix(
                                        "https://json-schema.org/draft/2020-12/vocab/"
                                    ),
                                    Some(
                                        "core"
                                            | "applicator"
                                            | "unevaluated"
                                            | "validation"
                                            | "meta-data"
                                            | "format-annotation"
                                            | "content"
                                    )
                                ))
                    })
                })
            });
    });
    if invalid {
        return Err(Error::Validation(
            "schema view, unsupported dialect or required vocabulary".into(),
        ));
    }
    Ok(())
}

/// Create a labelled authoring view with descriptions of at most 240 Unicode scalars.
///
/// All assertions and references retain their canonical positions. Validate
/// against the original registered document, never the view.
///
/// # Arguments
///
/// * `schema` - Untagged canonical schema object with an absolute resource ID.
pub fn compact_schema(schema: &Value) -> Result<Value> {
    check_source(schema)?;
    let id = schema
        .get("$id")
        .and_then(Value::as_str)
        .filter(|id| jsonschema::Uri::parse(*id).is_ok_and(|uri| uri.fragment().is_none()))
        .ok_or_else(|| Error::Validation("compact view requires a canonical schema ID".into()))?;
    let mut view = schema.clone();
    for_each_object_mut(&mut view, &mut |node| {
        if let Some(Value::String(text)) = node.get_mut("description")
            && text.chars().nth(240).is_some()
        {
            *text = text.chars().take(239).chain(['…']).collect();
        }
    });
    view[VIEW] = "compact-v1".into();
    view[SOURCE] = id.into();
    Ok(view)
}
