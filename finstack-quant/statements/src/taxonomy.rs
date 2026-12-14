//! Standard line-item taxonomy.
//!
//! A taxonomy names the standard line items of one statement layout
//! (`revenue`, `cogs`, `ebitda`, `total_debt`, ...). Each item states which
//! statement it belongs to, whether it is a flow or a balance, the labels a
//! borrower commonly reports it under, and, where the item is an accounting
//! identity over other items, the formula that derives it.
//!
//! The bundled `fin.*` metrics read taxonomy items as their inputs. A
//! [`ModelBuilder`](crate::builder::ModelBuilder) that holds a taxonomy adds
//! every derivable item the model does not define, so a model with revenue,
//! costs and D&A gets `ebitda` without defining it.
//!
//! Variants (`corporate`, later `banking`, `real_estate`, ...) are separate
//! documents. An item id means the same thing in every variant that has it.
//!
//! # Example
//!
//! ```
//! use finstack_quant_statements::taxonomy::{ItemKind, Taxonomy};
//!
//! # fn main() -> finstack_quant_statements::Result<()> {
//! let taxonomy = Taxonomy::load("corporate")?;
//! let ebitda = taxonomy.get_item("ebitda").expect("standard item");
//! assert_eq!(ebitda.kind, ItemKind::Flow);
//! assert_eq!(
//!     ebitda.derivation.as_deref(),
//!     Some("ebit + depreciation_amortization")
//! );
//! # Ok(())
//! # }
//! ```

use crate::error::{Error, Result};
use crate::types::RollupMethod;
use finstack_quant_core::wire::SchemaVersion;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

/// Bundled taxonomy documents, by variant id.
const BUILTIN: &[(&str, &str)] = &[("corporate", include_str!("../data/taxonomy/corporate.json"))];

/// One statement layout: its standard line items.
///
/// Load a bundled variant with [`Taxonomy::load`] or a firm's own document
/// with [`Taxonomy::from_json_str`]; both validate the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Taxonomy {
    /// Variant identifier (for example `"corporate"`).
    pub id: String,

    /// Required schema version. Only numeric `1` is accepted.
    pub schema_version: SchemaVersion,

    /// Standard line items, in statement order.
    pub items: Vec<TaxonomyItem>,
}

/// One standard line item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaxonomyItem {
    /// Node identifier the item has in a model. Unqualified: it has no
    /// namespace prefix.
    pub id: String,

    /// Human-readable name.
    pub name: String,

    /// Statement the item is reported on.
    pub statement: Statement,

    /// Whether the item is a flow over the period or a balance at its end.
    pub kind: ItemKind,

    /// Sign the item normally carries.
    pub normal_sign: NormalSign,

    /// What the item measures, including its sign convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Labels a borrower commonly reports the item under. Compared after
    /// [`fold_label`], so case and punctuation do not matter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,

    /// Statements DSL formula over other items of the same taxonomy that
    /// equals this item by accounting identity. Absent when the item has no
    /// exact identity; an approximation is never a derivation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derivation: Option<String>,
}

/// Statement a line item is reported on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Statement {
    /// Income statement.
    Income,
    /// Balance sheet.
    Balance,
    /// Cash flow statement.
    CashFlow,
    /// Scheduled debt service, normally taken from the capital structure.
    DebtService,
}

/// Whether a line item accumulates over a period or is a level at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A flow over the period, such as revenue. Rolls up by summing.
    Flow,
    /// A balance at the period end, such as cash. Rolls up to the last
    /// period's balance.
    Stock,
}

impl ItemKind {
    /// How an item of this kind rolls up to a coarser reporting frequency.
    pub fn rollup(self) -> RollupMethod {
        match self {
            Self::Flow => RollupMethod::Sum,
            Self::Stock => RollupMethod::PeriodEnd,
        }
    }
}

/// Sign a line item normally carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NormalSign {
    /// Normally positive (revenue, a cost stated as a charge, an asset).
    Positive,
    /// Legitimately positive or negative (a profit subtotal, a net flow).
    Either,
}

