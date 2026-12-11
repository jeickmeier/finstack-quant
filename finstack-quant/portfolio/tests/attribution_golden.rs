//! Attribution golden tests for portfolio.

use crate::common::*;
use finstack_quant_attribution::AttributionMethod;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::attribution::attribute_portfolio_pnl;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::sync::Arc;
use time::Duration;

/// The native value of the portfolio's only position, priced on its own and
/// scaled to the position size.
fn bond_value(
    portfolio: &Portfolio,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> f64 {
    let position = portfolio.positions().first().expect("one position");
    position
        .instrument
        .value(market, as_of)
        .expect("bond prices")
        .amount()
        * position.scale_factor()
}

#[test]
fn test_attribution_parallel_rates_shift() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create a bond with known characteristics
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(1825); // 5 years

    let bond = Bond::fixed(
        "BOND_001",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"), // 5% coupon
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_001",
        "ENTITY_A",
        "BOND_001",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Create market contexts: T0 with flat 0%, T1 with +100bp
    // Using 100bp for clearer signal (10bp may be too small to detect reliably)
    let market_t0 = market_with_usd_at_rate(0.0); // 0% flat
    let market_t1 = market_with_usd_at_rate(100.0); // 1% flat (+100bp)

    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    // Verify attribution structure
    assert!(attribution.total_pnl.currency() == Currency::USD);
    assert!(attribution.rates_curves_pnl.currency() == Currency::USD);

    // With a positive rate shock, bond value decreases, so rates P&L should be negative
    let rates_pnl = attribution.rates_curves_pnl.amount();
    assert!(
        rates_pnl < 0.0,
        "Positive rate shock should produce negative rates P&L for long bond, got: {}",
        rates_pnl
    );
    // For a 5Y bond with ~4.5 duration and 1M notional, 100bp shock ≈ -45,000
    // Allow wide tolerance as exact DV01 depends on coupon/curve details
    assert!(
        rates_pnl.abs() < 100_000.0,
        "Rates P&L magnitude should be reasonable, got: {}",
        rates_pnl
    );
}

#[test]
fn test_attribution_metrics_based_rates_shift() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let bond = Bond::fixed(
        "BOND_METRICS_001",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of_t0,
        as_of_t0 + Duration::days(1825),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD",
    )
    .expect("bond");
    let position = Position::new(
        "POS_METRICS_001",
        "ENTITY_A",
        "BOND_METRICS_001",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("position");
    let portfolio = Portfolio::builder("TEST_METRICS_ATTR")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("portfolio");

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_with_usd_at_rate(0.0),
        &market_with_usd_at_rate(100.0),
        as_of_t0,
        as_of_t1,
        &FinstackConfig::default(),
        AttributionMethod::MetricsBased,
    )
    .expect("metrics-based attribution should consume prepared endpoints");

    assert_eq!(attribution.by_position.len(), 1);
    assert!(attribution.total_pnl.amount().is_finite());
    assert!(attribution.rates_curves_pnl.amount().is_finite());
    assert!(attribution.reconciliation_check(1.0e-8).is_reconciled);
}

#[test]
fn test_attribution_metrics_based_fx_translation() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let bond = Bond::fixed(
        "BOND_METRICS_EUR",
        Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture"),
        as_of_t0,
        as_of_t0 + Duration::days(365),
        finstack_quant_core::dates::StubKind::ShortFront,
        "EUR",
    )
    .expect("bond");
    let position = Position::new(
        "POS_METRICS_EUR",
        "ENTITY_A",
        "BOND_METRICS_EUR",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("position");
    let portfolio = Portfolio::builder("TEST_METRICS_FX_ATTR")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("portfolio");

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_with_eur_and_fx(1.10),
        &market_with_eur_and_fx(1.12),
        as_of_t0,
        as_of_t1,
        &FinstackConfig::default(),
        AttributionMethod::MetricsBased,
    )
    .expect("metrics-based attribution should preserve FX translation");

    assert_eq!(attribution.fx_translation_pnl.currency(), Currency::USD);
    assert!(attribution.fx_translation_pnl.amount() > 0.0);
    assert!(attribution.reconciliation_check(1.0e-8).is_reconciled);
}

