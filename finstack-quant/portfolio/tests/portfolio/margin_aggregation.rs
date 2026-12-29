//! Quantity scaling, netting-set aggregation and FX conversion through
//! `margin::portfolio_margin` on real repos and cleared swaps.
//!
//! Independent USD controls for the January repo book (decimal worksheet).
//! Principal changes hands on January 2 and is repaid February 1. The 30 days
//! of ACT/360 interest at 6% give 0.5% of principal at zero discount rates.
//! With no OTC CSA, positive PV is a VM receipt. Only VM paid by the desk
//! increases a set's total collateral. The repo short-rate approximation uses
//! 31 days remaining from January 1 on ACT/365, one basis point of principal,
//! and the ISDA SIMM v2.6 D.2 regular 3M weight of 90. Concentration is inactive.
//! The dollar tolerance allows binary64 summation of the independently rounded
//! controls. VM on the domestic book is exact.

use crate::common::{FixedTrade, base_date, fx_matrix, market_with_usd};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_margin::calculators::im::ClearingHouseImCalculator;
use finstack_quant_margin::types::{NettingSetId, OtcMarginSpec};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::margin::{NettingSetMargin, PortfolioMarginResult, portfolio_margin};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::{DUMMY_ENTITY_ID, Entity};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::rates::repo::{CollateralSpec, Repo};
use rust_decimal::Decimal;
use std::sync::Arc;
use time::macros::date;

fn usd_repo(id: &str, principal: i64) -> Repo {
    Repo::term(
        id,
        Money::from((principal, Currency::USD)),
        CollateralSpec::new("UST-10Y", 300_000.0, "UST_10Y_PRICE"),
        0.06,
        date!(2024 - 01 - 02),
        date!(2024 - 02 - 01),
        "USD",
    )
    .expect("USD term repo")
}

fn eur_repo() -> Repo {
    Repo::builder()
        .id("EUR-REPO".into())
        .cash_amount(Money::from((400_000_000_i64, Currency::EUR)))
        .collateral(CollateralSpec::new("BUND", 500_000.0, "BUND_PRICE"))
        .repo_rate(Decimal::new(6, 2))
        .start_date(date!(2024 - 01 - 02))
        .maturity(date!(2024 - 02 - 01))
        .day_count(DayCount::Act360)
        .haircut(0.02)
        .business_day_convention(BusinessDayConvention::Following)
        .discount_curve_id("EUR".into())
        .calendar_id_opt(Some("target2".into()))
        .build()
        .expect("EUR term repo")
}

fn mixed_market() -> MarketContext {
    market_with_usd()
        .insert(DiscountCurve::flat("EUR", base_date(), 0.0, DayCount::Act365F).expect("EUR curve"))
        .expect("EUR market")
        .insert_fx(fx_matrix(1.10))
}

fn position(
    id: &str,
    instrument: impl Instrument + 'static,
    quantity: f64,
    unit: PositionUnit,
) -> Position {
    Position::new(
        id,
        DUMMY_ENTITY_ID,
        instrument.id().to_owned(),
        Arc::new(instrument),
        quantity,
        unit,
    )
    .expect("position")
}

fn run(
    positions: impl IntoIterator<Item = Position>,
    market: &MarketContext,
    as_of: Date,
) -> PortfolioMarginResult {
    let mut builder = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID));
    for p in positions {
        builder = builder.position(p);
    }
    let portfolio = builder.build().expect("portfolio");
    portfolio_margin(&portfolio, market, as_of, &FxHashMap::default()).expect("margin run")
}

fn check_totals(result: &PortfolioMarginResult, im: f64, vm: f64, total: f64) {
    assert!(
        result.degraded_positions.is_empty(),
        "{:?}",
        result.degraded_positions
    );
    assert_eq!(result.positions_without_margin, 0);
    assert_eq!(result.base_currency, Currency::USD);
    assert!(
        (result.total_initial_margin.amount() - im).abs() < 1e-9,
        "IM {}",
        result.total_initial_margin
    );
    assert_eq!(result.total_variation_margin.amount(), vm);
    assert!(
        (result.total_margin.amount() - total).abs() < 1e-9,
        "total {}",
        result.total_margin
    );
}

