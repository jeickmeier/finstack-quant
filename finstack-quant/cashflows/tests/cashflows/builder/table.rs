//! Table export and row ingestion contracts for [`CashFlowSchedule`].

use finstack_quant_cashflows::aggregation::calendar_year_ladder_table;
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowRow, CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use rust_decimal_macros::dec;
use time::Month;

const BASE_COLUMNS: [&str; 11] = [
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
    "settlement_source",
];

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn fixed_bond_schedule() -> CashFlowSchedule {
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("money"),
            date(2025, Month::January, 15),
            date(2025, Month::January, 15),
            date(2026, Month::January, 15),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    builder.build(None, None).expect("schedule")
}

fn column_names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn floats<'a>(table: &'a TableEnvelope, name: &str) -> &'a [f64] {
    match &table.column(name).expect("column").data {
        TableColumnData::Float64(values) => values,
        other => panic!("{name} is not Float64: {other:?}"),
    }
}

fn rows_from(schedule: &CashFlowSchedule) -> Vec<CashFlowRow> {
    schedule
        .get_flows()
        .iter()
        .map(|flow| CashFlowRow {
            date: flow.get_date(),
            reset_date: flow.get_reset_date(),
            amount: flow.get_amount().amount_decimal(),
            currency: flow.get_amount().currency(),
            kind: flow.get_kind(),
            accrual_factor: flow.get_accrual_factor(),
            rate: flow.get_rate(),
            accrual: flow.get_accrual().clone(),
            principal_delta: flow.get_principal_delta(),
            principal_date: flow.get_balance_date(),
            settlement_source: flow.get_settlement_source().cloned(),
        })
        .collect()
}

#[test]
fn to_table_exports_every_flow_with_typed_columns() {
    let schedule = fixed_bond_schedule();
    let flows = schedule.get_flows();
    let table = schedule.to_table(false).expect("table");

    assert_eq!(column_names(&table), BASE_COLUMNS);
    assert_eq!(table.get_row_count(), 4);
    assert_eq!(table.get_row_count(), flows.len());
    assert!(table.get_columns().iter().all(|c| c.len() == flows.len()));
    assert!(table.get_metadata().is_empty());

    let TableColumnData::Date(dates) = &table.column("date").expect("date").data else {
        panic!("date column must be Date");
    };
    assert_eq!(
        dates,
        &flows.iter().map(|f| f.get_date()).collect::<Vec<_>>()
    );
    assert!(matches!(
        table.column("reset_date").expect("reset").data,
        TableColumnData::NullableDate(_)
    ));
    // Two 30/360 half-years on USD 1m at 5%, with signed par exchanges.
    assert_eq!(
        floats(&table, "amount"),
        &[-1_000_000.0, 25_000.0, 25_000.0, 1_000_000.0]
    );
    assert_eq!(
        floats(&table, "amount"),
        flows
            .iter()
            .map(|f| f.get_amount().amount())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        floats(&table, "accrual_factor"),
        flows
            .iter()
            .map(|f| f.get_accrual_factor())
            .collect::<Vec<_>>()
    );

    let TableColumnData::String(kinds) = &table.column("kind").expect("kind").data else {
        panic!("kind column must be String");
    };
    let TableColumnData::String(currencies) = &table.column("currency").expect("ccy").data else {
        panic!("currency column must be String");
    };
    assert!(currencies.iter().all(|c| c == "USD"));
    assert!(kinds.contains(&CFKind::Fixed.to_string()));

    let TableColumnData::NullableFloat64(rates) = &table.column("rate").expect("rate").data else {
        panic!("rate column must be NullableFloat64");
    };
    let TableColumnData::NullableString(accruals) = &table.column("accrual").expect("acc").data
    else {
        panic!("accrual column must be NullableString");
    };
    let TableColumnData::NullableString(deltas) =
        &table.column("principal_delta").expect("delta").data
    else {
        panic!("principal_delta column must be NullableString");
    };
    for (i, flow) in flows.iter().enumerate() {
        assert_eq!(rates[i], flow.get_rate());
        assert_eq!(
            accruals[i],
            flow.get_accrual()
                .as_ref()
                .map(|a| serde_json::to_string(a).expect("json"))
        );
        assert_eq!(
            deltas[i],
            flow.get_principal_delta()
                .map(|m| serde_json::to_string(&m).expect("json"))
        );
    }
    assert_eq!(rates.as_slice(), &[None, Some(0.05), Some(0.05), None]);
    assert!(accruals[1].is_some());
    assert!(accruals[2].is_some());
}

