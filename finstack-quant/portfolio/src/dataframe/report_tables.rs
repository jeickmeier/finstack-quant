//! Typed tables for portfolio reports.

use crate::Portfolio;
use crate::attribution::{PortfolioAttribution, ReconciliationReport};
use crate::brinson::{BrinsonPeriodResult, CarinoLinkedAttribution, SectorEffect};
use crate::cashflows::PortfolioCashflows;
use crate::factor_brinson::FactorBrinsonResult;
use crate::factor_model::{
    CreditVolReport, FactorAssignmentReport, PositionVolContribution, StressPnl, WhatIfResult,
};
use crate::fi_attribution::{FiAttributionResult, FiCarinoLinkedResult};
use crate::frtb::{CsrQuoteDelta, GirrQuoteDelta, PortfolioFrtbSensitivitiesResult};
use crate::grid_attribution::{GridAttributionResult, GridCarinoLinkedResult};
use crate::margin::{NettingSetMargin, PortfolioMarginResult};
use crate::materialization::MaterializationReport;
use crate::metrics::PortfolioMetrics;
use crate::optimization::{PortfolioOptimizationResult, TradeSpec};
use crate::performance::LinkedReturn;
use crate::position::PositionUnit;
use crate::primitive::PortfolioPrimitiveExposureReport;
use crate::replay::{ReplayResult, ReplaySummary};
use crate::scenarios::{ScenarioPnl, ScenarioPnlBatchItem};
use crate::sensitivity::FactorPnlProfile;
use crate::types::PositionId;
use crate::valuation::PortfolioValuation;
use crate::{
    allocation::WeightAllocationResult,
    excess_return::{DurationCellTable, ExcessReturnResult},
};
use finstack_quant_attribution::PnlAttribution;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData as ColumnData, TableEnvelope};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations::metrics::MetricId;
use indexmap::{IndexMap, IndexSet};
use std::collections::HashMap;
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
                    ColumnData::NullableFloat64(
                        self.delta.iter().map(|row| row.relative_change).collect(),
                    ),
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

/// Factor P&L columns of [`PortfolioAttribution::to_table`], one row per attribution.
fn attribution_columns(rows: &[&PortfolioAttribution]) -> Vec<TableColumn> {
    let money = |name, value: fn(&PortfolioAttribution) -> Money| {
        TableColumn::nullable_finite_f64(name, rows.iter().map(|row| value(row).amount()))
    };
    vec![
        text_column(
            "currency",
            rows.iter().map(|row| row.total_pnl.currency().to_string()),
        ),
        money("total_pnl", |a| a.total_pnl),
        money("carry", |a| a.carry),
        money("rates_curves_pnl", |a| a.rates_curves_pnl),
        money("credit_curves_pnl", |a| a.credit_curves_pnl),
        money("inflation_curves_pnl", |a| a.inflation_curves_pnl),
        money("correlations_pnl", |a| a.correlations_pnl),
        money("fx_pnl", |a| a.fx_pnl),
        money("fx_translation_pnl", |a| a.fx_translation_pnl),
        money("cross_factor_pnl", |a| a.cross_factor_pnl),
        money("vol_pnl", |a| a.vol_pnl),
        money("model_params_pnl", |a| a.model_params_pnl),
        money("market_scalars_pnl", |a| a.market_scalars_pnl),
        money("residual", |a| a.residual),
        boolean_column("result_invalid", rows.iter().map(|row| row.result_invalid)),
    ]
}

impl PortfolioAttribution {
    /// Export one row with the factor P&L amounts in portfolio base currency.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::compare([self])
    }

    /// Export several attributions side by side, one row each in input order.
    ///
    /// Columns are those of [`Self::to_table`], so different methods or
    /// orderings of one scenario (parallel against waterfall) can be read
    /// bucket by bucket.
    ///
    /// # Arguments
    ///
    /// * `attributions` - Results in the intended row order, each in its own
    ///   portfolio base currency. An empty input gives the same columns with
    ///   zero rows.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn compare<'a>(attributions: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let rows: Vec<&Self> = attributions.into_iter().collect();
        TableEnvelope::new(attribution_columns(&rows), IndexMap::new())
    }

    /// Export one wide attribution row per position, in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if a position's attribution has inconsistent currencies
    /// or its repricing count exceeds the signed 64-bit table column range.
    pub fn to_position_table(&self) -> Result<TableEnvelope> {
        let (mut columns, metadata) =
            PnlAttribution::compare(self.by_position.values())?.into_parts();
        columns.insert(
            0,
            text_column(
                "position_id",
                self.by_position.keys().map(ToString::to_string),
            ),
        );
        TableEnvelope::new(columns, metadata)
    }
}

