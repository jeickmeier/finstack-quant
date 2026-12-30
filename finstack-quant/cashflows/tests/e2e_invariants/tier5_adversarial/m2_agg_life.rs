//! Tier 5 adversarial regression tests for M2 Aggregation & Repayment Life
//! (`src/aggregation/life.rs`, `src/aggregation/periods.rs`), closing
//! Challenger 1 `GAP-01`..`GAP-05`.

use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, calendar_year_ladder, cash_total, repayment_life,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, FiscalConfig, Period, PeriodCalendar, PeriodId};
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_currency_mismatch, assert_validation_err_contains, d, money_dec, usd_dec, usd_i,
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
    assert_eq!(got_mixed, 0.2054794520547945);

    // 3. Exact `MAX_EXACT_F64_INT = 1 << 53` transition on BOTH `den = total * 365`
    //    and `weighted_days = w * 1024`.
    for total in [24677258232166_u128, 24677258232167, 24677258232168] {
        let amt = usd_dec(Decimal::from(total));
        for (days, exp) in [
            (1_i64, 0.0027397260273972603_f64),
            (365, 1.0),
            (366, 1.0027397260273974),
        ] {
            let rows = [(as_of + Duration::days(days), amt)];
            let got = repayment_life(rows, as_of, Currency::USD, false)
                .expect("2^53 den seam")
                .expect("some");
            assert_eq!(
                got.to_bits(),
                exp.to_bits(),
                "2^53 den seam mismatch for total={total}, days={days}"
            );
        }
    }

    for (w, exp) in [
        (8796093022206_u128, 2.8054794520544757_f64),
        (8796093022207_u128, 2.8054794520544757_f64),
        (8796093022208_u128, 2.8054794520544757_f64),
        (8796093022209_u128, 2.8054794520544757_f64),
        (8796093022210_u128, 2.8054794520544757_f64),
    ] {
        let rows = [
            (as_of + Duration::days(1024), usd_dec(Decimal::from(w))),
            (as_of + Duration::days(1), usd_i(1)),
        ];
        let got = repayment_life(rows, as_of, Currency::USD, false)
            .expect("2^53 weighted_days seam")
            .expect("some");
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
    // Gregorian span of 7304483 days from year -9999 to 9999.
    assert_eq!(got_extreme, 20012.28219178082);
}

