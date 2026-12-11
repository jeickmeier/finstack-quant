//! Market data hierarchy for organizational grouping of market targets.
//!
//! Provides a tree structure where each node holds exact insertion-ordered child
//! entries, key-value metadata tags, and typed
//! [`MarketDataTarget`](crate::market_data::bumps::MarketDataTarget) associations
//! pointing into `MarketContext`'s flat storage.
//!
//! Hierarchies are authored as JSON (`{"roots": [{"name", "node"}]}` entry
//! arrays) and loaded through serde, which runs
//! [`MarketDataHierarchy::validate`](crate::market_data::hierarchy::MarketDataHierarchy::validate).
//!
//! # Example
//!
//! ```rust
//! use finstack_quant_core::market_data::hierarchy::MarketDataHierarchy;
//!
//! let hierarchy: MarketDataHierarchy = serde_json::from_str(
//!     r#"{"roots": [{"name": "Rates", "node": {"children": [
//!         {"name": "USD", "node": {"targets": [{"kind": "discount_curve", "id": "USD-OIS"}]}}
//!     ]}}]}"#,
//! )
//! .expect("valid hierarchy");
//! assert_eq!(hierarchy.roots().len(), 1);
//! ```

mod resolution;
mod tree;

pub use resolution::{
    HierarchyTarget, ResolutionMode, ResolvedTargetMatch, TagFilter, TagPredicate,
};
pub use tree::{HierarchyNode, HierarchyNodeEntry, MarketDataHierarchy};
pub(crate) use tree::{parse_contract_json, validate_segment, validate_tag_key};
