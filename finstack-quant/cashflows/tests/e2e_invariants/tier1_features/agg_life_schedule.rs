//! Tier 1 happy-path tests for Areas 1–3:
//! 1. Aggregation (`aggregate_by_period`, `cash_total`, `calendar_year_ladder`, `PeriodAggregation`)
//! 2. Repayment Life (`repayment_life`)
//! 3. Schedule Lifecycle, Ordering, Merge, Table, Traits & JSON Bridge

use std::collections::BTreeSet;

use finstack_quant_cashflows::aggregation::{
    PeriodAggregation, aggregate_by_period, calendar_year_ladder, calendar_year_ladder_table,
    cash_total, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CashflowRepresentation, CouponType, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingRateSpec, Notional, PrepaymentApplicationOrder,
    PrincipalEventSpec, PrincipalExchange, StepUpCouponSpec, merge_cashflow_schedules,
};

use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleBuildSpec, CouponLegSpec, DatedFlowJson, MarginStepSpec,
    PaymentProgramSpec, PaymentStepSpec, schedule_from_dated_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, PeriodId, PeriodPlan};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{
    TestScheduleSource, annual_30360, assert_schedule_table_columns_exact,
    assert_validation_err_contains, d, flat_forward_market, money_dec, quarterly_act360,
    rows_from_schedule_table, usd_dec, usd_i,
};

fn quarterly_periods_2025() -> PeriodPlan {
    finstack_quant_core::dates::build_periods("2025Q1..Q4", None).expect("quarterly plan")
}

// ---------------------------------------------------------------------------
// Area 1: Aggregation (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_aggregate_by_period_multi_currency_and_half_open_boundaries() {
    let periods = quarterly_periods_2025();
    let flows = vec![
        // Before Q1 start -> excluded
        (d(2024, Month::December, 31), usd_dec(dec!(999.00))),
        // On Q1 start -> included in Q1
        (d(2025, Month::January, 1), usd_dec(dec!(100.125))),
        (
            d(2025, Month::February, 15),
            money_dec(dec!(50.5), Currency::EUR),
        ),
        (d(2025, Month::March, 31), usd_dec(dec!(20.375))),
        // Exactly on Q1 end == Q2 start -> belongs to Q2, NOT Q1
        (d(2025, Month::April, 1), usd_dec(dec!(40.00))),
        (
            d(2025, Month::May, 10),
            money_dec(dec!(12.25), Currency::GBP),
        ),
        // Q3 intentionally has zero flows -> omitted from result
        // Q4 flow
        (
            d(2025, Month::November, 20),
            money_dec(dec!(75.75), Currency::EUR),
        ),
        // Exactly on Q4 end -> excluded (half-open [start, end))
        (d(2026, Month::January, 1), usd_dec(dec!(888.00))),
    ];

    let agg = aggregate_by_period(&flows, &periods).expect("aggregate_by_period");
    assert_eq!(agg.iter().len(), 3, "empty Q3 must be omitted");
    assert!(
        agg.get_period("2025Q3".parse().expect("period id"))
            .expect("in plan")
            .is_none()
    );

    assert_eq!(
        agg.get_amount("2025Q1".parse().expect("period id"), Currency::USD)
            .expect("in plan")
            .expect("Q1 USD")
            .amount_decimal(),
        dec!(120.500)
    );
    assert_eq!(
        agg.get_amount("2025Q1".parse().expect("period id"), Currency::EUR)
            .expect("in plan")
            .expect("Q1 EUR")
            .amount_decimal(),
        dec!(50.5)
    );
    assert_eq!(
        agg.get_amount("2025Q2".parse().expect("period id"), Currency::USD)
            .expect("in plan")
            .expect("Q2 USD")
            .amount_decimal(),
        dec!(40.00)
    );
    assert_eq!(
        agg.get_amount("2025Q2".parse().expect("period id"), Currency::GBP)
            .expect("in plan")
            .expect("Q2 GBP")
            .amount_decimal(),
        dec!(12.25)
    );
    assert_eq!(
        agg.get_amount("2025Q4".parse().expect("period id"), Currency::EUR)
            .expect("in plan")
            .expect("Q4 EUR")
            .amount_decimal(),
        dec!(75.75)
    );
}

