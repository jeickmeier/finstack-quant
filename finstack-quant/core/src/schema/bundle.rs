//! Self-contained validation bundles of generated schemas ([`bundle`]).
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use super::compact::{for_each_object, for_each_object_mut};
use crate::{Error, Result};

/// Inline every cross-document reference of a canonical schema into `$defs`.
///
/// The bundled view is for single-document consumers of the registered
/// corpus. It retains all constraints on the supported local references.
///
/// Each referenced document becomes one definition named after its file stem
/// in `PascalCase`, its own `$defs` are hoisted beside it, and its `$id`,
/// `$schema` and `examples` are dropped. A hoisted definition identical to one
/// already present is shared; any other name clash is settled by appending
/// `_` to the incoming name and rewriting the references to it. The root
/// keeps its `$id`, `$schema`, `examples` and its own definition names.
///
/// # Arguments
///
/// * `schema` - A canonical artifact as returned by
///   [`SchemaArtifact::generate`](super::SchemaArtifact::generate); must be a
///   JSON object.
/// * `resolve` - Maps an absolute `$id` (no fragment) to that document.
///   Every document reachable from `schema` must resolve.
///
/// # Errors
///
/// Returns [`Error::Internal`] if `schema` is not a JSON object, a reference
/// does not resolve or carries a fragment, or an inlined document uses a
/// local pointer other than `#` or `#/$defs/<name>`. A partial bundle is
/// never returned.
pub fn bundle(schema: &Value, resolve: &dyn Fn(&str) -> Option<Value>) -> Result<Value> {
    let mut bundled = schema.clone();
    let mut definitions: Map<String, Value> = match bundled.as_object_mut() {
        Some(root) => match root.remove("$defs") {
            Some(Value::Object(defs)) => defs,
            Some(_) => return Err(Error::Internal("schema $defs must be an object".into())),
            None => Map::new(),
        },
        None => {
            return Err(Error::Internal(
                "bundled schema must be a JSON object".to_string(),
            ));
        }
    };

    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut pending = BTreeSet::new();
    collect_external_refs(&bundled, &mut pending);
    for body in definitions.values() {
        collect_external_refs(body, &mut pending);
    }

    while let Some(id) = pending.pop_first() {
        if names.contains_key(&id) {
            continue;
        }
        if id.contains('#') {
            return Err(Error::Internal(format!(
                "cannot bundle a reference into a document fragment: {id}"
            )));
        }
        let Some(Value::Object(mut document)) = resolve(&id) else {
            return Err(Error::Internal(format!(
                "cannot bundle an unresolvable reference: {id}"
            )));
        };
        for key in ["$id", "$schema", "examples"] {
            document.remove(key);
        }
        let nested = match document.remove("$defs") {
            Some(Value::Object(defs)) => defs,
            Some(_) => {
                return Err(Error::Internal(format!("{id}: $defs must be an object")));
            }
            None => Map::new(),
        };

        let mut name = definition_name_for(&id);
        while definitions.contains_key(&name) || nested.contains_key(&name) {
            name.push('_');
        }
        let mut body = Value::Object(document);
        relocate_root_refs(&mut body, &name, &id)?;
        let mut nested: Vec<(String, Value)> = nested.into_iter().collect();
        for (_, value) in &mut nested {
            relocate_root_refs(value, &name, &id)?;
        }

        // A nested definition shares an existing one only when the two are
        // identical once this document's own renames are applied; otherwise
        // it takes a fresh name. Renaming one can unshare another that refers
        // to it, so repeat until no name moves.
        let mut renames: BTreeMap<String, String> = BTreeMap::new();
        loop {
            let mut moved = false;
            for (key, value) in &nested {
                let Some(existing) = definitions.get(key) else {
                    continue;
                };
                if renames.contains_key(key) {
                    continue;
                }
                let mut candidate = value.clone();
                rename_local_refs(&mut candidate, &renames);
                if *existing == candidate {
                    continue;
                }
                let mut fresh = format!("{key}_");
                while fresh == name
                    || definitions.contains_key(&fresh)
                    || nested.iter().any(|(other, _)| *other == fresh)
                    || renames.values().any(|taken| *taken == fresh)
                {
                    fresh.push('_');
                }
                renames.insert(key.clone(), fresh);
                moved = true;
            }
            if !moved {
                break;
            }
        }

        rename_local_refs(&mut body, &renames);
        collect_external_refs(&body, &mut pending);
        definitions.insert(name.clone(), body);
        names.insert(id, name);
        for (key, mut value) in nested {
            rename_local_refs(&mut value, &renames);
            collect_external_refs(&value, &mut pending);
            let key = renames.get(&key).cloned().unwrap_or(key);
            definitions.entry(key).or_insert(value);
        }
    }

    rewrite_refs(&mut bundled, &names);
    for body in definitions.values_mut() {
        rewrite_refs(body, &names);
    }
    if !definitions.is_empty()
        && let Some(root) = bundled.as_object_mut()
    {
        root.insert("$defs".to_string(), Value::Object(definitions));
    }
    Ok(bundled)
}

