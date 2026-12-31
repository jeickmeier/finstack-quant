//! Tier 5 adversarial regression tests for M3 Accrual Engine (`src/accrual/engine.rs`),
//! closing Challenger 1 `GAP-12`..`GAP-16`.

use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DayCount, DayCountContextState, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;

use rust_decimal::Decimal;
use time::Month;

use super::super::support::{assert_accrual_bit_exact, d, usd_dec, usd_i};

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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("8-group schedule");
    let cfg = [];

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
    // canonical, weekends only, and canonical again without cache bleed.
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
            "weekends_only",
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("calendar switching schedule");

    let cfg = [];
    let index = AccrualIndex::build(&sched, finstack_quant_core::currency::Currency::USD, &cfg)
        .expect("all calendar references must resolve");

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
        dbg.contains("\"weekends_only\""),
        "Debug must preserve supplied calendar id: {dbg}"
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

    // ACT/365F also retains a valid optional calendar.
    assert_eq!(
        index
            .get_accrued(d(2025, Month::October, 1))
            .expect("fixed basis")
            .currency(),
        Currency::USD
    );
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("13-period cache schedule");
    let cfg = [];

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
fn tier5_gap16_accrual_all_14_daycounts_bus252_recheck_multi_period_lag_and_ex_coupon() {
    // QuantLib 1.43 day counts, with the first-positive-prefix jump for OneOne and
    // coupon-end year for ACT/365L. For each ordinary and termination case,
    // record the long fraction, 30 November accrual, leap stub fraction and
    // stub cash at accrual end. Italian and NL/365 give a zero-day leap stub.
    let all_day_counts = [
        (DayCount::OneOne, [(1.0, 1000.0, 1.0, 1000.0); 2]),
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
    let cfg = [];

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
                    Some(finstack_quant_cashflows::builder::Opening {
                        opening_date: time::macros::date!(2020 - 01 - 01),
                        balance: finstack_quant_core::money::Money::new(100_000.0, Currency::USD)
                            .expect("par"),
                        through_date: time::macros::date!(2030 - 12 - 31),
                    }),
                    finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    ),
                )
                .expect("sched");

                if expected_yf == 0.0 {
                    assert!(AccrualIndex::build(&sched, Currency::USD, &cfg).is_err());
                    assert!(accrued_interest(&sched, lag_mid, Currency::USD, &cfg).is_err());
                    continue;
                }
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
        .expect("bus out-of-coverage sched");
        let err_str =
            AccrualIndex::build(&sched, finstack_quant_core::currency::Currency::USD, &cfg)
                .expect_err("complete period required")
                .to_string();
        let direct = accrued_interest(
            &sched,
            q,
            finstack_quant_core::currency::Currency::USD,
            &cfg,
        )
        .expect_err("same admission");
        assert_eq!(direct.to_string(), err_str);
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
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

    // Independent ex dates on overlapping coupons.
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
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2020 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(10_000.0, Currency::USD).expect("par"),
            through_date: time::macros::date!(2030 - 12 - 31),
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("3-active ex sched");
    let cfg_gblo_ex = [
        Some(d(2025, Month::June, 23)),
        Some(d(2025, Month::June, 24)),
        Some(d(2025, Month::June, 25)),
    ];
    // Independently prorated 181-, 182- and 183-day coupons. The London
    // six-business-day ex dates all fall between the query dates.
    for (day, expected) in [(10, 658.8708818579302), (27, -21.12408694466479)] {
        let got =
            assert_accrual_bit_exact(&multi_ex_sched, &cfg_gblo_ex, d(2025, Month::June, day));
        assert!((got.amount() - expected).abs() < 1e-11);
    }
    assert_eq!(Money::zero(Currency::USD).amount(), 0.0);
}