#[test]
fn tier1_aggregate_by_period_unsorted_matches_sorted_and_preserves_plan_order() {
    let periods = quarterly_periods_2025();
    let sorted_flows = vec![
        (d(2025, Month::January, 10), usd_dec(dec!(10.25))),
        (
            d(2025, Month::February, 20),
            money_dec(dec!(5.5), Currency::EUR),
        ),
        (d(2025, Month::May, 15), usd_dec(dec!(30.75))),
        (
            d(2025, Month::August, 5),
            money_dec(dec!(19.125), Currency::GBP),
        ),
        (d(2025, Month::November, 1), usd_dec(dec!(7.50))),
    ];
    let unsorted_flows = vec![
        sorted_flows[4],
        sorted_flows[1],
        sorted_flows[3],
        sorted_flows[0],
        sorted_flows[2],
    ];

    let agg_sorted = aggregate_by_period(&sorted_flows, &periods).expect("sorted agg");
    let agg_unsorted = aggregate_by_period(&unsorted_flows, &periods).expect("unsorted agg");

    assert_eq!(agg_sorted, agg_unsorted);
    let keys: Vec<String> = agg_unsorted.iter().map(|(id, _)| id.to_string()).collect();
    assert_eq!(keys, vec!["2025Q1", "2025Q2", "2025Q3", "2025Q4"]);

    // Alphabetic code order is independent of the first contributing date.
    let q1_ccys_sorted: Vec<Currency> = agg_sorted
        .rows()
        .into_iter()
        .filter(|(pid, _, _)| pid.to_string() == "2025Q1")
        .map(|(_, ccy, _)| ccy)
        .collect();
    assert_eq!(q1_ccys_sorted, vec![Currency::EUR, Currency::USD]);
    let q1_ccys_unsorted: Vec<Currency> = agg_unsorted
        .rows()
        .into_iter()
        .filter(|(pid, _, _)| pid.to_string() == "2025Q1")
        .map(|(_, ccy, _)| ccy)
        .collect();
    assert_eq!(q1_ccys_unsorted, vec![Currency::EUR, Currency::USD]);

    let tbl_sorted = agg_sorted.to_table().expect("sorted table");
    let TableColumnData::String(ref ccy_col_s) = tbl_sorted.get_columns()[1].data else {
        panic!("currency col must be String");
    };
    assert_eq!(&ccy_col_s[0..2], &["EUR", "USD"]);

    // An earlier EUR contribution leaves the report order unchanged.
    let eur_first_flows = vec![
        (
            d(2025, Month::January, 5),
            money_dec(dec!(5.5), Currency::EUR),
        ),
        (d(2025, Month::January, 10), usd_dec(dec!(10.25))),
    ];
    let agg_eur_first = aggregate_by_period(&eur_first_flows, &periods).expect("eur-first agg");
    let q1_eur_first: Vec<Currency> = agg_eur_first
        .rows()
        .into_iter()
        .map(|(_, ccy, _)| ccy)
        .collect();
    assert_eq!(q1_eur_first, vec![Currency::EUR, Currency::USD]);
    let tbl_eur_first = agg_eur_first.to_table().expect("eur-first table");
    let TableColumnData::String(ref ccy_col_e) = tbl_eur_first.get_columns()[1].data else {
        panic!("currency col must be String");
    };
    assert_eq!(ccy_col_e.as_slice(), &["EUR", "USD"]);
}

#[test]
fn tier1_period_aggregation_get_period_get_amount_rows_serde_and_to_table() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let q2 = PeriodId::quarter(2025, 2).expect("Q2");
    let flows = [
        (d(2025, Month::January, 10), usd_dec(dec!(125.5))),
        (
            d(2025, Month::January, 11),
            money_dec(dec!(40.25), Currency::EUR),
        ),
    ];
    let agg =
        aggregate_by_period(&flows, &quarterly_periods_2025()).expect("valid PeriodAggregation");
    assert_eq!(agg.get_period(q1).expect("in plan").expect("Q1").len(), 2);
    assert_eq!(agg.get_period(q2).expect("in plan"), None);
    assert_eq!(
        agg.get_amount(q1, Currency::USD).expect("in plan"),
        Some(usd_dec(dec!(125.5)))
    );
    assert_eq!(agg.get_amount(q2, Currency::USD).expect("in plan"), None);
    assert_eq!(
        agg.rows(),
        vec![
            (q1, Currency::EUR, money_dec(dec!(40.25), Currency::EUR)),
            (q1, Currency::USD, usd_dec(dec!(125.5))),
        ]
    );

    let json = serde_json::to_string(&agg).expect("serialize PeriodAggregation");
    let roundtrip: PeriodAggregation =
        serde_json::from_str(&json).expect("deserialize PeriodAggregation");
    assert_eq!(roundtrip, agg);

    let table = agg.to_table().expect("PeriodAggregation::to_table");
    assert_eq!(table.get_row_count(), 2);
    let names: Vec<&str> = table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, vec!["period", "currency", "amount"]);
    assert_eq!(
        table.get_columns()[0].data,
        TableColumnData::String(vec!["2025Q1".into(), "2025Q1".into()])
    );
    assert_eq!(
        table.get_columns()[1].data,
        TableColumnData::String(vec!["EUR".into(), "USD".into()])
    );
    assert_eq!(
        table.get_columns()[2].data,
        TableColumnData::String(vec!["40.25".into(), "125.5".into()])
    );
}

