use super::*;
use crate::types::OptionType;
use time::macros::date;

fn call() -> OptionMarketParams {
    OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.02,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    }
}

fn put() -> OptionMarketParams {
    OptionMarketParams {
        spot: 50.0,
        strike: 52.0,
        rate: 0.03,
        dividend_yield: 0.01,
        volatility: 0.3,
        time_to_expiry: 30.0 / 365.0,
        option_type: OptionType::Put,
    }
}

/// Columns: spot, option value, delta, shares, cash, interest, dividends,
/// P&L, gamma-theta estimate, cumulative P&L.
fn assert_rows(ledger: &DeltaHedgeLedger, expected: &[[f64; 10]]) {
    assert_eq!(ledger.rows.len(), expected.len());
    for (row, expected) in ledger.rows.iter().zip(expected) {
        let actual = [
            row.spot,
            row.option_value,
            row.delta,
            row.shares,
            row.cash,
            row.interest,
            row.dividends,
            row.pnl,
            row.gamma_theta_pnl,
            row.cumulative_pnl,
        ];
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-11,
                "{} actual {actual} expected {expected}",
                row.date
            );
        }
        // Every trade is at the close, so wealth is the P&L to date.
        let wealth = row.cash + row.shares * row.spot + ledger.quantity * row.option_value;
        assert!((wealth - row.cumulative_pnl).abs() < 1e-11);
    }
}

/// A short one-year call opened at 100 and rebalanced a week later at 103.
///
/// Textbook Black–Scholes at 40 digits (mpmath): the call is worth 9.2270 with
/// delta 0.58685, then 10.9716 with delta 0.64154 over the remaining 358 days.
/// The opening cash is 9.2270 - 58.6851 = -49.4581. A week of interest is
/// -49.4581 × 5% × 7/365 = -0.04743 and of dividends 0.58685 × 103 × 2% × 7/365
/// = 0.02318. The shares gain 0.58685 × 3 = 1.76055 and the call costs 1.74461,
/// so the P&L is -0.00830. Buying 0.05469 shares at 103 leaves cash of -55.1155.
#[test]
fn short_call_ledger_matches_the_hand_calculation() {
    let ledger = delta_hedge(
        &call(),
        -1.0,
        date!(2025 - 01 - 15),
        &[(date!(2025 - 01 - 22), 103.0)],
    )
    .expect("ledger");
    assert_eq!(ledger.rows[0].date, date!(2025 - 01 - 15));
    assert_eq!(ledger.rows[1].date, date!(2025 - 01 - 22));
    #[rustfmt::skip]
    assert_rows(&ledger, &[
        [100.0, 9.227_005_508_154_047, 0.586_851_146_134_764, 0.586_851_146_134_764,
         -49.458_109_105_322_35, 0.0, 0.0, 0.0, 0.0, 0.0],
        [103.0, 10.971_618_689_151_677, 0.641_542_014_671_015_9, 0.641_542_014_671_015_9,
         -55.115_509_508_829_18, -0.047_425_584_073_596_774, 0.023_184_639_800_721_36,
         -0.008_300_686_866_213_916, -0.011_915_172_237_569_898, -0.008_300_686_866_213_916],
    ]);
}

/// Ten long puts to expiry: a long put is hedged with a long share position,
/// pays 52 - 47 = 5 on the last date, and the hedge is closed there. Same
/// independent source as above.
#[test]
fn long_put_ledger_runs_to_the_expiry_payoff() {
    let ledger = delta_hedge(
        &put(),
        10.0,
        date!(2025 - 03 - 03),
        &[(date!(2025 - 03 - 13), 49.0), (date!(2025 - 04 - 02), 47.0)],
    )
    .expect("ledger");
    #[rustfmt::skip]
    assert_rows(&ledger, &[
        [50.0, 2.866_938_737_869_128_7, -0.652_635_765_453_332_2, 6.526_357_654_533_322,
         -354.987_270_105_357_37, 0.0, 0.0, 0.0, 0.0, 0.0],
        [49.0, 3.344_458_735_779_320_5, -0.786_399_495_935_989_7, 7.863_994_959_359_896,
         -420.735_654_284_392_1, -0.291_770_358_990_704_7, 0.087_614_116_458_118_56,
         -1.955_313_917_963_990_2, -2.216_637_785_121_231, -1.955_313_917_963_990_2],
        [47.0, 5.0, 0.0, 0.0,
         -51.616_986_646_402_06, -0.691_620_253_618_178_8, 0.202_524_801_693_104_2,
         0.338_327_271_561_926_5, -3.322_359_034_310_026, -1.616_986_646_402_063_7],
    ]);
}

#[test]
fn delta_hedge_rejects_dates_out_of_order_or_past_expiry() {
    let as_of = date!(2025 - 03 - 03);
    let run = |closes: &[(Date, f64)]| delta_hedge(&put(), -1.0, as_of, closes);
    for closes in [
        &[][..],
        &[(as_of, 50.0)],
        &[(date!(2025 - 02 - 28), 50.0)],
        &[(date!(2025 - 03 - 05), 50.0), (date!(2025 - 03 - 05), 51.0)],
        &[(date!(2025 - 03 - 06), 50.0), (date!(2025 - 03 - 05), 51.0)],
        &[(date!(2025 - 03 - 05), 0.0)],
        &[(date!(2025 - 03 - 05), f64::NAN)],
    ] {
        assert!(run(closes).is_err(), "{closes:?}");
    }
    // The option expires on 2 April, 30 days after the trade.
    let error = run(&[(date!(2025 - 04 - 03), 50.0)]).expect_err("past expiry");
    assert!(error.to_string().contains("2025-04-03"), "{error}");
}

#[test]
fn delta_hedge_rejects_an_unhedgeable_position() {
    let closes = [(date!(2025 - 03 - 05), 50.0)];
    let as_of = date!(2025 - 03 - 03);
    for quantity in [0.0, f64::NAN, f64::INFINITY] {
        assert!(delta_hedge(&put(), quantity, as_of, &closes).is_err());
    }
    for market in [
        OptionMarketParams {
            volatility: 0.0,
            ..put()
        },
        OptionMarketParams {
            time_to_expiry: 0.0,
            ..put()
        },
    ] {
        assert!(delta_hedge(&market, 1.0, as_of, &closes).is_err());
    }
}

#[test]
fn delta_hedge_table_and_wire_keep_every_row() {
    let ledger = delta_hedge(
        &call(),
        -1.0,
        date!(2025 - 01 - 15),
        &[
            (date!(2025 - 01 - 16), 100.5),
            (date!(2025 - 01 - 17), 99.8),
        ],
    )
    .expect("ledger");
    let table = serde_json::to_value(ledger.to_table().expect("table")).expect("wire");
    let names: Vec<_> = table["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .map(|column| column["name"].as_str().expect("name").to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "date",
            "spot",
            "option_value",
            "delta",
            "shares",
            "cash",
            "interest",
            "dividends",
            "pnl",
            "gamma_theta_pnl",
            "cumulative_pnl"
        ]
    );
    let restored: DeltaHedgeLedger =
        serde_json::from_value(serde_json::to_value(&ledger).expect("serialize")).expect("restore");
    assert_eq!(restored, ledger);
}
