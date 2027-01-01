//! Basis, implied repo and cheapest-to-deliver selection.
//!
//! Reference values come from a standalone script on QuantLib dates
//! (`.plans/notebook-analyst-remediation/o4-references/bond_future_basis.py`).

use super::fixtures::{flat_curve, treasury};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::{
    Instrument, ListedFutureTerms, Position, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{
    BondFuture, DeliverableBond, bond_future_basis,
};
use time::macros::date;

fn quoted(mut bond: Bond, clean_price_pct: f64) -> Bond {
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(clean_price_pct);
    bond
}

/// Ten contracts from 108 delivering `basket` on `delivery`.
fn future(basket: Vec<(Bond, f64)>, delivery: Date, quoted_price: Option<f64>) -> BondFuture {
    let mut terms = ListedFutureTerms::new(
        10.0,
        1_000.0,
        Currency::USD,
        108.0,
        delivery,
        delivery,
        Position::Long,
    )
    .expect("terms");
    terms.quoted_price = quoted_price;
    BondFuture::builder()
        .id("UST".into())
        .terms(terms)
        .delivery_start(delivery)
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(
            basket
                .into_iter()
                .map(|(bond, conversion_factor)| DeliverableBond {
                    bond,
                    conversion_factor,
                })
                .collect(),
        )
        .discount_curve_id("USD-TREASURY".into())
        .repo_curve_id("USD-REPO".into())
        .build()
        .expect("future")
}

/// Bond curve given by its discount factors, repo curve at 4.2% continuous.
fn market(as_of: Date, df_1y: f64, df_30y: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_curve("USD-TREASURY", as_of, df_1y, df_30y))
        .expect("Treasury curve")
        .insert(flat_curve(
            "USD-REPO",
            as_of,
            0.958_869_780_572_484_5,
            0.283_654_026_499_770_4,
        ))
        .expect("repo curve")
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() < tolerance,
        "actual={actual}, expected={expected}"
    );
}

/// Implied repo rates published to four decimals with MathWorks
/// `bndfutimprepo` and `tfutimprepo`. The last bond pays a coupon before
/// delivery; the published rate reinvests it at 1.8% instead of the implied
/// 2.0%, which moves the rate by less than 1e-6. The published dates are
/// settlement dates, so the trade settles the same day.
#[test]
fn implied_repo_matches_published_examples() {
    for (coupon, maturity, clean, futures, factor, trade, delivery, published) in [
        (
            0.0875,
            date!(2020 - 08 - 15),
            129.0,
            98.0,
            1.3136,
            date!(2000 - 09 - 21),
            date!(2000 - 12 - 29),
            0.0584,
        ),
        (
            0.06,
            date!(2009 - 08 - 15),
            114.4160,
            114.1201,
            1.0,
            date!(2002 - 11 - 15),
            date!(2002 - 12 - 15),
            0.0200,
        ),
        (
            0.0575,
            date!(2010 - 08 - 15),
            113.1710,
            113.7090,
            0.9854,
            date!(2002 - 11 - 15),
            date!(2003 - 03 - 15),
            0.0200,
        ),
    ] {
        let mut bond = quoted(
            treasury("UST", coupon, date!(2000 - 02 - 15), maturity),
            clean,
        );
        bond.settlement_convention = Some(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        );
        let contract = future(vec![(bond, factor)], delivery, Some(futures));
        let basis = bond_future_basis(
            &contract,
            &market(trade, 0.960_789_439_152_323_2, 0.301_194_211_912_202_14),
            trade,
        )
        .expect("basis");
        close(
            basis.rows[0].implied_repo.expect("implied repo"),
            published,
            5e-5,
        );
    }
}

