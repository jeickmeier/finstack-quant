//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Areas 1–2:
//! 1. Aggregation (`aggregate_by_period`, `cash_total`, `calendar_year_ladder`, `PeriodAggregation`)
//! 2. Repayment Life (`repayment_life`)

use finstack_quant_cashflows::aggregation::{
    PeriodAggregation, aggregate_by_period, calendar_year_ladder, cash_total, repayment_life,
};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Period, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use indexmap::IndexMap;
use proptest::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_currency_mismatch, assert_validation_err_contains, d, money_dec, usd_dec, usd_i,
};

// ---------------------------------------------------------------------------
// Area 1: Aggregation Boundaries & Proptest (6 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier2_aggregate_by_period_wide_canceling_decimals_and_overflow() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let (start, end) = q1.bounds().expect("bounds");
    let periods = [Period {
        id: q1,
        start,
        end,
        is_actual: false,
    }];
    let dt = d(2025, Month::February, 1);

    // 1. Wide canceling precision-loss trap: [+1e20, +0.0000000001, -1e20] == 0.0000000001.
    let e20 = Money::from_decimal_str("100000000000000000000", Currency::USD).expect("1e20");
    let neg_e20 = Money::from_decimal_str("-100000000000000000000", Currency::USD).expect("-1e20");
    let tiny = usd_dec(dec!(0.0000000001));
    let wide_cancel = [(dt, e20), (dt, tiny), (dt, neg_e20)];
    assert_eq!(
        cash_total(&wide_cancel, Currency::USD)
            .expect("wide cancel checked")
            .amount_decimal(),
        dec!(0.0000000001)
    );
    let agg_wide = aggregate_by_period(&wide_cancel, &periods).expect("wide cancel by period");
    assert_eq!(
        agg_wide
            .get_amount("2025Q1".parse().expect("period id"), Currency::USD)
            .expect("Q1 USD")
            .amount_decimal(),
        dec!(0.0000000001)
    );

    // 2. Intermediate-overflow trap: [+Decimal::MAX, +1, -Decimal::MAX] == 1.
    let max_m = usd_dec(Decimal::MAX);
    let neg_max_m = usd_dec(Decimal::MIN);
    let max_cancel = [(dt, max_m), (dt, usd_i(1)), (dt, neg_max_m)];
    assert_eq!(
        cash_total(&max_cancel, Currency::USD)
            .expect("MAX cancel checked")
            .amount_decimal(),
        dec!(1)
    );
    let agg_max = aggregate_by_period(&max_cancel, &periods).expect("MAX cancel period");
    assert_eq!(
        agg_max
            .get_amount("2025Q1".parse().expect("period id"), Currency::USD)
            .expect("Q1 MAX")
            .amount_decimal(),
        dec!(1)
    );

    // 3. Double intermediate overflow canceling back to 0.01: [+7e28, +7e28, -7e28, -7e28, +0.01].
    let seven_e28 =
        Money::from_decimal_str("70000000000000000000000000000", Currency::USD).expect("7e28");
    let neg_seven_e28 =
        Money::from_decimal_str("-70000000000000000000000000000", Currency::USD).expect("-7e28");
    let dbl_cancel = [
        (dt, seven_e28),
        (dt, seven_e28),
        (dt, neg_seven_e28),
        (dt, neg_seven_e28),
        (dt, usd_dec(dec!(0.01))),
    ];
    assert_eq!(
        cash_total(&dbl_cancel, Currency::USD)
            .expect("double overflow cancel")
            .amount_decimal(),
        dec!(0.01)
    );
    assert_eq!(
        aggregate_by_period(&dbl_cancel, &periods)
            .expect("double overflow cancel period")
            .get_amount("2025Q1".parse().expect("period id"), Currency::USD)
            .expect("Q1")
            .amount_decimal(),
        dec!(0.01)
    );

    // 4. True final overflow: [+1e28, +0.01] and [+Decimal::MAX, +Decimal::MAX] -> ConversionOverflow.
    let one_e28 =
        Money::from_decimal_str("10000000000000000000000000000", Currency::USD).expect("1e28");
    for overflow_case in [
        vec![(dt, one_e28), (dt, usd_dec(dec!(0.01)))],
        vec![(dt, max_m), (dt, max_m)],
    ] {
        assert!(matches!(
            cash_total(&overflow_case, Currency::USD),
            Err(Error::Input(InputError::ConversionOverflow))
        ));
        assert!(matches!(
            aggregate_by_period(&overflow_case, &periods),
            Err(Error::Input(InputError::ConversionOverflow))
        ));
    }
}

