//! Numerical stability tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::{Error, Portfolio};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::Duration;

fn deposit_position(id: &str, notional: f64, quantity: f64) -> Position {
    let as_of = base_date();
    let deposit = Deposit::builder()
        .id(format!("DEP_{id}").into())
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(30))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    Position::new(
        format!("POS_{id}"),
        "ENTITY_A",
        format!("DEP_{id}"),
        Arc::new(deposit),
        quantity,
        PositionUnit::Units,
    )
    .unwrap()
}

fn total_of(positions: Vec<Position>) -> f64 {
    let mut builder = Portfolio::builder("BOOK")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY_A"));
    for position in positions {
        builder = builder.position(position);
    }
    finstack_quant_portfolio::valuation::value_portfolio(
        &builder.build().unwrap(),
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap()
    .total_base_currency
    .amount()
}

#[test]
fn test_compensated_summation_large_portfolio() {
    // ACT/360, 30 days at 4.5%, no discounting. A binary64 ULP at
    // the large mark is USD 128, far larger than the fractional dollars.
    let small = total_of(vec![deposit_position("SMALL", 1_000.0, 1.0)]);
    let huge = total_of(vec![deposit_position("HUGE", 1e18, 1.0)]);
    assert_eq!(small, 1_003.75);
    assert_eq!(huge, 1_003_750_000_000_000_000.0);

    let total = total_of(vec![
        deposit_position("HUGE_LONG", 1e18, 1.0),
        deposit_position("SMALL", 1_000.0, 1.0),
        deposit_position("HUGE_SHORT", 1e18, -1.0),
    ]);
    assert_eq!(total, 1_003.75);
}

#[test]
fn test_inf_quantity_rejected() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let deposit = Deposit::builder()
        .id("DEP_INF".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Try to create position with Inf quantity
    let result = Position::new(
        "POS_INF",
        "ENTITY_A",
        "DEP_INF",
        Arc::new(deposit),
        f64::INFINITY,
        PositionUnit::Units,
    );

    assert!(
        result.is_err(),
        "Position::new() should reject Inf quantity"
    );

    match result {
        Err(Error::InvalidInput(msg)) => {
            assert!(
                msg.contains("finite"),
                "Error message should mention 'finite'"
            );
        }
        other => panic!("Expected InvalidInput error, got: {:?}", other),
    }
}

#[test]
fn test_nan_quantity_rejected() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let deposit = Deposit::builder()
        .id("DEP_NAN".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Try to create position with NaN quantity
    let result = Position::new(
        "POS_NAN",
        "ENTITY_A",
        "DEP_NAN",
        Arc::new(deposit),
        f64::NAN,
        PositionUnit::Units,
    );

    assert!(
        result.is_err(),
        "Position::new() should reject NaN quantity"
    );

    match result {
        Err(Error::InvalidInput(msg)) => {
            assert!(
                msg.contains("finite"),
                "Error message should mention 'finite'"
            );
        }
        other => panic!("Expected InvalidInput error, got: {:?}", other),
    }
}

#[test]
fn test_neumaier_sum_accuracy() {
    // 1e16 + 1 rounds back to 1e16 (ulp 2), so naive summation loses the 1.
    let values = [1e16, 1.0, -1e16];
    assert_eq!(
        neumaier_sum(values.iter().copied()).expect("finite sum"),
        1.0
    );
}

#[test]
fn exact_money_reduction_preserves_sub_ulp_cents_across_entities() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let as_of = base_date();
    let market = market_with_usd()
        .insert_price(
            "BIG",
            MarketScalar::price(
                Money::from_decimal_str("1000000000000000", Currency::USD).expect("1e15 USD"),
            ),
        )
        .insert_price(
            "CENT",
            MarketScalar::price(Money::from_decimal_str("0.01", Currency::USD).expect("0.01 USD")),
        );

    let big_long = Equity::new("EQ_BIG_LONG", "BIG", Currency::USD, 1.0, "USD").with_spot_id("BIG");
    let cent = Equity::new("EQ_CENT", "CENT", Currency::USD, 1.0, "USD").with_spot_id("CENT");
    let big_short =
        Equity::new("EQ_BIG_SHORT", "BIG", Currency::USD, 1.0, "USD").with_spot_id("BIG");

    let portfolio = Portfolio::builder("EXACT_REDUCTION")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .entity(Entity::new("ENTITY_B"))
        .position(
            Position::new(
                "POS_A_LARGE",
                "ENTITY_A",
                "EQ_BIG_LONG",
                Arc::new(big_long),
                1.0,
                PositionUnit::Units,
            )
            .expect("large position"),
        )
        .position(
            Position::new(
                "POS_A_CENT",
                "ENTITY_A",
                "EQ_CENT",
                Arc::new(cent),
                1.0,
                PositionUnit::Units,
            )
            .expect("cent position"),
        )
        .position(
            Position::new(
                "POS_B_HEDGE",
                "ENTITY_B",
                "EQ_BIG_SHORT",
                Arc::new(big_short),
                -1.0,
                PositionUnit::Units,
            )
            .expect("hedge position"),
        )
        .build()
        .expect("portfolio");

    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &finstack_quant_portfolio::valuation::PortfolioValuationOptions {
            strict_risk: true,
            metrics: finstack_quant_portfolio::valuation::RequestedMetrics::Only(Vec::new()),
        },
    )
    .expect("valuation");

    // In binary64, ULP(1e15) = 0.125 > 0.01 so an f64 entity subtotal would drop the cent.
    assert_eq!(
        valuation
            .by_entity
            .keys()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        vec!["ENTITY_A", "ENTITY_B"]
    );
    assert_eq!(
        valuation.by_entity["ENTITY_A"],
        Money::from_decimal_str("1000000000000000.01", Currency::USD).expect("exact ENTITY_A")
    );
    assert_eq!(
        valuation.by_entity["ENTITY_B"],
        Money::from_decimal_str("-1000000000000000", Currency::USD).expect("exact ENTITY_B")
    );
    assert_eq!(
        valuation.total_base_currency,
        Money::from_decimal_str("0.01", Currency::USD).expect("exact total")
    );
}

