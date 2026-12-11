//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 4:
//! Accrual Engine (`accrued_interest_amount`, `AccrualIndex`, `ExCouponRule`, `AccrualConfig`).

use finstack_quant_cashflows::accrual::{
    AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
};
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CouponType, FixedCouponSpec, Notional, RollRule, ScheduleParams,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, StubKind, Tenor,
    calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use proptest::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_accrual_bit_exact, assert_accrual_error_exact, assert_currency_mismatch,
    assert_serde_err_contains, assert_validation_err_contains, d, money_dec, usd_i,
};

#[test]
fn tier2_accrual_lazy_error_deferral_inactive_vs_active() {
    let issue = d(2025, Month::January, 1);

    // (a) Unknown calendar_id stored in DayCountContextState on a future Act365F coupon [Sep 1, Dec 1),
    //     paired with a valid coupon [Jan 1, Jul 1). Build & inactive queries MUST defer calendar resolution.
    let valid_ctx = DayCountContextState::default();
    let bad_cal_ctx =
        DayCountContextState::new(Some("E2E-NO-SUCH-CAL".into()), None, None, None, None)
            .expect("DayCountContextState stores raw calendar_id");
    let sched_bad_cal = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(300),
                CFKind::Fixed,
                0.5,
                Some(0.06),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    valid_ctx.clone(),
                )
                .expect("valid acc"),
            )
            .build()
            .expect("c1"),
            CashFlowParams::new(
                d(2025, Month::December, 1),
                None,
                usd_i(150),
                CFKind::Fixed,
                0.25,
                Some(0.06),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::September, 1),
                    d(2025, Month::December, 1),
                    DayCount::Act365F,
                    None,
                    bad_cal_ctx,
                )
                .expect("lazy bad cal acc"),
            )
            .build()
            .expect("c2"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("schedule with future bad calendar");

    let default_cfg = AccrualConfig::default();
    let idx_bad_cal =
        AccrualIndex::build(&sched_bad_cal, &default_cfg).expect("build MUST defer bad calendar");
    let active_valid =
        assert_accrual_bit_exact(&sched_bad_cal, &default_cfg, d(2025, Month::April, 1));
    assert!(active_valid.amount() > 0.0);
    let err_cal = assert_accrual_error_exact(
        &sched_bad_cal,
        &idx_bad_cal,
        &default_cfg,
        d(2025, Month::October, 15),
    );
    assert!(
        err_cal.contains("E2E-NO-SUCH-CAL"),
        "unexpected error: {err_cal}"
    );

    // (b) Invalid ExCouponRule: days_before_coupon = 367 (> MAX_EX_COUPON_DAYS = 366).
    let cfg_367 = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 367,
            calendar_id: None,
        }),
        frequency: None,
    };
    let idx_367 = AccrualIndex::build(&sched_bad_cal, &cfg_367)
        .expect("build MUST succeed for inactive 367-day ex-coupon");
    assert_eq!(
        assert_accrual_bit_exact(&sched_bad_cal, &cfg_367, d(2024, Month::December, 1)).amount(),
        0.0
    );
    let err_367 =
        assert_accrual_error_exact(&sched_bad_cal, &idx_367, &cfg_367, d(2025, Month::April, 1));
    assert!(
        err_367.contains("366"),
        "expected 366 limit in error: {err_367}"
    );

    // (c) Invalid ExCouponRule: unknown ex_coupon.calendar_id.
    let cfg_bad_ex_cal = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 7,
            calendar_id: Some("E2E-BAD-EX-CAL".into()),
        }),
        frequency: None,
    };
    let idx_bad_ex = AccrualIndex::build(&sched_bad_cal, &cfg_bad_ex_cal)
        .expect("build MUST succeed for inactive bad ex-coupon calendar");
    assert_eq!(
        assert_accrual_bit_exact(&sched_bad_cal, &cfg_bad_ex_cal, d(2026, Month::January, 1))
            .amount(),
        0.0
    );
    let err_ex_cal = assert_accrual_error_exact(
        &sched_bad_cal,
        &idx_bad_ex,
        &cfg_bad_ex_cal,
        d(2025, Month::April, 1),
    );
    assert!(
        err_ex_cal.contains("E2E-BAD-EX-CAL"),
        "expected calendar name in error: {err_ex_cal}"
    );

    // (d) Short 3-day coupon [Jun 28, Jul 1):
    //     - days_before_coupon = 7 -> first_ex (Jun 24) < start (Jun 28) -> Err when active
    //     - days_before_coupon = 3 -> exact boundary first_ex (Jun 28) == start (Jun 28) -> Err when active!
    //     - days_before_coupon = 2 -> first_ex (Jun 29) > start (Jun 28) -> Ok (negative ex-coupon on Jun 29)!
    let sched_short = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::June, 1),
                None,
                usd_i(250),
                CFKind::Fixed,
                0.4,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::June, 1),
                    DayCount::Act365F,
                    None,
                    valid_ctx.clone(),
                )
                .expect("normal acc"),
            )
            .build()
            .expect("normal coupon"),
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(10),
                CFKind::Stub,
                3.0 / 365.0,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::June, 28),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    valid_ctx,
                )
                .expect("short acc"),
            )
            .build()
            .expect("short stub"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("short coupon schedule");

    for bad_ex_days in [7_u32, 3_u32] {
        let cfg_bad = AccrualConfig {
            ex_coupon: Some(ExCouponRule {
                days_before_coupon: bad_ex_days,
                calendar_id: None,
            }),
            frequency: None,
        };
        let idx_short = AccrualIndex::build(&sched_short, &cfg_bad)
            .expect("build MUST defer short-coupon ex error");
        assert!(
            assert_accrual_bit_exact(&sched_short, &cfg_bad, d(2025, Month::April, 1)).amount()
                > 0.0
        );
        assert_eq!(
            assert_accrual_bit_exact(&sched_short, &cfg_bad, d(2025, Month::July, 1)).amount(),
            0.0
        );
        let err_short = assert_accrual_error_exact(
            &sched_short,
            &idx_short,
            &cfg_bad,
            d(2025, Month::June, 29),
        );
        assert!(
            err_short.contains("2025-06-28"),
            "days={bad_ex_days}: expected coupon start in error: {err_short}"
        );
    }

    // Exact valid boundary: days_before_coupon = 2 -> first_ex = Jun 29 > start (Jun 28) -> Ok!
    let cfg_2d = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 2,
            calendar_id: None,
        }),
        frequency: None,
    };
    let ex_ok = assert_accrual_bit_exact(&sched_short, &cfg_2d, d(2025, Month::June, 29));
    // Jun 29 is ex-coupon (2 days left out of 3): accrued = -10 * (2/3) = -20/3!
    assert!(
        (ex_ok.amount() - (-20.0 / 3.0)).abs() < 1e-12,
        "expected -20/3 on first_ex == Jun 29, got {}",
        ex_ok.amount()
    );
}