#[test]
fn tier2_period_aggregation_get_period_by_parsed_label() {
    let mut map: IndexMap<PeriodId, IndexMap<Currency, Money>> = IndexMap::new();
    let canonical_ids = [
        PeriodId::quarter(2025, 1).expect("Q1"),
        PeriodId::month(2025, 1).expect("M01"),
        PeriodId::week(2025, 1).expect("W01"),
        PeriodId::day(2025, 1).expect("D001"),
        PeriodId::half(2025, 1).expect("H1"),
        PeriodId::annual(2025).expect("2025"),
        "FY2025".parse::<PeriodId>().expect("FY2025"),
        "FY2025H1".parse::<PeriodId>().expect("FY2025H1"),
        "FY2025Q1".parse::<PeriodId>().expect("FY2025Q1"),
        "FY2025M01".parse::<PeriodId>().expect("FY2025M01"),
        "FY2025W01".parse::<PeriodId>().expect("FY2025W01"),
        "FY2025D001".parse::<PeriodId>().expect("FY2025D001"),
        "FY2025D366".parse::<PeriodId>().expect("FY2025D366"),
    ];
    for id in canonical_ids {
        let mut inner = IndexMap::new();
        inner.insert(Currency::USD, usd_i(10));
        map.insert(id, inner);
    }
    let agg = PeriodAggregation::try_from(map).expect("PeriodAggregation");

    // Every canonical Display string parses back to its bucket (including fiscal annual & symbolic FY D366).
    for exact in [
        "2025Q1",
        "2025M01",
        "2025W01",
        "2025D001",
        "2025H1",
        "2025",
        "FY2025",
        "FY2025H1",
        "FY2025Q1",
        "FY2025M01",
        "FY2025W01",
        "FY2025D001",
        "FY2025D366",
    ] {
        assert!(
            agg.get_period(exact.parse().expect("period id")).is_some(),
            "exact key {exact} must hit"
        );
    }
}

#[test]
fn tier2_aggregate_by_period_validation_even_on_empty_flows() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let q2 = PeriodId::quarter(2025, 2).expect("Q2");

    let bad_plans = [
        // start == end
        (
            vec![Period {
                id: q1,
                start: d(2025, Month::January, 1),
                end: d(2025, Month::January, 1),
                is_actual: false,
            }],
            "strictly before",
        ),
        // start > end
        (
            vec![Period {
                id: q1,
                start: d(2025, Month::April, 1),
                end: d(2025, Month::January, 1),
                is_actual: false,
            }],
            "strictly before",
        ),
        // unsorted starts
        (
            vec![
                Period {
                    id: q2,
                    start: d(2025, Month::April, 1),
                    end: d(2025, Month::July, 1),
                    is_actual: false,
                },
                Period {
                    id: q1,
                    start: d(2025, Month::January, 1),
                    end: d(2025, Month::April, 1),
                    is_actual: false,
                },
            ],
            "sorted by start date",
        ),
        // overlapping [start, end)
        (
            vec![
                Period {
                    id: q1,
                    start: d(2025, Month::January, 1),
                    end: d(2025, Month::April, 2),
                    is_actual: false,
                },
                Period {
                    id: q2,
                    start: d(2025, Month::April, 1),
                    end: d(2025, Month::July, 1),
                    is_actual: false,
                },
            ],
            "overlap",
        ),
        // duplicate PeriodId
        (
            vec![
                Period {
                    id: q1,
                    start: d(2025, Month::January, 1),
                    end: d(2025, Month::April, 1),
                    is_actual: false,
                },
                Period {
                    id: q1,
                    start: d(2025, Month::April, 1),
                    end: d(2025, Month::July, 1),
                    is_actual: false,
                },
            ],
            "duplicate",
        ),
    ];

    for (plan, needle) in bad_plans {
        assert_validation_err_contains(aggregate_by_period(&[], &plan), needle);
    }
}

