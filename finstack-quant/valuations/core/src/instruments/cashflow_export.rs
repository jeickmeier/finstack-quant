//! Per-flow cashflow export with discount-factor / survival-probability / PV enrichment.
//!
//! Provides [`instrument_cashflows`](crate::instruments::cashflow_export::instrument_cashflows), the Rust cashflow envelope behind the
//! Python and WASM `instrument_cashflows` bindings. Produces a structured envelope for any instrument
//! that is priceable under either the `Discounting` or `HazardRate` model. For
//! those two models, `sum(flows.pv) ≈ base_value` within rounding.
//!
//! # Not supported
//!
//! Option / tree / Monte Carlo / PDE / static-replication pricers are rejected
//! with a clear error explaining which models *are* valid for the given
//! instrument type. This guarantees reconciliation: if the exporter answers,
//! the sum is the price.
//!
//! # Columns
//!
//! Always populated (null-as-needed): `date, amount, currency, kind,
//! accrual_factor, accrual_start, accrual_end, accrual_day_count,
//! accrual_notional, index_rate, principal_delta, principal_date,
//! year_fraction, rate,
//! reset_date, discount_factor, discount_curve_id, survival_probability,
//! inflation_index_ratio, prepayment_smm,
//! beginning_balance, ending_balance, native_pv, fx_rate, pv`.
//!
//! The accrual columns carry the inputs of each coupon, so a row can be
//! recomputed as `accrual_notional × rate × accrual_factor` when the balance
//! is constant over its accrual period; `native_pv × fx_rate` (times one plus
//! the envelope's `scenario_price_shock_decimal`) gives `pv`.
//!
//! Hazard-only columns are populated when `model = "hazard_rate"`.
//! Inflation / MBS columns are populated from the instrument's
//! [`CashflowExportTerms`](crate::instruments::cashflow_export::CashflowExportTerms):
//! index-linked bonds supply index ratios and
//! prepaying pools supply their paydown states.
//!
//! `beginning_balance` and `ending_balance` are populated for bonds, term loans
//! and revolving credit facilities, row by row from the schedule's own balance
//! path, and for agency MBS pools, period by period from the pool state. Every
//! other instrument exports `null`: swap and option legs carry a reference
//! notional rather than an outstanding balance, inflation-linked principal is
//! indexed rather than replayed, and a bond with custom flows and no issue date
//! has no path to replay.
//!
//! **CMO tranche pool state** is intentionally exported as `null`: the waterfall
//! engine does not yet expose a stable per-tranche balance hook for this path.

use finstack_quant_cashflows::aggregation::credit_adjusted_cashflow_pvs;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use serde::Serialize;

use crate::instruments::Instrument;
use crate::instruments::lifecycle::ValidatedPricingLifecycle;
use crate::pricer::{ModelKey, PricerKey, PricerRegistry, PricingError};
use crate::results::ValuationResult;
use finstack_quant_cashflows::aggregation::{CalendarYearLadderRow, calendar_year_ladder};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use std::collections::HashMap;

// Envelope schema

/// Top-level cashflow envelope returned by [`instrument_cashflows`].
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InstrumentCashflowEnvelope {
    /// Instrument identifier.
    pub instrument_id: String,
    /// Reporting currency used for row PVs and `total_pv`.
    pub currency: Currency,
    /// Model key used (`"discounting"` or `"hazard_rate"`).
    pub model: String,
    /// Valuation date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub as_of: Date,
    /// Discount curve ID used.
    pub discount_curve_id: CurveId,
    /// Hazard curve ID (`credit_curve_id`) used (omitted for `discounting` model).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_curve_id: Option<CurveId>,
    /// Recovery rate from the hazard curve (omitted for `discounting` model).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_rate: Option<f64>,
    /// Scenario price shock applied to every row `pv` and to `total_pv`, as a
    /// decimal (`-0.10` = multiplied by 0.90). Absent when rows are unshocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_price_shock_decimal: Option<f64>,
    /// Per-row enriched cashflows.
    pub flows: Vec<CashflowRow>,
    /// Sum of `flows[i].pv`. Matches `base_value` for supported products.
    pub total_pv: f64,
    /// `true` when `total_pv` agrees with the instrument's canonical
    /// `base_value` (`Instrument::value`) within rounding tolerance. The
    /// exporter returns an error instead of emitting a non-reconciling
    /// envelope, so every successful response carries `true`.
    pub reconciles_with_base_value: bool,
}

/// One row currency's calendar-year ladder from an [`InstrumentCashflowEnvelope`].
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CurrencyLadder {
    /// Row currency every figure of `rows` is stated in.
    pub currency: Currency,
    /// Calendar-year non-principal, principal and native PV totals, by ascending year.
    pub rows: Vec<CalendarYearLadderRow>,
}

