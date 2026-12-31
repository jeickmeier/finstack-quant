//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 4:
//! Accrual Engine (`accrued_interest`, `AccrualIndex`).

use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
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
    assert_accrual_bit_exact, assert_currency_mismatch, assert_validation_err_contains, d,
    money_dec, usd_i,
};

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
    let cfg = [];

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
            None,
            CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .expect("mixed untracked");
        // Canonical schedule order places EUR before USD, so CurrencyMismatch expects EUR and sees USD.
        assert_currency_mismatch(
            AccrualIndex::build(&mixed, Currency::EUR, &cfg),
            Currency::EUR,
            Currency::USD,
        );
        assert_currency_mismatch(
            accrued_interest(&mixed, d(2025, Month::April, 1), Currency::EUR, &cfg),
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
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: time::macros::date!(2020 - 01 - 01),
                balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD)
                    .expect("par"),
                through_date: time::macros::date!(2030 - 12 - 31),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .expect("sched");
        assert_validation_err_contains(
            AccrualIndex::build(
                &missing_acc,
                finstack_quant_core::currency::Currency::USD,
                &cfg,
            ),
            "accrual",
        );
        assert_validation_err_contains(
            accrued_interest(
                &missing_acc,
                d(2025, Month::April, 1),
                finstack_quant_core::currency::Currency::USD,
                &cfg,
            ),
            "accrual",
        );
    }

    // 4. Direct single-query `accrued_interest` MUST NOT skip past or future inactive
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
        None,
        CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
    )
    .expect("past wrong ccy untracked");
    let idx_past_ccy = AccrualIndex::build(&past_wrong_ccy, Currency::EUR, &cfg);
    let dir_past_ccy = accrued_interest(&past_wrong_ccy, as_of_h2, Currency::EUR, &cfg);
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("past missing acc sched");
    let idx_past_acc = AccrualIndex::build(
        &past_missing_acc,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
    let dir_past_acc = accrued_interest(
        &past_missing_acc,
        as_of_h2,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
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
        None,
        CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
    )
    .expect("future wrong ccy untracked");
    let idx_fut_ccy = AccrualIndex::build(
        &future_wrong_ccy,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
    let dir_fut_ccy = accrued_interest(
        &future_wrong_ccy,
        as_of_h1,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("future missing acc sched");
    let idx_fut_acc = AccrualIndex::build(
        &future_missing_acc,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
    let dir_fut_acc = accrued_interest(
        &future_missing_acc,
        as_of_h1,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    );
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
        None,
        CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
    )
    .expect("eur coupon on usd notional");
    let eur_idx =
        AccrualIndex::build(&eur_coupon_usd_notional, Currency::EUR, &cfg).expect("eur index");
    assert_eq!(eur_idx.get_currency(), Currency::EUR);
    for q in [d(2024, Month::December, 15), pay1, as_of_h2] {
        let got = eur_idx.get_accrued(q).expect("EUR query");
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
    let cfg = [];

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
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: time::macros::date!(2020 - 01 - 01),
                balance: finstack_quant_core::money::Money::new(40_000.0, Currency::USD)
                    .expect("par"),
                through_date: time::macros::date!(2030 - 12 - 31),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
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

    assert_eq!(b_tot_usny, 124);
    assert_eq!(b_tot_wknd, 129);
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
    }
    // 181 dates, tabulated offline with QuantLib 1.44.1 FederalReserve
    // and WeekendsOnly businessDaysBetween (start inclusive). For each
    // 250/252 basis, admit the shortest decimal prefix and full fractions,
    // divide with Python Decimal at 100 digits and restore once, ties even.
    // This pins the exact operator, including the binary64 presentation.
    let rows = include!("../fixtures/bus252.in");
    assert_eq!(rows.len(), 181);
    for (q, ny250, ny252, weekends250) in rows {
        for (sched, expected) in [
            (&sched_usny_250, ny250),
            (&sched_usny_252, ny252),
            (&sched_wknd_250, weekends250),
        ] {
            let amount = assert_accrual_bit_exact(sched, &cfg, q);
            assert_eq!(amount.amount(), expected, "accrued amount on {q}");
        }
    }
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("3-coupon neumaier sched");
    let got_neumaier = assert_accrual_bit_exact(&neumaier_sched, &[], q_mid);
    assert_eq!(
        got_neumaier.amount().to_bits(),
        0.5_f64.to_bits(),
        "3-coupon Neumaier sum MUST be exact 0.5 (naive f64 += yields 0.0)"
    );

    // Zero net cash cannot mask an invalid calendar on either parent.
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("canceled segments sched");
    for cfg in [&[][..], &[Some(Date::MIN), Some(Date::MIN)]] {
        let failure =
            AccrualIndex::build(&canceled_sched, Currency::USD, cfg).expect_err("invalid calendar");
        assert!(failure.to_string().contains("E2E-CANCELED-BAD-CAL"));
        assert_eq!(
            accrued_interest(&canceled_sched, q_mid, Currency::USD, cfg)
                .unwrap_err()
                .to_string(),
            failure.to_string()
        );
    }

    // 3. Act365L uses the coupon end year even with no explicit coupon frequency.
    // Two 366-day periods differ by 1 ULP on day one due to the contractual denominator.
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
                            DayCountContextState::new(None, None, None, Some((s, e)), None)
                                .expect("act365l ctx"),
                        )
                        .expect("act365l no freq"),
                    )
                    .build()
                    .expect("act365l coupon"),
            ],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: time::macros::date!(2020 - 01 - 01),
                balance: finstack_quant_core::money::Money::new(20_000.0, Currency::USD)
                    .expect("par"),
                through_date: time::macros::date!(2030 - 12 - 31),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .expect("act365l sched")
    };
    let sched_end_2025 =
        mk_act365l_no_freq(d(2024, Month::February, 1), d(2025, Month::February, 1));
    let sched_end_2024 =
        mk_act365l_no_freq(d(2023, Month::December, 1), d(2024, Month::December, 1));
    let exp_d1_denom365: f64 = 2.7322404371584694;
    let exp_d1_denom366: f64 = 2.73224043715847;
    assert_ne!(
        exp_d1_denom365.to_bits(),
        exp_d1_denom366.to_bits(),
        "sanity: denom 365 vs 366 differ by 1 ULP at d=1"
    );
    let expected_mid = 497.26775956284155;
    let cfg = [];
    let d1_2025 = assert_accrual_bit_exact(&sched_end_2025, &cfg, d(2024, Month::February, 2));
    let d1_2024 = assert_accrual_bit_exact(&sched_end_2024, &cfg, d(2023, Month::December, 2));
    assert_eq!(d1_2025.amount().to_bits(), exp_d1_denom365.to_bits());
    assert_eq!(d1_2024.amount().to_bits(), exp_d1_denom366.to_bits());
    assert_ne!(d1_2025.amount().to_bits(), d1_2024.amount().to_bits());

    let mid = assert_accrual_bit_exact(&sched_end_2025, &cfg, d(2024, Month::August, 1));
    assert!(
        (mid.amount() - expected_mid).abs() < 1e-12,
        "Act365L midpoint mismatch: {} vs {expected_mid}",
        mid.amount()
    );

    // ICMA uses the frequency stored on the original coupon.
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(40_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("isma sched");
    let accrued = assert_accrual_bit_exact(&isma_semi_sched, &cfg, d(2025, Month::April, 1));
    assert!((accrued.amount() - 497.23756906077347).abs() < 1e-12);
}