/// Trade 15 July 2025 for settlement the next day, delivery 22 September, a
/// 110.75 futures quote, bond curve 4% and repo curve 4.2%. The 3-7/8s receive
/// their 15 August coupon before delivery.
#[test]
fn quoted_basket_ranks_by_implied_repo() {
    let as_of = date!(2025 - 07 - 15);
    let contract = future(
        vec![
            (
                quoted(
                    treasury(
                        "4.5S-33",
                        0.045,
                        date!(2023 - 11 - 15),
                        date!(2033 - 11 - 15),
                    ),
                    100.875,
                ),
                0.9058,
            ),
            (
                quoted(
                    treasury(
                        "3.875S-33",
                        0.03875,
                        date!(2023 - 08 - 15),
                        date!(2033 - 08 - 15),
                    ),
                    96.75,
                ),
                0.8698,
            ),
        ],
        date!(2025 - 09 - 22),
        Some(110.75),
    );
    let market = market(as_of, 0.960_789_439_152_323_2, 0.301_194_211_912_202_14);
    let basis = bond_future_basis(&contract, &market, as_of).expect("basis");
    assert_eq!(basis.futures_price, 110.75);
    assert_eq!(basis.delivery_date, date!(2025 - 09 - 22));
    assert_eq!(basis.ctd_bond_id, "3.875S-33");
    // dirty, invoice, gross basis, carry, net basis, implied repo
    // Forward clean is carried from settlement (2025-07-16) using the quoted
    // dirty price on the flat 4.2% continuous ACT/365F repo curve.
    let expected = [
        [
            101.633_152_173_913_05,
            101.907_023_913_043_49,
            0.557_65,
            0.033_157_740_136_871_894,
            0.524_492_259_863_123_4,
            0.014_266_104_869_797_814,
        ],
        [
            98.366_367_403_314_91,
            96.730_485_869_565_21,
            0.419_65,
            -0.042_943_327_447_090_95,
            0.462_593_327_447_095_25,
            0.016_413_895_830_712_563,
        ],
    ];
    for (row, expected) in basis.rows.iter().zip(expected) {
        let actual = [
            row.dirty_price,
            row.invoice_price,
            row.gross_basis,
            row.carry,
            row.net_basis,
            row.implied_repo.expect("implied repo"),
        ];
        for (actual, expected) in actual.into_iter().zip(expected) {
            close(actual, expected, 1e-10);
        }
    }
    assert_eq!(
        basis.rows.iter().map(|row| row.is_ctd).collect::<Vec<_>>(),
        [false, true]
    );

    // The metrics are the cheapest bond's row.
    let ids = [
        MetricId::ConversionFactor,
        MetricId::GrossBasis,
        MetricId::NetBasis,
        MetricId::ImpliedRepo,
    ];
    let result = contract
        .price_with_metrics(&market, as_of, &ids, PricingOptions::default())
        .expect("metrics");
    for (id, expected) in ids
        .iter()
        .zip([0.8698, expected[1][2], expected[1][4], expected[1][5]])
    {
        close(result.get_measures()[id], expected, 1e-10);
    }

    let table = basis.to_table().expect("valid table");
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        table
            .get_columns()
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        [
            "bond_id",
            "clean_price",
            "dirty_price",
            "conversion_factor",
            "invoice_price",
            "gross_basis",
            "carry",
            "net_basis",
            "implied_repo",
            "is_ctd",
        ]
    );
}

/// Unquoted basket at flat 4% and 7% bond yields. High yields favour the
/// longer bond, and price, factor and DV01 all move to it.
#[test]
fn a_yield_move_switches_the_bond_that_drives_price_and_dv01() {
    let as_of = date!(2025 - 01 - 15);
    let contract = future(
        vec![
            (
                treasury(
                    "2.5S-32",
                    0.025,
                    date!(2024 - 02 - 15),
                    date!(2032 - 02 - 15),
                ),
                0.8198,
            ),
            (
                treasury(
                    "4.5S-34",
                    0.045,
                    date!(2024 - 02 - 15),
                    date!(2034 - 02 - 15),
                ),
                0.9034,
            ),
        ],
        date!(2025 - 09 - 22),
        None,
    );
    for (df_1y, df_30y, ctd, factor, price, dv01) in [
        (
            0.960_789_439_152_323_2,
            0.301_194_211_912_202_14,
            "2.5S-32",
            0.8198,
            111.587_746_084_451_51,
            -662.429_250_603_509,
        ),
        (
            0.932_393_819_905_948_3,
            0.122_456_428_252_981_9,
            "4.5S-34",
            0.9034,
            90.708_736_171_723_98,
            -630.248_346_388_810_9,
        ),
    ] {
        let market = market(as_of, df_1y, df_30y);
        let result = contract
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::FuturesPrice,
                    MetricId::ConversionFactor,
                    MetricId::NetBasis,
                    MetricId::Dv01,
                ],
                PricingOptions::default(),
            )
            .expect("metrics");
        close(result.get_measures()["futures_price"], price, 1e-9);
        assert_eq!(result.get_measures()["conversion_factor"], factor);
        // Delivering the cheapest bond breaks even at the model price.
        close(result.get_measures()["net_basis"], 0.0, 1e-10);
        close(result.get_measures()["dv01"], dv01, 1e-6);
        assert_eq!(
            bond_future_basis(&contract, &market, as_of)
                .expect("basis")
                .ctd_bond_id,
            ctd
        );
    }
}