impl InstrumentCashflowEnvelope {
    /// Export the 25 cashflow fields in row and field declaration order.
    ///
    /// Calendar dates are typed date columns. Inapplicable fields remain null,
    /// and all amounts and PVs retain their stated row or envelope currency.
    /// An empty schedule carries the same column types as a populated table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table rejects its columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.flows;
        // Most columns are copied from their named field. Label columns use
        // the canonical display spelling of the underlying enum or identifier.
        macro_rules! column {
            ($field:ident, $variant:ident) => {
                column!($field, $variant, |row| row.$field)
            };
            ($field:ident, $variant:ident, $project:expr) => {
                TableColumn::new(
                    stringify!($field),
                    TableColumnData::$variant(rows.iter().map($project).collect()),
                )
            };
        }
        TableEnvelope::new(
            vec![
                column!(date, Date),
                column!(amount, Float64),
                column!(currency, String, |row| row.currency.to_string()),
                column!(kind, String, |row| row.kind.to_string()),
                column!(accrual_factor, Float64),
                column!(accrual_start, NullableDate),
                column!(accrual_end, NullableDate),
                column!(accrual_day_count, NullableString, |row| {
                    row.accrual_day_count.map(|day_count| day_count.to_string())
                }),
                column!(accrual_notional, NullableFloat64),
                column!(index_rate, NullableFloat64),
                column!(principal_delta, NullableFloat64),
                column!(principal_date, NullableDate),
                column!(year_fraction, Float64),
                column!(rate, NullableFloat64),
                column!(reset_date, NullableDate),
                column!(discount_factor, Float64),
                column!(discount_curve_id, String, |row| row
                    .discount_curve_id
                    .to_string()),
                column!(survival_probability, NullableFloat64),
                column!(inflation_index_ratio, NullableFloat64),
                column!(prepayment_smm, NullableFloat64),
                column!(beginning_balance, NullableFloat64),
                column!(ending_balance, NullableFloat64),
                column!(native_pv, Float64),
                column!(fx_rate, NullableFloat64),
                column!(pv, Float64),
            ],
            Default::default(),
        )
    }

    /// Calendar-year ladders of this envelope, one per row currency.
    ///
    /// Currencies never mix: a ladder sums only the flows settling in its currency.
    /// The ladders follow the first appearance of each currency in `flows`, and
    /// each one reads [`CashflowRow::native_pv`], the row-currency PV before FX
    /// conversion and any scenario price shock, because a ladder's PVs are in the
    /// units of its amounts. Ladders count cash only: PIK capitalization and
    /// defaulted-notional write-down rows contribute to no column.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when an amount or native
    /// PV is non-finite.
    pub fn calendar_year_ladder_by_currency(
        &self,
    ) -> finstack_quant_core::Result<Vec<CurrencyLadder>> {
        let mut groups: indexmap::IndexMap<Currency, Vec<&CashflowRow>> = indexmap::IndexMap::new();
        for flow in &self.flows {
            groups.entry(flow.currency).or_default().push(flow);
        }
        groups
            .into_iter()
            .map(|(currency, flows)| {
                let dates: Vec<Date> = flows.iter().map(|flow| flow.date).collect();
                let kinds: Vec<String> = flows.iter().map(|flow| flow.kind.to_string()).collect();
                let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
                let amounts: Vec<f64> = flows.iter().map(|flow| flow.amount).collect();
                let pvs: Vec<f64> = flows.iter().map(|flow| flow.native_pv).collect();
                Ok(CurrencyLadder {
                    currency,
                    rows: calendar_year_ladder(&dates, &kinds, &amounts, &pvs)?,
                })
            })
            .collect()
    }
}

