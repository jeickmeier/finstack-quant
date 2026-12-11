//! Test fixture that assembles `MarketDataHierarchy` JSON from `/`-separated
//! paths and loads it through serde, the hierarchy's only construction path.
//!
//! Shared by the core market-data and e2e test binaries and the context-bump
//! bench through `#[path]`.

use finstack_quant_core::Error;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::hierarchy::MarketDataHierarchy;
use serde_json::{Map, Value, json};

/// Hierarchy JSON under construction; `add_node` selects the node that
/// following `tag` / `targets` calls write to.
#[derive(Default)]
pub struct HierarchyJson {
    roots: Vec<Value>,
    current: Vec<String>,
}

impl HierarchyJson {
    /// Create the node at `path` (creating missing ancestors in order) and select it.
    pub fn add_node(mut self, path: &str) -> Self {
        self.current = path.split('/').map(str::to_owned).collect();
        self.node_mut();
        self
    }

    /// Set tag `key` to `value` on the selected node.
    pub fn tag(mut self, key: &str, value: &str) -> Self {
        let tags = self.node_mut().entry("tags").or_insert_with(|| json!({}));
        tags[key] = json!(value);
        self
    }

    /// Append `targets` to the selected node in order.
    pub fn targets<I: IntoIterator<Item = MarketDataTarget>>(mut self, targets: I) -> Self {
        let list = self
            .node_mut()
            .entry("targets")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("targets array");
        for target in targets {
            list.push(serde_json::to_value(target).expect("serializable target"));
        }
        self
    }

    /// Deserialize the assembled JSON, running the hierarchy's structural
    /// validation; serde errors surface as [`Error::Validation`].
    pub fn build(self) -> finstack_quant_core::Result<MarketDataHierarchy> {
        serde_json::from_value(json!({ "roots": self.roots }))
            .map_err(|err| Error::Validation(err.to_string()))
    }

    fn node_mut(&mut self) -> &mut Map<String, Value> {
        let Self { roots, current } = self;
        let (first, rest) = current.split_first().expect("add_node before tag/targets");
        let mut node = entry_node(roots, first);
        for segment in rest {
            let children = node
                .entry("children")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .expect("children array");
            node = entry_node(children, segment);
        }
        node
    }
}

fn entry_node<'a>(entries: &'a mut Vec<Value>, name: &str) -> &'a mut Map<String, Value> {
    let index = match entries.iter().position(|entry| entry["name"] == name) {
        Some(index) => index,
        None => {
            entries.push(json!({ "name": name, "node": {} }));
            entries.len() - 1
        }
    };
    entries[index]["node"].as_object_mut().expect("node object")
}