fn check_set(margin: &NettingSetMargin, im: f64, vm: f64, total: f64) {
    assert_eq!(margin.initial_margin.currency(), Currency::USD);
    assert_eq!(margin.variation_margin.currency(), Currency::USD);
    assert_eq!(margin.total_margin.currency(), Currency::USD);
    assert!(margin.is_approximate);
    assert!(
        (margin.initial_margin.amount() - im).abs() < 1e-9,
        "IM {}",
        margin.initial_margin
    );
    assert_eq!(margin.variation_margin.amount(), vm);
    assert!(
        (margin.total_margin.amount() - total).abs() < 1e-9,
        "total {}",
        margin.total_margin
    );
}

#[test]
fn b6_simm_im_scales_with_position_quantity() {
    for (lots, im, vm, total) in [
        (
            1.0,
            152_876.712_328_767_1,
            -1_000_000.0,
            152_876.712_328_767_1,
        ),
        (
            -1.0,
            152_876.712_328_767_1,
            1_000_000.0,
            1_152_876.712_328_767_2,
        ),
        (
            10.0,
            1_528_767.123_287_671_2,
            -10_000_000.0,
            1_528_767.123_287_671_2,
        ),
    ] {
        let p = position(
            "pos-a",
            usd_repo("A", 200_000_000),
            lots,
            PositionUnit::Notional(None),
        );
        let result = run([p], &market_with_usd(), base_date());
        check_totals(&result, im, vm, total);
        check_set(
            &result.by_netting_set[&NettingSetId::bilateral("A", "REPO_NETTING")],
            im,
            vm,
            total,
        );
    }
}

#[test]
fn b6_short_position_nets_simm_sensitivities() {
    let result = run(
        [
            position(
                "long",
                usd_repo("A", 200_000_000),
                5.0,
                PositionUnit::Notional(None),
            ),
            position(
                "short",
                usd_repo("A", 200_000_000),
                -5.0,
                PositionUnit::Notional(None),
            ),
        ],
        &market_with_usd(),
        base_date(),
    );
    check_totals(&result, 0.0, 0.0, 0.0);
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("A", "REPO_NETTING")],
        0.0,
        0.0,
        0.0,
    );
}

#[test]
fn b6_cleared_swap_requires_a_ccp_exposure_base_and_still_marks_vm() {
    // The IRS has no approved CCP scan-risk base. Its MtM cannot supply IM.
    // Independent QuantLib Federal Reserve/SOFR cashflow worksheet for the
    // canonical USD payer on Dec 20 gives $276,204.292821 per swap. The cleared
    // CSA has zero VM MTA and rounds deliveries up to a whole dollar.
    let as_of = date!(2023 - 12 - 20);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("discount"))
        .expect("discount market")
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act360).expect("forward"))
        .expect("forward market");
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.margin_spec =
        Some(OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").expect("LCH terms"));
    for (lots, vm) in [
        (1.0, -276_205.0),
        (-1.0, 276_205.0),
        (10.0, -2_762_043.0),
        (-10.0, 2_762_043.0),
    ] {
        let p = position("swap", swap.clone(), lots, PositionUnit::Notional(None));
        let result = run([p], &market, as_of);
        assert_eq!(result.degraded_positions.len(), 1);
        assert!(
            result.degraded_positions[0]
                .1
                .contains("requires an explicit CCP exposure base")
        );
        let set = &result.by_netting_set[&NettingSetId::cleared("LCH")];
        assert!(set.is_approximate);
        assert_eq!(set.initial_margin.amount(), 0.0);
        assert_eq!(set.variation_margin.amount(), vm);
    }
}

#[test]
fn b6_lch_proxy_charges_gross_exposure_in_both_directions() {
    // Explicit scan-risk bases for one long, one short, two gross lots
    // and ten gross lots. LCH SwapClear's conservative proxy rate is 2%.
    let calculator = ClearingHouseImCalculator::for_ccp("LCH");
    for (exposure, im) in [(100_i64, 2_i64), (-100, 2), (200, 4), (1_000, 20)] {
        let result = calculator
            .calculate_conservative(Money::from((exposure, Currency::USD)))
            .expect("CCP IM");
        assert_eq!(result, Money::from((im, Currency::USD)));
    }
}

