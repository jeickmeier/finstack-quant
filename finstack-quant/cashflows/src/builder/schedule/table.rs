//! Tabular export and row-oriented ingestion for [`CashFlowSchedule`].

use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams, SettlementSource};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

use crate::builder::{CashFlowMeta, CashFlowSchedule, Notional};

/// One row of a tabular cashflow schedule input.
///
/// Used with [`CashFlowSchedule::from_rows`] to ingest row-oriented cashflow
/// frames through canonical Rust row and schedule validation while preserving
/// exact [`Decimal`] monetary amounts.
#[derive(Debug, Clone, PartialEq)]
pub struct CashFlowRow {
    /// Cashflow payment or settlement date.
    pub date: Date,
    /// Optional index fixing or reset date for floating-rate flows.
    pub reset_date: Option<Date>,
    /// Exact monetary amount in major units of `currency`.
    pub amount: Decimal,
    /// ISO currency of the cashflow amount.
    pub currency: Currency,
    /// Classification of the flow (fixed coupon, floating coupon, amortization, etc.).
    pub kind: CFKind,
    /// Accrual year fraction for the coupon or fee period (non-negative, finite).
    pub accrual_factor: f64,
    /// Optional annualized coupon or fee rate (decimal).
    pub rate: Option<f64>,
    /// Optional structured accrual-period metadata.
    pub accrual: Option<CashFlowAccrual>,
    /// Optional principal balance delta associated with the row.
    pub principal_delta: Option<Money>,
    /// Optional economic balance date on which `principal_delta` takes effect.
    pub principal_date: Option<Date>,
    /// Optional observation provenance of a derivative settlement.
    pub settlement_source: Option<SettlementSource>,
}

impl CashFlowSchedule {
    /// Construct and validate a canonical schedule from row-oriented cashflow inputs.
    ///
    /// Each [`CashFlowRow`] is built through [`CashFlowParams::build`] so row-level
    /// invariants (finite amounts, non-negative accrual factors, reset-date ordering)
    /// match [`Self::from_flows`], followed by [`Self::validate`] for cross-flow
    /// schedule invariants.
    ///
    /// # Arguments
    ///
    /// * `rows` - Row-oriented cashflow records in any order; sorted into canonical
    ///   schedule order during construction.
    /// * `notional` - Representative notional schedule stamped on the schedule.
    /// * `day_count` - Representative day-count convention for the schedule.
    /// * `meta` - Schedule-level metadata (representation, calendars, issue/maturity dates).
    ///
    /// # Errors
    ///
    /// Returns a validation error if any row fails [`CashFlowParams::build`] or if
    /// the resulting schedule fails [`Self::validate`].
    pub fn from_rows(
        rows: &[CashFlowRow],
        notional: Notional,
        day_count: DayCount,
        meta: CashFlowMeta,
    ) -> Result<Self> {
        let mut flows = Vec::with_capacity(rows.len());
        for row in rows {
            let params = CashFlowParams {
                accrual: row.accrual.clone(),
                principal_delta: row.principal_delta,
                principal_date: row.principal_date,
                settlement_source: row.settlement_source.clone().map(Box::new),
                ..CashFlowParams::new(
                    row.date,
                    row.reset_date,
                    Money::from_decimal(row.amount, row.currency),
                    row.kind,
                    row.accrual_factor,
                    row.rate,
                )
            };
            flows.push(params.build()?);
        }
        Self::from_flows(flows, notional, day_count, meta)
    }