impl ReconciliationReport {
    /// Export one row with the closure error, pass flag and tolerance.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::nullable_finite_f64("closure_error", [self.closure_error]),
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
                boolean_column("truncated", [self.report.truncated()]),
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
                TableColumn::nullable_finite_f64(
                    "active_return_compounded",
                    [self.active_return_compounded],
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

impl ReplayResult {
    /// Export the step-over-step factor attribution, one row per step that has
    /// one, in date order.
    ///
    /// Columns: `date` (ISO date of the step's end), then the columns of
    /// [`PortfolioAttribution::to_table`]. The anchor step, steps of a run
    /// without attribution, and steps whose attribution was skipped have no
    /// row, so a `pv_only` or `pv_and_pnl` run gives an empty table.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_attribution_table(&self) -> Result<TableEnvelope> {
        let (dates, rows): (Vec<_>, Vec<_>) = self
            .steps
            .iter()
            .filter_map(|step| {
                step.attribution
                    .as_ref()
                    .map(|attribution| (step.date.to_string(), attribution))
            })
            .unzip();
        let mut columns = vec![text_column("date", dates)];
        columns.extend(attribution_columns(&rows));
        TableEnvelope::new(columns, IndexMap::new())
    }
}

impl ReplaySummary {
    /// Export the replay's aggregate diagnostics as one row.
    ///
    /// Columns: `start_date`, `end_date` (ISO dates), `num_steps`,
    /// `currency` (the portfolio base currency), `start_value`, `end_value`,
    /// `total_mtm_pnl` (base-currency amounts; `total_mtm_pnl` is signed with
    /// losses negative), `max_mtm_drawdown` (non-negative base-currency
    /// `peak - trough` decline), `max_mtm_drawdown_fraction` (non-negative
    /// decimal share of the peak), `max_mtm_drawdown_peak_date`,
    /// `max_mtm_drawdown_trough_date`, and the nullable
    /// `max_mtm_drawdown_fraction_peak_date` and
    /// `max_mtm_drawdown_fraction_trough_date` of the largest relative
    /// drawdown.
    ///
    /// # Errors
    ///
    /// Returns an error if the step count exceeds the signed 64-bit column
    /// range or the columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let date = |name: &str, value: Date| text_column(name, [value.to_string()]);
        let optional_date = |name: &str, value: Option<Date>| {
            TableColumn::new(
                name,
                ColumnData::NullableString(vec![value.map(|d| d.to_string())]),
            )
        };
        let amount =
            |name: &str, value: Money| TableColumn::nullable_finite_f64(name, [value.amount()]);
        let steps = i64::try_from(self.num_steps)
            .map_err(|_| Error::Validation("replay step count exceeds i64".into()))?;
        TableEnvelope::new(
            vec![
                date("start_date", self.start_date),
                date("end_date", self.end_date),
                TableColumn::new("num_steps", ColumnData::Int64(vec![steps])),
                text_column("currency", [self.start_value.currency().to_string()]),
                amount("start_value", self.start_value),
                amount("end_value", self.end_value),
                amount("total_mtm_pnl", self.total_mtm_pnl),
                amount("max_mtm_drawdown", self.max_mtm_drawdown),
                TableColumn::nullable_finite_f64(
                    "max_mtm_drawdown_fraction",
                    [self.max_mtm_drawdown_fraction],
                ),
                date(
                    "max_mtm_drawdown_peak_date",
                    self.max_mtm_drawdown_peak_date,
                ),
                date(
                    "max_mtm_drawdown_trough_date",
                    self.max_mtm_drawdown_trough_date,
                ),
                optional_date(
                    "max_mtm_drawdown_fraction_peak_date",
                    self.max_mtm_drawdown_fraction_peak_date,
                ),
                optional_date(
                    "max_mtm_drawdown_fraction_trough_date",
                    self.max_mtm_drawdown_fraction_trough_date,
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioValuation {
    /// Export the base-currency value of each entity, in valuation order.
    ///
    /// Columns: `entity_id`, `value` (the entity's value in the portfolio
    /// base currency) and `currency` (that base currency). The rows add up to
    /// [`total_base_currency`](Self::total_base_currency).
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_entity_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                text_column("entity_id", self.by_entity.keys().map(ToString::to_string)),
                TableColumn::nullable_finite_f64(
                    "value",
                    self.by_entity.values().map(Money::amount),
                ),
                text_column(
                    "currency",
                    self.by_entity
                        .values()
                        .map(|value| value.currency().to_string()),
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
    /// Returns an error for mixed currencies or invalid table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate_currency()?;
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
    /// Returns an error for inconsistent scenario evidence or invalid columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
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

impl ScenarioPnlBatchItem {
    /// Export a batch of scenario results as one row per scenario, in batch order.
    ///
    /// Columns: `scenario_id`, `scenario_name` (the scenario's display name,
    /// null when it has none), `total` (the book's scenario P&L in base
    /// currency), `warning_count` (nonfatal warnings in the scenario's
    /// application report), then one P&L column per position, named by
    /// position id, in order of first appearance across the batch. A position
    /// absent from a scenario's ladder is null in that row.
    ///
    /// # Arguments
    ///
    /// * `items` - Results of [`crate::scenarios::scenario_pnl`], one per
    ///   scenario, in the order the rows should appear.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent evidence, mixed base currencies,
    /// repeated leading column names or invalid columns.
    pub fn concat<'a>(items: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let items: Vec<&Self> = items.into_iter().collect();
        for item in &items {
            item.validate()?;
            if item.pnl.total.currency() != items[0].pnl.total.currency() {
                return Err(Error::Validation(
                    "scenario P&L table requires one base currency".into(),
                ));
            }
        }
        let positions: IndexSet<&PositionId> = items
            .iter()
            .flat_map(|item| item.pnl.by_position.keys())
            .collect();
        let mut columns = vec![
            text_column(
                "scenario_id",
                items.iter().map(|item| item.scenario_id.clone()),
            ),
            TableColumn::new(
                "scenario_name",
                ColumnData::NullableString(
                    items
                        .iter()
                        .map(|item| item.scenario_name.clone())
                        .collect(),
                ),
            ),
            TableColumn::nullable_finite_f64(
                "total",
                items.iter().map(|item| item.pnl.total.amount()),
            ),
            TableColumn::new(
                "warning_count",
                ColumnData::Int64(
                    items
                        .iter()
                        .map(|item| i64::try_from(item.report.warning_count()).unwrap_or(i64::MAX))
                        .collect(),
                ),
            ),
        ];
        for position in positions {
            columns.push(TableColumn::nullable_finite_f64(
                position.as_str(),
                items
                    .iter()
                    .map(|item| item.pnl.by_position.get(position).map(Money::amount)),
            ));
        }
        TableEnvelope::new(columns, IndexMap::new())
    }
}

impl ScenarioPnlBatchItem {
    /// Export the nonfatal warnings of a batch of scenario results, one row
    /// per warning, scenario by scenario in batch order.
    ///
    /// Columns: `scenario_id`, then the columns of
    /// [`ApplicationReport::to_warnings_table`](finstack_quant_scenarios::ApplicationReport::to_warnings_table):
    /// `kind`, `target` (null when the warning names no single object) and
    /// `message`. A batch that applied cleanly gives an empty table.
    ///
    /// # Arguments
    ///
    /// * `items` - Results of [`crate::scenarios::scenario_pnl`], in the order
    ///   the scenarios should appear.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent scenario evidence or invalid columns.
    pub fn concat_warnings<'a>(items: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let mut rows = Vec::new();
        for item in items {
            item.validate()?;
            rows.extend(
                item.report
                    .warnings
                    .iter()
                    .map(|warning| (item.scenario_id.as_str(), warning)),
            );
        }
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "scenario_id",
                    ColumnData::String(rows.iter().map(|(id, _)| (*id).to_owned()).collect()),
                ),
                TableColumn::new(
                    "kind",
                    ColumnData::String(rows.iter().map(|(_, w)| w.kind().to_owned()).collect()),
                ),
                TableColumn::new(
                    "target",
                    ColumnData::NullableString(
                        rows.iter()
                            .map(|(_, w)| w.target().map(str::to_owned))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "message",
                    ColumnData::String(rows.iter().map(|(_, w)| w.to_string()).collect()),
                ),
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
        TableEnvelope::new(
            vec![
                text_column(
                    "netting_set_id",
                    repeat_n(self.netting_set_id.to_string(), self.im_breakdown.len()),
                ),
                text_column("risk_class", self.im_breakdown.keys().cloned()),
                TableColumn::nullable_finite_f64(
                    "initial_margin",
                    self.im_breakdown.values().map(Money::amount),
                ),
                text_column(
                    "currency",
                    self.im_breakdown
                        .values()
                        .map(|amount| amount.currency().to_string()),
                ),
            ],
            IndexMap::new(),
        )
    }
}

impl GirrQuoteDelta {
    /// Export ordinary GIRR sensitivities in canonical sorted FRTB long format.
    ///
    /// Delegates to [`finstack_quant_margin::regulatory::frtb::FrtbSensitivities::to_table`],
    /// preserving the 11-column FRTB sensitivity schema even when empty.
    ///
    /// # Errors
    ///
    /// Returns an error if sensitivity row conversion or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.sensitivities.to_table()
    }
}

impl CsrQuoteDelta {
    /// Export ordinary CSR sensitivities in canonical sorted FRTB long format.
    ///
    /// Delegates to [`finstack_quant_margin::regulatory::frtb::FrtbSensitivities::to_table`],
    /// preserving the 11-column FRTB sensitivity schema even when empty.
    ///
    /// # Errors
    ///
    /// Returns an error if sensitivity row conversion or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.sensitivities.to_table()
    }
}

impl PortfolioFrtbSensitivitiesResult {
    /// Export combined GIRR and CSR sensitivities in canonical sorted FRTB long format.
    ///
    /// Delegates to [`finstack_quant_margin::regulatory::frtb::FrtbSensitivities::to_table`],
    /// preserving the 11-column FRTB sensitivity schema even when empty.
    ///
    /// # Errors
    ///
    /// Returns an error if sensitivity row conversion or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.sensitivities.to_table()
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
                boolean_column("is_partial", rows.iter().map(|row| row.is_partial())),
            ],
            IndexMap::new(),
        )
    }
}