/// Single-row enriched cashflow view.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CashflowRow {
    /// Payment date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub date: Date,
    /// Signed cashflow amount in row currency.
    pub amount: f64,
    /// Row currency (matters for instruments whose legs settle in several currencies).
    pub currency: Currency,
    /// `CFKind` discriminator (serde rename: `fixed`, `notional`, …).
    pub kind: CFKind,
    /// Accrual factor stored on the `CashFlow`.
    pub accrual_factor: f64,
    /// Contractual accrual-period start behind `accrual_factor`. Absent for
    /// flows that carry no accrual metadata (principal, fees, exchanges).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub accrual_start: Option<Date>,
    /// Contractual accrual-period end behind `accrual_factor`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub accrual_end: Option<Date>,
    /// Day-count convention that turns the accrual period into `accrual_factor`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accrual_day_count: Option<finstack_quant_core::dates::DayCount>,
    /// Outstanding principal at `accrual_start`, in row currency: the balance
    /// the coupon accrues on when it is constant over the period. Absent when
    /// the flow has no accrual period or the schedule has no issue date to
    /// replay balances from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accrual_notional: Option<f64>,
    /// Index rate (annualized decimal) before spread, gearing, caps and
    /// floors, for floating coupons. `rate` is the all-in rate after them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_rate: Option<f64>,
    /// Change in outstanding principal carried by this flow, in row currency
    /// (positive increases the balance). Absent for a row that moves no
    /// principal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_delta: Option<f64>,
    /// Date on which this flow's principal change takes balance effect, which
    /// may differ from the payment `date`. Absent for a row that moves no
    /// principal (record CORE-CONVENTIONS-015 #6, #11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub principal_date: Option<Date>,
    /// Year fraction from `as_of` to `date` under the discount curve's day count.
    pub year_fraction: f64,
    /// Projected / contractual rate when present (floats, real-coupon rates, etc.).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Reset date when the flow is a floating-rate fixing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub reset_date: Option<Date>,
    /// `df(as_of, date)`.
    pub discount_factor: f64,
    /// Discount curve used for this row.
    pub discount_curve_id: CurveId,
    /// Cumulative survival probability (hazard mode only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_probability: Option<f64>,
    /// Inflation index ratio (populated for index-linked flows).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inflation_index_ratio: Option<f64>,
    /// Single Monthly Mortality for the period (populated for agency MBS).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prepayment_smm: Option<f64>,
    /// Outstanding principal before this row, in row currency, for bonds, term
    /// loans and revolving credit facilities: a coupon row keeps it, a principal
    /// row (amortization, PIK, sweep, draw, repayment) moves it, and an issue
    /// funding row starts from zero. For agency MBS it is the pool balance at the
    /// start of the period, shared by every row of that period. Absent for other
    /// instruments and for a schedule with no issue date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beginning_balance: Option<f64>,
    /// Outstanding principal after this row, in row currency, on the same basis
    /// as `beginning_balance`. For agency MBS it is the pool balance at the end
    /// of the period.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending_balance: Option<f64>,
    /// Present value in row currency, before FX conversion and before any
    /// scenario price shock.
    pub native_pv: f64,
    /// FX rate (reporting currency per unit of row currency) applied to
    /// `native_pv`. Absent when the row is already in the reporting currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_rate: Option<f64>,
    /// Per-flow present value in the envelope reporting currency, after FX
    /// conversion and any scenario price shock. Sums to `total_pv`.
    pub pv: f64,
}

/// Build the enriched cashflow envelope for a Rust instrument.
///
/// The instrument is validated and priced through its family registry under
/// `model` and its flows are reconciled to that value.
///
/// # Arguments
///
/// * `instrument` - Instrument whose cashflows are projected and
///   reconciled to canonical pricing.
/// * `market` - Market context supplying discount, credit, index, and FX data
///   required to build and value the cashflow schedule.
/// * `as_of` - ISO-8601 valuation date used for schedule eligibility and
///   cashflow present values.
/// * `model` - Registered pricing-model name: `"discounting"` or
///   `"hazard_rate"` when that instrument/model pair is supported.
///
/// # Errors
///
/// Returns `Error::Validation` if the model is unsupported, the instrument and
/// model are not registered together, required market data is missing, or the
/// resulting cashflows cannot be reconciled.
pub fn instrument_cashflows(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: &str,
    model: &str,
) -> Result<InstrumentCashflowEnvelope> {
    instrument_cashflows_using(instrument, market, as_of, model, |registry, model, date| {
        registry.price_with_metrics(instrument, model, market, date, &[], Default::default())
    })
}

/// Project cashflows for an instrument validated during preparation.
///
/// # Arguments
/// * `lifecycle` - Instrument validated during preparation, borrowed for this request.
/// * `market` - Market curves, indices, and FX data used to build and value the schedule.
/// * `as_of` - ISO-8601 valuation date for schedule eligibility and cashflow valuation.
/// * `model` - Registered `"discounting"` or `"hazard_rate"` model for the instrument.
/// # Errors
/// Returns a validation error for invalid dates, unsupported models, missing
/// market data, or a schedule that cannot be reconciled to the valuation.
#[doc(hidden)]
pub fn instrument_cashflows_validated(
    lifecycle: ValidatedPricingLifecycle<&dyn Instrument>,
    market: &MarketContext,
    as_of: &str,
    model: &str,
) -> Result<InstrumentCashflowEnvelope> {
    instrument_cashflows_using(
        lifecycle.instrument(),
        market,
        as_of,
        model,
        |registry, model, date| {
            registry.price_validated_with_metrics(
                lifecycle,
                model,
                market,
                date,
                &[],
                Default::default(),
            )
        },
    )
}

fn instrument_cashflows_using(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: &str,
    model: &str,
    price: impl FnOnce(
        &PricerRegistry,
        ModelKey,
        Date,
    ) -> std::result::Result<ValuationResult, PricingError>,
) -> Result<InstrumentCashflowEnvelope> {
    let model_key: ModelKey = model.parse().map_err(|e: String| {
        Error::Validation(format!(
            "unknown model '{model}': {e}. Supported: 'discounting', 'hazard_rate'"
        ))
    })?;
    ensure_decomposable(instrument, model_key)?;

    let requested_as_of = finstack_quant_core::dates::parse_iso_date(as_of)
        .map_err(|e| Error::Validation(format!("invalid as_of '{as_of}': {e}")))?;

    // --- Pricer registry gate: ensure the (type, model) pair is supported ---
    let registry = instrument.family().pricers();
    let instrument_type = instrument.key();
    let pricer_key = PricerKey::new(instrument_type, model_key);
    if registry.get_pricer(pricer_key).is_none() {
        return Err(Error::Validation(format!(
            "instrument type {instrument_type:?} is not priced under model '{model}' in instrument_cashflows; \
             this exporter supports only 'discounting' / 'hazard_rate' products where sum(pv) == base_value"
        )));
    }

    // Enter the selected canonical pricing lifecycle once. Besides proving the
    // requested model can actually price the instrument, this supplies the
    // effective valuation date and the scenario-adjusted value used for honest
    // reconciliation below.
    let canonical_result = price(registry, model_key, requested_as_of)?;
    envelope_for_priced(instrument, market, model_key, &canonical_result)
}