// ---------------------------------------------------------------------------
// GAP-02: aggregate_bucket_many_currencies (> 4 currencies, overflow, collapse)
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap02_aggregate_bucket_many_currencies_overflow_and_trailing_zero_collapse() {
    let q1 = PeriodId::quarter(2025, 1).expect("Q1");
    let periods = [Period::new(
        q1,
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period")];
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
    for (&ccy, amount) in encounter_order
        .iter()
        .zip([100, 200, 300, 400, 500, 600, 700, 800])
    {
        flows_8.push((dt, money_dec(Decimal::from(amount), ccy)));
    }
    for (&ccy, amount) in encounter_order.iter().zip([
        dec!(0.0125),
        dec!(0.025),
        dec!(0.0375),
        dec!(0.05),
        dec!(0.0625),
        dec!(0.075),
        dec!(0.0875),
        dec!(0.1),
    ]) {
        flows_8.push((dt, money_dec(amount, ccy)));
    }
    let agg_8 = aggregate_by_period(&flows_8, &periods).expect("8-ccy bucket succeeds");
    let rows_8 = agg_8.rows();
    assert_eq!(rows_8.len(), 8);
    let got_order: Vec<Currency> = rows_8.iter().map(|(_, ccy, _)| *ccy).collect();
    assert_eq!(
        got_order, encounter_order,
        "many-currency IndexMap must preserve exact first-encounter currency order"
    );
    for (&(_, ccy, total), expected) in rows_8.iter().zip([
        dec!(100.0125),
        dec!(200.025),
        dec!(300.0375),
        dec!(400.05),
        dec!(500.0625),
        dec!(600.075),
        dec!(700.0875),
        dec!(800.1),
    ]) {
        assert_eq!(total.currency(), ccy);
        assert_eq!(total.amount_decimal(), expected);
    }

    let table_8 = agg_8.to_table().expect("8-ccy to_table");
    let TableColumnData::String(ref tbl_ccys) = table_8.get_columns()[1].data else {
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
    let periods = [Period::new(
        q1,
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period")];
    let dt = d(2025, Month::February, 15);

    let one_e28 = Decimal::from_str_exact("10000000000000000000000000000").expect("1e28");
    let one_e_neg28 = dec!(0.0000000000000000000000000001);

    // 1. `[1e28, 1e-28, -1e28]`: `10^28 * 10^28 = 10^56 > i128::MAX` forces
    //    `add_scaled_i128 == None` in BOTH `cash_total` and `aggregate_by_period`.
    let cancel_flows = [
        (dt, usd_dec(one_e28)),
        (dt, usd_dec(one_e_neg28)),
        (dt, usd_dec(-one_e28)),
    ];
    let sum_checked = cash_total(&cancel_flows, Currency::USD)
        .expect("true i128 overflow cancels cleanly in cash_total");
    assert_eq!(sum_checked, usd_dec(one_e_neg28));

    let agg_cancel = aggregate_by_period(&cancel_flows, &periods)
        .expect("true i128 overflow cancels cleanly in aggregate_by_period");
    assert_eq!(
        agg_cancel
            .get_period("2025Q1".parse().expect("period id"))
            .expect("Q1")[&Currency::USD],
        usd_dec(one_e_neg28)
    );

    // 2. Currency mismatch AFTER true `i128` overflow in `cash_total`:
    //    `1e28 + 1e-28` spills to `checked_sum` at index 1, which MUST still surface
    //    `CurrencyMismatch { expected: USD, actual: EUR }` for index 2!
    let mismatch_after_ovf = [
        (dt, usd_dec(one_e28)),
        (dt, usd_dec(one_e_neg28)),
        (dt, money_dec(dec!(1), Currency::EUR)),
    ];
    assert_currency_mismatch(
        cash_total(&mismatch_after_ovf, Currency::USD),
        Currency::USD,
        Currency::EUR,
    );

    // 3. `scaled_i128_to_money == None` trailing-zero collapse returning `Ok`:
    //    `±[5e27, 0.50, 0.50]` -> `|acc_m| = 5e29 + 100 > 2^96 - 1`, exact sum `±(5e27 + 1)`.
    let five_e27 = Decimal::from_str_exact("5000000000000000000000000000").expect("5e27");
    let five_e27_plus_1 = Decimal::from_str_exact("5000000000000000000000000001").expect("5e27+1");

    for (opening, increment, expected_dec) in [
        (five_e27, dec!(0.50), five_e27_plus_1),
        (-five_e27, dec!(-0.50), -five_e27_plus_1),
    ] {
        let collapse_flows = [
            (dt, usd_dec(opening)),
            (dt, usd_dec(increment)),
            (dt, usd_dec(increment)),
        ];
        let got_checked = cash_total(&collapse_flows, Currency::USD)
            .expect("trailing-zero collapse succeeds in cash_total");
        assert_eq!(got_checked, usd_dec(expected_dec));

        let got_period = aggregate_by_period(&collapse_flows, &periods)
            .expect("trailing-zero collapse succeeds in aggregate_by_period");
        assert_eq!(
            got_period
                .get_period("2025Q1".parse().expect("period id"))
                .expect("Q1")[&Currency::USD],
            usd_dec(expected_dec)
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-04: validate_periods non-monotonic PeriodIds, non-adjacent dup, StackBuf>32
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap04_validate_periods_non_monotonic_ids_non_adjacent_dups_and_get_period_bounds() {
    // A fiscal identifier carries no configuration, so periods of one
    // identifier under different fiscal year openings are distinct dates.
    let fiscal = |start_month: u8, id: PeriodId| {
        Period::new(
            id,
            PeriodCalendar::Fiscal(FiscalConfig::new(start_month, 1).expect("fiscal config")),
            false,
        )
        .expect("canonical fiscal period")
    };
    let q1_id: PeriodId = "FY2025Q1".parse().expect("FY2025Q1");
    let q2_id: PeriodId = "FY2025Q2".parse().expect("FY2025Q2");

    // 1. Valid non-overlapping periods with DESCENDING PeriodIds:
    //    hits `periods.windows(2).all(|w| w[0].id < w[1].id) == false` -> FxHashSet -> Ok(()).
    //    FY2025Q2 opening February 1 is [2024-05-01, 2024-08-01); FY2025Q1
    //    opening January 1 is [2025-01-01, 2025-04-01).
    let descending_periods = [fiscal(2, q2_id), fiscal(1, q1_id)];
    let flows = [
        (d(2024, Month::June, 1), usd_i(111)),
        (d(2025, Month::February, 1), usd_i(222)),
    ];
    let agg = aggregate_by_period(&flows, &descending_periods)
        .expect("descending non-overlapping PeriodIds must succeed");
    let rows = agg.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, q2_id);
    assert_eq!(rows[0].2, usd_i(111));
    assert_eq!(rows[1].0, q1_id);
    assert_eq!(rows[1].2, usd_i(222));

    // 2. Non-adjacent duplicate PeriodId `[FY2025Q1, FY2025Q2, FY2025Q1]` caught by
    //    FxHashSet: under an April 1 opening they are [2024-04-01, 2024-07-01) and
    //    [2024-07-01, 2024-10-01), and under January 1 FY2025Q1 is [2025-01-01, 2025-04-01).
    let non_adj_dup = [fiscal(4, q1_id), fiscal(4, q2_id), fiscal(1, q1_id)];
    assert_validation_err_contains(aggregate_by_period(&flows, &non_adj_dup), "duplicate");

    // 3. `PeriodAggregation::get_period` on negative/boundary years (`-9999Q1`, `0Q2`, `9998Q4`).
    let neg_q1 = PeriodId::quarter(-9999, 1).expect("-9999Q1");
    let zero_q2 = PeriodId::quarter(0, 2).expect("0Q2");
    let max_q4 = PeriodId::quarter(9998, 4).expect("9998Q4");
    let boundary_periods = [
        Period::new(
            neg_q1,
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            false,
        )
        .expect("canonical period"),
        Period::new(
            zero_q2,
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            false,
        )
        .expect("canonical period"),
        Period::new(
            max_q4,
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            false,
        )
        .expect("canonical period"),
    ];
    let boundary_flows = [
        (d(-9999, Month::February, 1), usd_i(10)),
        (d(0, Month::May, 1), usd_i(20)),
        (d(9998, Month::November, 1), usd_i(30)),
    ];
    let agg_bounds = aggregate_by_period(&boundary_flows, &boundary_periods)
        .expect("boundary year aggregation succeeds");
    assert_eq!(
        agg_bounds.get_period(neg_q1).expect("-9999Q1 lookup")[&Currency::USD],
        usd_i(10)
    );
    assert_eq!(
        agg_bounds.get_period(zero_q2).expect("0Q2 lookup")[&Currency::USD],
        usd_i(20)
    );
    assert_eq!(
        agg_bounds.get_period(max_q4).expect("9998Q4 lookup")[&Currency::USD],
        usd_i(30)
    );
}

// ---------------------------------------------------------------------------
// GAP-05: calendar_year_ladder over many out-of-order years
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap05_calendar_year_ladder_out_of_order_years_cancel_exactly() {
    let kinds = [
        CFKind::Fixed,
        CFKind::Floating,
        CFKind::Fee,
        CFKind::Recovery,
        CFKind::Amortization,
        CFKind::PrePayment,
        CFKind::Notional,
    ];
    let row = |date, amount: i64, kind: CFKind| {
        let mut params = CashFlowParams::new(date, None, usd_i(amount), kind, 0.0, None);
        if kind.is_principal_like() {
            params = params.with_principal(usd_i(-amount), date);
        }
        params.build().expect("cash row")
    };
    let wide = 10_000_000_000_000_000;

    // 2000..2070 ascending, then 1995, then the same 70 years in reverse.
    let mut rows = Vec::new();
    for i in 0..70_usize {
        let date = d(2000 + i as i32, Month::June, 15);
        rows.push(row(date, wide, kinds[i % kinds.len()]));
    }
    rows.push(row(d(1995, Month::March, 10), 500, CFKind::Notional));
    for i in (0..70_usize).rev() {
        let year = 2000 + i as i32;
        let kind = kinds[i % kinds.len()];
        rows.push(row(d(year, Month::July, 1), 1, kind));
        rows.push(row(d(year, Month::December, 1), -wide, kind));
    }

    let ladder = calendar_year_ladder(&rows).expect("71-year ladder");
    assert_eq!(ladder.len(), 71);
    assert_eq!(ladder[0].year, 1995);
    assert_eq!(ladder[0].principal_cash, usd_i(500));
    assert_eq!(ladder[0].other_cash, usd_i(0));
    for (i, row) in ladder[1..].iter().enumerate() {
        assert_eq!(row.year, 2000 + i as i32);
        // The last three kinds in the cycle are principal.
        let (principal, other) = if i % kinds.len() >= 4 { (1, 0) } else { (0, 1) };
        assert_eq!(row.principal_cash, usd_i(principal), "{}", row.year);
        assert_eq!(row.other_cash, usd_i(other), "{}", row.year);
    }
}
