//! Per-flow cashflow export with discount-factor / survival-probability / PV enrichment.
//!
//! Provides [`instrument_cashflows`], the Rust cashflow envelope behind the
//! Python and WASM `instrument_cashflows` bindings. Produces a structured envelope for any instrument
//! that is priceable under either the `Discounting` or `HazardRate` model. For
//! supported models, the sum of promised cash PV and model recovery PV reconciles to the canonical price.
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
//! [`CashflowExportTerms`]: index-linked bonds supply index ratios and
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

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::market_data::context::MarketContext;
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
use finstack_quant_cashflows::builder::CashFlowSchedule;
use std::collections::{BTreeMap, HashMap};

// Envelope schema

/// Top-level cashflow envelope returned by [`instrument_cashflows`].
#[derive(Debug, Clone, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstrumentCashflowEnvelope {
    /// Instrument identifier.
    pub instrument_id: String,
    /// Reporting currency used for row PVs and `total_pv`.
    pub currency: Currency,
    /// Model key used (`"discounting"` or `"hazard_rate"`).
    pub model: String,
    /// Valuation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Primary discount curve assigned to a native leg in the reporting currency.
    /// Absent when both legs settle in other currencies. Each row names its actual curve.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_curve_id: Option<CurveId>,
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
    /// Separately attributed default-time recovery, excluded from contractual cash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recovery: Vec<RecoveryContribution>,
    /// Total reporting-currency PV of promised cash and model recovery.
    pub total_pv: f64,
    /// `true` when `total_pv` agrees with the instrument's canonical
    /// `base_value` (`Instrument::value`) within rounding tolerance. The
    /// exporter returns an error instead of emitting a non-reconciling
    /// envelope, so every successful response carries `true`.
    pub reconciles_with_base_value: bool,
}

/// A model recovery PV attributed to defaults in the interval ending on `date`.
#[derive(Debug, Clone, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryContribution {
    /// Last day of the default interval, independent of contractual settlements.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Model PV at valuation in the recoverable claim's own currency, before scenario shocks.
    pub native_pv: Money,
    /// Scenario-adjusted PV in the envelope reporting currency.
    pub pv: f64,
}

/// Credit components supplied by the instrument that prices the claim.
pub struct CreditAttribution {
    /// Issuer hazard source used in this decomposition.
    pub curve_id: CurveId,
    /// Fraction of funded principal recovered in the selected model.
    pub recovery_rate: f64,
    /// Aligned promised cash PV and conditional survival for each source row.
    pub cash: Vec<(Option<Money>, f64)>,
    /// Native PV of recovery during each interval, dated at its endpoint.
    pub recovery: Vec<(Date, Money)>,
}

/// Calendar-year non-principal / principal / PV totals for one reporting year.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarYearLadderRow {
    /// Calendar year of the grouped cashflows (Gregorian, as on `Date::year`).
    pub year: i32,
    /// Sum of amounts that are not [`CFKind::is_principal_like`] in that year,
    /// in the flow's native units (interest, fees, recovery, and unknown-kind
    /// flows are not mixed in: unknown labels are rejected).
    pub non_principal: f64,
    /// Sum of [`CFKind::is_principal_like`] amounts in that year.
    pub principal: f64,
    /// Sum of present values in that year, in the same units as `non_principal`.
    pub pv: f64,
}

/// One row currency's calendar-year ladder from an [`InstrumentCashflowEnvelope`].
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurrencyLadder {
    /// Row currency every figure of `rows` is stated in.
    pub currency: Currency,
    /// Calendar-year non-principal, principal and native PV totals, by ascending year.
    pub rows: Vec<CalendarYearLadderRow>,
}