#[test]
fn tier2_accrual_zero_factor_negative_coupon_and_descending_starts() {
    let ctx = DayCountContextState::default();

    // 2. Negative cash coupon accrues negatively cum-coupon and positively ex-coupon.
    let neg_coupon = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(-200),
                CFKind::Floating,
                0.4958904109589041,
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("neg sched");
    let ex_cfg = [Some(d(2025, Month::June, 24))];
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
                0.08493150684931507,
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
                0.4958904109589041,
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("descending starts schedule");

    let cfg = [];
    // On Mar 15 (73 days since Jan 1): only c_late_pay is active -> 362 * 73 / 181.
    let mar15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::March, 15));
    let exp_mar15 = 146.0;
    assert!(
        (mar15.amount() - exp_mar15).abs() < 1e-12,
        "mar15 mismatch: {} vs {exp_mar15}",
        mar15.amount()
    );
    // On May 15 (14d since May 1, 134d since Jan 1): BOTH coupons active -> 60*14/31 + 362*134/181!
    let may15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::May, 15));
    let exp_may15 = 295.0967741935484;
    assert!(
        (may15.amount() - exp_may15).abs() < 1e-12,
        "may15 mismatch: {} vs {exp_may15}",
        may15.amount()
    );
    // On Jun 15 (165d since Jan 1): only c_late_pay remains active -> 362 * 165 / 181.
    let jun15 = assert_accrual_bit_exact(&desc_starts, &cfg, d(2025, Month::June, 15));
    let exp_jun15 = 330.0;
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
        notional in 10_000i64..=500_000,
        lag_days in 0i32..=5,
        ex_days in prop_oneof![Just(None), Just(Some(5u32))],
        query_offsets in prop::collection::vec(-5i64..=380, 5..=25),
    ) {
        let issue = d(2025, Month::January, 1);
        let mat = d(2026, Month::January, 1);
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(notional), issue, issue, mat).expect("valid principal").principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal).expect("valid principal exchange").amortization(finstack_quant_cashflows::builder::AmortizationSpec::None).expect("valid amortization")
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: Decimal::new(rate_bp, 4),
                schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: lag_days,
                    adjust_accrual_dates: false,
                }).expect("valid schedule conventions"),
            }).expect("valid fixed cf");
        let sched = b.build(None, None).expect("sched");
        let cfg = if ex_days.is_some() {
            [Some(d(2025,Month::March,27)),Some(d(2025,Month::June,26)),
             Some(d(2025,Month::September,26)),Some(d(2025,Month::December,27))]
        } else { [None;4] };
        let index = AccrualIndex::build(&sched, finstack_quant_core::currency::Currency::USD, &cfg).expect("index");

        for off in query_offsets {
            let as_of = issue + Duration::days(off);
            let direct = accrued_interest(&sched, as_of, finstack_quant_core::currency::Currency::USD, &cfg).expect("direct");
            let indexed = index.get_accrued(as_of).expect("indexed");
            prop_assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
        }

        // Single-coupon cum-coupon monotonicity & plateau check when ex_coupon is None and lag == 0.
        if ex_days.is_none() && lag_days == 0 {
            let mut prev = -1.0_f64;
            for day_off in [0i64, 15, 30, 60, 89] {
                let val = index.get_accrued(issue + Duration::days(day_off)).expect("q1").amount();
                prop_assert!(val >= prev - 1e-12);
                prev = val;
            }
            // Drops to 0 on exact Q1 payment date (Apr 1).
            prop_assert_eq!(index.get_accrued(d(2025, Month::April, 1)).expect("pay").amount(), 0.0);
        }
    }
}