#[test]
fn b6_cleared_im_through_portfolio_margin_charges_gross_stated_exposure() {
    // End to end through `portfolio_margin`. The trade states a USD 100 CCP
    // exposure base per unit of notional; no shipped instrument supplies one.
    // LCH SwapClear's conservative proxy rate is 2% of gross exposure, so one
    // long lot and one short lot each post 2, an offsetting pair posts 4 (the
    // proxy does not net) and ten lots post 20.
    let trade = FixedTrade {
        id: "irs-cleared".to_owned(),
        netting_set: NettingSetId::cleared("LCH"),
        ir_delta_5y: 0.0,
        mtm: Money::from((1_i64, Currency::USD)),
        margin_spec: None,
        exposure_base: Some(Money::from((100_i64, Currency::USD))),
        expiry: date!(2025 - 01 - 01),
        attributes: Default::default(),
    };
    for (lots, im) in [
        (&[1.0][..], 2_i64),
        (&[-1.0][..], 2),
        (&[1.0, -1.0][..], 4),
        (&[10.0][..], 20),
    ] {
        let positions = lots.iter().enumerate().map(|(i, &quantity)| {
            position(
                &format!("pos-{i}"),
                trade.clone(),
                quantity,
                PositionUnit::Notional(None),
            )
        });
        let result = run(positions, &MarketContext::new(), base_date());
        assert!(
            result.degraded_positions.is_empty(),
            "{:?}",
            result.degraded_positions
        );
        let set = &result.by_netting_set[&NettingSetId::cleared("LCH")];
        assert!(set.is_approximate);
        assert_eq!(set.initial_margin, Money::from((im, Currency::USD)));
        assert_eq!(
            result.total_initial_margin,
            Money::from((im, Currency::USD))
        );
    }
}

#[test]
fn calculate_sums_netting_sets_into_portfolio_totals() {
    let result = run(
        [
            position(
                "pos-a",
                usd_repo("A", 200_000_000),
                1.0,
                PositionUnit::Units,
            ),
            position(
                "pos-b",
                usd_repo("B", 100_000_000),
                1.0,
                PositionUnit::Units,
            ),
        ],
        &market_with_usd(),
        base_date(),
    );
    assert_eq!(result.by_netting_set.len(), 2);
    assert_eq!(result.total_positions, 2);
    assert_eq!(result.notes.len(), 2);
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("A", "REPO_NETTING")],
        152_876.712_328_767_1,
        -1_000_000.0,
        152_876.712_328_767_1,
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("B", "REPO_NETTING")],
        76_438.356_164_383_56,
        -500_000.0,
        76_438.356_164_383_56,
    );
    check_totals(
        &result,
        229_315.068_493_150_7,
        -1_500_000.0,
        229_315.068_493_150_7,
    );
}

#[test]
fn calculate_nets_negative_vm_but_only_positive_vm_adds_to_total_margin() {
    let result = run(
        [
            position(
                "pos-a",
                usd_repo("A", 60_000_000),
                -1.0,
                PositionUnit::Units,
            ),
            position(
                "pos-b",
                usd_repo("B", 100_000_000),
                1.0,
                PositionUnit::Units,
            ),
        ],
        &market_with_usd(),
        base_date(),
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("A", "REPO_NETTING")],
        45_863.013_698_630_14,
        300_000.0,
        345_863.013_698_630_15,
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("B", "REPO_NETTING")],
        76_438.356_164_383_56,
        -500_000.0,
        76_438.356_164_383_56,
    );
    check_totals(
        &result,
        122_301.369_863_013_7,
        -200_000.0,
        422_301.369_863_013_7,
    );
}