impl InstrumentCashflowEnvelope {
    /// Export the numeric, date and label fields in row and field declaration order.
    /// Metadata `settlement_sources` maps zero-based row indexes to fixing provenance
    /// for settled derivatives when supplied.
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
        let mut metadata = indexmap::IndexMap::new();
        if rows.iter().any(|row| row.settlement_source.is_some()) {
            let sources: serde_json::Map<_, _> = rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| {
                    row.settlement_source
                        .as_ref()
                        .map(|source| (index.to_string(), serde_json::json!(source)))
                })
                .collect();
            metadata.insert(
                "settlement_sources".to_owned(),
                serde_json::Value::Object(sources),
            );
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
                column!(native_pv, NullableFloat64, |row| row
                    .native_pv
                    .map(|value| value.amount())),
                column!(fx_rate, NullableFloat64),
                column!(pv, Float64),
            ],
            metadata,
        )
    }

    /// Sum the flows' undiscounted amounts and present values by kind.
    ///
    /// One row per cashflow kind and row currency, in order of first
    /// appearance in [`flows`](Self::flows). `amount` adds the rows' signed
    /// amounts, from the holder's perspective, in the row currency before
    /// discounting, FX and scenario price shocks. `pv` adds the rows' present
    /// values in the envelope's reporting currency. Model recovery is not a
    /// flow and is not included; [`total_pv`](Self::total_pv) still counts it.
    ///
    /// # Returns
    ///
    /// A table with columns `kind`, `currency`, `amount`, `pv` and `count`.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a total is not finite.
    pub fn totals_by_kind(&self) -> Result<TableEnvelope> {
        let mut groups: indexmap::IndexMap<
            (CFKind, Currency),
            (NeumaierAccumulator, NeumaierAccumulator, u32),
        > = indexmap::IndexMap::new();
        for row in &self.flows {
            let (amount, pv, count) = groups.entry((row.kind, row.currency)).or_insert((
                NeumaierAccumulator::new(),
                NeumaierAccumulator::new(),
                0,
            ));
            amount.add(row.amount)?;
            pv.add(row.pv)?;
            *count += 1;
        }
        let mut kinds = Vec::with_capacity(groups.len());
        let mut currencies = Vec::with_capacity(groups.len());
        let mut amounts = Vec::with_capacity(groups.len());
        let mut pvs = Vec::with_capacity(groups.len());
        let mut counts = Vec::with_capacity(groups.len());
        for ((kind, currency), (amount, pv, count)) in groups {
            kinds.push(kind.to_string());
            currencies.push(currency.to_string());
            amounts.push(amount.get_total()?);
            pvs.push(pv.get_total()?);
            counts.push(count);
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("kind", TableColumnData::String(kinds)),
                TableColumn::new("currency", TableColumnData::String(currencies)),
                TableColumn::new("amount", TableColumnData::Float64(amounts)),
                TableColumn::new("pv", TableColumnData::Float64(pvs)),
                TableColumn::new("count", TableColumnData::UInt32(counts)),
            ],
            indexmap::IndexMap::new(),
        )
    }

    /// Total cash of the selected kinds paid after `start` and up to and
    /// including `end`, undiscounted, in the flows' currency.
    ///
    /// Answers questions such as "what fees does the borrower pay in the next
    /// year": the window `(start, end]` holds a period's cash, which is paid at
    /// the period end. Amounts are the rows' signed `amount`, from the holder's
    /// perspective, before discounting, FX and scenario price shocks; model
    /// recovery is not cash and never counts.
    ///
    /// # Arguments
    ///
    /// * `kinds` - Cashflow kinds to add, at least one (for example
    ///   `CFKind::CommitmentFee` and `CFKind::FacilityFee`).
    /// * `start` - Exclusive start of the payment window; a flow paid on this
    ///   date is not counted.
    /// * `end` - Inclusive end of the payment window, after `start`.
    ///
    /// # Returns
    ///
    /// The total as [`Money`] in the selected flows' currency, or zero in the
    /// envelope's [`currency`](Self::currency) when no flow is selected.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `kinds` is empty, `end` is not after
    /// `start` or the selected flows are in more than one currency, and an
    /// internal error when the total is not finite.
    pub fn cash_amount(&self, kinds: &[CFKind], start: Date, end: Date) -> Result<Money> {
        if kinds.is_empty() {
            return Err(Error::Validation(
                "cash_amount needs at least one cashflow kind".into(),
            ));
        }
        if end <= start {
            return Err(Error::Validation(format!(
                "cash_amount window end {end} must be after its start {start}"
            )));
        }
        let mut currency = None;
        let mut total = NeumaierAccumulator::new();
        for row in self
            .flows
            .iter()
            .filter(|row| kinds.contains(&row.kind) && row.date > start && row.date <= end)
        {
            if *currency.get_or_insert(row.currency) != row.currency {
                return Err(Error::Validation(format!(
                    "cash_amount of instrument '{}' mixes {} and {} flows; select one currency's kinds",
                    self.instrument_id,
                    currency.unwrap_or(row.currency),
                    row.currency
                )));
            }
            total.add(row.amount)?;
        }
        Money::from_model_value(total.get_total()?, currency.unwrap_or(self.currency))
    }

    /// Bucket priced native cash and recovery contributions by period and currency.
    /// Each total is in the paying currency, before FX and scenario price shocks.
    /// Reporting PV applies the owner's FX rate and then the envelope's scenario multiplier.
    ///
    /// # Arguments
    ///
    /// * `periods` - Ordered, disjoint reporting periods with half-open date boundaries.
    ///   Cash uses payment date and recovery uses the end of its model default interval.
    ///
    /// # Errors
    ///
    /// Returns a validation or arithmetic error for invalid periods or amounts.
    pub fn native_pv_by_period(
        &self,
        periods: &[Period],
    ) -> Result<finstack_quant_cashflows::aggregation::PeriodAggregation> {
        let mut values = Vec::new();
        for flow in &self.flows {
            if let Some(native) = flow.qualified_native_pv()? {
                values.push((flow.date, native));
            }
        }
        values.extend(self.recovery.iter().map(|item| (item.date, item.native_pv)));
        finstack_quant_cashflows::aggregation::aggregate_by_period(&values, periods)
    }

    /// Calendar-year ladders of this envelope, one per row currency.
    ///
    /// Currencies never mix: a ladder sums only the flows settling in its currency.
    /// The ladders follow the first appearance of each currency in `flows`, and
    /// each one reads [`CashflowRow::native_pv`], the row-currency PV before FX
    /// conversion and any scenario price shock, because a ladder's PVs are in the
    /// units of its amounts. Ladders count cash only: PIK capitalization and
    /// defaulted-notional write-down rows contribute to no column. Model recovery
    /// contributes to PV only, dated at the end of its default interval.
    ///
    /// # Errors
    ///
    /// Returns an error when an amount or native PV is non-finite.
    pub fn calendar_year_ladder_by_currency(
        &self,
    ) -> finstack_quant_core::Result<Vec<CurrencyLadder>> {
        // Non-principal, principal and native PV sums by currency and payment year.
        type Years = BTreeMap<i32, [NeumaierAccumulator; 3]>;
        let mut groups: indexmap::IndexMap<Currency, Years> = indexmap::IndexMap::new();
        for row in &self.flows {
            let years = groups.entry(row.currency).or_default();
            if !row.kind.is_cash_settlement() {
                continue;
            }
            let [non_principal, principal, pv] = years.entry(row.date.year()).or_default();
            if row.kind.is_principal_like() {
                principal.add(row.amount)?;
            } else {
                non_principal.add(row.amount)?;
            }
            if let Some(native_pv) = row.qualified_native_pv()? {
                pv.add(native_pv.amount())?;
            }
        }
        // A model recovery contributes PV to its default year and no cash to either column.
        for row in &self.recovery {
            let years = groups.entry(row.native_pv.currency()).or_default();
            let [_, _, pv] = years.entry(row.date.year()).or_default();
            pv.add(row.native_pv.amount())?;
        }
        groups
            .into_iter()
            .map(|(currency, years)| {
                let rows = years
                    .into_iter()
                    .map(|(year, [non_principal, principal, pv])| {
                        Ok(CalendarYearLadderRow {
                            year,
                            non_principal: non_principal.get_total()?,
                            principal: principal.get_total()?,
                            pv: pv.get_total()?,
                        })
                    })
                    .collect::<finstack_quant_core::Result<_>>()?;
                Ok(CurrencyLadder { currency, rows })
            })
            .collect()
    }
}

