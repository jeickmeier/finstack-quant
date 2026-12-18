use super::merge::*;
use super::ordering::*;
use super::types::*;
use crate::builder::Notional;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use time::Month;

fn flow_params(date: Date, amount: f64, kind: CFKind) -> CashFlowParams {
    let cash = Money::new(amount, Currency::USD).expect("valid money fixture");
    CashFlowParams::new(date, None, cash, kind, 0.0, None)
}

fn principal_flow(date: Date, amount: f64, kind: CFKind, delta: f64) -> CashFlow {
    flow_params(date, amount, kind)
        .with_principal(
            Money::new(delta, Currency::USD).expect("signed principal"),
            date,
        )
        .build()
        .expect("principal row")
}

fn flow(date: Date, amount: f64, kind: CFKind) -> CashFlow {
    flow_params(date, amount, kind)
        .build()
        .expect("valid cashflow")
}

#[test]
fn retained_bytes_includes_reserved_rows_and_nested_fixing_storage() {
    let date = Date::from_calendar_date(2026, Month::August, 1).unwrap();
    let mut schedule = CashFlowSchedule::from_flows(
        vec![flow(date, 5.0, CFKind::Fixed)],
        Notional::par(100.0, Currency::USD).unwrap(),
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .unwrap();
    schedule.flows.reserve_exact(127);
    let mut series_id = String::with_capacity(512);
    series_id.push_str("FIXING:USD-SOFR");
    schedule
        .meta
        .projected_fixings
        .push(crate::fixings::ProjectedFixing {
            series_id,
            date,
            value: Some(0.03),
        });
    let fixings = &schedule.meta.projected_fixings;
    let bytes = size_of::<CashFlowSchedule>()
        + schedule.flows.capacity() * size_of::<CashFlow>()
        + fixings.capacity() * size_of::<crate::fixings::ProjectedFixing>()
        + fixings[0].series_id.capacity();
    assert_eq!(schedule.retained_bytes(), bytes);
    assert!(schedule.retained_bytes() > schedule.clone().retained_bytes());
}

#[test]
fn retained_bytes_counts_shared_parent_and_nominal_date_capacity() {
    use finstack_quant_core::dates::{DayCountContextState, Tenor};
    let day = |month| Date::from_calendar_date(2026, month, 15).unwrap();
    let (start, middle, end) = (day(Month::January), day(Month::April), day(Month::July));
    let mut dates = Vec::with_capacity(128);
    dates.extend([start, middle, end]);
    let capacity = dates.capacity();
    let context = |period| {
        DayCountContextState::new(
            Some("usny".to_owned()),
            Some(Tenor::quarterly()),
            None,
            period,
            None,
        )
        .unwrap()
    };
    let parent = CashFlowAccrual::from_nominal_dates(
        start,
        end,
        DayCount::ActActIsma,
        None,
        context(None),
        dates,
    )
    .unwrap();
    let component = CashFlowAccrual::new(
        start,
        middle,
        DayCount::ActActIsma,
        None,
        context(Some((start, middle))),
    )
    .unwrap()
    .with_coupon_period(&parent)
    .unwrap();
    let expected = 2 * (size_of::<CashFlowAccrual>() + "usny".len())
        + 4 * size_of::<usize>()
        + size_of::<Vec<Date>>()
        + capacity * size_of::<Date>();
    assert_eq!(component.retained_bytes(), expected);
}

#[test]
fn outstanding_on_reads_last_event_on_or_before_date_without_clamping() {
    let day = |d: u8| Date::from_calendar_date(2025, Month::January, d).expect("valid date");
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("valid money");
    let path = vec![(day(10), usd(60.0)), (day(20), usd(-5.0))];

    assert_eq!(outstanding_on(&path, day(5), 100.0), 100.0);
    assert_eq!(outstanding_on(&path, day(10), 100.0), 60.0);
    assert_eq!(outstanding_on(&path, day(15), 100.0), 60.0);
    assert_eq!(outstanding_on(&path, day(20), 100.0), -5.0);
    assert_eq!(outstanding_on(&[], day(20), 100.0), 100.0);
}

fn assert_every_row_order_is_canonical(rows: Vec<CashFlow>) {
    fn canonical_json(rows: &[CashFlow]) -> String {
        let schedule = CashFlowSchedule::from_flows(
            rows.to_vec(),
            Notional::par(1_000.0, Currency::USD).expect("notional"),
            DayCount::Act360,
            CashFlowMeta::default(),
        )
        .expect("valid schedule fixture");
        serde_json::to_string(schedule.get_flows()).expect("serializable rows")
    }
    fn visit(rows: &mut [CashFlow], index: usize, expected: &str) {
        if index == rows.len() {
            assert_eq!(canonical_json(rows), expected);
            return;
        }
        for next in index..rows.len() {
            rows.swap(index, next);
            visit(rows, index + 1, expected);
            rows.swap(index, next);
        }
    }
    let expected = canonical_json(&rows);
    visit(&mut rows.clone(), 0, &expected);
    let schedules: Vec<_> = rows
        .into_iter()
        .map(|row| {
            CashFlowSchedule::from_flows(
                vec![row],
                Notional::par(1_000.0, Currency::USD).expect("notional"),
                DayCount::Act360,
                CashFlowMeta::default(),
            )
            .expect("valid schedule fixture")
        })
        .collect();
    for order in [schedules.clone(), schedules.into_iter().rev().collect()] {
        let merged = merge_cashflow_schedules(
            order,
            Notional::par(1_000.0, Currency::USD).expect("notional"),
            DayCount::Act360,
        )
        .expect("valid schedule fixture");
        assert_eq!(
            serde_json::to_string(merged.get_flows()).expect("serializable merge"),
            expected
        );
    }
}

#[test]
fn canonical_order_distinguishes_kinds_with_shared_economic_ranks() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("date");
    for (first, second) in [
        (
            flow(date, 1.0, CFKind::Fixed),
            flow(date, 1.0, CFKind::Floating),
        ),
        (
            flow(date, 1.0, CFKind::Fee),
            flow(date, 1.0, CFKind::CommitmentFee),
        ),
        (
            flow(date, 1.0, CFKind::Recovery),
            flow(date, 1.0, CFKind::AccruedOnDefault),
        ),
        (
            principal_flow(date, 1.0, CFKind::Notional, -1.0),
            principal_flow(date, 1.0, CFKind::RevolvingDraw, -1.0),
        ),
        (
            flow(date, 1.0, CFKind::InitialMarginPost),
            flow(date, 1.0, CFKind::MarginInterest),
        ),
    ] {
        assert_eq!(kind_rank(first.get_kind()), kind_rank(second.get_kind()));
        assert_every_row_order_is_canonical(vec![first, second]);
    }
}

