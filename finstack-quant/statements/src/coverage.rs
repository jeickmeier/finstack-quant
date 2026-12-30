//! What a model covers of its taxonomy and of a metric registry.
//!
//! [`ModelBuilder::coverage`](crate::builder::ModelBuilder::coverage) returns
//! a [`crate::coverage::MappingReport`]. It lists every standard item with where its figures
//! come from, every metric as available, blocked or without data, the source
//! rows kept with no standard home, and warnings about the imported rows. Every status
//! and finding code is a stable snake_case string, and every entry about a
//! source row carries the row's position in its document, so an agent can
//! read the report, correct the mapping and import again.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::table::{TableColumn, TableEnvelope};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Coverage of a model under construction: its taxonomy items, the metrics
/// of a registry, and the source rows behind them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappingReport {
    /// Identifier of the builder's taxonomy; absent when it has none, in
    /// which case `items` is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taxonomy: Option<String>,

    /// Every item of the taxonomy, in taxonomy order.
    pub items: Vec<ItemCoverage>,

    /// Every metric of the registry, in registry order.
    pub metrics: Vec<MetricCoverage>,

    /// Imported source rows kept with no standard item, in import order.
    pub unmapped: Vec<SourceRowRef>,

    /// Warnings about the imported rows. None changes a number.
    pub findings: Vec<MappingFinding>,
}

/// Where the figures of one taxonomy item come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemCoverage {
    /// Item identifier, which is also the node id.
    pub id: String,

    /// Item display name.
    pub name: String,

    /// Where the item's figures come from.
    pub status: ItemStatus,

    /// Source rows mapped to the item, in mapping order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<SourceRowRef>,

    /// Periods in which every mapped row holds a reported figure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<String>")]
    pub reported_periods: Vec<PeriodId>,

    /// The derivation formula the item falls back to, when all its inputs
    /// are defined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derivation: Option<String>,

    /// Periods in which the item takes its derivation: no reported figure
    /// and no forecast of its own applies. Whether the derivation has a
    /// value there depends on its inputs in that period.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<String>")]
    pub derived_periods: Vec<PeriodId>,

    /// Nodes holding the mapped rows' cumulative figures (`.ytd`, `.ltm`),
    /// which the item does not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cumulative: Vec<String>,

    /// For a `missing` item with a derivation: the undefined items the
    /// derivation chain bottoms out in. Defining them, or the item itself,
    /// makes the item resolve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,

    /// For a `missing` item: the metrics that are blocked for want of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<String>,
}

/// Where a taxonomy item's figures come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    /// Mapped from source rows that hold a figure in at least one period.
    Reported,
    /// Not reported in any period; computed by the item's derivation.
    Derived,
    /// A node the model defines itself under the item's id.
    Defined,
    /// The item resolves, but nothing it reads holds a figure in any
    /// period, as with a row reported only year to date.
    NoData,
    /// The model has no node for the item.
    Missing,
}

/// Whether a registry metric can be computed on the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricCoverage {
    /// Qualified metric identifier, such as `fin.gross_margin`.
    pub id: String,

    /// Metric display name.
    pub name: String,

    /// Whether the metric resolves and has figures to read.
    pub status: MetricStatus,

    /// For a `blocked` metric: every input its formula reads that the model
    /// does not define.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<MissingInput>,

    /// For a `no_data` metric: the items or nodes it reads, directly or
    /// through other formulas, that hold no figure in any period.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_data: Vec<String>,
}

/// Whether a metric can be computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricStatus {
    /// Every reference resolves. A period with a missing input still
    /// evaluates to no value.
    Available,
    /// Every reference resolves, but an input holds no figure in any
    /// period, so the metric has no value anywhere.
    NoData,
    /// The formula reads something the model does not define.
    /// `add_available_metrics` leaves the metric out.
    Blocked,
}

/// One undefined input of a blocked metric.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MissingInput {
    /// The identifier the formula reads.
    pub id: String,

    /// When `id` is a taxonomy item with a derivation, or another blocked
    /// metric: the undefined identifiers that chain bottoms out in. Empty
    /// when `id` has no definition to fall back on and must be defined
    /// itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
}

/// An imported source row and its position in the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceRowRef {
    /// Node holding the row's figures (`src.<section>.<label>`).
    pub node: String,

    /// Section the row is in, under the name the mapping gives it.
    pub section: String,

    /// The row's label as reported.
    pub label: String,

    /// Position of the row in its section, counted from 1.
    pub row: usize,
}

/// A warning about imported rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappingFinding {
    /// What was found.
    pub code: FindingCode,

    /// The finding in words.
    pub message: String,

    /// Taxonomy item concerned, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,

    /// Source rows concerned.
    pub rows: Vec<SourceRowRef>,
}

/// Kind of a [`MappingFinding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    /// An item whose normal sign is positive is negative in every period it
    /// is reported: a likely missed `"sign": -1` in the mapping.
    NegativeItem,
    /// Two rows with the same label hold the same figures in every period:
    /// a row a parser may have repeated across a page break.
    RepeatedRow,
    /// Two rows mapped to one item hold the same figures in every period,
    /// so the item counts one reported figure twice: net income mapped from
    /// the income statement and again from the cash flow statement. Also
    /// one of three or more rows of an item that equals the signed sum of
    /// the others in every period the item is reported (every row holds a
    /// figure), within its tie-out tolerance: a total mapped beside its
    /// lines.
    DoubleCounted,
}

