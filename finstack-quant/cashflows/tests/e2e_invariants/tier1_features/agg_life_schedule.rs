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
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec, Notional,
    OvernightCoupon, OvernightIndexConstraintApplication, PrepaymentApplicationOrder,
    PrincipalEventSpec, PrincipalExchange, StepUpCouponSpec, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleBuildSpec, CouponLegSpec, DatedFlowJson, MarginStepSpec,
    PaymentProgramSpec, PaymentStepSpec, ScheduleBuildOpts, schedule_from_classified_flows,
    schedule_from_dated_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, DayCountContextState, Period, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::CurveId;
use indexmap::IndexMap;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use std::cmp::Ordering;

use super::super::support::{
    TestScheduleSource, annual_30360, assert_schedule_table_columns_exact,
    assert_validation_err_contains, cmp_via_public_sort, d, flat_forward_market, money_dec,
    quarterly_act360, rows_from_schedule_table, usd_dec, usd_i,
};

fn quarterly_periods_2025() -> Vec<Period> {
    (1..=4)
        .map(|q| {
            let id = PeriodId::quarter(2025, q).expect("valid quarter");
            Period::new(
                id,
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                false,
            )
            .expect("canonical period")
        })
        .collect()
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
    assert_eq!(agg.len(), 3, "empty Q3 must be omitted");
    assert!(
        agg.get_period("2025Q3".parse().expect("period id"))
            .is_none()
    );

    assert_eq!(
        agg.get_amount("2025Q1".parse().expect("period id"), Currency::USD)
            .expect("Q1 USD")
            .amount_decimal(),
        dec!(120.500)
    );
    assert_eq!(
        agg.get_amount("2025Q1".parse().expect("period id"), Currency::EUR)
            .expect("Q1 EUR")
            .amount_decimal(),
        dec!(50.5)
    );
    assert_eq!(
        agg.get_amount("2025Q2".parse().expect("period id"), Currency::USD)
            .expect("Q2 USD")
            .amount_decimal(),
        dec!(40.00)
    );
    assert_eq!(
        agg.get_amount("2025Q2".parse().expect("period id"), Currency::GBP)
            .expect("Q2 GBP")
            .amount_decimal(),
        dec!(12.25)
    );
    assert_eq!(
        agg.get_amount("2025Q4".parse().expect("period id"), Currency::EUR)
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
    let keys: Vec<String> = agg_unsorted.keys().map(ToString::to_string).collect();
    assert_eq!(keys, vec!["2025Q1", "2025Q2", "2025Q3", "2025Q4"]);

    // Verify inner currency insertion order in rows() and to_table() follows chronological encounter order!
    // In sorted_flows & unsorted_flows, Jan 10 USD precedes Feb 20 EUR -> [USD, EUR].
    let q1_ccys_sorted: Vec<Currency> = agg_sorted
        .rows()
        .into_iter()
        .filter(|(pid, _, _)| pid.to_string() == "2025Q1")
        .map(|(_, ccy, _)| ccy)
        .collect();
    assert_eq!(q1_ccys_sorted, vec![Currency::USD, Currency::EUR]);
    let q1_ccys_unsorted: Vec<Currency> = agg_unsorted
        .rows()
        .into_iter()
        .filter(|(pid, _, _)| pid.to_string() == "2025Q1")
        .map(|(_, ccy, _)| ccy)
        .collect();
    assert_eq!(q1_ccys_unsorted, vec![Currency::USD, Currency::EUR]);

    let tbl_sorted = agg_sorted.to_table().expect("sorted table");
    let TableColumnData::String(ref ccy_col_s) = tbl_sorted.get_columns()[1].data else {
        panic!("currency col must be String");
    };
    assert_eq!(&ccy_col_s[0..2], &["USD", "EUR"]);

    // When EUR precedes USD chronologically (Jan 5 EUR before Jan 10 USD), inner order MUST be [EUR, USD]
    // (proving IndexMap insertion order, NOT alphabetical/FxHashMap order)!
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
    let mut map: IndexMap<PeriodId, IndexMap<Currency, Money>> = IndexMap::new();
    let mut q1_map = IndexMap::new();
    q1_map.insert(Currency::USD, usd_dec(dec!(125.5)));
    q1_map.insert(Currency::EUR, money_dec(dec!(40.25), Currency::EUR));
    map.insert(q1, q1_map);
    // Explicitly preserve an empty-map bucket across JSON round-trip.
    map.insert(q2, IndexMap::new());

    let agg = PeriodAggregation::try_from(map).expect("valid PeriodAggregation");
    assert_eq!(
        agg.get_period("2025Q1".parse().expect("period id"))
            .expect("Q1 exists")
            .len(),
        2
    );
    assert_eq!(
        agg.get_period("2025Q2".parse().expect("period id"))
            .expect("Q2 exists")
            .len(),
        0
    );
    assert_eq!(
        agg.get_amount("2025Q1".parse().expect("period id"), Currency::USD),
        Some(usd_dec(dec!(125.5)))
    );
    assert_eq!(
        agg.get_amount("2025Q2".parse().expect("period id"), Currency::USD),
        None
    );

    let rows = agg.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], (q1, Currency::USD, usd_dec(dec!(125.5))));
    assert_eq!(
        rows[1],
        (q1, Currency::EUR, money_dec(dec!(40.25), Currency::EUR))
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
        TableColumnData::String(vec!["USD".into(), "EUR".into()])
    );
    assert_eq!(
        table.get_columns()[2].data,
        TableColumnData::Float64(vec![125.5, 40.25])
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
        Notional::par(0.0, Currency::USD).expect("zero opening"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("schedule");

    let sched_rows = schedule.calendar_year_ladder().expect("schedule ladder");
    assert_eq!(
        sched_rows.len(),
        2,
        "2027 has only non-cash DefaultedNotional"
    );
    assert_eq!(sched_rows[0].year, 2025);
    assert_eq!(sched_rows[0].principal_cash, usd_i(-1000));
    assert_eq!(sched_rows[0].other_cash, usd_i(30));
    assert_eq!(sched_rows[1].year, 2026);
    assert_eq!(sched_rows[1].principal_cash, usd_i(200));
    assert_eq!(sched_rows[1].other_cash, usd_i(45));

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
        // Zero-cash principal balance marker MUST be omitted from dated_flows().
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
        Notional::par(0.0, Currency::USD).expect("zero initial"),
        DayCount::Act360,
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..Default::default()
        },
    )
    .expect("from_flows");
    schedule.validate().expect("validate");
    assert_eq!(schedule.get_day_count(), DayCount::Act360);

    let coupon_kinds: Vec<CFKind> = schedule.coupons().map(|f| f.get_kind()).collect();
    assert_eq!(
        coupon_kinds,
        vec![CFKind::Stub, CFKind::Floating, CFKind::Fixed]
    );

    let dates = schedule.dates();
    assert_eq!(dates.len(), schedule.get_flows().len());

    let dated = schedule.dated_flows().expect("dated_flows");
    // Expect 6 cash settlement rows: funding(-1000), stub(10), fee(2), floored floating(0), fixed(15), amort(900).
    // Excludes: Pik, DefaultedNotional, zero-cash Notional balance marker.
    assert_eq!(dated.len(), 6);
    assert!(dated.contains(&(q2, Money::zero(Currency::USD))));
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
        .principal(usd_i(1000), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: annual_30360(),
        });
    let base = b.build(None, None).expect("build");
    let (mut flows, _, day_count, meta) = base.clone().into_parts();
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
        Notional::par(2000.0, Currency::USD).expect("2000"),
        day_count,
        CashFlowMeta {
            representation: CashflowRepresentation::Projected,
            ..meta
        },
    )
    .expect("edited schedule");
    assert_eq!(edited.get_flows().len(), 4);
    assert_eq!(edited.get_flows()[base.get_flows().len() - 2], fee);
    assert_eq!(edited.get_notional().initial, usd_i(2000));
    assert_eq!(
        edited.get_meta().representation,
        CashflowRepresentation::Projected
    );
}