#[test]
fn canonical_order_preserves_exact_decimal_values_and_representation() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("date");
    let money = |value| Money::from_decimal_str(value, Currency::USD).expect("exact money");
    let low = money("1.000000000000000001");
    let high = money("1.000000000000000002");
    assert_eq!(low.amount(), high.amount(), "fixture must collide as f64");
    let with_amount = |amount| {
        CashFlowParams {
            amount,
            ..flow_params(date, 1.0, CFKind::Fixed)
        }
        .build()
        .expect("valid cashflow")
    };
    assert_eq!(
        compare_flows(&with_amount(low), &with_amount(high)),
        std::cmp::Ordering::Less
    );
    assert_every_row_order_is_canonical(vec![
        with_amount(high),
        with_amount(low),
        with_amount(money("1.0")),
        with_amount(money("1.00")),
    ]);
    let with_delta = |value| {
        flow_params(date, 1.0, CFKind::Notional)
            .with_principal(value, date)
            .build()
            .expect("valid cashflow")
    };
    assert_eq!(
        compare_flows(&with_delta(low), &with_delta(high)),
        std::cmp::Ordering::Less
    );
    assert_every_row_order_is_canonical(vec![
        with_delta(high),
        with_delta(low),
        with_delta(money("1.0")),
        with_delta(money("1.00")),
    ]);
}

#[test]
fn canonical_order_distinguishes_enclosing_coupons_on_same_component() {
    use time::macros::date;

    let accrual = |end| {
        CashFlowAccrual::new(
            date!(2025 - 01 - 15),
            end,
            DayCount::Act360,
            None,
            Default::default(),
        )
        .expect("valid period")
    };
    let component = accrual(date!(2025 - 02 - 15));
    let row = |parent_end| {
        flow_params(date!(2025 - 07 - 15), 1.0, CFKind::Floating)
            .with_accrual(
                component
                    .clone()
                    .with_coupon_period(&accrual(parent_end))
                    .expect("enclosing coupon"),
            )
            .build()
            .expect("valid component")
    };
    let short = row(date!(2025 - 04 - 15));
    let long = row(date!(2025 - 07 - 15));
    assert_every_row_order_is_canonical(vec![short.clone(), long.clone()]);

    // Exercise the packed-key sort as well as the small schedule and merge paths.
    let mut rows = [vec![long.clone(); 8], vec![short.clone(); 8]].concat();
    sort_flows_canonical(&mut rows);
    assert_eq!(rows, [vec![short; 8], vec![long; 8]].concat());
}