/// Fold a source label for comparison with taxonomy aliases and with other
/// source labels.
///
/// Drops footnote marks, lowercases the label, turns every character that is
/// not a letter or a digit into a space, and collapses runs of spaces.
/// `"Rev."`, `"REV"` and `" rev "` all fold to `"rev"`; `"D&A"` folds to
/// `"d a"`; `"Revenue (1)"`, `"Revenue¹"` and `"Revenue [a]"` fold to
/// `"revenue"`.
///
/// A footnote mark is a superscript digit, a `<sup>` element, or a trailing
/// `(n)`, `[n]` or `[^n]` where `n` is one or two digits or one letter. A
/// label that is nothing but such a mark keeps it.
///
/// # Arguments
///
/// * `label` - A line-item label as a borrower or an alias list writes it.
pub fn fold_label(label: &str) -> String {
    let lowered: String = without_footnote_marks(label)
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    lowered.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `label` without its footnote marks, as [`fold_label`] defines them.
fn without_footnote_marks(label: &str) -> String {
    const SUPERSCRIPTS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut text: String = label
        .chars()
        .filter(|c| !SUPERSCRIPTS.contains(c))
        .collect();
    while let Some(start) = text.find("<sup>") {
        let Some(length) = text[start..].find("</sup>") else {
            break;
        };
        text.replace_range(start..start + length + "</sup>".len(), "");
    }
    loop {
        let trimmed = text.trim_end();
        let mark = [('(', ')'), ('[', ']')]
            .into_iter()
            .find_map(|(open, close)| {
                let body = trimmed.strip_suffix(close)?;
                let start = body.rfind(open)?;
                let inner = body[start + 1..].trim_start_matches('^');
                let is_mark = match inner.len() {
                    1 => inner.chars().all(|c| c.is_ascii_alphanumeric()),
                    2 => inner.chars().all(|c| c.is_ascii_digit()),
                    _ => false,
                };
                (is_mark && !body[..start].trim().is_empty()).then_some(start)
            });
        match mark {
            Some(start) => text.truncate(start),
            None => return text,
        }
    }
}

impl Taxonomy {
    /// Variant ids of the bundled taxonomies.
    pub fn builtin_ids() -> impl Iterator<Item = &'static str> {
        BUILTIN.iter().map(|(id, _)| *id)
    }

    /// Load a bundled taxonomy variant.
    ///
    /// Bundled documents are embedded at compile time, so this needs no
    /// file at runtime and works in packaged and WASM builds.
    ///
    /// # Arguments
    ///
    /// * `id` - Variant identifier, one of [`Taxonomy::builtin_ids`] (for
    ///   example `"corporate"`). Matched exactly.
    ///
    /// # Errors
    ///
    /// Returns a registry-not-found error naming the bundled variants when
    /// `id` is not one of them, and a registry error if the embedded
    /// document fails validation.
    pub fn load(id: &str) -> Result<Self> {
        let Some((_, json)) = BUILTIN.iter().find(|(builtin, _)| *builtin == id) else {
            return Err(Error::registry_not_found(format!(
                "Taxonomy not found: '{id}'. Bundled taxonomies: {}",
                Self::builtin_ids().collect::<Vec<_>>().join(", ")
            )));
        };
        Self::from_json_str(json)
    }

    /// Parse and validate a taxonomy document.
    ///
    /// # Arguments
    ///
    /// * `json` - One taxonomy document: an object with `id`,
    ///   `schema_version` (numeric `1`) and `items`. Unknown fields are
    ///   rejected.
    ///
    /// # Errors
    ///
    /// Returns a JSON decode error for a malformed document and the
    /// [`Taxonomy::validate`] error for an inconsistent one.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let taxonomy: Self = serde_json::from_str(json)?;
        taxonomy.validate()?;
        Ok(taxonomy)
    }

    /// The taxonomy with a firm's extra aliases added to its items.
    ///
    /// Aliases feed [`Taxonomy::suggest`], so the labels one borrower's
    /// confirmed mapping used can be proposed for the next borrower. The
    /// variant id, the items and their derivations do not change, so the
    /// result stands in for the original wherever a mapping names it.
    ///
    /// # Arguments
    ///
    /// * `aliases` - Item id to the labels to add, as a borrower writes
    ///   them. A label the item already has, after [`fold_label`], is
    ///   skipped, so adding the same aliases twice changes nothing.
    ///
    /// # Errors
    ///
    /// Returns a registry error when an id is not an item of this taxonomy,
    /// a label is blank, or a label folds to an alias of another item.
    pub fn with_aliases(mut self, aliases: &IndexMap<String, Vec<String>>) -> Result<Self> {
        for (item_id, labels) in aliases {
            let Some(index) = self.items.iter().position(|item| item.id == *item_id) else {
                return Err(Error::registry(format!(
                    "Taxonomy '{}' has no item '{item_id}' to add aliases to",
                    self.id
                )));
            };
            for label in labels {
                let folded = fold_label(label);
                let held = self.items[index]
                    .aliases
                    .iter()
                    .any(|alias| fold_label(alias) == folded);
                if !held {
                    self.items[index].aliases.push(label.clone());
                }
            }
        }
        self.validate()?;
        Ok(self)
    }

    /// Look up an item by its identifier.
    ///
    /// # Arguments
    ///
    /// * `item_id` - Unqualified item identifier, such as `"revenue"`.
    ///   Matched exactly; aliases are not consulted.
    pub fn get_item(&self, item_id: &str) -> Option<&TaxonomyItem> {
        self.items.iter().find(|item| item.id == item_id)
    }

    /// Check that the taxonomy is internally consistent.
    ///
    /// # Errors
    ///
    /// Returns a registry error when the variant id is not an identifier,
    /// the taxonomy has no items, an item id is repeated, is not a valid
    /// unqualified node id or has a blank name, an alias is blank or folds
    /// to the same label as another alias, a derivation does not parse or
    /// reads something that is not an item of this taxonomy, or the
    /// derivations form a cycle.
    pub fn validate(&self) -> Result<()> {
        if !crate::dsl::signatures::is_valid_identifier(&self.id) || self.id.contains('.') {
            return Err(Error::registry(format!(
                "Invalid taxonomy id '{}': use letters, digits and underscores, not starting \
                 with a digit",
                self.id
            )));
        }
        if self.items.is_empty() {
            return Err(Error::registry(format!(
                "Taxonomy '{}' has no items",
                self.id
            )));
        }

        let mut ids = IndexSet::with_capacity(self.items.len());
        for item in &self.items {
            crate::builder::validate_node_id(&item.id)
                .map_err(|error| self.item_error(item, error.to_string()))?;
            if item.id.contains('.') {
                return Err(self.item_error(item, "an item id is unqualified (no '.')"));
            }
            if item.name.trim().is_empty() {
                return Err(self.item_error(item, "the name is blank"));
            }
            if !ids.insert(item.id.as_str()) {
                return Err(self.item_error(item, "the id is repeated"));
            }
        }

        let mut aliases: IndexMap<String, &str> = IndexMap::new();
        for item in &self.items {
            for alias in &item.aliases {
                let folded = fold_label(alias);
                if folded.is_empty() {
                    return Err(self.item_error(item, format!("alias '{alias}' is blank")));
                }
                if let Some(owner) = aliases.insert(folded, item.id.as_str()) {
                    return Err(self.item_error(
                        item,
                        format!("alias '{alias}' is already an alias of '{owner}'"),
                    ));
                }
            }
        }

        let mut dependencies: IndexMap<&str, IndexSet<&str>> = IndexMap::new();
        for item in &self.items {
            let Some(derivation) = &item.derivation else {
                continue;
            };
            let references = crate::utils::formula::extract_all_identifiers(derivation)
                .map_err(|error| self.item_error(item, format!("derivation: {error}")))?;
            let mut inputs = IndexSet::new();
            for reference in &references {
                let Some(input) = ids.get(reference.as_str()) else {
                    return Err(self.item_error(
                        item,
                        format!("derivation reads '{reference}', which is not an item"),
                    ));
                };
                inputs.insert(*input);
            }
            dependencies.insert(item.id.as_str(), inputs);
        }
        crate::utils::graph::toposort_ids(&dependencies).map_err(|remaining| {
            Error::registry(format!(
                "Taxonomy '{}' has a derivation cycle among: {}",
                self.id,
                remaining.join(", ")
            ))
        })?;
        Ok(())
    }

    fn item_error(&self, item: &TaxonomyItem, reason: impl std::fmt::Display) -> Error {
        Error::registry(format!(
            "Taxonomy '{}' item '{}': {reason}",
            self.id, item.id
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(items: serde_json::Value) -> String {
        serde_json::json!({"id": "test", "schema_version": 1, "items": items}).to_string()
    }

    fn item(id: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id, "name": id, "statement": "income", "kind": "flow",
            "normal_sign": "either",
        })
    }

    fn with(mut item: serde_json::Value, key: &str, value: serde_json::Value) -> serde_json::Value {
        item[key] = value;
        item
    }

    #[test]
    fn every_bundled_taxonomy_loads() {
        for id in Taxonomy::builtin_ids() {
            let taxonomy = Taxonomy::load(id).expect("bundled taxonomy");
            assert_eq!(taxonomy.id, id);
        }
        let error = Taxonomy::load("nope").expect_err("unknown variant");
        assert!(error.to_string().contains("corporate"), "{error}");
    }

    /// The plan's rule for variants: an id means the same thing wherever it
    /// appears.
    #[test]
    fn a_shared_id_is_defined_identically_in_every_bundled_variant() {
        let mut seen: IndexMap<String, (String, TaxonomyItem)> = IndexMap::new();
        for id in Taxonomy::builtin_ids() {
            for item in Taxonomy::load(id).expect("bundled taxonomy").items {
                let mut meaning = item.clone();
                meaning.aliases.clear();
                if let Some((first, earlier)) = seen.get(&item.id) {
                    assert_eq!(
                        earlier, &meaning,
                        "item '{}' differs between taxonomies '{first}' and '{id}'",
                        item.id
                    );
                } else {
                    seen.insert(item.id, (id.to_string(), meaning));
                }
            }
        }
    }

    /// The catalogue and the taxonomy cannot drift: every model node a
    /// bundled metric reads is a `corporate` item.
    #[test]
    fn every_input_of_a_bundled_metric_is_a_corporate_item() {
        let taxonomy = Taxonomy::load("corporate").expect("bundled taxonomy");
        let registry = crate::registry::Registry::with_builtins().expect("catalogue");
        for (metric_id, metric) in registry.all_metrics() {
            let inputs = crate::utils::formula::extract_all_identifiers(&metric.qualified_formula)
                .expect("metric formula");
            for input in inputs {
                assert!(
                    registry.has(&input) || taxonomy.get_item(&input).is_some(),
                    "metric '{metric_id}' reads '{input}', which is not a corporate item"
                );
            }
        }
    }

    #[test]
    fn labels_fold_case_punctuation_and_spacing() {
        assert_eq!(fold_label("  Rev. "), "rev");
        assert_eq!(fold_label("Total  Net-Sales"), "total net sales");
        assert_eq!(fold_label("D&A"), "d a");
        assert_eq!(fold_label("—"), "");
        for label in [
            "Revenue (1)",
            "Revenue¹",
            "Revenue [a]",
            "Revenue[^2]",
            "Revenue<sup>3</sup>",
            "Revenue (1)(2)",
            "Revenue (12) [b]",
        ] {
            assert_eq!(fold_label(label), "revenue", "{label}");
        }
        // Not footnote marks: longer text in brackets, or nothing before it.
        assert_eq!(fold_label("Loans (net)"), "loans net");
        assert_eq!(fold_label("Tranche (AB)"), "tranche ab");
        assert_eq!(fold_label("Notes (123)"), "notes 123");
        assert_eq!(fold_label("(1)"), "1");
    }

    #[test]
    fn kind_sets_the_rollup_method() {
        assert_eq!(ItemKind::Flow.rollup(), RollupMethod::Sum);
        assert_eq!(ItemKind::Stock.rollup(), RollupMethod::PeriodEnd);
    }

    #[test]
    fn inconsistent_documents_are_rejected() {
        let derived = |id: &str, formula: &str| with(item(id), "derivation", formula.into());
        let cases = [
            (serde_json::json!([]), "has no items"),
            (serde_json::json!([item("a"), item("a")]), "repeated"),
            (serde_json::json!([item("fin.a")]), "unqualified"),
            (serde_json::json!([item("if")]), "reserved"),
            (
                serde_json::json!([with(item("a"), "name", " ".into())]),
                "name is blank",
            ),
            (
                serde_json::json!([
                    with(item("a"), "aliases", serde_json::json!(["Net Sales"])),
                    with(item("b"), "aliases", serde_json::json!(["net-sales"])),
                ]),
                "already an alias of 'a'",
            ),
            (
                serde_json::json!([with(item("a"), "aliases", serde_json::json!(["--"]))]),
                "is blank",
            ),
            (serde_json::json!([derived("a", "b +")]), "derivation"),
            (serde_json::json!([derived("a", "b + 1")]), "not an item"),
            (
                serde_json::json!([derived("a", "b"), derived("b", "a")]),
                "cycle",
            ),
        ];
        for (items, expected) in cases {
            let error = Taxonomy::from_json_str(&document(items)).expect_err(expected);
            assert!(error.to_string().contains(expected), "{expected}: {error}");
        }
        let unknown_field = document(serde_json::json!([with(item("a"), "rollup", "sum".into())]));
        assert!(Taxonomy::from_json_str(&unknown_field).is_err());
    }
}