#[test]
fn tier1_schedule_balance_views_outstanding_by_date_at_dates_on_and_balances_by_flow() {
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
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Thirty360,
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..Default::default()
        },
    )
    .expect("schedule");

    let path = sched.outstanding_by_date().expect("outstanding_by_date");
    assert_eq!(
        path,
        vec![(issue, usd_i(1000)), (mid, usd_i(800)), (mat, usd_i(0))]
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

    let by_flow = sched.balances_by_flow().expect("balances_by_flow");
    assert_eq!(by_flow.len(), sched.get_flows().len());
    // Draw at issue: 0 -> 1000
    assert_eq!(by_flow[0], Some((usd_i(0), usd_i(1000))));
    // Fee at lag_pay (no principal moves on lag_pay, economic date was mid): 800 -> 800
    let fee_idx = sched
        .get_flows()
        .iter()
        .position(|f| f.get_kind() == CFKind::Fee)
        .expect("fee idx");
    assert_eq!(by_flow[fee_idx], Some((usd_i(800), usd_i(800))));
    // Redemption at mat: 800 -> 0
    assert_eq!(*by_flow.last().expect("last"), Some((usd_i(800), usd_i(0))));
}

#[test]
fn tier1_schedule_provider_normalize_public_midlife_rebasing() {
    let issue = d(2025, Month::January, 1);
    let as_of = d(2025, Month::July, 3);
    let bal_before_pay_after_bal = d(2025, Month::July, 1);
    let bal_before_pay_after_pay = d(2025, Month::July, 5);
    let pay_before_bal_after_pay = d(2025, Month::July, 2);
    let pay_before_bal_after_bal = d(2025, Month::July, 10);
    let mat = d(2026, Month::January, 1);

    let flows = vec![
        CashFlowParams::new(issue, None, usd_i(-1000), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(1000), issue)
            .build()
            .expect("funding"),
        // Case C: balance_date < as_of <= payment_date -> future cash retained, delta zeroed!
        CashFlowParams::new(
            bal_before_pay_after_pay,
            None,
            usd_i(200),
            CFKind::Amortization,
            0.0,
            None,
        )
        .with_principal(usd_i(-200), bal_before_pay_after_bal)
        .build()
        .expect("lagged past balance"),
        // Case D: payment_date < as_of <= balance_date -> emits zero-cash Notional balance marker!
        CashFlowParams::new(
            pay_before_bal_after_pay,
            None,
            usd_i(100),
            CFKind::PrePayment,
            0.0,
            None,
        )
        .with_principal(usd_i(-100), pay_before_bal_after_bal)
        .build()
        .expect("prepaid early cash"),
        CashFlowParams::new(mat, None, usd_i(700), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(-700), mat)
            .build()
            .expect("redemption"),
    ];
    let raw = CashFlowSchedule::from_flows(
        flows,
        Notional {
            initial: usd_i(0),
            amort: AmortizationSpec::LinearTo {
                final_notional: usd_i(0),
            },
        },
        DayCount::Thirty360,
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..Default::default()
        },
    )
    .expect("raw schedule");

    let provider = TestScheduleSource { raw };
    let market = MarketContext::new();
    let seasoned = provider
        .cashflow_schedule(&market, as_of)
        .expect("normalize_public via CashflowProvider");

    // Must validate cleanly and stay strictly canonically sorted (July 10 marker BEFORE maturity)!
    seasoned
        .validate()
        .expect("normalized schedule must pass validate()");
    for pair in seasoned.get_flows().windows(2) {
        assert!(pair[0].get_date() <= pair[1].get_date());
        assert_ne!(
            cmp_via_public_sort(&pair[0], &pair[1]),
            Ordering::Greater,
            "normalize_public must keep flows in canonical compare_flows order"
        );
    }
    let flow_dates: Vec<_> = seasoned.get_flows().iter().map(|f| f.get_date()).collect();
    assert_eq!(
        flow_dates,
        vec![bal_before_pay_after_pay, pay_before_bal_after_bal, mat],
        "July 10 Case D marker must be sorted chronologically before 2026-01-01 maturity"
    );

    // (a) Rebased initial balance = closing strictly before as_of = 1000 - 200 = 800.
    assert_eq!(seasoned.get_notional().initial, usd_i(800));
    // (b) Amortization cleared to None.
    assert_eq!(seasoned.get_notional().amort, AmortizationSpec::None);
    // All remaining flows are dated >= as_of.
    assert!(seasoned.get_flows().iter().all(|f| f.get_date() >= as_of));

    // (c) Cash flow on July 5 keeps +200 cash, principal_delta is zeroed to 0.
    let july5 = seasoned
        .get_flows()
        .iter()
        .find(|f| f.get_date() == bal_before_pay_after_pay)
        .expect("July 5 cash preserved");
    assert_eq!(july5.get_amount(), usd_i(200));
    assert_eq!(july5.get_principal_delta(), Some(usd_i(0)));

    // (d) Zero-cash Notional marker on July 10 carries delta -100 so redemption of 700 balances to 0!
    let marker = seasoned
        .get_flows()
        .iter()
        .find(|f| f.get_date() == pay_before_bal_after_bal && f.get_kind() == CFKind::Notional)
        .expect("July 10 balance marker inserted");
    assert_eq!(marker.get_amount(), usd_i(0));
    assert_eq!(marker.get_principal_delta(), Some(usd_i(-100)));

    // Zeroed-delta July 5 flow keeps balance_date July 1 (zero net movement at 800),
    // followed by July 10 marker (700) and maturity redemption (0).
    assert_eq!(
        seasoned.outstanding_by_date().expect("seasoned path"),
        vec![
            (bal_before_pay_after_bal, usd_i(800)),
            (pay_before_bal_after_bal, usd_i(700)),
            (mat, usd_i(0)),
        ]
    );

    // dated_cashflows omits the zero-cash marker and keeps July 5 (+200) and mat (+700).
    let cashflows = provider
        .dated_cashflows(&market, as_of)
        .expect("dated_cashflows");
    assert_eq!(
        cashflows,
        vec![(bal_before_pay_after_pay, usd_i(200)), (mat, usd_i(700))]
    );

    // (e) Exact boundary `as_of == balance_date` (July 1): strictly-before `< as_of` must NOT
    //     double-count the July 1 (-200) movement into the opening balance!
    let on_bal_date = provider
        .cashflow_schedule(&market, bal_before_pay_after_bal)
        .expect("normalize_public at as_of == balance_date");
    on_bal_date
        .validate()
        .expect("as_of == balance_date schedule valid");
    assert_eq!(
        on_bal_date.get_notional().initial,
        usd_i(1000),
        "movement ON as_of must NOT be folded into opening balance (guards < as_of vs <= as_of)"
    );
    let july5_on_bal = on_bal_date
        .get_flows()
        .iter()
        .find(|f| f.get_date() == bal_before_pay_after_pay)
        .expect("July 5 flow preserved");
    assert_eq!(
        july5_on_bal.get_principal_delta(),
        Some(usd_i(-200)),
        "movement ON as_of must keep its -200 principal_delta"
    );

    // (f) `untracked_principal: true` skips balance rebasing while still filtering past flows and clearing amort.
    let untracked_raw = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(issue, None, usd_i(10), CFKind::Fee, 0.0, None)
                .build()
                .expect("past fee"),
            CashFlowParams::new(mat, None, usd_i(50), CFKind::Fee, 0.0, None)
                .build()
                .expect("future fee"),
        ],
        Notional {
            initial: usd_i(1000),
            amort: AmortizationSpec::LinearTo {
                final_notional: usd_i(0),
            },
        },
        DayCount::Thirty360,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("untracked raw");
    let untracked_provider = TestScheduleSource { raw: untracked_raw };
    let untracked_seasoned = untracked_provider
        .cashflow_schedule(&market, as_of)
        .expect("normalize_public untracked");
    assert!(untracked_seasoned.get_meta().untracked_principal);
    assert_eq!(untracked_seasoned.get_notional().initial, usd_i(1000));
    assert_eq!(
        untracked_seasoned.get_notional().amort,
        AmortizationSpec::None
    );
    assert_eq!(untracked_seasoned.get_flows().len(), 1);
    assert_eq!(untracked_seasoned.get_flows()[0].get_date(), mat);
}