impl WeightAllocationResult {
    /// Export strategy weights, capital presentation amounts, and optional risk diagnostics in strategy order.
    ///
    /// Capital uses the binary64 presentation view of the exact apportioned
    /// amounts on the wire (`capital_f64`), in units of the allocation request.
    /// Weights and risk contributions are fractions, and volatility is in
    /// decimal return units. Missing and non-finite values produce null cells.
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
                TableColumn::nullable_finite_f64("capital", rows.iter().map(|row| row.capital_f64)),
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
    /// Export one row with start and end dates, cumulative and optional
    /// annualised decimal returns, annualisation and terminal-loss flags, and
    /// the number of linked sub-periods.
    ///
    /// # Errors
    ///
    /// Returns an error if dates, counts, returns or flags are inconsistent,
    /// or if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        TableEnvelope::new(
            vec![
                TableColumn::new("start", ColumnData::Date(vec![self.start])),
                TableColumn::new("end", ColumnData::Date(vec![self.end])),
                TableColumn::nullable_finite_f64("cumulative", [self.cumulative]),
                TableColumn::nullable_finite_f64("annualised", [self.annualised]),
                boolean_column("is_annualised", [self.is_annualised]),
                boolean_column("terminal_loss", [self.terminal_loss]),
                TableColumn::try_nullable_i64("num_periods", [self.num_periods])?,
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioMetrics {
    /// Export the requested metrics per position, one row per position and one
    /// column per metric.
    ///
    /// Rows follow position order. Columns are `position_id`, `currency` (the
    /// position's native currency) and then one nullable number column per
    /// entry of `metric_ids`, named by its canonical key, holding the
    /// position's value of that metric (size-linear measures position-sized in
    /// the native currency, ratios and levels per unit). A position without
    /// that metric (inapplicable, failed or not requested) has a null.
    ///
    /// # Arguments
    ///
    /// * `metric_ids` - Metric keys to show as columns, in column order, such as
    ///   `dv01`, `cs01` or `bucketed_dv01::USD-OIS::10y`.
    ///
    /// # Errors
    ///
    /// Returns an error if a metric key repeats or the resulting columns fail
    /// table validation.
    pub fn to_position_metrics_table(&self, metric_ids: &[MetricId]) -> Result<TableEnvelope> {
        let positions = &self.by_position;
        let mut columns = vec![
            text_column("position_id", positions.keys().map(ToString::to_string)),
            text_column(
                "currency",
                positions
                    .values()
                    .map(|metrics| metrics.currency.to_string()),
            ),
        ];
        for metric_id in metric_ids {
            columns.push(TableColumn::new(
                metric_id.as_str(),
                ColumnData::NullableFloat64(
                    positions
                        .values()
                        .map(|metrics| metrics.metrics.get(metric_id).copied())
                        .collect(),
                ),
            ));
        }
        TableEnvelope::new(columns, IndexMap::new())
    }

    /// Export bucket totals with their reporting currency, basis, horizon and missing holdings.
    ///
    /// The decoded key components after `base` become the text columns
    /// `component_1` ... `component_k`, `k` being the most components any row
    /// has (at least one), with nulls where a row has fewer: for
    /// `bucketed_dv01::USD-OIS::10y`, `component_1` is the curve `USD-OIS` and
    /// `component_2` the tenor `10y`. The metric basis is split into its
    /// `aggregation` and `shock` labels. The `by_entity` text column contains
    /// a JSON object of entity totals.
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
    pub fn to_bucketed_table_long(&self, base: &MetricId) -> Result<TableEnvelope> {
        let rows = self.metric_series(base);
        let width = rows
            .iter()
            .map(|row| row.components.len())
            .max()
            .unwrap_or(0)
            .max(1);
        let component_columns = (0..width).map(|index| {
            TableColumn::new(
                format!("component_{}", index + 1),
                ColumnData::NullableString(
                    rows.iter()
                        .map(|row| row.components.get(index).cloned())
                        .collect(),
                ),
            )
        });
        let by_entity = rows
            .iter()
            .map(|row| serde_json::to_string(&row.by_entity))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| Error::Validation(error.to_string()))?;
        let aggregations = rows
            .iter()
            .map(|row| serde_label(&row.basis.aggregation))
            .collect::<Result<Vec<_>>>()?;
        let shocks = rows
            .iter()
            .map(|row| serde_label(&row.basis.shock))
            .collect::<Result<Vec<_>>>()?;
        let missing = rows
            .iter()
            .map(|row| serde_json::to_string(&row.missing_positions))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| Error::Validation(error.to_string()))?;
        TableEnvelope::new(
            component_columns
                .chain([
                    TableColumn::nullable_finite_f64("total", rows.iter().map(|row| row.total)),
                    text_column("by_entity", by_entity),
                    text_column("aggregation", aggregations),
                    text_column("shock", shocks),
                    TableColumn::new(
                        "currency",
                        ColumnData::NullableString(
                            rows.iter()
                                .map(|row| row.currency.map(|c| c.to_string()))
                                .collect(),
                        ),
                    ),
                    TableColumn::new(
                        "theta_period_days",
                        ColumnData::NullableFloat64(
                            rows.iter().map(|row| row.theta_period_days).collect(),
                        ),
                    ),
                    text_column("missing_positions", missing),
                    boolean_column("complete", rows.iter().map(|row| row.complete)),
                ])
                .collect(),
            IndexMap::new(),
        )
    }

