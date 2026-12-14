//! Shared opaque-box fixtures, test wrappers, and reference oracles for E2E tests.

use std::cmp::Ordering;

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::accrual::{AccrualConfig, AccrualIndex, accrued_interest_amount};
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowRow, CashFlowSchedule, Notional, RollRule, ScheduleParams,
};
use finstack_quant_cashflows::sculpting::SculptedPeriod;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::stats::exact::rational_to_f64;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use num_rational::BigRational;
use rust_decimal::Decimal;
use time::Month;

/// Construct a valid civil date.
pub(super) fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid civil date")
}

/// Construct a USD `Money` from an `f64`.
pub(super) fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD money")
}

/// Construct an exact integer USD `Money`.
pub(super) fn usd_i(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// Construct an exact decimal USD `Money`.
pub(super) fn usd_dec(amount: Decimal) -> Money {
    Money::from_decimal(amount, Currency::USD)
}

/// Construct an exact decimal `Money` in any currency.
pub(super) fn money_dec(amount: Decimal, currency: Currency) -> Money {
    Money::from_decimal(amount, currency)
}

/// Standard unadjusted annual 30/360 schedule params.
pub(super) fn annual_30360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

/// Standard unadjusted quarterly ACT/360 schedule params.
pub(super) fn quarterly_act360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

/// Build a `MarketContext` containing one flat forward curve.
pub(super) fn flat_forward_market(
    id: &str,
    base: Date,
    rate: f64,
    day_count: DayCount,
) -> MarketContext {
    let fwd = ForwardCurve::flat(id, base, rate, day_count).expect("flat forward curve");
    MarketContext::new()
        .insert(fwd)
        .expect("insert flat forward curve")
}

/// Minimal `CashflowScheduleSource` wrapper to exercise `CashflowProvider::cashflow_schedule`
/// (and therefore `normalize_public`) strictly through public APIs.
pub(super) struct TestScheduleSource {
    pub(super) raw: CashFlowSchedule,
}

impl CashflowScheduleSource for TestScheduleSource {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.raw.get_notional().initial))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> Result<CashFlowSchedule> {
        Ok(self.raw.clone())
    }
}

/// Representation-level identity key for a `CashFlow`, distinguishing signed zeros
/// and distinct `Decimal` scales (`1.0` vs `1.00`) that `PartialEq` treats as equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FlowReprKey {
    json: String,
    accrual_factor_bits: u64,
    rate_bits: Option<u64>,
    projected_index_rate_bits: Option<u64>,
    amount_decimal_bytes: [u8; 16],
    principal_delta_bytes: Option<[u8; 16]>,
}

/// Compute the representation-level key for a `CashFlow`.
pub(super) fn flow_repr_key(flow: &CashFlow) -> FlowReprKey {
    FlowReprKey {
        json: serde_json::to_string(flow).expect("serialize cashflow"),
        accrual_factor_bits: flow.get_accrual_factor().to_bits(),
        rate_bits: flow.get_rate().map(f64::to_bits),
        projected_index_rate_bits: flow
            .get_accrual()
            .as_ref()
            .and_then(|acc| acc.get_projected_index_rate())
            .map(f64::to_bits),
        amount_decimal_bytes: flow.get_amount().amount_decimal().serialize(),
        principal_delta_bytes: flow
            .get_principal_delta()
            .map(|delta| delta.amount_decimal().serialize()),
    }
}