#[test]
fn tier1_cash_total_exact_decimal_and_empty() {
    let empty = cash_total(&[], Currency::EUR).expect("empty sum");
    assert_eq!(empty, Money::zero(Currency::EUR));

    let sub_cent = vec![
        (d(2025, Month::January, 1), usd_dec(dec!(0.001))),
        (d(2025, Month::January, 2), usd_dec(dec!(0.002))),
        (d(2025, Month::January, 3), usd_dec(dec!(0.003))),
        (d(2025, Month::January, 4), usd_dec(dec!(0.000000123456))),
    ];
    let total = cash_total(&sub_cent, Currency::USD).expect("sub-cent exact sum");
    assert_eq!(total.currency(), Currency::USD);
    assert_eq!(total.amount_decimal(), dec!(0.006000123456));
}

#[test]
fn tier1_calendar_year_ladder_free_fn_schedule_method_and_table() {
    let issue = d(2025, Month::January, 1);
    let flows = vec![
        CashFlowParams::new(issue, None, usd_i(-1000), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(1000), issue)
            .build()
            .expect("funding"),
        CashFlowParams::new(
            d(2025, Month::July, 1),
            None,
            usd_i(25),
            CFKind::Fixed,
            0.5,
            Some(0.05),
        )
        .build()
        .expect("coupon 2025"),
        CashFlowParams::new(
            d(2025, Month::July, 1),
            None,
            usd_i(5),
            CFKind::Fee,
            0.5,
            None,
        )
        .build()
        .expect("fee 2025"),
        CashFlowParams::new(
            d(2025, Month::July, 1),
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.5,
            Some(0.02),
        )
        .with_principal(usd_i(10), d(2025, Month::July, 1))
        .build()
        .expect("pik 2025"),
        CashFlowParams::new(
            d(2026, Month::January, 1),
            None,
            usd_i(30),
            CFKind::Floating,
            0.5,
            Some(0.06),
        )
        .build()
        .expect("coupon 2026"),
        CashFlowParams::new(
            d(2026, Month::January, 1),
            None,
            usd_i(200),
            CFKind::Amortization,
            0.0,
            None,
        )
        .with_principal(usd_i(-200), d(2026, Month::January, 1))
        .build()
        .expect("amort 2026"),
        CashFlowParams::new(
            d(2026, Month::July, 1),
            None,
            usd_i(15),
            CFKind::Recovery,
            0.0,
            None,
        )
        .build()
        .expect("recovery 2026"),
        CashFlowParams::new(
            d(2027, Month::January, 1),
            None,
            Money::zero(Currency::USD),
            CFKind::DefaultedNotional,
            0.0,
            None,
        )
        .with_principal(usd_i(-50), d(2027, Month::January, 1))
        .build()
        .expect("defaulted 2027"),
    ];
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(0.0, Currency::USD)
                .expect("zero opening"),
            through_date: d(2027, Month::January, 1),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("schedule");

    let sched_rows = schedule.calendar_year_ladder().expect("schedule ladder");
    assert_eq!(
        sched_rows.len(),
        2,
        "2027 has only non-cash DefaultedNotional"
    );
    assert_eq!(sched_rows[0].get_year(), 2025);
    assert_eq!(sched_rows[0].get_principal_cash(), usd_i(-1000));
    assert_eq!(sched_rows[0].get_other_cash(), usd_i(30));
    assert_eq!(sched_rows[1].get_year(), 2026);
    assert_eq!(sched_rows[1].get_principal_cash(), usd_i(200));
    assert_eq!(sched_rows[1].get_other_cash(), usd_i(45));

    // The free function takes the cash rows alone.
    let flows = schedule.get_flows();
    let cash = flows.iter().filter(|f| f.get_kind().is_cash_settlement());
    assert_eq!(calendar_year_ladder(cash).expect("free ladder"), sched_rows);
    assert_validation_err_contains(calendar_year_ladder(flows), "takes cash rows");

    // Table representation checks.
    let table = calendar_year_ladder_table(&sched_rows).expect("ladder table");
    assert_eq!(table.get_row_count(), 2);
    let col_names: Vec<&str> = table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        col_names,
        vec!["year", "currency", "principal_cash", "other_cash"]
    );
    assert_eq!(
        table.get_columns()[0].data,
        TableColumnData::Int64(vec![2025, 2026])
    );
}

// ---------------------------------------------------------------------------
// Area 2: Repayment Life (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_repayment_life_bullet_exact_act365f() {
    let non_leap = repayment_life(
        [(d(2026, Month::January, 1), usd_i(1_000_000))],
        d(2025, Month::January, 1),
        Currency::USD,
        false,
    )
    .expect("non-leap bullet");
    assert_eq!(non_leap.expect("some").to_bits(), 1.0_f64.to_bits());

    let leap_stream = [(d(2025, Month::January, 1), usd_i(1_000_000))];
    let leap = repayment_life(
        leap_stream,
        d(2024, Month::January, 1),
        Currency::USD,
        false,
    )
    .expect("leap bullet");
    assert_eq!(leap, Some(1.0027397260273974));
}

