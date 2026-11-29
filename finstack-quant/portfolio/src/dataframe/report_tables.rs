//! Typed tables for portfolio reports.

use crate::attribution::{PortfolioAttribution, ReconciliationReport};
use crate::brinson::{BrinsonPeriodResult, CarinoLinkedAttribution, SectorEffect};
use crate::factor_brinson::FactorBrinsonResult;
use crate::factor_model::{StressPnl, WhatIfResult};
use crate::fi_attribution::{FiAttributionResult, FiCarinoLinkedResult};
use crate::grid_attribution::{GridAttributionResult, GridCarinoLinkedResult};
use crate::margin::{NettingSetMargin, PortfolioMarginResult};
use crate::materialization::MaterializationReport;
use crate::metrics::PortfolioMetrics;
use crate::optimization::{PortfolioOptimizationResult, TradeSpec};
use crate::performance::LinkedReturn;
use crate::primitive::PortfolioPrimitiveExposureReport;
use crate::replay::ReplayResult;
use crate::scenarios::{ScenarioPnl, ScenarioPnlBatchItem};
use crate::types::PositionId;
use crate::{
    allocation::WeightAllocationResult,
    excess_return::{DurationCellTable, ExcessReturnResult},
};
use finstack_quant_attribution::PnlAttribution;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData as ColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations::metrics::MetricId;
use indexmap::IndexMap;
use std::iter::repeat_n;

// These reports have nullable column schemas. For floats, missing or
// non-finite observations occupy Arrow null slots.
fn text_column(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(
        name,
        ColumnData::NullableString(values.into_iter().map(Some).collect()),
    )
}

fn boolean_column(name: &str, values: impl IntoIterator<Item = bool>) -> TableColumn {
    TableColumn::new(
        name,
        ColumnData::NullableBoolean(values.into_iter().map(Some).collect()),
    )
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

fn brinson_sector_table(rows: &[SectorEffect]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            text_column("sector", rows.iter().map(|row| row.sector.clone())),
            TableColumn::nullable_finite_f64("allocation", rows.iter().map(|row| row.allocation)),
            TableColumn::nullable_finite_f64("selection", rows.iter().map(|row| row.selection)),
            TableColumn::nullable_finite_f64("interaction", rows.iter().map(|row| row.interaction)),
            TableColumn::nullable_finite_f64("total", rows.iter().map(|row| row.total)),
        ],
        IndexMap::new(),
    )
}

impl BrinsonPeriodResult {
    /// Export the period's Brinson effects as decimal returns in sector order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        brinson_sector_table(&self.sectors)
    }
}

impl CarinoLinkedAttribution {
    /// Export the compounded attribution effects as decimal returns in sector order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        brinson_sector_table(&self.linked_sectors)
    }
}