/// Single-row enriched cashflow view.
#[derive(Debug, Clone, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashflowRow {
    /// Payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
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
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub accrual_start: Option<Date>,
    /// Contractual accrual-period end behind `accrual_factor`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub accrual_end: Option<Date>,
    /// Day-count convention that turns the accrual period into `accrual_factor`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accrual_day_count: Option<finstack_quant_core::dates::DayCount>,
    /// Outstanding principal at `accrual_start`, in row currency, after any
    /// principal effective on that date. This is the opening balance, not an
    /// average: a draw or repayment later in the period does not change it, and
    /// the coupon then differs from `accrual_notional * rate * accrual_factor`.
    /// Absent when the flow has no accrual period or the schedule has no issue
    /// date to replay balances from.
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
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub principal_date: Option<Date>,
    /// Contract and fixing authority behind a settled derivative payoff, if supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_source: Option<Box<finstack_quant_core::cashflow::SettlementSource>>,
    /// Year fraction from `as_of` to `date` under the discount curve's day count.
    pub year_fraction: f64,
    /// Projected / contractual rate when present (floats, real-coupon rates, etc.).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Reset date when the flow is a floating-rate fixing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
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
    /// scenario price shock. Absent when the pricer excludes this source row.
    pub native_pv: Option<Money>,
    /// FX rate (reporting currency per unit of row currency) applied to
    /// `native_pv`. Absent when the row is already in the reporting currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_rate: Option<f64>,
    /// Per-flow present value in the envelope reporting currency, after FX
    /// conversion and any scenario price shock. Model recovery is attributed separately.
    pub pv: f64,
}