    /// Export the schedule flows as a columnar [`TableEnvelope`].
    ///
    /// Civil dates use [`TableColumnData::Date`] / [`TableColumnData::NullableDate`].
    /// Structured optional fields (`accrual`, `principal_delta` and
    /// `settlement_source`) are serialized as nullable JSON wire text so tabular
    /// round-trips preserve full metadata across flat table consumers.
    ///
    /// # Arguments
    ///
    /// * `include_outstanding` - When `true`, appends an `outstanding` column
    ///   containing the replayed principal balance at each flow date in the
    ///   notional currency via [`Self::outstanding_at_dates`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if structured metadata cannot be serialized or if
    /// `include_outstanding` is `true` for an untracked native cash collection.
    pub fn to_table(&self, include_outstanding: bool) -> Result<TableEnvelope> {
        let flows = self.get_flows();
        let n = flows.len();
        let mut dates: Vec<Date> = Vec::with_capacity(n);
        let mut reset_dates: Vec<Option<Date>> = Vec::with_capacity(n);
        let mut kinds: Vec<String> = Vec::with_capacity(n);
        let mut amounts: Vec<f64> = Vec::with_capacity(n);
        let mut currencies: Vec<String> = Vec::with_capacity(n);
        let mut factors: Vec<f64> = Vec::with_capacity(n);
        let mut rates: Vec<Option<f64>> = Vec::with_capacity(n);
        let mut accruals: Vec<Option<String>> = Vec::with_capacity(n);
        let mut principal_deltas: Vec<Option<String>> = Vec::with_capacity(n);
        let mut principal_dates: Vec<Option<Date>> = Vec::with_capacity(n);
        let mut settlement_sources: Vec<Option<String>> = Vec::with_capacity(n);

        for flow in flows {
            let amount = flow.get_amount();
            dates.push(flow.get_date());
            reset_dates.push(flow.get_reset_date());
            kinds.push(flow.get_kind().to_string());
            amounts.push(amount.amount());
            currencies.push(amount.currency().code().to_owned());
            factors.push(flow.get_accrual_factor());
            rates.push(flow.get_rate());
            accruals.push(
                flow.get_accrual()
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|err| {
                        Error::Validation(format!("cashflow accrual JSON encode: {err}"))
                    })?,
            );
            principal_deltas.push(
                flow.get_principal_delta()
                    .map(|delta| serde_json::to_string(&delta))
                    .transpose()
                    .map_err(|err| {
                        Error::Validation(format!("principal delta JSON encode: {err}"))
                    })?,
            );
            principal_dates.push(flow.get_balance_date());
            settlement_sources.push(
                flow.get_settlement_source()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|err| {
                        Error::Validation(format!("settlement source JSON encode: {err}"))
                    })?,
            );
        }

        let outstanding: Option<Vec<f64>> = if include_outstanding {
            let balances = self.outstanding_at_dates(&dates)?;
            Some(balances.iter().map(Money::amount).collect())
        } else {
            None
        };

        let mut columns = Vec::with_capacity(if include_outstanding { 12 } else { 11 });
        columns.push(TableColumn::new("date", TableColumnData::Date(dates)));
        columns.push(TableColumn::new(
            "reset_date",
            TableColumnData::NullableDate(reset_dates),
        ));
        columns.push(TableColumn::new("kind", TableColumnData::String(kinds)));
        columns.push(TableColumn::new(
            "amount",
            TableColumnData::Float64(amounts),
        ));
        columns.push(TableColumn::new(
            "currency",
            TableColumnData::String(currencies),
        ));
        columns.push(TableColumn::new(
            "accrual_factor",
            TableColumnData::Float64(factors),
        ));
        columns.push(TableColumn::new(
            "rate",
            TableColumnData::NullableFloat64(rates),
        ));
        columns.push(TableColumn::new(
            "accrual",
            TableColumnData::NullableString(accruals),
        ));
        columns.push(TableColumn::new(
            "principal_delta",
            TableColumnData::NullableString(principal_deltas),
        ));
        columns.push(TableColumn::new(
            "principal_date",
            TableColumnData::NullableDate(principal_dates),
        ));
        columns.push(TableColumn::new(
            "settlement_source",
            TableColumnData::NullableString(settlement_sources),
        ));
        if let Some(balances) = outstanding {
            columns.push(TableColumn::new(
                "outstanding",
                TableColumnData::Float64(balances),
            ));
        }

        TableEnvelope::new(columns, Default::default())
    }

    /// Aggregate schedule flows and per-flow present values by calendar year into a [`TableEnvelope`].
    ///
    /// Columns are `year` (`Int64`), `non_principal` (`Float64`), `principal`
    /// (`Float64`), and `pv` (`Float64`).
    ///
    /// # Arguments
    ///
    /// * `pvs` - Present value for each flow in [`Self::get_flows`] order; must
    ///   match the schedule flow count and contain only finite numbers.
    ///
    /// # Errors
    ///
    /// Propagates length, finiteness, or mixed-currency validation errors from
    /// [`Self::calendar_year_ladder`].
    pub fn calendar_year_ladder_table(&self, pvs: &[f64]) -> Result<TableEnvelope> {
        let rows = self.calendar_year_ladder(pvs)?;
        let n = rows.len();
        let mut years = Vec::with_capacity(n);
        let mut non_principal = Vec::with_capacity(n);
        let mut principal = Vec::with_capacity(n);
        let mut pv = Vec::with_capacity(n);
        for row in rows {
            years.push(i64::from(row.year));
            non_principal.push(row.non_principal);
            principal.push(row.principal);
            pv.push(row.pv);
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("year", TableColumnData::Int64(years)),
                TableColumn::new("non_principal", TableColumnData::Float64(non_principal)),
                TableColumn::new("principal", TableColumnData::Float64(principal)),
                TableColumn::new("pv", TableColumnData::Float64(pv)),
            ],
            Default::default(),
        )
    }
}
