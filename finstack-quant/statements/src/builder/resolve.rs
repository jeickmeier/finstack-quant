//! Build-time resolution of requests that depend on the final set of nodes.
//!
//! Taxonomy derivations and metric availability both ask "does every input
//! exist?", which has no answer until the caller has finished adding nodes.
//! [`ModelBuilder::build`](super::ModelBuilder::build) therefore runs these
//! steps once, in order, on the complete node map.

use crate::error::{Error, Result};
use crate::taxonomy::Taxonomy;
use crate::types::{NodeId, NodeSpec, NodeType};
use indexmap::{IndexMap, IndexSet};

/// Identifiers `formula` reads that the model does not define, in order of
/// first reference.
///
/// Uses the rule of the build-time reference check: a `cs.*` reference
/// resolves against the capital structure and is never a missing node.
pub(super) fn missing_inputs(
    formula: &str,
    nodes: &IndexMap<NodeId, NodeSpec>,
) -> Result<Vec<String>> {
    Ok(crate::utils::formula::extract_all_identifiers(formula)?
        .into_iter()
        .filter(|identifier| {
            !identifier.starts_with("cs.") && !nodes.contains_key(identifier.as_str())
        })
        .collect())
}

/// Whether evaluating `formula` reads `target`, directly or through the
/// formulas of the nodes it reads.
///
/// A derivation that reads its own item would close a cycle: a model that
/// defines `ebit = ebitda - depreciation_amortization` cannot also derive
/// `ebitda` from `ebit`.
fn reads(nodes: &IndexMap<NodeId, NodeSpec>, formula: &str, target: &str) -> Result<bool> {
    let mut pending = crate::utils::formula::extract_all_identifiers(formula)?;
    let mut seen = IndexSet::new();
    while let Some(identifier) = pending.pop() {
        if identifier == target {
            return Ok(true);
        }
        if !seen.insert(identifier.clone()) {
            continue;
        }
        if let Some(formula) = nodes
            .get(identifier.as_str())
            .and_then(|node| node.formula_text.as_deref())
        {
            pending.extend(crate::utils::formula::extract_all_identifiers(formula)?);
        }
    }
    Ok(false)
}

/// Key of the node `meta` entry that records how the taxonomy staged a node:
/// `rows`, the signed `src.*` terms an item is mapped from, and `derivation`,
/// the formula it falls back to. [`ModelBuilder::coverage`] reads it, also on
/// a builder rebuilt from a built model.
///
/// [`ModelBuilder::coverage`]: super::ModelBuilder::coverage
pub(super) const TAXONOMY_META: &str = "taxonomy";

fn mapped_rows_meta(terms: &[(i8, NodeId)]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = terms
        .iter()
        .map(|(sign, node_id)| serde_json::json!({ "node": node_id.as_str(), "sign": sign }))
        .collect();
    serde_json::json!({ "rows": rows })
}

/// The formula of an item mapped from source rows: its signed terms summed.
fn mapped_formula(terms: &[(i8, NodeId)]) -> String {
    let mut formula = String::new();
    for (index, (sign, node_id)) in terms.iter().enumerate() {
        formula.push_str(match (index, *sign < 0) {
            (0, false) => "",
            (0, true) => "-",
            (_, false) => " + ",
            (_, true) => " - ",
        });
        formula.push_str(node_id.as_str());
    }
    formula
}

/// Complete `nodes` from the taxonomy: mapped items, then derivations, then
/// the derivation fallback of each mapped item. `build` and `coverage` both
/// resolve through here.
pub(super) fn stage_taxonomy(
    nodes: &mut IndexMap<NodeId, NodeSpec>,
    mapped: &IndexMap<String, Vec<(i8, NodeId)>>,
    taxonomy: Option<&Taxonomy>,
) -> Result<()> {
    let Some(taxonomy) = taxonomy else {
        return Ok(());
    };
    stage_mapped_items(nodes, mapped, taxonomy)?;
    stage_derivations(nodes, taxonomy)?;
    attach_mapped_derivations(nodes, mapped, taxonomy)
}

