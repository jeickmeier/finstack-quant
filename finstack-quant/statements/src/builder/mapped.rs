//! Import of a borrower's reported statements through a source mapping.

use super::model_builder::{ModelBuilder, observation_node};
use super::validation::validate_node_id;
use crate::error::{Error, Result};
use crate::source::cell::{CellError, CellValue, read_cell};
use crate::source::{
    ColumnBasis, ColumnKey, MappedColumn, MappedRow, RowUnit, SourceCell, SourceMapping,
    SourceSection, SourceTable, cell_is_blank, describe_row,
};
use crate::taxonomy::fold_label;
use crate::types::{AmountOrScalar, NodeId, NodeSpec, NodeValueType, RollupMethod};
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

/// The name each section goes by: the mapping's name for it, or its own id.
fn section_names(
    source: &SourceTable,
    mapping: &SourceMapping,
    problems: &mut Vec<String>,
) -> Vec<String> {
    let renames: IndexMap<String, (&String, &String)> = mapping
        .sections
        .iter()
        .map(|(id, name)| (fold_label(id), (id, name)))
        .collect();
    let mut renamed = IndexSet::new();
    let mut taken: IndexMap<String, &str> = IndexMap::new();
    let mut names = Vec::with_capacity(source.sections.len());
    for section in &source.sections {
        let folded = fold_label(&section.id);
        let name = match renames.get(&folded) {
            Some((_, name)) => {
                renamed.insert(folded);
                (*name).clone()
            }
            None => section.id.clone(),
        };
        if let Some(first) = taken.insert(fold_label(&name), &section.id) {
            problems.push(format!(
                "sections '{first}' and '{}' would both be '{name}'",
                section.id
            ));
        }
        names.push(name);
    }
    for (folded, (id, _)) in &renames {
        if !renamed.contains(folded) {
            problems.push(format!("mapping section '{id}' is not in the source table"));
        }
    }
    names
}

/// The mapping's column entries by key, and which of them a table used.
struct ColumnEntries<'a> {
    by_key: IndexMap<ColumnKey, (usize, &'a MappedColumn)>,
    used: IndexSet<usize>,
}

impl<'a> ColumnEntries<'a> {
    fn new(mapping: &'a SourceMapping) -> Self {
        Self {
            by_key: mapping
                .columns
                .iter()
                .enumerate()
                // `SourceMapping::validate` has checked every entry has a key.
                .filter_map(|(index, column)| Some((column.key()?, (index, column))))
                .collect(),
            used: IndexSet::new(),
        }
    }

    /// The period and basis of each column of `section`, `None` for a column
    /// that is ignored, empty or in error. The most specific entry wins: a
    /// position, then a header within the section, then a header anywhere.
    fn resolve(
        &mut self,
        section: &SourceSection,
        name: &str,
        plan_ids: &IndexSet<PeriodId>,
        problems: &mut Vec<String>,
    ) -> Vec<Option<(PeriodId, ColumnBasis)>> {
        let folded = fold_label(name);
        let mut by_header: IndexMap<usize, usize> = IndexMap::new();
        let mut seen = IndexSet::new();
        let mut roles = Vec::with_capacity(section.headers.len());
        for (index, header) in section.headers.iter().enumerate() {
            let position = index + 1;
            let label = format!("column {position} '{header}' (section '{name}')");
            let header_key = fold_label(header);
            let by_position = u32::try_from(position).ok().and_then(|position| {
                self.by_key
                    .get(&ColumnKey::Position(folded.clone(), position))
            });
            let found = by_position
                .or_else(|| {
                    self.by_key
                        .get(&ColumnKey::Header(Some(folded.clone()), header_key.clone()))
                })
                .or_else(|| {
                    self.by_key
                        .get(&ColumnKey::Header(None, header_key.clone()))
                });
            let Some(&(entry_index, entry)) = found else {
                if section
                    .rows
                    .iter()
                    .any(|row| !cell_is_blank(&row.cells[index]))
                {
                    problems.push(format!("{label} has no entry in the mapping"));
                }
                roles.push(None);
                continue;
            };
            self.used.insert(entry_index);
            if entry.header.is_some()
                && let Some(first) = by_header.insert(entry_index, position)
            {
                problems.push(format!(
                    "header '{header}' names columns {first} and {position} of section \
                     '{name}'; name each by 'section' and 'column'"
                ));
                roles.push(None);
                continue;
            }
            let role = entry
                .period
                .as_deref()
                // `SourceMapping::validate` has parsed every period.
                .and_then(|period| period.parse::<PeriodId>().ok())
                .map(|period| (period, entry.basis));
            if let Some((period, basis)) = role {
                if !plan_ids.contains(&period) {
                    problems.push(format!(
                        "{label} maps to {period}, which is not in the model timeline"
                    ));
                } else if !seen.insert((period, basis)) {
                    problems.push(format!(
                        "two columns of section '{name}' map to {period}{}",
                        basis
                            .suffix()
                            .map(|suffix| format!(" ({suffix})"))
                            .unwrap_or_default()
                    ));
                }
            }
            roles.push(role);
        }
        roles
    }
}