#[test]
fn tier2_accrual_ex_coupon_max_days_boundary_366_vs_367() {
    let pay = d(2025, Month::March, 1);

    // 366 calendar days succeeds (exact leap-year span back to 2024-02-29!).
    let r366 = ExCouponRule {
        days_before_coupon: 366,
        calendar_id: None,
    };
    assert_eq!(
        r366.ex_date(pay).expect("366 ok"),
        d(2024, Month::February, 29)
    );

    // 367 calendar days fails mentioning 366.
    let r367 = ExCouponRule {
        days_before_coupon: 367,
        calendar_id: None,
    };
    assert_validation_err_contains(r367.ex_date(pay), "366");

    // 0 days: ex_date == payment_date and is_ex_coupon is always false.
    let r0 = ExCouponRule {
        days_before_coupon: 0,
        calendar_id: None,
    };
    assert_eq!(r0.ex_date(pay).expect("0 ok"), pay);
    assert!(
        !r0.is_ex_coupon(pay, pay - Duration::days(1))
            .expect("day before")
    );
    assert!(!r0.is_ex_coupon(pay, pay).expect("on pay"));

    // Date::MIN subtraction underflow returns Validation error instead of panicking.
    let r1 = ExCouponRule {
        days_before_coupon: 1,
        calendar_id: None,
    };
    assert_validation_err_contains(r1.ex_date(Date::MIN), "ex-date");
}

