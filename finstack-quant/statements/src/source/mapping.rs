//! The saved record of how a reported layout maps onto a taxonomy.

use crate::error::{Error, Result};
use crate::taxonomy::{ItemKind, fold_label};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

/// How one borrower's reported layout maps onto a taxonomy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceMapping {
    /// Identifier of the taxonomy the `to` targets belong to (for example
    /// `"corporate"`).
    pub taxonomy: String,

    /// Factor that turns a reported figure into units: `1000` for a document
    /// in thousands. Applies to every row without its own `scale`. A
    /// percentage cell is never scaled.
    #[serde(default = "unit_scale")]
    pub scale: f64,

    /// Currency of the reported figures. When given, every imported
    /// observation is money in this currency unless its row states
    /// `"unit": "scalar"`, and the import sets it as the model's currency
    /// (a model already in another currency rejects the import); when
    /// absent, a plain number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<Currency>,

    /// Date the document was published. Every imported figure takes it as
    /// its availability date, so an evaluation with an observation cutoff
    /// reads the figure only from this date on; a column's own
    /// `available_on` replaces it for that column. A prior-period
    /// comparative is dated here too: it is this document's figure. Absent,
    /// the figures of a column without its own date are not dated, and an
    /// evaluation with an observation cutoff rejects them in actual periods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub available_on: Option<Date>,

    /// How a text cell writes a number. Numeric cells are not affected.
    #[serde(default, skip_serializing_if = "is_default_format")]
    pub number_format: NumberFormat,

    /// What a text cell holding only a dash means. There is no default: a
    /// dash in an imported cell rejects the import until this is stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashMeaning>,

    /// Short names for sections: section id as the table has it (compared
    /// after [`fold_label`]) to the name the rest of the mapping and the
    /// `src.*` node ids use (`"Consolidated Statements of Operations"` to
    /// `"income"`). A section not listed keeps its id.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub sections: IndexMap<String, String>,

    /// How far a tie-out may be off, in units of the document as reported
    /// (`1` in a document in thousands allows one thousand; a row's own
    /// `scale` applies to its rows). Absent means `1`, which covers lines
    /// rounded to the reported unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_out_tolerance: Option<f64>,

    /// One entry per column: its period, or a reason to ignore it. Every
    /// column that holds a cell must be covered.
    pub columns: Vec<MappedColumn>,

    /// One entry per source row. Every row that holds a cell must be listed.
    pub rows: Vec<MappedRow>,
}

/// What one column of the table is: a period, or ignored with a reason.
///
/// The column is named by `header`, or by `section` and `column` for a
/// header that is blank or repeats. A position entry may also state the
/// `header` it expects, so that a later document with another column at that
/// position is not read under this entry. Exactly one of `period` and
/// `ignore` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappedColumn {
    /// The column's header as reported, compared after [`fold_label`]
    /// (`"Dec-24"` is `"Dec 24"`). Without `section` the entry applies to
    /// that header in every section. With `column`, the header the column at
    /// that position must carry: a column with another header does not
    /// match the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,

    /// Position of the column among the section's value columns, counted
    /// from 1. Needs `section`. Without `header` the position alone names
    /// the column, whatever its header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,

    /// Section the entry applies to. An entry with a section takes
    /// precedence over one without, and a position over a header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,

    /// Period identifier the column reports (`"2024"`, `"2025Q2"`). For a
    /// cumulative column, the period it ends on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,

    /// What the column's figures cover. Only with `period`.
    #[serde(default, skip_serializing_if = "is_discrete")]
    pub basis: ColumnBasis,

    /// Date this column's figures were published, in place of the mapping's
    /// `available_on`: for a table assembled from several reports. Only with
    /// `period`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub available_on: Option<Date>,

    /// Why the column is not imported (`"% change"`, a budget column). Its
    /// cells are not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore: Option<String>,
}

/// What the figures of a period column cover.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ColumnBasis {
    /// The period itself: the discrete series.
    #[default]
    Period,
    /// The fiscal year to date, ending on the period. Imported on the
    /// sibling node `<row id>.ytd`.
    Ytd,
    /// The last twelve months, ending on the period. Imported on the sibling
    /// node `<row id>.ltm`.
    Ltm,
}

impl ColumnBasis {
    /// Suffix of the sibling node a cumulative column lands on.
    pub(crate) fn suffix(self) -> Option<&'static str> {
        match self {
            Self::Period => None,
            Self::Ytd => Some("ytd"),
            Self::Ltm => Some("ltm"),
        }
    }
}

