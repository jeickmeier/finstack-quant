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
//! beginning_balance, ending_balance, closing_outstanding, native_pv, fx_rate, pv`.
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
//! `closing_outstanding` is the exact principal at the economic close of the
//! principal date (payment date for rows without one) when covered by a tracked
//! schedule. Only producer-supplied pool states populate the period balances.
//!
//! **CMO tranche pool state** is intentionally exported as `null`: the waterfall
//! engine does not yet expose a stable per-tranche balance hook for this path.

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodPlan};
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

/// Exact `Money` reconciliation of an exported total against its pricing target.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashflowReconciliation {
    /// Target price in the reporting currency.
    pub reference: Money,
    /// Sum of attributed row and recovery PVs in the reporting currency.
    pub total: Money,
    /// Exact signed difference `total - reference`.
    pub signed_residual: Money,
    /// Non-negative tolerance bound applied in the reporting currency.
    pub applied_bound: Money,
}

impl CashflowReconciliation {
    fn checked(reference: Money, total: Money, applied_bound: Money) -> Result<Self> {
        if reference.currency() != total.currency()
            || reference.currency() != applied_bound.currency()
        {
            return Err(Error::CurrencyMismatch {
                expected: reference.currency(),
                actual: if reference.currency() != total.currency() {
                    total.currency()
                } else {
                    applied_bound.currency()
                },
            });
        }
        if applied_bound.amount_decimal().is_sign_negative() {
            return Err(Error::Validation(format!(
                "reconciliation bound must be non-negative, got {applied_bound}"
            )));
        }
        let signed_residual = total.checked_sub(reference)?;
        if signed_residual.amount_decimal().abs() > applied_bound.amount_decimal() {
            return Err(Error::Validation(format!(
                "cashflow reconciliation failed: total {total}, reference {reference}, signed_residual {signed_residual}, bound {applied_bound}"
            )));
        }
        Ok(Self {
            reference,
            total,
            signed_residual,
            applied_bound,
        })
    }

    fn validate(&self, expected_currency: Currency) -> Result<()> {
        if self.reference.currency() != expected_currency
            || self.total.currency() != expected_currency
            || self.signed_residual.currency() != expected_currency
            || self.applied_bound.currency() != expected_currency
        {
            return Err(Error::Validation(
                "reconciliation currency does not match envelope reporting currency".into(),
            ));
        }
        if self.applied_bound.amount_decimal().is_sign_negative() {
            return Err(Error::Validation(
                "reconciliation bound must be non-negative".into(),
            ));
        }
        let computed = self.total.checked_sub(self.reference)?;
        if computed != self.signed_residual {
            return Err(Error::Validation(format!(
                "tampered reconciliation signed_residual: stored {}, expected {computed}",
                self.signed_residual
            )));
        }
        if self.signed_residual.amount_decimal().abs() > self.applied_bound.amount_decimal() {
            return Err(Error::Validation(format!(
                "reconciliation residual {} exceeds bound {}",
                self.signed_residual, self.applied_bound
            )));
        }
        Ok(())
    }
}

/// Top-level cashflow envelope returned by [`instrument_cashflows`].
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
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
    /// Recovery fraction declared by the credit valuation owner, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_rate: Option<f64>,
    /// Scenario price shock applied to every row `pv` and to `total_pv`, as a
    /// decimal (`-0.10` = multiplied by 0.90). Absent when rows are unshocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_price_shock_decimal: Option<f64>,
    /// Owner-declared pre-event principal, opening date and inclusive
    /// coverage for a tracked schedule. Absent for untracked native events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening: Option<finstack_quant_cashflows::builder::Opening>,
    /// Per-row enriched cashflows.
    pub flows: Vec<CashflowRow>,
    /// Separately attributed default-time recovery, excluded from contractual cash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recovery: Vec<RecoveryContribution>,
    /// Total reporting-currency PV of promised cash and model recovery.
    pub total_pv: f64,
    /// Exact `Money` reconciliation of the unadjusted decomposition against the
    /// unshocked base price before applying any scenario multiplier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unadjusted_reconciliation: Option<CashflowReconciliation>,
    /// Exact `Money` reconciliation of the scenario-adjusted decomposition against
    /// the scenario-adjusted price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjusted_reconciliation: Option<CashflowReconciliation>,
    /// `true` when both unadjusted and adjusted totals agree with canonical
    /// pricing. The exporter and restore validator reject non-reconciling envelopes.
    pub reconciles_with_base_value: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct InstrumentCashflowEnvelopeWire {
    instrument_id: String,
    currency: Currency,
    model: String,
    as_of: Date,
    #[serde(default)]
    discount_curve_id: Option<CurveId>,
    #[serde(default)]
    credit_curve_id: Option<CurveId>,
    #[serde(default)]
    recovery_rate: Option<f64>,
    #[serde(default)]
    scenario_price_shock_decimal: Option<f64>,
    #[serde(default)]
    opening: Option<finstack_quant_cashflows::builder::Opening>,
    flows: Vec<CashflowRow>,
    #[serde(default)]
    recovery: Vec<RecoveryContribution>,
    total_pv: f64,
    #[serde(default)]
    unadjusted_reconciliation: Option<CashflowReconciliation>,
    #[serde(default)]
    adjusted_reconciliation: Option<CashflowReconciliation>,
    reconciles_with_base_value: bool,
}

