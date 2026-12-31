use super::merge::*;
use super::ordering::*;
use super::types::*;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use time::Month;
use time::macros::date;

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
    let mut flows = Vec::with_capacity(128);
    flows.push(flow(date, 5.0, CFKind::Fixed));
    let mut meta = CashFlowMeta::new(CashflowRepresentation::Contractual);
    meta.projected_fixings.push(
        crate::fixings::ProjectedFixing::new("USD-SOFR", date, 0.03, date, "USD-OIS").unwrap(),
    );
    let fixings = &meta.projected_fixings;
    let bytes = size_of::<CashFlowSchedule>()
        + flows.capacity() * size_of::<CashFlow>()
        + fixings.capacity() * size_of::<crate::fixings::ProjectedFixing>()
        + fixings[0].index_id().len()
        + fixings[0].source().len();
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(crate::builder::Opening {
            opening_date: date,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD).unwrap(),
            through_date: date,
        }),
        meta,
    )
    .unwrap();
    let compact = schedule.clone();
    assert_eq!(schedule.retained_bytes(), bytes);
    assert!(compact.retained_bytes() < schedule.retained_bytes());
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

fn assert_every_row_order_is_canonical(rows: Vec<CashFlow>) {
    fn canonical_json(rows: &[CashFlow]) -> String {
        let schedule = CashFlowSchedule::from_flows(
            rows.to_vec(),
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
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
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            )
            .expect("valid schedule fixture")
        })
        .collect();
    for order in [schedules.clone(), schedules.into_iter().rev().collect()] {
        let merged = merge_cashflow_schedules(order).expect("valid schedule fixture");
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

    // Repeated rows keep the same order.
    let mut rows = [vec![long.clone(); 8], vec![short.clone(); 8]].concat();
    rows.sort_by(compare_flows);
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
    let notional = None;
    let ok = CashFlowSchedule::from_flows(
        vec![flow(date, 1.0, CFKind::Fixed)],
        notional,
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule fixture");
    assert_eq!(ok.get_flows().len(), 1);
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
        Some(crate::builder::Opening {
            opening_date: date,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: date,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule fixture");

    assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::Fixed);
    assert_eq!(schedule.get_flows()[1].get_kind(), CFKind::Amortization);
    assert_eq!(schedule.get_flows()[2].get_kind(), CFKind::PrePayment);
    assert_eq!(schedule.get_flows()[3].get_kind(), CFKind::Recovery);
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
        Some(Opening {
            opening_date: date,
            through_date: date,
            balance: amount,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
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
    let notional = Some(Opening {
        opening_date: date,
        through_date: date,
        balance: Money::from((100_i64, Currency::USD)),
    });
    let wire = serde_json::json!({
        "flows": rows, "opening": notional, "meta": CashFlowMeta::new(CashflowRepresentation::Contractual)
    });
    assert!(
        CashFlowSchedule::from_flows(
            rows,
            notional,
            CashFlowMeta::new(CashflowRepresentation::Contractual)
        )
        .is_err()
    );
    assert!(serde_json::from_value::<CashFlowSchedule>(wire).is_err());
}

#[test]
fn rebuilding_a_schedule_rejects_rows_that_break_the_principal_path() {
    let start = time::macros::date!(2025 - 01 - 15);
    let end = time::macros::date!(2025 - 04 - 15);
    let funding = principal_flow(start, -100.0, CFKind::Notional, 100.0);
    let redemption = principal_flow(end, 100.0, CFKind::Amortization, -100.0);
    let rebuild = |flows| {
        CashFlowSchedule::from_flows(
            flows,
            Some(crate::builder::Opening {
                opening_date: start,
                balance: finstack_quant_core::money::Money::new(0.0, Currency::USD)
                    .expect("notional"),
                through_date: end,
            }),
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    };
    rebuild(vec![funding.clone(), redemption.clone()]).expect("funded redemption");
    for flows in [
        vec![redemption.clone()],
        vec![
            funding.clone(),
            redemption,
            principal_flow(end, 1.0, CFKind::Amortization, -1.0),
        ],
        vec![
            funding,
            principal_flow(end, 100.0, CFKind::Amortization, -101.0),
        ],
    ] {
        assert!(rebuild(flows).is_err());
    }
}

#[test]
fn retired_accrual_sidecars_are_rejected() {
    let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![flow(end, 12.5, CFKind::Fixed)],
        Some(crate::builder::Opening {
            opening_date: end,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: end,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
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
        Some(crate::builder::Opening {
            opening_date: early,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: late,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule fixture");
    let mut wire = serde_json::to_value(schedule).expect("serialize schedule");
    wire["flows"].as_array_mut().expect("flows array").reverse();

    let decoded: CashFlowSchedule = serde_json::from_value(wire).expect("canonical schedule");
    assert_eq!(decoded.dates(), vec![early, late]);
}

#[test]
fn principal_and_cash_are_independently_dated() {
    let opening = Opening {
        opening_date: date!(2025 - 06 - 01),
        through_date: date!(2025 - 07 - 01),
        balance: Money::from((100_i64, Currency::USD)),
    };
    let movement = date!(2025 - 06 - 30);
    let cutoff = date!(2025 - 06 - 27);
    for payment in [date!(2025 - 06 - 25), date!(2025 - 07 - 05)] {
        let row = flow_params(payment, 102.0, CFKind::Notional)
            .with_principal(Money::from((-100_i64, Currency::USD)), movement)
            .build()
            .unwrap();
        let schedule = CashFlowSchedule::from_flows(
            vec![row],
            Some(opening),
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
        .unwrap();
        assert_eq!(
            schedule.get_settlements(payment, true).unwrap(),
            vec![(payment, Money::from((102_i64, Currency::USD)))]
        );
        assert!(schedule.get_settlements(payment, false).unwrap().is_empty());
        assert_eq!(
            schedule
                .outstanding_at_dates(&[cutoff, movement, movement, opening.through_date])
                .unwrap(),
            vec![
                opening.balance,
                Money::zero(Currency::USD),
                Money::zero(Currency::USD),
                Money::zero(Currency::USD)
            ]
        );
        assert!(
            schedule
                .outstanding_at_dates(&[date!(2025 - 05 - 31)])
                .is_err()
        );
        assert!(
            schedule
                .outstanding_at_dates(&[date!(2025 - 07 - 02)])
                .is_err()
        );
        assert!(schedule.outstanding_at_dates(&[movement, cutoff]).is_err());
        assert_eq!(schedule.get_opening(), Some(&opening));
        assert_eq!(schedule.get_flows()[0].get_date(), payment);
    }
}

#[test]
fn atomic_closes_retain_opening_day_and_later_net_zero_movements() {
    let first = date!(2025 - 06 - 01);
    let last = date!(2025 - 06 - 30);
    let opening = Opening {
        opening_date: first,
        through_date: last,
        balance: Money::from((50_i64, Currency::USD)),
    };
    let rows = vec![
        principal_flow(first, 75., CFKind::Notional, -75.),
        principal_flow(first, -48., CFKind::Notional, 50.),
        principal_flow(last, 0., CFKind::Notional, 20.),
        principal_flow(last, 0., CFKind::Notional, -20.),
    ];
    let schedule = CashFlowSchedule::from_flows(
        rows,
        Some(opening),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .unwrap();
    let close = Money::from((25_i64, Currency::USD));
    assert_eq!(
        schedule.outstanding_by_date().unwrap(),
        vec![(first, close), (last, close)]
    );
    assert_eq!(
        schedule.get_settlements(last, true).unwrap(),
        vec![
            (last, Money::zero(Currency::USD)),
            (last, Money::zero(Currency::USD))
        ]
    );
}

#[test]
fn unsupported_merges_and_missing_representation_fail_closed() {
    let meta = CashFlowMeta::new(CashflowRepresentation::Contractual);
    let first = CashFlowSchedule::from_flows(vec![], None, meta.clone()).unwrap();
    assert!(first.outstanding_at_dates(&[]).is_err());
    let mut json = serde_json::to_value(&first).unwrap();
    json["meta"]
        .as_object_mut()
        .unwrap()
        .remove("representation");
    assert!(serde_json::from_value::<CashFlowSchedule>(json).is_err());
    let stock = Opening {
        opening_date: Date::MIN,
        through_date: Date::MAX,
        balance: Money::from((1_i64, Currency::USD)),
    };
    let tracked = CashFlowSchedule::from_flows(vec![], Some(stock), meta.clone()).unwrap();
    assert_eq!(
        tracked.outstanding_by_date().unwrap(),
        vec![(Date::MIN, stock.balance)]
    );
    assert!(merge_cashflow_schedules([]).is_err());
    assert!(merge_cashflow_schedules([tracked]).is_err());
    let projected = CashFlowSchedule::from_flows(
        vec![],
        None,
        CashFlowMeta::new(CashflowRepresentation::Projected),
    )
    .unwrap();
    assert!(merge_cashflow_schedules([projected]).is_err());
    let other = CashFlowSchedule::from_flows(
        vec![],
        None,
        CashFlowMeta {
            commitment: Some(stock.balance),
            ..meta
        },
    )
    .unwrap();
    assert!(merge_cashflow_schedules([first, other]).is_err());
    assert!(
        CashFlowSchedule::from_flows(
            vec![flow(Date::MIN, 0., CFKind::Fee)],
            None,
            CashFlowMeta::new(CashflowRepresentation::NoResidual)
        )
        .is_err()
    );
}