/// Point an inlined document's `#` self-references at its new definition, and
/// reject local pointers that hoisting would break.
fn relocate_root_refs(body: &mut Value, name: &str, id: &str) -> Result<()> {
    let mut unsupported = None;
    for_each_object(body, &mut |object| {
        if let Some(Value::String(target)) = object.get("$ref")
            && target.starts_with('#')
            && target != "#"
            && !target.starts_with("#/$defs/")
        {
            unsupported.get_or_insert_with(|| target.clone());
        }
    });
    if let Some(target) = unsupported {
        return Err(Error::Internal(format!(
            "cannot bundle {id}: unsupported local pointer {target}"
        )));
    }
    for_each_object_mut(body, &mut |object| {
        if object.get("$ref").is_some_and(|target| target == "#") {
            object.insert("$ref".to_string(), Value::String(format!("#/$defs/{name}")));
        }
    });
    Ok(())
}

/// Rewrite `#/$defs/<old>` references (and pointers below them) to the new names.
fn rename_local_refs(body: &mut Value, renames: &BTreeMap<String, String>) {
    if renames.is_empty() {
        return;
    }
    for_each_object_mut(body, &mut |object| {
        let Some(Value::String(target)) = object.get("$ref") else {
            return;
        };
        let Some(rest) = target.strip_prefix("#/$defs/") else {
            return;
        };
        let (key, tail) = rest
            .split_once('/')
            .map_or((rest, ""), |(key, tail)| (key, tail));
        if let Some(fresh) = renames.get(key) {
            let separator = if tail.is_empty() { "" } else { "/" };
            let local = format!("#/$defs/{fresh}{separator}{tail}");
            object.insert("$ref".to_string(), Value::String(local));
        }
    });
}

fn definition_name_for(id: &str) -> String {
    let stem = id
        .rsplit('/')
        .next()
        .unwrap_or(id)
        .trim_end_matches(".schema.json");
    let mut name = String::new();
    let mut capitalize = true;
    for character in stem.chars() {
        if character == '_' || character == '-' || character == '.' {
            capitalize = true;
        } else if capitalize {
            name.extend(character.to_uppercase());
            capitalize = false;
        } else {
            name.push(character);
        }
    }
    if name.is_empty() {
        "External".to_string()
    } else {
        name
    }
}

/// Collect every absolute `$ref` target in a document.
fn collect_external_refs(node: &Value, found: &mut BTreeSet<String>) {
    for_each_object(node, &mut |object| {
        if let Some(Value::String(target)) = object.get("$ref")
            && !target.starts_with('#')
        {
            found.insert(target.clone());
        }
    });
}

/// Rewrite absolute `$ref`s to local ones, given the id-to-name mapping.
fn rewrite_refs(node: &mut Value, names: &BTreeMap<String, String>) {
    for_each_object_mut(node, &mut |object| {
        if let Some(Value::String(target)) = object.get("$ref")
            && let Some(name) = names.get(target)
        {
            let local = format!("#/$defs/{name}");
            object.insert("$ref".to_string(), Value::String(local));
        }
    });
}
