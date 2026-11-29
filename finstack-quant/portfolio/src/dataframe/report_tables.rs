//! Typed tables for portfolio reports.

use crate::attribution::{PortfolioAttribution, ReconciliationReport};
use crate::factor_model::{StressPnl, WhatIfResult};
use crate::grid_attribution::GridCarinoLinkedResult;
use crate::margin::{NettingSetMargin, PortfolioMarginResult};
use crate::materialization::MaterializationReport;
use crate::primitive::PortfolioPrimitiveExposureReport;
use crate::replay::ReplayResult;
use crate::scenarios::{ScenarioPnl, ScenarioPnlBatchItem};
use crate::types::PositionId;
use finstack_quant_attribution::PnlAttribution;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData as ColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use std::fmt::Display;
use std::iter::repeat_n;

// These reports have nullable column schemas. For floats, missing or
// non-finite observations occupy Arrow null slots.
fn text_column(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(
        name,
        ColumnData::NullableString(values.into_iter().map(Some).collect()),
    )
}

fn optional_float_column(name: &str, values: impl IntoIterator<Item = Option<f64>>) -> TableColumn {
    TableColumn::new(
        name,
        ColumnData::NullableFloat64(
            values
                .into_iter()
                .map(|value| value.filter(|number| number.is_finite()))
                .collect(),
        ),
    )
}

fn float_column(name: &str, values: impl IntoIterator<Item = f64>) -> TableColumn {
    optional_float_column(name, values.into_iter().map(Some))
}

fn boolean_column(name: &str, values: impl IntoIterator<Item = bool>) -> TableColumn {
    TableColumn::new(
        name,
        ColumnData::NullableBoolean(values.into_iter().map(Some).collect()),
    )
}

fn integer_column<T: Copy + Display + TryInto<i64>>(
    name: &str,
    values: impl IntoIterator<Item = T>,
) -> Result<TableColumn> {
    let values = values
        .into_iter()
        .map(|value| {
            value.try_into().map(Some).map_err(|_| {
                Error::Validation(format!(
                    "column '{name}' expected int64 or null, got {value}"
                ))
            })
        })
        .collect::<Result<_>>()?;
    Ok(TableColumn::new(name, ColumnData::NullableInt64(values)))
}

impl WhatIfResult {
    /// Export absolute and relative factor contribution changes in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "factor_id",
                    ColumnData::String(
                        self.delta
                            .iter()
                            .map(|row| row.factor_id.to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "absolute_change",
                    ColumnData::Float64(self.delta.iter().map(|row| row.absolute_change).collect()),
                ),
                TableColumn::new(
                    "relative_change",
                    ColumnData::Float64(self.delta.iter().map(|row| row.relative_change).collect()),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl StressPnl {
    /// Export each position's stressed-minus-base P&L in portfolio base currency.
    ///
    /// Rows retain the order of the report.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let (position_ids, pnl) = self
            .position_pnl
            .iter()
            .map(|(id, pnl)| (id.to_string(), *pnl))
            .unzip();
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new("pnl", ColumnData::Float64(pnl)),
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioAttribution {
    /// Export one row with the factor P&L amounts in portfolio base currency.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let money = |name, value: Money| float_column(name, [value.amount()]);
        TableEnvelope::new(
            vec![
                text_column("currency", [self.total_pnl.currency().to_string()]),
                money("total_pnl", self.total_pnl),
                money("carry", self.carry),
                money("rates_curves_pnl", self.rates_curves_pnl),
                money("credit_curves_pnl", self.credit_curves_pnl),
                money("inflation_curves_pnl", self.inflation_curves_pnl),
                money("correlations_pnl", self.correlations_pnl),
                money("fx_pnl", self.fx_pnl),
                money("fx_translation_pnl", self.fx_translation_pnl),
                money("cross_factor_pnl", self.cross_factor_pnl),
                money("vol_pnl", self.vol_pnl),
                money("model_params_pnl", self.model_params_pnl),
                money("market_scalars_pnl", self.market_scalars_pnl),
                money("residual", self.residual),
                boolean_column("result_invalid", [self.result_invalid]),
            ],
            IndexMap::new(),
        )
    }

    /// Export one wide attribution row per position, in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if a position's attribution has inconsistent currencies
    /// or its repricing count exceeds the signed 64-bit table column range.
    pub fn to_position_table(&self) -> Result<TableEnvelope> {
        let mut table = PnlAttribution::compare(self.by_position.values())?;
        table.columns.insert(
            0,
            text_column(
                "position_id",
                self.by_position.keys().map(ToString::to_string),
            ),
        );
        Ok(table)
    }
}

impl ReconciliationReport {
    /// Export one row with the residual, pass flag and tolerance.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                float_column("total_residual", [self.total_residual]),
                boolean_column("is_reconciled", [self.is_reconciled]),
                float_column("tolerance", [self.tolerance]),
            ],
            IndexMap::new(),
        )
    }
}

