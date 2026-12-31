//! Amounts and year fractions were tabulated independently with Decimal
//! arithmetic on the contractual dates. Absolute bounds cover binary conversion,
//! proportional allocation and summation, well below the USD and GBP minor units.

use super::engine::*;
use crate::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::cashflow::{CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, Tenor};
use finstack_quant_core::money::Money;
use time::Month;

fn make_date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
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

fn coupon_schedule(flows: Vec<CashFlow>, issue_date: Option<Date>) -> CashFlowSchedule {
    let mut meta = CashFlowMeta::new(crate::builder::CashflowRepresentation::Contractual);
    meta.issue_date = issue_date;
    CashFlowSchedule::from_flows(flows, None, meta).expect("standalone original cash coupons")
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
        issue_date,
    )
}

#[test]
fn original_accrual_dates_are_sufficient_without_an_issue_date() {
    let schedule = semiannual_schedule(DayCount::Thirty360, None);
    assert!(schedule.get_meta().issue_date.is_none());
    let ai = accrued_interest(&schedule, make_date(2025, 4, 1), Currency::USD, &[])
        .expect("original clock");
    assert_eq!(ai.amount(), 12_500.0);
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
    let schedule = coupon_schedule(flows, Some(issue));

    let accrued = accrued_interest(&schedule, as_of, Currency::USD, &[])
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
        Some(crate::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            ..crate::builder::CashFlowMeta::new(crate::builder::CashflowRepresentation::Contractual)
        },
    )
    .expect("schedule with a bare coupon");
    let error = accrued_interest(&schedule, make_date(2025, 3, 2), Currency::USD, &[])
        .expect_err("bare coupon");
    assert!(
        error
            .to_string()
            .contains("requires its original contractual accrual period")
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
        Some(issue),
    );
    let index = AccrualIndex::build(&schedule, Currency::USD, &[Some(make_date(2025, 6, 24)); 2])
        .expect("index");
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
        let direct = accrued_interest(
            &schedule,
            as_of,
            Currency::USD,
            &[Some(make_date(2025, 6, 24)); 2],
        )
        .expect("direct");
        assert!(
            (direct.amount() - expected).abs() < 1e-9,
            "June {day}: {direct}"
        );
        assert_eq!(index.get_accrued(as_of).expect("indexed"), direct);
    }
}

#[test]
fn issue_date_does_not_replace_the_original_coupon_start() {
    let schedule = semiannual_schedule(DayCount::Thirty360, Some(make_date(2024, 12, 1)));
    let accrued = accrued_interest(&schedule, make_date(2025, 4, 1), Currency::USD, &[]).unwrap();
    // The contractual January 1–July 1 coupon is half earned on April 1.
    assert!((accrued.amount() - 12_500.0).abs() < 1e-9);
}

// Ex-coupon window tests (negative accrued interest, UK gilt convention)

/// Semiannual 30/360 schedule: issue 2025-01-01, coupons 2025-07-01 and
/// 2026-01-01, $25k per coupon, builder accrual factor 0.5.
fn ex_coupon_test_schedule() -> CashFlowSchedule {
    semiannual_schedule(DayCount::Thirty360, Some(make_date(2025, 1, 1)))
}

#[test]
fn ex_coupon_negative_ai_linear_value() {
    // The record date is June 24; settlement June 25 trades ex-coupon.
    // AI = −C × (total − elapsed) / total = −25_000 × 6/180.
    let schedule = ex_coupon_test_schedule();
    let cfg = [Some(make_date(2025, 6, 24)), None];

    let accrued = accrued_interest(&schedule, make_date(2025, 6, 25), Currency::USD, &cfg)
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
        let cfg = [Some(make_date(2025, 6, 24)), None];
        let cum_cfg = [];
        let prior = make_date(2025, 6, 23);
        let ex_date = make_date(2025, 6, 24);
        let actual = accrued_interest(&schedule, prior, Currency::USD, &cfg)
            .expect("cum-coupon AI")
            .amount();
        let cum = accrued_interest(&schedule, prior, Currency::USD, &cum_cfg)
            .expect("unadjusted cum-coupon AI")
            .amount();
        assert!((actual - cum).abs() < 1e-9);
        assert!((actual - 23888.88888888889).abs() < 1e-9);
        let ex = accrued_interest(&schedule, ex_date, Currency::USD, &cfg).expect("ex-date AI");
        assert!((ex.amount() - (-972.2222222222222)).abs() < 1e-9);
    }
}

#[test]
fn ex_coupon_boundary_day_before_ex_date_accrues_positively() {
    // 2025-06-23 is one day before the ex-date: normal positive accrual.
    // elapsed = 172/360 (30/360), AI = 25_000 × 172/180.
    let schedule = ex_coupon_test_schedule();
    let cfg = [Some(make_date(2025, 6, 24)), None];

    let accrued = accrued_interest(&schedule, make_date(2025, 6, 23), Currency::USD, &cfg)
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
    let cfg = [Some(make_date(2025, 6, 24)), None];

    let accrued = accrued_interest(&schedule, make_date(2025, 6, 30), Currency::USD, &cfg)
        .expect("accrued")
        .amount();
    let expected = -138.88888888888889;
    assert!(
        (accrued - expected).abs() < 1e-9,
        "ex-window stub AI: expected {expected}, got {accrued}"
    );
}