/// Reject models and instruments whose value is not a sum of static cashflow PVs.
fn ensure_decomposable(instrument: &dyn Instrument, model_key: ModelKey) -> Result<()> {
    if !matches!(model_key, ModelKey::Discounting | ModelKey::HazardRate) {
        return Err(Error::Validation(format!(
            "model '{model_key}' not supported for instrument_cashflows; supported: 'discounting', 'hazard_rate'"
        )));
    }

    instrument.validate_cashflow_export(model_key)
}

/// Build the per-flow trace attached to a valuation result's `explanation`.
///
/// Uses the same rows as [`instrument_cashflows`], so the trace reconciles to
/// `priced.value`. When the model has no static per-flow decomposition the
/// trace holds one `computation_step` entry carrying the reason.
#[doc(hidden)]
pub fn pricing_trace(
    instrument: &dyn Instrument,
    market: &MarketContext,
    model_key: ModelKey,
    priced: &crate::results::ValuationResult,
    explain: finstack_quant_core::explain::ExplainOpts,
) -> finstack_quant_core::explain::ExplanationTrace {
    use finstack_quant_core::explain::{ExplanationTrace, TraceEntry};

    let mut trace = ExplanationTrace::new("pricing");
    let envelope = ensure_decomposable(instrument, model_key)
        .and_then(|()| envelope_for_priced(instrument, market, model_key, priced));
    match envelope {
        Ok(envelope) => {
            for row in &envelope.flows {
                trace.push(
                    TraceEntry::CashflowPV {
                        date: row.date,
                        cashflow_amount: row.amount,
                        cashflow_currency: row.currency.to_string(),
                        discount_factor: row.discount_factor,
                        pv_amount: row.pv,
                        pv_currency: envelope.currency.to_string(),
                        curve_id: row.discount_curve_id.to_string(),
                        survival_probability: row.survival_probability,
                    },
                    explain.max_entries,
                );
            }
        }
        Err(error) => trace.push(
            TraceEntry::ComputationStep {
                name: "cashflow_trace_unavailable".to_string(),
                description: error.to_string(),
                metadata: None,
            },
            explain.max_entries,
        ),
    }
    trace
}

/// Decompose an already priced discounting / hazard-rate result into per-flow rows.
///
/// `canonical_result` must come from the registered `model_key` pricer for
/// `instrument`; its `as_of` is the effective valuation date and its `value`
/// is the reconciliation target.
/// How the cashflow exporter decomposes one instrument into dated, discounted
/// flows.
///
/// [`Instrument::cashflow_export_terms`] returns these; the default exports the
/// instrument's own schedule on its first declared discount curve, and
/// instruments with several leg currencies, a projected (prepaying) schedule
/// or inflation-indexed flows fill the optional parts.
#[derive(Debug, Clone)]
pub struct CashflowExportTerms {
    /// Flows to export, in schedule order.
    pub schedule: CashFlowSchedule,
    /// Discount curve per flow currency when legs settle in several currencies;
    /// a currency not listed discounts on `discount_curve_id`.
    pub currency_discount_curves: HashMap<Currency, CurveId>,
    /// Curve discounting flows whose currency is not listed; `None` uses the
    /// instrument's first declared discount curve.
    pub discount_curve_id: Option<CurveId>,
    /// Currency the envelope reports in; `None` uses the first flow's currency.
    pub reporting_currency: Option<Currency>,
    /// Pool paydown state per payment date for prepaying pools.
    pub pool_states: Option<HashMap<Date, CashflowPoolState>>,
    /// Inflation index ratio per flow date for index-linked flows; a date
    /// without a ratio exports an empty cell.
    pub index_ratios: Option<HashMap<Date, f64>>,
    flow_balances: Option<Vec<(f64, f64)>>,
}

impl CashflowExportTerms {
    /// Terms exporting `schedule` on the instrument's declared discount curve.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Flows to export, usually the instrument's own cashflow
    ///   schedule at the effective valuation date.
    #[must_use]
    pub fn from_schedule(schedule: CashFlowSchedule) -> Self {
        Self {
            schedule,
            currency_discount_curves: HashMap::new(),
            discount_curve_id: None,
            reporting_currency: None,
            pool_states: None,
            index_ratios: None,
            flow_balances: None,
        }
    }