/// Give every item mapped from source rows its formula over those rows.
///
/// A node of the item's id that holds only a forecast takes the formula; a
/// node the caller defined with values or a formula is a conflict, because
/// the item would then have two definitions.
fn stage_mapped_items(
    nodes: &mut IndexMap<NodeId, NodeSpec>,
    mapped: &IndexMap<String, Vec<(i8, NodeId)>>,
    taxonomy: &Taxonomy,
) -> Result<()> {
    let mut conflicts = Vec::new();
    for (item_id, terms) in mapped {
        let formula = mapped_formula(terms);
        match nodes.get_mut(item_id.as_str()) {
            // Anything but a forecast-only node is a second definition; an
            // empty placeholder is one too, and could not take a formula.
            Some(node)
                if node.forecast.is_none()
                    || node.formula_text.is_some()
                    || node
                        .values
                        .as_ref()
                        .is_some_and(|values| !values.is_empty()) =>
            {
                let rows: Vec<&str> = terms.iter().map(|(_, node_id)| node_id.as_str()).collect();
                conflicts.push(format!(
                    "'{item_id}' is mapped from {} and also defined by the model",
                    rows.join(", ")
                ));
            }
            Some(node) => {
                node.formula_text = Some(formula);
                node.meta
                    .insert(TAXONOMY_META.to_string(), mapped_rows_meta(terms));
            }
            None => {
                let node_id = NodeId::new(item_id.as_str());
                let mut node =
                    NodeSpec::new(node_id.clone(), NodeType::Calculated).with_formula(formula);
                node.name = taxonomy.get_item(item_id).map(|item| item.name.clone());
                node.meta
                    .insert(TAXONOMY_META.to_string(), mapped_rows_meta(terms));
                nodes.insert(node_id, node);
            }
        }
    }
    if conflicts.is_empty() {
        Ok(())
    } else {
        Err(Error::build(format!(
            "Cannot build: {}. Remove the mapping row or the model's own definition",
            conflicts.join("; ")
        )))
    }
}

/// Let a mapped item fall back to its derivation where no figure was
/// reported.
///
/// The item becomes `coalesce(<source rows>, <derivation>)`: the reported
/// figure in every period that has one, the derivation in any other. The
/// derivation is attached only when all its inputs exist, because a build
/// checks every identifier of a formula, and only when it does not read the
/// item itself.
fn attach_mapped_derivations(
    nodes: &mut IndexMap<NodeId, NodeSpec>,
    mapped: &IndexMap<String, Vec<(i8, NodeId)>>,
    taxonomy: &Taxonomy,
) -> Result<()> {
    for (item_id, terms) in mapped {
        let Some(derivation) = taxonomy
            .get_item(item_id)
            .and_then(|item| item.derivation.as_deref())
        else {
            continue;
        };
        if !missing_inputs(derivation, nodes)?.is_empty() || reads(nodes, derivation, item_id)? {
            continue;
        }
        if let Some(node) = nodes.get_mut(item_id.as_str()) {
            node.formula_text = Some(format!("coalesce({}, {derivation})", mapped_formula(terms)));
            let mut record = mapped_rows_meta(terms);
            record["derivation"] = derivation.into();
            node.meta.insert(TAXONOMY_META.to_string(), record);
        }
    }
    Ok(())
}

/// Complete the model from its taxonomy.
///
/// Adds every item the model lacks whose derivation inputs exist, until no
/// further item resolves; gives a forecast-only node of an item's id the
/// derivation as its formula; and gives a node of an item's id the item's
/// rollup method when it declares none.
fn stage_derivations(nodes: &mut IndexMap<NodeId, NodeSpec>, taxonomy: &Taxonomy) -> Result<()> {
    loop {
        let mut staged = false;
        for item in &taxonomy.items {
            let Some(derivation) = &item.derivation else {
                continue;
            };
            let forecast_only = match nodes.get(item.id.as_str()) {
                None => false,
                Some(node) => {
                    if node.forecast.is_none()
                        || node.formula_text.is_some()
                        || node
                            .values
                            .as_ref()
                            .is_some_and(|values| !values.is_empty())
                    {
                        continue;
                    }
                    true
                }
            };
            if !missing_inputs(derivation, nodes)?.is_empty()
                || reads(nodes, derivation, item.id.as_str())?
            {
                continue;
            }
            let record = serde_json::json!({ "derivation": derivation });
            if forecast_only {
                if let Some(node) = nodes.get_mut(item.id.as_str()) {
                    node.formula_text = Some(derivation.clone());
                    node.name.get_or_insert_with(|| item.name.clone());
                    node.meta.insert(TAXONOMY_META.to_string(), record);
                }
            } else {
                let node_id = NodeId::new(item.id.as_str());
                let mut node = NodeSpec::new(node_id.clone(), NodeType::Calculated)
                    .with_name(item.name.clone())
                    .with_formula(derivation.clone());
                node.meta.insert(TAXONOMY_META.to_string(), record);
                nodes.insert(node_id, node);
            }
            staged = true;
        }
        if !staged {
            break;
        }
    }
    for item in &taxonomy.items {
        if let Some(node) = nodes.get_mut(item.id.as_str()) {
            node.rollup.get_or_insert(item.kind.rollup());
        }
    }
    Ok(())
}