#[test]
fn to_table_with_outstanding_appends_replayed_balances() {
    let schedule = fixed_bond_schedule();
    let flows = schedule.get_flows();
    let table = schedule.to_table(true).expect("table");

    let mut expected_names = BASE_COLUMNS.to_vec();
    expected_names.push("closing_outstanding");
    assert_eq!(column_names(&table), expected_names);
    assert_eq!(table.get_row_count(), flows.len());

    let dates: Vec<Date> = flows.iter().map(|f| f.get_date()).collect();
    let expected: Vec<f64> = schedule
        .outstanding_at_dates(&dates)
        .expect("balances")
        .iter()
        .map(Money::amount)
        .collect();
    let outstanding = floats(&table, "closing_outstanding");
    assert_eq!(outstanding, &[1_000_000.0, 1_000_000.0, 0.0, 0.0]);
    assert_eq!(outstanding, expected);
    let mid_year = flows
        .iter()
        .position(|f| f.get_date() == date(2025, Month::July, 15))
        .expect("mid-year coupon");
    assert!((outstanding[mid_year] - 1_000_000.0).abs() < 1e-6);
    assert!(outstanding.last().expect("last").abs() < 1e-6);
}

#[test]
fn to_table_with_outstanding_rejects_untracked_collections() {
    let schedule = fixed_bond_schedule();
    let coupon_rows: Vec<CashFlowRow> = rows_from(&schedule)
        .into_iter()
        .filter(|row| row.kind == CFKind::Fixed)
        .collect();
    let untracked = CashFlowSchedule::from_rows(
        &coupon_rows,
        None,
        CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
    )
    .expect("untracked schedule");

    assert_eq!(
        untracked.to_table(false).expect("table").get_row_count(),
        coupon_rows.len()
    );
    assert!(untracked.to_table(true).is_err());
}

#[test]
fn from_rows_round_trips_schedule_flows_in_canonical_order() {
    let schedule = fixed_bond_schedule();
    let mut rows = rows_from(&schedule);
    rows.reverse();

    let rebuilt = CashFlowSchedule::from_rows(
        &rows,
        schedule.get_opening().copied(),
        schedule.get_meta().clone(),
    )
    .expect("rebuilt");

    assert_eq!(rebuilt.get_flows(), schedule.get_flows());
    assert_eq!(
        rebuilt.to_table(true).expect("rebuilt table"),
        schedule.to_table(true).expect("table")
    );
}

#[test]
fn settlement_provenance_survives_the_table_round_trip() {
    let settlement: CashFlow = serde_json::from_value(serde_json::json!({
        "date": "2025-07-15",
        "reset_date": null,
        "amount": {"amount": "12345.67", "currency": "USD"},
        "kind": "derivative_settlement",
        "accrual_factor": 0.0,
        "rate": null,
        "settlement_source": {
            "id": "VAR-SPX",
            "authority": {"source": "CBOE", "version": "v1", "basis": "raw"},
            "cutoff": "2025-07-14"
        }
    }))
    .expect("settlement row");
    let schedule = CashFlowSchedule::from_flows(
        vec![settlement],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(0.0, Currency::USD).expect("notional"),
            through_date: time::macros::date!(2025 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("schedule");
    let table = schedule.to_table(false).expect("table");
    assert_eq!(
        table.column("settlement_source").expect("source").data,
        TableColumnData::NullableString(vec![Some(
            r#"{"id":"VAR-SPX","authority":{"source":"CBOE","version":"v1","basis":"raw"},"cutoff":"2025-07-14"}"#.to_owned()
        )])
    );
    let rebuilt = CashFlowSchedule::from_rows(
        &rows_from(&schedule),
        schedule.get_opening().copied(),
        schedule.get_meta().clone(),
    )
    .expect("rebuilt");
    assert_eq!(rebuilt.get_flows(), schedule.get_flows());
}

#[test]
fn from_rows_rejects_invalid_row() {
    let schedule = fixed_bond_schedule();
    let mut rows = rows_from(&schedule);
    let coupon = rows
        .iter_mut()
        .find(|row| row.kind == CFKind::Fixed)
        .expect("coupon row");
    coupon.accrual_factor = -0.5;

    let result = CashFlowSchedule::from_rows(
        &rows,
        schedule.get_opening().copied(),
        schedule.get_meta().clone(),
    );
    assert!(result.is_err());
}

#[test]
fn calendar_year_ladder_table_buckets_flows_by_year() {
    let rows = fixed_bond_schedule().calendar_year_ladder().expect("rows");
    let table = calendar_year_ladder_table(&rows).expect("ladder");

    assert_eq!(
        column_names(&table),
        ["year", "currency", "principal_cash", "other_cash"]
    );
    assert_eq!(table.get_row_count(), rows.len());
    let TableColumnData::Int64(years) = &table.column("year").expect("year").data else {
        panic!("year column must be Int64");
    };
    // 2026 carries the final coupon and the redemption.
    assert_eq!(years, &[2025, 2026]);
    assert_eq!(
        table.column("principal_cash").expect("principal").data,
        TableColumnData::String(vec!["-1000000".into(), "1000000".into()])
    );
    assert_eq!(
        table.column("other_cash").expect("other").data,
        TableColumnData::String(vec!["25000".into(), "25000".into()])
    );
}