/// How a text cell writes a number: the thousands separator and the decimal
/// mark.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    /// Comma groups, dot decimal: `1,234.56`.
    #[default]
    CommaDot,
    /// Dot groups, comma decimal: `1.234,56`.
    DotComma,
    /// Space groups (plain, no-break or thin), comma decimal: `1 234,56`.
    SpaceComma,
}

/// What a text cell holding only a dash means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashMeaning {
    /// A known zero.
    Zero,
    /// No observation.
    Missing,
}

/// What becomes of one source row: mapped to a standard item, kept as an
/// unmapped line, or ignored with a reason.
///
/// Exactly one of `to`, `kind` and `ignore` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappedRow {
    /// The borrower's label. Compared after [`fold_label`], so case and
    /// footnote marks do not matter and punctuation is read as a space.
    pub source: String,

    /// Section the row is in: the section's id, or the name `sections`
    /// gives it.
    pub section: String,

    /// Which row of that label within the section, counted from 1 over
    /// every row, for a label the section repeats (`"Other"`).
    #[serde(default = "first_occurrence", skip_serializing_if = "is_first")]
    pub occurrence: u32,

    /// Taxonomy item the row is part of. Several rows with one target sum
    /// into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,

    /// `1` adds the reported figure to the item and `-1` subtracts it, for a
    /// document that reports the row with the opposite sign to the item's.
    /// Only with `to`.
    #[serde(default = "positive_sign", skip_serializing_if = "is_positive")]
    pub sign: i8,

    /// Scale of this row, replacing the mapping's (`1` for a per-share row
    /// in a document in thousands).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,

    /// Whether a row kept without a target is a flow or a balance. Required
    /// for such a row, because it sets how the line rolls up; a mapped row
    /// takes the kind of its item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ItemKind>,

    /// `scalar` imports this row as plain numbers although the mapping has a
    /// currency, for a row that is not money (headcount, a share count, a
    /// percentage). Absent, the row follows the mapping. A percentage cell
    /// is accepted only on a `scalar` row. A scalar row is still multiplied
    /// by the mapping's scale unless it states its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<RowUnit>,

    /// Why the row is not imported. An ignored row leaves no node and its
    /// cells are not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore: Option<String>,

    /// The rows of the same section this row is the reported total of. A
    /// tie-out compares the row with their signed sum in every period.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub total_of: Vec<TotalChild>,

    /// Why the item this row is mapped to is not compared with its
    /// derivation, for an adjusted figure or one that includes a line with
    /// no standard item. Only with `to`. The exemption and its reason are
    /// listed with the tie-outs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_tie_out: Option<String>,
}

/// One row a total row is the total of: its label, or the label with an
/// occurrence or a sign.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum TotalChild {
    /// A row of the total's section, by label, added to the sum.
    Label(String),
    /// A row of the total's section with an occurrence or a sign.
    Row(TotalChildRow),
}

/// A child of a total row named with an occurrence or a sign.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TotalChildRow {
    /// The child's label, compared after [`fold_label`].
    pub source: String,
    /// Which row of that label within the section, counted from 1.
    #[serde(default = "first_occurrence", skip_serializing_if = "is_first")]
    pub occurrence: u32,
    /// `1` adds the child to the sum and `-1` subtracts it.
    #[serde(default = "positive_sign", skip_serializing_if = "is_positive")]
    pub sign: i8,
}

impl TotalChild {
    /// The child's label, occurrence and sign.
    pub(crate) fn parts(&self) -> (&str, u32, i8) {
        match self {
            Self::Label(source) => (source, 1, 1),
            Self::Row(row) => (&row.source, row.occurrence, row.sign),
        }
    }
}

/// Unit of one row, where it differs from the mapping's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RowUnit {
    /// A plain number, not money.
    Scalar,
}

fn unit_scale() -> f64 {
    1.0
}