#[test]
fn tier2_accrual_eager_build_errors() {
    let issue = d(2025, Month::January, 1);
    let pay = d(2025, Month::July, 1);
    let acc = CashFlowAccrual::new(
        issue,
        pay,
        DayCount::Act365F,
        None,
        DayCountContextState::default(),
    )
    .expect("acc");
    let cfg = AccrualConfig::default();

    // 1. Mixed coupon currencies (including 0 EUR mixed with 100 USD!) fail eagerly at build & direct.
    for eur_amt in [dec!(100), dec!(0)] {
        let mixed = CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(pay, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                    .with_accrual(acc.clone())
                    .build()
                    .expect("usd"),
                CashFlowParams::new(
                    pay,
                    None,
                    money_dec(eur_amt, Currency::EUR),
                    CFKind::Fixed,
                    0.5,
                    Some(0.05),
                )
                .with_accrual(acc.clone())
                .build()
                .expect("eur"),
            ],
            Notional::par(0.0, Currency::USD).expect("zero"),
            DayCount::Act365F,
            CashFlowMeta {
                untracked_principal: true,
                ..Default::default()
            },
        )
        .expect("mixed untracked");
        // Canonical schedule order places EUR before USD, so CurrencyMismatch expects EUR and sees USD.
        assert_currency_mismatch(
            AccrualIndex::build(&mixed, &cfg),
            Currency::EUR,
            Currency::USD,
        );
        assert_currency_mismatch(
            accrued_interest_amount(&mixed, d(2025, Month::April, 1), &cfg),
            Currency::EUR,
            Currency::USD,
        );
    }

    // 2. Cash coupon missing CashFlowAccrual fails eagerly at build & direct —
    //    EVEN when amount == 0 USD OR accrual_factor == 0.0!
    for (amt, af) in [(usd_i(100), 0.5), (usd_i(0), 0.5), (usd_i(100), 0.0)] {
        let missing_acc = CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(pay, None, amt, CFKind::Fixed, af, Some(0.05))
                    .build()
                    .expect("no accrual"),
            ],
            Notional::par(10_000.0, Currency::USD).expect("par"),
            DayCount::Act365F,
            CashFlowMeta::default(),
        )
        .expect("sched");
        assert_validation_err_contains(AccrualIndex::build(&missing_acc, &cfg), "accrual");
        assert_validation_err_contains(
            accrued_interest_amount(&missing_acc, d(2025, Month::April, 1), &cfg),
            "accrual",
        );
    }

    // 3. AccrualConfig rejects unknown JSON fields (deny_unknown_fields).
    let bad_cfg_json = r#"{"ex_coupon": null, "extra_field": true}"#;
    assert_serde_err_contains(
        serde_json::from_str::<AccrualConfig>(bad_cfg_json),
        "unknown field",
    );

    // 4. Direct single-query `accrued_interest_amount` MUST NOT skip past or future inactive
    //    coupons before validating currency consistency and required accrual metadata!
    let pay1 = d(2025, Month::July, 1);
    let pay2 = d(2026, Month::January, 1);
    let as_of_h1 = d(2025, Month::April, 1);
    let as_of_h2 = d(2025, Month::October, 1);
    let acc_h1 = CashFlowAccrual::new(
        issue,
        pay1,
        DayCount::Act365F,
        None,
        DayCountContextState::default(),
    )
    .expect("acc h1");
    let acc_h2 = CashFlowAccrual::new(
        pay1,
        pay2,
        DayCount::Act365F,
        None,
        DayCountContextState::default(),
    )
    .expect("acc h2");

    // (4a) Past wrong-currency coupon (EUR on 2025-07-01) + active USD coupon (2026-01-01),
    //      queried at as_of = 2025-10-01 -> BOTH fail with CurrencyMismatch { expected: EUR, actual: USD }!
    let past_wrong_ccy = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                pay1,
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_h1.clone())
            .build()
            .expect("past eur"),
            CashFlowParams::new(pay2, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(acc_h2.clone())
                .build()
                .expect("active usd"),
        ],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("past wrong ccy untracked");
    let idx_past_ccy = AccrualIndex::build(&past_wrong_ccy, &cfg);
    let dir_past_ccy = accrued_interest_amount(&past_wrong_ccy, as_of_h2, &cfg);
    let idx_past_ccy_msg = idx_past_ccy
        .as_ref()
        .expect_err("index past ccy")
        .to_string();
    let dir_past_ccy_msg = dir_past_ccy
        .as_ref()
        .expect_err("direct past ccy")
        .to_string();
    assert_eq!(idx_past_ccy_msg, dir_past_ccy_msg);
    assert_currency_mismatch(idx_past_ccy, Currency::EUR, Currency::USD);
    assert_currency_mismatch(dir_past_ccy, Currency::EUR, Currency::USD);

    // (4b) Past missing-accrual coupon (2025-07-01, accrual: None) + active valid coupon (2026-01-01),
    //      queried at as_of = 2025-10-01 -> BOTH fail eagerly with exact Validation error parity!
    let past_missing_acc = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(pay1, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .build()
                .expect("past missing acc"),
            CashFlowParams::new(pay2, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(acc_h2.clone())
                .build()
                .expect("active valid acc"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("past missing acc sched");
    let idx_past_acc = AccrualIndex::build(&past_missing_acc, &cfg);
    let dir_past_acc = accrued_interest_amount(&past_missing_acc, as_of_h2, &cfg);
    assert_eq!(
        idx_past_acc
            .as_ref()
            .expect_err("index past acc")
            .to_string(),
        dir_past_acc
            .as_ref()
            .expect_err("direct past acc")
            .to_string()
    );
    assert_validation_err_contains(idx_past_acc, "accrual");
    assert_validation_err_contains(dir_past_acc, "accrual");

    // (4c) Future inactive wrong-currency coupon (EUR on 2026-01-01) paired with active USD coupon
    //      [Jan 1, Jul 1), queried at as_of = 2025-04-01 -> BOTH fail eagerly with exact text parity!
    let future_wrong_ccy = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(pay1, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(acc_h1.clone())
                .build()
                .expect("active usd"),
            CashFlowParams::new(
                pay2,
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_h2)
            .build()
            .expect("future eur"),
        ],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("future wrong ccy untracked");
    let idx_fut_ccy = AccrualIndex::build(&future_wrong_ccy, &cfg);
    let dir_fut_ccy = accrued_interest_amount(&future_wrong_ccy, as_of_h1, &cfg);
    assert_eq!(
        idx_fut_ccy
            .as_ref()
            .expect_err("index future ccy")
            .to_string(),
        dir_fut_ccy
            .as_ref()
            .expect_err("direct future ccy")
            .to_string()
    );
    assert_currency_mismatch(idx_fut_ccy, Currency::USD, Currency::EUR);
    assert_currency_mismatch(dir_fut_ccy, Currency::USD, Currency::EUR);

    // (4d) Future inactive missing-accrual coupon (2026-01-01, accrual: None) paired with active
    //      valid USD coupon [Jan 1, Jul 1), queried at as_of = 2025-04-01 -> BOTH fail eagerly!
    let future_missing_acc = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(pay1, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(acc_h1.clone())
                .build()
                .expect("active valid acc"),
            CashFlowParams::new(pay2, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .build()
                .expect("future missing acc"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("future missing acc sched");
    let idx_fut_acc = AccrualIndex::build(&future_missing_acc, &cfg);
    let dir_fut_acc = accrued_interest_amount(&future_missing_acc, as_of_h1, &cfg);
    assert_eq!(
        idx_fut_acc
            .as_ref()
            .expect_err("index future acc")
            .to_string(),
        dir_fut_acc
            .as_ref()
            .expect_err("direct future acc")
            .to_string()
    );
    assert_validation_err_contains(idx_fut_acc, "accrual");
    assert_validation_err_contains(dir_fut_acc, "accrual");

    // 5. Post-maturity (and pre-issue / on-payment) coupon currency inheritance:
    //    Untracked schedule with Notional(0 USD) and a single 100 EUR coupon [Jan 1, Jul 1)
    //    paid 2025-07-01 MUST return Money::zero(Currency::EUR) (NOT USD!) when queried after maturity!
    let eur_coupon_usd_notional = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                pay1,
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_h1)
            .build()
            .expect("eur coupon"),
        ],
        Notional::par(0.0, Currency::USD).expect("zero usd notional"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("eur coupon on usd notional");
    let eur_idx = AccrualIndex::build(&eur_coupon_usd_notional, &cfg).expect("eur index");
    assert_eq!(eur_idx.get_currency(), Currency::EUR);
    for q in [d(2024, Month::December, 15), pay1, as_of_h2] {
        let got = assert_accrual_bit_exact(&eur_coupon_usd_notional, &cfg, q);
        assert_eq!(
            got,
            Money::zero(Currency::EUR),
            "inactive/post-maturity query on {q} must inherit coupon currency EUR, not notional USD"
        );
        assert_eq!(got.currency(), Currency::EUR);
        assert_eq!(got.amount().to_bits(), 0.0_f64.to_bits());
    }
}

#[test]
fn tier2_accrual_bus252_calendar_and_bus_basis_plumbing() {
    let start = d(2025, Month::January, 1);
    let end = d(2025, Month::July, 1);
    let usny = calendar_by_id_strict("usny").expect("usny calendar");
    let wknd = calendar_by_id_strict("weekends_only").expect("weekends_only calendar");
    let cfg = AccrualConfig::default();

    let mk_bus252 = |cal_id: &str, bus_basis: Option<u16>| {
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(end, None, usd_i(1000), CFKind::Fixed, 0.5, Some(0.05))
                    .with_accrual(
                        CashFlowAccrual::new(
                            start,
                            end,
                            DayCount::Bus252,
                            None,
                            DayCountContextState::new(
                                Some(cal_id.into()),
                                None,
                                bus_basis,
                                None,
                                None,
                            )
                            .expect("bus252 ctx"),
                        )
                        .expect("bus252 accrual"),
                    )
                    .build()
                    .expect("bus252 coupon"),
            ],
            Notional::par(40_000.0, Currency::USD).expect("par"),
            DayCount::Bus252,
            CashFlowMeta::default(),
        )
        .expect("bus252 sched")
    };

    let sched_usny_250 = mk_bus252("usny", Some(250));
    let sched_usny_252 = mk_bus252("usny", None); // defaults bus_basis -> 252
    let sched_wknd_250 = mk_bus252("weekends_only", Some(250));

    let b_tot_usny = usny.count_business_days(start, end).expect("usny total");
    let b_tot_wknd = wknd.count_business_days(start, end).expect("wknd total");
    assert!(
        b_tot_usny < b_tot_wknd,
        "USNY must have fewer business days than weekends_only ({b_tot_usny} vs {b_tot_wknd})"
    );

    let exact_bus252_oracle = |b_part: i32, b_tot: i32, basis: f64| -> f64 {
        let dc_elapsed = f64::from(b_part) / basis;
        let dc_total = f64::from(b_tot) / basis;
        let elapsed = 0.5 * dc_elapsed / dc_total;
        1000.0 * (elapsed / 0.5)
    };

    // Query across USNY holiday-spanning pairs: New Year's (Jan 1), MLK Day (Jan 20),
    // Presidents' Day (Feb 17), Memorial Day (May 26), and Juneteenth (Jun 19).
    // On USNY, each holiday adds 0 business days (accrual stays flat from holiday to day+1),
    // whereas weekends_only strictly advances across every weekday holiday!
    let holiday_pairs = [
        (d(2025, Month::January, 1), d(2025, Month::January, 2)),
        (d(2025, Month::January, 20), d(2025, Month::January, 21)),
        (d(2025, Month::February, 17), d(2025, Month::February, 18)),
        (d(2025, Month::May, 26), d(2025, Month::May, 27)),
        (d(2025, Month::June, 19), d(2025, Month::June, 20)),
    ];
    for (hol, next_day) in holiday_pairs {
        let usny_hol = assert_accrual_bit_exact(&sched_usny_250, &cfg, hol);
        let usny_next = assert_accrual_bit_exact(&sched_usny_250, &cfg, next_day);
        assert_eq!(
            usny_hol.amount().to_bits(),
            usny_next.amount().to_bits(),
            "USNY Bus252 accrual must stay flat across holiday {hol} -> {next_day}"
        );

        let wknd_hol = assert_accrual_bit_exact(&sched_wknd_250, &cfg, hol);
        let wknd_next = assert_accrual_bit_exact(&sched_wknd_250, &cfg, next_day);
        assert!(
            wknd_next.amount() > wknd_hol.amount(),
            "weekends_only Bus252 accrual must advance across weekday holiday {hol} -> {next_day}"
        );

        for q in [hol, next_day] {
            let b_u = usny.count_business_days(start, q).expect("usny partial");
            let b_w = wknd.count_business_days(start, q).expect("wknd partial");
            let u250 = assert_accrual_bit_exact(&sched_usny_250, &cfg, q);
            let u252 = assert_accrual_bit_exact(&sched_usny_252, &cfg, q);
            let w250 = assert_accrual_bit_exact(&sched_wknd_250, &cfg, q);
            assert_eq!(
                u250.amount().to_bits(),
                exact_bus252_oracle(b_u, b_tot_usny, 250.0).to_bits(),
                "usny/250 bit-exact oracle mismatch on {q}"
            );
            assert_eq!(
                u252.amount().to_bits(),
                exact_bus252_oracle(b_u, b_tot_usny, 252.0).to_bits(),
                "usny/252 bit-exact oracle mismatch on {q}"
            );
            assert_eq!(
                w250.amount().to_bits(),
                exact_bus252_oracle(b_w, b_tot_wknd, 250.0).to_bits(),
                "wknd/250 bit-exact oracle mismatch on {q}"
            );
            assert!(
                (u250.amount() - 1000.0 * f64::from(b_u) / f64::from(b_tot_usny)).abs() < 1e-12
            );
        }
    }

    // Confirm bus_basis: Some(250) vs None (252) actually produces distinct IEEE-754 rounding
    // on interior dates AND both match their respective bit-exact oracles, guarding against
    // dropping `bus_basis` when caching DayCountContext in AccrualIndex!
    let mut basis_ulp_diffs = 0usize;
    for off in 1..180_i64 {
        let q = start + Duration::days(off);
        let b_u = usny.count_business_days(start, q).expect("usny partial");
        let exp_250 = exact_bus252_oracle(b_u, b_tot_usny, 250.0);
        let exp_252 = exact_bus252_oracle(b_u, b_tot_usny, 252.0);
        if exp_250.to_bits() != exp_252.to_bits() {
            let got_250 = assert_accrual_bit_exact(&sched_usny_250, &cfg, q);
            let got_252 = assert_accrual_bit_exact(&sched_usny_252, &cfg, q);
            assert_eq!(got_250.amount().to_bits(), exp_250.to_bits());
            assert_eq!(got_252.amount().to_bits(), exp_252.to_bits());
            assert_ne!(got_250.amount().to_bits(), got_252.amount().to_bits());
            basis_ulp_diffs += 1;
        }
    }
    assert!(
        basis_ulp_diffs > 0,
        "Bus252 bus_basis=250 vs default 252 must exhibit at least one 1-ULP bit distinction"
    );
}

#[test]
fn tier2_accrual_three_active_coupons_neumaier_and_edge_cases() {
    let start = d(2025, Month::January, 1);
    let end = d(2025, Month::July, 1);
    let q_mid = d(2025, Month::April, 1); // Thirty360: 90/180 = 0.5 exact!

    // 1. 3 simultaneously active coupons guarding NeumaierAccumulator:
    //    Distinct payment dates (Jul 1, Jul 2, Jul 3) prevent merging and fix canonical order:
    //    [+2e16, +1.0, -2e16] * 0.5 = [+1e16, +0.5, -1e16].
    //    Neumaier returns exact 0.5 (0x3fe0000000000000); naive f64 += returns 0.0!
    let acc_30360 = CashFlowAccrual::new(
        start,
        end,
        DayCount::Thirty360,
        None,
        DayCountContextState::default(),
    )
    .expect("30/360 acc");
    let big_pos = Money::from_decimal_str("20000000000000000", Currency::USD).expect("+2e16");
    let big_neg = Money::from_decimal_str("-20000000000000000", Currency::USD).expect("-2e16");
    let neumaier_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                big_pos,
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_30360.clone())
            .build()
            .expect("c1 +2e16"),
            CashFlowParams::new(
                d(2025, Month::July, 2),
                None,
                usd_i(1),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_30360.clone())
            .build()
            .expect("c2 +1"),
            CashFlowParams::new(
                d(2025, Month::July, 3),
                None,
                big_neg,
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(acc_30360)
            .build()
            .expect("c3 -2e16"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Thirty360,
        CashFlowMeta::default(),
    )
    .expect("3-coupon neumaier sched");
    let got_neumaier = assert_accrual_bit_exact(&neumaier_sched, &AccrualConfig::default(), q_mid);
    assert_eq!(
        got_neumaier.amount().to_bits(),
        0.5_f64.to_bits(),
        "3-coupon Neumaier sum MUST be exact 0.5 (naive f64 += yields 0.0)"
    );

    // 2. Two segments sharing (payment_date, original_accrual, accrual_factor) whose amounts
    //    cancel to 0.0 (+100 & -100) paired with an invalid calendar AND invalid 367d ex-coupon:
    //    Both direct and indexed MUST merge segments BEFORE filtering zero-amount groups -> Ok(0.0)!
    let bad_cal_acc = CashFlowAccrual::new(
        start,
        end,
        DayCount::Act365F,
        None,
        DayCountContextState::new(Some("E2E-CANCELED-BAD-CAL".into()), None, None, None, None)
            .expect("ctx"),
    )
    .expect("bad cal acc");
    let canceled_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(end, None, usd_i(100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(bad_cal_acc.clone())
                .build()
                .expect("+100"),
            CashFlowParams::new(end, None, usd_i(-100), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(bad_cal_acc)
                .build()
                .expect("-100"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("canceled segments sched");
    let cfg_367 = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 367,
            calendar_id: None,
        }),
        frequency: None,
    };
    for cfg in [&AccrualConfig::default(), &cfg_367] {
        let got_zero = assert_accrual_bit_exact(&canceled_sched, cfg, q_mid);
        assert_eq!(got_zero.amount().to_bits(), 0.0_f64.to_bits());
    }

    // 3. AccrualConfig.frequency fallback when CashFlowAccrual has frequency: None (Act365L):
    //    Core Act365L uses denominator 366 when `coupon_end.year()` is a leap year and 365 otherwise.
    //    Verify BOTH direct & indexed paths agree bit-for-bit across `cfg.frequency` in
    //    `[None, Some(Annual), Some(SemiAnnual)]`, and verify the 1-ULP bit distinction at d = 1
    //    between a non-leap-ending 366-day period [2024-02-01, 2025-02-01) (denom 365) and a
    //    leap-ending 366-day period [2023-12-01, 2024-12-01) (denom 366)!
    let mk_act365l_no_freq = |s: Date, e: Date| {
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(e, None, usd_i(1000), CFKind::Fixed, 1.0, Some(0.05))
                    .with_accrual(
                        CashFlowAccrual::new(
                            s,
                            e,
                            DayCount::Act365L,
                            None,
                            DayCountContextState::new(
                                None,
                                None, // frequency: None -> falls back to AccrualConfig.frequency
                                None,
                                Some((s, e)),
                                None,
                            )
                            .expect("act365l ctx"),
                        )
                        .expect("act365l no freq"),
                    )
                    .build()
                    .expect("act365l coupon"),
            ],
            Notional::par(20_000.0, Currency::USD).expect("par"),
            DayCount::Act365L,
            CashFlowMeta::default(),
        )
        .expect("act365l sched")
    };
    let sched_end_2025 =
        mk_act365l_no_freq(d(2024, Month::February, 1), d(2025, Month::February, 1));
    let sched_end_2024 =
        mk_act365l_no_freq(d(2023, Month::December, 1), d(2024, Month::December, 1));
    let exp_d1_denom365: f64 = 1000.0 * ((1.0 / 365.0) / (366.0 / 365.0));
    let exp_d1_denom366: f64 = 1000.0 * ((1.0 / 366.0) / (366.0 / 366.0));
    assert_ne!(
        exp_d1_denom365.to_bits(),
        exp_d1_denom366.to_bits(),
        "sanity: denom 365 vs 366 differ by 1 ULP at d=1"
    );
    let expected_mid = 1000.0 * (182.0 / 366.0);
    for freq in [None, Some(Tenor::annual()), Some(Tenor::semi_annual())] {
        let cfg = AccrualConfig {
            ex_coupon: None,
            frequency: freq,
        };
        let d1_2025 = assert_accrual_bit_exact(&sched_end_2025, &cfg, d(2024, Month::February, 2));
        let d1_2024 = assert_accrual_bit_exact(&sched_end_2024, &cfg, d(2023, Month::December, 2));
        assert_eq!(d1_2025.amount().to_bits(), exp_d1_denom365.to_bits());
        assert_eq!(d1_2024.amount().to_bits(), exp_d1_denom366.to_bits());
        assert_ne!(d1_2025.amount().to_bits(), d1_2024.amount().to_bits());

        let mid = assert_accrual_bit_exact(&sched_end_2025, &cfg, d(2024, Month::August, 1));
        assert!(
            (mid.amount() - expected_mid).abs() < 1e-12,
            "Act365L fallback mid mismatch (freq={freq:?}): {} vs {expected_mid}",
            mid.amount()
        );
    }

    // Also verify coupon's retained `inputs.frequency` takes precedence over conflicting `cfg.frequency`!
    let isma_s = d(2025, Month::January, 1);
    let isma_e = d(2025, Month::July, 1);
    let isma_semi_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(isma_e, None, usd_i(1000), CFKind::Fixed, 0.5, Some(0.05))
                .with_accrual(
                    CashFlowAccrual::new(
                        isma_s,
                        isma_e,
                        DayCount::ActActIsma,
                        None,
                        DayCountContextState::new(
                            None,
                            Some(Tenor::semi_annual()),
                            None,
                            Some((isma_s, isma_e)),
                            None,
                        )
                        .expect("isma ctx"),
                    )
                    .expect("isma accrual"),
                )
                .build()
                .expect("isma coupon"),
        ],
        Notional::par(40_000.0, Currency::USD).expect("par"),
        DayCount::ActActIsma,
        CashFlowMeta::default(),
    )
    .expect("isma sched");
    let cfg_default = AccrualConfig::default();
    let cfg_override_q = AccrualConfig {
        ex_coupon: None,
        frequency: Some(Tenor::quarterly()),
    };
    let a_def = assert_accrual_bit_exact(&isma_semi_sched, &cfg_default, d(2025, Month::April, 1));
    let a_ovr =
        assert_accrual_bit_exact(&isma_semi_sched, &cfg_override_q, d(2025, Month::April, 1));
    assert_eq!(
        a_def.amount().to_bits(),
        a_ovr.amount().to_bits(),
        "coupon's own frequency must take precedence over AccrualConfig.frequency"
    );
}