#[test]
fn tier1_repayment_life_uniform_amortizing_ladder() {
    let as_of = d(2025, Month::January, 1);
    let stream = [
        (d(2025, Month::April, 1), usd_i(250)),
        (d(2025, Month::July, 1), usd_i(250)),
        (d(2025, Month::October, 1), usd_i(250)),
        (d(2026, Month::January, 1), usd_i(250)),
    ];
    let wal = repayment_life(stream.iter().copied(), as_of, Currency::USD, false)
        .expect("uniform ladder");
    assert_eq!(wal, Some(0.6226027397260274));
}

#[test]
fn tier1_repayment_life_include_as_of_toggle() {
    let as_of = d(2025, Month::January, 1);
    let next_year = d(2026, Month::January, 1);
    let same_day_only = [(as_of, usd_i(500))];

    assert_eq!(
        repayment_life(same_day_only, as_of, Currency::USD, false).expect("exclude as_of"),
        None
    );
    assert_eq!(
        repayment_life(same_day_only, as_of, Currency::USD, true)
            .expect("include as_of")
            .expect("some")
            .to_bits(),
        0.0_f64.to_bits()
    );

    let paired = [(as_of, usd_i(500)), (next_year, usd_i(500))];
    assert_eq!(
        repayment_life(paired, as_of, Currency::USD, false)
            .expect("exclude as_of paired")
            .expect("some")
            .to_bits(),
        1.0_f64.to_bits()
    );
    assert_eq!(
        repayment_life(paired, as_of, Currency::USD, true)
            .expect("include as_of paired")
            .expect("some")
            .to_bits(),
        0.5_f64.to_bits()
    );
}

#[test]
fn tier1_repayment_life_empty_and_all_zero_or_past_returns_none() {
    let as_of = d(2025, Month::June, 15);
    assert_eq!(
        repayment_life(std::iter::empty(), as_of, Currency::USD, true).expect("empty"),
        None
    );
    let zeros = [
        (d(2025, Month::July, 1), Money::zero(Currency::USD)),
        (d(2026, Month::July, 1), usd_dec(dec!(0.0000))),
    ];
    assert_eq!(
        repayment_life(zeros, as_of, Currency::USD, true).expect("all zero"),
        None
    );
    let past = [
        (d(2024, Month::January, 1), usd_i(100)),
        (d(2025, Month::June, 14), usd_i(250)),
    ];
    assert_eq!(
        repayment_life(past, as_of, Currency::USD, true).expect("all past"),
        None
    );
}

#[test]
fn tier1_repayment_life_order_invariance_and_duplicate_dates() {
    let as_of = d(2025, Month::January, 1);
    let base = [
        (d(2025, Month::March, 15), usd_dec(dec!(0.01))),
        (d(2025, Month::March, 15), usd_dec(dec!(1234.56789))),
        (d(2026, Month::August, 20), usd_dec(dec!(1000000.123456))),
        (d(2028, Month::February, 29), usd_dec(dec!(50000.0001))),
        (d(2026, Month::August, 20), usd_dec(dec!(42.5))),
    ];
    let reversed: Vec<_> = base.iter().rev().copied().collect();
    let permuted = [base[3], base[0], base[4], base[1], base[2]];

    let r_base = repayment_life(base.iter().copied(), as_of, Currency::USD, false).expect("base");
    let r_rev =
        repayment_life(reversed.iter().copied(), as_of, Currency::USD, false).expect("reversed");
    let r_perm =
        repayment_life(permuted.iter().copied(), as_of, Currency::USD, false).expect("permuted");
    assert_eq!(r_base, Some(1.7039039906778246));
    assert_eq!(r_base.map(f64::to_bits), r_rev.map(f64::to_bits));
    assert_eq!(r_base.map(f64::to_bits), r_perm.map(f64::to_bits));
}