#[test]
fn canonical_order_distinguishes_all_day_count_metadata() {
    let start = Date::from_calendar_date(2025, Month::March, 15).expect("start");
    let end = Date::from_calendar_date(2025, Month::June, 15).expect("end");
    let conventions = [
        DayCount::OneOne,
        DayCount::Act360,
        DayCount::Act365F,
        DayCount::Act365L,
        DayCount::Thirty360,
        DayCount::ThirtyE360,
        DayCount::ThirtyE360Isda,
        DayCount::Thirty360It,
        DayCount::Nl365,
        DayCount::ActAct,
        DayCount::ActActIsma,
        DayCount::ActActAfb,
        DayCount::Bus252,
    ];
    let with_day_count = |day_count| {
        flow_params(end, 1.0, CFKind::Fixed)
            .with_accrual(
                CashFlowAccrual::new(
                    start,
                    end,
                    day_count,
                    None,
                    finstack_quant_core::dates::DayCountContextState::new(
                        Some("weekends_only".into()),
                        Some(finstack_quant_core::dates::Tenor::quarterly()),
                        None,
                        Some((start, end)),
                        Some(false),
                    )
                    .expect("valid context"),
                )
                .expect("valid accrual"),
            )
            .build()
            .expect("valid cashflow")
    };
    for (index, first) in conventions.iter().enumerate() {
        for second in &conventions[index + 1..] {
            assert_every_row_order_is_canonical(vec![
                with_day_count(*first),
                with_day_count(*second),
            ]);
        }
    }
}

#[test]
fn invalid_rows_never_become_schedule_flows() {
    // Record CORE-CONVENTIONS-015 #10: rows validate at construction.
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("date");
    let negative_accrual = CashFlowParams {
        accrual_factor: -1.0,
        ..flow_params(date, 10.0, CFKind::Fixed)
    };
    let late_reset = CashFlowParams {
        reset_date: Some(time::macros::date!(2025 - 06 - 16)),
        ..flow_params(date, 10.0, CFKind::Fixed)
    };
    let mismatched_currency = flow_params(date, -98.0, CFKind::Notional)
        .with_principal(Money::from((100_i64, Currency::EUR)), date);
    for bad in [negative_accrual, late_reset, mismatched_currency] {
        assert!(bad.build().is_err());
    }
    let notional = Notional::par(1_000.0, Currency::USD).expect("notional");
    let ok = CashFlowSchedule::from_flows(
        vec![flow(date, 1.0, CFKind::Fixed)],
        notional,
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");
    assert_eq!(ok.get_flows().len(), 1);
}

#[test]
fn public_normalization_preserves_funding_and_pik_balances() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("issue");
    let pik = time::macros::date!(2025 - 04 - 01);
    let maturity = time::macros::date!(2025 - 07 - 01);
    let schedule = CashFlowSchedule::from_flows(
        vec![
            flow_params(issue, -98.0, CFKind::Notional)
                .with_principal(Money::from((100_i64, Currency::USD)), issue)
                .build()
                .expect("valid cashflow"),
            flow_params(pik, 0.0, CFKind::Pik)
                .with_principal(Money::from((5_i64, Currency::USD)), pik)
                .build()
                .expect("valid cashflow"),
            principal_flow(maturity, 105.0, CFKind::Notional, -105.0),
        ],
        Notional::par(0.0, Currency::USD).expect("notional"),
        DayCount::Act360,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture")
    .normalize_public(time::macros::date!(2025 - 02 - 01))
    .expect("normalize");
    schedule.validate().expect("preserved principal");
    assert_eq!(schedule.notional.initial.amount(), 100.0);
    assert_eq!(schedule.flows[0].get_kind(), CFKind::Pik);
    assert_eq!(schedule.flows[0].get_amount().amount(), 0.0);
    assert_eq!(
        schedule.flows[0]
            .get_principal_delta()
            .expect("PIK delta")
            .amount(),
        5.0
    );
    let balances = schedule.outstanding_by_date().expect("balances");
    assert_eq!(balances[0].1.amount(), 105.0);
    assert_eq!(balances[1].1.amount(), 0.0);
}

#[test]
fn normalized_pik_preserves_accrual_but_is_not_settlement_cash() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let as_of = time::macros::date!(2025 - 04 - 01);
    let maturity = time::macros::date!(2025 - 07 - 01);
    let pik = CashFlowParams::new(
        maturity,
        None,
        Money::zero(Currency::USD),
        CFKind::Pik,
        0.5,
        Some(0.12),
    )
    .with_principal(Money::from((6_i64, Currency::USD)), maturity)
    .with_accrual(
        CashFlowAccrual::new(
            issue,
            maturity,
            DayCount::Thirty360,
            None,
            finstack_quant_core::dates::DayCountContextState::new(
                None,
                None,
                None,
                None,
                Some(true),
            )
            .expect("valid context"),
        )
        .expect("valid accrual"),
    )
    .build()
    .expect("valid cashflow");
    let raw = CashFlowSchedule::from_flows(
        vec![
            pik,
            principal_flow(maturity, 106.0, CFKind::Notional, -106.0),
        ],
        Notional::par(100.0, Currency::USD).expect("notional"),
        DayCount::Thirty360,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");
    let normalized = raw.clone().normalize_public(as_of).expect("normalize");
    let wire = serde_json::to_string(&normalized).expect("serialize schedule");
    let normalized: CashFlowSchedule = serde_json::from_str(&wire).expect("roundtrip");
    for schedule in [&raw, &normalized] {
        schedule.validate().expect("valid PIK state");
        assert_eq!(
            crate::accrual::accrued_interest_amount(
                schedule,
                as_of,
                &crate::accrual::AccrualConfig::default()
            )
            .expect("default cash-only accrued")
            .amount(),
            0.0
        );
        assert_eq!(
            schedule.dated_flows().expect("settlements"),
            vec![(maturity, Money::from((106_i64, Currency::USD)))]
        );
    }
}

#[test]
fn normalized_amortizing_schedule_keeps_only_resolved_remaining_principal() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let first = time::macros::date!(2025 - 04 - 01);
    let second = time::macros::date!(2025 - 05 - 01);
    let as_of = time::macros::date!(2025 - 06 - 01);
    let maturity = time::macros::date!(2025 - 07 - 01);
    for (amort, remaining) in [
        (
            crate::builder::AmortizationSpec::CustomPrincipal {
                items: vec![
                    (first, Money::from((40_i64, Currency::USD))),
                    (maturity, Money::from((60_i64, Currency::USD))),
                ],
            },
            60_i64,
        ),
        (
            crate::builder::AmortizationSpec::StepRemaining {
                schedule: vec![
                    (first, Money::from((60_i64, Currency::USD))),
                    (second, Money::from((30_i64, Currency::USD))),
                    (maturity, Money::from((0_i64, Currency::USD))),
                ],
            },
            30_i64,
        ),
    ] {
        let raw = CashFlowSchedule::builder()
            .principal(Money::from((100_i64, Currency::USD)), issue, maturity)
            .amortization(amort)
            .build(None)
            .expect("build amortizing schedule");
        raw.validate().expect("valid original recipe");
        let normalized = raw.normalize_public(as_of).expect("normalize");
        normalized.validate().expect("valid remaining state");
        assert_eq!(
            normalized.notional.initial,
            Money::from((remaining, Currency::USD))
        );
        assert!(matches!(
            normalized.notional.amort,
            crate::builder::AmortizationSpec::None
        ));
        assert_eq!(
            normalized.dated_flows().expect("remaining principal"),
            vec![(maturity, Money::from((remaining, Currency::USD)))]
        );
    }
}

