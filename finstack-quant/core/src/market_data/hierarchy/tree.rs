//! Core [`MarketDataHierarchy`] tree types and path validation.

use crate::contract::{LoadLimits, deserialize_json_value, parse_json_value};
use crate::market_data::bumps::MarketDataTarget;
use crate::{FxHashMap, FxHashSet};
use indexmap::IndexMap;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

// Rust's str::trim uses Unicode White_Space. ECMAScript \s includes U+FEFF
// and excludes U+0085. Spell out the ranges for identical schema semantics.
const WHITE_SPACE: &str =
    r"\u0009-\u000D\u0020\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000";

/// Require a non-whitespace character in a tag key.
pub(super) fn tag_pattern() -> String {
    format!("[^{WHITE_SPACE}]")
}

/// Require a non-whitespace character and exclude slashes throughout the segment.
pub(super) fn segment_pattern() -> String {
    format!("^[{WHITE_SPACE}]*[^/{WHITE_SPACE}][^/]*$")
}

/// Validate a single hierarchy path segment, preserving non-blank surrounding whitespace.
pub(crate) fn validate_segment(segment: &str) -> crate::Result<()> {
    if segment.trim().is_empty() {
        return Err(crate::Error::Validation(
            "Hierarchy node names must not be empty or whitespace-only".to_string(),
        ));
    }
    if segment.contains('/') {
        return Err(crate::Error::Validation(format!(
            "Hierarchy node name '{segment}' must not contain '/'"
        )));
    }
    Ok(())
}

/// Validate a node tag key.
pub(crate) fn validate_tag_key(key: &str) -> crate::Result<()> {
    if key.trim().is_empty() {
        return Err(crate::Error::Validation(
            "Hierarchy tag keys must not be empty or whitespace-only".to_string(),
        ));
    }
    Ok(())
}

/// Parse a strict UTF-8 contract JSON document with duplicate-key and container-depth checks.
pub(crate) fn parse_contract_json<T: serde::de::DeserializeOwned>(json: &str) -> crate::Result<T> {
    let limits = LoadLimits::default();
    let value = parse_json_value(json.as_bytes(), &limits)
        .map_err(|err| crate::Error::Validation(err.to_string()))?;
    deserialize_json_value(value, &limits).map_err(|err| crate::Error::Validation(err.to_string()))
}

fn deserialize_unique_tags<'de, D>(deserializer: D) -> Result<IndexMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct UniqueTagsVisitor;

    impl<'de> Visitor<'de> for UniqueTagsVisitor {
        type Value = IndexMap<String, String>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map of unique tag keys to string values")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut tags = IndexMap::new();
            while let Some((key, value)) = map.next_entry::<String, String>()? {
                validate_tag_key(&key).map_err(serde::de::Error::custom)?;
                if tags.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!(
                        "Duplicate hierarchy tag key '{key}'"
                    )));
                }
                tags.insert(key, value);
            }
            Ok(tags)
        }
    }

    deserializer.deserialize_map(UniqueTagsVisitor)
}

/// Named child or root entry preserving authored sequence order at a hierarchy level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HierarchyNodeEntry {
    /// Exact node segment name at this hierarchy level.
    #[schemars(regex(pattern = segment_pattern()))]
    pub name: String,
    /// Node metadata tags, child entries, and typed market-data associations.
    pub node: HierarchyNode,
}

/// A single node within [`MarketDataHierarchy`].
///
/// Nodes can contain tags (key-value pairs for filtering), ordered child entries,
/// and typed [`MarketDataTarget`] associations.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HierarchyNode {
    /// Metadata tags for tag-filter selection.
    #[serde(
        default,
        skip_serializing_if = "IndexMap::is_empty",
        deserialize_with = "deserialize_unique_tags"
    )]
    #[schemars(extend("propertyNames" = { "type": "string", "pattern": tag_pattern() }))]
    pub(super) tags: IndexMap<String, String>,
    /// Ordered child entries at this level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) children: Vec<HierarchyNodeEntry>,
    /// Typed market-data targets stored directly at this node in authored order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true))]
    pub(super) targets: Vec<MarketDataTarget>,
}

impl HierarchyNode {
    /// Tags attached to this node (key-value metadata).
    #[must_use]
    pub fn tags(&self) -> &IndexMap<String, String> {
        &self.tags
    }

    /// Ordered child entries directly under this node.
    #[must_use]
    pub fn children(&self) -> &[HierarchyNodeEntry] {
        &self.children
    }