#[test]
fn host_parity_fixture_reconciles_exact_money_totals() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_portfolio::PortfolioSpec;
    use finstack_quant_portfolio::scenarios::scenario_pnl;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_scenarios::ScenarioSpec;

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/host_parity.json"))
            .expect("parse host_parity.json");
    let inputs = &fixture["inputs"];
    let portfolio_spec: PortfolioSpec =
        serde_json::from_value(inputs["portfolio_spec"].clone()).expect("portfolio spec");
    let portfolio = Portfolio::from_spec(portfolio_spec).expect("portfolio");
    let market_t0: MarketContext =
        serde_json::from_value(inputs["market_t0"].clone()).expect("market_t0");
    let scenarios: Vec<ScenarioSpec> =
        serde_json::from_value(inputs["scenarios"].clone()).expect("scenarios");
    let config = FinstackConfig::default();

    let valuation = value_portfolio(
        &portfolio,
        &market_t0,
        &config,
        &PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(vec![
                finstack_quant_valuations::metrics::MetricId::Dv01,
            ]),
        },
    )
    .expect("value_portfolio");
    // SCENARIOS-014 documents the independently reproduced 181-day
    // simple interest, separate ACT/365F discounting and historical
    // binary64 position round trip. Keep the exact stored Money amounts.
    let expected_pos0 = Money::from_decimal_str("1000075.9402703037409218224277", Currency::USD)
        .expect("exact POS-0");
    let expected_pos1 = Money::from_decimal_str("2000151.8805406074818436448553", Currency::USD)
        .expect("exact POS-1");
    let expected_base = Money::from_decimal_str("3000227.820810911222765467283", Currency::USD)
        .expect("exact base");
    assert_eq!(valuation.position_values["POS-0"].value_base, expected_pos0);
    assert_eq!(valuation.position_values["POS-1"].value_base, expected_pos1);
    assert_eq!(valuation.total_base_currency, expected_base);
    assert_eq!(valuation.by_entity["FUND"], expected_base);

    let pnl = scenario_pnl(&portfolio, &scenarios, &market_t0, &config).expect("scenario_pnl");
    let pnl_json = serde_json::to_value(&pnl).expect("serialize scenario_pnl");
    let expected_scenarios = &fixture["expected"]["scenario_pnl"];
    assert_eq!(
        pnl_json[0]["pnl"]["total"]["amount"].as_str(),
        Some("-1487.415379039938765046565")
    );
    assert_eq!(
        pnl_json[0]["pnl"]["base_value"]["amount"].as_str(),
        Some("3000227.820810911222765467283")
    );
    assert_eq!(
        pnl_json[1]["pnl"]["total"]["amount"].as_str(),
        Some("2232.5065165433592642350072")
    );
    assert_eq!(
        pnl_json[1]["pnl"]["base_value"]["amount"].as_str(),
        Some("3000227.820810911222765467283")
    );
    assert_eq!(pnl_json[0]["pnl"], expected_scenarios[0]["pnl"]);
    assert_eq!(pnl_json[1]["pnl"], expected_scenarios[1]["pnl"]);
}
