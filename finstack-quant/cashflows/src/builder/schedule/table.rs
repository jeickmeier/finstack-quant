//! Tabular export and row-oriented ingestion for [`CashFlowSchedule`].

use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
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
        let schedule = Self::from_flows(flows, notional, day_count, meta);
        schedule.validate()?;
        Ok(schedule)
    }

    /// Export the schedule flows as a columnar [`TableEnvelope`].
    ///
    /// Civil dates use [`TableColumnData::Date`] / [`TableColumnData::NullableDate`].
    /// Structured optional fields (`accrual` and `principal_delta`) are serialized as
    /// nullable JSON wire text so tabular round-trips preserve full metadata across
    /// flat table consumers.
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
    /// `include_outstanding` is `true` and balance replay fails (for example,
    /// missing issue-date metadata or currency mismatch).
    pub fn to_table(&self, include_outstanding: bool) -> Result<TableEnvelope> {
        let flows = self.get_flows();
        let dates: Vec<Date> = flows.iter().map(|f| f.get_date()).collect();
        let reset_dates: Vec<Option<Date>> = flows.iter().map(|f| f.get_reset_date()).collect();
        let kinds: Vec<String> = flows.iter().map(|f| f.get_kind().to_string()).collect();
        let amounts: Vec<f64> = flows.iter().map(|f| f.get_amount().amount()).collect();
        let currencies: Vec<String> = flows
            .iter()
            .map(|f| f.get_amount().currency().to_string())
            .collect();
        let factors: Vec<f64> = flows.iter().map(|f| f.get_accrual_factor()).collect();
        let rates: Vec<Option<f64>> = flows.iter().map(|f| f.get_rate()).collect();
        let accruals: Vec<Option<String>> = flows
            .iter()
            .map(|f| {
                f.get_accrual()
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|err| {
                        Error::Validation(format!("cashflow accrual JSON encode: {err}"))
                    })
            })
            .collect::<Result<_>>()?;
        let principal_deltas: Vec<Option<String>> = flows
            .iter()
            .map(|f| {
                f.get_principal_delta()
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|err| {
                        Error::Validation(format!("cashflow principal_delta JSON encode: {err}"))
                    })
            })
            .collect::<Result<_>>()?;
        let principal_dates: Vec<Option<Date>> =
            flows.iter().map(|flow| flow.get_balance_date()).collect();

        let mut columns = vec![
            TableColumn::new("date", TableColumnData::Date(dates.clone())),
            TableColumn::new("reset_date", TableColumnData::NullableDate(reset_dates)),
            TableColumn::new("kind", TableColumnData::String(kinds)),
            TableColumn::new("amount", TableColumnData::Float64(amounts)),
            TableColumn::new("currency", TableColumnData::String(currencies)),
            TableColumn::new("accrual_factor", TableColumnData::Float64(factors)),
            TableColumn::new("rate", TableColumnData::NullableFloat64(rates)),
            TableColumn::new("accrual", TableColumnData::NullableString(accruals)),
            TableColumn::new(
                "principal_delta",
                TableColumnData::NullableString(principal_deltas),
            ),
            TableColumn::new(
                "principal_date",
                TableColumnData::NullableDate(principal_dates),
            ),
        ];

        if include_outstanding {
            let balances: Vec<f64> = self
                .outstanding_at_dates(&dates)?
                .into_iter()
                .map(|balance| balance.amount())
                .collect();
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
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "year",
                    TableColumnData::Int64(rows.iter().map(|r| i64::from(r.year)).collect()),
                ),
                TableColumn::new(
                    "non_principal",
                    TableColumnData::Float64(rows.iter().map(|r| r.non_principal).collect()),
                ),
                TableColumn::new(
                    "principal",
                    TableColumnData::Float64(rows.iter().map(|r| r.principal).collect()),
                ),
                TableColumn::new(
                    "pv",
                    TableColumnData::Float64(rows.iter().map(|r| r.pv).collect()),
                ),
            ],
            Default::default(),
        )
    }
}