/// Sort arbitrary valid flows via `CashFlowSchedule::from_flows` with `untracked_principal: true`.
pub(super) fn sort_flows_untracked(flows: Vec<CashFlow>) -> Vec<CashFlow> {
    CashFlowSchedule::from_flows(
        flows,
        Notional::par(0.0, Currency::USD).expect("zero notional"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("valid untracked schedule")
    .into_flows()
}

/// Opaque-box pairwise comparator oracle derived strictly from `CashFlowSchedule::from_flows`.
pub(super) fn cmp_via_public_sort(a: &CashFlow, b: &CashFlow) -> Ordering {
    let ab = sort_flows_untracked(vec![a.clone(), b.clone()]);
    let ba = sort_flows_untracked(vec![b.clone(), a.clone()]);
    let ka = flow_repr_key(a);
    let kb = flow_repr_key(b);
    let ab0 = flow_repr_key(&ab[0]);
    let ba0 = flow_repr_key(&ba[0]);
    if ka == kb {
        assert_eq!(ab0, ka);
        assert_eq!(ba0, kb);
        return Ordering::Equal;
    }
    if ab0 == ka && ba0 == ka {
        Ordering::Less
    } else if ab0 == kb && ba0 == kb {
        Ordering::Greater
    } else {
        assert_eq!(ab0, ka, "sort [a, b] must be stable on ties");
        assert_eq!(ba0, kb, "sort [b, a] must be stable on ties");
        Ordering::Equal
    }
}

/// Independent exact `BigRational` reference oracle for `repayment_life`.
pub(super) fn exact_repayment_life_oracle(
    principal: &[(Date, Money)],
    as_of: Date,
    include_as_of: bool,
) -> Option<f64> {
    let mut total = BigRational::default();
    let mut weighted_days = BigRational::default();
    for &(date, amount) in principal {
        let dec = amount.amount_decimal();
        if date < as_of || (!include_as_of && date == as_of) || dec.is_zero() {
            continue;
        }
        let weight = BigRational::new(dec.mantissa().into(), 10_i128.pow(dec.scale()).into());
        let days = BigRational::from_integer((date - as_of).whole_days().into());
        weighted_days += &weight * days;
        total += weight;
    }
    if total == BigRational::default() {
        return None;
    }
    let ratio = weighted_days / (total * BigRational::from_integer(365.into()));
    Some(rational_to_f64(&ratio).expect("oracle rational fits f64"))
}

/// Assert `accrued_interest_amount` and `AccrualIndex::accrued_at` agree bit-for-bit.
pub(super) fn assert_accrual_bit_exact(
    schedule: &CashFlowSchedule,
    cfg: &AccrualConfig,
    as_of: Date,
) -> Money {
    let index = AccrualIndex::build(schedule, cfg).expect("AccrualIndex::build");
    let direct = accrued_interest_amount(schedule, as_of, cfg).expect("direct accrual");
    let indexed = index.accrued_at(as_of).expect("indexed accrual");
    assert_eq!(
        direct.currency(),
        indexed.currency(),
        "currency mismatch on {as_of}"
    );
    assert_eq!(
        direct.amount().to_bits(),
        indexed.amount().to_bits(),
        "bit-exact mismatch on {as_of}: direct={} indexed={}",
        direct.amount(),
        indexed.amount()
    );
    assert_eq!(direct, indexed, "Money equality mismatch on {as_of}");
    direct
}

/// Assert `accrued_interest_amount` and `AccrualIndex::accrued_at` fail with the exact same message.
pub(super) fn assert_accrual_error_exact(
    schedule: &CashFlowSchedule,
    index: &AccrualIndex,
    cfg: &AccrualConfig,
    as_of: Date,
) -> String {
    let direct_err =
        accrued_interest_amount(schedule, as_of, cfg).expect_err("direct accrual should error");
    let indexed_err = index
        .accrued_at(as_of)
        .expect_err("indexed accrual should error");
    assert_eq!(
        direct_err.to_string(),
        indexed_err.to_string(),
        "error text mismatch on {as_of}"
    );
    direct_err.to_string()
}

/// Parse `CashFlowSchedule::to_table(...)` columns back into `Vec<CashFlowRow>`.
pub(super) fn rows_from_schedule_table(table: &TableEnvelope) -> Vec<CashFlowRow> {
    let col = |name: &str| {
        &table
            .columns
            .iter()
            .find(|c| c.name == name)
            .expect("column exists")
            .data
    };
    let TableColumnData::Date(dates) = col("date") else {
        panic!("date column type");
    };
    let TableColumnData::NullableDate(reset_dates) = col("reset_date") else {
        panic!("reset_date column type");
    };
    let TableColumnData::String(kinds) = col("kind") else {
        panic!("kind column type");
    };
    let TableColumnData::Float64(amounts) = col("amount") else {
        panic!("amount column type");
    };
    let TableColumnData::String(currencies) = col("currency") else {
        panic!("currency column type");
    };
    let TableColumnData::Float64(factors) = col("accrual_factor") else {
        panic!("accrual_factor column type");
    };
    let TableColumnData::NullableFloat64(rates) = col("rate") else {
        panic!("rate column type");
    };
    let TableColumnData::NullableString(accruals) = col("accrual") else {
        panic!("accrual column type");
    };
    let TableColumnData::NullableString(deltas) = col("principal_delta") else {
        panic!("principal_delta column type");
    };
    let TableColumnData::NullableDate(principal_dates) = col("principal_date") else {
        panic!("principal_date column type");
    };

    (0..table.row_count)
        .map(|i| CashFlowRow {
            date: dates[i],
            reset_date: reset_dates[i],
            amount: Decimal::try_from(amounts[i]).expect("finite amount to decimal"),
            currency: currencies[i].parse::<Currency>().expect("currency parse"),
            kind: kinds[i].parse::<CFKind>().expect("kind parse"),
            accrual_factor: factors[i],
            rate: rates[i],
            accrual: accruals[i]
                .as_deref()
                .map(|s| serde_json::from_str::<CashFlowAccrual>(s).expect("accrual JSON")),
            principal_delta: deltas[i]
                .as_deref()
                .map(|s| serde_json::from_str::<Money>(s).expect("principal_delta JSON")),
            principal_date: principal_dates[i],
        })
        .collect()
}

/// Assert `res` is `Err(Error::Validation(msg))` containing `needle` (case-insensitive).
pub(super) fn assert_validation_err_contains<T: std::fmt::Debug>(res: Result<T>, needle: &str) {
    match res {
        Err(Error::Validation(msg)) => {
            assert!(
                msg.to_lowercase().contains(&needle.to_lowercase()),
                "expected Validation error containing {needle:?}, got: {msg:?}"
            );
        }
        other => panic!("expected Err(Error::Validation(_)) containing {needle:?}, got: {other:?}"),
    }
}

/// Assert `res` is `Err(Error::CurrencyMismatch { expected, actual })`.
pub(super) fn assert_currency_mismatch<T: std::fmt::Debug>(
    res: Result<T>,
    expected: Currency,
    actual: Currency,
) {
    match res {
        Err(Error::CurrencyMismatch {
            expected: got_exp,
            actual: got_act,
        }) => {
            assert_eq!(got_exp, expected, "unexpected CurrencyMismatch.expected");
            assert_eq!(got_act, actual, "unexpected CurrencyMismatch.actual");
        }
        other => panic!(
            "expected Err(Error::CurrencyMismatch {{ expected: {expected}, actual: {actual} }}), got: {other:?}"
        ),
    }
}

/// Assert `res` is `Err(Error::Input(InputError::NotFound { id }))` containing `needle`.
pub(super) fn assert_input_not_found<T: std::fmt::Debug>(res: Result<T>, needle: &str) {
    match res {
        Err(Error::Input(InputError::NotFound { id })) => {
            assert!(
                id.to_lowercase().contains(&needle.to_lowercase()),
                "expected InputError::NotFound containing {needle:?}, got id={id:?}"
            );
        }
        other => panic!(
            "expected Err(Error::Input(InputError::NotFound)) containing {needle:?}, got: {other:?}"
        ),
    }
}

/// Assert `res` is `Err(Error::Input(err))` whose message contains `needle` (case-insensitive).
pub(super) fn assert_input_err_contains<T: std::fmt::Debug>(res: Result<T>, needle: &str) {
    match res {
        Err(Error::Input(err)) => {
            let msg = err.to_string();
            assert!(
                msg.to_lowercase().contains(&needle.to_lowercase()),
                "expected Error::Input containing {needle:?}, got: {msg:?}"
            );
        }
        other => panic!("expected Err(Error::Input(_)) containing {needle:?}, got: {other:?}"),
    }
}

/// Assert a `serde_json` operation fails with a message containing `needle` (case-insensitive).
pub(super) fn assert_serde_err_contains<T: std::fmt::Debug>(
    res: std::result::Result<T, serde_json::Error>,
    needle: &str,
) {
    match res {
        Err(err) => {
            let msg = err.to_string();
            assert!(
                msg.to_lowercase().contains(&needle.to_lowercase()),
                "expected serde_json error containing {needle:?}, got: {msg:?}"
            );
        }
        Ok(val) => panic!("expected serde_json error containing {needle:?}, got Ok({val:?})"),
    }
}

/// Independent exact `BigRational` reference oracle for `DefaultModelSpec::Timing` CDF.
pub(super) fn exact_timing_cdf_oracle(lifetime_rate: f64, weights: &[f64], month: u32) -> f64 {
    let mut total = BigRational::default();
    let mut elapsed_weight = BigRational::default();
    for (year, &weight) in weights.iter().enumerate() {
        let w = BigRational::from_float(weight).expect("finite weight");
        let elapsed = month.saturating_sub(12 * year as u32).min(12);
        if elapsed > 0 {
            elapsed_weight += &w * BigRational::from_integer(i64::from(elapsed).into());
        }
        total += w;
    }
    let lr = BigRational::from_float(lifetime_rate).expect("finite lifetime rate");
    let exact = lr * elapsed_weight / (BigRational::from_integer(12.into()) * total);
    rational_to_f64(&exact).expect("oracle timing cdf fits f64")
}

/// Independent exact `BigRational` reference oracle for `DefaultModelSpec::Timing` MDR.
pub(super) fn exact_timing_mdr_oracle(
    lifetime_rate: f64,
    weights: &[f64],
    month: u32,
    surviving: Option<f64>,
) -> f64 {
    let year = ((month - 1) / 12) as usize;
    let weight = weights.get(year).copied().unwrap_or(0.0);
    let mut total = BigRational::default();
    let mut prev_elapsed = BigRational::default();
    let prev_month = month - 1;
    for (y, &w_f) in weights.iter().enumerate() {
        let w = BigRational::from_float(w_f).expect("finite weight");
        let elapsed = prev_month.saturating_sub(12 * y as u32).min(12);
        if elapsed > 0 {
            prev_elapsed += &w * BigRational::from_integer(i64::from(elapsed).into());
        }
        total += w;
    }
    let lr = BigRational::from_float(lifetime_rate).expect("finite lifetime rate");
    let twelve = BigRational::from_integer(12.into());
    let demand =
        (&lr * BigRational::from_float(weight).expect("finite weight")) / (&twelve * &total);
    if demand == BigRational::default() {
        return 0.0;
    }
    let capacity = match surviving {
        Some(avail) => BigRational::from_float(avail).expect("finite surviving"),
        None => BigRational::from_integer(1.into()) - (&lr * prev_elapsed / (&twelve * &total)),
    };
    rational_to_f64(&(demand / capacity)).expect("oracle timing mdr fits f64")
}

/// Assert exact `CashFlowSchedule::to_table` column names in exact order `0..10` (or `0..11`).
pub(super) fn assert_schedule_table_columns_exact(
    table: &TableEnvelope,
    include_outstanding: bool,
) {
    let mut expected = vec![
        "date",
        "reset_date",
        "kind",
        "amount",
        "currency",
        "accrual_factor",
        "rate",
        "accrual",
        "principal_delta",
        "principal_date",
    ];
    if include_outstanding {
        expected.push("outstanding");
    }
    let actual: Vec<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(actual, expected, "schedule table column order mismatch");
}

/// Check every cell of the debt-service table against the period diagnostics.
pub(super) fn assert_sculpt_table_matches_periods(
    table: &TableEnvelope,
    periods: &[SculptedPeriod],
    expected_ccy: &str,
) {
    assert_eq!(table.row_count, periods.len());
    let col_names: Vec<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        col_names,
        vec![
            "accrual_start",
            "accrual_end",
            "payment_date",
            "cfads",
            "target_dscr",
            "actual_dscr",
            "effective_rate",
            "year_fraction",
            "opening_balance",
            "interest",
            "capitalized_interest",
            "fees",
            "scheduled_principal",
            "total_debt_service",
            "closing_balance",
            "currency",
        ]
    );

    let TableColumnData::Date(ref starts) = table.columns[0].data else {
        panic!("col 0 accrual_start must be Date");
    };
    let TableColumnData::Date(ref ends) = table.columns[1].data else {
        panic!("col 1 accrual_end must be Date");
    };
    let TableColumnData::Date(ref pays) = table.columns[2].data else {
        panic!("col 2 payment_date must be Date");
    };
    let TableColumnData::Float64(ref cfads) = table.columns[3].data else {
        panic!("col 3 cfads must be Float64");
    };
    let TableColumnData::Float64(ref target_dscr) = table.columns[4].data else {
        panic!("col 4 target_dscr must be Float64");
    };
    let TableColumnData::NullableFloat64(ref actual_dscr) = table.columns[5].data else {
        panic!("col 5 actual_dscr must be NullableFloat64");
    };
    let TableColumnData::Float64(ref eff_rate) = table.columns[6].data else {
        panic!("col 6 effective_rate must be Float64");
    };
    let TableColumnData::Float64(ref yf) = table.columns[7].data else {
        panic!("col 7 year_fraction must be Float64");
    };
    let TableColumnData::Float64(ref opening) = table.columns[8].data else {
        panic!("col 8 opening_balance must be Float64");
    };
    let TableColumnData::Float64(ref interest) = table.columns[9].data else {
        panic!("col 9 interest must be Float64");
    };
    let TableColumnData::Float64(ref capitalized) = table.columns[10].data else {
        panic!("col 10 capitalized_interest must be Float64");
    };
    let TableColumnData::Float64(ref fees) = table.columns[11].data else {
        panic!("col 11 fees must be Float64");
    };
    let TableColumnData::Float64(ref sched_prin) = table.columns[12].data else {
        panic!("col 12 scheduled_principal must be Float64");
    };
    let TableColumnData::Float64(ref total_ds) = table.columns[13].data else {
        panic!("col 13 total_debt_service must be Float64");
    };
    let TableColumnData::Float64(ref closing) = table.columns[14].data else {
        panic!("col 14 closing_balance must be Float64");
    };
    let TableColumnData::String(ref ccy) = table.columns[15].data else {
        panic!("col 15 currency must be String");
    };

    for (i, p) in periods.iter().enumerate() {
        assert_eq!(starts[i], p.accrual_start, "row {i} accrual_start");
        assert_eq!(ends[i], p.accrual_end, "row {i} accrual_end");
        assert_eq!(pays[i], p.payment_date, "row {i} payment_date");
        assert_eq!(
            cfads[i].to_bits(),
            p.cfads.amount().to_bits(),
            "row {i} cfads"
        );
        assert_eq!(
            target_dscr[i].to_bits(),
            p.target_dscr.to_bits(),
            "row {i} target_dscr"
        );
        assert_eq!(
            actual_dscr[i].map(f64::to_bits),
            p.actual_dscr.map(f64::to_bits),
            "row {i} actual_dscr"
        );
        assert_eq!(
            eff_rate[i].to_bits(),
            p.effective_rate.to_bits(),
            "row {i} effective_rate"
        );
        assert_eq!(
            yf[i].to_bits(),
            p.year_fraction.to_bits(),
            "row {i} year_fraction"
        );
        assert_eq!(
            opening[i].to_bits(),
            p.opening_balance.amount().to_bits(),
            "row {i} opening_balance"
        );
        assert_eq!(
            interest[i].to_bits(),
            p.interest.amount().to_bits(),
            "row {i} interest"
        );
        assert_eq!(
            capitalized[i].to_bits(),
            p.capitalized_interest.amount().to_bits(),
            "row {i} capitalized_interest"
        );
        assert_eq!(fees[i].to_bits(), p.fees.amount().to_bits(), "row {i} fees");
        assert_eq!(
            sched_prin[i].to_bits(),
            p.scheduled_principal.amount().to_bits(),
            "row {i} scheduled_principal"
        );
        assert_eq!(
            total_ds[i].to_bits(),
            p.total_debt_service.amount().to_bits(),
            "row {i} total_debt_service"
        );
        assert_eq!(
            closing[i].to_bits(),
            p.closing_balance.amount().to_bits(),
            "row {i} closing_balance"
        );
        assert_eq!(ccy[i], expected_ccy, "row {i} currency");
    }
}
