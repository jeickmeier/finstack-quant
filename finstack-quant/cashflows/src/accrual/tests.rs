//! Amounts and year fractions were tabulated independently with Decimal
//! arithmetic on the contractual dates. Absolute bounds cover binary conversion,
//! proportional allocation and summation, well below the USD and GBP minor units.

use super::engine::*;
use crate::builder::{CashFlowMeta, CashFlowSchedule, Notional};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::cashflow::{CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::money::Money;
use time::Month;

fn make_date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
}

#[test]
fn zero_accrual_factor_is_a_literal_zero_length_accrual() {
    // Record CORE-CONVENTIONS-015 #9: zero is never "missing, derive it".
    let start = make_date(2025, 1, 1);
    let end = make_date(2025, 7, 1);
    let coupon = CashFlowParams::new(
        end,
        None,
        Money::from((50_i64, Currency::USD)),
        CFKind::Fixed,
        0.0,
        Some(0.1),
    )
    .with_accrual(
        CashFlowAccrual::new(
            start,
            end,
            DayCount::Act360,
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
    let schedule = CashFlowSchedule::from_flows(
        vec![coupon],
        Notional::par(1_000.0, Currency::USD).expect("notional"),
        DayCount::Act360,
        CashFlowMeta {
            issue_date: Some(start),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");
    let accrued =
        accrued_interest_amount(&schedule, make_date(2025, 4, 1), &AccrualConfig::default())
            .expect("accrued");
    assert_eq!(accrued.amount(), 0.0);
}

fn coupon_row(
    start: Date,
    payment: Date,
    day_count: DayCount,
    factor: f64,
    amount: Money,
) -> CashFlow {
    let context = finstack_quant_core::dates::DayCountContextState::new(
        None,
        Some(Tenor::semi_annual()),
        None,
        Some((start, payment)),
        Some(false),
    )
    .expect("day count context");
    let accrual =
        CashFlowAccrual::new(start, payment, day_count, None, context).expect("coupon accrual");
    CashFlowParams::new(payment, None, amount, CFKind::Fixed, factor, Some(0.05))
        .with_accrual(accrual)
        .build()
        .expect("valid cashflow")
}

fn coupon_schedule(
    flows: Vec<CashFlow>,
    day_count: DayCount,
    issue_date: Option<Date>,
) -> CashFlowSchedule {
    CashFlowSchedule::from_flows(
        flows,
        Notional::par(1_000_000.0, Currency::USD).expect("par amount"),
        day_count,
        CashFlowMeta {
            issue_date,
            ..Default::default()
        },
    )
    .expect("valid coupon schedule")
}

fn semiannual_schedule(day_count: DayCount, issue_date: Option<Date>) -> CashFlowSchedule {
    let amount = Money::from((25000_i64, Currency::USD));
    let start = make_date(2025, 1, 1);
    let mid = make_date(2025, 7, 1);
    let end = make_date(2026, 1, 1);
    coupon_schedule(
        vec![
            coupon_row(start, mid, day_count, 0.5, amount),
            coupon_row(mid, end, day_count, 0.5, amount),
        ],
        day_count,
        issue_date,
    )
}

#[test]
fn accrual_window_bounds_preserve_full_scan_order_and_values() {
    let jan1 = make_date(2025, 1, 1);
    let may1 = make_date(2025, 5, 1);
    let jun1 = make_date(2025, 6, 1);
    let jun28 = make_date(2025, 6, 28);
    let jul1 = make_date(2025, 7, 1);
    let aug30 = make_date(2025, 8, 30);
    let sep1 = make_date(2025, 9, 1);
    let oct1 = make_date(2025, 10, 1);
    let dec1 = make_date(2025, 12, 1);
    let flows = [
        (
            may1,
            jun1,
            jun1,
            (may1, jun1),
            25_000_i64,
            0.08493150684931507,
        ),
        (jan1, jul1, jul1, (jan1, jul1), 25_000, 0.4958904109589041),
        (jun28, jul1, jul1, (jan1, jul1), 25_000, 0.00821917808219178),
        // A zero prefix must still set the later segment's whole-coupon start.
        (jan1, aug30, sep1, (jan1, sep1), 0, 0.6602739726027397),
        (
            aug30,
            sep1,
            sep1,
            (jan1, sep1),
            25_000,
            0.005479452054794521,
        ),
        (oct1, dec1, dec1, (oct1, dec1), 25_000, 0.16712328767123288),
    ]
    .into_iter()
    .map(|(start, end, payment, reference, amount, factor)| {
        let original = CashFlowAccrual::new(
            reference.0,
            reference.1,
            DayCount::Act365F,
            None,
            finstack_quant_core::dates::DayCountContextState::new(
                None,
                None,
                None,
                Some(reference),
                Some(false),
            )
            .expect("context"),
        )
        .expect("original accrual");
        CashFlowParams::new(
            payment,
            None,
            Money::from((amount, Currency::USD)),
            CFKind::Fixed,
            factor,
            None,
        )
        .with_accrual(
            CashFlowAccrual::new(
                start,
                end,
                DayCount::Act365F,
                None,
                finstack_quant_core::dates::DayCountContextState::new(
                    None,
                    None,
                    None,
                    Some(reference),
                    Some(false),
                )
                .expect("valid context"),
            )
            .expect("valid accrual")
            .with_coupon_period(&original)
            .expect("coupon parent"),
        )
        .build()
        .expect("valid cashflow")
    })
    .collect();
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Notional::par(1_000_000.0, Currency::USD).unwrap(),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(jan1),
            maturity: Some(dec1),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    // Independent ACT/365F ledger. Each row has a cum-coupon and
    // seven-day ex-coupon quote plus the production candidate window.
    let quotes = [
        (
            make_date(2025, 6, 29),
            [67863.151672237, 17863.151672237],
            1..3,
        ),
        (jan1, [0.0, 0.0], 0..3),
        (
            make_date(2025, 8, 26),
            [24382.716049382718, -617.283950617284],
            2..3,
        ),
        (jun1, [57247.686606188756; 2], 1..3),
        (jul1, [18621.399176954732; 2], 2..3),
        (make_date(2025, 5, 15), [62092.90539673319; 2], 0..3),
        (sep1, [0.0; 2], 3..3),
        (make_date(2025, 10, 15), [5737.704918032787; 2], 3..4),
        (
            make_date(2025, 6, 29),
            [67863.151672237, 17863.151672237],
            1..3,
        ),
        (Date::MIN, [0.0; 2], 0..0),
        (Date::MAX, [0.0; 2], 4..4),
    ];
    for (column, cfg) in [AccrualConfig::default(), ex_coupon_cfg(7)]
        .into_iter()
        .enumerate()
    {
        let index = AccrualIndex::build(&schedule, &cfg).unwrap();
        assert_eq!(index.period_inputs.len(), 4);
        assert_eq!(
            index.suffix_min_coupon_start.len(),
            index.period_inputs.len()
        );
        assert!(
            index
                .period_inputs
                .windows(2)
                .all(|pair| { pair[0].payment_date <= pair[1].payment_date })
        );
        assert!(
            index
                .period_inputs
                .windows(2)
                .any(|pair| pair[0].start > pair[1].start)
        );
        assert!(
            index
                .suffix_min_coupon_start
                .windows(2)
                .all(|pair| pair[0] <= pair[1])
        );
        assert_eq!(index.suffix_min_coupon_start, [jan1, jan1, jan1, oct1]);
        assert_eq!(index.period_inputs[2].start, jan1);
        for (as_of, expected, range) in &quotes {
            let actual = index.candidate_range(*as_of, *as_of);
            assert_eq!(&actual, range);
            let full = find_active_periods_and_elapsed(&index.period_inputs, *as_of, &cfg).unwrap();
            let bounded =
                find_active_periods_and_elapsed(&index.period_inputs[actual], *as_of, &cfg)
                    .unwrap();
            assert_eq!(full.len(), bounded.len());
            for ((left, left_elapsed), (right, right_elapsed)) in full.iter().zip(&bounded) {
                assert!(std::ptr::eq(*left, *right));
                assert_eq!(left_elapsed.to_bits(), right_elapsed.to_bits());
            }
            let indexed = index.accrued_at(*as_of).unwrap();
            let direct = accrued_interest_amount(&schedule, *as_of, &cfg).unwrap();
            assert_eq!(direct, indexed);
            assert!(
                (indexed.amount() - expected[column]).abs() < 1e-9,
                "{as_of} {indexed:?}"
            );
            assert!((direct.amount() - expected[column]).abs() < 1e-9);
        }
    }

    let empty = CashFlowSchedule::from_flows(
        Vec::new(),
        schedule.get_notional().clone(),
        DayCount::Act365F,
        schedule.get_meta().clone(),
    )
    .expect("valid schedule fixture");
    let index = AccrualIndex::build(&empty, &AccrualConfig::default()).unwrap();
    assert!(index.period_inputs.is_empty());
    assert!(index.suffix_min_coupon_start.is_empty());
    assert_eq!(
        index.accrued_at(Date::MIN).unwrap().amount().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        index.accrued_at(Date::MAX).unwrap().amount().to_bits(),
        0.0_f64.to_bits()
    );
}

#[test]
fn original_accrual_dates_are_sufficient_without_an_issue_date() {
    let schedule = semiannual_schedule(DayCount::Thirty360, None);
    assert!(schedule.get_meta().issue_date.is_none());
    let ai = accrued_interest_amount(&schedule, make_date(2025, 4, 1), &AccrualConfig::default())
        .expect("original clock");
    assert_eq!(ai.amount(), 12_500.0);
}

#[test]
fn accrual_index_rejects_unsorted_schedule() {
    // Deliberately corrupt only this rejection fixture. Caller-supplied
    // rows are canonicalized on admission and cannot create this state.
    let mut schedule = semiannual_schedule(DayCount::Thirty360, Some(make_date(2025, 1, 1)));
    schedule.flows.reverse();
    AccrualIndex::build(&schedule, &AccrualConfig::default())
        .expect_err("public accrual entry validates schedule order");
}

#[test]
fn same_day_groups_merge_nonadjacent_segments_across_the_inline_limit() {
    let payment = make_date(2025, 7, 1);
    let next = make_date(2025, 8, 1);
    // Distinct signed cash amounts keep the two components of the first
    // group separated even after canonical amount and accrual-factor ordering.
    let start = make_date(2025, 1, 1);
    let day_count = DayCount::Thirty360;
    let rows = [
        (start, payment, 0.5, 24999_i64),
        (start, payment, 0.2, 25000),
        (start, payment, 0.3, 25000),
        (start, payment, 0.4, 25000),
        (start, payment, 0.1, 25000),
        (start, payment, 0.5, 25001),
        (make_date(2025, 2, 1), next, 0.5, 25000),
    ];
    let flows = rows
        .into_iter()
        .map(|(from, to, factor, cash)| {
            coupon_row(
                from,
                to,
                day_count,
                factor,
                Money::from((cash, Currency::USD)),
            )
        })
        .collect();
    let schedule = coupon_schedule(flows, day_count, None);
    let cfg = AccrualConfig::default();
    let index = AccrualIndex::build(&schedule, &cfg).unwrap();
    let groups: Vec<_> = index
        .period_inputs
        .iter()
        .map(|p| (p.payment_date, p.total_yf, p.coupon_total))
        .collect();
    assert_eq!(
        groups,
        [
            (payment, 0.5, 50_000.0),
            (payment, 0.1, 25_000.0),
            (payment, 0.2, 25_000.0),
            (payment, 0.3, 25_000.0),
            (payment, 0.4, 25_000.0),
            (next, 0.5, 25_000.0),
        ]
    );
    let as_of = make_date(2025, 4, 1);
    assert_eq!(
        index.accrued_at(as_of).unwrap(),
        accrued_interest_amount(&schedule, as_of, &cfg).unwrap()
    );
    assert!((index.accrued_at(as_of).unwrap().amount() - 83333.33333333333).abs() < 1e-9);
}

#[test]
fn same_date_distinct_accrual_identities_sum_independently() {
    let issue = make_date(2025, 1, 1);
    let second_start = make_date(2025, 2, 1);
    let as_of = make_date(2025, 4, 1);
    let end = make_date(2025, 7, 1);
    let flows = vec![
        CashFlowParams::new(
            end,
            None,
            Money::from((30_000_i64, Currency::USD)),
            CFKind::Fixed,
            0.5,
            Some(0.06),
        )
        .with_accrual(
            CashFlowAccrual::new(
                issue,
                end,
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
        CashFlowParams::new(
            end,
            None,
            Money::from((20_000_i64, Currency::USD)),
            CFKind::Fixed,
            0.410958904109589,
            Some(0.048666666666666664),
        )
        .with_accrual(
            CashFlowAccrual::new(
                second_start,
                end,
                DayCount::Act365F,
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
    ];
    let schedule = coupon_schedule(flows, DayCount::Thirty360, Some(issue));

    let accrued = accrued_interest_amount(&schedule, as_of, &AccrualConfig::default())
        .expect("both legs accrue")
        .amount();
    let expected = 22866.666666666668;
    assert!((accrued - expected).abs() < 1e-9, "{accrued} != {expected}");
}

/// A prior payment and explicit issue date cannot establish the next coupon's original clock.
#[test]
fn bare_coupon_after_a_known_period_requires_its_own_clock() {
    let issue = make_date(2025, 1, 1);
    let split = make_date(2025, 2, 15);
    let first_payment = make_date(2025, 4, 1);
    let slice = |start: Date, end: Date, amount: f64| {
        CashFlowParams::new(
            first_payment,
            None,
            Money::new(amount, Currency::USD).expect("amount"),
            CFKind::Fixed,
            0.125,
            Some(0.08),
        )
        .with_accrual(
            CashFlowAccrual::new(
                start,
                end,
                DayCount::Act360,
                None,
                finstack_quant_core::dates::DayCountContextState::new(None, None, None, None, None)
                    .expect("valid context"),
            )
            .expect("valid accrual"),
        )
        .build()
        .expect("valid cashflow")
    };
    let schedule = CashFlowSchedule::from_flows(
        vec![
            slice(split, first_payment, 0.6),
            slice(issue, split, 1.0),
            CashFlowParams::new(
                make_date(2025, 7, 1),
                None,
                Money::new(1.2, Currency::USD).expect("amount"),
                CFKind::Fixed,
                0.25277777777777777,
                Some(0.08),
            )
            .build()
            .expect("valid cashflow"),
        ],
        Notional::par(100.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act360,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("schedule with a bare coupon");
    let error =
        accrued_interest_amount(&schedule, make_date(2025, 3, 2), &AccrualConfig::default())
            .expect_err("bare coupon");
    assert!(
        error
            .to_string()
            .contains("requires its contractual accrual period")
    );
}

#[test]
fn an_ex_date_before_the_coupon_start_detaches_the_whole_coupon() {
    let issue = make_date(2025, 1, 1);
    let payment = make_date(2025, 7, 1);
    let later_start = make_date(2025, 6, 28);
    let cash = Money::from((25000_i64, Currency::USD));
    let day_count = DayCount::Act360;
    let schedule = coupon_schedule(
        vec![
            coupon_row(issue, payment, day_count, 0.5, cash),
            coupon_row(later_start, payment, day_count, 0.008333333333333333, cash),
        ],
        day_count,
        Some(issue),
    );
    let index = AccrualIndex::build(&schedule, &ex_coupon_cfg(7)).expect("index");
    // The ex-date is June 24. Of the 181-day coupon 7, 5 and 2 days remain, and
    // of the 3-day coupon starting June 28 all, all and 2 remain. Before the
    // ex-date the first coupon has 173 days earned and the second none.
    for (day, expected) in [
        (23, 23_895.02762430939),
        (24, -25_966.85082872928),
        (26, -25_690.60773480663),
        (29, -16_942.90976058932),
    ] {
        let as_of = make_date(2025, 6, day);
        let direct = accrued_interest_amount(&schedule, as_of, &ex_coupon_cfg(7)).expect("direct");
        assert!(
            (direct.amount() - expected).abs() < 1e-9,
            "June {day}: {direct}"
        );
        assert_eq!(index.accrued_at(as_of).expect("indexed"), direct);
    }
}

#[test]
fn issue_date_does_not_replace_the_original_coupon_start() {
    let schedule = semiannual_schedule(DayCount::Thirty360, Some(make_date(2024, 12, 1)));
    let accrued =
        accrued_interest_amount(&schedule, make_date(2025, 4, 1), &AccrualConfig::default())
            .unwrap();
    // The contractual January 1–July 1 coupon is half earned on April 1.
    assert!((accrued.amount() - 12_500.0).abs() < 1e-9);
}

// Ex-coupon window tests (negative accrued interest, UK gilt convention)

/// Semiannual 30/360 schedule: issue 2025-01-01, coupons 2025-07-01 and
/// 2026-01-01, $25k per coupon, builder accrual factor 0.5.
fn ex_coupon_test_schedule() -> CashFlowSchedule {
    semiannual_schedule(DayCount::Thirty360, Some(make_date(2025, 1, 1)))
}

fn ex_coupon_cfg(days: u32) -> AccrualConfig {
    AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: days,
            calendar_id: None,
        }),
    }
}

#[test]
fn ex_coupon_negative_ai_linear_golden() {
    // The record date is June 24; settlement June 25 trades ex-coupon.
    // AI = −C × (total − elapsed) / total = −25_000 × 6/180.
    let schedule = ex_coupon_test_schedule();
    let cfg = ex_coupon_cfg(7);

    let accrued = accrued_interest_amount(&schedule, make_date(2025, 6, 25), &cfg)
        .expect("accrued")
        .amount();
    let expected = -833.3333333333334;
    assert!(
        (accrued - expected).abs() < 1e-9,
        "ex-coupon AI: expected {expected}, got {accrued}"
    );
}

#[test]
fn ex_date_trades_ex_coupon_and_prior_day_retains_coupon() {
    let schedule = ex_coupon_test_schedule();
    {
        let cfg = ex_coupon_cfg(7);
        let cum_cfg = AccrualConfig::default();
        let prior = make_date(2025, 6, 23);
        let ex_date = make_date(2025, 6, 24);
        let actual = accrued_interest_amount(&schedule, prior, &cfg)
            .expect("cum-coupon AI")
            .amount();
        let cum = accrued_interest_amount(&schedule, prior, &cum_cfg)
            .expect("unadjusted cum-coupon AI")
            .amount();
        assert!((actual - cum).abs() < 1e-9);
        assert!((actual - 23888.88888888889).abs() < 1e-9);
        let ex = accrued_interest_amount(&schedule, ex_date, &cfg).expect("ex-date AI");
        assert!((ex.amount() - (-972.2222222222222)).abs() < 1e-9);
    }
}

#[test]
fn gilt_ex_date_counts_business_days_and_trades_ex_inclusive() {
    let issue = make_date(2025, 1, 1);
    let payment = make_date(2025, 7, 1);
    let rule = ExCouponRule {
        days_before_coupon: 6,
        calendar_id: Some("gblo".into()),
    };
    let ex_date = rule.ex_date(payment).expect("ex-coupon date");
    assert_eq!(ex_date, make_date(2025, 6, 23));
    assert!(
        !rule
            .is_ex_coupon(payment, make_date(2025, 6, 20))
            .expect("prior business day cum-coupon")
    );
    assert!(
        rule.is_ex_coupon(payment, ex_date)
            .expect("ex-date trades ex-coupon")
    );
    assert!(
        rule.is_ex_coupon(payment, make_date(2025, 6, 24))
            .expect("next business day")
    );
    assert!(
        !rule
            .is_ex_coupon(payment, payment)
            .expect("payment boundary")
    );

    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                payment,
                None,
                Money::from((25_000_i64, Currency::GBP)),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    issue,
                    payment,
                    DayCount::ActActIsma,
                    None,
                    finstack_quant_core::dates::DayCountContextState::new(
                        None,
                        Some(Tenor::semi_annual()),
                        None,
                        Some((issue, payment)),
                        Some(false),
                    )
                    .expect("valid context"),
                )
                .expect("valid accrual"),
            )
            .build()
            .expect("valid cashflow"),
        ],
        Notional::par(1_000_000.0, Currency::GBP).expect("notional"),
        DayCount::ActActIsma,
        crate::builder::CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");
    let cfg = AccrualConfig {
        ex_coupon: Some(rule),
    };
    let prior = accrued_interest_amount(&schedule, make_date(2025, 6, 20), &cfg)
        .expect("AI")
        .amount();
    assert!((prior - 23480.662983425413).abs() < 1e-9);
    let on_ex = accrued_interest_amount(&schedule, ex_date, &cfg)
        .expect("ex-date AI")
        .amount();
    assert!((on_ex - (-1104.9723756906078)).abs() < 1e-9);
}

#[test]
fn ex_coupon_boundary_day_before_ex_date_accrues_positively() {
    // 2025-06-23 is one day before the ex-date: normal positive accrual.
    // elapsed = 172/360 (30/360), AI = 25_000 × 172/180.
    let schedule = ex_coupon_test_schedule();
    let cfg = ex_coupon_cfg(7);

    let accrued = accrued_interest_amount(&schedule, make_date(2025, 6, 23), &cfg)
        .expect("accrued")
        .amount();
    let expected = 23888.88888888889;
    assert!(
        (accrued - expected).abs() < 1e-9,
        "cum-coupon AI: expected {expected}, got {accrued}"
    );
}

#[test]
fn ex_coupon_boundary_day_before_period_end() {
    // 2025-06-30 = period end − 1 day, deep in the ex window:
    // AI = −25_000 × 1/180 (one 30/360 day of remaining stub).
    let schedule = ex_coupon_test_schedule();
    let cfg = ex_coupon_cfg(7);

    let accrued = accrued_interest_amount(&schedule, make_date(2025, 6, 30), &cfg)
        .expect("accrued")
        .amount();
    let expected = -138.88888888888889;
    assert!(
        (accrued - expected).abs() < 1e-9,
        "ex-window stub AI: expected {expected}, got {accrued}"
    );
}

// Year-fraction basis consistency (payment lag / BDC-shifted period ends)

/// Period reconstructed from payment dates (end = 2025-07-05, e.g. a
/// payment lag) while the builder accrual factor 0.5 covers the true
/// accrual period [2025-01-01, 2025-07-01).
fn lagged_period_inputs() -> PeriodInputs {
    PeriodInputs {
        multi_period: None,
        frequency: None,
        bus_basis: None,
        calendar_id: None,
        coupon_period: None,
        end_is_termination_date: Some(false),
        payment_date: make_date(2025, 7, 5),

        start: make_date(2025, 1, 1),
        end: make_date(2025, 7, 5),
        day_count: DayCount::Thirty360,

        coupon_total: 25_000.0,
        total_yf: 0.5,
    }
}

#[test]
fn elapsed_rescaled_and_clamped_when_exceeding_builder_accrual_factor() {
    let inputs = lagged_period_inputs();
    let periods = [inputs.clone()];
    let cfg = AccrualConfig::default();

    // 2025-07-03: 30/360 elapsed = 182/360 > total_yf = 0.5.
    // dc_total = 184/360, so elapsed is rescaled to 0.5 × 182/184.
    let (active, elapsed) = find_active_periods_and_elapsed(&periods, make_date(2025, 7, 3), &cfg)
        .expect("ok")
        .into_iter()
        .next()
        .expect("active period");

    let expected = 0.4945652173913043;
    assert!(
        (elapsed - expected).abs() < 1e-12,
        "rescaled elapsed: expected {expected}, got {elapsed}"
    );
    assert!(
        elapsed <= inputs.total_yf,
        "elapsed must not exceed total_yf"
    );

    let accrued = accrue_in_period(active, elapsed).expect("accrued");
    assert!((accrued - 24728.260869565216).abs() < 1e-9);
    assert!(
        accrued <= inputs.coupon_total,
        "accrued {accrued} must not exceed full coupon {}",
        inputs.coupon_total
    );
}

#[test]
fn elapsed_rescaled_even_when_raw_day_count_is_below_builder_accrual_factor() {
    let inputs = PeriodInputs {
        multi_period: None,
        frequency: None,
        bus_basis: None,
        calendar_id: None,
        coupon_period: None,
        end_is_termination_date: Some(false),
        payment_date: make_date(2025, 7, 1),
        start: make_date(2025, 1, 1),

        end: make_date(2025, 7, 1),
        day_count: DayCount::Act365F,

        coupon_total: 37_500.0,
        total_yf: 0.75,
    };
    let periods = [inputs];
    let cfg = AccrualConfig::default();

    let (_active, elapsed) = find_active_periods_and_elapsed(&periods, make_date(2025, 4, 1), &cfg)
        .expect("ok")
        .into_iter()
        .next()
        .expect("active period");
    let expected = 0.3729281767955801;

    assert!(
        (elapsed - expected).abs() < 1e-12,
        "elapsed should be scaled from raw day count to builder accrual factor, got {elapsed}"
    );
}

#[test]
fn ex_window_stub_never_positive_under_payment_lag() {
    let inputs = lagged_period_inputs();
    let periods = [inputs];
    let cfg = ex_coupon_cfg(7); // ex-date 2025-06-28

    let (active, elapsed_yf) =
        find_active_periods_and_elapsed(&periods, make_date(2025, 7, 3), &cfg)
            .expect("ok")
            .into_iter()
            .next()
            .expect("active period");

    assert!(
        elapsed_yf <= 0.0,
        "ex-window elapsed_yf must be ≤ 0, got {elapsed_yf}"
    );
    let accrued = accrue_in_period(active, elapsed_yf).expect("accrued");
    assert!((elapsed_yf - (-0.005434782608695652)).abs() < 1e-12);
    assert!((accrued - (-271.7391304347826)).abs() < 1e-9);
    assert!(accrued <= 0.0, "ex-window AI must be ≤ 0, got {accrued}");
}

// Linear cash coupon quotation

fn coupon_inputs() -> PeriodInputs {
    PeriodInputs {
        multi_period: None,
        frequency: None,
        bus_basis: None,
        calendar_id: None,
        coupon_period: None,
        end_is_termination_date: Some(false),
        payment_date: make_date(2025, 7, 1),
        start: make_date(2025, 1, 1),

        end: make_date(2025, 7, 1),
        day_count: DayCount::Thirty360,

        coupon_total: 25_000.0,
        total_yf: 0.5,
    }
}

#[test]
fn accrual_rejects_non_finite_formula_results() {
    let inputs = PeriodInputs {
        coupon_total: f64::MAX,
        ..coupon_inputs()
    };
    assert!(accrue_in_period(&inputs, 1.0).is_err());
}

#[test]
fn accrual_index_rejects_non_finite_aggregate() {
    let inputs = PeriodInputs {
        coupon_total: f64::MAX,
        ..coupon_inputs()
    };
    let coupon_start = inputs.start;
    let index = AccrualIndex {
        period_inputs: vec![inputs; 3],
        suffix_min_coupon_start: vec![coupon_start; 3],
        currency: Currency::USD,
        cfg: AccrualConfig::default(),
    };
    let error = index
        .accrued_at(make_date(2025, 6, 30))
        .expect_err("finite individual accruals must not produce a non-finite total");
    assert!(
        error.to_string().contains("compensated sum overflowed"),
        "unexpected error: {error}"
    );
}

#[test]
fn act_act_isma_uses_the_frequency_retained_on_its_cash_coupon() {
    let schedule = semiannual_schedule(DayCount::ActActIsma, None);
    let ai = accrued_interest_amount(&schedule, make_date(2025, 4, 1), &AccrualConfig::default())
        .expect("ICMA original context");
    assert!((ai.amount() - 12430.939226519336).abs() < 1e-9);
}

#[test]
fn direct_and_indexed_accrual_net_complete_coupons_exactly() {
    use rust_decimal_macros::dec;

    let end = make_date(2025, 7, 15);
    let mid = make_date(2025, 4, 15);
    let cfg = AccrualConfig::default();
    let ccy = Currency::USD;
    let max = rust_decimal::Decimal::MAX;
    for (amounts, expected) in [
        (
            [dec!(-10000000000000000), dec!(1), dec!(10000000000000000)],
            Some(dec!(0.5)),
        ),
        ([dec!(-0.30), dec!(0.10), dec!(0.20)], Some(dec!(0))),
        (
            [rust_decimal::Decimal::MIN, dec!(-1), max],
            Some(dec!(-0.5)),
        ),
        ([max, dec!(1), dec!(0)], None),
    ] {
        let flows = amounts
            .into_iter()
            .map(|amount| {
                coupon_row(
                    make_date(2025, 1, 15),
                    end,
                    DayCount::Thirty360,
                    0.5,
                    Money::from_decimal(amount, ccy),
                )
            })
            .collect();
        let schedule = coupon_schedule(flows, DayCount::Thirty360, None);
        let direct = accrued_interest_amount(&schedule, mid, &cfg);
        let index = AccrualIndex::build(&schedule, &cfg);
        let Some(expected) = expected else {
            // The full coupon must fit even when its midpoint quote would fit.
            assert!(direct.is_err());
            assert!(index.is_err());
            continue;
        };
        let direct = direct.expect("direct");
        let indexed = index.expect("index").accrued_at(mid).expect("indexed");
        assert_eq!(direct, Money::from_decimal(expected, ccy));
        assert_eq!(indexed, direct);
    }
}

#[test]
fn ex_window_longer_than_the_coupon_detaches_it_before_it_starts() {
    let inputs = PeriodInputs {
        multi_period: None,
        frequency: None,
        bus_basis: None,
        calendar_id: None,
        coupon_period: None,
        end_is_termination_date: Some(false),
        payment_date: make_date(2025, 2, 1),

        start: make_date(2025, 1, 1),
        end: make_date(2025, 2, 1),
        day_count: DayCount::Act365F,

        coupon_total: 4_166.67,
        total_yf: 0.08333333333333333,
    };
    let periods = [inputs];
    let cfg = ex_coupon_cfg(45);

    // Forty-five days before February 1 is December 18.
    let elapsed = |as_of| {
        find_active_periods_and_elapsed(&periods, as_of, &cfg)
            .expect("elapsed")
            .into_iter()
            .map(|(_, elapsed)| elapsed)
            .collect::<Vec<_>>()
    };
    assert!(elapsed(make_date(2024, 12, 17)).is_empty());
    for as_of in [make_date(2024, 12, 18), make_date(2025, 1, 1)] {
        assert_eq!(elapsed(as_of), [-0.08333333333333333]);
    }
}

#[test]
fn accrual_config_rejects_unknown_json_fields() {
    for removed in [
        r#"{"frequency":null}"#,
        r#"{"frequency":{"count":6,"unit":"months"}}"#,
    ] {
        let error =
            serde_json::from_str::<AccrualConfig>(removed).expect_err("the coupon owns frequency");
        assert!(error.to_string().contains("frequency"));
    }
    let err = serde_json::from_str::<AccrualConfig>(r#"{"strict_issue_date":true}"#)
        .expect_err("unknown top-level accrual field must be rejected");
    assert!(err.to_string().contains("strict_issue_date"));

    let nested = serde_json::from_str::<AccrualConfig>(
        r#"{"ex_coupon":{"days_before_coupon":7,"bogus":1}}"#,
    )
    .expect_err("unknown nested ex-coupon field must be rejected");
    assert!(nested.to_string().contains("bogus"));
}

#[test]
fn ex_coupon_rule_rejects_days_above_366() {
    let rule = ExCouponRule {
        days_before_coupon: 367,
        calendar_id: None,
    };
    let err = rule
        .ex_date(make_date(2025, 7, 1))
        .expect_err("days_before_coupon > 366 must be rejected");
    assert!(err.to_string().contains("366"));

    // 366 itself is accepted (one leap year).
    let rule_ok = ExCouponRule {
        days_before_coupon: 366,
        calendar_id: None,
    };
    assert!(rule_ok.ex_date(make_date(2025, 7, 1)).is_ok());
}
