//! Import of a borrower's reported statements through a source mapping.

use super::model_builder::{ModelBuilder, observation_node};
use super::validation::validate_node_id;
use crate::error::{Error, Result};
use crate::source::{RowUnit, SourceMapping, SourceTable, describe_row};
use crate::taxonomy::fold_label;
use crate::types::{AmountOrScalar, NodeId, NodeSpec};
use finstack_quant_core::dates::PeriodId;
use indexmap::{IndexMap, IndexSet};

/// A label as one segment of a node id: folded, spaces as underscores, and
/// an underscore first when it would otherwise start with a digit.
fn id_segment(label: &str) -> String {
    let mut segment = fold_label(label).replace(' ', "_");
    if !segment.starts_with(char::is_alphabetic) {
        segment.insert(0, '_');
    }
    segment
}

/// Node id of a source row: `src.<section>.<label>`, with the occurrence
/// appended for a label the section repeats.
fn source_node_id(section: &str, label: &str, occurrence: u32) -> String {
    let mut id = format!("src.{}.{}", id_segment(section), id_segment(label));
    if occurrence > 1 {
        id.push_str(&format!("_{occurrence}"));
    }
    id
}

impl ModelBuilder {
    /// Import a borrower's reported statements through a mapping onto the
    /// model's taxonomy.
    ///
    /// Every source row the mapping does not ignore becomes a value node
    /// `src.<section>.<label>`, holding the reported figures times the scale, named
    /// with the borrower's label and carrying its position in
    /// `meta["source"]`. A reported sign is kept on the `src.*` node; the
    /// mapping's `sign` is applied where the row enters its item.
    ///
    /// Every mapped standard item becomes, at [`build`](Self::build), a
    /// formula over its `src.*` rows (`cogs = -src.income.product_costs -
    /// src.income.service_costs`). A period in which one of those rows has no
    /// figure has no sum: the item is unavailable there, never a partial sum. When the item also has a derivation whose inputs
    /// the finished model has, the formula is
    /// `coalesce(<source rows>, <derivation>)`: the reported figure in each
    /// period that has one, the derivation in any other, such as a forecast
    /// period. A node of the item's id that holds only a forecast keeps the
    /// forecast and takes the formula.
    ///
    /// The import is atomic: any rejection leaves the builder unchanged.
    ///
    /// # Arguments
    ///
    /// * `source` - The reported document. Every column header and every row
    ///   must be covered by `mapping`; nothing is dropped silently.
    /// * `mapping` - Period of each column, and for each row its standard
    ///   item, a kind for a row kept unmapped, or a reason to ignore it.
    ///   `mapping.taxonomy` must name the builder's taxonomy. Figures are
    ///   multiplied by `mapping.scale` (or the row's own) and are money in
    ///   `mapping.currency` when it is given, plain numbers otherwise or for
    ///   a row whose `unit` is `scalar`.
    ///
    /// # Errors
    ///
    /// Returns the [`SourceTable::validate`] or [`SourceMapping::validate`]
    /// error for an invalid input. Returns a period error if the timeline is
    /// not set. Returns one build error listing every other problem: no
    /// taxonomy or a different one, a column with no period, a period outside
    /// the timeline or used by two columns of one section, a source row the
    /// mapping does not list, a mapping row the table does not have, a target
    /// that is not a taxonomy item, two rows with one `src.*` id (a label
    /// equal to another label and its occurrence, such as `"Other 2"` beside
    /// a second `"Other"`), a `src.*` id the builder already defines, or an
    /// item an earlier import already mapped.
    pub fn import_mapped(
        &mut self,
        source: &SourceTable,
        mapping: &SourceMapping,
    ) -> Result<&mut Self> {
        source.validate()?;
        mapping.validate()?;
        let Some(plan) = &self.periods else {
            return Err(Error::period(
                "Set the model timeline before importing observations",
            ));
        };
        let plan_ids: IndexSet<PeriodId> = plan.iter().map(|period| period.id).collect();
        let mut problems = Vec::new();

        match &self.taxonomy {
            None => problems.push(format!(
                "the builder has no taxonomy; set '{}' with taxonomy() first",
                mapping.taxonomy
            )),
            Some(taxonomy) if taxonomy.id != mapping.taxonomy => problems.push(format!(
                "the mapping is for taxonomy '{}' and the builder holds '{}'",
                mapping.taxonomy, taxonomy.id
            )),
            Some(_) => {}
        }

        let rows_by_key: IndexMap<_, _> = mapping.rows.iter().map(|row| (row.key(), row)).collect();
        let mut used = IndexSet::new();
        let mut imported: IndexMap<NodeId, NodeSpec> = IndexMap::new();
        let mut origin: IndexMap<NodeId, String> = IndexMap::new();
        let mut mapped: IndexMap<String, Vec<(i8, NodeId)>> = IndexMap::new();

        for section in &source.sections {
            let mut columns: Vec<Option<PeriodId>> = Vec::with_capacity(section.headers.len());
            let mut seen = IndexSet::new();
            for header in &section.headers {
                let period = match mapping.periods.get(header) {
                    None => {
                        problems.push(format!(
                            "column '{header}' (section '{}') has no period in the mapping",
                            section.id
                        ));
                        None
                    }
                    // `SourceMapping::validate` has parsed every period.
                    Some(label) => label.parse::<PeriodId>().ok(),
                };
                if let Some(period_id) = period {
                    if !plan_ids.contains(&period_id) {
                        problems.push(format!(
                            "column '{header}' maps to {period_id}, which is not in the model \
                             timeline"
                        ));
                    } else if !seen.insert(period_id) {
                        problems.push(format!(
                            "two columns of section '{}' map to {period_id}",
                            section.id
                        ));
                    }
                }
                columns.push(period);
            }

            let mut occurrences: IndexMap<String, u32> = IndexMap::new();
            for (index, row) in section.rows.iter().enumerate() {
                let folded = fold_label(&row.label);
                let occurrence = occurrences.entry(folded.clone()).or_insert(0);
                *occurrence += 1;
                let occurrence = *occurrence;
                let name = describe_row(&row.label, &section.id, occurrence);
                let key = (section.id.clone(), folded, occurrence);
                let Some(rule) = rows_by_key.get(&key) else {
                    problems.push(format!("source row {name} is not in the mapping"));
                    continue;
                };
                used.insert(key);
                if rule.ignore.is_some() {
                    continue;
                }
                let item = match (&rule.to, &self.taxonomy) {
                    (Some(item_id), Some(taxonomy)) => {
                        let item = taxonomy.get_item(item_id);
                        if item.is_none() {
                            problems.push(format!(
                                "row {name} maps to '{item_id}', which is not an item of \
                                 taxonomy '{}'",
                                taxonomy.id
                            ));
                        }
                        item
                    }
                    _ => None,
                };

                let node_id = NodeId::new(source_node_id(&section.id, &row.label, occurrence));
                validate_node_id(node_id.as_str())?;
                if self.nodes.contains_key(&node_id) {
                    problems.push(format!(
                        "row {name} would be node '{node_id}', which the model already defines"
                    ));
                    continue;
                }
                if let Some(first) = origin.get(&node_id) {
                    problems.push(format!(
                        "rows {first} and {name} would both be node '{node_id}'"
                    ));
                    continue;
                }
                origin.insert(node_id.clone(), name);

                let scale = rule.scale.unwrap_or(mapping.scale);
                let mut values = IndexMap::new();
                for (period, cell) in columns.iter().zip(&row.cells) {
                    let (Some(period_id), Some(reported)) = (period, cell) else {
                        continue;
                    };
                    let value = reported * scale;
                    values.insert(
                        *period_id,
                        match (mapping.currency, rule.unit) {
                            (Some(currency), None) => AmountOrScalar::amount(value, currency)?,
                            (_, Some(RowUnit::Scalar)) | (None, None) => {
                                AmountOrScalar::scalar(value)
                            }
                        },
                    );
                }
                let mut node = observation_node(node_id.clone(), values)?.with_name(&row.label);
                node.rollup = item
                    .map(|item| item.kind)
                    .or(rule.kind)
                    .map(|kind| kind.rollup());
                node.meta.insert(
                    "source".to_string(),
                    serde_json::json!({
                        "label": row.label,
                        "section": section.id,
                        "row": index + 1,
                    }),
                );
                imported.insert(node_id.clone(), node);
                if let Some(item) = item {
                    mapped
                        .entry(item.id.clone())
                        .or_default()
                        .push((rule.sign, node_id));
                }
            }
        }

        for row in &mapping.rows {
            if !used.contains(&row.key()) {
                problems.push(format!(
                    "mapping row {} is not in the source table",
                    row.describe()
                ));
            }
        }
        for item_id in mapped.keys() {
            if self.mapped_items.contains_key(item_id) {
                problems.push(format!(
                    "'{item_id}' is already mapped by an earlier import; combine the documents \
                     into one source table"
                ));
            }
        }
        if !problems.is_empty() {
            return Err(Error::build(format!(
                "Cannot import: {}",
                problems.join("; ")
            )));
        }

        self.nodes.extend(imported);
        self.mapped_items.extend(mapped);
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::source_node_id;

    #[test]
    fn a_label_becomes_a_node_id() {
        let id = |label, occurrence| source_node_id("income", label, occurrence);
        assert_eq!(id("Total net sales", 1), "src.income.total_net_sales");
        assert_eq!(id("D&A (1)", 1), "src.income.d_a_1");
        assert_eq!(id("Other", 2), "src.income.other_2");
        assert_eq!(id("2024 bonus", 1), "src.income._2024_bonus");
        assert_eq!(id("Umsatzerlöse", 1), "src.income.umsatzerlöse");
        assert_eq!(
            source_node_id("Balance Sheet (FY24)", "Other", 1),
            "src.balance_sheet_fy24.other"
        );
    }
}