#[test]
fn tier1_merge_cashflow_schedules_metadata_precedence_and_sorting() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);

    // Empty merge returns empty default schedule.
    let empty = merge_cashflow_schedules(
        Vec::<CashFlowSchedule>::new(),
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
    )
    .expect("empty merge");
    assert!(empty.get_flows().is_empty());

    let accrual = CashFlowAccrual::new(
        issue,
        mat,
        DayCount::Act360,
        Some(0.04),
        DayCountContextState::default(),
    )
    .expect("accrual");
    let overnight_coupon = OvernightCoupon {
        accrual,
        payment_date: mat,
        currency: Currency::USD,
        spec: FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: "USD-SOFR".into(),
                spread_bp: dec!(100),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::default(),
                reset_frequency: Tenor::quarterly(),
                index_tenor: None,
                reset_lag_days: 0,
                fixing_calendar_id: Some("sofr".into()),
                compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
                overnight_basis: Some(DayCount::Act360),
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        },
    };

    let s1 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(mat, None, usd_i(50), CFKind::Fixed, 1.0, Some(0.05))
                .build()
                .expect("s1 flow"),
        ],
        Notional::par(1000.0, Currency::USD).expect("n1"),
        DayCount::Act360,
        CashFlowMeta {
            representation: CashflowRepresentation::Contractual,
            calendar_ids: vec!["usny".into(), "target2".into()],
            projected_fixings: vec![ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 2),
                value: None,
            }],
            overnight_coupons: vec![overnight_coupon],
            commitment: Some(usd_i(1000)),
            issue_date: Some(issue),
            maturity: Some(mat),
            untracked_principal: false,
        },
    )
    .expect("s1");

    let s2 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(20),
                CFKind::Fee,
                0.5,
                None,
            )
            .build()
            .expect("s2 flow"),
        ],
        Notional::par(1000.0, Currency::USD).expect("n2"),
        DayCount::Act360,
        CashFlowMeta {
            representation: CashflowRepresentation::Projected,
            calendar_ids: vec!["gblo".into(), "usny".into()],
            projected_fixings: vec![ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 2),
                value: Some(0.045),
            }],
            overnight_coupons: vec![],
            commitment: Some(usd_i(2000)), // disagrees with s1 -> None
            issue_date: Some(issue),       // agrees with s1 -> Some(issue)
            maturity: Some(mat),           // agrees with s1 -> Some(mat)
            untracked_principal: true,     // any true -> true
        },
    )
    .expect("s2");

    let merged = merge_cashflow_schedules(
        [s1, s2],
        Notional::par(1000.0, Currency::USD).expect("merged n"),
        DayCount::Act360,
    )
    .expect("merge");

    assert_eq!(merged.get_flows().len(), 2);
    assert_eq!(merged.get_flows()[0].get_date(), d(2025, Month::July, 1));
    assert_eq!(merged.get_flows()[1].get_date(), mat);

    let meta = merged.get_meta();
    assert_eq!(meta.representation, CashflowRepresentation::Projected);
    assert_eq!(meta.calendar_ids, vec!["gblo", "target2", "usny"]);
    assert!(meta.untracked_principal);
    assert_eq!(meta.overnight_coupons.len(), 1);
    assert_eq!(meta.commitment, None);
    assert_eq!(meta.issue_date, Some(issue));
    assert_eq!(meta.maturity, Some(mat));
    // Normalized fixings collapsed (None, Some(0.045)) -> single Some(0.045).
    assert_eq!(meta.projected_fixings.len(), 1);
    assert_eq!(meta.projected_fixings[0].value, Some(0.045));

    // Verify complete CashflowRepresentation precedence lattice (all 6 unordered pairs):
    // Projected > Placeholder > Contractual > NoResidual, plus Some(x) vs None -> None!
    let mk_rep_meta = |rep: CashflowRepresentation,
                       issue_d: Option<finstack_quant_core::dates::Date>,
                       mat_d: Option<finstack_quant_core::dates::Date>| {
        CashFlowSchedule::from_flows(
            vec![],
            Notional::par(0.0, Currency::USD).expect("n"),
            DayCount::Act360,
            CashFlowMeta {
                representation: rep,
                issue_date: issue_d,
                maturity: mat_d,
                ..Default::default()
            },
        )
        .expect("rep sched")
    };
    let lattice_pairs = [
        (
            CashflowRepresentation::Projected,
            CashflowRepresentation::Placeholder,
            CashflowRepresentation::Projected,
        ),
        (
            CashflowRepresentation::Projected,
            CashflowRepresentation::Contractual,
            CashflowRepresentation::Projected,
        ),
        (
            CashflowRepresentation::Projected,
            CashflowRepresentation::NoResidual,
            CashflowRepresentation::Projected,
        ),
        (
            CashflowRepresentation::Placeholder,
            CashflowRepresentation::Contractual,
            CashflowRepresentation::Placeholder,
        ),
        (
            CashflowRepresentation::Placeholder,
            CashflowRepresentation::NoResidual,
            CashflowRepresentation::Placeholder,
        ),
        (
            CashflowRepresentation::Contractual,
            CashflowRepresentation::NoResidual,
            CashflowRepresentation::Contractual,
        ),
    ];
    for (a, b, expected) in lattice_pairs {
        let fwd = merge_cashflow_schedules(
            [
                mk_rep_meta(a, Some(issue), Some(mat)),
                mk_rep_meta(b, None, Some(mat)),
            ],
            Notional::par(0.0, Currency::USD).expect("n"),
            DayCount::Act360,
        )
        .expect("fwd merge");
        assert_eq!(fwd.get_meta().representation, expected);
        // Some(issue) vs None disagrees -> None; Some(mat) vs Some(mat) agrees -> Some(mat).
        assert_eq!(fwd.get_meta().issue_date, None);
        assert_eq!(fwd.get_meta().maturity, Some(mat));

        let rev = merge_cashflow_schedules(
            [
                mk_rep_meta(b, None, None),
                mk_rep_meta(a, Some(issue), Some(mat)),
            ],
            Notional::par(0.0, Currency::USD).expect("n"),
            DayCount::Act360,
        )
        .expect("rev merge");
        assert_eq!(rev.get_meta().representation, expected);
        assert_eq!(rev.get_meta().issue_date, None);
        assert_eq!(rev.get_meta().maturity, None);
    }
}