    /// Present a two-level bucket series as a ladder: one row per first key
    /// component and shock, one column per second key component.
    ///
    /// For `bucketed_dv01::USD-OIS::10y` the row is the curve `USD-OIS` and
    /// the column the tenor `10y`. Columns: `component_1`, `shock` (the
    /// basis shock label, e.g. `direct_rate`), then one column per distinct
    /// second component. When every second component parses as a tenor the
    /// columns run from the shortest tenor to the longest; otherwise they keep
    /// first-occurrence order. Each cell is the bucket's `total` in the
    /// metric's units, null where the row has no such bucket. Rows keep
    /// first-occurrence order. Keys with other than two components (for
    /// example a curve-level subtotal) are left out.
    ///
    /// # Arguments
    ///
    /// * `base` - Base metric identifier, such as `bucketed_dv01`. An unmatched
    ///   base yields no rows.
    ///
    /// # Errors
    ///
    /// Returns an error if two buckets share a row and column, a shock label
    /// cannot be encoded, or the columns fail table validation.
    pub fn to_bucketed_table_wide(&self, base: &MetricId) -> Result<TableEnvelope> {
        let mut rows: IndexMap<(String, String), IndexMap<String, f64>> = IndexMap::new();
        let mut labels: IndexSet<String> = IndexSet::new();
        for entry in self.metric_series(base) {
            let [first, second] = entry.components.as_slice() else {
                continue;
            };
            let shock = serde_label(&entry.basis.shock)?;
            labels.insert(second.clone());
            let cells = rows.entry((first.clone(), shock)).or_default();
            if cells.insert(second.clone(), entry.total).is_some() {
                return Err(Error::Validation(format!(
                    "bucket '{first}::{second}' appears twice under one shock"
                )));
            }
        }
        let mut labels: Vec<String> = labels.into_iter().collect();
        let tenors: Option<Vec<f64>> = labels
            .iter()
            .map(|label| {
                label
                    .parse::<finstack_quant_core::dates::Tenor>()
                    .ok()
                    .map(|tenor| tenor.to_years_approx())
            })
            .collect();
        if let Some(years) = tenors {
            let mut order: Vec<usize> = (0..labels.len()).collect();
            order.sort_by(|&a, &b| years[a].total_cmp(&years[b]));
            labels = order
                .into_iter()
                .map(|index| labels[index].clone())
                .collect();
        }
        let mut columns = vec![
            text_column("component_1", rows.keys().map(|(first, _)| first.clone())),
            text_column("shock", rows.keys().map(|(_, shock)| shock.clone())),
        ];
        for label in &labels {
            columns.push(TableColumn::nullable_finite_f64(
                label.as_str(),
                rows.values().map(|cells| cells.get(label).copied()),
            ));
        }
        TableEnvelope::new(columns, IndexMap::new())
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

    /// Export position weights, weight deltas, and implied quantities joined
    /// across all weight maps in first-appearance position order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_weights_table(&self) -> Result<TableEnvelope> {
        let mut positions: IndexSet<&PositionId> = IndexSet::new();
        for map in [
            &self.current_weights,
            &self.optimal_weights,
            &self.weight_deltas,
            &self.implied_quantities,
        ] {
            positions.extend(map.keys());
        }
        let lookup = |source: &IndexMap<PositionId, f64>| -> Vec<Option<f64>> {
            positions
                .iter()
                .map(|id| source.get(*id).copied())
                .collect()
        };
        let position_ids = positions.iter().map(|id| id.as_str().to_owned()).collect();
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new(
                    "current_weight",
                    ColumnData::NullableFloat64(lookup(&self.current_weights)),
                ),
                TableColumn::new(
                    "optimal_weight",
                    ColumnData::NullableFloat64(lookup(&self.optimal_weights)),
                ),
                TableColumn::new(
                    "weight_delta",
                    ColumnData::NullableFloat64(lookup(&self.weight_deltas)),
                ),
                TableColumn::new(
                    "implied_quantity",
                    ColumnData::NullableFloat64(lookup(&self.implied_quantities)),
                ),
            ],
            IndexMap::new(),
        )
    }
}