#[test]
fn act_act_isma_uses_the_frequency_retained_on_its_cash_coupon() {
    let schedule = semiannual_schedule(DayCount::ActActIsma, None);
    let ai = accrued_interest(&schedule, make_date(2025, 4, 1), Currency::USD, &[])
        .expect("ICMA original context");
    assert!((ai.amount() - 12430.939226519336).abs() < 1e-9);
}

#[test]
fn direct_and_indexed_accrual_net_complete_coupons_exactly() {
    use rust_decimal_macros::dec;

    let end = make_date(2025, 7, 15);
    let mid = make_date(2025, 4, 15);
    let cfg = [];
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
        (
            [max, dec!(1), dec!(0)],
            Some(dec!(39614081257132168796771975168)),
        ),
        ([max, max, max], None),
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
        let schedule = coupon_schedule(flows, None);
        let direct = accrued_interest(&schedule, mid, Currency::USD, &cfg);
        let index = AccrualIndex::build(&schedule, Currency::USD, &cfg);
        let Some(expected) = expected else {
            // Only the net requested quote must fit.
            assert!(direct.is_err());
            assert!(index.unwrap().get_accrued(mid).is_err());
            continue;
        };
        let direct = direct.expect("direct");
        let indexed = index.expect("index").get_accrued(mid).expect("indexed");
        assert_eq!(direct, Money::from_decimal(expected, ccy));
        assert_eq!(indexed, direct);
    }
}

fn period(payment: Date, amount: Money, day_count: DayCount) -> CashFlow {
    let original = CashFlowAccrual::new(
        make_date(2025, 1, 10),
        make_date(2025, 1, 20),
        day_count,
        None,
        DayCountContextState::default(),
    )
    .expect("ten-day period");
    CashFlowParams::new(
        payment,
        None,
        amount,
        CFKind::Fixed,
        0.027777777777777776,
        None,
    )
    .with_accrual(original)
    .build()
    .expect("cash coupon")
}

#[test]
fn inclusive_detachment_carries_until_payment_even_when_it_precedes_accrual() {
    let cash = Money::from((100_i64, Currency::USD));
    let pay = make_date(2025, 1, 22);
    let schedule = coupon_schedule(vec![period(pay, cash, DayCount::Act360)], None);
    let first_ex = [Some(make_date(2025, 1, 5))];
    let index = AccrualIndex::build(&schedule, Currency::USD, &first_ex).unwrap();
    // CASHFLOWS-013 independent references. 4 of 10 days are earned on January 14.
    for (day, cum, ex) in [
        (4, 0, 0),
        (5, 0, -100),
        (7, 0, -100),
        (10, 0, -100),
        (14, 40, -60),
        (20, 100, 0),
        (21, 100, 0),
        (22, 0, 0),
    ] {
        let t = make_date(2025, 1, day);
        let quote = accrued_interest(&schedule, t, Currency::USD, &[Some(pay)]).unwrap();
        assert!((quote.amount() - f64::from(cum)).abs() < 1e-12);
        let direct = accrued_interest(&schedule, t, Currency::USD, &first_ex).unwrap();
        assert_eq!(direct, index.get_accrued(t).unwrap());
        assert!((direct.amount() - f64::from(ex)).abs() < 1e-12);
    }
    let earliest =
        accrued_interest(&schedule, Date::MIN, Currency::USD, &[Some(Date::MIN)]).unwrap();
    assert_eq!(earliest, Money::from((-100_i64, Currency::USD)));
}

#[test]
fn complete_admission_precedes_date_shortcuts() {
    let zero = Money::zero(Currency::USD);
    let schedule = coupon_schedule(
        vec![period(make_date(2025, 1, 22), zero, DayCount::Act360)],
        None,
    );
    assert!(accrued_interest(&schedule, Date::MAX, Currency::EUR, &[]).is_err());
    assert!(accrued_interest(&schedule, Date::MAX, Currency::USD, &[Some(Date::MAX)]).is_err());
    assert!(AccrualIndex::build(&schedule, Currency::USD, &[None, None]).is_err());
    let early = coupon_schedule(
        vec![period(make_date(2025, 1, 19), zero, DayCount::Act360)],
        None,
    );
    assert!(AccrualIndex::build(&early, Currency::USD, &[]).is_err());
    let empty = coupon_schedule(vec![], None);
    assert_eq!(
        accrued_interest(&empty, Date::MIN, Currency::GBP, &[]).unwrap(),
        Money::zero(Currency::GBP)
    );
}