#[test]
fn tier2_accrual_zero_factor_negative_coupon_and_descending_starts() {
    let ctx = DayCountContextState::default();

    // 1. accrual_factor == 0.0 yields literal 0.0 even when amount != 0.
    let zero_factor = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(100),
                CFKind::Fixed,
                0.0,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    ctx.clone(),
                )
                .expect("acc"),
            )
            .build()
            .expect("zero factor"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("zero factor sched");
    assert_eq!(
        assert_accrual_bit_exact(
            &zero_factor,
            &AccrualConfig::default(),
            d(2025, Month::April, 1)
        )
        .amount()
        .to_bits(),
        0.0_f64.to_bits()
    );

    // 2. Negative cash coupon accrues negatively cum-coupon and positively ex-coupon.
    let neg_coupon = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(-200),
                CFKind::Floating,
                181.0 / 365.0,
                Some(-0.02),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    Some(-0.02),
                    ctx.clone(),
                )
                .expect("acc"),
            )
            .build()
            .expect("neg coupon"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("neg sched");
    let ex_cfg = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 7,
            calendar_id: None,
        }),
        frequency: None,
    };
    assert!(
        assert_accrual_bit_exact(&neg_coupon, &ex_cfg, d(2025, Month::April, 1)).amount() < 0.0
    );
    assert!(
        assert_accrual_bit_exact(&neg_coupon, &ex_cfg, d(2025, Month::June, 26)).amount() > 0.0
    );

    // 3. Overlapping coupons with DESCENDING accrual_start dates:
    //    Payment Jun 1 starts May 1 (31d, $60); Payment Jul 1 starts Jan 1 (181d, $362).
    //    Assert EXACT analytical sums so dropping either coupon fails immediately!
    let desc_starts = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::June, 1),
                None,
                usd_i(60),
                CFKind::Fixed,
                31.0 / 365.0,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::May, 1),
                    d(2025, Month::June, 1),
                    DayCount::Act365F,
                    None,
                    ctx.clone(),
                )
                .expect("later start earlier pay"),
            )
            .build()
            .expect("c_early_pay"),
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(362),
                CFKind::Fixed,
                181.0 / 365.0,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    ctx,
                )
                .expect("earlier start later pay"),
            )
            .build()
            .expect("c_late_pay"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("descending starts schedule");

    let cfg = AccrualConfig::default();
    // On Mar 15 (73 days since Jan 1): only c_late_pay is active -> 362 * 73 / 181.
    let mar15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::March, 15));
    let exp_mar15 = 362.0 * 73.0 / 181.0;
    assert!(
        (mar15.amount() - exp_mar15).abs() < 1e-12,
        "mar15 mismatch: {} vs {exp_mar15}",
        mar15.amount()
    );
    // On May 15 (14d since May 1, 134d since Jan 1): BOTH coupons active -> 60*14/31 + 362*134/181!
    let may15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::May, 15));
    let exp_may15 = 60.0 * 14.0 / 31.0 + 362.0 * 134.0 / 181.0;
    assert!(
        (may15.amount() - exp_may15).abs() < 1e-12,
        "may15 mismatch: {} vs {exp_may15}",
        may15.amount()
    );
    // On Jun 15 (165d since Jan 1): only c_late_pay remains active -> 362 * 165 / 181.
    let jun15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::June, 15));
    let exp_jun15 = 362.0 * 165.0 / 181.0;
    assert!(
        (jun15.amount() - exp_jun15).abs() < 1e-12,
        "jun15 mismatch: {} vs {exp_jun15}",
        jun15.amount()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_accrual_direct_vs_indexed_bit_exact_and_monotonic(
        rate_bp in 50i64..=1200,
        notional_k in 10i64..=500,
        lag_days in 0i32..=5,
        ex_days in prop_oneof![Just(None), Just(Some(5u32))],
        query_offsets in prop::collection::vec(-5i64..=380, 5..=25),
    ) {
        let issue = d(2025, Month::January, 1);
        let mat = d(2026, Month::January, 1);
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(notional_k * 1_000), issue, mat)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: Decimal::new(rate_bp, 4),
                schedule: ScheduleParams {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: "weekends_only".into(),
                    stub: StubKind::None,
                    end_of_month: false,
                    payment_lag_days: lag_days,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
            });
        let sched = b.build(None).expect("sched");
        let cfg = AccrualConfig {
            ex_coupon: ex_days.map(|days| ExCouponRule { days_before_coupon: days, calendar_id: None }),
            frequency: None,
        };
        let index = AccrualIndex::build(&sched, &cfg).expect("index");

        for off in query_offsets {
            let as_of = issue + Duration::days(off);
            let direct = accrued_interest_amount(&sched, as_of, &cfg).expect("direct");
            let indexed = index.accrued_at(as_of).expect("indexed");
            prop_assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
        }

        // Single-coupon cum-coupon monotonicity & plateau check when ex_coupon is None and lag == 0.
        if ex_days.is_none() && lag_days == 0 {
            let mut prev = -1.0_f64;
            for day_off in [0i64, 15, 30, 60, 89] {
                let val = index.accrued_at(issue + Duration::days(day_off)).expect("q1").amount();
                prop_assert!(val >= prev - 1e-12);
                prev = val;
            }
            // Drops to 0 on exact Q1 payment date (Apr 1).
            prop_assert_eq!(index.accrued_at(d(2025, Month::April, 1)).expect("pay").amount(), 0.0);
        }
    }
}
