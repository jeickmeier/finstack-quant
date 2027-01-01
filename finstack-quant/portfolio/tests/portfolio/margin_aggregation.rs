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
use finstack_quant_core::dates::{Date, DayCount};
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
use std::sync::Arc;
use time::macros::date;

fn usd_repo(id: &str, principal: i64) -> Repo {
    Repo::term(
        finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
            id: id.into(),
            cash_amount: Money::from((principal, Currency::USD)),
            collateral: CollateralSpec::new("UST-10Y", 300_000.0, "UST_10Y_PRICE"),
            repo_rate: 0.06,
            start_date: date!(2024 - 01 - 02),
            maturity: date!(2024 - 02 - 01),
            haircut: 0.02,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
            calendar_id: "usny".into(),
            discount_curve_id: "USD".into(),
        },
    )
    .expect("USD term repo")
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

fn stated_trade(cpty: &str, csa: &str, id: &str, ir_delta_5y: f64, mtm: Money) -> FixedTrade {
    FixedTrade {
        id: id.to_owned(),
        netting_set: NettingSetId::bilateral(cpty, csa),
        ir_delta_5y,
        mtm,
        margin_spec: None,
        exposure_base: None,
        expiry: date!(2025 - 01 - 01),
        attributes: Default::default(),
    }
}

#[test]
fn repo_without_agreement_has_no_synthetic_netting_set() {
    // Record 18 §7: trade IDs and synthetic labels ("REPO_NETTING") cannot
    // establish netting scope without an explicit agreement.
    let result = run(
        [position(
            "pos-a",
            usd_repo("A", 200_000_000),
            1.0,
            PositionUnit::Units,
        )],
        &market_with_usd(),
        base_date(),
    );
    assert!(result.by_netting_set.is_empty());
    assert_eq!(result.total_positions, 0);
    assert_eq!(result.positions_without_margin, 1);
}

#[test]
fn b6_simm_im_scales_with_position_quantity() {
    // USD 5Y SIMM v2.6 RW = 60, CR = 1 => 1,000/bp gives IM = 60,000 per lot.
    for (lots, im, vm, total) in [
        (1.0, 60_000.0, -1_000_000.0, 60_000.0),
        (-1.0, 60_000.0, 1_000_000.0, 1_060_000.0),
        (10.0, 600_000.0, -10_000_000.0, 600_000.0),
    ] {
        let p = position(
            "pos-a",
            stated_trade(
                "A",
                "CSA-A",
                "A",
                1_000.0,
                Money::from((1_000_000_i64, Currency::USD)),
            ),
            lots,
            PositionUnit::Notional(None),
        );
        let result = run([p], &market_with_usd(), base_date());
        check_totals(&result, im, vm, total);
        check_set(
            &result.by_netting_set[&NettingSetId::bilateral("A", "CSA-A")],
            im,
            vm,
            total,
        );
    }
}

#[test]
fn b6_short_position_nets_simm_sensitivities() {
    let trade = stated_trade(
        "A",
        "CSA-A",
        "A",
        1_000.0,
        Money::from((1_000_000_i64, Currency::USD)),
    );
    let result = run(
        [
            position("long", trade.clone(), 5.0, PositionUnit::Notional(None)),
            position("short", trade, -5.0, PositionUnit::Notional(None)),
        ],
        &market_with_usd(),
        base_date(),
    );
    check_totals(&result, 0.0, 0.0, 0.0);
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("A", "CSA-A")],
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
                stated_trade(
                    "A",
                    "CSA-A",
                    "A",
                    2_000.0,
                    Money::from((1_000_000_i64, Currency::USD)),
                ),
                1.0,
                PositionUnit::Units,
            ),
            position(
                "pos-b",
                stated_trade(
                    "B",
                    "CSA-B",
                    "B",
                    1_000.0,
                    Money::from((500_000_i64, Currency::USD)),
                ),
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
        &result.by_netting_set[&NettingSetId::bilateral("A", "CSA-A")],
        120_000.0,
        -1_000_000.0,
        120_000.0,
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("B", "CSA-B")],
        60_000.0,
        -500_000.0,
        60_000.0,
    );
    check_totals(&result, 180_000.0, -1_500_000.0, 180_000.0);
}

#[test]
fn calculate_nets_negative_vm_but_only_positive_vm_adds_to_total_margin() {
    let result = run(
        [
            position(
                "pos-a",
                stated_trade(
                    "A",
                    "CSA-A",
                    "A",
                    600.0,
                    Money::from((300_000_i64, Currency::USD)),
                ),
                -1.0,
                PositionUnit::Units,
            ),
            position(
                "pos-b",
                stated_trade(
                    "B",
                    "CSA-B",
                    "B",
                    1_000.0,
                    Money::from((500_000_i64, Currency::USD)),
                ),
                1.0,
                PositionUnit::Units,
            ),
        ],
        &market_with_usd(),
        base_date(),
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("A", "CSA-A")],
        36_000.0,
        300_000.0,
        336_000.0,
    );
    check_set(
        &result.by_netting_set[&NettingSetId::bilateral("B", "CSA-B")],
        60_000.0,
        -500_000.0,
        60_000.0,
    );
    check_totals(&result, 96_000.0, -200_000.0, 396_000.0);
}