#[test]
fn quote_restores_only_the_net_entitlement() {
    use rust_decimal::Decimal;
    // CASHFLOWS-013: 0.4u alone rounds away, 0.4u + 0.4u restores to u.
    let unit = Money::from_decimal(Decimal::new(1, 28), Currency::USD);
    let coupon = period(make_date(2025, 1, 22), unit, DayCount::Act360);
    let single = coupon_schedule(vec![coupon.clone()], None);
    let two = coupon_schedule(vec![coupon.clone(), coupon], None);
    let t = make_date(2025, 1, 14);
    assert!(accrued_interest(&single, t, Currency::USD, &[]).is_err());
    assert_eq!(accrued_interest(&two, t, Currency::USD, &[]).unwrap(), unit);
    let ex = accrued_interest(
        &single,
        make_date(2025, 1, 11),
        Currency::USD,
        &[Some(Date::MIN)],
    )
    .unwrap();
    assert_eq!(ex, Money::from_decimal(Decimal::new(-1, 28), Currency::USD));
}

#[test]
fn zero_measure_requires_zero_cash() {
    let start = make_date(2024, 2, 28);
    let end = make_date(2024, 2, 29);
    for amount in [0_i64, 100] {
        let clock = CashFlowAccrual::new(
            start,
            end,
            DayCount::Nl365,
            None,
            DayCountContextState::default(),
        )
        .unwrap();
        let row = CashFlowParams::new(
            end,
            None,
            Money::from((amount, Currency::USD)),
            CFKind::Fixed,
            0.0,
            None,
        )
        .with_accrual(clock)
        .build()
        .unwrap();
        let schedule = coupon_schedule(vec![row], None);
        let result = accrued_interest(&schedule, start, Currency::USD, &[]);
        if amount == 0 {
            assert_eq!(result.unwrap(), Money::zero(Currency::USD));
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn coincident_cash_components_have_separate_entitlements() {
    let row = period(
        make_date(2025, 1, 22),
        Money::from((100_i64, Currency::USD)),
        DayCount::Act360,
    );
    let cash = coupon_schedule(vec![row.clone(), row], None);
    let dates = [None, Some(make_date(2025, 1, 10))];
    let index = AccrualIndex::build(&cash, Currency::USD, &dates).expect("two independent parents");
    assert_eq!(
        index.get_accrued(make_date(2025, 1, 10)).unwrap(),
        Money::from((-100_i64, Currency::USD))
    );
    assert_eq!(
        index.get_accrued(make_date(2025, 1, 20)).unwrap(),
        Money::from((100_i64, Currency::USD))
    );
}

#[test]
fn product_selection_uses_selected_entitlements_and_validates_the_whole_ledger() {
    let payment = make_date(2025, 1, 22);
    let first_ex = make_date(2025, 1, 14);
    let selected = period(
        payment,
        Money::from((100_i64, Currency::USD)),
        DayCount::Act360,
    );
    let earlier = period(
        make_date(2025, 1, 21),
        Money::from((60_i64, Currency::USD)),
        DayCount::Act360,
    );
    let ledger = coupon_schedule(vec![earlier, selected.clone()], None);
    let index = AccrualIndex::build_for(
        &ledger,
        Currency::USD,
        &[None, Some(first_ex)],
        |_, p, _| p == payment,
    )
    .expect("one selected coupon");
    // Four of ten days elapsed, but the buyer forfeits all USD 100 on the first ex date.
    let expected = -60.0;
    assert!((index.get_accrued(first_ex).unwrap().amount() - expected).abs() < 1e-12);
    assert!(
        AccrualIndex::build_for(&ledger, Currency::USD, &[None], |_, p, _| p == payment).is_err()
    );

    let foreign = period(
        make_date(2025, 1, 21),
        Money::zero(Currency::GBP),
        DayCount::Act360,
    );
    let mixed = coupon_schedule(vec![foreign, selected], None);
    assert!(AccrualIndex::build_for(&mixed, Currency::USD, &[], |_, p, _| p == payment).is_err());
}

#[test]
fn segmented_rows_cannot_stand_in_for_the_original_coupon() {
    let start = make_date(2025, 1, 10);
    let end = make_date(2025, 1, 20);
    let parent = CashFlowAccrual::new(
        start,
        end,
        DayCount::Act360,
        None,
        DayCountContextState::default(),
    )
    .unwrap();
    let component = parent
        .subperiod(start, make_date(2025, 1, 15))
        .unwrap()
        .with_coupon_period(&parent)
        .unwrap();
    let row = CashFlowParams::new(
        end,
        None,
        Money::from((10_i64, Currency::USD)),
        CFKind::Fixed,
        0.013888888888888888,
        None,
    )
    .with_accrual(component)
    .build()
    .unwrap();
    let schedule = coupon_schedule(vec![row], None);
    assert!(AccrualIndex::build(&schedule, Currency::USD, &[]).is_err());
}
