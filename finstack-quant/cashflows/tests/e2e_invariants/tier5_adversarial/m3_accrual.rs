//! Tier 5 adversarial regression tests for M3 Accrual Engine (`src/accrual/engine.rs`),
//! closing Challenger 1 `GAP-12`..`GAP-16`.

use finstack_quant_cashflows::accrual::{
    AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DayCount, DayCountContextState, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_accrual_bit_exact, assert_accrual_error_exact, assert_currency_mismatch, d, money_dec,
    usd_dec, usd_i,
};

// ---------------------------------------------------------------------------
// GAP-12: ActiveGroups::Inline -> Heap spill (>= 5 groups) + suffix_min tail
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap12_accrual_active_groups_heap_spill_and_suffix_min_tail() {
    let mut flows = Vec::new();
    // 8 simultaneously active coupon groups (4 payment dates × 2 distinct starts each),
    // with 2 flows per group so BOTH inline slots (0..4) and heap slots (4..8) exercise
    // `merge_or_push`! Plus 2 later non-overlapping coupons exercising `suffix_min_coupon_start`.
    let group_specs = [
        (d(2025, Month::January, 1), d(2025, Month::July, 1), 100_i64),
        (
            d(2025, Month::January, 15),
            d(2025, Month::July, 1),
            120_i64,
        ),
        (d(2025, Month::January, 2), d(2025, Month::July, 2), 140_i64),
        (
            d(2025, Month::January, 16),
            d(2025, Month::July, 2),
            160_i64,
        ),
        (d(2025, Month::January, 3), d(2025, Month::July, 3), 180_i64),
        (
            d(2025, Month::January, 17),
            d(2025, Month::July, 3),
            200_i64,
        ),
        (d(2025, Month::January, 4), d(2025, Month::July, 4), 220_i64),
        (
            d(2025, Month::January, 18),
            d(2025, Month::July, 4),
            240_i64,
        ),
    ];

    for (start, end, half_amt) in group_specs {
        let acc = CashFlowAccrual::new(
            start,
            end,
            DayCount::Act365F,
            None,
            DayCountContextState::default(),
        )
        .expect("acc");
        let yf = acc.year_fraction().expect("period accrual");
        // Two flows sharing identical `(original, payment_date)` -> merged into 1 group!
        flows.push(
            CashFlowParams::new(end, None, usd_i(half_amt), CFKind::Fixed, yf, Some(0.05))
                .with_accrual(acc.clone())
                .build()
                .expect("seg a"),
        );
        flows.push(
            CashFlowParams::new(end, None, usd_i(half_amt), CFKind::Fixed, yf, Some(0.05))
                .with_accrual(acc)
                .build()
                .expect("seg b"),
        );
    }

    // Two later non-overlapping trailing coupons (`suffix_min_coupon_start` tail partition).
    for (s, e) in [
        (d(2025, Month::August, 1), d(2026, Month::February, 1)),
        (d(2026, Month::February, 1), d(2026, Month::August, 1)),
    ] {
        let acc = CashFlowAccrual::new(
            s,
            e,
            DayCount::Act365F,
            None,
            DayCountContextState::default(),
        )
        .expect("trailing acc");
        let yf = acc.year_fraction().expect("trailing accrual");
        flows.push(
            CashFlowParams::new(e, None, usd_i(500), CFKind::Fixed, yf, Some(0.05))
                .with_accrual(acc)
                .build()
                .expect("trailing flow"),
        );
    }

    let sched = CashFlowSchedule::from_flows(
        flows,
        Notional::par(100_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..Default::default()
        },
    )
    .expect("8-group schedule");
    let cfg = AccrualConfig::default();

    for (query, expected) in [
        (d(2025, Month::January, 1), 0.0),
        (d(2025, Month::January, 18), 117.9422370728157),
        (d(2025, Month::April, 15), 1483.3704965759089),
        (d(2025, Month::June, 30), 2676.1584014291857),
        (d(2025, Month::July, 3), 914.6948092764746),
        (d(2025, Month::November, 1), 250.0),
    ] {
        let got = assert_accrual_bit_exact(&sched, &cfg, query);
        assert!(
            (got.amount() - expected).abs() < 1e-11,
            "query {query}: got {} expected {expected}",
            got.amount()
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-13: CalendarSlotRepr::Other (case alias, joint cal, deferred bad) + cache switch
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap13_accrual_calendar_slot_aliases_joint_cache_switching_and_debug() {
    // Consecutive coupon calendars switching across canonical, case-alias, joint,
    // canonical, deferred invalid, and canonical again without cache bleed.
    let specs: [(&str, Date, Date, DayCount); 6] = [
        (
            "usny",
            d(2025, Month::January, 1),
            d(2025, Month::March, 1),
            DayCount::Bus252,
        ),
        (
            "USNY",
            d(2025, Month::March, 1),
            d(2025, Month::May, 1),
            DayCount::Bus252,
        ),
        // May 2025 contains BOTH UK Early May Bank Holiday (May 5) & US Memorial Day (May 26)!
        (
            "usny+gblo",
            d(2025, Month::May, 1),
            d(2025, Month::July, 1),
            DayCount::Bus252,
        ),
        (
            "gblo",
            d(2025, Month::July, 1),
            d(2025, Month::September, 1),
            DayCount::Bus252,
        ),
        (
            "E2E-DEFERRED-BAD",
            d(2025, Month::September, 1),
            d(2025, Month::November, 1),
            DayCount::Act365F,
        ),
        (
            "usny",
            d(2025, Month::November, 1),
            d(2026, Month::January, 1),
            DayCount::Bus252,
        ),
    ];

    let mut flows = Vec::new();
    for (cal_id, start, end, dc) in specs {
        let ctx = DayCountContextState::new(Some(cal_id.into()), None, None, None, None)
            .expect("ctx stores raw id");
        let acc = CashFlowAccrual::new(start, end, dc, None, ctx).expect("acc");
        flows.push(
            CashFlowParams::new(end, None, usd_i(1000), CFKind::Fixed, 0.16, Some(0.06))
                .with_accrual(acc)
                .build()
                .expect("flow"),
        );
    }

    let sched = CashFlowSchedule::from_flows(
        flows,
        Notional::par(100_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..Default::default()
        },
    )
    .expect("calendar switching schedule");

    let cfg = AccrualConfig::default();
    let index = AccrualIndex::build(&sched, &cfg).expect("lazy build MUST succeed");

    // Verify `Debug` preserves exact raw calendar IDs.
    let dbg = format!("{index:?}");
    assert!(
        dbg.contains("\"USNY\""),
        "Debug must preserve raw USNY: {dbg}"
    );
    assert!(
        dbg.contains("\"usny+gblo\""),
        "Debug must preserve joint usny+gblo: {dbg}"
    );
    assert!(
        dbg.contains("\"E2E-DEFERRED-BAD\""),
        "Debug must preserve deferred invalid id: {dbg}"
    );

    // US Federal Reserve and UK bank closures counted independently.
    for (cal_id, query, expected) in [
        ("usny", d(2025, Month::February, 10), 650.0),
        ("USNY", d(2025, Month::April, 10), 651.1627906976744),
        ("usny+gblo", d(2025, Month::June, 10), 650.0),
        ("gblo", d(2025, Month::August, 10), 674.4186046511628),
        ("usny", d(2025, Month::December, 10), 625.0),
    ] {
        let got = assert_accrual_bit_exact(&sched, &cfg, query);
        assert!(
            (got.amount() - expected).abs() < 1e-11,
            "{cal_id} on {query}: got {} expected {expected}",
            got.amount()
        );
    }

    // Confirm `"usny+gblo"` is flat across BOTH UK Early May Bank Holiday (May 5) and US Memorial Day (May 26).
    let uk_hol_a = assert_accrual_bit_exact(&sched, &cfg, d(2025, Month::May, 5));
    let uk_hol_b = assert_accrual_bit_exact(&sched, &cfg, d(2025, Month::May, 6));
    assert_eq!(uk_hol_a.amount().to_bits(), uk_hol_b.amount().to_bits());

    let us_hol_a = assert_accrual_bit_exact(&sched, &cfg, d(2025, Month::May, 26));
    let us_hol_b = assert_accrual_bit_exact(&sched, &cfg, d(2025, Month::May, 27));
    assert_eq!(us_hol_a.amount().to_bits(), us_hol_b.amount().to_bits());

    // Confirm `"USNY"` matches lowercase `"usny"` bit-for-bit on identical calendar interval.
    let usny_upper_cal = calendar_by_id_strict("USNY").expect("USNY");
    let usny_lower_cal = calendar_by_id_strict("usny").expect("usny");
    assert_eq!(
        usny_upper_cal
            .count_business_days(d(2025, Month::March, 1), d(2025, Month::May, 1))
            .expect("upper"),
        usny_lower_cal
            .count_business_days(d(2025, Month::March, 1), d(2025, Month::May, 1))
            .expect("lower")
    );

    // Active invalid period MUST fail with identical error message.
    let err = assert_accrual_error_exact(&sched, &index, &cfg, d(2025, Month::October, 1));
    assert!(err.contains("E2E-DEFERRED-BAD"), "got: {err}");
}

// ---------------------------------------------------------------------------
// GAP-14: DecimalF64Cache Clinger boundary, signed keys, 8-slot wrap eviction
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap14_accrual_decimal_f64_cache_clinger_boundary_signs_and_eviction() {
    // 13 non-overlapping 30-day periods exercising:
    //  0: `2^53 * 10^-22` (exact Clinger bypass)
    //  1: `(2^53 + 1) * 10^-22` (cache slot 0)
    //  2: `1e-23` (scale == 23 -> cache slot 1)
    //  3: `+12345678901234567890 * 10^-24` (cache slot 2)
    //  4: `-12345678901234567890 * 10^-24` (sign-differing key -> cache slot 3)
    //  5..10: 6 distinct scale 25..28 values (fill slots 4..7, evict slots 0 & 1!)
    // 11: repeat of #1 `(2^53 + 1) * 10^-22` (was evicted -> re-insert)
    // 12: repeat of #7 (still cached -> cache hit!)
    // Independent Decimal face cash prorated over the first 15 of 30 ACT/365F
    // days. Half is exact in binary64, so keep the adjacent mantissas distinct.
    let cases = [
        (
            d(2025, Month::January, 1),
            d(2025, Month::January, 16),
            d(2025, Month::January, 31),
            Decimal::from_i128_with_scale(9_007_199_254_740_992, 22),
            4.503599627370496e-07,
        ),
        (
            d(2025, Month::January, 31),
            d(2025, Month::February, 15),
            d(2025, Month::March, 2),
            Decimal::from_i128_with_scale(9_007_199_254_740_993, 22),
            4.503599627370497e-07,
        ),
        (
            d(2025, Month::March, 2),
            d(2025, Month::March, 17),
            d(2025, Month::April, 1),
            Decimal::from_i128_with_scale(1, 23),
            5e-24,
        ),
        (
            d(2025, Month::April, 1),
            d(2025, Month::April, 16),
            d(2025, Month::May, 1),
            Decimal::from_i128_with_scale(12_345_678_901_234_567_890, 24),
            6.172839450617284e-06,
        ),
        (
            d(2025, Month::May, 1),
            d(2025, Month::May, 16),
            d(2025, Month::May, 31),
            Decimal::from_i128_with_scale(-12_345_678_901_234_567_890, 24),
            -6.172839450617284e-06,
        ),
        (
            d(2025, Month::May, 31),
            d(2025, Month::June, 15),
            d(2025, Month::June, 30),
            Decimal::from_i128_with_scale(111_111_111_111_111_111, 25),
            5.555555555555556e-09,
        ),
        (
            d(2025, Month::June, 30),
            d(2025, Month::July, 15),
            d(2025, Month::July, 30),
            Decimal::from_i128_with_scale(222_222_222_222_222_222, 26),
            1.111111111111111e-09,
        ),
        (
            d(2025, Month::July, 30),
            d(2025, Month::August, 14),
            d(2025, Month::August, 29),
            Decimal::from_i128_with_scale(333_333_333_333_333_333, 27),
            1.6666666666666666e-10,
        ),
        (
            d(2025, Month::August, 29),
            d(2025, Month::September, 13),
            d(2025, Month::September, 28),
            Decimal::from_i128_with_scale(444_444_444_444_444_444, 28),
            2.2222222222222222e-11,
        ),
        (
            d(2025, Month::September, 28),
            d(2025, Month::October, 13),
            d(2025, Month::October, 28),
            Decimal::from_i128_with_scale(555_555_555_555_555_555, 25),
            2.7777777777777777e-08,
        ),
        (
            d(2025, Month::October, 28),
            d(2025, Month::November, 12),
            d(2025, Month::November, 27),
            Decimal::from_i128_with_scale(666_666_666_666_666_666, 26),
            3.3333333333333334e-09,
        ),
        (
            d(2025, Month::November, 27),
            d(2025, Month::December, 12),
            d(2025, Month::December, 27),
            Decimal::from_i128_with_scale(9_007_199_254_740_993, 22),
            4.503599627370497e-07,
        ),
        (
            d(2025, Month::December, 27),
            d(2026, Month::January, 11),
            d(2026, Month::January, 26),
            Decimal::from_i128_with_scale(333_333_333_333_333_333, 27),
            1.6666666666666666e-10,
        ),
    ];
    let mut flows = Vec::with_capacity(cases.len());
    for &(start, _, end, amt, _) in &cases {
        let acc = CashFlowAccrual::new(
            start,
            end,
            DayCount::Act365F,
            None,
            DayCountContextState::default(),
        )
        .expect("acc");
        flows.push(
            CashFlowParams::new(
                end,
                None,
                usd_dec(amt),
                CFKind::Fixed,
                0.0821917808219178,
                None,
            )
            .with_accrual(acc)
            .build()
            .expect("flow"),
        );
    }

    let sched = CashFlowSchedule::from_flows(
        flows,
        Notional::par(100.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..Default::default()
        },
    )
    .expect("13-period cache schedule");
    let cfg = AccrualConfig::default();

    for (_, mid, _, _, expected) in cases {
        let got = assert_accrual_bit_exact(&sched, &cfg, mid);
        assert_eq!(got.currency(), Currency::USD);
        assert_eq!(got.amount(), expected, "midpoint {mid}");
    }
}

// ---------------------------------------------------------------------------
// GAP-15: 5-level error precedence interactions (P2 vs P3a, P3a vs P5, P3b vs P5, P2 vs P3b)
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap15_accrual_five_level_error_precedence_interactions() {
    let cfg_bad_ex = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 367,
            calendar_id: None,
        }),
    };
    let bad_cal_ctx = DayCountContextState::new(Some("E2E-BAD-CAL".into()), None, None, None, None)
        .expect("bad cal ctx");
    let valid_ctx = DayCountContextState::default();

    // Helper: assert BOTH `accrued_interest_amount` and `AccrualIndex::build` fail with identical text.
    let assert_build_and_direct_err_eq =
        |sched: &CashFlowSchedule, cfg: &AccrualConfig, as_of: Date| -> Error {
            let e_direct =
                accrued_interest_amount(sched, as_of, cfg).expect_err("direct should error");
            let e_build = AccrualIndex::build(sched, cfg).expect_err("build should error");
            assert_eq!(
                e_direct.to_string(),
                e_build.to_string(),
                "direct vs build error mismatch on {as_of}"
            );
            e_direct
        };

    // 1. Priority 2 (CurrencyMismatch) beats Priority 3a (missing accrual on row 0).
    let sched_p2_p3a = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::June, 1),
                None,
                usd_i(100),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .build()
            .expect("row 0 no accrual"),
            CashFlowParams::new(
                d(2025, Month::December, 1),
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::June, 1),
                    d(2025, Month::December, 1),
                    DayCount::Act365F,
                    None,
                    valid_ctx.clone(),
                )
                .expect("acc"),
            )
            .build()
            .expect("row 1 EUR"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("p2 vs p3a sched");
    let e1 = assert_build_and_direct_err_eq(
        &sched_p2_p3a,
        &AccrualConfig::default(),
        d(2025, Month::March, 1),
    );
    assert_currency_mismatch::<()>(Err(e1), Currency::USD, Currency::EUR);

    // 2. Priority 3a on an INACTIVE future coupon beats Priority 5 (active coupon with unknown cal + 367d ex).
    let sched_p3a_p5 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(100),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    bad_cal_ctx.clone(),
                )
                .expect("active bad cal"),
            )
            .build()
            .expect("active"),
            CashFlowParams::new(
                d(2026, Month::January, 1),
                None,
                usd_i(100),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .build()
            .expect("future missing accrual"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("p3a vs p5 sched");
    let e2 = assert_build_and_direct_err_eq(&sched_p3a_p5, &cfg_bad_ex, d(2025, Month::April, 1));
    match e2 {
        Error::Validation(msg) => assert!(
            msg.contains("requires its contractual accrual period"),
            "expected P3a missing-accrual message, got: {msg}"
        ),
        other => panic!("expected Validation(missing accrual), got: {other:?}"),
    }

    // Build an inactive past segmented coupon whose parent `Bus252` fails out-of-coverage in 1900 (P3b).
    let bus_usny_ctx =
        DayCountContextState::new(Some("usny".into()), None, None, None, None).expect("usny ctx");
    let parent_1900 = CashFlowAccrual::new(
        d(1900, Month::January, 1),
        d(1900, Month::July, 1),
        DayCount::Bus252,
        None,
        bus_usny_ctx.clone(),
    )
    .expect("parent 1900");
    let seg_1900 = CashFlowAccrual::new(
        d(1900, Month::January, 1),
        d(1900, Month::April, 1),
        DayCount::Bus252,
        None,
        bus_usny_ctx,
    )
    .expect("seg 1900")
    .with_coupon_period(&parent_1900)
    .expect("with parent 1900");

    // 3. Priority 3b on inactive past segmented coupon beats Priority 5 (active bad cal + 367d ex).
    let sched_p3b_p5 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(1900, Month::July, 1),
                None,
                usd_i(50),
                CFKind::Fixed,
                0.25,
                Some(0.05),
            )
            .with_accrual(seg_1900.clone())
            .build()
            .expect("past seg 1900"),
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(100),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    bad_cal_ctx,
                )
                .expect("active bad cal"),
            )
            .build()
            .expect("active"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("p3b vs p5 sched");
    let e3 = assert_build_and_direct_err_eq(&sched_p3b_p5, &cfg_bad_ex, d(2025, Month::April, 1));
    let e3_msg = e3.to_string().to_lowercase();
    assert!(
        e3_msg.contains("does not support") || e3_msg.contains("coverage"),
        "P3b Bus252 out-of-coverage error must beat P5 calendar/ex-coupon error, got: {e3}"
    );
    assert!(
        !e3_msg.contains("e2e-bad-cal") && !e3_msg.contains("367"),
        "P3b out-of-coverage error must beat P5 calendar/ex-coupon error, got: {e3}"
    );

    // 4. Priority 2 (CurrencyMismatch) beats Priority 3b (inactive past segmented coupon error).
    let sched_p2_p3b = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(1900, Month::July, 1),
                None,
                usd_i(50),
                CFKind::Fixed,
                0.25,
                Some(0.05),
            )
            .with_accrual(seg_1900)
            .build()
            .expect("past seg 1900"),
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Fixed,
                0.5,
                Some(0.05),
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    valid_ctx,
                )
                .expect("eur acc"),
            )
            .build()
            .expect("eur flow"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("p2 vs p3b sched");
    let e4 = assert_build_and_direct_err_eq(
        &sched_p2_p3b,
        &AccrualConfig::default(),
        d(2025, Month::April, 1),
    );
    assert_currency_mismatch::<()>(Err(e4), Currency::USD, Currency::EUR);
}