#[test]
fn from_flows_sorts_by_date_then_kind_rank() {
    let date = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            flow(date, 10.0, CFKind::Recovery),
            principal_flow(date, 12.0, CFKind::Amortization, -12.0),
            principal_flow(date, 8.0, CFKind::PrePayment, -8.0),
            flow(date, 5.0, CFKind::Fixed),
        ],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");

    assert_eq!(schedule.flows[0].get_kind(), CFKind::Fixed);
    assert_eq!(schedule.flows[1].get_kind(), CFKind::Amortization);
    assert_eq!(schedule.flows[2].get_kind(), CFKind::PrePayment);
    assert_eq!(schedule.flows[3].get_kind(), CFKind::Recovery);
}

#[test]
fn admission_nets_same_day_events_before_testing_representable_closing_stock() {
    let date = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let amount = Money::from_decimal(rust_decimal::Decimal::MAX, Currency::USD);
    let deltas = [
        amount,
        Money::from_decimal(rust_decimal::Decimal::MIN, Currency::USD),
    ];
    let flows = deltas
        .into_iter()
        .map(|delta| {
            CashFlowParams::new(
                date,
                None,
                Money::zero(Currency::USD),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal(delta, date)
            .build()
            .expect("principal movement")
        })
        .collect();
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Notional {
            initial: amount,
            amort: crate::builder::AmortizationSpec::None,
        },
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .expect("representable net closing stock");
    assert_eq!(
        schedule
            .outstanding_by_date()
            .expect("same-day net closing"),
        vec![(date, amount)]
    );
}

#[test]
fn row_balances_keep_exact_closing_stock_after_unrepresentable_intraday_movements() {
    let date = time::macros::date!(2025 - 01 - 15);
    let next = time::macros::date!(2025 - 01 - 16);
    let fee_date = time::macros::date!(2025 - 01 - 17);
    let max = Money::from_decimal(rust_decimal::Decimal::MAX, Currency::USD);
    let zero = Money::zero(Currency::USD);
    let moves = [
        (date, max),
        (
            next,
            Money::from_decimal(rust_decimal::Decimal::MIN, Currency::USD),
        ),
    ];
    let mut flows: Vec<_> = moves
        .into_iter()
        .map(|(payment, delta)| {
            CashFlowParams::new(payment, None, zero, CFKind::Notional, 0.0, None)
                .with_principal(delta, date)
                .build()
                .unwrap()
        })
        .collect();
    flows.push(flow(date, 1.0, CFKind::Fee));
    flows.push(flow(fee_date, 1.0, CFKind::Fee));
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Notional {
            initial: max,
            amort: crate::builder::AmortizationSpec::None,
        },
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .unwrap();
    assert_eq!(schedule.outstanding_by_date().unwrap(), [(date, max)]);
    assert_eq!(
        schedule.balances_by_flow().unwrap(),
        [None, None, None, Some((max, max))]
    );
}

#[test]
fn subcent_principal_remains_visible_on_fee_rows() {
    let date = time::macros::date!(2025 - 01 - 15);
    let initial = Money::from((100_i64, Currency::USD));
    let residual = Money::from_decimal(rust_decimal_macros::dec!(0.001), Currency::USD);
    let repayment = Money::from_decimal(rust_decimal_macros::dec!(99.999), Currency::USD);
    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(date, None, repayment, CFKind::Amortization, 0.0, None)
                .with_principal(
                    Money::from_decimal(rust_decimal_macros::dec!(-99.999), Currency::USD),
                    date,
                )
                .build()
                .unwrap(),
            flow(time::macros::date!(2025 - 01 - 16), 1.0, CFKind::Fee),
        ],
        Notional {
            initial,
            amort: crate::builder::AmortizationSpec::None,
        },
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .unwrap();
    assert_eq!(
        schedule.balances_by_flow().unwrap(),
        [Some((initial, residual)), Some((residual, residual))]
    );
}