#[test]
fn tier1_schedule_table_roundtrip_to_table_and_from_rows() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2026, Month::January, 15);
    let market = flat_forward_market("USD-SOFR-3M", issue, 0.04, DayCount::Act360);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, mat)
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(0),
        })
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: dec!(100),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: Default::default(),
                reset_frequency: Tenor::quarterly(),
                index_tenor: Some(Tenor::quarterly()),
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: None,
                overnight_basis: None,
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        });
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
    let rebuilt = CashFlowSchedule::from_rows(
        &rows,
        orig.get_notional().clone(),
        orig.get_day_count(),
        orig.get_meta().clone(),
    )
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
            forward_curve_id: CurveId::new("USD-FLOAT"),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::annual(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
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
                date: mid,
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
                split: CouponType::Split {
                    cash_fraction: dec!(0.5),
                    pik_fraction: dec!(0.5),
                },
            }]
        } else {
            vec![PaymentProgramSpec::Program {
                steps: vec![
                    PaymentStepSpec {
                        date: issue,
                        split: CouponType::Cash,
                    },
                    PaymentStepSpec {
                        date: mid,
                        split: CouponType::Pik,
                    },
                ],
            }]
        };
        let spec = CashflowScheduleBuildSpec {
            notional: Notional::par(10_000.0, Currency::USD).expect("par"),
            issue_date: issue,
            maturity: mat,
            coupon_program,
            payment_program,
            fees: vec![FeeSpec::Fixed {
                date: issue,
                amount: usd_i(50),
            }],
            principal_events: vec![PrincipalEventSpec {
                date: mid,
                payment_date: mid,
                delta: usd_i(-1000),
                settlement_cash: None,
                kind: CFKind::PrePayment,
                cap_to_outstanding: false,
                application_order: Some(PrepaymentApplicationOrder::InverseOrder),
            }],
            principal_exchange: PrincipalExchange::InitialAndFinal,
            prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
            as_of: None,
        };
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
    let spec_with_as_of = CashflowScheduleBuildSpec {
        notional: Notional::par(10_000.0, Currency::USD).expect("par"),
        issue_date: issue,
        maturity: mid,
        coupon_program: vec![CouponLegSpec::Floating { spec: float_spec }],
        payment_program: vec![],
        fees: vec![],
        principal_events: vec![],
        principal_exchange: PrincipalExchange::InitialAndFinal,
        prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
        as_of: Some(d(2024, Month::December, 31)),
    };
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

    // Without notional_hint -> untracked, representative notional 0 in first flow's currency (EUR).
    let untracked = schedule_from_dated_flows(
        vec![f2, f1],
        CFKind::Fixed,
        DayCount::Act365F,
        ScheduleBuildOpts::default(),
    )
    .expect("schedule_from_dated_flows untracked");
    assert!(untracked.get_meta().untracked_principal);
    assert_eq!(untracked.get_notional().initial, Money::zero(Currency::EUR));
    assert_eq!(untracked.dated_flows().expect("dated"), vec![f1, f2]);

    // With notional_hint -> tracked schedule with EUR notional.
    let tracked = schedule_from_dated_flows(
        vec![f1, f2],
        CFKind::Fee,
        DayCount::Act360,
        ScheduleBuildOpts {
            notional_hint: Some(money_dec(dec!(1000), Currency::EUR)),
            meta: CashFlowMeta::default(),
        },
    )
    .expect("schedule_from_dated_flows tracked");
    assert!(!tracked.get_meta().untracked_principal);
    assert_eq!(
        tracked.get_notional().initial,
        money_dec(dec!(1000), Currency::EUR)
    );

    // schedule_from_classified_flows preserves mixed CFKinds and canonical ordering.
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
    let classified = schedule_from_classified_flows(
        vec![c2, c1],
        DayCount::Act365F,
        ScheduleBuildOpts::default(),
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