/// The wire name of a snake_case status or code.
fn code<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn joined<T: ToString>(values: &[T]) -> Option<String> {
    (!values.is_empty()).then(|| {
        values
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    })
}

fn row_nodes(rows: &[SourceRowRef]) -> Option<String> {
    let nodes: Vec<&str> = rows.iter().map(|row| row.node.as_str()).collect();
    joined(&nodes)
}

fn table(columns: Vec<TableColumn>) -> finstack_quant_core::Result<TableEnvelope> {
    TableEnvelope::new(columns, IndexMap::new())
}

impl MappingReport {
    /// Items that take their derivation in at least one period.
    pub fn derived(&self) -> impl Iterator<Item = &ItemCoverage> {
        self.items
            .iter()
            .filter(|item| !item.derived_periods.is_empty())
    }

    /// Metrics whose formula reads something the model does not define.
    pub fn blocked(&self) -> impl Iterator<Item = &MetricCoverage> {
        self.metrics
            .iter()
            .filter(|metric| metric.status == MetricStatus::Blocked)
    }

    /// One row per taxonomy item.
    ///
    /// Columns: `item`, `name`, `status`, `rows`, `reported_periods`,
    /// `derivation`, `derived_periods`, `cumulative`, `needs`, `blocks`. A
    /// list is one cell, joined with `", "`; an empty list is null.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn to_items_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let items = &self.items;
        table(vec![
            TableColumn::nullable_string_values("item", items.iter().map(|item| item.id.clone())),
            TableColumn::nullable_string_values("name", items.iter().map(|item| item.name.clone())),
            TableColumn::nullable_string_values(
                "status",
                items.iter().map(|item| code(&item.status)),
            ),
            TableColumn::nullable_string("rows", items.iter().map(|item| row_nodes(&item.rows))),
            TableColumn::nullable_string(
                "reported_periods",
                items.iter().map(|item| joined(&item.reported_periods)),
            ),
            TableColumn::nullable_string(
                "derivation",
                items.iter().map(|item| item.derivation.clone()),
            ),
            TableColumn::nullable_string(
                "derived_periods",
                items.iter().map(|item| joined(&item.derived_periods)),
            ),
            TableColumn::nullable_string(
                "cumulative",
                items.iter().map(|item| joined(&item.cumulative)),
            ),
            TableColumn::nullable_string("needs", items.iter().map(|item| joined(&item.needs))),
            TableColumn::nullable_string("blocks", items.iter().map(|item| joined(&item.blocks))),
        ])
    }

    /// One row per registry metric.
    ///
    /// Columns: `metric`, `name`, `status`, `missing` (the undefined inputs
    /// of a blocked metric), `needs` (what those inputs would resolve from)
    /// and `no_data`. A list is one cell, joined with `", "`; an empty list
    /// is null.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn to_metrics_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let metrics = &self.metrics;
        let needs = |metric: &MetricCoverage| {
            let mut needs: Vec<&str> = Vec::new();
            for input in &metric.missing {
                for need in &input.needs {
                    if !needs.contains(&need.as_str()) {
                        needs.push(need);
                    }
                }
            }
            joined(&needs)
        };
        table(vec![
            TableColumn::nullable_string_values(
                "metric",
                metrics.iter().map(|metric| metric.id.clone()),
            ),
            TableColumn::nullable_string_values(
                "name",
                metrics.iter().map(|metric| metric.name.clone()),
            ),
            TableColumn::nullable_string_values(
                "status",
                metrics.iter().map(|metric| code(&metric.status)),
            ),
            TableColumn::nullable_string(
                "missing",
                metrics.iter().map(|metric| {
                    let ids: Vec<&str> = metric.missing.iter().map(|m| m.id.as_str()).collect();
                    joined(&ids)
                }),
            ),
            TableColumn::nullable_string("needs", metrics.iter().map(needs)),
            TableColumn::nullable_string(
                "no_data",
                metrics.iter().map(|metric| joined(&metric.no_data)),
            ),
        ])
    }

    /// One row per source row kept with no standard item.
    ///
    /// Columns: `node`, `section`, `label`, `row`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a row position does not fit a signed
    /// 64-bit integer.
    pub fn to_unmapped_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let rows = &self.unmapped;
        table(vec![
            TableColumn::nullable_string_values("node", rows.iter().map(|row| row.node.clone())),
            TableColumn::nullable_string_values(
                "section",
                rows.iter().map(|row| row.section.clone()),
            ),
            TableColumn::nullable_string_values("label", rows.iter().map(|row| row.label.clone())),
            TableColumn::try_nullable_i64("row", rows.iter().map(|row| row.row))?,
        ])
    }

    /// One row per finding.
    ///
    /// Columns: `code`, `item`, `rows` (the `src.*` nodes, joined with
    /// `", "`) and `message`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn to_findings_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let findings = &self.findings;
        table(vec![
            TableColumn::nullable_string_values(
                "code",
                findings.iter().map(|finding| code(&finding.code)),
            ),
            TableColumn::nullable_string(
                "item",
                findings.iter().map(|finding| finding.item.clone()),
            ),
            TableColumn::nullable_string(
                "rows",
                findings.iter().map(|finding| row_nodes(&finding.rows)),
            ),
            TableColumn::nullable_string_values(
                "message",
                findings.iter().map(|finding| finding.message.clone()),
            ),
        ])
    }
}