#[test]
fn constructor_and_wire_reject_over_amortization() {
    let date = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let foreign = Money::from((10_i64, Currency::EUR));
    let placeholder = Money::zero(Currency::EUR);
    let rows = vec![
        principal_flow(date, 150.0, CFKind::Amortization, -150.0),
        CashFlowParams::new(date, None, foreign, CFKind::Fee, 0.0, None)
            .build()
            .expect("foreign fee"),
        CashFlowParams::new(date, None, placeholder, CFKind::Notional, 0.0, None)
            .with_principal(placeholder, date)
            .build()
            .expect("zero foreign principal"),
    ];
    let notional = Notional::par(100.0, Currency::USD).expect("valid notional");
    let wire = serde_json::json!({
        "flows": rows, "notional": notional, "day_count": DayCount::Act365F, "meta": CashFlowMeta::default()
    });
    assert!(
        CashFlowSchedule::from_flows(rows, notional, DayCount::Act365F, CashFlowMeta::default())
            .is_err()
    );
    assert!(serde_json::from_value::<CashFlowSchedule>(wire).is_err());
}

#[test]
fn failed_row_mutations_preserve_the_admitted_principal_path() {
    let start = time::macros::date!(2025 - 01 - 15);
    let end = time::macros::date!(2025 - 04 - 15);
    let mut schedule = CashFlowSchedule::from_flows(
        vec![
            principal_flow(start, -100.0, CFKind::Notional, 100.0),
            principal_flow(end, 100.0, CFKind::Amortization, -100.0),
        ],
        Notional::par(0.0, Currency::USD).expect("notional"),
        DayCount::Act360,
        CashFlowMeta::default(),
    )
    .expect("funded redemption");
    let admitted = schedule.get_flows().to_vec();
    assert!(
        schedule
            .retain_flows(|row| row.get_date() != start)
            .is_err()
    );
    assert!(
        schedule
            .push_flow(principal_flow(end, 1.0, CFKind::Amortization, -1.0))
            .is_err()
    );
    assert!(
        schedule
            .update_flows(|row| {
                if row.date == end {
                    row.principal_delta = Some(Money::from((-101_i64, Currency::USD)));
                }
                Ok(())
            })
            .is_err()
    );
    assert_eq!(schedule.get_flows(), admitted);
}

