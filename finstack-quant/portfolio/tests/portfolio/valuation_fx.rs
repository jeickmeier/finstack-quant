//! Valuation fx tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::{DUMMY_ENTITY_ID, Entity};
use finstack_quant_portfolio::{Error, Portfolio};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::Duration;

#[test]
fn cross_currency_conversion_uses_fx_matrix() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    // EUR deposit valued with USD base; FX = 1.10 EUR→USD
    let dep = Deposit::builder()
        .id("DEP_EUR".into())
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("EUR".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let position = Position::new(
        "POS_EUR",
        DUMMY_ENTITY_ID,
        "DEP_EUR",
        Arc::new(dep),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    // Market with EUR curve and FX
    let market = market_with_eur_and_fx(1.10);
    // Sanity: base currency is USD
    assert_eq!(portfolio.base_currency, Currency::USD);

    let config = FinstackConfig::default();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();

    // Holder view excludes inception principal. Thirty days at 4.5% ACT/360, no discounting.
    let pos_val = valuation.get_position_value("POS_EUR").unwrap();
    assert_eq!(pos_val.value_native.currency(), Currency::EUR);
    assert_eq!(pos_val.value_base.currency(), Currency::USD);

    assert_eq!(pos_val.value_native.amount(), 1_003_750.0);
    assert_eq!(pos_val.value_base.amount(), 1_104_125.0);
    let precise = market_with_eur_and_fx(1.123_456_789_012_345_7);
    let foreign = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &precise,
        &config,
        &Default::default(),
    )
    .unwrap();
    let report = finstack_quant_portfolio::PortfolioResult::new(foreign, None).unwrap();
    let restored: finstack_quant_portfolio::PortfolioResult =
        serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(restored.metrics, report.metrics);
    assert_eq!(
        restored.valuation.position_values["POS_EUR"].fx_rate,
        Some(1.123_456_789_012_345_7)
    );

    // A positive PV ratio is not a substitute for missing conversion evidence.
    let mut without_spot = valuation;
    without_spot.position_values["POS_EUR"].fx_rate = None;
    assert!(matches!(
        finstack_quant_portfolio::metrics::aggregate_metrics(&without_spot),
        Err(Error::FxConversionFailed {
            from: Currency::EUR,
            to: Currency::USD
        })
    ));
}

#[test]
fn missing_fx_matrix_errors_for_cross_currency() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    // EUR deposit, portfolio base USD, but no FX in market
    let dep = Deposit::builder()
        .id("DEP_EUR".into())
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("EUR".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let position = Position::new(
        "POS_EUR",
        DUMMY_ENTITY_ID,
        "DEP_EUR",
        Arc::new(dep),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    // Market has only EUR curve, no FX
    let market = market_with_eur();
    let config = FinstackConfig::default();
    let err = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap_err();

    match err {
        Error::MissingMarketData(msg) => assert!(msg.contains("FX")),
        other => panic!("unexpected error: {:?}", other),
    }
}

#[test]
fn quantity_scaling_and_entity_totals() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(90);

    let dep = Deposit::builder()
        .id("DEP_USD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .fixed_rate(rust_decimal::Decimal::try_from(0.05).expect("valid literal")) // Add a 5% rate so deposit has non-zero PV
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Short position (negative quantity)
    let position = Position::new(
        "POS_SHORT",
        "E1",
        "DEP_USD",
        Arc::new(dep),
        -2.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();

    let pv = valuation.get_position_value("POS_SHORT").unwrap();
    // With a negative quantity and positive instrument PV, the position value should be negative
    // Two short 90-day deposits at 5% ACT/360, no discounting.
    assert_eq!(pv.value_native.amount(), -2_025_000.0);
    assert_eq!(pv.value_base.amount(), -2_025_000.0);
    assert_eq!(
        valuation.get_entity_value("E1").unwrap().amount(),
        -2_025_000.0
    );
}

/// S1 (audit F1-04): a full-precision model value below ~1e-12 must survive the
/// base-currency collapse. `Money::new` rejects any f64 whose shortest decimal
/// spelling needs more than 28 fractional digits, so the product
/// `value_native × fx` used to fail with `ConversionOverflow`.
#[test]
fn tiny_cross_currency_value_converts_to_base() {
    let as_of = base_date();
    let dep = Deposit::builder()
        .id("DEP_EUR_TINY".into())
        .notional(Money::new(1.0, Currency::EUR).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(30))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("EUR".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    // A position of 3.1415926535e-13 units leaves a native PV whose 17
    // significant digits sit well past the 28th decimal place.
    let position = Position::new(
        "POS_TINY",
        DUMMY_ENTITY_ID,
        "DEP_EUR_TINY",
        Arc::new(dep),
        3.141_592_653_5e-13,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_eur_and_fx(1.10),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .expect("a tiny cross-currency PV must convert, not overflow");

    let pos = valuation.get_position_value("POS_TINY").unwrap();
    let native = pos.value_native.amount();
    // 1.00375 EUR per unit at USD 1.10 per EUR. Decimal rounding at 28 places.
    assert!((native - 3.153373625950625e-13).abs() <= 1e-27);
    assert!((pos.value_base.amount() - 3.4687109885456875e-13).abs() <= 1e-27);
    assert!((valuation.total_base_currency.amount() - 3.4687109885456875e-13).abs() <= 1e-27);
}