    /// Export the balance path of `schedule` on each row, for an instrument
    /// whose notional is an outstanding principal balance.
    ///
    /// A schedule with no issue date, such as custom flows, cannot replay
    /// balances and leaves the balance columns empty.
    ///
    /// # Errors
    ///
    /// Propagates currency mismatches or decimal overflow from balance replay.
    pub fn with_schedule_balances(mut self) -> Result<Self> {
        if self.schedule.get_meta().issue_date.is_some() {
            self.flow_balances = Some(
                self.schedule
                    .balances_by_flow()?
                    .into_iter()
                    .map(|(before, after)| (before.amount(), after.amount()))
                    .collect(),
            );
        }
        Ok(self)
    }
}

/// Pool paydown state behind one exported flow of a prepaying pool.
#[derive(Debug, Clone, Copy)]
pub struct CashflowPoolState {
    /// Single monthly mortality applied in the period, as a decimal fraction.
    pub smm: f64,
    /// Pool balance at the start of the period.
    pub beginning_balance: f64,
    /// Pool balance at the end of the period.
    pub ending_balance: f64,
}

fn envelope_for_priced(
    instrument: &dyn Instrument,
    market: &MarketContext,
    model_key: ModelKey,
    canonical_result: &crate::results::ValuationResult,
) -> Result<InstrumentCashflowEnvelope> {
    let instrument_id = instrument.id().to_string();
    let as_of_date = canonical_result.as_of;

    let deps = instrument.market_dependencies()?;
    let curves = &deps.curves;
    let default_discount_curve_id = curves.discount_curves.first().cloned().ok_or_else(|| {
        Error::Validation(
            "instrument has no declared discount curve; cannot compute cashflow DFs".into(),
        )
    })?;
    let terms = instrument.cashflow_export_terms(market, as_of_date)?;
    let currency_discount_curves = terms.currency_discount_curves;
    let discount_curve_id = terms.discount_curve_id.unwrap_or(default_discount_curve_id);
    let reporting_currency = terms.reporting_currency;
    let primary_discount = market.get_discount(discount_curve_id.as_str())?;

    let (credit_curve_id, hazard_arc) = if matches!(model_key, ModelKey::HazardRate) {
        let id = curves.credit_curves.first().cloned().ok_or_else(|| {
            Error::Validation(
                "instrument declares no hazard curve; hazard_rate model requires one".into(),
            )
        })?;
        let arc = market.get_hazard(id.as_str())?;
        (Some(id), Some(arc))
    } else {
        (None, None)
    };
    let recovery_rate = hazard_arc.as_ref().map(|h| h.recovery_rate());

    // --- Build one schedule, retaining MBS diagnostics from the same projection. ---
    let schedule = terms.schedule;
    let mbs_state = terms.pool_states;
    let dc_ctx = DayCountContext::default();

    // Survival probability at `as_of` under the hazard curve's own time origin.
    // The exporter must report *conditional* survival Q(as_of, T) = S(T)/S(as_of)
    // so the PV is correct even when the hazard curve's base date differs from
    // `as_of` (a seasoned instrument or a reused prior-day curve). This mirrors
    // the hazard-rate pricing kernel, which renormalizes by S(as_of).
    let survival_at_as_of = match hazard_arc.as_ref() {
        Some(h) => {
            let s0 = h.sp_on_date(as_of_date)?;
            if !s0.is_finite() || s0 <= 0.0 {
                return Err(Error::Validation(format!(
                    "instrument_cashflows: hazard curve '{}' implies survival probability {s0} \
                     at as_of {as_of_date}; an already-defaulted name cannot be exported as a \
                     surviving cashflow stream — value recovery proceeds instead. \
                     Check the hazard curve's base date and calibration.",
                    credit_curve_id
                        .as_ref()
                        .map(|id| id.as_str())
                        .unwrap_or("<unknown>")
                )));
            }
            Some(s0)
        }
        None => None,
    };

    let mut rows = Vec::with_capacity(schedule.get_flows().len());
    let mut envelope_currency = reporting_currency;
    let row_discounts: Vec<_> = schedule
        .get_flows()
        .iter()
        .map(|flow| {
            let id = currency_discount_curves
                .get(&flow.get_amount().currency())
                .unwrap_or(&discount_curve_id);
            if id == &discount_curve_id {
                Ok(std::sync::Arc::clone(&primary_discount))
            } else {
                market.get_discount(id.as_str())
            }
        })
        .collect::<Result<_>>()?;
    let discount_factors: Vec<_> = schedule
        .get_flows()
        .iter()
        .zip(&row_discounts)
        .map(|(flow, discount)| {
            if flow.get_date() <= as_of_date {
                Ok(1.0)
            } else {
                discount.df_between_dates(as_of_date, flow.get_date())
            }
        })
        .collect::<Result<_>>()?;
    let row_discount_refs: Vec<&dyn Discounting> = row_discounts
        .iter()
        .map(|d| d.as_ref() as &dyn Discounting)
        .collect();
    let native_pvs = credit_adjusted_cashflow_pvs(
        schedule.get_flows(),
        &row_discount_refs,
        hazard_arc.as_deref(),
        recovery_rate,
        as_of_date,
    )?;

    let accrual_notionals = accrual_start_balances(&schedule)?;

    for (row_index, flow) in schedule.get_flows().iter().enumerate() {
        let ccy = flow.get_amount().currency();
        if envelope_currency.is_none() {
            envelope_currency = Some(ccy);
        }

        let row_discount_curve_id = currency_discount_curves
            .get(&ccy)
            .unwrap_or(&discount_curve_id);
        let row_discount = &row_discounts[row_index];
        let curve_day_count = row_discount.day_count();
        let year_fraction =
            curve_day_count.signed_year_fraction(as_of_date, flow.get_date(), dc_ctx)?;

        // Flows on or before `as_of` are already settled (holder view): they
        // are not part of present value, matching `core::cashflow::npv` and
        // therefore `Instrument::value` / `base_value` (2026-06-09 core quant
        // review: market-standard position value excludes flows with
        // `date <= as_of`). Discounting them would also extrapolate the curve
        // backwards and can return DF > 1. The rows stay in the export for the
        // audit trail (face amount, DF 1, no default adjustment) but carry
        // `pv = 0` so `total_pv` reconciles with `base_value` — including for
        // T+0 instruments like a deposit valued on its effective date, whose
        // initial notional exchange settles on `as_of`.
        let settled = flow.get_date() <= as_of_date;
        let (discount_factor, survival_probability) = if settled {
            let sp = if hazard_arc.is_some() {
                Some(1.0)
            } else {
                None
            };
            (1.0, sp)
        } else {
            // Date-based discounting: `DiscountCurve::df` expects time from
            // the curve's own `base_date`, not from `as_of`. For a seasoned
            // instrument (`as_of != base_date`), feeding an `as_of`-relative
            // year fraction into `df` lands on the wrong time origin and
            // breaks reconciliation with `Instrument::value`, which uses
            // `df_between_dates`. Use the same date-based helper here.
            let df = discount_factors[row_index];
            let sp = match (hazard_arc.as_ref(), survival_at_as_of) {
                (Some(h), Some(s0)) => {
                    // Conditional survival Q(as_of, T) = S(T) / S(as_of).
                    let s_t = h.sp_on_date(flow.get_date())?;
                    Some((s_t / s0).clamp(0.0, 1.0))
                }
                _ => None,
            };
            (df, sp)
        };

        let native_pv = native_pvs[row_index];
        let row_reporting_currency = envelope_currency.unwrap_or(ccy);
        let base_pv = market
            .convert_money(
                Money::from_model_value(native_pv, ccy)?,
                row_reporting_currency,
                as_of_date,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            )?
            .amount
            .amount();
        let fx_rate = if row_reporting_currency == ccy {
            None
        } else {
            Some(
                market
                    .fx_required()?
                    .rate(finstack_quant_core::money::fx::FxQuery::new(
                        ccy,
                        row_reporting_currency,
                        as_of_date,
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                    ))?
                    .rate,
            )
        };
        let pv = crate::instruments::lifecycle::apply_scenario_raw_value(instrument, base_pv);

        let mbs_row = mbs_state.as_ref().and_then(|m| m.get(&flow.get_date()));
        let row_balance = terms
            .flow_balances
            .as_ref()
            .map(|balances| {
                balances.get(row_index).copied().ok_or_else(|| {
                    Error::Validation(format!(
                        "cashflow export: {} flow balances for {} flows",
                        balances.len(),
                        schedule.get_flows().len()
                    ))
                })
            })
            .transpose()?;

        let inflation_index_ratio = terms
            .index_ratios
            .as_ref()
            .and_then(|ratios| ratios.get(&flow.get_date()).copied());

        rows.push(CashflowRow {
            date: flow.get_date(),
            amount: flow.get_amount().amount(),
            currency: ccy,
            kind: flow.get_kind(),
            accrual_factor: flow.get_accrual_factor(),
            accrual_start: flow
                .get_accrual()
                .as_ref()
                .map(|accrual| accrual.get_start()),
            accrual_end: flow.get_accrual().as_ref().map(|accrual| accrual.get_end()),
            accrual_day_count: flow
                .get_accrual()
                .as_ref()
                .map(|accrual| accrual.get_day_count()),
            accrual_notional: accrual_notionals
                .as_ref()
                .and_then(|balances| balances[row_index]),
            index_rate: flow
                .get_accrual()
                .as_ref()
                .and_then(|accrual| accrual.get_projected_index_rate()),
            principal_delta: flow.get_principal_delta().map(|delta| delta.amount()),
            principal_date: flow.get_balance_date(),
            year_fraction,
            rate: flow.get_rate(),
            reset_date: flow.get_reset_date(),
            discount_factor,
            discount_curve_id: row_discount_curve_id.clone(),
            survival_probability,
            inflation_index_ratio,
            prepayment_smm: mbs_row.map(|s| s.smm),
            beginning_balance: mbs_row
                .map(|s| s.beginning_balance)
                .or(row_balance.map(|(before, _)| before)),
            ending_balance: mbs_row
                .map(|s| s.ending_balance)
                .or(row_balance.map(|(_, after)| after)),
            native_pv,
            fx_rate,
            pv,
        });
    }

    // The reporting currency comes from the schedule's flows. An empty
    // schedule (or one whose currency couldn't be inferred for any other
    // reason) is a real problem for an XccySwap / FxSwap export, where a
    // silent USD default would mis-tag `total_pv` against the wrong unit.
    // Fail loudly instead.
    let currency = envelope_currency.ok_or_else(|| {
        Error::Validation(format!(
            "instrument_cashflows: cannot determine reporting currency for instrument '{instrument_id}' \
             — schedule has no flows with a currency stamp. \
             This typically indicates a corrupt or empty cashflow schedule."
        ))
    })?;

    let total_pv = sum_pvs(rows.iter().map(|row| row.pv))?;

    // Compare against the same selected registry result that supplied the
    // effective date. Per-flow and model PVs use different compensated sums,
    // so allow a small numerical tolerance while still catching real drift.
    if canonical_result.value.currency() != currency {
        return Err(Error::Validation(format!(
            "instrument_cashflows: exported currency {currency} does not match canonical price currency {} for instrument '{instrument_id}'",
            canonical_result.value.currency()
        )));
    }
    let base = canonical_result.value.amount();
    let tol = (base.abs() * 1e-6).max(1e-6);
    if (total_pv - base).abs() > tol {
        return Err(Error::Validation(format!(
            "instrument_cashflows: per-flow PV {total_pv} does not reconcile with canonical {model_key} price {base} for instrument '{instrument_id}' (tolerance {tol}); this instrument/model requires a model-specific cashflow decomposition"
        )));
    }

    Ok(InstrumentCashflowEnvelope {
        instrument_id,
        currency,
        model: model_key.to_string(),
        as_of: as_of_date,
        discount_curve_id,
        credit_curve_id,
        recovery_rate,
        scenario_price_shock_decimal: instrument
            .get_scenario_pricing_overrides()
            .and_then(|overrides| overrides.scenario_price_shock_decimal),
        flows: rows,
        total_pv,
        reconciles_with_base_value: true,
    })
}