/// With delivery on the trade date no time passes, so there is no repo rate.
/// The lowest net basis then picks the bond.
#[test]
fn basis_inside_the_delivery_window_has_no_implied_repo() {
    let as_of = date!(2025 - 09 - 22);
    let bond = |id, clean| {
        quoted(
            treasury(id, 0.045, date!(2023 - 11 - 15), date!(2033 - 11 - 15)),
            clean,
        )
    };
    let contract = future(
        vec![
            (bond("DEAR", 101.0), 0.9058),
            (bond("CHEAP", 100.0), 0.9058),
        ],
        as_of,
        Some(110.0),
    );
    let market = market(as_of, 0.960_789_439_152_323_2, 0.301_194_211_912_202_14);
    let basis = bond_future_basis(&contract, &market, as_of).expect("basis");
    assert_eq!(basis.ctd_bond_id, "CHEAP");
    assert!(basis.rows.iter().all(|row| row.implied_repo.is_none()));
    let error = contract
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedRepo],
            PricingOptions::default(),
        )
        .expect_err("no implied repo rate");
    assert!(
        error.to_string().contains("no implied repo rate"),
        "{error}"
    );
}

/// Rec 01 §4: phase-aware interim receipts retain an ex-dividend coupon paid
/// after delivery when `delivery` falls inside the bond's ex-coupon window
/// (`settlement < first_ex_date <= delivery < coupon_date`), whereas a
/// date-only `(settlement, delivery]` filter misses it.
#[test]
fn ex_coupon_delivery_retains_post_delivery_coupon() {
    let as_of = date!(2025 - 07 - 15);
    // Coupon pays 2025-08-15; with a 7-business-day ex-coupon window on USNY,
    // first_ex_date is 2025-08-06. Deliver on 2025-08-12 (inside ex-window,
    // before the 2025-08-15 coupon date): seller retains the 2025-08-15 coupon.
    let mut bond_ex = quoted(
        treasury(
            "EX-GILT",
            0.04,
            date!(2023 - 08 - 15),
            date!(2033 - 08 - 15),
        ),
        100.0,
    );
    bond_ex.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            ex_coupon_days: 7,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: Some("weekends_only".into()),
            settlement_calendar_id: Some("weekends_only".into()),
        },
    );
    let delivery = date!(2025 - 08 - 12);
    let contract = future(vec![(bond_ex, 1.0)], delivery, Some(100.0));
    let mkt = market(as_of, 0.960_789_439_152_323_2, 0.301_194_211_912_202_14);
    let basis = bond_future_basis(&contract, &mkt, as_of).expect("ex-coupon basis");
    let row = &basis.rows[0];
    // Delivery accrued is negative inside the ex-window; invoice = 100 + negative accrued.
    assert!(
        row.invoice_price < 100.0,
        "ex-coupon delivery must have negative delivery accrued, invoice={}",
        row.invoice_price
    );
    // Because the seller retains the $2.00 coupon paid 3 days after delivery,
    // implied repo is near +4% (bond coupon yield), NOT deeply negative (~-25%).
    let repo = row.implied_repo.expect("implied repo");
    assert!(
        repo > 0.02 && repo < 0.06,
        "retained post-delivery ex-coupon must keep implied repo near coupon rate, got {repo}"
    );
}

/// Rec 01 §8: multi-bond `ConversionFactor` with an observed mark and no
/// `repo_curve_id` ranks deliverables by implied repo without requiring carry.
#[test]
fn multi_bond_conversion_factor_with_observed_mark_needs_no_repo_curve() {
    let as_of = date!(2025 - 07 - 15);
    let mut contract = future(
        vec![
            (
                quoted(
                    treasury(
                        "4.5S-33",
                        0.045,
                        date!(2023 - 11 - 15),
                        date!(2033 - 11 - 15),
                    ),
                    100.875,
                ),
                0.9058,
            ),
            (
                quoted(
                    treasury(
                        "3.875S-33",
                        0.03875,
                        date!(2023 - 08 - 15),
                        date!(2033 - 08 - 15),
                    ),
                    96.75,
                ),
                0.8698,
            ),
        ],
        date!(2025 - 09 - 22),
        Some(110.75),
    );
    contract.repo_curve_id = None;
    let res = contract
        .price_with_metrics(
            &MarketContext::new(),
            as_of,
            &[
                MetricId::ConversionFactor,
                MetricId::GrossBasis,
                MetricId::ImpliedRepo,
            ],
            PricingOptions::default(),
        )
        .expect("observed-mark CTD metrics without repo_curve_id");
    assert_eq!(res.get_measures()[&MetricId::ConversionFactor], 0.8698);
}
