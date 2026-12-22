//! Tabular export and row-oriented ingestion for [`CashFlowSchedule`].

use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams, SettlementSource};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, TenorUnit};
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
            kinds.push(cf_kind_to_string(flow.get_kind()));
            amounts.push(amount.amount());
            currencies.push(amount.currency().code().to_owned());
            factors.push(flow.get_accrual_factor());
            rates.push(flow.get_rate());
            accruals.push(
                flow.get_accrual()
                    .as_ref()
                    .map(encode_accrual_json)
                    .transpose()?,
            );
            principal_deltas.push(flow.get_principal_delta().map(encode_money_json));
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

        let outstanding = if include_outstanding {
            Some(self.outstanding_f64_at_dates(&dates)?)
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

#[inline]
fn cf_kind_to_string(kind: CFKind) -> String {
    let label = match kind {
        CFKind::Fixed => "fixed",
        CFKind::Floating => "floating",
        CFKind::InflationCoupon => "inflation_coupon",
        CFKind::Fee => "fee",
        CFKind::CommitmentFee => "commitment_fee",
        CFKind::UsageFee => "usage_fee",
        CFKind::FacilityFee => "facility_fee",
        CFKind::LcFee => "lc_fee",
        CFKind::FrontingFee => "fronting_fee",
        CFKind::Notional => "notional",
        CFKind::Pik => "pik",
        CFKind::Amortization => "amortization",
        CFKind::PrePayment => "pre_payment",
        CFKind::RevolvingDraw => "revolving_draw",
        CFKind::RevolvingRepayment => "revolving_repayment",
        CFKind::DefaultedNotional => "defaulted_notional",
        CFKind::Recovery => "recovery",
        CFKind::AccruedOnDefault => "accrued_on_default",
        CFKind::ProtectionPayment => "protection_payment",
        CFKind::Stub => "stub",
        CFKind::InitialMarginPost => "initial_margin_post",
        CFKind::InitialMarginReturn => "initial_margin_return",
        CFKind::VariationMarginReceive => "variation_margin_receive",
        CFKind::VariationMarginPay => "variation_margin_pay",
        CFKind::MarginInterest => "margin_interest",
        CFKind::CollateralSubstitutionIn => "collateral_substitution_in",
        CFKind::CollateralSubstitutionOut => "collateral_substitution_out",
        CFKind::DerivativeSettlement => "derivative_settlement",
        _ => return kind.to_string(),
    };
    debug_assert_eq!(label, kind.to_string());
    label.to_owned()
}

#[inline]
fn day_count_wire_str(day_count: DayCount) -> Option<&'static str> {
    match day_count {
        DayCount::OneOne => Some("one_one"),
        DayCount::Act360 => Some("act_360"),
        DayCount::Act365F => Some("act_365f"),
        DayCount::Act365L => Some("act_365l"),
        DayCount::Thirty360 => Some("30_360"),
        DayCount::Thirty360Isda => Some("30_360_isda"),
        DayCount::ThirtyE360 => Some("30e_360"),
        DayCount::ThirtyE360Isda => Some("30e_360_isda"),
        DayCount::Thirty360It => Some("30_360_it"),
        DayCount::Nl365 => Some("nl_365"),
        DayCount::ActAct => Some("act_act"),
        DayCount::ActActIsma => Some("act_act_isma"),
        DayCount::ActActAfb => Some("act_act_afb"),
        DayCount::Bus252 => Some("bus_252"),
        _ => None,
    }
}

#[inline]
fn tenor_unit_wire_str(unit: TenorUnit) -> &'static str {
    match unit {
        TenorUnit::Days => "days",
        TenorUnit::Weeks => "weeks",
        TenorUnit::Months => "months",
        TenorUnit::Years => "years",
    }
}

#[inline]
fn is_four_digit_year(date: Date) -> bool {
    (0..=9999).contains(&date.year())
}

#[inline]
fn needs_json_escape(s: &str) -> bool {
    s.bytes()
        .any(|b| b < 0x20 || b == b'"' || b == b'\\' || b >= 0x7f)
}

#[inline]
fn push_iso_date(out: &mut String, date: Date) {
    let year = date.year() as u32;
    let month = u8::from(date.month());
    let day = date.day();
    let bytes = [
        b'0' + ((year / 1000) % 10) as u8,
        b'0' + ((year / 100) % 10) as u8,
        b'0' + ((year / 10) % 10) as u8,
        b'0' + (year % 10) as u8,
        b'-',
        b'0' + (month / 10),
        b'0' + (month % 10),
        b'-',
        b'0' + (day / 10),
        b'0' + (day % 10),
    ];
    if let Ok(text) = core::str::from_utf8(&bytes) {
        out.push_str(text);
    }
}