/// Outstanding principal at each flow's accrual start, row-aligned.
///
/// Returns `Ok(None)` when the schedule cannot replay a single-currency
/// balance path (no issue-date metadata, multi-currency flows, or no accrual
/// periods); rows without an accrual period map to `None`. Genuine balance
/// replay errors (such as principal repayments exceeding outstanding balance
/// or decimal overflow) are propagated.
fn accrual_start_balances(
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
) -> Result<Option<Vec<Option<f64>>>> {
    if schedule.get_meta().issue_date.is_none() {
        return Ok(None);
    }
    let flows = schedule.get_flows();
    let notional_currency = schedule.get_notional().initial.currency();
    // A single scalar balance path is only meaningful when every flow settles
    // in the schedule's notional currency (multi-currency swaps carry one
    // principal path per leg).
    if flows
        .iter()
        .any(|flow| flow.get_amount().currency() != notional_currency)
    {
        return Ok(None);
    }
    let mut starts: Vec<Date> = flows
        .iter()
        .filter_map(|flow| {
            flow.get_accrual()
                .as_ref()
                .map(|accrual| accrual.get_start())
        })
        .collect();
    if starts.is_empty() {
        return Ok(None);
    }
    starts.sort_unstable();
    starts.dedup();
    let balances = schedule.outstanding_at_dates(&starts)?;
    Ok(Some(
        flows
            .iter()
            .map(|flow| {
                let start = flow.get_accrual().as_ref()?.get_start();
                let index = starts.binary_search(&start).ok()?;
                Some(balances[index].amount())
            })
            .collect(),
    ))
}