impl FactorBrinsonResult {
    /// Export active loadings, factor returns and contributions in factor order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.factor_contributions;
        TableEnvelope::new(
            vec![
                text_column("factor", rows.iter().map(|row| row.factor.clone())),
                TableColumn::nullable_finite_f64(
                    "active_loading",
                    rows.iter().map(|row| row.active_loading),
                ),
                TableColumn::nullable_finite_f64(
                    "factor_return",
                    rows.iter().map(|row| row.factor_return),
                ),
                TableColumn::nullable_finite_f64(
                    "contribution",
                    rows.iter().map(|row| row.contribution),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Export specific returns, active weights and contributions in asset order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_asset_contributions_table(&self) -> Result<TableEnvelope> {
        let rows = &self.asset_contributions;
        TableEnvelope::new(
            vec![
                text_column("asset", rows.iter().map(|row| row.asset.clone())),
                TableColumn::nullable_finite_f64(
                    "specific_return",
                    rows.iter().map(|row| row.specific_return),
                ),
                TableColumn::nullable_finite_f64(
                    "active_weight",
                    rows.iter().map(|row| row.active_weight),
                ),
                TableColumn::nullable_finite_f64(
                    "contribution",
                    rows.iter().map(|row| row.contribution),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl FiAttributionResult {
    /// Export the period's Campisi effects, weights, and observed decimal returns in sector order.
    ///
    /// Observed portfolio or benchmark returns are null when that side has no realized return.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.sectors;
        TableEnvelope::new(
            vec![
                text_column("sector", rows.iter().map(|row| row.sector.clone())),
                TableColumn::nullable_finite_f64(
                    "portfolio_weight",
                    rows.iter().map(|row| row.portfolio_weight),
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_weight",
                    rows.iter().map(|row| row.benchmark_weight),
                ),
                TableColumn::nullable_finite_f64(
                    "portfolio_return",
                    rows.iter().map(|row| row.portfolio_return),
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_return",
                    rows.iter().map(|row| row.benchmark_return),
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_comparator",
                    rows.iter().map(|row| row.benchmark_comparator),
                ),
                TableColumn::nullable_finite_f64(
                    "allocation",
                    rows.iter().map(|row| row.allocation),
                ),
                TableColumn::nullable_finite_f64(
                    "active_carry",
                    rows.iter().map(|row| row.active_carry),
                ),
                TableColumn::nullable_finite_f64(
                    "active_treasury",
                    rows.iter().map(|row| row.active_treasury),
                ),
                TableColumn::nullable_finite_f64(
                    "active_spread",
                    rows.iter().map(|row| row.active_spread),
                ),
                TableColumn::nullable_finite_f64("residual", rows.iter().map(|row| row.residual)),
                TableColumn::nullable_finite_f64(
                    "total_active",
                    rows.iter().map(|row| row.total_active),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl FiCarinoLinkedResult {
    /// Export the linked Campisi effects as decimal returns in sector order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.linked_sectors;
        TableEnvelope::new(
            vec![
                text_column("sector", rows.iter().map(|row| row.sector.clone())),
                TableColumn::nullable_finite_f64(
                    "allocation",
                    rows.iter().map(|row| row.allocation),
                ),
                TableColumn::nullable_finite_f64(
                    "active_carry",
                    rows.iter().map(|row| row.active_carry),
                ),
                TableColumn::nullable_finite_f64(
                    "active_treasury",
                    rows.iter().map(|row| row.active_treasury),
                ),
                TableColumn::nullable_finite_f64(
                    "active_spread",
                    rows.iter().map(|row| row.active_spread),
                ),
                TableColumn::nullable_finite_f64("residual", rows.iter().map(|row| row.residual)),
                TableColumn::nullable_finite_f64(
                    "total_active",
                    rows.iter().map(|row| row.total_active),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl GridAttributionResult {
    /// Export per-cell weights, benchmark returns, and curve effects in first-appearance order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.curve_effects;
        TableEnvelope::new(
            vec![
                text_column("cell", rows.iter().map(|row| row.cell.clone())),
                TableColumn::nullable_finite_f64(
                    "portfolio_weight",
                    rows.iter().map(|row| row.portfolio_weight),
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_weight",
                    rows.iter().map(|row| row.benchmark_weight),
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_cell_return",
                    rows.iter().map(|row| row.benchmark_cell_return),
                ),
                TableColumn::nullable_finite_f64(
                    "curve_effect",
                    rows.iter().map(|row| row.curve_effect),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Export allocation and selection effects within each cell in first-appearance order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_sector_effects_table(&self) -> Result<TableEnvelope> {
        let rows = &self.sector_effects;
        TableEnvelope::new(
            vec![
                text_column("cell", rows.iter().map(|row| row.cell.clone())),
                text_column("sector", rows.iter().map(|row| row.sector.clone())),
                TableColumn::nullable_finite_f64(
                    "allocation_effect",
                    rows.iter().map(|row| row.allocation_effect),
                ),
                TableColumn::nullable_finite_f64(
                    "selection_effect",
                    rows.iter().map(|row| row.selection_effect),
                ),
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
        let money = |name, value: Money| TableColumn::nullable_finite_f64(name, [value.amount()]);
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
                TableColumn::nullable_finite_f64("total_residual", [self.total_residual]),
                boolean_column("is_reconciled", [self.is_reconciled]),
                TableColumn::nullable_finite_f64("tolerance", [self.tolerance]),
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
                TableColumn::try_nullable_i64("unique_instruments", [self.unique_instruments])?,
                TableColumn::try_nullable_i64("positions", [self.positions])?,
                TableColumn::try_nullable_i64("dependencies", [self.dependencies])?,
                TableColumn::try_nullable_i64("cache_hits", [self.cache_hits])?,
                TableColumn::try_nullable_i64("input_bytes", [self.input_bytes])?,
                boolean_column("truncated", [self.report.truncated]),
                boolean_column("timing_available", [self.timing_available]),
                TableColumn::try_nullable_i64("phase_parse_nanos", [phases.parse])?,
                TableColumn::try_nullable_i64(
                    "phase_validate_versions_nanos",
                    [phases.validate_versions],
                )?,
                TableColumn::try_nullable_i64(
                    "phase_decode_instruments_nanos",
                    [phases.decode_instruments],
                )?,
                TableColumn::try_nullable_i64(
                    "phase_build_positions_nanos",
                    [phases.build_positions],
                )?,
                TableColumn::try_nullable_i64("phase_index_build_nanos", [phases.index_build])?,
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
                TableColumn::nullable_finite_f64(
                    "net_quantity",
                    rows.iter().map(|row| row.net_quantity),
                ),
                TableColumn::nullable_finite_f64(
                    "gross_quantity",
                    rows.iter().map(|row| row.gross_quantity),
                ),
                TableColumn::nullable_finite_f64(
                    "net_value",
                    rows.iter().map(|row| row.net_value.amount()),
                ),
                TableColumn::nullable_finite_f64(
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
                TableColumn::nullable_finite_f64("quantity", rows.iter().map(|row| row.quantity)),
                TableColumn::nullable_finite_f64(
                    "value",
                    rows.iter().map(|row| row.value.amount()),
                ),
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
                TableColumn::nullable_finite_f64(
                    "portfolio_return_compounded",
                    [self.portfolio_return_compounded],
                ),
                TableColumn::nullable_finite_f64(
                    "benchmark_return_compounded",
                    [self.benchmark_return_compounded],
                ),
                TableColumn::nullable_finite_f64("linked_curve", [self.linked_curve]),
                TableColumn::nullable_finite_f64("linked_sector", [self.linked_sector]),
                TableColumn::nullable_finite_f64("linked_selection", [self.linked_selection]),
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
                TableColumn::nullable_finite_f64(
                    "value",
                    steps
                        .iter()
                        .map(|step| step.valuation.total_base_currency.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "daily_mtm_pnl",
                    steps
                        .iter()
                        .map(|step| step.daily_mtm_pnl.as_ref().map(Money::amount)),
                ),
                TableColumn::nullable_finite_f64(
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
        TableColumn::nullable_finite_f64("pnl", positions.values().map(Money::amount)),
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
                TableColumn::nullable_finite_f64(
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
                TableColumn::nullable_finite_f64(
                    "initial_margin",
                    rows.iter().map(|row| row.initial_margin.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "variation_margin",
                    rows.iter().map(|row| row.variation_margin.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "total_margin",
                    rows.iter().map(|row| row.total_margin.amount()),
                ),
                text_column(
                    "currency",
                    rows.iter()
                        .map(|row| row.initial_margin.currency().to_string()),
                ),
                TableColumn::try_nullable_i64(
                    "position_count",
                    rows.iter().map(|row| row.position_count),
                )?,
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

impl WeightAllocationResult {
    /// Export strategy weights, capital allocations, and optional risk diagnostics in strategy order.
    ///
    /// Capital uses the same units as the allocation request. Weights and risk
    /// contributions are fractions, and volatility is in decimal return units.
    /// Missing and non-finite values produce null cells.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.allocations;
        TableEnvelope::new(
            vec![
                text_column("id", rows.iter().map(|row| row.id.clone())),
                TableColumn::nullable_finite_f64("weight", rows.iter().map(|row| row.weight)),
                TableColumn::nullable_finite_f64("capital", rows.iter().map(|row| row.capital)),
                TableColumn::nullable_finite_f64(
                    "volatility",
                    rows.iter().map(|row| row.volatility),
                ),
                TableColumn::nullable_finite_f64(
                    "risk_contribution",
                    rows.iter().map(|row| row.risk_contribution),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl LinkedReturn {
    /// Export one row with cumulative and annualised decimal returns,
    /// the annualisation flag, and the number of linked sub-periods.
    ///
    /// # Errors
    ///
    /// Returns an error if the period count exceeds the signed 64-bit column
    /// range or the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::nullable_finite_f64("cumulative", [self.cumulative]),
                TableColumn::nullable_finite_f64("annualised", [self.annualised]),
                boolean_column("is_annualised", [self.is_annualised]),
                TableColumn::try_nullable_i64("num_periods", [self.num_periods])?,
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioMetrics {
    /// Export the ordered bucket series with totals in portfolio base currency.
    ///
    /// The `components` and `by_entity` text columns contain a JSON array of
    /// bucket labels and a JSON object of entity totals, respectively.
    ///
    /// # Arguments
    ///
    /// * `base` - Base metric identifier, such as `bucketed_dv01`, used to
    ///   select matching aggregated keys. An unmatched base yields no rows.
    ///
    /// # Errors
    ///
    /// Returns an error if a text cell cannot be encoded or the resulting
    /// columns fail table validation.
    pub fn bucketed_table(&self, base: &MetricId) -> Result<TableEnvelope> {
        let rows = self.metric_series(base);
        let components = rows
            .iter()
            .map(|row| serde_json::to_string(&row.components))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| Error::Validation(error.to_string()))?;
        let by_entity = rows
            .iter()
            .map(|row| serde_json::to_string(row.by_entity))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| Error::Validation(error.to_string()))?;
        TableEnvelope::new(
            vec![
                text_column("components", components),
                TableColumn::nullable_finite_f64("total", rows.iter().map(|row| row.total)),
                text_column("by_entity", by_entity),
            ],
            IndexMap::new(),
        )
    }
}

impl DurationCellTable {
    /// Export duration cells in curve order with bounds in years, decimal
    /// base returns, and a flag distinguishing observed from filled returns.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.cells;
        TableEnvelope::new(
            vec![
                text_column("label", rows.iter().map(|row| row.label.clone())),
                TableColumn::nullable_finite_f64("lower", rows.iter().map(|row| row.lower)),
                TableColumn::nullable_finite_f64("upper", rows.iter().map(|row| row.upper)),
                TableColumn::nullable_finite_f64(
                    "base_return",
                    rows.iter().map(|row| row.base_return),
                ),
                boolean_column("observed", rows.iter().map(|row| row.observed)),
            ],
            IndexMap::new(),
        )
    }
}

impl ExcessReturnResult {
    /// Export each position's matched duration cell, decimal base return,
    /// and decimal excess return in input position order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.positions;
        TableEnvelope::new(
            vec![
                text_column("id", rows.iter().map(|row| row.id.clone())),
                text_column("cell", rows.iter().map(|row| row.cell.clone())),
                TableColumn::nullable_finite_f64(
                    "base_return",
                    rows.iter().map(|row| row.base_return),
                ),
                TableColumn::nullable_finite_f64(
                    "excess_return",
                    rows.iter().map(|row| row.excess_return),
                ),
            ],
            IndexMap::new(),
        )
    }
}

fn trade_table(rows: &[TradeSpec]) -> Result<TableEnvelope> {
    let trade_types = rows
        .iter()
        .map(|row| serde_label(&row.trade_type))
        .collect::<Result<Vec<_>>>()?;
    let directions = rows
        .iter()
        .map(|row| serde_label(&row.direction))
        .collect::<Result<Vec<_>>>()?;
    TableEnvelope::new(
        vec![
            text_column(
                "position_id",
                rows.iter().map(|row| row.position_id.to_string()),
            ),
            text_column(
                "instrument_id",
                rows.iter().map(|row| row.instrument_id.clone()),
            ),
            text_column("trade_type", trade_types),
            TableColumn::nullable_finite_f64(
                "current_quantity",
                rows.iter().map(|row| row.current_quantity),
            ),
            TableColumn::nullable_finite_f64(
                "target_quantity",
                rows.iter().map(|row| row.target_quantity),
            ),
            TableColumn::nullable_finite_f64(
                "delta_quantity",
                rows.iter().map(|row| row.delta_quantity),
            ),
            text_column("direction", directions),
            TableColumn::nullable_finite_f64(
                "current_weight",
                rows.iter().map(|row| row.current_weight),
            ),
            TableColumn::nullable_finite_f64(
                "target_weight",
                rows.iter().map(|row| row.target_weight),
            ),
        ],
        IndexMap::new(),
    )
}

impl TradeSpec {
    /// Export one row with the trade's identifiers, quantities, direction,
    /// and decimal portfolio weights.
    ///
    /// # Errors
    ///
    /// Returns an error if a trade label cannot be encoded or the resulting
    /// columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        trade_table(std::slice::from_ref(self))
    }
}

impl PortfolioOptimizationResult {
    /// Export trades in solution order with the same columns as [`TradeSpec::to_table`].
    /// A result without trades retains all column definitions.
    ///
    /// # Errors
    ///
    /// Returns an error if a trade label cannot be encoded or the resulting
    /// columns fail table validation.
    pub fn to_trade_table(&self) -> Result<TableEnvelope> {
        trade_table(&self.trades)
    }
}