impl CashflowRow {
    fn qualified_native_pv(&self) -> Result<Option<Money>> {
        if let Some(value) = self.native_pv {
            if self.currency != value.currency() {
                return Err(Error::CurrencyMismatch {
                    expected: self.currency,
                    actual: value.currency(),
                });
            }
            if !self.kind.is_cash_settlement() {
                return Err(Error::Validation(
                    "a noncash source row cannot carry contractual cash PV".into(),
                ));
            }
        }
        Ok(self.native_pv)
    }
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
/// `priced.value`. This optional diagnostic preserves an admitted price on
/// export failure and reports the reason outside the entry budget. Call
/// [`instrument_cashflows`] when a reconciled decomposition is required.
pub(crate) fn pricing_trace(
    instrument: &dyn Instrument,
    market: &MarketContext,
    model_key: ModelKey,
    priced: &crate::results::ValuationResult,
    explain: finstack_quant_core::explain::ExplainOpts,
) -> finstack_quant_core::Result<finstack_quant_core::explain::ExplanationTrace> {
    use finstack_quant_core::explain::{ExplanationTrace, TraceEntry};

    let mut trace = ExplanationTrace::new("pricing", explain.max_entries)?;
    let envelope = ensure_decomposable(instrument, model_key)
        .and_then(|()| envelope_for_priced(instrument, market, model_key, priced));
    match envelope {
        Ok(envelope) => {
            let total = envelope
                .flows
                .len()
                .checked_add(envelope.recovery.len())
                .ok_or_else(|| {
                    finstack_quant_core::Error::Internal("Pricing trace count overflow".into())
                })?;
            for row in &envelope.flows {
                trace.push(|| {
                    TraceEntry::cashflow_pv(finstack_quant_core::explain::CashflowProjection {
                        date: row.date,
                        cashflow_amount: row.amount,
                        cashflow_currency: row.currency,
                        discount_factor: row.discount_factor,
                        pv_amount: row.pv,
                        pv_currency: envelope.currency,
                        curve_id: row.discount_curve_id.to_string(),
                        survival_probability: row.survival_probability,
                    })
                })?;
            }
            for item in &envelope.recovery {
                trace.push(|| {
                    TraceEntry::step(
                        "default_recovery_pv",
                        "Discounted recovery on the funded claim during the default interval",
                        Some(serde_json::json!({
                            "interval_end": item.date, "native_pv": item.native_pv,
                            "pv_amount": item.pv, "pv_currency": envelope.currency,
                        })),
                    )
                })?;
            }
            trace.finish_pricing(Ok(total))
        }
        Err(error) => trace.finish_pricing(Err(error.to_string())),
    }
}

/// How the cashflow exporter decomposes one instrument into dated, discounted
/// flows.
///
/// [`Instrument::cashflow_export_terms`] returns these; the default exports the
/// instrument's own schedule on its assigned native discount curve, and
/// instruments with several leg currencies, a projected (prepaying) schedule
/// or inflation-indexed flows fill the optional parts.
#[derive(Debug, Clone)]
pub struct CashflowExportTerms {
    /// Flows to export, in schedule order.
    pub schedule: CashFlowSchedule,
    /// Discount curve per flow currency when legs settle in several currencies;
    /// foreign currencies without an assignment are rejected.
    pub currency_discount_curves: HashMap<Currency, CurveId>,
    /// Row-aligned curve assignments for different discounting legs in the same
    /// currency. Takes precedence over the coarser currency association.
    pub row_discount_curves: Option<Vec<CurveId>>,
    /// Cash FX rates into the reporting currency for products whose pricing quote
    /// has an explicit override or value date. Other currencies use valuation-date spot.
    pub reporting_fx_rates: HashMap<Currency, f64>,
    /// Primary native discount curve on a reporting-currency leg. When absent,
    /// use its explicit currency mapping or the static cash schedule's assigned source.
    pub discount_curve_id: Option<CurveId>,
    /// Currency of reported PVs. When absent, the registered pricer supplies it.
    pub reporting_currency: Option<Currency>,
    /// Pool paydown state per payment date for prepaying pools.
    pub pool_states: Option<HashMap<Date, CashflowPoolState>>,
    /// Inflation index ratio per flow date for index-linked flows; a date
    /// without a ratio exports an empty cell.
    pub index_ratios: Option<HashMap<Date, f64>>,
    flow_balances: Option<Vec<Option<(f64, f64)>>>,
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
            row_discount_curves: None,
            reporting_fx_rates: HashMap::new(),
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
    /// balances and leaves the balance columns empty. A dated settlement
    /// without accrual metadata uses the stock then in effect. If principal
    /// moves on that date, its intraday position is unknown and both cells
    /// remain empty.
    ///
    /// # Errors
    ///
    /// Propagates currency mismatches or decimal overflow from balance replay.
    pub fn with_schedule_balances(mut self) -> Result<Self> {
        if self.schedule.get_meta().issue_date.is_some()
            && !self.schedule.get_meta().untracked_principal
        {
            self.flow_balances = Some(
                self.schedule
                    .balances_by_flow()?
                    .into_iter()
                    .map(|pair| pair.map(|(before, after)| (before.amount(), after.amount())))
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

/// Decompose an already priced discounting / hazard-rate result into per-flow rows.
///
/// `canonical_result` must come from the registered `model_key` pricer for
/// `instrument`; its `as_of` is the effective valuation date and its `value`
/// is the reconciliation target.
fn envelope_for_priced(
    instrument: &dyn Instrument,
    market: &MarketContext,
    model_key: ModelKey,
    canonical_result: &crate::results::ValuationResult,
) -> Result<InstrumentCashflowEnvelope> {
    let instrument_id = instrument.id().to_string();
    let as_of_date = canonical_result.as_of;

    let terms = instrument.cashflow_export_terms(market, as_of_date)?;
    let schedule = terms.schedule;
    let mbs_state = terms.pool_states;
    let currency = terms
        .reporting_currency
        .unwrap_or(canonical_result.value.currency());
    let mut currency_discount_curves = terms.currency_discount_curves;
    let discount_curve_id = terms
        .discount_curve_id
        .or_else(|| currency_discount_curves.get(&currency).cloned())
        .or_else(|| instrument.cashflow_discount_curve().cloned());
    if let Some(curve_id) = &discount_curve_id {
        currency_discount_curves
            .entry(currency)
            .or_insert_with(|| curve_id.clone());
    }
    let credit = if model_key == ModelKey::HazardRate {
        instrument.credit_cashflow_attribution(market, as_of_date, &schedule)?
    } else {
        None
    };
    if credit
        .as_ref()
        .is_some_and(|v| v.cash.len() != schedule.get_flows().len())
    {
        return Err(Error::Validation(
            "credit PV attribution length differs from source cashflows".into(),
        ));
    }
    let credit_curve_id = credit.as_ref().map(|v| v.curve_id.clone());
    let recovery_rate = credit.as_ref().map(|v| v.recovery_rate);
    let convert_native = |amount: Money| -> Result<(f64, Option<f64>)> {
        if let Some(&rate) = terms.reporting_fx_rates.get(&amount.currency()) {
            return Ok((
                amount.convert_at_rate_f64(currency, rate)?.amount(),
                Some(rate),
            ));
        }
        let converted = market.convert_money(
            amount,
            currency,
            as_of_date,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        )?;
        Ok((
            converted.amount.amount(),
            converted.rate.map(|quote| quote.rate),
        ))
    };
    if terms
        .row_discount_curves
        .as_ref()
        .is_some_and(|curves| curves.len() != schedule.get_flows().len())
    {
        return Err(Error::Validation(format!(
            "{instrument_id}: native discount assignments must match the source row count"
        )));
    }
    let mut rows = Vec::with_capacity(schedule.get_flows().len());
    let accrual_notionals = accrual_start_balances(&schedule)?;

    for (row_index, flow) in schedule.get_flows().iter().enumerate() {
        let ccy = flow.get_amount().currency();
        let row_discount_curve_id = terms
            .row_discount_curves
            .as_ref()
            .and_then(|curves| curves.get(row_index))
            .or_else(|| currency_discount_curves.get(&ccy))
            .ok_or_else(|| {
                Error::Validation(format!(
                    "{instrument_id}: missing native discount curve assignment for {ccy}"
                ))
            })?;
        // An admitted settlement due at the valuation cutoff has no tenor.
        // Its entitlement and signed cash are already resolved by the source.
        let (year_fraction, discount_factor, native_pv, survival_probability) = if flow.get_date()
            == as_of_date
            && flow.get_kind() == CFKind::DerivativeSettlement
            && credit.is_none()
        {
            let payable = instrument.includes_cashflows_on(as_of_date)?;
            (0.0, 1.0, payable.then(|| flow.get_amount()), None)
        } else {
            let row_discount = market.get_discounting(row_discount_curve_id.as_str())?;
            let year_fraction = row_discount.day_count().signed_year_fraction(
                as_of_date,
                flow.get_date(),
                row_discount.day_count_context(),
            )?;
            let discount_factor = if flow.get_date() <= as_of_date {
                1.0
            } else {
                row_discount.df_between_dates(as_of_date, flow.get_date())?
            };
            let (native_pv, survival_probability) = if let Some(attribution) = &credit {
                let (value, survival) = attribution.cash[row_index];
                (value, value.map(|_| survival))
            } else {
                (
                    instrument.discounted_cashflow(flow, row_discount.as_ref(), as_of_date)?,
                    None,
                )
            };
            (
                year_fraction,
                discount_factor,
                native_pv,
                survival_probability,
            )
        };
        let native_money = native_pv.unwrap_or_else(|| Money::zero(ccy));
        if native_money.currency() != ccy {
            return Err(Error::CurrencyMismatch {
                expected: ccy,
                actual: native_money.currency(),
            });
        }
        let (base_pv, fx_rate) = convert_native(native_money)?;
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
            .transpose()?
            .flatten();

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
            settlement_source: flow.get_settlement_source().cloned().map(Box::new),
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

    let mut recovery = Vec::new();
    if let Some(attribution) = credit {
        for (date, native_pv) in attribution.recovery {
            let (base_pv, _) = convert_native(native_pv)?;
            let pv = crate::instruments::lifecycle::apply_scenario_raw_value(instrument, base_pv);
            recovery.push(RecoveryContribution {
                date,
                native_pv,
                pv,
            });
        }
    }
    let total_pv = sum_pvs(
        rows.iter()
            .map(|row| row.pv)
            .chain(recovery.iter().map(|item| item.pv)),
    )?;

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
        recovery,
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
    if schedule.get_meta().issue_date.is_none() || schedule.get_meta().untracked_principal {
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
        discount_factor: f64,
        native_pv: Option<&str>,
        reporting_pv: f64,
    ) -> serde_json::Value {
        serde_json::json!({
            "date": date,
            "amount": amount,
            "currency": currency,
            "kind": kind,
            "accrual_factor": 0.0,
            "year_fraction": 1.0,
            "rate": null,
            "discount_factor": discount_factor,
            "discount_curve_id": "USD-OIS",
            "native_pv": native_pv.map(|pv| serde_json::json!({"amount": pv, "currency": currency})),
            "pv": reporting_pv,
        })
    }

    fn envelope(total_pv: f64, flows: Vec<serde_json::Value>) -> InstrumentCashflowEnvelope {
        serde_json::from_value(serde_json::json!({
            "instrument_id": "X",
            "currency": "USD",
            "model": "discounting",
            "as_of": "2025-01-15",
            "discount_curve_id": "USD-OIS",
            "flows": flows,
            "total_pv": total_pv,
            "reconciles_with_base_value": true,
        }))
        .expect("valid envelope")
    }

    /// Totals by kind, by hand: the two USD commitment fees add to 17 cash
    /// and 16.5 PV, the floating flow stands alone, and the EUR fee keeps its
    /// own row in first-appearance order.
    #[test]
    fn totals_by_kind_groups_kind_and_row_currency() {
        use finstack_quant_core::table::TableColumnData;
        let flows = envelope(
            0.0,
            vec![
                flow(
                    "2025-04-15",
                    "USD",
                    "commitment_fee",
                    7.0,
                    1.0,
                    Some("7"),
                    7.0,
                ),
                flow(
                    "2025-07-15",
                    "USD",
                    "floating",
                    100.0,
                    0.99,
                    Some("99"),
                    99.0,
                ),
                flow(
                    "2025-10-15",
                    "USD",
                    "commitment_fee",
                    10.0,
                    0.95,
                    Some("9.5"),
                    9.5,
                ),
                flow(
                    "2025-10-15",
                    "EUR",
                    "commitment_fee",
                    4.0,
                    1.0,
                    Some("4"),
                    4.4,
                ),
            ],
        );
        let table = flows.totals_by_kind().expect("totals");
        let column = |name: &str| {
            &table
                .get_columns()
                .iter()
                .find(|column| column.name == name)
                .expect("column")
                .data
        };
        assert_eq!(
            column("kind"),
            &TableColumnData::String(vec![
                "commitment_fee".into(),
                "floating".into(),
                "commitment_fee".into()
            ])
        );
        assert_eq!(
            column("currency"),
            &TableColumnData::String(vec!["USD".into(), "USD".into(), "EUR".into()])
        );
        assert_eq!(
            column("amount"),
            &TableColumnData::Float64(vec![17.0, 100.0, 4.0])
        );
        assert_eq!(
            column("pv"),
            &TableColumnData::Float64(vec![16.5, 99.0, 4.4])
        );
        assert_eq!(column("count"), &TableColumnData::UInt32(vec![2, 1, 1]));
    }

    /// Fees of the selected kinds paid in `(start, end]`, by hand: 10 + 5 on
    /// the fee dates inside the window; the 2025-01-15 fee is on `start` and the
    /// 2026-04-15 one after `end`, and the interest flow is another kind.
    #[test]
    fn cash_amount_adds_selected_kinds_in_the_payment_window() {
        use finstack_quant_core::cashflow::CFKind;
        use time::macros::date;
        let fees = envelope(
            0.0,
            vec![
                flow(
                    "2025-01-15",
                    "USD",
                    "commitment_fee",
                    7.0,
                    1.0,
                    Some("7"),
                    7.0,
                ),
                flow(
                    "2025-04-15",
                    "USD",
                    "commitment_fee",
                    10.0,
                    1.0,
                    Some("10"),
                    10.0,
                ),
                flow(
                    "2025-07-15",
                    "USD",
                    "floating",
                    100.0,
                    1.0,
                    Some("100"),
                    100.0,
                ),
                flow(
                    "2026-01-15",
                    "USD",
                    "facility_fee",
                    5.0,
                    1.0,
                    Some("5"),
                    5.0,
                ),
                flow(
                    "2026-04-15",
                    "USD",
                    "facility_fee",
                    3.0,
                    1.0,
                    Some("3"),
                    3.0,
                ),
            ],
        );
        let kinds = [CFKind::CommitmentFee, CFKind::FacilityFee];
        let total = fees
            .cash_amount(&kinds, date!(2025 - 01 - 15), date!(2026 - 01 - 15))
            .expect("total");
        assert_eq!(total.amount(), 15.0);
        assert_eq!(total.currency(), Currency::USD);
        let none = fees
            .cash_amount(
                &[CFKind::UsageFee],
                date!(2025 - 01 - 15),
                date!(2026 - 01 - 15),
            )
            .expect("empty");
        assert_eq!(none.amount(), 0.0);
        assert!(
            fees.cash_amount(&[], date!(2025 - 01 - 15), date!(2026 - 01 - 15))
                .is_err()
        );
        assert!(
            fees.cash_amount(&kinds, date!(2026 - 01 - 15), date!(2026 - 01 - 15))
                .is_err()
        );

        let mixed = envelope(
            0.0,
            vec![
                flow("2025-04-15", "USD", "fee", 1.0, 1.0, Some("1"), 1.0),
                flow("2025-05-15", "EUR", "fee", 1.0, 1.0, Some("1"), 2.0),
            ],
        );
        assert!(
            mixed
                .cash_amount(&[CFKind::Fee], date!(2025 - 01 - 15), date!(2026 - 01 - 15))
                .is_err()
        );
    }

    #[test]
    fn ladder_splits_by_row_currency_in_first_appearance_order_on_native_pv() {
        // Reporting inputs are in USD at a fixed quote of 2 USD per EUR.
        let ladders = envelope(
            204.0,
            vec![
                flow("2026-01-15", "EUR", "fixed", 10.0, 0.9, Some("9"), 18.0),
                flow("2026-06-15", "USD", "fixed", 20.0, 0.9, Some("18"), 18.0),
                flow(
                    "2027-01-15",
                    "EUR",
                    "notional",
                    100.0,
                    0.8,
                    Some("80"),
                    160.0,
                ),
                flow("2026-09-15", "EUR", "fixed", 5.0, 0.8, Some("4"), 8.0),
            ],
        )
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
    fn period_reporting_preserves_exact_pv_money_and_qualified_zeroes() {
        use finstack_quant_core::dates::{Period, PeriodId};
        use finstack_quant_core::money::Money;

        // At 2^53 the reporting column cannot represent the extra cent.
        let envelope = envelope(
            0.0,
            vec![
                flow(
                    "2026-04-01",
                    "USD",
                    "fixed",
                    9_007_199_254_740_992.0,
                    1.0,
                    Some("9007199254740992.01"),
                    9_007_199_254_740_992.0,
                ),
                flow("2026-04-01", "EUR", "fixed", 0.0, 1.0, Some("0"), 0.0),
                flow(
                    "2026-04-01",
                    "USD",
                    "fixed",
                    -9_007_199_254_740_992.0,
                    1.0,
                    Some("-9007199254740992"),
                    -9_007_199_254_740_992.0,
                ),
                flow("2026-04-01", "GBP", "pik", 3.0, 1.0, None, 0.0),
            ],
        );
        let table = envelope.to_table().expect("numeric presentation");
        let finstack_quant_core::table::TableColumnData::NullableFloat64(native) =
            &table.column("native_pv").unwrap().data
        else {
            panic!("native PV must preserve missingness")
        };
        assert_eq!(native[1], Some(0.0));
        assert_eq!(native[3], None);
        let year = Period::new(
            PeriodId::annual(2026).expect("annual"),
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            false,
        )
        .expect("canonical period");
        let totals = envelope
            .native_pv_by_period(std::slice::from_ref(&year))
            .expect("period report");
        assert_eq!(
            totals.get_amount(year.get_id(), Currency::USD),
            Some(Money::from_decimal_str("0.01", Currency::USD).unwrap())
        );
        assert_eq!(
            totals.get_amount(year.get_id(), Currency::EUR),
            Some(Money::zero(Currency::EUR))
        );
        assert_eq!(totals.get_amount(year.get_id(), Currency::GBP), None);
    }

    #[test]
    fn ladder_of_no_flows_is_empty() {
        let ladders = envelope(0.0, vec![])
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
    fn fixed_fee_exports_outstanding_on_its_settlement_date() {
        use finstack_quant_cashflows::builder::{CashFlowSchedule, FeeSpec, PrincipalEventSpec};
        use finstack_quant_core::{cashflow::CFKind, money::Money};
        use time::macros::date;

        let cash = |amount| Money::from((amount, Currency::USD));
        let economic = date!(2025 - 02 - 10);
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                cash(100_000_000_i64),
                date!(2025 - 01 - 01),
                date!(2026 - 01 - 01),
            )
            .add_principal_event(PrincipalEventSpec::new(
                economic,
                date!(2025 - 02 - 14),
                cash(-80_000_000),
                CFKind::Amortization,
            ));
        for date in [date!(2025 - 02 - 07), economic, date!(2025 - 02 - 12)] {
            let _ = builder.fee(FeeSpec::Fixed {
                date,
                amount: cash(1_000),
            });
        }
        let terms = super::CashflowExportTerms::from_schedule(builder.build(None, None).unwrap())
            .with_schedule_balances()
            .unwrap();
        let balances = terms.flow_balances.unwrap();
        assert_eq!(balances.len(), terms.schedule.get_flows().len());
        let fee_balances: Vec<_> = terms
            .schedule
            .get_flows()
            .iter()
            .zip(balances)
            .filter_map(|(row, balance)| (row.get_kind() == CFKind::Fee).then_some(balance))
            .collect();
        assert_eq!(
            fee_balances,
            [
                Some((100_000_000.0, 100_000_000.0)),
                None,
                Some((20_000_000.0, 20_000_000.0))
            ]
        );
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
        )
        .expect("valid schedule fixture");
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
        .with_principal(Money::from((-200_i64, Currency::USD)), end)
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
        let err = corrupt.expect_err("over-repayment must prevent admission");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    // schema-rejection-test
    fn cashflow_export_types_reject_unknown_fields() {
        let mut row_json = flow("2026-01-15", "USD", "fixed", 10.0, 0.9, Some("9"), 9.0);
        row_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<super::CashflowRow>(row_json).is_err());

        let mut env_json = serde_json::to_value(envelope(0.0, vec![])).expect("serialize");
        env_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<InstrumentCashflowEnvelope>(env_json).is_err());
    }
}