fn sum_pvs<I>(pvs: I) -> finstack_quant_core::Result<f64>
where
    I: IntoIterator<Item = f64>,
{
    let mut acc = NeumaierAccumulator::new();
    for pv in pvs {
        acc.add(pv)?;
    }
    acc.get_total()
}

#[cfg(test)]
mod tests {
    use super::{InstrumentCashflowEnvelope, sum_pvs};
    use finstack_quant_core::currency::Currency;

    fn flow(
        date: &str,
        currency: &str,
        kind: &str,
        amount: f64,
        native_pv: f64,
    ) -> serde_json::Value {
        serde_json::json!({
            "date": date,
            "amount": amount,
            "currency": currency,
            "kind": kind,
            "accrual_factor": 0.0,
            "year_fraction": 1.0,
            "rate": null,
            "discount_factor": 1.0,
            "discount_curve_id": "USD-OIS",
            "native_pv": native_pv,
            "pv": native_pv * 2.0,
        })
    }

    fn envelope(flows: Vec<serde_json::Value>) -> InstrumentCashflowEnvelope {
        serde_json::from_value(serde_json::json!({
            "instrument_id": "X",
            "currency": "USD",
            "model": "discounting",
            "as_of": "2025-01-15",
            "discount_curve_id": "USD-OIS",
            "flows": flows,
            "total_pv": 0.0,
            "reconciles_with_base_value": true,
        }))
        .expect("valid envelope")
    }

