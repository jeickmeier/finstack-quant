//! Bond future construction, validation, delivery, and instrument contracts.

use super::fixtures::{create_test_bond_future, treasury};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{Instrument, Position};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, DeliverableBond};
use time::macros::date;

fn note(id: &str) -> Bond {
    treasury(id, 0.045, date!(2023 - 11 - 15), date!(2033 - 11 - 15))
}

fn deliverable(bond: Bond, conversion_factor: f64) -> DeliverableBond {
    DeliverableBond {
        bond,
        conversion_factor,
    }
}

fn future() -> BondFuture {
    create_test_bond_future(
        10.0,
        110.5,
        Position::Long,
        vec![deliverable(note("A"), 0.9013), deliverable(note("B"), 0.9)],
    )
}

fn rejection(future: &BondFuture) -> String {
    future
        .validate()
        .expect_err("invalid bond future")
        .to_string()
}

#[test]
fn delivery_dates_must_fall_in_order() {
    let mut invalid = future();
    invalid.terms.last_trading_date = date!(2025 - 04 - 01);
    let error = rejection(&invalid);
    assert!(error.contains("last_trading_date") && error.contains("settlement_date"));

    let mut invalid = future();
    invalid.delivery_start = date!(2025 - 04 - 01);
    assert!(rejection(&invalid).contains("delivery_start"));

    // CME Treasuries deliver before trading ends; Eurex delivers on one day.
    let mut cme = future();
    cme.delivery_start = date!(2025 - 03 - 03);
    cme.validate().expect("CME delivery month");
    let mut eurex = future();
    eurex.delivery_start = eurex.terms.settlement_date;
    eurex.validate().expect("single delivery day");
}

#[test]
fn basket_must_hold_valid_deliverables() {
    let mut empty = future();
    empty.deliverable_basket.clear();
    assert!(rejection(&empty).contains("deliverable_basket cannot be empty"));

    let mut repeated = future();
    repeated.deliverable_basket[1].bond.id = "A".into();
    assert!(rejection(&repeated).contains("lists bond A more than once"));

    for factor in [0.0, -0.5, f64::NAN] {
        let mut invalid = future();
        invalid.deliverable_basket[1].conversion_factor = factor;
        assert!(rejection(&invalid).contains("conversion_factor must be positive"));
    }

    let mut foreign = future();
    foreign.deliverable_basket[1].bond.notional = Money::from((100_000_i64, Currency::EUR));
    assert!(rejection(&foreign).contains("currency (EUR) must match future currency (USD)"));

    let mut matured = future();
    matured.deliverable_basket[1].bond.maturity = matured.terms.settlement_date;
    assert!(rejection(&matured).contains("not after terms.settlement_date"));
}

#[test]
fn repo_day_count_is_a_money_market_basis() {
    let mut gilt = future();
    gilt.repo_day_count = DayCount::Act365F;
    gilt.validate().expect("sterling repo basis");
    gilt.repo_day_count = DayCount::Thirty360;
    assert!(rejection(&gilt).contains("repo_day_count must be act_360 or act_365f"));
}

#[test]
fn cashflow_provider_rejects_physical_delivery_schedule() {
    let future = future();
    let error = future
        .get_settlements(
            &MarketContext::new(),
            future.terms.last_trading_date,
            future.terms.last_trading_date,
            true,
        )
        .expect_err("physical delivery requires the typed invoice result");
    assert!(
        error
            .to_string()
            .contains("physical delivery cannot be represented as a standalone cashflow schedule"),
        "{error}"
    );
}

#[test]
fn market_dependencies_cover_every_deliverable_and_the_repo_curve() {
    let mut future = future();
    future.deliverable_basket[1].bond.discount_curve_id = CurveId::new("USD-OFF-THE-RUN");
    future.repo_curve_id = Some(CurveId::new("USD-SPECIAL-REPO"));
    let instrument: &dyn Instrument = &future;
    let curves = instrument
        .market_dependencies()
        .expect("market_dependencies")
        .curves;
    let mut discount: Vec<_> = curves
        .discount_curves
        .iter()
        .map(|id| id.as_str())
        .collect();
    discount.sort_unstable();
    assert_eq!(
        discount,
        ["USD-OFF-THE-RUN", "USD-SPECIAL-REPO", "USD-TREASURY"]
    );
    assert_eq!(curves.len(), 3);
}

#[test]
fn example_holds_the_bonds_of_its_basket() {
    let example = BondFuture::example().expect("example");
    let ids: Vec<_> = example
        .deliverable_basket
        .iter()
        .map(|deliverable| deliverable.bond.id.as_str())
        .collect();
    assert_eq!(ids, ["91282CHT1", "91282CJJ1"]);
}

#[test]
fn multiplier_must_match_deliverable_face_per_100() {
    let mut bad = future();
    bad.terms.multiplier = 2_000.0;
    let err = rejection(&bad);
    assert!(
        err.contains("terms.multiplier") && err.contains("face / 100"),
        "{err}"
    );
}