#[test]
fn tier2_cash_total_currency_mismatch_and_single_flow_fast_path() {
    let dt = d(2025, Month::March, 1);
    let eur = money_dec(dec!(10), Currency::EUR);
    let u = usd_i(10);

    // Mismatch on 1st, middle, and last flow.
    for flows in [
        vec![(dt, eur)],
        vec![(dt, u), (dt, eur), (dt, u)],
        vec![(dt, u), (dt, eur)],
    ] {
        assert_currency_mismatch(
            cash_total(&flows, Currency::USD),
            Currency::USD,
            Currency::EUR,
        );
    }

    // Error precedence: currency check MUST precede overflow on [MAX USD, MAX USD, 1 EUR]!
    let overflow_then_mismatch = [
        (dt, usd_dec(Decimal::MAX)),
        (dt, usd_dec(Decimal::MAX)),
        (dt, money_dec(dec!(1), Currency::EUR)),
    ];
    assert_currency_mismatch(
        cash_total(&overflow_then_mismatch, Currency::USD),
        Currency::USD,
        Currency::EUR,
    );

    // Single flow at max Decimal scale 28.
    let tiny = usd_dec(Decimal::from_i128_with_scale(1, 28));
    let sum = cash_total(&[(dt, tiny)], Currency::USD).expect("single flow");
    assert_eq!(sum.amount_decimal(), Decimal::from_i128_with_scale(1, 28));
}