#[test]
fn foreign_currency_netting_set_carries_simm_fx_delta() {
    let usd = position(
        "usd",
        stated_trade(
            "A",
            "CSA-A",
            "A",
            1_000.0,
            Money::from((500_000_i64, Currency::USD)),
        ),
        1.0,
        PositionUnit::Units,
    );
    let eur = position(
        "eur",
        stated_trade(
            "EUR-CPTY",
            "EUR-CSA",
            "EUR-TRADE",
            1_000.0,
            Money::from((2_000_000_i64, Currency::EUR)),
        ),
        1.0,
        PositionUnit::Units,
    );
    let usd_set = NettingSetId::bilateral("A", "CSA-A");
    let eur_set = NettingSetId::bilateral("EUR-CPTY", "EUR-CSA");
    let single = run([usd.clone()], &market_with_usd(), base_date());
    let mixed = run([usd, eur], &mixed_market(), base_date());
    assert_eq!(mixed.by_netting_set.len(), 2);
    check_totals(&single, 60_000.0, -500_000.0, 60_000.0);
    for result in [&single, &mixed] {
        let margin = &result.by_netting_set[&usd_set];
        check_set(margin, 60_000.0, -500_000.0, 60_000.0);
        assert!((margin.im_breakdown["IR_Delta"].amount() - 60_000.0).abs() < 1e-9);
        assert!(!margin.im_breakdown.contains_key("FX_Delta"));
    }
    // EUR 2m net PV at 1.10 USD/EUR, EUR 1,000/bp 5Y delta.
    // IR_Delta = 1000 * 1.10 * 60 = 66,000; FX_Delta = 0.01 * 2,200,000 * 7.4 = 162,800;
    // sqrt(66000^2 + 162800^2 + 2 * 0.14 * 66000 * 162800) = 184,033.649097114860.
    let margin = &mixed.by_netting_set[&eur_set];
    assert!((margin.im_breakdown["IR_Delta"].amount() - 66_000.0).abs() < 1e-9);
    assert!((margin.im_breakdown["FX_Delta"].amount() - 162_800.0).abs() < 1e-6);
    check_set(
        margin,
        184_033.649_097_114_86,
        -2_200_000.0,
        184_033.649_097_114_86,
    );
    check_totals(
        &mixed,
        244_033.649_097_114_86,
        -2_700_000.0,
        244_033.649_097_114_86,
    );
}

#[test]
fn partial_netting_set_is_flagged_and_notes_are_not_degradations() {
    let eur_trade = stated_trade(
        "EUR-CPTY",
        "EUR-CSA",
        "EUR-TRADE",
        1_000.0,
        Money::from((2_000_000_i64, Currency::EUR)),
    );
    let result = run(
        [
            position(
                "pos-long",
                eur_trade.clone(),
                1.0,
                PositionUnit::Notional(Some(Currency::EUR)),
            ),
            position(
                "pos-hedge",
                eur_trade,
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
        &result.by_netting_set[&NettingSetId::bilateral("EUR-CPTY", "EUR-CSA")],
        184_033.649_097_114_86,
        -2_200_000.0,
        184_033.649_097_114_86,
    );
}

#[test]
fn base_currency_position_keeps_simm_when_its_vm_mark_fails() {
    // Missing USD discount curve prevents IRS PV/VM mark while keeping a
    // distinct stated SIMM delta available when priced independently; here
    // test degradation behavior cleanly with a repo that carries explicit netting.
    #[derive(Clone)]
    struct FailingVmTrade(FixedTrade);
    finstack_quant_valuations::impl_empty_cashflow_provider!(
        FailingVmTrade,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );
    impl Instrument for FailingVmTrade {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            Instrument::id(&self.0)
        }
        fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
            self.0.key()
        }
        fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
            self.0.default_model()
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &finstack_quant_core::types::Attributes {
            self.0.attributes()
        }
        fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
            self.0.attributes_mut()
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Err(finstack_quant_core::Error::Validation(
                "missing VM mark".into(),
            ))
        }
        fn market_dependencies(
            &self,
        ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
        {
            self.0.market_dependencies()
        }
        fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
            Some(self)
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }
    impl finstack_quant_margin::Marginable for FailingVmTrade {
        fn id(&self) -> &str {
            Instrument::id(&self.0)
        }
        fn margin_spec(&self) -> Option<&OtcMarginSpec> {
            None
        }
        fn netting_set_id(&self) -> Option<NettingSetId> {
            Some(self.0.netting_set.clone())
        }
        fn simm_sensitivities(
            &self,
            market: &MarketContext,
            as_of: Date,
        ) -> finstack_quant_core::Result<finstack_quant_margin::types::SimmSensitivities> {
            self.0.simm_sensitivities(market, as_of)
        }
        fn mtm_for_vm(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Err(finstack_quant_core::Error::Validation(
                "missing VM mark".into(),
            ))
        }
    }

    let p = position(
        "pos-a",
        FailingVmTrade(stated_trade(
            "A",
            "CSA-A",
            "A",
            1_000.0,
            Money::zero(Currency::USD),
        )),
        1.0,
        PositionUnit::Units,
    );
    let result = run([p], &MarketContext::new(), base_date());
    let margin = &result.by_netting_set[&NettingSetId::bilateral("A", "CSA-A")];
    check_set(margin, 60_000.0, 0.0, 60_000.0);
    assert_eq!(margin.degraded_position_ids.len(), 1);
    assert_eq!(margin.degraded_position_ids[0].as_str(), "pos-a");
    assert_eq!(result.positions_without_margin, 1);
}