#[inline]
fn push_u32(out: &mut String, mut value: u32) {
    let mut buf = [0_u8; 10];
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if let Ok(text) = core::str::from_utf8(&buf[pos..]) {
        out.push_str(text);
    }
}

#[inline]
fn push_decimal_wire(out: &mut String, dec: Decimal) {
    if dec.is_zero() {
        out.push('0');
        return;
    }
    let neg = dec.is_sign_negative();
    let mut mag = dec.mantissa().unsigned_abs();
    let mut scale = dec.scale();
    while scale > 0 && mag.is_multiple_of(10) {
        mag /= 10;
        scale -= 1;
    }
    let mut buf = [0_u8; 40];
    let mut pos = buf.len();
    if scale > 0 {
        for _ in 0..scale {
            pos -= 1;
            buf[pos] = b'0' + (mag % 10) as u8;
            mag /= 10;
        }
        pos -= 1;
        buf[pos] = b'.';
    }
    loop {
        pos -= 1;
        buf[pos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        pos -= 1;
        buf[pos] = b'-';
    }
    if let Ok(text) = core::str::from_utf8(&buf[pos..]) {
        out.push_str(text);
    }
}

fn encode_money_json(money: Money) -> String {
    let mut out = String::with_capacity(64);
    out.push_str(r#"{"amount":""#);
    push_decimal_wire(&mut out, money.amount_decimal());
    out.push_str(r#"","currency":""#);
    out.push_str(money.currency().code());
    out.push_str(r#""}"#);
    debug_assert!(serde_json::to_string(&money).ok().as_deref() == Some(out.as_str()));
    out
}

fn encode_accrual_json(accrual: &CashFlowAccrual) -> Result<String> {
    let ctx = accrual.get_context();
    let start = accrual.get_start();
    let end = accrual.get_end();
    let coupon_period = ctx.get_coupon_period();
    let calendar_id = ctx.get_calendar_id();

    let Some(dc_str) = day_count_wire_str(accrual.get_day_count()) else {
        return serde_json::to_string(accrual)
            .map_err(|err| Error::Validation(format!("cashflow accrual JSON encode: {err}")));
    };

    if accrual.get_projected_index_rate().is_some()
        || accrual.get_coupon_period().is_some()
        || !accrual.get_nominal_dates().is_empty()
        || !is_four_digit_year(start)
        || !is_four_digit_year(end)
        || coupon_period.is_some_and(|(s, e)| !is_four_digit_year(s) || !is_four_digit_year(e))
        || calendar_id.is_some_and(needs_json_escape)
    {
        return serde_json::to_string(accrual)
            .map_err(|err| Error::Validation(format!("cashflow accrual JSON encode: {err}")));
    }

    let mut out = String::with_capacity(224);
    out.push_str(r#"{"start":""#);
    push_iso_date(&mut out, start);
    out.push_str(r#"","end":""#);
    push_iso_date(&mut out, end);
    out.push_str(r#"","day_count":""#);
    out.push_str(dc_str);
    out.push_str(r#"","context":{"calendar_id":"#);
    match calendar_id {
        Some(cal) => {
            out.push('"');
            out.push_str(cal);
            out.push('"');
        }
        None => out.push_str("null"),
    }
    out.push_str(r#","frequency":"#);
    match ctx.get_frequency() {
        Some(frequency) => {
            out.push_str(r#"{"count":"#);
            push_u32(&mut out, frequency.count());
            out.push_str(r#","unit":""#);
            out.push_str(tenor_unit_wire_str(frequency.unit()));
            out.push_str(r#""}"#);
        }
        None => out.push_str("null"),
    }
    out.push_str(r#","bus_basis":"#);
    match ctx.get_bus_basis() {
        Some(basis) => push_u32(&mut out, u32::from(basis)),
        None => out.push_str("null"),
    }
    out.push_str(r#","coupon_period":"#);
    match coupon_period {
        Some((cp_start, cp_end)) => {
            out.push_str("[\"");
            push_iso_date(&mut out, cp_start);
            out.push_str(r#"",""#);
            push_iso_date(&mut out, cp_end);
            out.push_str(r#""]"#);
        }
        None => out.push_str("null"),
    }
    out.push_str(r#","end_is_termination_date":"#);
    match ctx.get_end_is_termination_date() {
        Some(true) => out.push_str("true"),
        Some(false) => out.push_str("false"),
        None => out.push_str("null"),
    }
    out.push_str("}}");
    debug_assert!(serde_json::to_string(accrual).ok().as_deref() == Some(out.as_str()));
    Ok(out)
}