// ---------------------------------------------------------------------------
// GAP-16: All 14 DayCounts, Bus252 error recheck, multi_period lag, ex_coupon
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap16_accrual_all_14_daycounts_bus252_recheck_multi_period_lag_and_ex_coupon() {
    // QuantLib 1.43 day counts, with actual-day proration for OneOne and
    // coupon-end year for ACT/365L. For each ordinary and termination case,
    // record the long fraction, 30 November accrual, leap stub fraction and
    // stub cash at accrual end. Italian and NL/365 give a zero-day leap stub.
    let all_day_counts = [
        (DayCount::OneOne, [(1.0, 502.7624309392266, 1.0, 1000.0); 2]),
        (
            DayCount::Act360,
            [(
                0.5027777777777778,
                502.76243093922653,
                0.002777777777777778,
                1000.0,
            ); 2],
        ),
        (
            DayCount::Act365F,
            [(
                0.4958904109589041,
                502.7624309392265,
                0.0027397260273972603,
                1000.0,
            ); 2],
        ),
        (
            DayCount::Act365L,
            [(
                0.4958904109589041,
                502.7624309392265,
                0.00273224043715847,
                1000.0,
            ); 2],
        ),
        (
            DayCount::Thirty360,
            [(
                0.49444444444444446,
                505.61797752808985,
                0.002777777777777778,
                1000.0,
            ); 2],
        ),
        (
            DayCount::Thirty360Isda,
            [(
                0.49444444444444446,
                505.61797752808985,
                0.002777777777777778,
                1000.0,
            ); 2],
        ),
        (
            DayCount::ThirtyE360,
            [(
                0.49444444444444446,
                505.61797752808985,
                0.002777777777777778,
                1000.0,
            ); 2],
        ),
        (
            DayCount::ThirtyE360Isda,
            [
                (0.5, 500.0, 0.005555555555555556, 1000.0),
                (
                    0.49444444444444446,
                    505.61797752808985,
                    0.002777777777777778,
                    1000.0,
                ),
            ],
        ),
        (DayCount::Thirty360It, [(0.5, 500.0, 0.0, 0.0); 2]),
        (
            DayCount::Nl365,
            [(0.4958904109589041, 502.7624309392265, 0.0, 0.0); 2],
        ),
        (
            DayCount::ActAct,
            [(
                0.4949696833595329,
                502.32143127202346,
                0.0027322404371585285,
                1000.0,
            ); 2],
        ),
        (
            DayCount::ActActIsma,
            [(0.5, 502.7624309392266, 0.0027472527472527475, 1000.0); 2],
        ),
        (
            DayCount::ActActAfb,
            [(
                0.4958904109589041,
                502.7624309392265,
                0.0027397260273972603,
                1000.0,
            ); 2],
        ),
        (
            DayCount::Bus252,
            [(
                0.4801587301587302,
                504.1322314049587,
                0.003968253968253968,
                1000.0,
            ); 2],
        ),
    ];
    let cfg = AccrualConfig::default();

    for (dc, references) in all_day_counts {
        for (term, (long_yf, november, short_yf, short_cash)) in
            [Some(false), Some(true)].into_iter().zip(references)
        {
            for (start, end, interior, pay, lag_mid, expected_yf, partial, full) in [
                (
                    d(2024, Month::August, 31),
                    d(2025, Month::February, 28),
                    d(2024, Month::November, 30),
                    d(2025, Month::March, 3),
                    d(2025, Month::March, 1),
                    long_yf,
                    november,
                    1000.0,
                ),
                (
                    d(2024, Month::February, 28),
                    d(2024, Month::February, 29),
                    d(2024, Month::February, 28),
                    d(2024, Month::March, 3),
                    d(2024, Month::March, 1),
                    short_yf,
                    0.0,
                    short_cash,
                ),
            ] {
                let cal = (dc == DayCount::Bus252).then(|| "usny".to_string());
                let freq =
                    matches!(dc, DayCount::ActActIsma | DayCount::Act365L).then(Tenor::semi_annual);
                let cp = if dc == DayCount::ActActIsma && end == d(2024, Month::February, 29) {
                    Some((d(2024, Month::February, 28), d(2024, Month::August, 28)))
                } else if matches!(dc, DayCount::ActActIsma | DayCount::Act365L) {
                    Some((start, end))
                } else {
                    None
                };
                let ctx = DayCountContextState::new(cal, freq, None, cp, term).expect("ctx");
                let acc = CashFlowAccrual::new(start, end, dc, None, ctx).expect("acc");
                let total_yf = acc.year_fraction().expect("yf");
                assert!(
                    (total_yf - expected_yf).abs() < 1e-14,
                    "{dc:?} {start}..{end}, term={term:?}: {total_yf} vs {expected_yf}"
                );
                let sched = CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(pay, None, usd_i(1000), CFKind::Fixed, total_yf, None)
                            .with_accrual(acc)
                            .build()
                            .expect("flow"),
                    ],
                    Notional::par(100_000.0, Currency::USD).expect("par"),
                    dc,
                    CashFlowMeta::default(),
                )
                .expect("sched");

                for (q, expected) in [
                    (start, 0.0),
                    (interior, partial),
                    (end, full),
                    (lag_mid, full),
                    (pay, 0.0),
                ] {
                    let got = assert_accrual_bit_exact(&sched, &cfg, q);
                    assert!(
                        (got.amount() - expected).abs() < 1e-11,
                        "{dc:?} {start}..{end} term={term:?} on {q} expected {expected}, got {}",
                        got.amount()
                    );
                }
            }
        }
    }

    // 2. `Bus252` out-of-coverage error re-check (`engine.rs:1184-1190`):
    //    `jpto` supports 1970-01-01..=2150-12-31, so:
    //    - `[1900-01-01, 1900-07-01)` fails on `year_fraction(start, start)` re-check,
    //    - `[2025-01-01, 2200-01-01)` queried at `2160-01-01` has valid `start` and out-of-coverage `elapsed_end`!
    for (cal_id, s, e, q) in [
        (
            "usny",
            d(1900, Month::January, 1),
            d(1900, Month::July, 1),
            d(1900, Month::April, 1),
        ),
        (
            "jpto",
            d(2025, Month::January, 1),
            d(2200, Month::January, 1),
            d(2160, Month::January, 1),
        ),
    ] {
        let ctx = DayCountContextState::new(Some(cal_id.into()), None, None, None, None)
            .expect("cal ctx");
        let acc = CashFlowAccrual::new(s, e, DayCount::Bus252, None, ctx).expect("bus acc");
        let sched = CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(e, None, usd_i(500), CFKind::Fixed, 0.5, None)
                    .with_accrual(acc)
                    .build()
                    .expect("bus flow"),
            ],
            Notional::par(10_000.0, Currency::USD).expect("par"),
            DayCount::Bus252,
            CashFlowMeta::default(),
        )
        .expect("bus out-of-coverage sched");
        let idx = AccrualIndex::build(&sched, &cfg).expect("lazy build");
        let err_str = assert_accrual_error_exact(&sched, &idx, &cfg, q);
        assert!(
            err_str.contains("does not support") || err_str.contains("coverage"),
            "Bus252 out-of-coverage must return concrete error, got: {err_str}"
        );
    }

    // 3. Multi-period `nominal_dates` ICMA stub `[2025-01-15, 2025-10-15)` paid `2025-10-20`
    //    queried strictly on `end` and lag (`elapsed_end == end`, `engine.rs:1095-1096`).
    let multi_ctx =
        DayCountContextState::new(None, Some(Tenor::quarterly()), None, None, None).expect("mctx");
    let multi_acc = CashFlowAccrual::from_nominal_dates(
        d(2025, Month::January, 15),
        d(2025, Month::October, 15),
        DayCount::ActActIsma,
        None,
        multi_ctx,
        vec![
            d(2025, Month::January, 15),
            d(2025, Month::April, 15),
            d(2025, Month::July, 15),
            d(2025, Month::October, 15),
        ],
    )
    .expect("multi_acc");
    let multi_yf = multi_acc.year_fraction().expect("multi yf");
    let multi_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::October, 20),
                None,
                usd_i(750),
                CFKind::Fixed,
                multi_yf,
                None,
            )
            .with_accrual(multi_acc)
            .build()
            .expect("multi flow"),
        ],
        Notional::par(100_000.0, Currency::USD).expect("par"),
        DayCount::ActActIsma,
        CashFlowMeta::default(),
    )
    .expect("multi sched");
    for q in [d(2025, Month::October, 15), d(2025, Month::October, 18)] {
        let got = assert_accrual_bit_exact(&multi_sched, &cfg, q);
        assert!(
            (got.amount() - 750.0).abs() < 1e-11,
            "multi_period lag {q} must equal full coupon 750, got {}",
            got.amount()
        );
    }

    // 4a. `ex_date_with_cached_cal`: `days_before_coupon: 0` with unknown `calendar_id`
    //     MUST still fail calendar lookup!
    let simple_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::July, 1),
                None,
                usd_i(250),
                CFKind::Fixed,
                0.5,
                None,
            )
            .with_accrual(
                CashFlowAccrual::new(
                    d(2025, Month::January, 1),
                    d(2025, Month::July, 1),
                    DayCount::Act365F,
                    None,
                    DayCountContextState::default(),
                )
                .expect("acc"),
            )
            .build()
            .expect("f"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("simple sched");
    let cfg_zero_bad_cal = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 0,
            calendar_id: Some("BAD_EX_CAL".into()),
        }),
    };
    let idx_zero_bad = AccrualIndex::build(&simple_sched, &cfg_zero_bad_cal).expect("lazy build");
    let err_zero_bad = assert_accrual_error_exact(
        &simple_sched,
        &idx_zero_bad,
        &cfg_zero_bad_cal,
        d(2025, Month::April, 1),
    );
    assert!(
        err_zero_bad.contains("BAD_EX_CAL"),
        "0-day ex-coupon must still reject unknown calendar: {err_zero_bad}"
    );
    match accrued_interest_amount(&simple_sched, d(2025, Month::April, 1), &cfg_zero_bad_cal) {
        Err(Error::Input(InputError::CalendarNotFound { requested, .. })) => {
            assert_eq!(requested, "BAD_EX_CAL");
        }
        other => panic!("expected InputError::CalendarNotFound for BAD_EX_CAL, got: {other:?}"),
    }

    // 4b. `Date::MIN` subtraction underflow (`engine.rs:1058-1062`).
    let min_end = Date::MIN + Duration::days(10);
    let min_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                min_end,
                None,
                usd_i(100),
                CFKind::Fixed,
                0.0273972602739726,
                None,
            )
            .with_accrual(
                CashFlowAccrual::new(
                    Date::MIN,
                    min_end,
                    DayCount::Act365F,
                    None,
                    DayCountContextState::default(),
                )
                .expect("min acc"),
            )
            .build()
            .expect("min flow"),
        ],
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("min sched");
    let cfg_underflow = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 20,
            calendar_id: None,
        }),
    };
    let idx_underflow = AccrualIndex::build(&min_sched, &cfg_underflow).expect("lazy build");
    let err_underflow = assert_accrual_error_exact(
        &min_sched,
        &idx_underflow,
        &cfg_underflow,
        Date::MIN + Duration::days(5),
    );
    assert!(
        err_underflow.contains("outside the supported date range"),
        "expected date-range underflow message, got: {err_underflow}"
    );

    // 4c. 3 simultaneously active coupons reusing `cached_ex_cal` (`ExCouponRule` on `"gblo"`).
    let mut multi_ex_flows = Vec::new();
    for (pay_day, amount) in [(1, 200), (2, 250), (3, 300)] {
        let start = d(2025, Month::January, 1);
        let pay = d(2025, Month::July, pay_day);
        let acc = CashFlowAccrual::new(
            start,
            pay,
            DayCount::Act365F,
            None,
            DayCountContextState::default(),
        )
        .expect("ex acc");
        let yf = acc.year_fraction().expect("ex-coupon accrual");
        multi_ex_flows.push(
            CashFlowParams::new(pay, None, usd_i(amount), CFKind::Fixed, yf, None)
                .with_accrual(acc)
                .build()
                .expect("ex flow"),
        );
    }
    let multi_ex_sched = CashFlowSchedule::from_flows(
        multi_ex_flows,
        Notional::par(10_000.0, Currency::USD).expect("par"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("3-active ex sched");
    let cfg_gblo_ex = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 6,
            calendar_id: Some("gblo".into()),
        }),
    };
    // Independently prorated 181-, 182- and 183-day coupons. The London
    // six-business-day ex dates all fall between the query dates.
    for (day, expected) in [(10, 658.8708818579302), (27, -21.12408694466479)] {
        let got =
            assert_accrual_bit_exact(&multi_ex_sched, &cfg_gblo_ex, d(2025, Month::June, day));
        assert!((got.amount() - expected).abs() < 1e-11);
    }
    assert_eq!(Money::zero(Currency::USD).amount(), 0.0);
}