fn first_occurrence() -> u32 {
    1
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_first(occurrence: &u32) -> bool {
    *occurrence == 1
}

fn positive_sign() -> i8 {
    1
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_positive(sign: &i8) -> bool {
    *sign == 1
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_default_format(format: &NumberFormat) -> bool {
    *format == NumberFormat::default()
}

// serde's `skip_serializing_if` passes the field by reference.
fn is_discrete(basis: &ColumnBasis) -> bool {
    *basis == ColumnBasis::Period
}

impl MappedRow {
    /// The row's identity within a table: folded section, folded label,
    /// occurrence.
    pub(crate) fn key(&self) -> (String, String, u32) {
        (
            fold_label(&self.section),
            fold_label(&self.source),
            self.occurrence,
        )
    }

    /// The row as an error message names it.
    pub(crate) fn describe(&self) -> String {
        describe_row(&self.source, &self.section, self.occurrence)
    }
}

/// A row as an error message names it.
pub(crate) fn describe_row(label: &str, section: &str, occurrence: u32) -> String {
    if occurrence == 1 {
        format!("'{label}' (section '{section}')")
    } else {
        format!("'{label}' (section '{section}', occurrence {occurrence})")
    }
}

/// How a mapping entry names its column.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ColumnKey {
    /// By position within one section: folded section, position from 1.
    Position(String, u32),
    /// By header: folded section when the entry names one, folded header.
    Header(Option<String>, String),
}

impl MappedColumn {
    /// The entry's key, when it names its column validly.
    pub(crate) fn key(&self) -> Option<ColumnKey> {
        let section = self.section.as_deref().map(fold_label);
        match (&self.header, self.column, section) {
            (_, Some(column), Some(section)) => Some(ColumnKey::Position(section, column)),
            (Some(header), None, section) => Some(ColumnKey::Header(section, fold_label(header))),
            _ => None,
        }
    }

    /// The entry as an error message names it.
    pub(crate) fn describe(&self) -> String {
        let column = match (&self.header, self.column) {
            (Some(header), Some(column)) => format!("{column} '{header}'"),
            (Some(header), None) => format!("'{header}'"),
            (None, Some(column)) => format!("{column}"),
            (None, None) => "(unnamed)".to_string(),
        };
        match &self.section {
            Some(section) => format!("{column} (section '{section}')"),
            None => column,
        }
    }
}

impl SourceMapping {
    /// Parse and validate a mapping document.
    ///
    /// # Arguments
    ///
    /// * `json` - One [`SourceMapping`] as JSON text. Unknown fields are
    ///   rejected.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for malformed JSON, or the
    /// [`SourceMapping::validate`] error.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let mapping: Self = serde_json::from_str(json)
            .map_err(|error| Error::invalid_input(format!("Invalid source mapping: {error}")))?;
        mapping.validate()?;
        Ok(mapping)
    }

    /// Check the mapping on its own, without a table or a taxonomy.
    ///
    /// # Errors
    ///
    /// Returns one invalid-input error listing every problem:
    ///
    /// - a scale that is not finite or is zero, or a tie-out tolerance that
    ///   is not finite or is negative;
    /// - a section name with no letter or digit, or one two sections share;
    /// - no period column; a column entry that does not name its column by
    ///   `header`, or by `section` with `column`, that does not
    ///   set exactly one of `period` and `ignore`, whose period is not a
    ///   period identifier, that states a basis without a period, whose
    ///   ignore reason is blank, or that repeats another entry;
    /// - a row with no section, an occurrence of zero, a row that does not
    ///   set exactly one of `to`, `kind` and `ignore`, a sign other than `1`
    ///   or `-1` or a sign without `to`, a unit or scale on an ignored row,
    ///   a blank ignore reason, or two entries for one row;
    /// - `total_of` on an ignored row, `no_tie_out` without `to` or with a
    ///   blank reason, or a `total_of` child with an occurrence of zero or a sign
    ///   other than `1` or `-1`, that is the row itself or that is listed
    ///   twice.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Vec::new();
        if !self.scale.is_finite() || self.scale == 0.0 {
            problems.push(format!("scale {} is not a nonzero number", self.scale));
        }
        if self
            .tie_out_tolerance
            .is_some_and(|tolerance| !tolerance.is_finite() || tolerance < 0.0)
        {
            problems.push("tie_out_tolerance is not a number of zero or more".to_string());
        }
        self.check_sections(&mut problems);
        self.check_columns(&mut problems);
        self.check_rows(&mut problems);
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Error::invalid_input(format!(
                "Invalid source mapping: {}",
                problems.join("; ")
            )))
        }
    }

    fn check_sections(&self, problems: &mut Vec<String>) {
        let mut ids = IndexSet::new();
        let mut names = IndexSet::new();
        for (id, name) in &self.sections {
            if fold_label(id).is_empty() || fold_label(name).is_empty() {
                problems.push(format!(
                    "section '{id}' named '{name}': both need a letter or digit"
                ));
            }
            if !ids.insert(fold_label(id)) {
                problems.push(format!("section '{id}' is named more than once"));
            }
            if !names.insert(fold_label(name)) {
                problems.push(format!("two sections are named '{name}'"));
            }
        }
    }

    fn check_columns(&self, problems: &mut Vec<String>) {
        if !self.columns.iter().any(|column| column.period.is_some()) {
            problems.push("no period column is mapped".to_string());
        }
        let mut keys = IndexSet::new();
        for column in &self.columns {
            let name = column.describe();
            match column.key() {
                None => problems.push(format!(
                    "column {name} must be named by 'header', or by 'section' and 'column'"
                )),
                Some(ColumnKey::Header(_, header)) if header.is_empty() => problems.push(format!(
                    "column {name}: a blank header is addressed by 'section' and 'column'"
                )),
                Some(ColumnKey::Position(_, 0)) => {
                    problems.push(format!("column {name}: 'column' counts from 1"));
                }
                Some(key) => {
                    if !keys.insert(key) {
                        problems.push(format!("column {name} is listed more than once"));
                    }
                }
            }
            if column
                .section
                .as_deref()
                .is_some_and(|section| fold_label(section).is_empty())
            {
                problems.push(format!("column {name} has a blank section"));
            }
            if column.period.is_some() == column.ignore.is_some() {
                problems.push(format!(
                    "column {name} must set exactly one of 'period' and 'ignore' (a reason)"
                ));
            }
            if let Some(period) = &column.period
                && let Err(error) = period.parse::<finstack_quant_core::dates::PeriodId>()
            {
                problems.push(format!("column {name} maps to '{period}': {error}"));
            }
            if column.period.is_none() && column.basis != ColumnBasis::Period {
                problems.push(format!("column {name}: a basis applies only to a period"));
            }
            if column.period.is_none() && column.available_on.is_some() {
                problems.push(format!(
                    "column {name}: 'available_on' applies only to a period"
                ));
            }
            if column
                .ignore
                .as_deref()
                .is_some_and(|reason| reason.trim().is_empty())
            {
                problems.push(format!("column {name}: the ignore reason is blank"));
            }
        }
    }

    fn check_rows(&self, problems: &mut Vec<String>) {
        let mut keys = IndexSet::new();
        for row in &self.rows {
            let name = row.describe();
            if fold_label(&row.section).is_empty() {
                problems.push(format!("row {name} has no section"));
            }
            if row.occurrence == 0 {
                problems.push(format!("row {name}: occurrence counts from 1"));
            }
            let outcomes = usize::from(row.to.is_some())
                + usize::from(row.kind.is_some())
                + usize::from(row.ignore.is_some());
            if outcomes != 1 {
                problems.push(format!(
                    "row {name} must set exactly one of 'to' (a standard item), 'kind' (kept \
                     unmapped) and 'ignore' (a reason)"
                ));
            }
            if row.sign != 1 && row.sign != -1 {
                problems.push(format!("row {name}: sign {} is not 1 or -1", row.sign));
            } else if row.sign == -1 && row.to.is_none() {
                problems.push(format!("row {name}: sign applies only to a mapped row"));
            }
            if row
                .scale
                .is_some_and(|scale| !scale.is_finite() || scale == 0.0)
            {
                problems.push(format!("row {name}: scale is not a nonzero number"));
            }
            if row.ignore.is_some() && (row.unit.is_some() || row.scale.is_some()) {
                problems.push(format!("row {name}: an ignored row takes no unit or scale"));
            }
            if row
                .ignore
                .as_deref()
                .is_some_and(|reason| reason.trim().is_empty())
            {
                problems.push(format!("row {name}: the ignore reason is blank"));
            }
            if row.ignore.is_some() && !row.total_of.is_empty() {
                problems.push(format!("row {name}: an ignored row takes no total_of"));
            }
            if row.no_tie_out.is_some() && row.to.is_none() {
                problems.push(format!(
                    "row {name}: no_tie_out applies only to a mapped row"
                ));
            }
            if row
                .no_tie_out
                .as_deref()
                .is_some_and(|reason| reason.trim().is_empty())
            {
                problems.push(format!("row {name}: the no_tie_out reason is blank"));
            }
            let mut children = IndexSet::new();
            for child in &row.total_of {
                let (source, occurrence, sign) = child.parts();
                let child_key = (fold_label(&row.section), fold_label(source), occurrence);
                if occurrence == 0 || (sign != 1 && sign != -1) {
                    problems.push(format!(
                        "row {name}: total_of child '{source}' needs an occurrence from 1 and \
                         a sign of 1 or -1"
                    ));
                } else if child_key == row.key() {
                    problems.push(format!("row {name} is listed as its own total_of child"));
                } else if !children.insert(child_key) {
                    problems.push(format!(
                        "row {name}: total_of lists child '{source}' more than once"
                    ));
                }
            }
            if !keys.insert(row.key()) {
                problems.push(format!("row {name} is listed more than once"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(rows: &str) -> Result<SourceMapping> {
        SourceMapping::from_json_str(&format!(
            r#"{{ "taxonomy": "corporate",
                  "columns": [ {{ "header": "FY2024", "period": "2024" }} ],
                  "rows": {rows} }}"#
        ))
    }

    #[test]
    fn a_mapping_round_trips_without_its_defaults() {
        let mapping = mapping(
            r#"[{ "source": "Sales", "section": "income", "to": "revenue" },
                { "source": "Costs", "section": "income", "to": "cogs", "sign": -1 }]"#,
        )
        .expect("valid mapping");
        assert_eq!(mapping.scale, 1.0);
        assert_eq!(mapping.number_format, NumberFormat::CommaDot);
        assert_eq!(mapping.dash, None);
        assert_eq!(mapping.columns[0].basis, ColumnBasis::Period);
        assert_eq!(mapping.rows[0].occurrence, 1);
        let json = serde_json::to_value(&mapping).expect("serializable");
        assert_eq!(
            json,
            serde_json::json!({
                "taxonomy": "corporate",
                "scale": 1.0,
                "columns": [{ "header": "FY2024", "period": "2024" }],
                "rows": [
                    { "source": "Sales", "section": "income", "to": "revenue" },
                    { "source": "Costs", "section": "income", "to": "cogs", "sign": -1 }
                ]
            })
        );
    }

    #[test]
    fn a_mapping_lists_every_problem() {
        let error = mapping(
            r#"[{ "source": "Sales", "section": "income" },
                { "source": "Costs", "section": "income", "to": "cogs", "sign": 2 },
                { "source": "Other", "section": "income", "kind": "flow", "sign": -1 },
                { "source": "Notes", "section": "income", "ignore": " ", "unit": "scalar" },
                { "source": "SALES.", "section": "Income", "to": "revenue" }]"#,
        )
        .expect_err("invalid mapping")
        .to_string();
        for message in [
            "'Sales' (section 'income') must set exactly one of",
            "sign 2 is not 1 or -1",
            "sign applies only to a mapped row",
            "the ignore reason is blank",
            "an ignored row takes no unit or scale",
            "'SALES.' (section 'Income') is listed more than once",
        ] {
            assert!(error.contains(message), "{message}: {error}");
        }
    }

    #[test]
    fn a_mapping_lists_every_column_and_section_problem() {
        let error = SourceMapping::from_json_str(
            r#"{ "taxonomy": "corporate",
                 "sections": { "Operations": "income", "Income statement": "Income", "-": "x" },
                 "columns": [
                   { "header": "FY2024", "column": 1, "period": "2024" },
                   { "column": 2, "period": "2024" },
                   { "header": " ", "period": "2024" },
                   { "section": "income", "column": 0, "period": "2024" },
                   { "header": "Budget" },
                   { "header": "% change", "ignore": "not a period", "basis": "ytd" },
                   { "header": "FY24", "period": "last year" },
                   { "header": "Dec-24", "period": "2024" },
                   { "header": "dec 24", "ignore": " " } ],
                 "rows": [] }"#,
        )
        .expect_err("invalid mapping")
        .to_string();
        for message in [
            "two sections are named 'Income'",
            "section '-' named 'x': both need a letter or digit",
            "column 1 'FY2024' must be named by 'header', or by 'section' and 'column'",
            "column 2 must be named by",
            "column ' ': a blank header is addressed by 'section' and 'column'",
            "column 0 (section 'income'): 'column' counts from 1",
            "column 'Budget' must set exactly one of 'period' and 'ignore'",
            "column '% change': a basis applies only to a period",
            "column 'FY24' maps to 'last year'",
            "column 'dec 24' is listed more than once",
            "column 'dec 24': the ignore reason is blank",
        ] {
            assert!(error.contains(message), "{message}: {error}");
        }
    }
}
