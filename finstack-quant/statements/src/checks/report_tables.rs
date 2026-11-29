//! Typed columnar projections of statement check reports.

use super::{CheckComparison, CheckReport};
use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;

fn optional_text<R>(rows: &[R], name: &str, value: impl Fn(&R) -> Option<String>) -> TableColumn {
    let values = rows.iter().map(value).collect();
    TableColumn::new(name, TableColumnData::NullableString(values))
}

fn text<R>(rows: &[R], name: &str, value: impl Fn(&R) -> String) -> TableColumn {
    optional_text(rows, name, |row| Some(value(row)))
}

fn labels<R, T: serde::Serialize>(
    rows: &[R],
    name: &str,
    label: impl Fn(&R) -> T,
) -> Result<TableColumn> {
    let values = rows
        .iter()
        .map(|row| serde_label(&label(row)).map(Some))
        .collect::<Result<_>>()?;
    Ok(TableColumn::new(
        name,
        TableColumnData::NullableString(values),
    ))
}

fn amount<R, T: Into<Option<f64>>>(rows: &[R], name: &str, value: impl Fn(&R) -> T) -> TableColumn {
    TableColumn::nullable_finite_f64(name, rows.iter().map(value))
}

fn comparison_currency(comparison: &CheckComparison) -> Option<String> {
    comparison
        .difference
        .as_money()
        .map(|money| money.currency().to_string())
}

impl CheckReport {
    /// Export one summary row per check in declaration order, with its stable
    /// category and outcome labels, evaluation count, and retained finding count.
    ///
    /// # Errors
    ///
    /// Returns an error if a count exceeds the signed 64-bit column range or
    /// the columns cannot form a valid table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.results;
        TableEnvelope::new(
            vec![
                text(rows, "check_id", |row| row.check_id.clone()),
                text(rows, "check_name", |row| row.check_name.clone()),
                labels(rows, "category", |row| row.category)?,
                text(rows, "outcome", |row| row.outcome.as_str().to_owned()),
                TableColumn::try_nullable_i64("evaluated", rows.iter().map(|row| row.evaluated))?,
                TableColumn::try_nullable_i64(
                    "finding_count",
                    rows.iter().map(|row| row.findings.len()),
                )?,
            ],
            Default::default(),
        )
    }

    /// Export retained findings in check and finding order. Periods are
    /// period identifiers, and involved node identifiers are comma-separated.
    /// Materiality and comparison amounts are float views in the compared
    /// units, with a currency code for monetary comparisons. Relative
    /// materiality is a decimal fraction of the recorded reference amount.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns cannot form a valid table.
    pub fn to_findings_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .results
            .iter()
            .flat_map(|result| result.findings.iter().map(move |finding| (result, finding)))
            .collect();
        TableEnvelope::new(
            vec![
                text(&rows, "check_id", |(_, row)| row.check_id.clone()),
                text(&rows, "check_name", |(row, _)| row.check_name.clone()),
                labels(&rows, "category", |(row, _)| row.category)?,
                labels(&rows, "severity", |(_, row)| row.severity)?,
                text(&rows, "message", |(_, row)| row.message.clone()),
                optional_text(&rows, "period", |(_, row)| {
                    row.period.map(|period| period.to_string())
                }),
                text(&rows, "nodes", |(_, row)| {
                    row.nodes
                        .iter()
                        .map(|node| node.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                }),
                amount(&rows, "materiality_absolute", |(_, row)| {
                    row.materiality
                        .as_ref()
                        .map(|materiality| materiality.absolute)
                }),
                amount(&rows, "materiality_relative", |(_, row)| {
                    row.materiality
                        .as_ref()
                        .and_then(|materiality| materiality.relative)
                }),
                amount(&rows, "materiality_reference_value", |(_, row)| {
                    row.materiality
                        .as_ref()
                        .map(|materiality| materiality.reference_value)
                }),
                optional_text(&rows, "materiality_reference_label", |(_, row)| {
                    row.materiality
                        .as_ref()
                        .map(|materiality| materiality.reference_label.clone())
                }),
                amount(&rows, "comparison_actual", |(_, row)| {
                    row.comparison
                        .as_ref()
                        .map(|comparison| comparison.actual.value())
                }),
                amount(&rows, "comparison_expected", |(_, row)| {
                    row.comparison
                        .as_ref()
                        .map(|comparison| comparison.expected.value())
                }),
                amount(&rows, "comparison_tolerance", |(_, row)| {
                    row.comparison
                        .as_ref()
                        .map(|comparison| comparison.tolerance.value())
                }),
                optional_text(&rows, "comparison_currency", |(_, row)| {
                    row.comparison.as_ref().and_then(comparison_currency)
                }),
            ],
            Default::default(),
        )
    }

    /// Export every numeric comparison in check and evaluation order,
    /// including passing comparisons. Values are float views in the compared
    /// units. The tolerance verdict still uses the original typed values.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns cannot form a valid table.
    pub fn to_comparisons_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .results
            .iter()
            .flat_map(|result| {
                result
                    .comparisons
                    .iter()
                    .map(move |comparison| (result, comparison))
            })
            .collect();
        TableEnvelope::new(
            vec![
                text(&rows, "check_id", |(row, _)| row.check_id.clone()),
                text(&rows, "check_name", |(row, _)| row.check_name.clone()),
                labels(&rows, "category", |(row, _)| row.category)?,
                text(&rows, "identity", |(_, row)| row.identity.clone()),
                optional_text(&rows, "period", |(_, row)| {
                    row.period.map(|period| period.to_string())
                }),
                amount(&rows, "actual", |(_, row)| row.actual.value()),
                amount(&rows, "expected", |(_, row)| row.expected.value()),
                amount(&rows, "difference", |(_, row)| row.difference.value()),
                amount(&rows, "tolerance", |(_, row)| row.tolerance.value()),
                optional_text(&rows, "currency", |(_, row)| comparison_currency(row)),
                TableColumn::new(
                    "within_tolerance",
                    TableColumnData::NullableBoolean(
                        rows.iter()
                            .map(|(_, row)| Some(row.within_tolerance()))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}