impl MaterializationReport {
    /// Export materialization counters and per-phase durations in nanoseconds.
    ///
    /// # Errors
    ///
    /// Returns an error when a counter or duration exceeds the signed 64-bit
    /// table column range or the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let phases = &self.phase_nanos;
        TableEnvelope::new(
            vec![
                integer_column("unique_instruments", [self.unique_instruments])?,
                integer_column("positions", [self.positions])?,
                integer_column("dependencies", [self.dependencies])?,
                integer_column("cache_hits", [self.cache_hits])?,
                integer_column("input_bytes", [self.input_bytes])?,
                boolean_column("truncated", [self.report.truncated]),
                boolean_column("timing_available", [self.timing_available]),
                integer_column("phase_parse_nanos", [phases.parse])?,
                integer_column("phase_validate_versions_nanos", [phases.validate_versions])?,
                integer_column(
                    "phase_decode_instruments_nanos",
                    [phases.decode_instruments],
                )?,
                integer_column("phase_build_positions_nanos", [phases.build_positions])?,
                integer_column("phase_index_build_nanos", [phases.index_build])?,
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioPrimitiveExposureReport {
    /// Export quantities and values by primitive instrument in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.aggregates;
        TableEnvelope::new(
            vec![
                text_column(
                    "instrument_id",
                    rows.iter().map(|row| row.instrument_id.to_string()),
                ),
                text_column(
                    "instrument_type",
                    rows.iter().map(|row| row.instrument_type.clone()),
                ),
                float_column("net_quantity", rows.iter().map(|row| row.net_quantity)),
                float_column("gross_quantity", rows.iter().map(|row| row.gross_quantity)),
                float_column("net_value", rows.iter().map(|row| row.net_value.amount())),
                float_column(
                    "gross_value",
                    rows.iter().map(|row| row.gross_value.amount()),
                ),
                text_column(
                    "currency",
                    rows.iter().map(|row| row.net_value.currency().to_string()),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Export path-level quantities and values in report order.
    ///
    /// The path column joins the instrument and leg identifiers with slashes.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_paths_table(&self) -> Result<TableEnvelope> {
        let rows = &self.paths;
        TableEnvelope::new(
            vec![
                text_column(
                    "position_id",
                    rows.iter().map(|row| row.position_id.to_string()),
                ),
                text_column("path", rows.iter().map(|row| row.path.join("/"))),
                text_column(
                    "instrument_id",
                    rows.iter().map(|row| row.instrument_id.to_string()),
                ),
                text_column(
                    "instrument_type",
                    rows.iter().map(|row| row.instrument_type.clone()),
                ),
                float_column("quantity", rows.iter().map(|row| row.quantity)),
                float_column("value", rows.iter().map(|row| row.value.amount())),
                text_column(
                    "currency",
                    rows.iter().map(|row| row.value.currency().to_string()),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl GridCarinoLinkedResult {
    /// Export compounded returns and linked grid attribution effects in one row.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                float_column(
                    "portfolio_return_compounded",
                    [self.portfolio_return_compounded],
                ),
                float_column(
                    "benchmark_return_compounded",
                    [self.benchmark_return_compounded],
                ),
                float_column("linked_curve", [self.linked_curve]),
                float_column("linked_sector", [self.linked_sector]),
                float_column("linked_selection", [self.linked_selection]),
            ],
            IndexMap::new(),
        )
    }
}

impl ReplayResult {
    /// Export the replay steps in report order with ISO dates and base-currency P&L.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let steps = &self.steps;
        TableEnvelope::new(
            vec![
                text_column("date", steps.iter().map(|step| step.date.to_string())),
                float_column(
                    "value",
                    steps
                        .iter()
                        .map(|step| step.valuation.total_base_currency.amount()),
                ),
                optional_float_column(
                    "daily_mtm_pnl",
                    steps
                        .iter()
                        .map(|step| step.daily_mtm_pnl.as_ref().map(Money::amount)),
                ),
                optional_float_column(
                    "cumulative_mtm_pnl",
                    steps
                        .iter()
                        .map(|step| step.cumulative_mtm_pnl.as_ref().map(Money::amount)),
                ),
            ],
            IndexMap::new(),
        )
    }
}

fn scenario_pnl_columns(positions: &IndexMap<PositionId, Money>) -> [TableColumn; 2] {
    [
        text_column("position_id", positions.keys().map(ToString::to_string)),
        float_column("pnl", positions.values().map(Money::amount)),
    ]
}

impl ScenarioPnl {
    /// Export the per-position P&L ladder in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            Vec::from(scenario_pnl_columns(&self.by_position)),
            IndexMap::new(),
        )
    }
}

impl ScenarioPnlBatchItem {
    /// Export the P&L ladder with the owning scenario ID on every row.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let positions = &self.pnl.by_position;
        let [position_id, pnl] = scenario_pnl_columns(positions);
        TableEnvelope::new(
            vec![
                text_column(
                    "scenario_id",
                    repeat_n(self.scenario_id.clone(), positions.len()),
                ),
                position_id,
                pnl,
            ],
            IndexMap::new(),
        )
    }
}

impl NettingSetMargin {
    /// Export initial-margin amounts in ascending risk-class order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut rows: Vec<_> = self.im_breakdown.iter().collect();
        rows.sort_unstable_by_key(|&(risk_class, _)| risk_class);
        TableEnvelope::new(
            vec![
                text_column(
                    "netting_set_id",
                    repeat_n(self.netting_set_id.to_string(), rows.len()),
                ),
                text_column("risk_class", rows.iter().map(|(risk, _)| (*risk).clone())),
                float_column(
                    "initial_margin",
                    rows.iter().map(|(_, amount)| amount.amount()),
                ),
                text_column(
                    "currency",
                    rows.iter().map(|(_, amount)| amount.currency().to_string()),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioMarginResult {
    /// Export margin amounts and diagnostics in canonical netting-set order.
    ///
    /// # Errors
    ///
    /// Returns an error when a position count exceeds the signed 64-bit table
    /// column range or the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = self.netting_sets_sorted();
        TableEnvelope::new(
            vec![
                text_column(
                    "netting_set_id",
                    rows.iter().map(|row| row.netting_set_id.to_string()),
                ),
                TableColumn::new(
                    "csa_id",
                    ColumnData::NullableString(rows.iter().map(|row| row.csa_id.clone()).collect()),
                ),
                boolean_column("is_cleared", rows.iter().map(|row| row.is_cleared())),
                float_column(
                    "initial_margin",
                    rows.iter().map(|row| row.initial_margin.amount()),
                ),
                float_column(
                    "variation_margin",
                    rows.iter().map(|row| row.variation_margin.amount()),
                ),
                float_column(
                    "total_margin",
                    rows.iter().map(|row| row.total_margin.amount()),
                ),
                text_column(
                    "currency",
                    rows.iter()
                        .map(|row| row.initial_margin.currency().to_string()),
                ),
                integer_column("position_count", rows.iter().map(|row| row.position_count))?,
                text_column(
                    "im_methodology",
                    rows.iter().map(|row| row.im_methodology.to_string()),
                ),
                boolean_column("is_approximate", rows.iter().map(|row| row.is_approximate)),
            ],
            IndexMap::new(),
        )
    }
}