/// Reads the cells of one import and collects what it could not read.
struct CellReader<'a> {
    mapping: &'a SourceMapping,
    problems: Vec<String>,
    dashes: Vec<String>,
}

/// An imported row, as a total row's children are checked against it.
struct KeptRow {
    node_id: NodeId,
    unit: NodeValueType,
    rollup: Option<RollupMethod>,
}

impl CellReader<'_> {
    /// The figure of one cell in units, `None` for a cell with no
    /// observation or one recorded as a problem. `name` is the cell as an
    /// error message names it.
    fn read(&mut self, cell: &Option<SourceCell>, rule: &MappedRow, name: &str) -> Option<f64> {
        let scale = rule.scale.unwrap_or(self.mapping.scale);
        let text = match cell.as_ref()? {
            SourceCell::Number(value) => return Some(value * scale),
            SourceCell::Text(text) => text,
        };
        match read_cell(text, self.mapping.number_format, self.mapping.dash) {
            Ok(CellValue::Missing) => None,
            Ok(CellValue::Number(value)) => Some(value * scale),
            Ok(CellValue::Percent(fraction)) if rule.unit == Some(RowUnit::Scalar) => {
                Some(fraction)
            }
            Ok(CellValue::Percent(_)) => {
                self.problems.push(format!(
                    "cell {name} is a percentage ('{text}'); a row of percentages states \
                     \"unit\": \"scalar\""
                ));
                None
            }
            Err(CellError::Dash) => {
                self.dashes.push(name.to_string());
                None
            }
            Err(CellError::Unreadable) => {
                self.problems.push(format!(
                    "cell {name} holds '{text}', which is not a number in the mapping's number \
                     format"
                ));
                None
            }
        }
    }

    /// Every problem, with the dash cells as one entry.
    fn into_problems(mut self) -> Vec<String> {
        if let Some(first) = self.dashes.first() {
            self.problems.push(format!(
                "{} cell(s) hold a dash, the first {first}; state \"dash\": \"zero\" or \
                 \"missing\" in the mapping",
                self.dashes.len()
            ));
        }
        self.problems
    }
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
    /// `meta["source"]` also records what
    /// [`taxonomy_checks`](crate::checks::taxonomy_checks) ties out: the
    /// tolerance in units (`mapping.tie_out_tolerance`, one reported unit
    /// when absent, times the row's scale), a stated `"unit": "scalar"`,
    /// the nodes and signs of a total row's `total_of` children, and a
    /// `no_tie_out` reason.
    ///
    /// A column the mapping gives the basis `ytd` or `ltm` does not enter
    /// that series. Its figures land on a sibling value node,
    /// `src.<section>.<label>.ytd` or `.ltm`, at the period the column ends
    /// on, with the `period_end` rollup. A row reported only in such columns
    /// still has its `src.<section>.<label>` node, with no observation.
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
    /// * `source` - The reported document. Every column and every row that
    ///   holds a cell must be covered by `mapping`; nothing is dropped
    ///   silently. A row or column with no cell at all (a heading row, a
    ///   spacer column) needs no entry. Numeric cells are taken as they are;
    ///   text cells, from [`SourceTable::from_markdown`], are read strictly
    ///   in `mapping.number_format`.
    /// * `mapping` - Period of each column, and for each row its standard
    ///   item, a kind for a row kept unmapped, or a reason to ignore it.
    ///   `mapping.taxonomy` must name the builder's taxonomy. Figures are
    ///   multiplied by `mapping.scale` (or the row's own) and are money in
    ///   `mapping.currency` when it is given, plain numbers otherwise or for
    ///   a row whose `unit` is `scalar`. A percentage cell (`12.3%`) is the
    ///   fraction `0.123`, is never scaled, and is accepted only on a
    ///   `scalar` row.
    ///
    /// # Errors
    ///
    /// Returns the [`SourceTable::validate`] or [`SourceMapping::validate`]
    /// error for an invalid input. Returns a period error if the timeline is
    /// not set. Returns one build error listing every other problem:
    ///
    /// - no taxonomy or a different one;
    /// - a section name the table does not have, or two sections with one
    ///   name;
    /// - a column that holds a cell and has no entry, a header entry that
    ///   names two columns of one section, a column entry the table does not
    ///   have, a period outside the timeline, or two columns of one section
    ///   with one period and basis;
    /// - a source row that holds a cell and is not listed, a mapping row the
    ///   table does not have, or a target that is not a taxonomy item;
    /// - a `total_of` child that is not a row of the total's section, that
    ///   the mapping ignores, or whose unit or kind differs from the total's;
    /// - a text cell that is not a number, a dash when the mapping states no
    ///   `dash`, or a percentage on a row that is not `scalar`;
    /// - two rows with one `src.*` id (a label equal to another label and
    ///   its occurrence, such as `"Other 2"` beside a second `"Other"`), a
    ///   `src.*` id the builder already defines, or an item an earlier
    ///   import already mapped.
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

        let names = section_names(source, mapping, &mut problems);
        let mut columns = ColumnEntries::new(mapping);
        let mut reader = CellReader {
            mapping,
            problems: Vec::new(),
            dashes: Vec::new(),
        };
        let rows_by_key: IndexMap<_, _> = mapping.rows.iter().map(|row| (row.key(), row)).collect();
        let mut used = IndexSet::new();
        let mut imported: IndexMap<NodeId, NodeSpec> = IndexMap::new();
        let mut origin: IndexMap<NodeId, String> = IndexMap::new();
        let mut mapped: IndexMap<String, Vec<(i8, NodeId)>> = IndexMap::new();
        // Every imported row by its key, for the children of a total row.
        let mut kept: IndexMap<(String, String, u32), KeptRow> = IndexMap::new();
        let tolerance = mapping.tie_out_tolerance.unwrap_or(1.0);

        for (section, section_name) in source.sections.iter().zip(&names) {
            let roles = columns.resolve(section, section_name, &plan_ids, &mut problems);
            let mut occurrences: IndexMap<String, u32> = IndexMap::new();
            for (index, row) in section.rows.iter().enumerate() {
                // Every row counts, so a row that is blank in this document
                // does not renumber the rows after it.
                let folded = fold_label(&row.label);
                let occurrence = occurrences.entry(folded.clone()).or_insert(0);
                *occurrence += 1;
                let occurrence = *occurrence;
                let name = describe_row(&row.label, section_name, occurrence);
                let key = (fold_label(section_name), folded, occurrence);
                let Some(rule) = rows_by_key.get(&key) else {
                    if !row.is_blank() {
                        problems.push(format!("source row {name} is not in the mapping"));
                    }
                    continue;
                };
                used.insert(key.clone());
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

                let node_id = NodeId::new(source_node_id(section_name, &row.label, occurrence));
                validate_node_id(node_id.as_str())?;
                if let Some(first) = origin.get(&node_id) {
                    problems.push(format!(
                        "rows {first} and {name} would both be node '{node_id}'"
                    ));
                    continue;
                }
                origin.insert(node_id.clone(), name.clone());

                let unit = match (mapping.currency, rule.unit) {
                    (Some(currency), None) => NodeValueType::Monetary { currency },
                    (_, Some(RowUnit::Scalar)) | (None, None) => NodeValueType::Scalar,
                };
                let mut series: IndexMap<ColumnBasis, IndexMap<PeriodId, AmountOrScalar>> =
                    IndexMap::from([(ColumnBasis::Period, IndexMap::new())]);
                for (column, (role, cell)) in roles.iter().zip(&row.cells).enumerate() {
                    let Some((period_id, basis)) = role else {
                        continue;
                    };
                    let cell_name = format!(
                        "('{}', column {} '{}') in section '{section_name}'",
                        row.label,
                        column + 1,
                        section.headers[column]
                    );
                    let Some(value) = reader.read(cell, rule, &cell_name) else {
                        continue;
                    };
                    let amount = match unit {
                        NodeValueType::Monetary { currency } => {
                            AmountOrScalar::amount(value, currency)?
                        }
                        NodeValueType::Scalar => AmountOrScalar::scalar(value),
                    };
                    series.entry(*basis).or_default().insert(*period_id, amount);
                }

                let rollup = item
                    .map(|item| item.kind)
                    .or(rule.kind)
                    .map(|kind| kind.rollup());
                for (basis, values) in series {
                    let (id, label, rollup) = match basis.suffix() {
                        None => (node_id.clone(), row.label.clone(), rollup),
                        Some(suffix) => (
                            NodeId::new(format!("{node_id}.{suffix}")),
                            format!("{} ({})", row.label, suffix.to_uppercase()),
                            Some(RollupMethod::PeriodEnd),
                        ),
                    };
                    if self.nodes.contains_key(&id) {
                        problems.push(format!(
                            "row {name} would be node '{id}', which the model already defines"
                        ));
                        continue;
                    }
                    let mut node = observation_node(id.clone(), values)?.with_name(label);
                    // Stated, not inferred: a row reported only in cumulative
                    // columns has no observation to infer a unit from.
                    node.value_type = Some(unit);
                    node.rollup = rollup;
                    let mut position = serde_json::json!({
                        "label": row.label,
                        "section": section_name,
                        "row": index + 1,
                    });
                    if let Some(suffix) = basis.suffix() {
                        position["basis"] = suffix.into();
                    }
                    position["tolerance"] =
                        (tolerance * rule.scale.unwrap_or(mapping.scale).abs()).into();
                    if rule.unit == Some(RowUnit::Scalar) {
                        position["unit"] = "scalar".into();
                    }
                    if let Some(reason) = &rule.no_tie_out {
                        position["no_tie_out"] = reason.as_str().into();
                    }
                    node.meta.insert("source".to_string(), position);
                    imported.insert(id, node);
                }
                kept.insert(
                    key,
                    KeptRow {
                        node_id: node_id.clone(),
                        unit,
                        rollup,
                    },
                );
                if let Some(item) = item {
                    mapped
                        .entry(item.id.clone())
                        .or_default()
                        .push((rule.sign, node_id));
                }
            }
        }

        for (index, column) in mapping.columns.iter().enumerate() {
            if !columns.used.contains(&index) {
                problems.push(format!(
                    "mapping column {} is not in the source table",
                    column.describe()
                ));
            }
        }
        for row in &mapping.rows {
            if !used.contains(&row.key()) {
                problems.push(format!(
                    "mapping row {} is not in the source table",
                    row.describe()
                ));
            }
            let Some(total) = kept.get(&row.key()).filter(|_| !row.total_of.is_empty()) else {
                continue;
            };
            let mut children = Vec::new();
            for child in &row.total_of {
                let (source, occurrence, sign) = child.parts();
                let name = describe_row(source, &row.section, occurrence);
                let key = (fold_label(&row.section), fold_label(source), occurrence);
                match kept.get(&key) {
                    None if used.contains(&key) => problems.push(format!(
                        "total row {} names child {name}, which the mapping ignores",
                        row.describe()
                    )),
                    None => problems.push(format!(
                        "total row {} names child {name}, which is not a row of its section",
                        row.describe()
                    )),
                    Some(child) if child.unit != total.unit || child.rollup != total.rollup => {
                        problems.push(format!(
                            "total row {} and its child {name} differ in unit or in kind",
                            row.describe()
                        ));
                    }
                    Some(child) => children
                        .push(serde_json::json!({ "node": child.node_id.as_str(), "sign": sign })),
                }
            }
            if let Some(position) = imported
                .get_mut(&total.node_id)
                .and_then(|node| node.meta.get_mut("source"))
            {
                position["total_of"] = children.into();
            }
        }
        problems.extend(reader.into_problems());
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
        assert_eq!(id("D&A (1)", 1), "src.income.d_a");
        assert_eq!(id("Revenue¹", 1), "src.income.revenue");
        assert_eq!(id("Other", 2), "src.income.other_2");
        assert_eq!(id("2024 bonus", 1), "src.income._2024_bonus");
        assert_eq!(id("Umsatzerlöse", 1), "src.income.umsatzerlöse");
        assert_eq!(id("", 1), "src.income._");
        assert_eq!(
            source_node_id("Balance Sheet (FY24)", "Other", 1),
            "src.balance_sheet_fy24.other"
        );
    }
}