// ---------------------------------------------------------------------------
// Area 3: Schedule Lifecycle, Ordering, Merge, Table, Traits & JSON Bridge (8 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_schedule_from_flows_validate_coupons_dates_and_dated_flows() {
    let issue = d(2025, Month::January, 1);
    let q1 = d(2025, Month::April, 1);
    let q2 = d(2025, Month::July, 1);
    let mat = d(2025, Month::October, 1);

    let flows = vec![
        CashFlowParams::new(issue, None, usd_i(-1000), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(1000), issue)
            .build()
            .expect("funding"),
        CashFlowParams::new(q1, None, usd_i(10), CFKind::Stub, 0.25, Some(0.04))
            .build()
            .expect("stub"),
        CashFlowParams::new(q1, None, usd_i(2), CFKind::Fee, 0.25, None)
            .build()
            .expect("fee"),
        CashFlowParams::new(
            q1,
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.25,
            Some(0.02),
        )
        .with_principal(usd_i(20), q1)
        .build()
        .expect("pik"),
        // Zero-amount floored floating coupon MUST stay in dated_flows().
        CashFlowParams::new(
            q2,
            Some(q1),
            Money::zero(Currency::USD),
            CFKind::Floating,
            0.25,
            Some(0.0),
        )
        .build()
        .expect("floored zero floating"),
        // A zero-cash Notional retains its settlement row.
        CashFlowParams::new(
            q2,
            None,
            Money::zero(Currency::USD),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(usd_i(-20), q2)
        .build()
        .expect("balance marker"),
        CashFlowParams::new(
            q2,
            None,
            Money::zero(Currency::USD),
            CFKind::DefaultedNotional,
            0.0,
            None,
        )
        .with_principal(usd_i(-100), q2)
        .build()
        .expect("defaulted"),
        CashFlowParams::new(mat, None, usd_i(15), CFKind::Fixed, 0.25, Some(0.06))
            .build()
            .expect("fixed"),
        CashFlowParams::new(mat, None, usd_i(900), CFKind::Amortization, 0.0, None)
            .with_principal(usd_i(-900), mat)
            .build()
            .expect("amort"),
    ];

    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(0.0, Currency::USD)
                .expect("zero initial"),
            through_date: mat,
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("from_flows");
    schedule.validate().expect("validate");

    let coupon_kinds: Vec<CFKind> = schedule.coupons().map(|f| f.get_kind()).collect();
    assert_eq!(
        coupon_kinds,
        vec![CFKind::Stub, CFKind::Floating, CFKind::Fixed]
    );

    let dates = schedule.dates();
    assert_eq!(dates.len(), schedule.get_flows().len());

    let dated = schedule
        .get_settlements(Date::MIN, true)
        .expect("dated_flows");
    // A zero-cash Notional is settlement-capable. PIK and default write-downs are excluded.
    assert_eq!(dated.len(), 7);
    assert_eq!(
        dated
            .iter()
            .filter(|&&(date, amount)| date == q2 && amount == Money::zero(Currency::USD))
            .count(),
        2
    );
    let total_cash = cash_total(&dated, Currency::USD).expect("sum cash");
    assert_eq!(total_cash.amount_decimal(), dec!(-73));

    let raw_count = schedule.get_flows().len();
    assert_eq!(schedule.into_flows().len(), raw_count);
}

#[test]
fn tier1_schedule_parts_rebuild_with_edited_rows_notional_and_metadata() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: annual_30360(),
        })
        .expect("valid fixed cf");
    let base = b.build(None, None).expect("build");
    let (mut flows, _, meta) = base.clone().into_parts();
    assert_eq!(flows, base.get_flows());

    let fee = CashFlowParams::new(
        d(2025, Month::July, 1),
        None,
        usd_i(10),
        CFKind::Fee,
        0.5,
        None,
    )
    .build()
    .expect("fee");
    // Appended out of date order, so the constructor has to sort it.
    flows.push(fee.clone());
    let edited = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(2000.0, Currency::USD).expect("2000"),
            through_date: mat,
        }),
        CashFlowMeta {
            representation: CashflowRepresentation::Projected,
            ..meta
        },
    )
    .expect("edited schedule");
    assert_eq!(edited.get_flows().len(), 4);
    assert_eq!(edited.get_flows()[base.get_flows().len() - 2], fee);
    assert_eq!(
        edited.get_opening().expect("tracked principal").balance,
        usd_i(2000)
    );
    assert_eq!(
        edited.get_meta().representation,
        CashflowRepresentation::Projected
    );
}

#[test]
fn tier1_schedule_balance_views_outstanding_by_date_at_dates() {
    let issue = d(2025, Month::January, 1);
    let mid = d(2025, Month::July, 1);
    let lag_pay = d(2025, Month::July, 5);
    let mat = d(2026, Month::January, 1);

    let flows = vec![
        CashFlowParams::new(issue, None, usd_i(-1000), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(1000), issue)
            .build()
            .expect("draw"),
        CashFlowParams::new(
            mid,
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.5,
            Some(0.04),
        )
        .with_principal(usd_i(100), mid)
        .build()
        .expect("pik"),
        // Lagged amortization: economic balance drops on mid, cash paid on lag_pay.
        CashFlowParams::new(lag_pay, None, usd_i(300), CFKind::Amortization, 0.0, None)
            .with_principal(usd_i(-300), mid)
            .build()
            .expect("lagged amort"),
        CashFlowParams::new(lag_pay, None, usd_i(5), CFKind::Fee, 0.0, None)
            .build()
            .expect("fee"),
        CashFlowParams::new(mat, None, usd_i(800), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(-800), mat)
            .build()
            .expect("redemption"),
    ];
    let sched = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2024 - 12 - 31),
            balance: finstack_quant_core::money::Money::new(0.0, Currency::USD).expect("zero"),
            through_date: time::macros::date!(2026 - 06 - 01),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("schedule");

    let path = sched.outstanding_by_date().expect("outstanding_by_date");
    assert_eq!(
        path,
        vec![
            (time::macros::date!(2024 - 12 - 31), usd_i(0)),
            (issue, usd_i(1000)),
            (mid, usd_i(800)),
            (mat, usd_i(0))
        ]
    );

    let queries = [
        d(2024, Month::December, 31),
        issue,
        d(2025, Month::March, 1),
        mid,
        mid,
        lag_pay,
        mat,
        d(2026, Month::June, 1),
    ];
    let at_dates = sched
        .outstanding_at_dates(&queries)
        .expect("outstanding_at_dates");
    let expected = [0, 1000, 1000, 800, 800, 800, 0, 0];
    assert_eq!(at_dates.len(), expected.len());
    assert_eq!(queries.len(), expected.len());
    for ((&q, got), exp) in queries.iter().zip(at_dates.iter()).zip(expected) {
        assert_eq!(got.amount_decimal(), Decimal::from(exp), "query {q}");
    }

    assert_eq!(sched.get_opening().unwrap().balance, usd_i(0));
}