/// Stage every offered metric whose references resolve.
///
/// Repeats until no further metric resolves, because a metric can read
/// another metric. A node the model already defines under a metric's id is
/// left as it is. Returns the offered metrics that did not resolve.
pub(super) fn stage_available_metrics(
    nodes: &mut IndexMap<NodeId, NodeSpec>,
    mut offered: IndexMap<NodeId, NodeSpec>,
) -> Result<IndexMap<NodeId, NodeSpec>> {
    offered.retain(|node_id, _| !nodes.contains_key(node_id));
    loop {
        let mut resolved = Vec::new();
        for (node_id, node) in &offered {
            let formula = node.formula_text.as_deref().unwrap_or_default();
            if missing_inputs(formula, nodes)?.is_empty() {
                resolved.push(node_id.clone());
            }
        }
        if resolved.is_empty() {
            return Ok(offered);
        }
        for node_id in resolved {
            if let Some(node) = offered.shift_remove(&node_id) {
                nodes.insert(node_id, node);
            }
        }
    }
}

/// Reject a model in which a metric imported by name cannot resolve.
///
/// The error lists every such metric with all of its missing inputs. For a
/// missing taxonomy item that has a derivation, it also lists the items the
/// model would have to define for the derivation to resolve.
pub(super) fn check_requested_metrics(
    nodes: &IndexMap<NodeId, NodeSpec>,
    requested: &IndexSet<NodeId>,
    taxonomy: Option<&Taxonomy>,
) -> Result<()> {
    let mut failures = Vec::new();
    for metric_id in requested {
        let Some(formula) = nodes
            .get(metric_id)
            .and_then(|node| node.formula_text.as_deref())
        else {
            continue;
        };
        let missing = missing_inputs(formula, nodes)?;
        if missing.is_empty() {
            continue;
        }
        let inputs: Vec<String> = missing
            .iter()
            .map(|input| describe_missing(input, nodes, taxonomy))
            .collect();
        failures.push(format!(
            "metric '{metric_id}' is missing {}",
            inputs.join(", ")
        ));
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(Error::build(format!(
        "Cannot build: {}. Define each missing input, or add the catalogue with \
         add_available_metrics to take only the metrics the model supports",
        failures.join("; ")
    )))
}

/// A missing input, with what would make it derivable when the taxonomy
/// knows a derivation for it.
fn describe_missing(
    input: &str,
    nodes: &IndexMap<NodeId, NodeSpec>,
    taxonomy: Option<&Taxonomy>,
) -> String {
    let derivation = taxonomy
        .and_then(|taxonomy| taxonomy.get_item(input))
        .and_then(|item| item.derivation.as_deref());
    let (Some(taxonomy), Some(derivation)) = (taxonomy, derivation) else {
        return format!("'{input}'");
    };
    let mut leaves = IndexSet::new();
    collect_missing_leaves(input, nodes, taxonomy, &mut leaves);
    format!(
        "'{input}' (derived as `{derivation}` once the model defines {})",
        leaves.into_iter().collect::<Vec<_>>().join(", ")
    )
}

/// The undefined items a derivation chain bottoms out in.
///
/// A validated taxonomy has no derivation cycle, so the walk terminates.
pub(super) fn collect_missing_leaves<'a>(
    item_id: &'a str,
    nodes: &IndexMap<NodeId, NodeSpec>,
    taxonomy: &'a Taxonomy,
    leaves: &mut IndexSet<&'a str>,
) {
    let Some(item) = taxonomy.get_item(item_id) else {
        return;
    };
    let Some(derivation) = &item.derivation else {
        leaves.insert(item.id.as_str());
        return;
    };
    let Ok(inputs) = crate::utils::formula::extract_all_identifiers(derivation) else {
        return;
    };
    for input in inputs {
        if nodes.contains_key(input.as_str()) {
            continue;
        }
        if let Some(next) = taxonomy.get_item(&input) {
            collect_missing_leaves(next.id.as_str(), nodes, taxonomy, leaves);
        }
    }
}