    #[test]
    fn ladder_splits_by_row_currency_in_first_appearance_order_on_native_pv() {
        let ladders = envelope(vec![
            flow("2026-01-15", "EUR", "fixed", 10.0, 9.0),
            flow("2026-06-15", "USD", "fixed", 20.0, 18.0),
            flow("2027-01-15", "EUR", "notional", 100.0, 80.0),
            flow("2026-09-15", "EUR", "fixed", 5.0, 4.0),
        ])
        .calendar_year_ladder_by_currency()
        .expect("ladders");

        assert_eq!(
            ladders.iter().map(|l| l.currency).collect::<Vec<_>>(),
            [Currency::EUR, Currency::USD]
        );
        let eur = &ladders[0].rows;
        assert_eq!(eur.iter().map(|r| r.year).collect::<Vec<_>>(), [2026, 2027]);
        assert_eq!(eur[0].non_principal, 15.0);
        // Native PV, never the reporting-currency `pv` column.
        assert_eq!(eur[0].pv, 13.0);
        assert_eq!(eur[1].principal, 100.0);
        assert_eq!(ladders[1].rows[0].pv, 18.0);
    }

    #[test]
    fn ladder_of_no_flows_is_empty() {
        let ladders = envelope(vec![])
            .calendar_year_ladder_by_currency()
            .expect("ladders");
        assert!(ladders.is_empty());
    }

    #[test]
    fn total_pv_uses_compensated_summation_for_mixed_sign_flows() {
        let total = sum_pvs([1.0e16, 1.0, -1.0e16]).expect("finite pvs");

        assert_eq!(total, 1.0);
    }

    #[test]
    fn schedule_balances_stay_empty_without_an_outstanding_principal() {
        let terms = super::CashflowExportTerms::from_schedule(
            finstack_quant_cashflows::schedule_from_dated_flows(
                vec![(
                    finstack_quant_core::dates::Date::from_calendar_date(
                        2025,
                        time::Month::June,
                        2,
                    )
                    .expect("date"),
                    finstack_quant_core::money::Money::from((100_i64, Currency::USD)),
                )],
                finstack_quant_core::cashflow::CFKind::Fixed,
                finstack_quant_core::dates::DayCount::Act360,
                finstack_quant_cashflows::ScheduleBuildOpts::default(),
            )
            .expect("schedule"),
        );
        assert!(terms.flow_balances.is_none());
        let no_issue_date = terms
            .with_schedule_balances()
            .expect("no issue date is not an error");
        assert!(no_issue_date.flow_balances.is_none());
    }

    #[test]
    fn accrual_start_balances_propagates_replay_errors_and_skips_issueless() {
        use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
        use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
        use finstack_quant_core::dates::{Date, DayCount, DayCountContextState};
        use finstack_quant_core::money::Money;

        let issue = Date::from_calendar_date(2025, time::Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2025, time::Month::July, 1).expect("date");
        let accrual = CashFlowAccrual::new(
            issue,
            end,
            DayCount::Act360,
            None,
            DayCountContextState::default(),
        )
        .expect("accrual");
        let coupon = CashFlowParams::new(
            end,
            None,
            Money::from((5_i64, Currency::USD)),
            CFKind::Fixed,
            0.5,
            Some(0.10),
        )
        .with_accrual(accrual)
        .build()
        .expect("coupon flow");

        // Without issue_date, balance replay is skipped cleanly.
        let issueless = CashFlowSchedule::from_flows(
            vec![coupon.clone()],
            Notional::par(100.0, Currency::USD).expect("notional"),
            DayCount::Act360,
            CashFlowMeta::default(),
        );
        assert!(
            super::accrual_start_balances(&issueless)
                .expect("issueless returns Ok(None)")
                .is_none()
        );

        // With issue_date, over-repayment is a real balance-replay error and must propagate.
        let over_repay = CashFlowParams::new(
            end,
            None,
            Money::from((200_i64, Currency::USD)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal_delta(Money::from((-200_i64, Currency::USD)))
        .with_principal_date(end)
        .build()
        .expect("notional flow");
        let corrupt = CashFlowSchedule::from_flows(
            vec![over_repay, coupon],
            Notional::par(100.0, Currency::USD).expect("notional"),
            DayCount::Act360,
            CashFlowMeta {
                issue_date: Some(issue),
                ..CashFlowMeta::default()
            },
        );
        let err = super::accrual_start_balances(&corrupt)
            .expect_err("over-repayment must not be swallowed");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    // schema-rejection-test
    fn cashflow_export_types_reject_unknown_fields() {
        let mut row_json = flow("2026-01-15", "USD", "fixed", 10.0, 9.0);
        row_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<super::CashflowRow>(row_json).is_err());

        let mut env_json = serde_json::to_value(envelope(vec![])).expect("serialize");
        env_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<InstrumentCashflowEnvelope>(env_json).is_err());
    }
}