#[test]
fn merge_cashflow_schedules_merges_meta_and_resorts() {
    let d1 = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let d2 = Date::from_calendar_date(2025, Month::February, 15).expect("valid date");
    let left = CashFlowSchedule::from_flows(
        vec![
            flow_params(d2, 4.0, CFKind::Recovery)
                .with_accrual(
                    CashFlowAccrual::new(
                        d1,
                        d2,
                        DayCount::Thirty360,
                        None,
                        finstack_quant_core::dates::DayCountContextState::new(
                            None,
                            None,
                            None,
                            None,
                            Some(false),
                        )
                        .expect("valid context"),
                    )
                    .expect("valid accrual"),
                )
                .build()
                .expect("valid cashflow"),
        ],
        Notional::par(50.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            overnight_coupons: Vec::new(),
            untracked_principal: false,
            projected_fixings: Vec::new(),
            representation: CashflowRepresentation::Projected,
            calendar_ids: vec!["nyc".to_string()],
            commitment: None,
            issue_date: Some(d1),
            maturity: None,
        },
    )
    .expect("valid schedule fixture");
    let right = CashFlowSchedule::from_flows(
        vec![
            flow_params(d1, 10.0, CFKind::Amortization)
                .with_principal(Money::from((-10_i64, Currency::USD)), d1)
                .with_accrual(
                    CashFlowAccrual::new(
                        d1,
                        d2,
                        DayCount::Act360,
                        None,
                        finstack_quant_core::dates::DayCountContextState::new(
                            None,
                            None,
                            None,
                            None,
                            Some(false),
                        )
                        .expect("valid context"),
                    )
                    .expect("valid accrual"),
                )
                .build()
                .expect("valid cashflow"),
        ],
        Notional::par(50.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            overnight_coupons: Vec::new(),
            untracked_principal: false,
            projected_fixings: Vec::new(),
            representation: CashflowRepresentation::Projected,
            calendar_ids: vec!["lon".to_string(), "nyc".to_string()],
            commitment: None,
            issue_date: Some(d1),
            maturity: None,
        },
    )
    .expect("valid schedule fixture");

    let merged = merge_cashflow_schedules(
        vec![left, right],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
    )
    .expect("valid schedule fixture");

    assert_eq!(merged.flows.len(), 2);
    assert_eq!(merged.flows[0].get_date(), d1);
    assert_eq!(
        merged.meta.representation,
        CashflowRepresentation::Projected
    );
    assert_eq!(
        merged.meta.calendar_ids,
        vec!["lon".to_string(), "nyc".to_string()]
    );
    assert_eq!(merged.meta.issue_date, Some(d1));
    assert_eq!(
        merged.flows[0]
            .get_accrual()
            .as_ref()
            .map(|accrual| accrual.get_day_count()),
        Some(DayCount::Act360)
    );
    assert_eq!(
        merged.flows[1]
            .get_accrual()
            .as_ref()
            .map(|accrual| accrual.get_day_count()),
        Some(DayCount::Thirty360)
    );
}