#[test]
fn tier1_schedule_provider_keeps_original_stock_and_pending_cash() {
    let start = d(2025, Month::January, 1);
    let movement = d(2025, Month::June, 30);
    let payment = d(2025, Month::July, 5);
    let opening = finstack_quant_cashflows::builder::Opening {
        opening_date: start,
        through_date: payment,
        balance: usd_i(1000),
    };
    let row = CashFlowParams::new(payment, None, usd_i(200), CFKind::Notional, 0., None)
        .with_principal(usd_i(-200), movement)
        .build()
        .unwrap();
    let source = TestScheduleSource {
        raw: CashFlowSchedule::from_flows(
            vec![row],
            Some(opening),
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
        .unwrap(),
    };
    let market = MarketContext::new();
    let schedule = source.cashflow_schedule(&market, payment).unwrap();
    assert_eq!(schedule.get_opening(), Some(&opening));
    assert_eq!(
        schedule.outstanding_at_dates(&[movement]).unwrap(),
        vec![usd_i(800)]
    );
    assert_eq!(
        source
            .get_settlements(&market, payment, movement, false)
            .unwrap(),
        vec![(payment, usd_i(200))]
    );
    assert!(
        source
            .get_settlements(&market, payment, payment, false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn tier1_merge_requires_identical_terms_and_no_principal_account() {
    let date = d(2025, Month::January, 1);
    let meta = CashFlowMeta {
        calendar_ids: vec!["usny".into(), "gblo".into(), "usny".into()],
        ..CashFlowMeta::new(CashflowRepresentation::Contractual)
    };
    let a = schedule_from_dated_flows(vec![(date, usd_i(100))], CFKind::Fee, None, meta.clone())
        .unwrap();
    let b = schedule_from_dated_flows(vec![(date, usd_i(10))], CFKind::Fee, None, meta).unwrap();
    let merged = merge_cashflow_schedules([a.clone(), b, a]).unwrap();
    assert_eq!(merged.get_meta().calendar_ids, vec!["gblo", "usny"]);
    assert_eq!(
        merged.get_settlements(date, true).unwrap(),
        vec![(date, usd_i(10)), (date, usd_i(100)), (date, usd_i(100))]
    );
    let projected = CashFlowSchedule::from_flows(
        vec![],
        None,
        CashFlowMeta::new(CashflowRepresentation::Projected),
    )
    .unwrap();
    assert!(merge_cashflow_schedules([projected]).is_err());
    let empty = CashFlowSchedule::from_flows(
        vec![],
        None,
        CashFlowMeta::new(CashflowRepresentation::NoResidual),
    )
    .unwrap();
    assert!(
        merge_cashflow_schedules([empty.clone(), empty.clone()])
            .unwrap()
            .get_flows()
            .is_empty()
    );
    assert!(merge_cashflow_schedules([merged, empty]).is_err());
}

#[test]
fn tier1_schedule_table_roundtrip_to_table_and_from_rows() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2026, Month::January, 15);
    let market = flat_forward_market("USD-SOFR-3M", issue, 0.04, DayCount::Act360);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(0),
        })
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
                spread_bp: dec!(100),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: Some(DayCount::Act360),
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        })
        .expect("valid floating cf");
    let orig = b.build(Some(&market), Some(issue)).expect("orig schedule");

    let table_no_out = orig.to_table(false).expect("to_table(false)");
    assert_schedule_table_columns_exact(&table_no_out, false);
    assert_eq!(table_no_out.get_row_count(), orig.get_flows().len());

    let table_with_out = orig.to_table(true).expect("to_table(true)");
    assert_schedule_table_columns_exact(&table_with_out, true);

    let expected_out = orig
        .outstanding_at_dates(&orig.dates())
        .expect("outstanding_at_dates");
    let TableColumnData::Float64(ref out_col) = table_with_out.get_columns()[11].data else {
        panic!("outstanding column must be Float64");
    };
    assert_eq!(out_col.len(), expected_out.len());
    for (got, exp) in out_col.iter().zip(expected_out.iter()) {
        assert!((got - exp.amount()).abs() < 1e-10);
    }

    let rows = rows_from_schedule_table(&table_no_out);
    let rebuilt =
        CashFlowSchedule::from_rows(&rows, orig.get_opening().copied(), orig.get_meta().clone())
            .expect("from_rows roundtrip");

    assert_eq!(rebuilt.get_flows().len(), orig.get_flows().len());
    for (r, o) in rebuilt.get_flows().iter().zip(orig.get_flows().iter()) {
        assert_eq!(r.get_date(), o.get_date());
        assert_eq!(r.get_reset_date(), o.get_reset_date());
        assert_eq!(r.get_kind(), o.get_kind());
        assert!((r.get_amount().amount() - o.get_amount().amount()).abs() < 1e-10);
        assert_eq!(r.get_accrual(), o.get_accrual());
        assert_eq!(r.get_principal_delta(), o.get_principal_delta());
        assert_eq!(r.get_balance_date(), o.get_balance_date());
    }
}

