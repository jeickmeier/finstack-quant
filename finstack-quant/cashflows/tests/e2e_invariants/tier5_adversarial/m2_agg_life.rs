//! Tier 5 adversarial regression tests for M2 Aggregation & Repayment Life
//! (`src/aggregation/life.rs`, `src/aggregation/periods.rs`), closing
//! Challenger 1 `GAP-01`..`GAP-05`.

use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, aggregate_cashflows_checked, calendar_year_ladder, repayment_life,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_currency_mismatch, assert_validation_err_contains, d, exact_repayment_life_oracle,
    money_dec, usd_dec, usd_i,
};

// ---------------------------------------------------------------------------
// GAP-01: repayment_life BigInt zero-days, mixed-scale overflow, 2^53 seam
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap01_repayment_life_bigint_zero_days_mixed_scale_and_2pow53_seam() {
    let as_of = d(2025, Month::January, 1);

    // 1. Spill into `finish_in_bigint` when ALL eligible rows sit on `as_of`
    //    (`include_as_of = true` -> `!has_positive_days` branch returning `Some(0.0)`).
    let same_day_spill = [
        (as_of, usd_dec(dec!(0.0000000000000000000000000001))),
        (as_of, usd_dec(Decimal::MAX)),
        (as_of, usd_dec(Decimal::MAX)),
    ];
    let got_zero = repayment_life(same_day_spill, as_of, Currency::USD, true)
        .expect("same-day BigInt spill succeeds")
        .expect("positive same-day total yields Some(0.0)");
    assert_eq!(got_zero.to_bits(), 0.0_f64.to_bits());
    assert_eq!(
        exact_repayment_life_oracle(&same_day_spill, as_of, true)
            .expect("oracle")
            .to_bits(),
        0.0_f64.to_bits()
    );
    // With `include_as_of = false`, all rows are filtered out -> `None`.
    assert_eq!(
        repayment_life(same_day_spill, as_of, Currency::USD, false)
            .expect("filtered same-day spill succeeds"),
        None
    );

    // 2. `finish_in_bigint` `row.scale < scale` where `scaled_w = mantissa * 10^9`
    //    fits `u128` (~7.92e37 < u128::MAX) while `scaled_w.checked_mul(row.days)`
    //    overflows `u128`, followed by scale-up to 18 and small-scale rows.
    let mixed_scale_spill = [
        (as_of + Duration::days(100), usd_dec(dec!(0.000000001))),
        (as_of + Duration::days(100), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(50), usd_dec(Decimal::MAX)),
        (as_of + Duration::days(1), usd_i(100)),
        (
            as_of + Duration::days(200),
            usd_dec(dec!(0.000000000000000003)),
        ),
    ];
    let got_mixed = repayment_life(mixed_scale_spill, as_of, Currency::USD, false)
        .expect("mixed-scale BigInt spill succeeds")
        .expect("positive total");
    let exp_mixed = exact_repayment_life_oracle(&mixed_scale_spill, as_of, false).expect("oracle");
    assert_eq!(
        got_mixed.to_bits(),
        exp_mixed.to_bits(),
        "mixed-scale BigInt spill must match exact oracle bit-for-bit"
    );

    // 3. Exact `MAX_EXACT_F64_INT = 1 << 53` transition on BOTH `den = total * 365`
    //    and `weighted_days = w * 1024`.
    let t_below = (1_u128 << 53) / 365;
    for total in [t_below - 1, t_below, t_below + 1] {
        let amt = usd_dec(Decimal::from(total));
        for days in [1_i64, 365, 366] {
            let rows = [(as_of + Duration::days(days), amt)];
            let got = repayment_life(rows, as_of, Currency::USD, false)
                .expect("2^53 den seam")
                .expect("some");
            let exp = exact_repayment_life_oracle(&rows, as_of, false).expect("oracle");
            assert_eq!(
                got.to_bits(),
                exp.to_bits(),
                "2^53 den seam mismatch for total={total}, days={days}"
            );
        }
    }

    let w_center = 1_u128 << 43;
    for delta in [-2_i64, -1, 0, 1, 2] {
        let w = (w_center as i128 + i128::from(delta)) as u128;
        let rows = [
            (as_of + Duration::days(1024), usd_dec(Decimal::from(w))),
            (as_of + Duration::days(1), usd_i(1)),
        ];
        let got = repayment_life(rows, as_of, Currency::USD, false)
            .expect("2^53 weighted_days seam")
            .expect("some");
        let exp = exact_repayment_life_oracle(&rows, as_of, false).expect("oracle");
        assert_eq!(
            got.to_bits(),
            exp.to_bits(),
            "2^53 weighted_days seam mismatch for w={w}"
        );
    }

    // 4. Extreme date span `[Date::MIN, Date::MAX]` with `Decimal::MAX`.
    let extreme_span = [(Date::MAX, usd_dec(Decimal::MAX))];
    let got_extreme = repayment_life(extreme_span, Date::MIN, Currency::USD, false)
        .expect("extreme date span succeeds")
        .expect("some");
    let exp_extreme = exact_repayment_life_oracle(&extreme_span, Date::MIN, false).expect("oracle");
    assert_eq!(
        got_extreme.to_bits(),
        exp_extreme.to_bits(),
        "Date::MIN..Date::MAX with Decimal::MAX must match exact oracle"
    );
}