#[test]
fn test_attribution_fx_translation() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create EUR bond
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(365);

    let bond = Bond::fixed(
        "BOND_EUR",
        Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "EUR",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_EUR",
        "ENTITY_A",
        "BOND_EUR",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Market with EUR curve and FX: T0 = 1.10, T1 = 1.12
    let market_t0 = market_with_eur_and_fx(1.10);
    let market_t1 = market_with_eur_and_fx(1.12);

    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    // Two-currency golden. The bond priced on its own, in EUR, is V0 at T0 and
    // V1 at T1 (the EUR curve does not move). EUR/USD goes 1.10 -> 1.12, so in
    // USD the book makes V1·1.12 − V0·1.10, and translating the opening value
    // at the new rate is worth V0·(1.12 − 1.10).
    assert_eq!(attribution.fx_translation_pnl.currency(), Currency::USD);
    let v0 = bond_value(&portfolio, &market_t0, as_of_t0);
    let v1 = bond_value(&portfolio, &market_t1, as_of_t1);
    let total = v1 * 1.12 - v0 * 1.10;
    let translation = v0 * (1.12 - 1.10);
    assert!(
        (attribution.total_pnl.amount() - total).abs() <= 1e-6,
        "total {} vs V1·FX1 − V0·FX0 = {total}",
        attribution.total_pnl.amount()
    );
    assert!(
        (attribution.fx_translation_pnl.amount() - translation).abs() <= 1e-6,
        "translation {} vs V0·(FX1 − FX0) = {translation}",
        attribution.fx_translation_pnl.amount()
    );

    // Reconciliation via the library's own check, which covers ALL factor
    // buckets. The previous hand-rolled sum omitted `cross_factor_pnl`, so it
    // only closed while that bucket happened to be zero.
    assert!(
        attribution.reconciliation_check(1.0e-8).is_reconciled,
        "portfolio attribution should close exactly: total={}",
        attribution.total_pnl.amount()
    );

    // S18 (F5-6): the EUR position was translated to USD (factors at T1 FX),
    // and the portfolio result carries that stamp.
    let policy = attribution
        .fx_policy
        .as_ref()
        .expect("translated portfolio carries its FX policy");
    assert_eq!(
        policy.strategy,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
    );
    assert_eq!(policy.target_currency, Some(Currency::USD));
}

#[test]
fn test_attribution_carry_theta() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create a bond that will have carry (accrued interest)
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(365);

    let bond = Bond::fixed(
        "BOND_CARRY",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"), // 5% coupon
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_CARRY",
        "ENTITY_A",
        "BOND_CARRY",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Use a non-zero rate curve so that theta (time value) is non-zero
    // With a 0% flat curve, theta would be zero since there's no time value of money
    let market = market_with_usd_at_rate(500.0); // 5% flat rate
    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market,
        &market, // Same market for T0 and T1 to isolate carry
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    // Same market at both dates, so the whole P&L is the time roll: carry is
    // V(T1) − V(T0) for the bond priced on its own, and every other bucket is 0.
    assert_eq!(attribution.carry.currency(), Currency::USD);
    let roll =
        bond_value(&portfolio, &market, as_of_t1) - bond_value(&portfolio, &market, as_of_t0);
    assert!(
        roll.abs() > 1.0,
        "a one-day roll of a 5% bond is not zero: {roll}"
    );
    assert!(
        (attribution.carry.amount() - roll).abs() <= 1e-6,
        "carry {} vs V(T1) − V(T0) = {roll}",
        attribution.carry.amount()
    );
    assert!(
        (attribution.total_pnl.amount() - roll).abs() <= 1e-6,
        "total {} vs roll {roll}",
        attribution.total_pnl.amount()
    );
}

#[test]
fn test_parallel_portfolio_attribution_closes_with_serial_inner_policy() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(1825);

    let positions = (0..80)
        .map(|i| {
            let instrument_id = format!("BOND_{i:03}");
            let bond = Bond::fixed(
                instrument_id.as_str(),
                Money::new(100_000.0 + f64::from(i) * 1_000.0, Currency::USD)
                    .expect("valid money fixture"),
                finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture"),
                issue,
                maturity,
                finstack_quant_core::dates::StubKind::ShortFront,
                "USD",
            )
            .expect("Bond::fixed should succeed with valid parameters");
            Position::new(
                format!("POS_{i:03}"),
                "ENTITY_A",
                instrument_id,
                Arc::new(bond),
                1.0,
                PositionUnit::FaceValue,
            )
            .expect("Position::new should succeed with valid parameters")
        })
        .collect::<Vec<_>>();

    let portfolio = positions
        .into_iter()
        .fold(
            Portfolio::builder("TEST_PARALLEL_ATTR")
                .base_currency(Currency::USD)
                .as_of(as_of_t0)
                .entity(Entity::new("ENTITY_A")),
            |builder, position| builder.position(position),
        )
        .build()
        .unwrap();

    let market_t0 = market_with_usd_at_rate(100.0);
    let market_t1 = market_with_usd_at_rate(125.0);
    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .expect("portfolio attribution should succeed");

    assert_eq!(attribution.by_position.len(), 80);

    // Reconciliation via the library's own check, which covers ALL factor
    // buckets. The previous hand-rolled sum omitted `cross_factor_pnl`, so it
    // only closed while that bucket happened to be zero.
    assert!(
        attribution.reconciliation_check(1.0e-8).is_reconciled,
        "portfolio attribution should close with serial inner attribution: total={}",
        attribution.total_pnl.amount()
    );
}