#[test]
fn tier1_json_bridge_all_coupon_leg_variants_payment_program_and_dated_flow_json() {
    let issue = d(2025, Month::January, 1);
    let mid = d(2026, Month::January, 1);
    let mat = d(2027, Month::January, 1);

    let market = flat_forward_market("USD-FLOAT", issue, 0.04, DayCount::Thirty360).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-FLOAT",
            vec![(issue, 0.09)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixing series"),
    );

    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
        schedule: annual_30360(),
    };
    let float_spec = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-FLOAT".into(),
            forward_curve_id: Some(CurveId::new("USD-FLOAT")),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(DayCount::Thirty360),
        },
        schedule: annual_30360(),
    };

    // Exercise all 7 CouponLegSpec variants through JSON round-trip + build().
    let leg_programs: Vec<Vec<CouponLegSpec>> = vec![
        vec![CouponLegSpec::Fixed {
            spec: fixed_spec.clone(),
        }],
        vec![CouponLegSpec::Floating {
            spec: float_spec.clone(),
        }],
        vec![CouponLegSpec::StepUp {
            spec: StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.04),
                step_schedule: vec![(mid, dec!(0.06))],
                schedule: annual_30360(),
            },
        }],
        vec![
            CouponLegSpec::FixedWindow {
                start: issue,
                end: mid,
                spec: fixed_spec.clone(),
            },
            CouponLegSpec::FloatingWindow {
                start: mid,
                end: mat,
                spec: float_spec.clone(),
            },
        ],
        vec![CouponLegSpec::FixedToFloat {
            switch: mid,
            fixed: fixed_spec,
            floating: float_spec.clone(),
        }],
        vec![CouponLegSpec::FloatingMarginProgram {
            steps: vec![MarginStepSpec {
                from_date: mid,
                spread_bp: dec!(250),
            }],
            base: float_spec.clone(),
        }],
    ];

    for (idx, coupon_program) in leg_programs.into_iter().enumerate() {
        let payment_program = if idx % 2 == 0 {
            vec![PaymentProgramSpec::Window {
                start: issue,
                end: mid,
                split: CouponType::split(dec!(0.5)).expect("cash share"),
            }]
        } else {
            vec![PaymentProgramSpec::Program {
                steps: vec![
                    PaymentStepSpec {
                        until: issue,
                        split: CouponType::Cash,
                    },
                    PaymentStepSpec {
                        until: mid,
                        split: CouponType::Pik,
                    },
                ],
            }]
        };
        let spec =
            CashflowScheduleBuildSpec::new(finstack_quant_cashflows::CashflowScheduleBuildInput {
                notional: Notional::new(
                    usd_i(10_000),
                    issue,
                    finstack_quant_cashflows::builder::AmortizationSpec::None,
                )
                .expect("dated opening"),
                issue_date: issue,
                maturity: mat,
                coupon_program,
                payment_program,
                fees: vec![FeeSpec::Fixed {
                    date: issue,
                    amount: usd_i(50),
                }],
                principal_events: vec![
                    PrincipalEventSpec::new(
                        mid,
                        mid,
                        usd_i(-1000),
                        usd_i(1000),
                        CFKind::PrePayment,
                    )
                    .expect("valid principal event")
                    .with_application_order(Some(PrepaymentApplicationOrder::InverseOrder))
                    .expect("prepayment allocation"),
                ],
                principal_exchange: PrincipalExchange::InitialAndFinal,
                prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
                as_of: None,
            })
            .expect("valid cashflow program");
        let wire = serde_json::to_string(&spec).expect("serialize build spec");
        let parsed: CashflowScheduleBuildSpec =
            serde_json::from_str(&wire).expect("deserialize build spec");
        let sched = parsed
            .build(Some(&market), Some(issue))
            .expect("build from JSON spec");
        sched.validate().expect("valid built schedule");
        assert!(
            sched
                .get_flows()
                .iter()
                .any(|f| f.get_kind() == CFKind::Fee)
        );
        assert!(
            sched
                .get_flows()
                .iter()
                .any(|f| f.get_kind() == CFKind::PrePayment)
        );
    }

    // Verify `as_of` arg overrides `spec.as_of`:
    // With `as_of = issue + 1d`, `FIXING:USD-FLOAT` on `issue` (0.09) is realized;
    // with `as_of = issue - 1d`, forward (0.04) is projected.
    let spec_with_as_of =
        CashflowScheduleBuildSpec::new(finstack_quant_cashflows::CashflowScheduleBuildInput {
            notional: Notional::new(
                usd_i(10_000),
                issue,
                finstack_quant_cashflows::builder::AmortizationSpec::None,
            )
            .expect("dated opening"),
            issue_date: issue,
            maturity: mid,
            coupon_program: vec![CouponLegSpec::Floating { spec: float_spec }],
            payment_program: vec![],
            fees: vec![],
            principal_events: vec![],
            principal_exchange: PrincipalExchange::InitialAndFinal,
            prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
            as_of: Some(d(2024, Month::December, 31)),
        })
        .expect("valid cashflow program");
    let s_projected = spec_with_as_of
        .build(Some(&market), None)
        .expect("uses self.as_of");
    let s_realized = spec_with_as_of
        .build(Some(&market), Some(d(2025, Month::January, 2)))
        .expect("arg overrides self.as_of");
    let rate_proj = s_projected
        .coupons()
        .next()
        .expect("c")
        .get_rate()
        .expect("rate");
    let rate_real = s_realized
        .coupons()
        .next()
        .expect("c")
        .get_rate()
        .expect("rate");
    // Continuous 4% flat forward over 1Y yields simple forward (exp(0.04) - 1) + 100bp spread.
    let expected_proj = 0.050810774192388226;
    assert!((rate_proj - expected_proj).abs() < 1e-6);
    assert!((rate_real - 0.10).abs() < 1e-6);

    // DatedFlowJson round-trip.
    let pair = (d(2025, Month::June, 15), usd_dec(dec!(123.4567)));
    let dto = DatedFlowJson::from(pair);
    let dto_json = serde_json::to_string(&dto).expect("serialize DatedFlowJson");
    let dto_back: DatedFlowJson = serde_json::from_str(&dto_json).expect("deserialize");
    let tuple_back: (time::Date, Money) = dto_back.into();
    assert_eq!(tuple_back, pair);
}