fn position_unit_label(unit: &PositionUnit) -> Result<String> {
    let value = serde_json::to_value(unit).map_err(|error| Error::Validation(error.to_string()))?;
    Ok(match value {
        serde_json::Value::String(label) => label,
        other => other.to_string(),
    })
}

impl Portfolio {
    /// Export the portfolio's positions as a columnar table in portfolio order.
    ///
    /// Columns: `position_id`, `entity_id`, `instrument_id`, `instrument_type`,
    /// `quantity`, `unit`, and nullable `book_id`.
    ///
    /// # Errors
    ///
    /// Returns an error if a position unit cannot be encoded or column
    /// validation fails.
    pub fn to_positions_table(&self) -> Result<TableEnvelope> {
        let positions = self.positions();
        let position_ids = positions
            .iter()
            .map(|p| p.position_id.as_str().to_owned())
            .collect();
        let entity_ids = positions
            .iter()
            .map(|p| p.entity_id.as_str().to_owned())
            .collect();
        let instrument_ids = positions
            .iter()
            .map(|p| p.instrument_id.as_str().to_owned())
            .collect();
        let instrument_types = positions
            .iter()
            .map(|p| p.instrument.key().to_string())
            .collect();
        let quantities = positions.iter().map(|p| p.quantity).collect();
        let units = positions
            .iter()
            .map(|p| position_unit_label(&p.unit))
            .collect::<Result<Vec<_>>>()?;
        let book_ids = positions
            .iter()
            .map(|p| p.book_id.as_ref().map(ToString::to_string))
            .collect();
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new("entity_id", ColumnData::String(entity_ids)),
                TableColumn::new("instrument_id", ColumnData::String(instrument_ids)),
                TableColumn::new("instrument_type", ColumnData::String(instrument_types)),
                TableColumn::new("quantity", ColumnData::Float64(quantities)),
                TableColumn::new("unit", ColumnData::String(units)),
                TableColumn::new("book_id", ColumnData::NullableString(book_ids)),
            ],
            IndexMap::new(),
        )
    }
}