#[test]
fn tier2_calendar_year_ladder_cancellation_order_and_zero_years() {
    let row = |date, amount: i64, kind: CFKind| {
        let mut params = CashFlowParams::new(date, None, usd_i(amount), kind, 0.5, None);
        if kind.is_principal_like() {
            params = params.with_principal(usd_i(-amount), date);
        }
        params.build().expect("cash row")
    };
    let wide = 10_000_000_000_000_000;

    // Wide terms cancel exactly in both columns.
    let dt = d(2025, Month::June, 1);
    let rows = calendar_year_ladder(&[
        row(dt, wide, CFKind::Fixed),
        row(dt, 1, CFKind::Fixed),
        row(dt, -wide, CFKind::Fixed),
        row(dt, wide, CFKind::Notional),
        row(dt, 1, CFKind::Amortization),
        row(dt, -wide, CFKind::Notional),
    ])
    .expect("cancelling rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].principal_cash, usd_i(1));
    assert_eq!(rows[0].other_cash, usd_i(1));

    // Unsorted, widely spread years come back in ascending order.
    let interleaved = calendar_year_ladder(&[
        row(d(2500, Month::March, 1), 500, CFKind::Notional),
        row(d(1990, Month::January, 15), 10, CFKind::Fixed),
        row(d(2026, Month::June, 1), 5, CFKind::Fee),
        row(d(1990, Month::December, 1), 100, CFKind::Amortization),
    ])
    .expect("interleaved years");
    assert_eq!(
        interleaved
            .iter()
            .map(|r| (r.year, r.principal_cash, r.other_cash))
            .collect::<Vec<_>>(),
        [
            (1990, usd_i(100), usd_i(10)),
            (2026, usd_i(0), usd_i(5)),
            (2500, usd_i(500), usd_i(0)),
        ]
    );

    // The schedule view emits years whose cash is or nets to zero and omits a PIK-only year.
    let schedule = CashFlowSchedule::from_flows(
        vec![
            row(d(2025, Month::June, 1), 0, CFKind::Floating),
            row(d(2026, Month::June, 1), 0, CFKind::Pik),
            row(d(2027, Month::June, 1), 100, CFKind::Fixed),
            row(d(2027, Month::June, 1), -100, CFKind::Fixed),
        ],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("zero-sum schedule");
    let zero_years = schedule.calendar_year_ladder().expect("zero-sum ladder");
    assert_eq!(
        zero_years.iter().map(|r| r.year).collect::<Vec<_>>(),
        [2025, 2027]
    );
    for row in zero_years {
        assert_eq!(row.principal_cash, usd_i(0));
        assert_eq!(row.other_cash, usd_i(0));
    }
}

#[test]
fn quarterly_bucket_boundaries_and_cancellation() {
    let periods = [
        PeriodId::quarter(2025, 1).expect("Q1"),
        PeriodId::quarter(2025, 2).expect("Q2"),
    ]
    .map(|id| {
        let (start, end) = id.bounds().expect("quarter");
        Period {
            id,
            start,
            end,
            is_actual: false,
        }
    });
    let flows = [
        (d(2024, Month::December, 31), usd_i(100)),
        (d(2025, Month::January, 1), usd_i(25)),
        (d(2025, Month::March, 31), usd_i(-5)),
        (
            d(2025, Month::March, 31),
            money_dec(dec!(13.5), Currency::EUR),
        ),
        (d(2025, Month::April, 1), usd_i(50)),
        (d(2025, Month::June, 30), usd_i(1)),
        (d(2025, Month::July, 1), usd_i(900)),
    ];
    let actual = aggregate_by_period(&flows, &periods).expect("quarter buckets");
    assert_eq!(actual.rows().len(), 3);
    assert_eq!(
        actual.get(&periods[0].id).expect("Q1")[&Currency::USD],
        usd_i(20)
    );
    assert_eq!(
        actual.get(&periods[0].id).expect("Q1")[&Currency::EUR],
        money_dec(dec!(13.5), Currency::EUR)
    );
    assert_eq!(
        actual.get(&periods[1].id).expect("Q2")[&Currency::USD],
        usd_i(51)
    );
}

proptest! {
    #[test]
    fn tier2_prop_aggregate_by_period_permutation_and_canceling_exactness(
        period_count in 1usize..=5,
        raw_flows in prop::collection::vec(
            (0i64..=450, 0usize..=3, -1_000_000_000i64..=1_000_000_000, 0u32..=10),
            0..=30
        ),
        inject_max_cancel in any::<bool>(),
        rotate_by in 0usize..=32,
    ) {
        let base = d(2025, Month::January, 1);
        let mut periods = Vec::with_capacity(period_count);
        for q in 0..period_count {
            let id = PeriodId::quarter(2025 + (q / 4) as i32, (q % 4) as u8 + 1).expect("qid");
            let (start, end) = id.bounds().expect("bounds");
            periods.push(Period { id, start, end, is_actual: false });
        }
        let ccys = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
        let mut flows: Vec<(Date, Money)> = raw_flows
            .into_iter()
            .map(|(day_off, c_idx, mant, scale)| {
                let dt = base + Duration::days(day_off);
                let dec_val = Decimal::from_i128_with_scale(i128::from(mant), scale);
                (dt, money_dec(dec_val, ccys[c_idx]))
            })
            .collect();
        if inject_max_cancel {
            let mid = periods[0].start + Duration::days(5);
            flows.push((mid, usd_dec(Decimal::MAX)));
            flows.push((mid, usd_dec(Decimal::MIN)));
        }

        let mut permuted = flows.clone();
        if !permuted.is_empty() {
            let r = rotate_by % permuted.len();
            permuted.rotate_left(r);
            permuted.reverse();
        }

        let agg_orig = aggregate_by_period(&flows, &periods).expect("orig agg");
        let agg_perm = aggregate_by_period(&permuted, &periods).expect("perm agg");

        // Exact Decimal equality per (period, currency) regardless of input permutation.
        prop_assert_eq!(agg_orig.len(), agg_perm.len());
        for (pid, ccy_map) in agg_orig.iter() {
            let other = agg_perm.get(pid).expect("matching period");
            prop_assert_eq!(ccy_map.len(), other.len());
            for (ccy, money) in ccy_map {
                let other_m = other.get(ccy).expect("matching ccy");
                prop_assert_eq!(money.amount_decimal(), other_m.amount_decimal());
            }
        }

        // Cross-check each period bucket against cash_total.
        for p in &periods {
            for &ccy in &ccys {
                let matching: Vec<(Date, Money)> = flows
                    .iter()
                    .copied()
                    .filter(|(dt, m)| *dt >= p.start && *dt < p.end && m.currency() == ccy)
                    .collect();
                let expected = if matching.is_empty() {
                    None
                } else {
                    Some(
                        cash_total(&matching, ccy)
                            .expect("bucket sum")
                            .amount_decimal(),
                    )
                };
                let got = agg_orig
                    .get(&p.id)
                    .and_then(|m| m.get(&ccy))
                    .map(|m| m.amount_decimal());
                prop_assert_eq!(got, expected);
            }
        }

        // Cross-check total across all in-range periods per currency.
        for &ccy in &ccys {
            let in_range: Vec<(Date, Money)> = flows
                .iter()
                .copied()
                .filter(|(dt, m)| {
                    m.currency() == ccy && periods.iter().any(|p| *dt >= p.start && *dt < p.end)
                })
                .collect();
            let direct_total = cash_total(&in_range, ccy).expect("total sum");
            let bucket_flows: Vec<(Date, Money)> = agg_orig
                .iter()
                .filter_map(|(_, m)| m.get(&ccy).copied().map(|amt| (base, amt)))
                .collect();
            let from_buckets =
                cash_total(&bucket_flows, ccy).expect("bucket total");
            prop_assert_eq!(direct_total.amount_decimal(), from_buckets.amount_decimal());
        }

        prop_assert_eq!(
            agg_orig.to_table().expect("table").row_count,
            agg_perm.to_table().expect("permuted").row_count
        );
    }
}

// ---------------------------------------------------------------------------
// Area 2: Repayment Life Boundaries & Proptest (5 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier2_repayment_life_validate_before_filter_negative_and_currency_mismatch() {
    let as_of = d(2025, Month::June, 15);
    let past = d(2025, Month::June, 5);
    let future = d(2026, Month::June, 15);

    // 1. Negative weight dated BEFORE as_of MUST still error!
    assert_validation_err_contains(
        repayment_life([(past, usd_i(-100))], as_of, Currency::USD, false),
        "nonnegative",
    );

    // 2. Negative weight dated ON as_of with include_as_of = false MUST still error!
    assert_validation_err_contains(
        repayment_life([(as_of, usd_i(-1))], as_of, Currency::USD, false),
        "nonnegative",
    );

    // 3. Wrong currency (even zero amount!) dated BEFORE as_of MUST return CurrencyMismatch!
    assert_currency_mismatch(
        repayment_life(
            [(past, Money::zero(Currency::EUR)), (future, usd_i(100))],
            as_of,
            Currency::USD,
            false,
        ),
        Currency::USD,
        Currency::EUR,
    );

    // 4. Negative weight appearing AFTER valid positive weights MUST still error!
    assert_validation_err_contains(
        repayment_life(
            [(future, usd_i(500)), (past, usd_dec(dec!(-0.0001)))],
            as_of,
            Currency::USD,
            true,
        ),
        "nonnegative",
    );

    // 5. Validate-before-filter AFTER a genuine u128-overflowing prefix (scale 28 + 1e28 = 190+ bits):
    // guards the BigInt overflow fallback tail against dropping pre-filter validation!
    let tiny_scale28 = usd_dec(Decimal::from_i128_with_scale(1, 28));
    let one_e28 =
        Money::from_decimal_str("10000000000000000000000000000", Currency::USD).expect("1e28");
    assert_validation_err_contains(
        repayment_life(
            [
                (as_of + Duration::days(1000), tiny_scale28),
                (as_of + Duration::days(10), one_e28),
                (past, usd_i(-1)),
            ],
            as_of,
            Currency::USD,
            false,
        ),
        "nonnegative",
    );
    assert_currency_mismatch(
        repayment_life(
            [
                (as_of + Duration::days(1000), tiny_scale28),
                (as_of + Duration::days(10), one_e28),
                (past, Money::zero(Currency::EUR)),
            ],
            as_of,
            Currency::USD,
            false,
        ),
        Currency::USD,
        Currency::EUR,
    );

    // 6. Validate-before-filter AFTER an accumulator scale-up overflow (`cur_scale < row_scale`:
    //    scale 0 at 1e20 followed by scale 18 -> acc_num * 10^18 overflows u128)!
    let acc_spill_r1 = usd_dec(dec!(100000000000000000000));
    let acc_spill_r2 = usd_dec(dec!(10000000000.000000000000000001));
    assert_validation_err_contains(
        repayment_life(
            [
                (as_of + Duration::days(365), acc_spill_r1),
                (as_of + Duration::days(730), acc_spill_r2),
                (past, usd_i(-1)),
            ],
            as_of,
            Currency::USD,
            false,
        ),
        "nonnegative",
    );
    assert_currency_mismatch(
        repayment_life(
            [
                (as_of + Duration::days(365), acc_spill_r1),
                (as_of + Duration::days(730), acc_spill_r2),
                (past, Money::zero(Currency::EUR)),
            ],
            as_of,
            Currency::USD,
            false,
        ),
        Currency::USD,
        Currency::EUR,
    );
}

#[test]
fn tier2_repayment_life_high_scale_fractional_and_u128_overflow_fallback() {
    let as_of = d(2025, Month::January, 1);

    // 1. 360-row high-scale fractional stream (scale 18–28 mixed -> 133+ bits, overflows u128!).
    let mut fractional = Vec::with_capacity(360);
    for i in 1..=360_i64 {
        let dt = as_of + Duration::days(i * 30);
        let amt = if i % 2 == 0 {
            Decimal::from_i128_with_scale(i128::from(i), 28)
        } else {
            dec!(1000000.333333333333333333) + Decimal::from_i128_with_scale(i128::from(i), 18)
        };
        fractional.push((dt, usd_dec(amt)));
    }
    let got_frac =
        repayment_life(fractional.iter().copied(), as_of, Currency::USD, false).expect("frac");
    assert_eq!(got_frac, Some(14.794520547945206));

    // 2. Large Decimal::MAX weights across multi-decade offsets (112-bit numerator, fits u128).
    let huge_u128 = [
        (as_of + Duration::days(3650), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(7300), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(10950), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(14600), usd_dec(Decimal::MAX)),
    ];
    let got_huge =
        repayment_life(huge_u128.iter().copied(), as_of, Currency::USD, false).expect("huge");
    assert_eq!(got_huge, Some(25.0));
    assert_eq!(got_huge.expect("some").to_bits(), 25.0_f64.to_bits());

    // 3. Genuine > u128::MAX overflow with scale-28 promotion on Decimal::MAX (~190+ bits):
    // 10^-28 paired with two Decimal::MAX rows at 10Y and 30Y -> mean ~20.0 exact to the last ULP!
    let genuine_overflow = [
        (
            as_of + Duration::days(100),
            usd_dec(Decimal::from_i128_with_scale(1, 28)),
        ),
        (as_of + Duration::days(3650), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(10950), usd_dec(Decimal::MAX)),
    ];
    let got_ovf = repayment_life(
        genuine_overflow.iter().copied(),
        as_of,
        Currency::USD,
        false,
    )
    .expect("genuine u128 overflow");
    assert_eq!(got_ovf, Some(20.0));

    // 4. Branch A — Final `den * 365` overflow while BOTH `num` (94 bits) and `den` (126 bits) fit u128
    //    (`den * 365` is 135 bits > u128::MAX)!
    let den_mul_365_ovf = [
        (as_of, usd_dec(Decimal::MAX)),
        (
            as_of + Duration::days(1),
            usd_dec(dec!(10000000000000000000.000000001)),
        ),
    ];
    let got_den365 = repayment_life(den_mul_365_ovf.iter().copied(), as_of, Currency::USD, true)
        .expect("den * 365 u128 overflow");
    assert_eq!(got_den365, Some(3.4580204060118076e-13));
    assert!(
        got_den365.expect("some") > 0.0,
        "den * 365 overflow must not drop tail row to 0.0"
    );

    // 5. Branch B — Accumulator scale-up overflow (`cur_scale = 0 < row_scale = 18`):
    //    `acc_num * 10^18` overflows u128 on row 2, AND row 2 shifts exact WAL by 450,360 ULPs
    //    (1.0 -> 1.0000000001), immediately catching any spill bug that drops/mis-scales the row!
    let acc_scale_up_ovf = [
        (
            as_of + Duration::days(365),
            usd_dec(dec!(100000000000000000000)),
        ),
        (
            as_of + Duration::days(730),
            usd_dec(dec!(10000000000.000000000000000001)),
        ),
    ];
    let got_scale_up = repayment_life(
        acc_scale_up_ovf.iter().copied(),
        as_of,
        Currency::USD,
        false,
    )
    .expect("acc scale-up u128 overflow");
    assert_eq!(got_scale_up, Some(1.0000000001));
    assert_ne!(
        got_scale_up.expect("some").to_bits(),
        1.0_f64.to_bits(),
        "row 2 must visibly shift WAL above 1.0 on cur_scale < row_scale spill"
    );
}

#[test]
fn tier2_repayment_life_nearest_even_rounding_and_subnormal_scale() {
    let as_of = d(2025, Month::January, 1);

    // 1. Extreme scale disparity: 10^-28 at day 1000 paired with 10^28 at day 10 (~190 bits).
    let extreme = [
        (
            as_of + Duration::days(1000),
            usd_dec(Decimal::from_i128_with_scale(1, 28)),
        ),
        (
            as_of + Duration::days(10),
            Money::from_decimal_str("10000000000000000000000000000", Currency::USD).expect("1e28"),
        ),
    ];
    let got =
        repayment_life(extreme.iter().copied(), as_of, Currency::USD, false).expect("extreme");
    assert_eq!(got, Some(0.0273972602739726));

    // 2. Deterministic u128-fitting >53-bit double-rounding trap (early f64 cast diverges by 1 ULP):
    // weights (2^54 + 1) at day 0 and (2^54 + 5) at day 1 with include_as_of = true.
    let w0 = dec!(18014398509481985);
    let w1 = dec!(18014398509481989);
    let trap = [
        (as_of, usd_dec(w0)),
        (as_of + Duration::days(1), usd_dec(w1)),
    ];
    let got_trap =
        repayment_life(trap.iter().copied(), as_of, Currency::USD, true).expect("54-bit trap");
    assert_eq!(got_trap, Some(0.0013698630136986304));

    // 3. Genuine dyadic half-ULP ties (round-to-nearest-even):
    // In [0.5, 1.0), 1 ULP = 2^-53.
    // (a) Even tie: w0 = 2^53 - 1 at 0d, w1 = 2^53 + 1 at 365d -> ratio = (2^53 + 1)/2^54 = 0.5 + 2^-54
    //     Exact midpoint between even 0.5 and odd (0.5 + 2^-53) -> MUST round to even 0.5!
    let even_tie = [
        (as_of, usd_dec(dec!(9007199254740991))),
        (as_of + Duration::days(365), usd_dec(dec!(9007199254740993))),
    ];
    let got_even =
        repayment_life(even_tie.iter().copied(), as_of, Currency::USD, true).expect("even tie");
    assert_eq!(got_even, Some(0.5));

    // (b) Odd tie: w0 = 2^53 - 3 at 0d, w1 = 2^53 + 3 at 365d -> ratio = (2^53 + 3)/2^54 = 0.5 + 3*2^-54
    //     Exact midpoint between odd (0.5 + 2^-53) and even (0.5 + 2^-52) -> MUST round to even (0.5 + 2^-52)!
    let odd_tie = [
        (as_of, usd_dec(dec!(9007199254740989))),
        (as_of + Duration::days(365), usd_dec(dec!(9007199254740995))),
    ];
    let got_odd =
        repayment_life(odd_tie.iter().copied(), as_of, Currency::USD, true).expect("odd tie");
    assert_eq!(got_odd, Some(0.5000000000000002));

    // (c) Tiny nudge (+1e-10 on 365d weight) pushes strictly above midpoint 0.5 + 2^-54 -> rounds UP to 0.5 + 2^-53!
    let nudged = [
        (as_of, usd_dec(dec!(9007199254740991))),
        (
            as_of + Duration::days(365),
            usd_dec(dec!(9007199254740993.0000000001)),
        ),
    ];
    let got_nudge =
        repayment_life(nudged.iter().copied(), as_of, Currency::USD, true).expect("nudged tie");
    assert_eq!(got_nudge, Some(0.5000000000000001));
}

#[test]
fn tier2_repayment_life_negative_zero_decimal_is_treated_as_zero() {
    let as_of = d(2025, Month::January, 1);
    let mut neg_zero = Decimal::from_i128_with_scale(0, 2);
    neg_zero.set_sign_negative(true);
    assert!(neg_zero.is_zero() && neg_zero.is_sign_negative());

    let got = repayment_life(
        [(d(2026, Month::January, 1), usd_dec(neg_zero))],
        as_of,
        Currency::USD,
        true,
    )
    .expect("-0.00 decimal must be treated as zero, not negative");
    assert_eq!(got, None);
}

proptest! {
    #[test]
    fn tier2_prop_repayment_life_bounds_scaling_and_order_invariance(
        items in prop::collection::vec((0i64..=15_000, 0i64..=1_000_000_000_000, 0u32..=12), 1..=40),
        scale_k in 2i64..=17,
        include_as_of in any::<bool>(),
    ) {
        let as_of = d(2025, Month::January, 1);
        let stream: Vec<(Date, Money)> = items
            .iter()
            .map(|&(days, mant, scale)| {
                (as_of + Duration::days(days), usd_dec(Decimal::from_i128_with_scale(i128::from(mant), scale)))
            })
            .collect();

        let scaled: Vec<(Date, Money)> = items
            .iter()
            .map(|&(days, mant, scale)| {
                let m = i128::from(mant) * i128::from(scale_k);
                (as_of + Duration::days(days), usd_dec(Decimal::from_i128_with_scale(m, scale)))
            })
            .collect();

        let reversed: Vec<(Date, Money)> = stream.iter().rev().copied().collect();

        let r_orig = repayment_life(stream.iter().copied(), as_of, Currency::USD, include_as_of).expect("orig");
        let r_scaled = repayment_life(scaled.iter().copied(), as_of, Currency::USD, include_as_of).expect("scaled");
        let r_rev = repayment_life(reversed.iter().copied(), as_of, Currency::USD, include_as_of).expect("rev");
        prop_assert_eq!(r_orig.map(f64::to_bits), r_scaled.map(f64::to_bits));
        prop_assert_eq!(r_orig.map(f64::to_bits), r_rev.map(f64::to_bits));

        if let Some(wal) = r_orig {
            let eligible_dates = stream.iter().filter_map(|&(dt, money)| {
                let eligible_date = dt > as_of || (include_as_of && dt == as_of);
                (eligible_date && !money.amount_decimal().is_zero()).then_some(dt)
            });
            let min_date = eligible_dates.clone().min().expect("eligible min date");
            let max_date = eligible_dates.max().expect("eligible max date");
            let lo = repayment_life([(min_date, usd_i(1))], as_of, Currency::USD, include_as_of)
                .expect("min single-flow wal")
                .expect("positive min wal");
            let hi = repayment_life([(max_date, usd_i(1))], as_of, Currency::USD, include_as_of)
                .expect("max single-flow wal")
                .expect("positive max wal");
            prop_assert!(
                wal >= lo - 1e-12 && wal <= hi + 1e-12,
                "wal {wal} outside convex hull [{lo}, {hi}]"
            );
        }
    }
}