impl<'de> serde::Deserialize<'de> for InstrumentCashflowEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let wire = InstrumentCashflowEnvelopeWire::deserialize(deserializer)?;
        Self::try_from(wire).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<InstrumentCashflowEnvelopeWire> for InstrumentCashflowEnvelope {
    type Error = Error;

    fn try_from(wire: InstrumentCashflowEnvelopeWire) -> Result<Self> {
        if !wire.reconciles_with_base_value {
            return Err(Error::Validation(
                "cannot restore non-reconciling cashflow envelope (reconciles_with_base_value=false)".into(),
            ));
        }
        if !wire.total_pv.is_finite() {
            return Err(Error::Validation(format!(
                "cashflow envelope total_pv must be finite, got {}",
                wire.total_pv
            )));
        }
        if let Some(shock) = wire.scenario_price_shock_decimal
            && (!shock.is_finite() || shock < -1.0)
        {
            return Err(Error::Validation(format!(
                "cashflow envelope scenario_price_shock_decimal must be finite and >= -1.0, got {shock}"
            )));
        }
        if let Some(recovery) = wire.recovery_rate
            && (!recovery.is_finite() || !(0.0..=1.0).contains(&recovery))
        {
            return Err(Error::Validation(format!(
                "cashflow envelope recovery_rate must be finite and in [0, 1], got {recovery}"
            )));
        }
        let mut exact_native_amounts = Vec::with_capacity(wire.flows.len() + wire.recovery.len());
        let mut can_sum_exact = wire.scenario_price_shock_decimal.is_none();
        let mut sum = NeumaierAccumulator::new();
        for row in &wire.flows {
            let native_pv = row.qualified_native_pv()?;
            if !row.pv.is_finite() {
                return Err(Error::Validation(format!(
                    "cashflow row pv must be finite, got {}",
                    row.pv
                )));
            }
            if let Some(fx) = row.fx_rate
                && (!fx.is_finite() || fx <= 0.0)
            {
                return Err(Error::Validation(format!(
                    "cashflow row fx_rate must be finite and > 0, got {fx}"
                )));
            }
            if can_sum_exact {
                if row.fx_rate.is_some() {
                    can_sum_exact = false;
                } else if let Some(native) = native_pv {
                    if native.currency() == wire.currency {
                        exact_native_amounts.push(native);
                    } else {
                        can_sum_exact = false;
                    }
                } else if row.pv != 0.0 {
                    can_sum_exact = false;
                }
            }
            sum.add(row.pv)?;
        }
        for item in &wire.recovery {
            if item.date <= wire.as_of {
                return Err(Error::Validation(format!(
                    "recovery interval end {} must be after as_of {}",
                    item.date, wire.as_of
                )));
            }
            if !item.pv.is_finite() {
                return Err(Error::Validation(format!(
                    "recovery contribution pv must be finite, got {}",
                    item.pv
                )));
            }
            if can_sum_exact {
                if item.native_pv.currency() == wire.currency {
                    exact_native_amounts.push(item.native_pv);
                } else {
                    can_sum_exact = false;
                }
            }
            sum.add(item.pv)?;
        }
        let summed_pv = if can_sum_exact {
            Money::zero(wire.currency)
                .checked_sum(exact_native_amounts)?
                .amount()
        } else {
            sum.get_total()?
        };
        let sum_tol = (wire.total_pv.abs() * 1e-6).max(1e-6);
        if (summed_pv - wire.total_pv).abs() > sum_tol {
            return Err(Error::Validation(format!(
                "cashflow envelope total_pv {} does not match sum of row and recovery PVs {summed_pv} (tolerance {sum_tol})",
                wire.total_pv
            )));
        }
        if let Some(recon) = &wire.unadjusted_reconciliation {
            recon.validate(wire.currency)?;
        }
        if let Some(recon) = &wire.adjusted_reconciliation {
            recon.validate(wire.currency)?;
            let adj_tol = (wire.total_pv.abs() * 1e-6).max(1e-6);
            if (recon.total.amount() - wire.total_pv).abs() > adj_tol {
                return Err(Error::Validation(format!(
                    "adjusted reconciliation total {} does not match total_pv {}",
                    recon.total, wire.total_pv
                )));
            }
        }
        Ok(Self {
            instrument_id: wire.instrument_id,
            currency: wire.currency,
            model: wire.model,
            as_of: wire.as_of,
            discount_curve_id: wire.discount_curve_id,
            credit_curve_id: wire.credit_curve_id,
            recovery_rate: wire.recovery_rate,
            scenario_price_shock_decimal: wire.scenario_price_shock_decimal,
            opening: wire.opening,
            flows: wire.flows,
            recovery: wire.recovery,
            total_pv: wire.total_pv,
            unadjusted_reconciliation: wire.unadjusted_reconciliation,
            adjusted_reconciliation: wire.adjusted_reconciliation,
            reconciles_with_base_value: wire.reconciles_with_base_value,
        })
    }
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
    pub cash: Vec<Option<(Money, f64)>>,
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
                column!(principal_delta, NullableFloat64, |row| row
                    .principal_delta
                    .map(|value| value.amount())),
                column!(principal_date, NullableDate),
                column!(year_fraction, NullableFloat64),
                column!(rate, NullableFloat64),
                column!(reset_date, NullableDate),
                column!(discount_factor, NullableFloat64),
                column!(discount_curve_id, NullableString, |row| row
                    .discount_curve_id
                    .as_ref()
                    .map(ToString::to_string)),
                column!(survival_probability, NullableFloat64),
                column!(inflation_index_ratio, NullableFloat64),
                column!(prepayment_smm, NullableFloat64),
                column!(beginning_balance, NullableFloat64),
                column!(ending_balance, NullableFloat64),
                column!(closing_outstanding, NullableFloat64, |row| row
                    .closing_outstanding
                    .map(|value| value.amount())),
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
    /// Rejects inconsistent native amounts, invalid PVs or a total outside the monetary range.
    pub fn totals_by_kind(&self) -> Result<TableEnvelope> {
        let mut groups: indexmap::IndexMap<
            (CFKind, Currency),
            (Vec<Money>, NeumaierAccumulator, u32),
        > = indexmap::IndexMap::new();
        for row in &self.flows {
            row.qualified_native_pv()?;
            let (amount, pv, count) = groups.entry((row.kind, row.currency)).or_insert((
                Vec::new(),
                NeumaierAccumulator::new(),
                0,
            ));
            amount.push(row.qualified_amount()?);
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
            amounts.push(Money::zero(currency).checked_sum(amount)?.amount());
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
    /// arithmetic error when the total exceeds the monetary range.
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
        let mut amounts = Vec::new();
        for row in self.flows.iter().filter(|row| {
            row.kind.is_cash_settlement()
                && kinds.contains(&row.kind)
                && row.date > start
                && row.date <= end
        }) {
            if *currency.get_or_insert(row.currency) != row.currency {
                return Err(Error::Validation(format!(
                    "cash_amount of instrument '{}' mixes {} and {} flows; select one currency's kinds",
                    self.instrument_id,
                    currency.unwrap_or(row.currency),
                    row.currency
                )));
            }
            amounts.push(row.qualified_amount()?);
        }
        Money::zero(currency.unwrap_or(self.currency)).checked_sum(amounts)
    }

    /// Bucket priced native cash and recovery contributions by period and currency.
    /// Each total is in the paying currency, before FX and scenario price shocks.
    /// Reporting PV applies the owner's FX rate and then the envelope's scenario multiplier.
    ///
    /// # Arguments
    ///
    /// * `periods` - Contiguous Gregorian or fiscal plan with half-open boundaries.
    ///   Cash uses payment date and recovery uses the end of its model default interval.
    ///
    /// # Errors
    ///
    /// Returns a validation or arithmetic error for invalid periods or amounts.
    pub fn native_pv_by_period(
        &self,
        periods: &PeriodPlan,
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
    /// Rejects inconsistent native assignments or a total outside the monetary range.
    pub fn calendar_year_ladder_by_currency(
        &self,
    ) -> finstack_quant_core::Result<Vec<CurrencyLadder>> {
        // Non-principal, principal and native PV sums by currency and payment year.
        type Years = BTreeMap<i32, [Vec<Money>; 3]>;
        let mut groups: indexmap::IndexMap<Currency, Years> = indexmap::IndexMap::new();
        for row in &self.flows {
            let native_pv = row.qualified_native_pv()?;
            if !row.kind.is_cash_settlement() {
                continue;
            }
            let years = groups.entry(row.currency).or_default();
            let [non_principal, principal, pv] = years.entry(row.date.year()).or_default();
            if row.kind.is_principal_like() {
                principal.push(row.qualified_amount()?);
            } else {
                non_principal.push(row.qualified_amount()?);
            }
            if let Some(native_pv) = native_pv {
                pv.push(native_pv);
            }
        }
        // A model recovery contributes PV to its default year and no cash to either column.
        for row in &self.recovery {
            let years = groups.entry(row.native_pv.currency()).or_default();
            let [_, _, pv] = years.entry(row.date.year()).or_default();
            pv.push(row.native_pv);
        }
        groups
            .into_iter()
            .map(|(currency, years)| {
                let rows = years
                    .into_iter()
                    .map(|(year, [non_principal, principal, pv])| {
                        Ok(CalendarYearLadderRow {
                            year,
                            non_principal: Money::zero(currency)
                                .checked_sum(non_principal)?
                                .amount(),
                            principal: Money::zero(currency).checked_sum(principal)?.amount(),
                            pv: Money::zero(currency).checked_sum(pv)?.amount(),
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
    /// Exact signed amount from the source row, before any model attribution.
    pub native_amount: Money,
    /// Floating-point display of the original signed cashflow in row currency.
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
    /// Absent without an accrual period or a tracked close covering its start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accrual_notional: Option<f64>,
    /// Index rate (annualized decimal) before spread, gearing, caps and
    /// floors, for floating coupons. `rate` is the all-in rate after them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_rate: Option<f64>,
    /// Exact signed principal change in row currency. An explicit zero
    /// differs from the absence of a principal instruction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_delta: Option<Money>,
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
    /// `None` for excluded rows with no discount horizon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_fraction: Option<f64>,
    /// Projected / contractual rate when present (floats, real-coupon rates, etc.).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Reset date when the flow is a floating-rate fixing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub reset_date: Option<Date>,
    /// `df(as_of, date)`.
    /// `None` for excluded rows; `Some(1.0)` for cash due on the valuation date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_factor: Option<f64>,
    /// Discount curve used for this row; absent for undiscounted rows (such as
    /// variation-margin futures with no discount curve).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_curve_id: Option<CurveId>,
    /// Owner-supplied survival conditional on the effective valuation date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_probability: Option<f64>,
    /// Inflation index ratio (populated for index-linked flows).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inflation_index_ratio: Option<f64>,
    /// Single Monthly Mortality for the period (populated for agency MBS).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prepayment_smm: Option<f64>,
    /// Tracked closing principal at `principal_date` or, without a principal
    /// movement, at the payment date. Absent outside the stock coverage interval.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closing_outstanding: Option<Money>,
    /// Producer-supplied pool balance at the start of an agency MBS period.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beginning_balance: Option<f64>,
    /// Producer-supplied pool balance at the end of an agency MBS period.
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
    fn qualified_amount(&self) -> Result<Money> {
        if self.native_amount.currency() != self.currency
            || self.native_amount.amount().to_bits() != self.amount.to_bits()
        {
            return Err(Error::Validation(
                "cashflow display does not match its native amount".into(),
            ));
        }
        Ok(self.native_amount)
    }

    fn qualified_native_pv(&self) -> Result<Option<Money>> {
        if let Some(value) = self.native_pv {
            self.qualified_amount()?;
            let valid_df = self
                .discount_factor
                .is_some_and(|df| df.is_finite() && df > 0.0);
            let valid_yf = self.year_fraction.is_some_and(f64::is_finite);
            if !valid_df
                || !valid_yf
                || self
                    .survival_probability
                    .is_some_and(|p| !(0.0..=1.0).contains(&p))
            {
                return Err(Error::Validation(
                    "invalid discount factor, year fraction, or survival on a priced row".into(),
                ));
            }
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
        } else if self.pv != 0.0
            || self.fx_rate.is_some()
            || self.survival_probability.is_some()
            || self.discount_factor.is_some()
            || self.year_fraction.is_some()
        {
            return Err(Error::Validation(
                "excluded cashflow cannot carry attributed value or model annotations".into(),
            ));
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
                        curve_id: row
                            .discount_curve_id
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default(),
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
    /// Row-aligned inflation index ratio for each exported flow (same length as
    /// `schedule.get_flows()`). Distinguishes same-day raw coupon ratios from
    /// floored principal ratios; `None` entries export an empty cell.
    pub index_ratios: Option<Vec<Option<f64>>>,
    /// Export eligible rows with an identity discount factor (`1.0`) and no
    /// native discount curve (for undiscounted variation-margin contracts).
    pub undiscounted: bool,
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
            undiscounted: false,
        }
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

    let terms = instrument.cashflow_export_terms_for_model(market, as_of_date, model_key)?;
    let schedule = terms.schedule;
    if !terms.undiscounted
        && instrument.cashflow_discount_curve().is_none()
        && terms.discount_curve_id.is_none()
        && terms.currency_discount_curves.is_empty()
        && terms.row_discount_curves.as_ref().is_none_or(Vec::is_empty)
    {
        return Err(Error::Validation(format!(
            "{instrument_id} has no model-specific cashflow decomposition with a native source"
        )));
    }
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
    if credit.as_ref().is_some_and(|attribution| {
        attribution.curve_id.as_str().trim().is_empty()
            || !(0.0..=1.0).contains(&attribution.recovery_rate)
            || attribution
                .recovery
                .iter()
                .any(|(date, _)| *date <= as_of_date)
    }) {
        return Err(Error::Validation(
            "invalid credit attribution source, recovery rate or interval endpoint".into(),
        ));
    }
    let credit_curve_id = credit.as_ref().map(|v| v.curve_id.clone());
    let recovery_rate = credit.as_ref().map(|v| v.recovery_rate);
    let convert_native = |amount: Money| -> Result<(Money, Option<f64>)> {
        if let Some(&rate) = terms.reporting_fx_rates.get(&amount.currency()) {
            return Ok((amount.convert_at_rate_f64(currency, rate)?, Some(rate)));
        }
        let converted = market.convert_money(
            amount,
            currency,
            as_of_date,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        )?;
        Ok((converted.amount, converted.rate.map(|quote| quote.rate)))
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
    if terms
        .index_ratios
        .as_ref()
        .is_some_and(|ratios| ratios.len() != schedule.get_flows().len())
    {
        return Err(Error::Validation(format!(
            "{instrument_id}: index ratios must match the source row count"
        )));
    }
    let mut rows = Vec::with_capacity(schedule.get_flows().len());
    let balances = closing_balances(&schedule)?;
    let mut reporting_values = Vec::with_capacity(schedule.get_flows().len());

    for (row_index, flow) in schedule.get_flows().iter().enumerate() {
        let ccy = flow.get_amount().currency();
        let row_discount_curve_id = if terms.undiscounted {
            None
        } else {
            Some(
                terms
                    .row_discount_curves
                    .as_ref()
                    .and_then(|curves| curves.get(row_index))
                    .or_else(|| currency_discount_curves.get(&ccy))
                    .ok_or_else(|| {
                        Error::Validation(format!(
                            "{instrument_id}: missing native discount curve assignment for {ccy}"
                        ))
                    })?,
            )
        };
        let date = flow.get_date();
        let eligible = flow.get_kind().is_cash_settlement()
            && (date > as_of_date
                || (date == as_of_date && instrument.includes_cashflows_on(as_of_date)?));
        let attributed = credit.as_ref().and_then(|model| model.cash[row_index]);
        if attributed.is_some_and(|(_, survival)| !eligible || !(0.0..=1.0).contains(&survival)) {
            return Err(Error::Validation(
                "invalid survival or credit PV on an ineligible cashflow".into(),
            ));
        }
        let (credit_pv, survival_probability) = attributed.unzip();
        let included = eligible && (credit.is_none() || credit_pv.is_some());
        let (native_pv, year_fraction, discount_factor) = if !included {
            (None, None, None)
        } else if date == as_of_date || terms.undiscounted {
            (
                Some(credit_pv.unwrap_or_else(|| flow.get_amount())),
                Some(0.0),
                Some(1.0),
            )
        } else {
            let curve_id = row_discount_curve_id.ok_or_else(|| {
                Error::Validation(format!(
                    "{instrument_id}: missing native discount curve assignment for {ccy}"
                ))
            })?;
            let source = market.get_discounting(curve_id.as_str())?;
            let value = if credit.is_some() {
                credit_pv
            } else {
                instrument.discounted_cashflow(flow, source.as_ref(), as_of_date)?
            };
            if value.is_none() {
                (None, None, None)
            } else {
                let factor = source.df_between_dates(as_of_date, date)?;
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(Error::Validation("invalid relative discount factor".into()));
                }
                (
                    value,
                    Some(source.day_count().signed_year_fraction(
                        as_of_date,
                        date,
                        source.day_count_context(),
                    )?),
                    Some(factor),
                )
            }
        };
        let (pv, fx_rate) = if let Some(native) = native_pv {
            if native.currency() != ccy {
                return Err(Error::CurrencyMismatch {
                    expected: ccy,
                    actual: native.currency(),
                });
            }
            let (base_pv, rate) = convert_native(native)?;
            reporting_values.push(base_pv);
            (
                crate::instruments::lifecycle::apply_scenario_raw_value(
                    instrument,
                    base_pv.amount(),
                )?,
                rate,
            )
        } else {
            (0.0, None)
        };

        let mbs_row = mbs_state.as_ref().and_then(|m| m.get(&flow.get_date()));
        let inflation_index_ratio = terms
            .index_ratios
            .as_ref()
            .and_then(|ratios| ratios.get(row_index).copied().flatten());

        rows.push(CashflowRow {
            date: flow.get_date(),
            native_amount: flow.get_amount(),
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
            accrual_notional: flow
                .get_accrual()
                .as_ref()
                .and_then(|a| balances.get(&a.get_start()))
                .map(|v| v.amount()),
            index_rate: flow
                .get_accrual()
                .as_ref()
                .and_then(|accrual| accrual.get_projected_index_rate()),
            principal_delta: flow.get_principal_delta(),
            principal_date: flow.get_balance_date(),
            settlement_source: flow.get_settlement_source().cloned().map(Box::new),
            year_fraction,
            rate: flow.get_rate(),
            reset_date: flow.get_reset_date(),
            discount_factor,
            discount_curve_id: row_discount_curve_id.cloned(),
            survival_probability,
            inflation_index_ratio,
            prepayment_smm: mbs_row.map(|s| s.smm),
            closing_outstanding: balances
                .get(&flow.get_balance_date().unwrap_or(flow.get_date()))
                .copied(),
            beginning_balance: mbs_row.map(|s| s.beginning_balance),
            ending_balance: mbs_row.map(|s| s.ending_balance),
            native_pv,
            fx_rate,
            pv,
        });
    }

    let mut recovery = Vec::new();
    if let Some(attribution) = credit {
        for (date, native_pv) in attribution.recovery {
            let (base_pv, _) = convert_native(native_pv)?;
            reporting_values.push(base_pv);
            let pv = crate::instruments::lifecycle::apply_scenario_raw_value(
                instrument,
                base_pv.amount(),
            )?;
            recovery.push(RecoveryContribution {
                date,
                native_pv,
                pv,
            });
        }
    }
    // Reconcile both the unadjusted decomposition (against unshocked base PV)
    // and the scenario-adjusted decomposition (against final PV) in exact
    // `Money` arithmetic so a `-1.0` shock can never mask an unadjusted error.
    let scenario_shock = instrument
        .get_scenario_pricing_overrides()
        .and_then(|overrides| overrides.scenario_price_shock_decimal);
    let unshocked_base = canonical_result
        .provenance
        .as_ref()
        .and_then(|provenance| provenance.unshocked_value)
        .or_else(|| scenario_shock.is_none().then_some(canonical_result.value))
        .ok_or_else(|| {
            Error::Validation(format!(
                "instrument_cashflows: missing unshocked base PV provenance for shocked instrument '{instrument_id}'"
            ))
        })?;
    if unshocked_base.currency() != currency {
        return Err(Error::Validation(format!(
            "instrument_cashflows: exported currency {currency} does not match unshocked base price currency {} for instrument '{instrument_id}'",
            unshocked_base.currency()
        )));
    }
    if canonical_result.value.currency() != currency {
        return Err(Error::Validation(format!(
            "instrument_cashflows: exported currency {currency} does not match canonical price currency {} for instrument '{instrument_id}'",
            canonical_result.value.currency()
        )));
    }
    let unadjusted_total = Money::zero(currency).checked_sum(reporting_values)?;
    let unadjusted_bound = reconciliation_bound(unshocked_base)?;
    let unadjusted_reconciliation =
        CashflowReconciliation::checked(unshocked_base, unadjusted_total, unadjusted_bound)?;

    let adjusted_total =
        crate::instruments::lifecycle::apply_scenario_value(instrument, unadjusted_total)?;
    let adjusted_bound = reconciliation_bound(canonical_result.value)?;
    let adjusted_reconciliation =
        CashflowReconciliation::checked(canonical_result.value, adjusted_total, adjusted_bound)?;

    let total_pv = adjusted_total.amount();
    if !total_pv.is_finite()
        || rows.iter().any(|row| !row.pv.is_finite())
        || recovery.iter().any(|row| !row.pv.is_finite())
    {
        return Err(Error::Validation(
            "non-finite scenario PV in cashflow export".into(),
        ));
    }

    Ok(InstrumentCashflowEnvelope {
        opening: schedule.get_opening().copied(),
        instrument_id,
        currency,
        model: model_key.to_string(),
        as_of: as_of_date,
        discount_curve_id,
        credit_curve_id,
        recovery_rate,
        scenario_price_shock_decimal: scenario_shock,
        flows: rows,
        recovery,
        total_pv,
        unadjusted_reconciliation: Some(unadjusted_reconciliation),
        adjusted_reconciliation: Some(adjusted_reconciliation),
        reconciles_with_base_value: true,
    })
}

fn reconciliation_bound(reference: Money) -> Result<Money> {
    let abs_ref = reference.amount_decimal().abs();
    let rel = abs_ref / rust_decimal::Decimal::from(1_000_000_u64);
    let floor = rust_decimal::Decimal::new(1, 6);
    Ok(Money::from_decimal(rel.max(floor), reference.currency()))
}

/// Query the entire economic batch once per covered date. Intraday row
/// ordering conveys no information about the balance.
fn closing_balances(schedule: &CashFlowSchedule) -> Result<BTreeMap<Date, Money>> {
    let Some(opening) = schedule.get_opening() else {
        return Ok(BTreeMap::new());
    };
    let mut dates: Vec<_> = schedule
        .get_flows()
        .iter()
        .flat_map(|flow| {
            [
                Some(flow.get_balance_date().unwrap_or(flow.get_date())),
                flow.get_accrual().as_ref().map(|a| a.get_start()),
            ]
        })
        .flatten()
        .filter(|date| (opening.opening_date..=opening.through_date).contains(date))
        .collect();
    dates.sort_unstable();
    dates.dedup();
    let balances = schedule.outstanding_at_dates(&dates)?;
    Ok(dates.into_iter().zip(balances).collect())
}

#[cfg(test)]
mod tests {
    use super::InstrumentCashflowEnvelope;
    use finstack_quant_core::currency::Currency;

    fn flow(
        date: &str,
        currency: &str,
        kind: &str,
        amount: f64,
        discount_factor: Option<f64>,
        native_pv: Option<&str>,
        reporting_pv: f64,
    ) -> serde_json::Value {
        let year_fraction = discount_factor.map(|_| 1.0);
        serde_json::json!({
            "date": date,
            "amount": amount,
            "native_amount": {"amount": amount.to_string(), "currency": currency},
            "currency": currency,
            "kind": kind,
            "accrual_factor": 0.0,
            "year_fraction": year_fraction,
            "rate": null,
            "discount_factor": discount_factor,
            "discount_curve_id": "USD-OIS",
            "native_pv": native_pv.map(|pv| serde_json::json!({"amount": pv, "currency": currency})),
            "pv": reporting_pv,
        })
    }

    fn try_envelope(
        total_pv: f64,
        flows: Vec<serde_json::Value>,
    ) -> finstack_quant_core::Result<InstrumentCashflowEnvelope> {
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
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))
    }

    fn envelope(total_pv: f64, flows: Vec<serde_json::Value>) -> InstrumentCashflowEnvelope {
        try_envelope(total_pv, flows).expect("valid envelope")
    }

    /// Totals by kind, by hand: the two USD commitment fees add to 17 cash
    /// and 16.5 PV, the floating flow stands alone, and the EUR fee keeps its
    /// own row in first-appearance order.
    #[test]
    fn totals_by_kind_groups_kind_and_row_currency() {
        use finstack_quant_core::table::TableColumnData;
        let flows = envelope(
            119.9,
            vec![
                flow(
                    "2025-04-15",
                    "USD",
                    "commitment_fee",
                    7.0,
                    Some(1.0),
                    Some("7"),
                    7.0,
                ),
                flow(
                    "2025-07-15",
                    "USD",
                    "floating",
                    100.0,
                    Some(0.99),
                    Some("99"),
                    99.0,
                ),
                flow(
                    "2025-10-15",
                    "USD",
                    "commitment_fee",
                    10.0,
                    Some(0.95),
                    Some("9.5"),
                    9.5,
                ),
                flow(
                    "2025-10-15",
                    "EUR",
                    "commitment_fee",
                    4.0,
                    Some(1.0),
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
            125.0,
            vec![
                flow(
                    "2025-01-15",
                    "USD",
                    "commitment_fee",
                    7.0,
                    Some(1.0),
                    Some("7"),
                    7.0,
                ),
                flow(
                    "2025-04-15",
                    "USD",
                    "commitment_fee",
                    10.0,
                    Some(1.0),
                    Some("10"),
                    10.0,
                ),
                flow(
                    "2025-07-15",
                    "USD",
                    "floating",
                    100.0,
                    Some(1.0),
                    Some("100"),
                    100.0,
                ),
                flow(
                    "2026-01-15",
                    "USD",
                    "facility_fee",
                    5.0,
                    Some(1.0),
                    Some("5"),
                    5.0,
                ),
                flow(
                    "2026-04-15",
                    "USD",
                    "facility_fee",
                    3.0,
                    Some(1.0),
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
            3.0,
            vec![
                flow("2025-04-15", "USD", "fee", 1.0, Some(1.0), Some("1"), 1.0),
                flow("2025-05-15", "EUR", "fee", 1.0, Some(1.0), Some("1"), 2.0),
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
                flow(
                    "2026-01-15",
                    "EUR",
                    "fixed",
                    10.0,
                    Some(0.9),
                    Some("9"),
                    18.0,
                ),
                flow(
                    "2026-06-15",
                    "USD",
                    "fixed",
                    20.0,
                    Some(0.9),
                    Some("18"),
                    18.0,
                ),
                flow(
                    "2027-01-15",
                    "EUR",
                    "notional",
                    100.0,
                    Some(0.8),
                    Some("80"),
                    160.0,
                ),
                flow("2026-09-15", "EUR", "fixed", 5.0, Some(0.8), Some("4"), 8.0),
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
                    Some(1.0),
                    Some("9007199254740992.01"),
                    9_007_199_254_740_992.0,
                ),
                flow("2026-04-01", "EUR", "fixed", 0.0, Some(1.0), Some("0"), 0.0),
                flow(
                    "2026-04-01",
                    "USD",
                    "fixed",
                    -9_007_199_254_740_992.0,
                    Some(1.0),
                    Some("-9007199254740992"),
                    -9_007_199_254_740_992.0,
                ),
                flow("2026-04-01", "GBP", "pik", 3.0, None, None, 0.0),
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
            .native_pv_by_period(
                &finstack_quant_core::dates::build_periods("2026..2026", None)
                    .expect("annual plan"),
            )
            .expect("period report");
        assert_eq!(
            totals
                .get_amount(year.get_id(), Currency::USD)
                .expect("in plan"),
            Some(Money::from_decimal_str("0.01", Currency::USD).unwrap())
        );
        assert_eq!(
            totals
                .get_amount(year.get_id(), Currency::EUR)
                .expect("in plan"),
            Some(Money::zero(Currency::EUR))
        );
        assert_eq!(
            totals
                .get_amount(year.get_id(), Currency::GBP)
                .expect("in plan"),
            None
        );
    }

    #[test]
    fn exact_native_totals_preserve_cents_above_float_precision() {
        use finstack_quant_core::{cashflow::CFKind, money::Money};
        use time::macros::date;
        // At 2^53 the displayed values cancel. Each admitted native column
        // contains one additional cent on the receipt.
        let mut receipt = flow(
            "2026-04-01",
            "USD",
            "fixed",
            9_007_199_254_740_992.0,
            Some(1.0),
            Some("9007199254740992.01"),
            9_007_199_254_740_992.0,
        );
        receipt["native_amount"]["amount"] = serde_json::json!("9007199254740992.01");
        let payment = flow(
            "2026-04-02",
            "USD",
            "fixed",
            -9_007_199_254_740_992.0,
            Some(1.0),
            Some("-9007199254740992"),
            -9_007_199_254_740_992.0,
        );
        let report = envelope(0.01, vec![receipt, payment]);
        let cash = report
            .cash_amount(
                &[CFKind::Fixed],
                date!(2026 - 01 - 01),
                date!(2026 - 12 - 31),
            )
            .unwrap();
        assert_eq!(
            cash,
            Money::from_decimal_str("0.01", Currency::USD).unwrap()
        );
        let ladder = report.calendar_year_ladder_by_currency().unwrap();
        assert_eq!(ladder[0].rows[0].non_principal, 0.01);
        assert_eq!(ladder[0].rows[0].pv, 0.01);
    }

    #[test]
    fn unsupported_cash_attribution_is_rejected() {
        for row in [
            flow("2026-04-01", "USD", "pik", 2.0, Some(1.0), Some("2"), 2.0),
            flow("2026-04-01", "USD", "fixed", 2.0, None, None, 2.0),
            flow("2026-04-01", "USD", "fixed", 2.0, Some(0.0), Some("0"), 0.0),
            flow("2026-04-01", "USD", "pik", 2.0, Some(1.0), None, 0.0),
        ] {
            assert!(try_envelope(2.0, vec![row]).is_err());
        }
    }

    #[test]
    fn restore_rejects_tampered_totals_and_non_reconciling_envelopes() {
        let valid_flow = flow(
            "2026-04-01",
            "USD",
            "fixed",
            10.0,
            Some(0.9),
            Some("9"),
            9.0,
        );
        // Tampered total_pv must fail deserialization.
        assert!(try_envelope(99.0, vec![valid_flow.clone()]).is_err());
        // reconciles_with_base_value = false must fail deserialization.
        let non_recon = serde_json::from_value::<InstrumentCashflowEnvelope>(serde_json::json!({
            "instrument_id": "X",
            "currency": "USD",
            "model": "discounting",
            "as_of": "2025-01-15",
            "discount_curve_id": "USD-OIS",
            "flows": [valid_flow],
            "total_pv": 9.0,
            "reconciles_with_base_value": false,
        }));
        assert!(non_recon.is_err());

        let money = |amt: &str, ccy: &str| serde_json::json!({"amount": amt, "currency": ccy});
        let valid_recon = serde_json::json!({
            "reference": money("9", "USD"),
            "total": money("9", "USD"),
            "signed_residual": money("0", "USD"),
            "applied_bound": money("0.000009", "USD"),
        });
        let build_with = |unadj: serde_json::Value, adj: serde_json::Value| {
            serde_json::from_value::<InstrumentCashflowEnvelope>(serde_json::json!({
                "instrument_id": "X",
                "currency": "USD",
                "model": "discounting",
                "as_of": "2025-01-15",
                "discount_curve_id": "USD-OIS",
                "flows": [valid_flow],
                "total_pv": 9.0,
                "unadjusted_reconciliation": unadj,
                "adjusted_reconciliation": adj,
                "reconciles_with_base_value": true,
            }))
        };
        assert!(build_with(valid_recon.clone(), valid_recon.clone()).is_ok());

        // signed_residual != total - reference
        assert!(
            build_with(
                serde_json::json!({
                    "reference": money("9", "USD"),
                    "total": money("10", "USD"),
                    "signed_residual": money("0", "USD"),
                    "applied_bound": money("2", "USD"),
                }),
                valid_recon.clone(),
            )
            .is_err()
        );
        // |signed_residual| > applied_bound
        assert!(
            build_with(
                serde_json::json!({
                    "reference": money("9", "USD"),
                    "total": money("10", "USD"),
                    "signed_residual": money("1", "USD"),
                    "applied_bound": money("0.5", "USD"),
                }),
                valid_recon.clone(),
            )
            .is_err()
        );
        // currency mismatch
        assert!(
            build_with(
                serde_json::json!({
                    "reference": money("9", "EUR"),
                    "total": money("9", "EUR"),
                    "signed_residual": money("0", "EUR"),
                    "applied_bound": money("0.000009", "EUR"),
                }),
                valid_recon.clone(),
            )
            .is_err()
        );
        // negative applied_bound
        assert!(
            build_with(
                serde_json::json!({
                    "reference": money("9", "USD"),
                    "total": money("9", "USD"),
                    "signed_residual": money("0", "USD"),
                    "applied_bound": money("-0.01", "USD"),
                }),
                valid_recon.clone(),
            )
            .is_err()
        );
        // adjusted_reconciliation.total != total_pv
        assert!(
            build_with(
                valid_recon,
                serde_json::json!({
                    "reference": money("10", "USD"),
                    "total": money("10", "USD"),
                    "signed_residual": money("0", "USD"),
                    "applied_bound": money("0.00001", "USD"),
                }),
            )
            .is_err()
        );
    }

    #[test]
    fn shock_minus_one_still_rejects_unadjusted_decomposition_error() {
        use super::envelope_for_priced;
        use crate::instruments::pricing_overrides::ScenarioPricingOverrides;
        use crate::instruments::{Instrument, MarketDependencies};
        use crate::pricer::{InstrumentType, ModelKey};
        use crate::results::{ValuationProvenance, ValuationResult};
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::dates::{Date, DayCount};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::InterpStyle;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{Attributes, CurveId};
        use time::macros::date;

        #[derive(Clone)]
        struct ShockedBond {
            attrs: Attributes,
            scenario: ScenarioPricingOverrides,
            pay_date: Date,
        }
        impl CashflowScheduleSource for ShockedBond {
            fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
                Ok(Some(Money::from((100_i64, Currency::USD))))
            }
            fn raw_cashflow_schedule(
                &self,
                _market: &MarketContext,
                _as_of: Date,
            ) -> finstack_quant_core::Result<CashFlowSchedule> {
                finstack_quant_cashflows::schedule_from_dated_flows(
                    vec![(self.pay_date, Money::from((100_i64, Currency::USD)))],
                    CFKind::Fixed,
                    None,
                    CashFlowMeta::new(CashflowRepresentation::Contractual),
                )
            }
        }
        impl Instrument for ShockedBond {
            fn id(&self) -> &str {
                "SHOCKED-MINUS-ONE"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Bond
            }
            fn default_model(&self) -> ModelKey {
                ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
                Ok(MarketDependencies::new())
            }
            fn base_value(
                &self,
                _market: &MarketContext,
                _as_of: Date,
            ) -> finstack_quant_core::Result<Money> {
                Ok(Money::from((90_i64, Currency::USD)))
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn cashflow_discount_curve(&self) -> Option<&CurveId> {
                static ID: std::sync::OnceLock<CurveId> = std::sync::OnceLock::new();
                Some(ID.get_or_init(|| CurveId::new("USD-OIS")))
            }
            fn get_scenario_pricing_overrides(&self) -> Option<&ScenarioPricingOverrides> {
                Some(&self.scenario)
            }
        }

        let as_of = date!(2025 - 01 - 15);
        let pay_date = date!(2026 - 01 - 15);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.9)])
            .interp(InterpStyle::Linear)
            .day_count(DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new().insert(curve).expect("insert curve");
        let inst = ShockedBond {
            attrs: Attributes::default(),
            scenario: ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-1.0),
            pay_date,
        };
        let make_priced = |unshocked: Money| {
            let mut priced = ValuationResult::stamped(inst.id(), as_of, Money::zero(Currency::USD));
            priced.provenance = Some(ValuationProvenance {
                model: ModelKey::Discounting,
                requested_as_of: as_of,
                effective_as_of_rule: Some("requested_as_of".to_string()),
                market_dependencies: MarketDependencies::new(),
                active_bindings: Vec::new(),
                scenario_price_shock_decimal: Some(-1.0),
                unshocked_value: Some(unshocked),
                sensitivity_bumps: None,
            });
            priced
        };

        // Reconciling unshocked base PV (90 USD) succeeds and emits zero adjusted PV.
        let ok = envelope_for_priced(
            &inst,
            &market,
            ModelKey::Discounting,
            &make_priced(Money::from((90_i64, Currency::USD))),
        )
        .expect("reconciling -1.0 shock export succeeds");
        assert_eq!(ok.total_pv, 0.0);
        assert_eq!(
            ok.unadjusted_reconciliation.as_ref().expect("unadj").total,
            Money::from((90_i64, Currency::USD))
        );
        assert_eq!(
            ok.adjusted_reconciliation.as_ref().expect("adj").total,
            Money::zero(Currency::USD)
        );

        // Mismatched unshocked base PV (100 USD vs 90 USD flows) must fail even
        // though both scale to 0 USD under s == -1.0.
        let err = envelope_for_priced(
            &inst,
            &market,
            ModelKey::Discounting,
            &make_priced(Money::from((100_i64, Currency::USD))),
        )
        .expect_err("s == -1.0 must still reject unadjusted decomposition mismatch");
        assert!(err.to_string().contains("reconciliation failed"));
    }

    #[test]
    fn ladder_of_no_flows_is_empty() {
        let ladders = envelope(0.0, vec![])
            .calendar_year_ladder_by_currency()
            .expect("ladders");
        assert!(ladders.is_empty());
    }

    #[test]
    fn fixed_fee_exports_the_full_closing_batch_on_its_settlement_date() {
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
                date!(2025 - 01 - 01),
                date!(2026 - 01 - 01),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    economic,
                    date!(2025 - 02 - 14),
                    cash(-80_000_000),
                    cash(80_000_000),
                    CFKind::Amortization,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event");
        for date in [date!(2025 - 02 - 07), economic, date!(2025 - 02 - 12)] {
            let _ = builder
                .fee(FeeSpec::Fixed {
                    date,
                    amount: cash(1_000),
                })
                .expect("valid fee");
        }
        let schedule = builder.build(None, None).unwrap();
        let balances = super::closing_balances(&schedule).expect("closing balances");
        assert_eq!(balances[&date!(2025 - 02 - 07)], cash(100_000_000));
        assert_eq!(balances[&economic], cash(20_000_000));
        assert_eq!(balances[&date!(2025 - 02 - 12)], cash(20_000_000));
    }

    #[test]
    fn closing_balances_require_tracking_and_reject_excess_repayment() {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
        };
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

        let untracked = CashFlowSchedule::from_flows(
            vec![coupon.clone()],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
        .expect("untracked cash");
        assert!(super::closing_balances(&untracked).unwrap().is_empty());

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
            Some(Opening {
                opening_date: issue,
                through_date: end,
                balance: Money::from((100_i64, Currency::USD)),
            }),
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        );
        let err = corrupt.expect_err("over-repayment must prevent admission");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    // schema-rejection-test
    fn cashflow_export_types_reject_unknown_fields() {
        let mut row_json = flow(
            "2026-01-15",
            "USD",
            "fixed",
            10.0,
            Some(0.9),
            Some("9"),
            9.0,
        );
        row_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<super::CashflowRow>(row_json).is_err());

        let mut env_json = serde_json::to_value(envelope(0.0, vec![])).expect("serialize");
        env_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<InstrumentCashflowEnvelope>(env_json).is_err());
    }

    #[test]
    fn restore_sums_exact_native_pv_without_f64_cancellation() {
        let pos = flow(
            "2026-01-15",
            "USD",
            "fixed",
            9_007_199_254_740_992.0,
            Some(1.0),
            Some("9007199254740992.01"),
            9_007_199_254_740_992.0,
        );
        let neg = flow(
            "2026-01-15",
            "USD",
            "fixed",
            -9_007_199_254_740_992.0,
            Some(1.0),
            Some("-9007199254740992"),
            -9_007_199_254_740_992.0,
        );
        let restored = try_envelope(0.01, vec![pos.clone(), neg.clone()])
            .expect("exact Decimal native_pv sum preserves 0.01");
        assert!((restored.total_pv - 0.01).abs() < 1e-12);
        assert!(try_envelope(0.0, vec![pos, neg]).is_err());
    }
}