// ---------------------------------------------------------------------------
// GAP-02: aggregate_bucket_many_currencies (> 4 currencies, overflow, collapse)
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap02_aggregate_bucket_many_currencies_overflow_and_trailing_zero_collapse() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let (start, end) = q1.bounds().expect("bounds");
    let periods = [Period {
        id: q1,
        start,
        end,
        is_actual: false,
    }];
    let dt = d(2025, Month::February, 10);

    // 1. 8 distinct currencies in non-alphabetical encounter order (> STACK_CCY_SLOTS = 4)
    //    with multiple mixed-scale flows per currency.
    let encounter_order = [
        Currency::JPY,
        Currency::GBP,
        Currency::CHF,
        Currency::CAD,
        Currency::AUD,
        Currency::EUR,
        Currency::USD,
        Currency::SEK,
    ];
    let mut flows_8 = Vec::new();
    for (i, &ccy) in encounter_order.iter().enumerate() {
        let base = Decimal::from((i as i64 + 1) * 100);
        flows_8.push((dt, money_dec(base, ccy)));
    }
    for (i, &ccy) in encounter_order.iter().enumerate() {
        let frac = Decimal::new((i as i64 + 1) * 125, 4);
        flows_8.push((dt, money_dec(frac, ccy)));
    }
    let agg_8 = aggregate_by_period(&flows_8, &periods).expect("8-ccy bucket succeeds");
    let rows_8 = agg_8.rows();
    assert_eq!(rows_8.len(), 8);
    let got_order: Vec<Currency> = rows_8.iter().map(|(_, ccy, _)| *ccy).collect();
    assert_eq!(
        got_order, encounter_order,
        "many-currency IndexMap must preserve exact first-encounter currency order"
    );
    for (i, &(_, ccy, total)) in rows_8.iter().enumerate() {
        let expected = Decimal::from((i as i64 + 1) * 100) + Decimal::new((i as i64 + 1) * 125, 4);
        assert_eq!(total.currency(), ccy);
        assert_eq!(total.amount_decimal(), expected);
    }

    let table_8 = agg_8.to_table().expect("8-ccy to_table");
    let TableColumnData::String(ref tbl_ccys) = table_8.columns[1].data else {
        panic!("expected String currency column");
    };
    let expected_codes: Vec<&str> = encounter_order.iter().map(|c| c.code()).collect();
    let actual_codes: Vec<&str> = tbl_ccys.iter().map(String::as_str).collect();
    assert_eq!(
        actual_codes, expected_codes,
        "to_table() must preserve exact many-currency encounter order"
    );

    // 2. 6-currency bucket where the 6th currency triggers true `i128` overflow
    //    cancellation (`periods.rs:359`) -> exact fallback yields `1e-28`.
    let tiny = dec!(0.0000000000000000000000000001);
    let order_6_ovf = [
        Currency::JPY,
        Currency::GBP,
        Currency::CHF,
        Currency::CAD,
        Currency::AUD,
        Currency::USD,
    ];
    let flows_6_ovf = [
        (dt, money_dec(dec!(10), Currency::JPY)),
        (dt, money_dec(dec!(20), Currency::GBP)),
        (dt, money_dec(dec!(30), Currency::CHF)),
        (dt, money_dec(dec!(40), Currency::CAD)),
        (dt, money_dec(dec!(50), Currency::AUD)),
        (dt, money_dec(Decimal::MAX, Currency::USD)),
        (dt, money_dec(tiny, Currency::USD)),
        (dt, money_dec(-Decimal::MAX, Currency::USD)),
    ];
    let agg_ovf =
        aggregate_by_period(&flows_6_ovf, &periods).expect("6-ccy overflow fallback succeeds");
    let rows_ovf = agg_ovf.rows();
    assert_eq!(
        rows_ovf.iter().map(|(_, c, _)| *c).collect::<Vec<_>>(),
        order_6_ovf
    );
    assert_eq!(rows_ovf[5].2, money_dec(tiny, Currency::USD));

    // 3. 6-currency bucket where the 6th currency triggers `scaled_i128_to_money == None`
    //    trailing-zero collapse (`periods.rs:369`): `[5e27, 0.50, 0.50] == 5e27 + 1`.
    let five_e27 = Decimal::from_str_exact("5000000000000000000000000000").expect("5e27");
    let five_e27_plus_1 = Decimal::from_str_exact("5000000000000000000000000001").expect("5e27+1");
    let order_6_collapse = [
        Currency::JPY,
        Currency::GBP,
        Currency::CHF,
        Currency::CAD,
        Currency::AUD,
        Currency::EUR,
    ];
    let flows_6_collapse = [
        (dt, money_dec(dec!(1), Currency::JPY)),
        (dt, money_dec(dec!(2), Currency::GBP)),
        (dt, money_dec(dec!(3), Currency::CHF)),
        (dt, money_dec(dec!(4), Currency::CAD)),
        (dt, money_dec(dec!(5), Currency::AUD)),
        (dt, money_dec(five_e27, Currency::EUR)),
        (dt, money_dec(dec!(0.50), Currency::EUR)),
        (dt, money_dec(dec!(0.50), Currency::EUR)),
    ];
    let agg_col =
        aggregate_by_period(&flows_6_collapse, &periods).expect("6-ccy collapse fallback succeeds");
    let rows_col = agg_col.rows();
    assert_eq!(
        rows_col.iter().map(|(_, c, _)| *c).collect::<Vec<_>>(),
        order_6_collapse
    );
    assert_eq!(rows_col[5].2, money_dec(five_e27_plus_1, Currency::EUR));
}