impl PortfolioCashflows {
    /// Export the flat cashflow events ladder in payment-date order.
    ///
    /// Uses native civil dates (`Date` / `NullableDate`) for `date` and
    /// `reset_date`, and flattens `Money` into `amount` and `currency`.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let events = &self.events;
        let position_ids = events
            .iter()
            .map(|e| e.position_id.as_str().to_owned())
            .collect();
        let instrument_ids = events
            .iter()
            .map(|e| e.instrument_id.as_str().to_owned())
            .collect();
        let instrument_types = events
            .iter()
            .map(|e| e.instrument_type.to_string())
            .collect();
        let dates = events.iter().map(|e| e.date).collect();
        let amounts = events.iter().map(|e| e.amount.amount()).collect();
        let currencies = events
            .iter()
            .map(|e| e.amount.currency().to_string())
            .collect();
        let kinds = events.iter().map(|e| e.kind.to_string()).collect();
        let reset_dates = events.iter().map(|e| e.reset_date).collect();
        let accrual_factors = events.iter().map(|e| e.accrual_factor).collect();
        let rates = events.iter().map(|e| e.rate).collect();
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new("instrument_id", ColumnData::String(instrument_ids)),
                TableColumn::new("instrument_type", ColumnData::String(instrument_types)),
                TableColumn::new("date", ColumnData::Date(dates)),
                TableColumn::new("amount", ColumnData::Float64(amounts)),
                TableColumn::new("currency", ColumnData::String(currencies)),
                TableColumn::new("kind", ColumnData::String(kinds)),
                TableColumn::new("reset_date", ColumnData::NullableDate(reset_dates)),
                TableColumn::new("accrual_factor", ColumnData::Float64(accrual_factors)),
                TableColumn::new("rate", ColumnData::NullableFloat64(rates)),
            ],
            IndexMap::new(),
        )
    }

    /// Export the per-position schedule summaries, in portfolio order.
    ///
    /// Columns: `position_id`, `instrument_id`, `instrument_type`,
    /// `representation` (the schedule kind the instrument carries, such as
    /// `contractual` or `projected`) and `event_count` (cash-settlement events
    /// the position contributed).
    ///
    /// # Errors
    ///
    /// Returns an error if a representation label cannot be encoded, an event
    /// count exceeds the signed 64-bit range, or the columns fail table
    /// validation.
    pub fn to_position_table(&self) -> Result<TableEnvelope> {
        let summaries = self.position_summaries.values();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    ColumnData::String(
                        summaries
                            .clone()
                            .map(|s| s.position_id.to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "instrument_id",
                    ColumnData::String(
                        summaries.clone().map(|s| s.instrument_id.clone()).collect(),
                    ),
                ),
                TableColumn::new(
                    "instrument_type",
                    ColumnData::String(
                        summaries
                            .clone()
                            .map(|s| s.instrument_type.to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "representation",
                    ColumnData::String(
                        summaries
                            .clone()
                            .map(|s| serde_label(&s.representation))
                            .collect::<Result<Vec<_>>>()?,
                    ),
                ),
                TableColumn::new(
                    "event_count",
                    ColumnData::Int64(
                        summaries
                            .map(|s| {
                                i64::try_from(s.event_count).map_err(|_| {
                                    Error::Validation("event_count exceeds i64::MAX".into())
                                })
                            })
                            .collect::<Result<Vec<_>>>()?,
                    ),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Export cashflow extraction issues in recorded order.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting columns fail table validation.
    pub fn to_issues_table(&self) -> Result<TableEnvelope> {
        let issues = &self.issues;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    ColumnData::String(
                        issues
                            .iter()
                            .map(|i| i.position_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "instrument_id",
                    ColumnData::String(
                        issues
                            .iter()
                            .map(|i| i.instrument_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "instrument_type",
                    ColumnData::String(
                        issues
                            .iter()
                            .map(|i| i.instrument_type.to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "message",
                    ColumnData::String(issues.iter().map(|i| i.message.clone()).collect()),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Collapse the cashflow ladder to base currency by `(date, kind)` and
    /// return the result as a columnar table with native `Date` values.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying FX spot rates and discount curves.
    /// * `base_currency` - Reporting currency into which flows are converted.
    /// * `as_of` - Spot/forward split valuation date.
    /// * `discount_curves` - Map from currency to its discount-curve ID, as
    ///   for [`PortfolioCashflows::collapse_to_base_by_date_kind`]; a currency
    ///   code is never taken as a curve id.
    ///
    /// # Errors
    ///
    /// Returns an error if base-currency collapse fails or table validation fails.
    pub fn collapse_to_base_by_date_kind_table(
        &self,
        market: &MarketContext,
        base_currency: Currency,
        as_of: Date,
        discount_curves: &HashMap<Currency, CurveId>,
    ) -> crate::Result<TableEnvelope> {
        let collapsed =
            self.collapse_to_base_by_date_kind(market, base_currency, as_of, discount_curves)?;
        let mut dates = Vec::new();
        let mut kinds = Vec::new();
        let mut amounts = Vec::new();
        let mut currencies = Vec::new();
        for (date, per_kind) in &collapsed {
            for (kind, money) in per_kind {
                dates.push(*date);
                kinds.push(kind.to_string());
                amounts.push(money.amount());
                currencies.push(money.currency().to_string());
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("date", ColumnData::Date(dates)),
                TableColumn::new("kind", ColumnData::String(kinds)),
                TableColumn::new("amount", ColumnData::Float64(amounts)),
                TableColumn::new("currency", ColumnData::String(currencies)),
            ],
            IndexMap::new(),
        )
        .map_err(crate::Error::Core)
    }
}

impl FactorPnlProfile {
    /// Export the factor P&L profile as a wide table with `shift` (grid
    /// multiples of the bump), `move` (the market move `shift * bump_size` in
    /// [`Self::bump_units`]) and one `Float64` column per position in
    /// [`Self::position_ids`] order.
    ///
    /// # Errors
    ///
    /// Returns an error if profile validation fails or column names collide.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let mut columns = Vec::with_capacity(2 + self.position_ids.len());
        columns.push(TableColumn::new(
            "shift",
            ColumnData::Float64(self.shifts.clone()),
        ));
        columns.push(TableColumn::new("move", ColumnData::Float64(self.moves())));
        for (pi, position_id) in self.position_ids.iter().enumerate() {
            let column = self.position_pnls.iter().map(|row| row[pi]).collect();
            columns.push(TableColumn::new(
                position_id.as_str(),
                ColumnData::Float64(column),
            ));
        }
        TableEnvelope::new(columns, IndexMap::new())
    }
}

impl FactorAssignmentReport {
    /// Export matched dependency-to-factor mappings in long format.
    ///
    /// # Errors
    ///
    /// Returns an error if the assignments or their evidence are inconsistent,
    /// dependency JSON encoding fails or a column is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let mut position_ids = Vec::new();
        let mut factor_ids = Vec::new();
        let mut betas = Vec::new();
        let mut dependencies = Vec::new();
        for assignment in &self.assignments {
            for (dependency, factor_id, beta) in &assignment.mappings {
                position_ids.push(assignment.position_id.as_str().to_owned());
                factor_ids.push(factor_id.as_str().to_owned());
                betas.push(*beta);
                dependencies.push(
                    serde_json::to_string(dependency)
                        .map_err(|error| Error::Validation(error.to_string()))?,
                );
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new("factor_id", ColumnData::String(factor_ids)),
                TableColumn::new("beta", ColumnData::Float64(betas)),
                TableColumn::new("dependency_json", ColumnData::String(dependencies)),
            ],
            IndexMap::new(),
        )
    }

    /// Export unmatched market dependencies in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if the assignments or their evidence are inconsistent,
    /// dependency JSON encoding fails or a column is invalid.
    pub fn to_unmatched_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let position_ids = self
            .unmatched
            .iter()
            .map(|e| e.position_id.as_str().to_owned())
            .collect();
        let dependencies = self
            .unmatched
            .iter()
            .map(|e| {
                serde_json::to_string(&e.dependency)
                    .map_err(|error| Error::Validation(error.to_string()))
            })
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new("position_id", ColumnData::String(position_ids)),
                TableColumn::new("dependency_json", ColumnData::String(dependencies)),
            ],
            IndexMap::new(),
        )
    }
}

impl CreditVolReport {
    /// Export volatility contributions by hierarchy level in report order.
    ///
    /// # Errors
    ///
    /// Returns an error if contributions fail reconciliation or a column is invalid.
    pub fn to_level_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "level_name",
                    ColumnData::String(
                        self.by_level.iter().map(|l| l.level_name.clone()).collect(),
                    ),
                ),
                TableColumn::new(
                    "total",
                    ColumnData::Float64(self.by_level.iter().map(|l| l.total).collect()),
                ),
            ],
            IndexMap::new(),
        )
    }

    /// Export volatility contributions by position in report order.
    ///
    /// When [`Self::by_position`] is `None`, returns an empty table preserving
    /// the full column schema.
    ///
    /// # Errors
    ///
    /// Returns an error if contributions fail reconciliation or a column is invalid.
    pub fn to_position_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let rows: &[PositionVolContribution] = self.by_position.as_deref().unwrap_or_default();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    ColumnData::String(
                        rows.iter()
                            .map(|p| p.position_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "factor_total",
                    ColumnData::Float64(rows.iter().map(|p| p.factor_total).collect()),
                ),
                TableColumn::new(
                    "idiosyncratic",
                    ColumnData::Float64(rows.iter().map(|p| p.idiosyncratic).collect()),
                ),
                TableColumn::new(
                    "total",
                    ColumnData::Float64(rows.iter().map(|p| p.total).collect()),
                ),
            ],
            IndexMap::new(),
        )
    }
}