#[test]
fn merge_cashflow_schedules_preserves_mixed_currency_rows() {
    let date = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let usd = CashFlowSchedule::from_flows(
        vec![principal_flow(date, 100.0, CFKind::Notional, -100.0)],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");
    let eur = CashFlowSchedule::from_flows(
        vec![{
            let cash = Money::from((-90_i64, Currency::EUR));
            CashFlowParams::new(date, None, cash, CFKind::Notional, 0.0, None)
                .with_principal(Money::from((90_i64, Currency::EUR)), date)
                .build()
                .expect("valid cashflow")
        }],
        Notional::par(90.0, Currency::EUR).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    let merged = merge_cashflow_schedules(
        [usd, eur],
        Notional::par(0.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
    )
    .expect("valid schedule fixture");

    assert_eq!(merged.flows.len(), 2);
    assert!(
        merged
            .flows
            .iter()
            .any(|flow| flow.get_amount().currency() == Currency::USD)
    );
    assert!(
        merged
            .flows
            .iter()
            .any(|flow| flow.get_amount().currency() == Currency::EUR)
    );
}

#[test]
fn merge_cashflow_schedules_marks_mixed_projection_as_projected() {
    let date = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let contractual = CashFlowSchedule::from_flows(
        vec![flow(date, 100.0, CFKind::Fixed)],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");
    let projected = CashFlowSchedule::from_flows(
        vec![flow(date, 1.0, CFKind::Floating)],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            representation: CashflowRepresentation::Projected,
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    let merged = merge_cashflow_schedules(
        [contractual, projected],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
    )
    .expect("valid schedule fixture");

    assert_eq!(
        merged.meta.representation,
        CashflowRepresentation::Projected
    );
}

#[test]
fn validation_counts_delayed_funding_before_amortization() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let repayment = Date::from_calendar_date(2025, Month::July, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            principal_flow(issue, -100.0, CFKind::Notional, 100.0),
            principal_flow(repayment, 30.0, CFKind::Amortization, -30.0),
        ],
        Notional::par(0.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    schedule
        .validate()
        .expect("future funding should support later amortization");
}

#[test]
fn retired_accrual_sidecars_are_rejected() {
    let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![flow(end, 12.5, CFKind::Fixed)],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");
    let mut retired = serde_json::to_value(&schedule).expect("serialize schedule");
    let meta = retired["meta"].as_object_mut().expect("meta object");
    meta.insert(
        "accrual_periods".to_string(),
        serde_json::to_value(vec![Some((end, end))]).expect("periods"),
    );

    let error = serde_json::from_value::<CashFlowSchedule>(retired)
        .expect_err("retired schedule sidecars must fail");
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn deserialization_routes_unsorted_flows_through_canonical_constructor() {
    let early = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let late = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            flow(early, 1.0, CFKind::Fixed),
            flow(late, 2.0, CFKind::Fixed),
        ],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");
    let mut wire = serde_json::to_value(schedule).expect("serialize schedule");
    wire["flows"].as_array_mut().expect("flows array").reverse();

    let decoded: CashFlowSchedule = serde_json::from_value(wire).expect("canonical schedule");
    assert_eq!(decoded.dates(), vec![early, late]);
}

#[test]
fn filtering_and_sorting_keep_owned_accrual_metadata() {
    let d1 = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let d2 = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
    let accrual = CashFlowAccrual::new(
        d1,
        d2,
        DayCount::Act360,
        Some(0.031),
        finstack_quant_core::dates::DayCountContextState::new(None, None, None, None, Some(false))
            .expect("valid context"),
    )
    .expect("valid accrual");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            flow_params(d2, 12.5, CFKind::Fixed)
                .with_accrual(accrual.clone())
                .build()
                .expect("valid cashflow"),
            principal_flow(d1, 100.0, CFKind::Notional, -100.0),
        ],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture")
    .normalize_public(d2)
    .expect("valid balance replay");

    assert_eq!(schedule.flows.len(), 1);
    assert_eq!(schedule.flows[0].get_accrual(), &Some(accrual));
}

fn shifted_principal_schedule(payment: Date, economic: Date) -> CashFlowSchedule {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    CashFlowSchedule::from_flows(
        vec![
            flow_params(issue, -100.0, CFKind::Notional)
                .with_principal(Money::zero(Currency::USD), issue)
                .build()
                .expect("valid cashflow"),
            flow_params(payment, 50.0, CFKind::Amortization)
                .with_principal(Money::from((-50_i64, Currency::USD)), economic)
                .build()
                .expect("valid cashflow"),
            principal_flow(maturity, 50.0, CFKind::Notional, -50.0),
        ],
        Notional::par(100.0, Currency::USD).expect("notional"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture")
}

#[test]
fn normalization_includes_economic_repayment_before_pending_cash() {
    let economic = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let as_of = Date::from_calendar_date(2025, Month::July, 2).expect("date");
    let payment = Date::from_calendar_date(2025, Month::July, 3).expect("date");
    let schedule = shifted_principal_schedule(payment, economic)
        .normalize_public(as_of)
        .expect("normalize");
    schedule.validate().expect("valid normalized state");
    assert_eq!(schedule.get_notional().initial.amount(), 50.0);
    assert_eq!(schedule.get_flows()[0].get_amount().amount(), 50.0);
    assert_eq!(
        schedule.get_flows()[0]
            .get_principal_delta()
            .map(|delta| delta.amount()),
        Some(0.0)
    );
    assert_eq!(
        schedule
            .outstanding_by_date()
            .expect("balances")
            .last()
            .map(|(_, balance)| balance.amount()),
        Some(0.0)
    );

    let wire = serde_json::to_value(&schedule).expect("serialize");
    let again = schedule
        .clone()
        .normalize_public(as_of)
        .expect("normalize again");
    assert_eq!(serde_json::to_value(again).expect("serialize"), wire);
    let after_cash = schedule
        .normalize_public(time::macros::date!(2025 - 07 - 04))
        .expect("normalize after cash");
    assert_eq!(after_cash.get_notional().initial.amount(), 50.0);
    after_cash.validate().expect("valid after settlement");
}

#[test]
fn normalization_preserves_future_principal_after_cash_has_settled() {
    let payment = Date::from_calendar_date(2025, Month::June, 30).expect("date");
    let as_of = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let economic = Date::from_calendar_date(2025, Month::July, 2).expect("date");
    let schedule = shifted_principal_schedule(payment, economic)
        .normalize_public(as_of)
        .expect("normalize");
    schedule.validate().expect("valid normalized state");
    assert_eq!(schedule.get_notional().initial.amount(), 100.0);
    let movement = &schedule.get_flows()[0];
    assert_eq!(movement.get_date(), economic);
    assert_eq!(movement.get_amount().amount(), 0.0);
    assert_eq!(
        movement.get_principal_delta().map(|delta| delta.amount()),
        Some(-50.0)
    );
    let balances = schedule
        .outstanding_at_dates(&[as_of, economic])
        .expect("balances");
    assert_eq!(
        balances
            .iter()
            .map(|balance| balance.amount())
            .collect::<Vec<_>>(),
        vec![100.0, 50.0]
    );
    let after_economic = schedule
        .normalize_public(time::macros::date!(2025 - 07 - 03))
        .expect("normalize after principal");
    assert_eq!(after_economic.get_notional().initial.amount(), 50.0);
    after_economic
        .validate()
        .expect("valid after principal movement");
}

#[test]
fn normalization_keeps_movements_on_the_snapshot_date_out_of_opening_balance() {
    let economic = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let payment = Date::from_calendar_date(2025, Month::July, 3).expect("date");
    let schedule = shifted_principal_schedule(payment, economic)
        .normalize_public(economic)
        .expect("normalize");
    assert_eq!(schedule.get_notional().initial.amount(), 100.0);
    assert_eq!(
        schedule
            .outstanding_at_dates(&[economic])
            .expect("balances")[0]
            .amount(),
        50.0
    );
    schedule.validate().expect("valid snapshot");
}

#[test]
fn bulk_balance_queries_use_economic_dates_and_preserve_query_order() {
    let economic = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let payment = Date::from_calendar_date(2025, Month::July, 3).expect("date");
    let before_issue = Date::from_calendar_date(2024, Month::December, 31).expect("date");
    let before_principal = Date::from_calendar_date(2025, Month::June, 30).expect("date");
    let schedule = shifted_principal_schedule(payment, economic);
    let balances = schedule
        .outstanding_at_dates(&[before_issue, before_principal, economic, economic, payment])
        .expect("balances");
    assert_eq!(
        balances
            .iter()
            .map(|balance| balance.amount())
            .collect::<Vec<_>>(),
        vec![100.0, 100.0, 50.0, 50.0, 50.0]
    );
    assert!(schedule.outstanding_at_dates(&[payment, economic]).is_err());
    assert!(
        schedule
            .outstanding_at_dates(&[])
            .expect("empty query")
            .is_empty()
    );
}

#[test]
fn calendar_year_ladder_rejects_native_amounts_in_different_currencies() {
    let date = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    let usd = flow(date, 100.0, CFKind::Fixed);
    let eur = CashFlowParams {
        amount: Money::from((100_i64, Currency::EUR)),
        ..flow_params(date, 100.0, CFKind::Fixed)
    }
    .build()
    .expect("valid cashflow");
    let schedule = CashFlowSchedule::from_flows(
        vec![usd, eur],
        Notional::par(100.0, Currency::USD).expect("notional"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("valid schedule fixture");
    schedule
        .validate()
        .expect("mixed-currency coupon rows allowed");
    assert!(matches!(
        schedule.calendar_year_ladder(&[90.0, 80.0]),
        Err(finstack_quant_core::Error::CurrencyMismatch { .. })
    ));
}

#[test]
fn normalization_allows_multi_currency_composite_pay_leg_rebase() {
    let start = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let as_of = Date::from_calendar_date(2025, Month::January, 3).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::January, 2).expect("date");

    let notional_row = |date: Date, amount: f64, delta: f64, currency: Currency| {
        let cash = Money::new(amount, currency).expect("money");
        CashFlowParams::new(date, None, cash, CFKind::Notional, 0.0, None)
            .with_principal(Money::new(delta, currency).expect("signed principal"), date)
            .build()
            .expect("valid cashflow")
    };

    let eur_leg = CashFlowSchedule::from_flows(
        vec![
            notional_row(start, -90.0, 90.0, Currency::EUR),
            notional_row(maturity, 90.0, -90.0, Currency::EUR),
        ],
        Notional::par(0.0, Currency::EUR).expect("notional"),
        DayCount::Act360,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");
    let usd_leg = CashFlowSchedule::from_flows(
        vec![
            notional_row(start, 100.0, -100.0, Currency::USD),
            notional_row(maturity, -100.0, 100.0, Currency::USD),
        ],
        Notional::par(0.0, Currency::USD).expect("notional"),
        DayCount::Act360,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    let normalized = merge_cashflow_schedules(
        [eur_leg, usd_leg],
        Notional::par(0.0, Currency::USD).expect("notional"),
        DayCount::Act360,
    )
    .expect("valid schedule fixture")
    .normalize_public(as_of)
    .expect("multi-currency composite pay leg should rebase");

    assert_eq!(normalized.get_notional().initial.currency(), Currency::USD);
    assert_eq!(normalized.get_notional().initial.amount(), 0.0);
    assert_eq!(normalized.get_flows().len(), 2);
    normalized
        .dated_flows()
        .expect("future maturity exchanges remain valid");

    // A single-currency principal schedule with a foreign coupon must still
    // enforce the non-negative rebased balance check.
    let single_principal_with_fx_coupon = CashFlowSchedule::from_flows(
        vec![
            notional_row(start, 100.0, -100.0, Currency::USD),
            CashFlowParams::new(
                maturity,
                None,
                Money::from((5_i64, Currency::EUR)),
                CFKind::Fixed,
                1.0,
                Some(0.05),
            )
            .build()
            .expect("valid coupon"),
        ],
        Notional::par(0.0, Currency::USD).expect("notional"),
        DayCount::Act360,
        CashFlowMeta::default(),
    );
    let err = single_principal_with_fx_coupon
        .expect_err("single-currency negative rebased balance must fail");
    assert!(
        err.to_string()
            .contains("principal repayments exceed outstanding"),
        "unexpected error: {err}"
    );
}
