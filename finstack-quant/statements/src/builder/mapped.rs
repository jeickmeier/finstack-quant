//! Import of a borrower's reported statements through a source mapping.

use super::model_builder::{ModelBuilder, observation_node};
use super::validation::validate_node_id;
use crate::error::{Error, Result};
use crate::source::cell::{CellError, CellValue, read_cell};
use crate::source::layout::{ColumnEntries, SectionNames, column_is_blank, row_keys};
use crate::source::{
    ColumnBasis, MappedRow, RowUnit, SourceCell, SourceMapping, SourceSection, SourceTable,
    describe_row,
};
use crate::taxonomy::fold_label;
use crate::types::{AmountOrScalar, NodeId, NodeSpec, NodeValueType, RollupMethod};
use finstack_quant_core::dates::{Date, PeriodId};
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

/// What a period column reports: its period, its basis and the column's own
/// publication date.
type ColumnRole = (PeriodId, ColumnBasis, Option<Date>);

/// The role of each column of `section`, `None` for a column that is
/// ignored, empty or in error.
fn resolve_columns(
    columns: &mut ColumnEntries<'_>,
    section: &SourceSection,
    name: &str,
    plan_ids: &IndexSet<PeriodId>,
    problems: &mut Vec<String>,
) -> Vec<Option<ColumnRole>> {
    let folded = fold_label(name);
    let mut by_header: IndexMap<usize, usize> = IndexMap::new();
    let mut seen = IndexSet::new();
    let mut roles = Vec::with_capacity(section.headers.len());
    for (index, header) in section.headers.iter().enumerate() {
        let position = index + 1;
        let label = format!("column {position} '{header}' (section '{name}')");
        let Some((entry_index, entry)) = columns.find(&folded, position, header) else {
            if !column_is_blank(section, index) {
                problems.push(format!("{label} has no entry in the mapping"));
            }
            roles.push(None);
            continue;
        };
        // One header entry dates one column; several ignored columns may
        // share a header.
        if entry.column.is_none()
            && entry.period.is_some()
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
            .map(|period| (period, entry.basis, entry.available_on));
        if let Some((period, basis, _)) = role {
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

/// Reads the cells of one import and collects what it could not read.
struct CellReader<'a> {
    mapping: &'a SourceMapping,
    problems: Vec<String>,
    dashes: Vec<String>,
}

/// An imported row, as a total row's children are checked against it.
struct KeptRow {
    node_id: NodeId,
    /// The standard item the row maps to, when it maps to one.
    item: Option<String>,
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
    ///   a row whose `unit` is `scalar`. A mapping with a currency also sets
    ///   it as the model's currency, as [`currency`](Self::currency) does.
    ///   Each figure read takes its column's `available_on`, or else
    ///   `mapping.available_on`, as its availability date, on the cumulative
    ///   sibling nodes too; with neither, the figure is not dated. A percentage cell (`12.3%`) is the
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
    /// - a mapping currency that differs from the currency the model
    ///   already has;
    /// - a section name the table does not have, or two sections with one
    ///   name;
    /// - a column that holds a cell and has no entry, a header entry with a
    ///   period that names two columns of one section, a column entry the
    ///   table does not have (a position entry whose stated header is not at
    ///   that position among them), a period outside the timeline, or two
    ///   columns of one section with one period and basis;
    /// - a source row that holds a cell and is not listed, a mapping row the
    ///   table does not have, or a target that is not a taxonomy item;
    /// - a `total_of` child that is not a row of the total's section, that
    ///   the mapping ignores, whose unit or kind differs from the total's,
    ///   or that maps to the total's own item, as does a row beneath such a
    ///   child through its own `total_of` (the item would count it twice);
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
        let plan_ids: IndexSet<PeriodId> = plan.iter().map(|period| period.get_id()).collect();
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

        let SectionNames {
            names,
            clashes,
            absent,
        } = SectionNames::new(source, mapping);
        problems.extend(clashes);
        problems.extend(
            absent
                .iter()
                .map(|id| format!("mapping section '{id}' is not in the source table")),
        );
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
            let roles = resolve_columns(
                &mut columns,
                section,
                section_name,
                &plan_ids,
                &mut problems,
            );
            let keys = row_keys(section, section_name);
            for (index, (row, key)) in section.rows.iter().zip(keys).enumerate() {
                let occurrence = key.2;
                let name = describe_row(&row.label, section_name, occurrence);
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
                // Each basis's figures, with the date each was published.
                let mut series: IndexMap<ColumnBasis, (IndexMap<_, _>, IndexMap<_, _>)> =
                    IndexMap::from([(ColumnBasis::Period, Default::default())]);
                for (column, (role, cell)) in roles.iter().zip(&row.cells).enumerate() {
                    let Some((period_id, basis, column_date)) = role else {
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
                    let (values, dates) = series.entry(*basis).or_default();
                    values.insert(*period_id, amount);
                    if let Some(date) = column_date.or(mapping.available_on) {
                        dates.insert(*period_id, date);
                    }
                }

                let rollup = item
                    .map(|item| item.kind)
                    .or(rule.kind)
                    .map(|kind| kind.rollup());
                for (basis, (values, dates)) in series {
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
                    node.availability_dates = dates;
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
                        item: item.map(|item| item.id.clone()),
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
                    Some(child) if total.item.is_some() && child.item == total.item => {
                        problems.push(format!(
                            "total row {} and its child {name} both map to '{}', which would \
                             count the child twice; map the total or its children",
                            row.describe(),
                            total.item.as_deref().unwrap_or_default()
                        ));
                    }
                    Some(child) => children
                        .push(serde_json::json!({ "node": child.node_id.as_str(), "sign": sign })),
                }
            }
            // The same double count through a subtotal: a row beneath one of
            // the total's children that maps to the total's item.
            if let Some(item) = &total.item {
                let child_keys = |rule: &MappedRow| -> Vec<(String, String, u32)> {
                    rule.total_of
                        .iter()
                        .map(|child| {
                            let (source, occurrence, _) = child.parts();
                            (fold_label(&rule.section), fold_label(source), occurrence)
                        })
                        .collect()
                };
                let mut seen: IndexSet<_> = child_keys(row).into_iter().collect();
                let mut next = 0;
                while let Some(key) = seen.get_index(next).cloned() {
                    next += 1;
                    let Some(rule) = rows_by_key.get(&key) else {
                        continue;
                    };
                    for below in child_keys(rule) {
                        if !seen.insert(below.clone()) {
                            continue;
                        }
                        if kept
                            .get(&below)
                            .is_some_and(|kept| kept.item.as_ref() == Some(item))
                            && let Some(lower) = rows_by_key.get(&below)
                        {
                            problems.push(format!(
                                "total row {} and row {}, which it totals through {}, both map \
                                 to '{item}', which would count that row twice; map the total \
                                 or the rows beneath it",
                                row.describe(),
                                lower.describe(),
                                rule.describe()
                            ));
                        }
                    }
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
        let currency = mapping.currency.map(|currency| currency.to_string());
        if let (Some(mapped), Some(model)) = (&currency, self.meta.get("currency"))
            && model.as_str() != Some(mapped)
        {
            problems.push(format!(
                "the mapping is in {mapped} and the model's currency is {model}"
            ));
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
        if let Some(currency) = currency {
            self.meta.insert("currency".to_string(), currency.into());
        }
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