// ---------------------------------------------------------------------------
// GAP-03: True i128 overflow cancellation, currency precedence, collapse Ok
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap03_aggregate_true_i128_overflow_currency_precedence_and_trailing_zero_ok() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let (start, end) = q1.bounds().expect("bounds");
    let periods = [Period {
        id: q1,
        start,
        end,
        is_actual: false,
    }];
    let dt = d(2025, Month::February, 15);

    let one_e28 = Decimal::from_str_exact("10000000000000000000000000000").expect("1e28");
    let one_e_neg28 = dec!(0.0000000000000000000000000001);

    // 1. `[1e28, 1e-28, -1e28]`: `10^28 * 10^28 = 10^56 > i128::MAX` forces
    //    `add_scaled_i128 == None` in BOTH `aggregate_cashflows_checked` and `aggregate_by_period`.
    let cancel_flows = [
        (dt, usd_dec(one_e28)),
        (dt, usd_dec(one_e_neg28)),
        (dt, usd_dec(-one_e28)),
    ];
    let sum_checked = aggregate_cashflows_checked(&cancel_flows, Currency::USD)
        .expect("true i128 overflow cancels cleanly in aggregate_cashflows_checked");
    assert_eq!(sum_checked, usd_dec(one_e_neg28));

    let agg_cancel = aggregate_by_period(&cancel_flows, &periods)
        .expect("true i128 overflow cancels cleanly in aggregate_by_period");
    assert_eq!(
        agg_cancel.get_period("2025Q1").expect("Q1")[&Currency::USD],
        usd_dec(one_e_neg28)
    );

    // 2. Currency mismatch AFTER true `i128` overflow in `aggregate_cashflows_checked`:
    //    `1e28 + 1e-28` spills to `checked_sum_exact` at index 1, which MUST still surface
    //    `CurrencyMismatch { expected: USD, actual: EUR }` for index 2!
    let mismatch_after_ovf = [
        (dt, usd_dec(one_e28)),
        (dt, usd_dec(one_e_neg28)),
        (dt, money_dec(dec!(1), Currency::EUR)),
    ];
    assert_currency_mismatch(
        aggregate_cashflows_checked(&mismatch_after_ovf, Currency::USD),
        Currency::USD,
        Currency::EUR,
    );

    // 3. `scaled_i128_to_money == None` trailing-zero collapse returning `Ok`:
    //    `±[5e27, 0.50, 0.50]` -> `|acc_m| = 5e29 + 100 > 2^96 - 1`, exact sum `±(5e27 + 1)`.
    let five_e27 = Decimal::from_str_exact("5000000000000000000000000000").expect("5e27");
    let five_e27_plus_1 = Decimal::from_str_exact("5000000000000000000000000001").expect("5e27+1");

    for (sign, expected_dec) in [(dec!(1), five_e27_plus_1), (dec!(-1), -five_e27_plus_1)] {
        let collapse_flows = [
            (dt, usd_dec(sign * five_e27)),
            (dt, usd_dec(sign * dec!(0.50))),
            (dt, usd_dec(sign * dec!(0.50))),
        ];
        let got_checked = aggregate_cashflows_checked(&collapse_flows, Currency::USD)
            .expect("trailing-zero collapse succeeds in aggregate_cashflows_checked");
        assert_eq!(got_checked, usd_dec(expected_dec));

        let got_period = aggregate_by_period(&collapse_flows, &periods)
            .expect("trailing-zero collapse succeeds in aggregate_by_period");
        assert_eq!(
            got_period.get_period("2025Q1").expect("Q1")[&Currency::USD],
            usd_dec(expected_dec)
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-04: validate_periods non-monotonic PeriodIds, non-adjacent dup, StackBuf>32
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap04_validate_periods_non_monotonic_ids_non_adjacent_dups_and_get_period_bounds() {
    let q1_id = PeriodId::quarter(2025, 1).expect("Q1");
    let q2_id = PeriodId::quarter(2025, 2).expect("Q2");

    // 1. Valid non-overlapping periods with DESCENDING PeriodIds:
    //    hits `periods.windows(2).all(|w| w[0].id < w[1].id) == false` -> FxHashSet -> Ok(()).
    let descending_periods = [
        Period {
            id: q2_id,
            start: d(2025, Month::January, 1),
            end: d(2025, Month::April, 1),
            is_actual: false,
        },
        Period {
            id: q1_id,
            start: d(2025, Month::April, 1),
            end: d(2025, Month::July, 1),
            is_actual: false,
        },
    ];
    let flows = [
        (d(2025, Month::February, 1), usd_i(111)),
        (d(2025, Month::May, 1), usd_i(222)),
    ];
    let agg = aggregate_by_period(&flows, &descending_periods)
        .expect("descending non-overlapping PeriodIds must succeed");
    let rows = agg.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, q2_id);
    assert_eq!(rows[0].2, usd_i(111));
    assert_eq!(rows[1].0, q1_id);
    assert_eq!(rows[1].2, usd_i(222));

    // 2. Non-adjacent duplicate PeriodId `[2025Q1, 2025Q2, 2025Q1]` caught by FxHashSet.
    let non_adj_dup = [
        Period {
            id: q1_id,
            start: d(2025, Month::January, 1),
            end: d(2025, Month::April, 1),
            is_actual: false,
        },
        Period {
            id: q2_id,
            start: d(2025, Month::April, 1),
            end: d(2025, Month::July, 1),
            is_actual: false,
        },
        Period {
            id: q1_id,
            start: d(2025, Month::July, 1),
            end: d(2025, Month::October, 1),
            is_actual: false,
        },
    ];
    assert_validation_err_contains(aggregate_by_period(&flows, &non_adj_dup), "duplicate");

    // 3. `PeriodAggregation::get_period` on negative/boundary years (`-9999Q1`, `0Q2`, `9998Q4`)
    //    and `> 32`-byte keys guarding `StackBuf::<32>`.
    let neg_q1 = PeriodId::quarter(-9999, 1).expect("-9999Q1");
    let zero_q2 = PeriodId::quarter(0, 2).expect("0Q2");
    let max_q4 = PeriodId::quarter(9998, 4).expect("9998Q4");
    let boundary_periods = [
        Period {
            id: neg_q1,
            start: d(-9999, Month::January, 1),
            end: d(-9999, Month::April, 1),
            is_actual: false,
        },
        Period {
            id: zero_q2,
            start: d(0, Month::April, 1),
            end: d(0, Month::July, 1),
            is_actual: false,
        },
        Period {
            id: max_q4,
            start: d(9998, Month::October, 1),
            end: d(9999, Month::January, 1),
            is_actual: false,
        },
    ];
    let boundary_flows = [
        (d(-9999, Month::February, 1), usd_i(10)),
        (d(0, Month::May, 1), usd_i(20)),
        (d(9998, Month::November, 1), usd_i(30)),
    ];
    let agg_bounds = aggregate_by_period(&boundary_flows, &boundary_periods)
        .expect("boundary year aggregation succeeds");
    assert_eq!(
        agg_bounds
            .get_period(&neg_q1.to_string())
            .expect("-9999Q1 lookup")[&Currency::USD],
        usd_i(10)
    );
    assert_eq!(
        agg_bounds
            .get_period(&zero_q2.to_string())
            .expect("0Q2 lookup")[&Currency::USD],
        usd_i(20)
    );
    assert_eq!(
        agg_bounds
            .get_period(&max_q4.to_string())
            .expect("9998Q4 lookup")[&Currency::USD],
        usd_i(30)
    );

    // Keys exceeding StackBuf::<32> must return None without panicking.
    let trailing_spaces = format!("2025Q1{}", " ".repeat(40));
    let both_spaces = format!("{}2025Q1{}", " ".repeat(20), " ".repeat(20));
    assert!(agg.get_period(&trailing_spaces).is_none());
    assert!(agg.get_period(&both_spaces).is_none());
    assert!(agg_bounds.get_period(&"X".repeat(64)).is_none());
}

// ---------------------------------------------------------------------------
// GAP-05: calendar_year_ladder Sorted->Map promotion (>= 64 yrs) & 4-slot cache
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap05_calendar_year_ladder_map_promotion_and_kind_cache_eviction() {
    // 1. 70 ascending years (2000..2070) cycling 8 distinct kind labels with `+1e16`,
    //    then out-of-order year 1995 (triggers `Sorted` -> `Map` promotion at len == 70 >= 64),
    //    then reverse-order updates (`+1.0`, `-1e16`) across `2069..=2000`,
    //    plus new out-of-order year 1990 with `"  FIXED  "`.
    let labels = [
        "fixed",
        "floating",
        "fee",
        "amortization",
        "pre_payment",
        "notional",
        "recovery",
        "stub",
    ];
    let is_principal_label =
        |label: &str| matches!(label, "amortization" | "pre_payment" | "notional");

    let mut dates = Vec::new();
    let mut kinds = Vec::new();
    let mut amounts = Vec::new();
    let mut pvs = Vec::new();

    for i in 0..70_usize {
        let year = 2000 + i as i32;
        dates.push(d(year, Month::June, 15));
        kinds.push(labels[i % labels.len()]);
        amounts.push(1.0e16);
        pvs.push(1.0e16);
    }

    // Trigger Sorted -> Map promotion (entries.len() == 70 >= 64, new year 1995 < 2000).
    dates.push(d(1995, Month::March, 10));
    kinds.push("notional");
    amounts.push(500.0);
    pvs.push(450.0);

    // Reverse-order Neumaier cancellation updates across 2069..=2000 while in `Self::Map`.
    for i in (0..70_usize).rev() {
        let year = 2000 + i as i32;
        let label = labels[i % labels.len()];
        dates.push(d(year, Month::July, 1));
        kinds.push(label);
        amounts.push(1.0);
        pvs.push(2.0);

        dates.push(d(year, Month::December, 1));
        kinds.push(label);
        amounts.push(-1.0e16);
        pvs.push(-1.0e16);
    }

    // New year 1990 inserted while already in `Self::Map`, with padded uppercase label.
    dates.push(d(1990, Month::January, 20));
    kinds.push("  FIXED  ");
    amounts.push(42.5);
    pvs.push(40.0);

    let rows =
        calendar_year_ladder(&dates, &kinds, &amounts, &pvs).expect("72-year Map ladder succeeds");
    assert_eq!(rows.len(), 72);

    assert_eq!(rows[0].year, 1990);
    assert_eq!(rows[0].non_principal.to_bits(), 42.5_f64.to_bits());
    assert_eq!(rows[0].principal.to_bits(), 0.0_f64.to_bits());
    assert_eq!(rows[0].pv.to_bits(), 40.0_f64.to_bits());

    assert_eq!(rows[1].year, 1995);
    assert_eq!(rows[1].non_principal.to_bits(), 0.0_f64.to_bits());
    assert_eq!(rows[1].principal.to_bits(), 500.0_f64.to_bits());
    assert_eq!(rows[1].pv.to_bits(), 450.0_f64.to_bits());

    for i in 0..70_usize {
        let row = &rows[2 + i];
        let expected_year = 2000 + i as i32;
        assert_eq!(row.year, expected_year);
        if is_principal_label(labels[i % labels.len()]) {
            assert_eq!(
                row.principal.to_bits(),
                1.0_f64.to_bits(),
                "year {expected_year} principal Neumaier sum must be exact 1.0"
            );
            assert_eq!(row.non_principal.to_bits(), 0.0_f64.to_bits());
        } else {
            assert_eq!(
                row.non_principal.to_bits(),
                1.0_f64.to_bits(),
                "year {expected_year} non_principal Neumaier sum must be exact 1.0"
            );
            assert_eq!(row.principal.to_bits(), 0.0_f64.to_bits());
        }
        assert_eq!(
            row.pv.to_bits(),
            2.0_f64.to_bits(),
            "year {expected_year} pv Neumaier sum must be exact 2.0"
        );
    }

    // 2. 4-slot kind-label cache eviction followed by invalid 5th label `"bogus"`.
    let d5 = [
        d(2025, Month::January, 1),
        d(2025, Month::February, 1),
        d(2025, Month::March, 1),
        d(2025, Month::April, 1),
        d(2025, Month::May, 1),
    ];
    let k5 = ["fixed", "fee", "notional", "stub", "bogus"];
    let a5 = [10.0, 20.0, 30.0, 40.0, 50.0];
    assert_validation_err_contains(calendar_year_ladder(&d5, &k5, &a5, &a5), "bogus");

    // 3. Cycling > 4 valid labels (evicting slot 0 `"fixed"`, then re-parsing `"fixed"`
    //    and hitting cached `"fee"`).
    let d7 = [
        d(2025, Month::January, 1),
        d(2025, Month::February, 1),
        d(2025, Month::March, 1),
        d(2025, Month::April, 1),
        d(2025, Month::May, 1),
        d(2025, Month::June, 1),
        d(2025, Month::July, 1),
    ];
    let k7 = [
        "fixed", "fee", "notional", "stub", "floating", "fixed", "fee",
    ];
    let a7 = [1.0, 2.0, 100.0, 4.0, 8.0, 16.0, 32.0];
    let rows_7 = calendar_year_ladder(&d7, &k7, &a7, &a7).expect("7-row cache eviction succeeds");
    assert_eq!(rows_7.len(), 1);
    assert_eq!(rows_7[0].non_principal.to_bits(), 63.0_f64.to_bits());
    assert_eq!(rows_7[0].principal.to_bits(), 100.0_f64.to_bits());
    assert_eq!(rows_7[0].pv.to_bits(), 163.0_f64.to_bits());
}