#[test]
fn foreign_currency_netting_set_carries_simm_fx_delta() {
    let usd = position("usd", usd_repo("A", 100_000_000), 1.0, PositionUnit::Units);
    let eur = position("eur", eur_repo(), 1.0, PositionUnit::Units);
    let usd_set = NettingSetId::bilateral("A", "REPO_NETTING");
    let eur_set = NettingSetId::bilateral("EUR-REPO", "REPO_NETTING");
    let single = run([usd.clone()], &market_with_usd(), base_date());
    let mixed = run([usd, eur], &mixed_market(), base_date());
    assert_eq!(mixed.by_netting_set.len(), 2);
    check_totals(
        &single,
        76_438.356_164_383_56,
        -500_000.0,
        76_438.356_164_383_56,
    );
    for result in [&single, &mixed] {
        let margin = &result.by_netting_set[&usd_set];
        check_set(
            margin,
            76_438.356_164_383_56,
            -500_000.0,
            76_438.356_164_383_56,
        );
        assert!((margin.im_breakdown["IR_Delta"].amount() - 76_438.356_164_383_56).abs() < 1e-9);
        assert!(!margin.im_breakdown.contains_key("FX_Delta"));
    }
    // EUR 2m net PV at 1.10 USD/EUR. ISDA SIMM v2.6 D, I and K, regular
    // FX weight 7.4 on USD 22k and IR/FX correlation 14%. No CSA offsets.
    let margin = &mixed.by_netting_set[&eur_set];
    assert!((margin.im_breakdown["IR_Delta"].amount() - 336_328.767_123_287_66).abs() < 1e-9);
    assert!((margin.im_breakdown["FX_Delta"].amount() - 162_800.0).abs() < 1e-6);
    check_set(
        margin,
        393_639.543_383_561_25,
        -2_200_000.0,
        393_639.543_383_561_25,
    );
    check_totals(
        &mixed,
        470_077.899_547_944_83,
        -2_700_000.0,
        470_077.899_547_944_83,
    );
}

#[test]
fn partial_netting_set_is_flagged_and_notes_are_not_degradations() {
    // The hedge is incorrectly declared in USD. The production FX delta path
    // needs its EUR mark, so both IM and VM lose that position. Only the long
    // survives. The two informational notes concern the missing CSA.
    let result = run(
        [
            position(
                "pos-long",
                eur_repo(),
                1.0,
                PositionUnit::Notional(Some(Currency::EUR)),
            ),
            position(
                "pos-hedge",
                eur_repo(),
                -1.0,
                PositionUnit::Notional(Some(Currency::USD)),
            ),
        ],
        &mixed_market(),
        base_date(),
    );
    let json = serde_json::to_value(&result).expect("serialize");
    assert_eq!(
        json["netting_sets"][0]["degraded_position_ids"],
        serde_json::json!(["pos-hedge"])
    );
    assert_eq!(result.degraded_positions.len(), 1);
    assert_eq!(result.degraded_positions[0].0.as_str(), "pos-hedge");
    assert!(
        result.degraded_positions[0]
            .1
            .contains("does not match VM currency EUR")
    );
    assert!(!result.degraded_positions[0].1.contains("minor 18"));
    assert_eq!(result.positions_without_margin, 1);
    let notes = json["notes"].as_array().expect("notes list");
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().all(|note| {
        note["message"].as_str().is_some_and(|message| {
            message.contains("has no margin_spec")
                && message.contains("variation margin is the negative gross MTM")
                && !message.contains("MO-16")
        })
    }));
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("EUR-REPO", "REPO_NETTING")],
        393_639.543_383_561_25,
        -2_200_000.0,
        393_639.543_383_561_25,
    );
}

#[test]
fn base_currency_position_keeps_simm_when_its_vm_mark_fails() {
    // Missing USD discount curve prevents PV but leaves repo DV01 available.
    let p = position(
        "pos-a",
        usd_repo("A", 200_000_000),
        1.0,
        PositionUnit::Units,
    );
    let result = run([p], &MarketContext::new(), base_date());
    let margin = &result.by_netting_set[&NettingSetId::bilateral("A", "REPO_NETTING")];
    check_set(margin, 152_876.712_328_767_1, 0.0, 152_876.712_328_767_1);
    assert_eq!(margin.degraded_position_ids.len(), 1);
    assert_eq!(margin.degraded_position_ids[0].as_str(), "pos-a");
    assert_eq!(result.positions_without_margin, 1);
}