#[test]
fn tier1_schedule_from_dated_and_classified_flows() {
    let f1 = (d(2025, Month::March, 1), money_dec(dec!(50), Currency::EUR));
    let f2 = (
        d(2025, Month::September, 1),
        money_dec(dec!(55), Currency::EUR),
    );

    // Untracked settlements keep their own currencies.
    let untracked = schedule_from_dated_flows(
        vec![f2, f1],
        CFKind::Fixed,
        None,
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("schedule_from_dated_flows untracked");
    assert!(untracked.get_opening().is_none());

    assert_eq!(
        untracked.get_settlements(Date::MIN, true).expect("dated"),
        vec![f1, f2]
    );

    // The producer explicitly supplies the EUR opening.
    let tracked = schedule_from_dated_flows(
        vec![f1, f2],
        CFKind::Fee,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: f1.0,
            balance: money_dec(dec!(1000), Currency::EUR),
            through_date: f2.0,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("schedule_from_dated_flows tracked");
    assert!(tracked.get_opening().is_some());
    assert_eq!(
        tracked.get_opening().expect("tracked principal").balance,
        money_dec(dec!(1000), Currency::EUR)
    );

    // from_flows preserves mixed CFKinds and canonical ordering.
    let c1 = CashFlowParams::new(f1.0, None, f1.1, CFKind::Fixed, 0.5, Some(0.05))
        .build()
        .expect("c1");
    let c2 = CashFlowParams::new(
        f1.0,
        None,
        money_dec(dec!(5), Currency::EUR),
        CFKind::Fee,
        0.0,
        None,
    )
    .build()
    .expect("c2");
    let classified = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        vec![c2, c1],
        None,
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("classified");
    let kinds: BTreeSet<String> = classified
        .get_flows()
        .iter()
        .map(|f| f.get_kind().to_string())
        .collect();
    assert_eq!(kinds.len(), 2);
    // Fixed ranks before Fee on the same date.
    assert_eq!(classified.get_flows()[0].get_kind(), CFKind::Fixed);
    assert_eq!(classified.get_flows()[1].get_kind(), CFKind::Fee);
}