    /// Look up a direct child node by its exact segment name.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact child segment name at this node.
    #[must_use]
    pub fn child(&self, name: &str) -> Option<&HierarchyNode> {
        self.children
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| &entry.node)
    }

    /// Typed market-data targets associated directly with this node.
    #[must_use]
    pub fn targets(&self) -> &[MarketDataTarget] {
        &self.targets
    }
}

/// Top-level market-data hierarchy containing ordered root entries.
///
/// Each root represents a major organizational branch (such as `"Rates"`,
/// `"Credit"`, `"FX"`, `"Equity"`, or `"Volatility"`). Roots and child levels
/// use explicit name/node entry arrays so numeric-looking names retain their
/// authored sequence across Rust, Python, and JavaScript.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarketDataHierarchy {
    /// Top-level ordered `(name, node)` entries.
    pub(crate) roots: Vec<HierarchyNodeEntry>,
}

/// Deserialize through the raw entry-array shape, then validate the whole tree.
impl<'de> Deserialize<'de> for MarketDataHierarchy {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            roots: Vec<HierarchyNodeEntry>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let hierarchy = MarketDataHierarchy { roots: raw.roots };
        hierarchy.validate().map_err(serde::de::Error::custom)?;
        Ok(hierarchy)
    }
}

impl MarketDataHierarchy {
    /// Ordered root entries at the top level of the hierarchy.
    #[must_use]
    pub fn roots(&self) -> &[HierarchyNodeEntry] {
        &self.roots
    }

    /// Look up a node by exact segment path. Returns `None` if any segment is missing.
    ///
    /// # Arguments
    ///
    /// * `path` - Ordered path segments from root to target node.
    #[must_use]
    pub fn get_node(&self, path: &[String]) -> Option<&HierarchyNode> {
        let mut path_iter = path.iter();
        let root_name = path_iter.next()?;
        let mut current = self
            .roots
            .iter()
            .find(|entry| entry.name == *root_name)
            .map(|entry| &entry.node)?;
        for segment in path_iter {
            current = current.child(segment)?;
        }
        Some(current)
    }

    /// Validate structural hierarchy invariants; run by deserialization.
    ///
    /// A valid hierarchy has non-blank node names without `'/'`, unique sibling
    /// names at every level, non-blank tag keys, valid [`MarketDataTarget`]
    /// identifiers, and at most one occurrence of each exact typed
    /// [`MarketDataTarget`] across the entire tree.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid segments, duplicate root or sibling names,
    /// blank tag keys, invalid targets, or duplicate exact [`MarketDataTarget`]
    /// entries.
    pub fn validate(&self) -> crate::Result<()> {
        fn visit(
            entry: &HierarchyNodeEntry,
            path: &mut Vec<String>,
            seen_targets: &mut FxHashMap<MarketDataTarget, String>,
        ) -> crate::Result<()> {
            validate_segment(&entry.name)?;
            path.push(entry.name.clone());
            let current_path = path.join("/");

            for key in entry.node.tags().keys() {
                validate_tag_key(key)?;
            }

            for target in entry.node.targets() {
                target.validate()?;
                if let Some(existing_path) =
                    seen_targets.insert(target.clone(), current_path.clone())
                {
                    return Err(crate::Error::Validation(format!(
                        "MarketDataTarget '{}:{}' appears in multiple hierarchy locations: {}, {}",
                        target.kind_name(),
                        target.id().as_str(),
                        existing_path,
                        current_path
                    )));
                }
            }

            let mut sibling_names = FxHashSet::default();
            for child in entry.node.children() {
                validate_segment(&child.name)?;
                if !sibling_names.insert(child.name.as_str()) {
                    return Err(crate::Error::Validation(format!(
                        "Duplicate child hierarchy node '{}' under '{}'",
                        child.name, current_path
                    )));
                }
            }

            for child in entry.node.children() {
                visit(child, path, seen_targets)?;
            }

            path.pop();
            Ok(())
        }

        let mut root_names = FxHashSet::default();
        for root in &self.roots {
            validate_segment(&root.name)?;
            if !root_names.insert(root.name.as_str()) {
                return Err(crate::Error::Validation(format!(
                    "Duplicate root hierarchy node '{}'",
                    root.name
                )));
            }
        }

        let mut seen_targets = FxHashMap::default();
        let mut path = Vec::new();
        for root in &self.roots {
            visit(root, &mut path, &mut seen_targets)?;
        }
        Ok(())
    }
}
