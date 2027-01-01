//! Comprehensive unit tests for basket/ETF instruments.
//!
//! This test suite follows market standards with:
//! - Arrange-Act-Assert (AAA) pattern
//! - Isolated, independent tests
//! - Comprehensive coverage (>80%) of functionality
//! - Clear naming conventions
//! - Edge case and error path testing

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::exotics::basket::{
    Basket, BasketAssetType, BasketConstituent, BasketExpense, BasketPricingConfig,
    ConstituentReference,
};
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use std::sync::Arc;
use time::Month;

// Test Fixtures and Helpers

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money fixture")
}

fn eur(amount: f64) -> Money {
    Money::new(amount, Currency::EUR).expect("valid money fixture")
}

fn gbp(amount: f64) -> Money {
    Money::new(amount, Currency::GBP).expect("valid money fixture")
}

/// Create a minimal market context with discount curve
fn minimal_market_context() -> MarketContext {
    let base_date = date(2025, 1, 1);
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
}

/// Create a market context with equity prices
fn equity_market_context() -> MarketContext {
    minimal_market_context()
        .insert_price("AAPL", MarketScalar::price(usd(150.0)))
        .insert_price("MSFT", MarketScalar::price(usd(300.0)))
        .insert_price("GOOGL", MarketScalar::price(usd(2800.0)))
        .insert_price("AMZN", MarketScalar::price(usd(3200.0)))
        .insert_price("CASH", MarketScalar::price(usd(1.0)))
}

/// Create a market context with multi-currency FX
fn multi_currency_market_context() -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::GBP, Currency::USD, 1.25),
        ])
        .expect("valid FX quotes");
    let fx = FxMatrix::new(provider, Some(Currency::USD));
    minimal_market_context()
        .insert_fx(fx)
        .insert_price("EUR_EQUITY", MarketScalar::price(eur(100.0)))
        .insert_price("GBP_EQUITY", MarketScalar::price(gbp(50.0)))
        .insert_price("USD_EQUITY", MarketScalar::price(usd(200.0)))
}

/// Value one unit of `basket` (notional 1 in its reporting currency) through
/// the production pricing path, so the result is the per-unit NAV.
fn unit_value(
    basket: &Basket,
    context: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    let mut unit = basket.clone();
    unit.unit_count = 1.0;
    unit.value(context, as_of)
}

/// Create a simple basket with market data constituents
fn simple_equity_basket() -> Basket {
    Basket::builder()
        .id("SIMPLE_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.6,
                ),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.4,
                ),
                ticker: Some("MSFT".to_string()),
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap()
}

// Type Construction and Validation Tests

#[test]
fn test_basket_creation_with_minimal_fields() {
    // Arrange & Act
    let basket = Basket::builder()
        .id("TEST_BASKET".into())
        .constituents(vec![BasketConstituent {
            id: "CASH".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "CASH".into(),
                asset_type: BasketAssetType::Cash,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    1.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();

    // Assert
    assert_eq!(basket.id.as_str(), "TEST_BASKET");
    assert_eq!(basket.unit_count, 1_000_000.0);
    assert_eq!(basket.reporting_currency, Currency::USD);
    assert_eq!(basket.constituents.len(), 1);
}

#[test]
fn test_basket_builder_pattern() {
    // Arrange & Act
    let basket = Basket::builder()
        .id("BUILDER_BASKET".into())
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .expense(BasketExpense::None)
        .pricing_config(BasketPricingConfig::default())
        .constituents(vec![BasketConstituent {
            id: "TEST".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "TEST".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    1.0,
                ),
            ticker: None,
        }])
        .build()
        .unwrap();

    // Assert
    assert_eq!(basket.id.as_str(), "BUILDER_BASKET");
    assert_eq!(basket.unit_count, 1_000_000.0);
}

#[test]
fn test_basket_validation_valid_weights() {
    // Arrange
    let basket = simple_equity_basket();

    // Act
    let result = basket.validate();

    // Assert
    assert!(
        result.is_ok(),
        "Basket with weights summing to 1.0 should validate successfully"
    );
}

#[test]
fn test_basket_validation_invalid_weights_sum() {
    // Arrange
    let mut basket = simple_equity_basket();
    basket.constituents[0].sizing =
        finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(0.8);
    basket.constituents[1].sizing =
        finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(0.3); // Sum = 1.1

    // Act: weight totals may represent leverage or partial investment.
    let result = basket.validate();

    // Assert
    assert!(
        result.is_ok(),
        "Basket validation must permit levered weight totals supported by pricing"
    );
}

#[test]
fn test_basket_validation_empty_constituents() {
    // Arrange
    let result = Basket::builder()
        .id("EMPTY_BASKET".into())
        .constituents(vec![])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build();

    // Assert
    assert!(
        result.is_err(),
        "Empty basket should fail during construction"
    );
}

#[test]
fn test_constituent_count() {
    // Arrange
    let basket = simple_equity_basket();

    // Act
    let count = basket.constituent_count();

    // Assert
    assert_eq!(count, 2);
}

// Pricing Configuration Tests

#[test]
fn test_default_pricing_config() {
    // Arrange & Act
    let config = BasketPricingConfig::default();

    // Assert
    assert!(matches!(config.fx_policy, FxConversionPolicy::CashflowDate));
}

#[test]
fn test_custom_pricing_config() {
    // Arrange
    let config = BasketPricingConfig {
        fx_policy: FxConversionPolicy::PeriodEnd,
    };

    // Act
    let basket = Basket::builder()
        .id("TEST".into())
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .expense(BasketExpense::None)
        .pricing_config(config)
        .constituents(vec![BasketConstituent {
            id: "TEST".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "TEST".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    1.0,
                ),
            ticker: None,
        }])
        .build()
        .unwrap();

    assert!(matches!(
        basket.pricing_config.fx_policy,
        FxConversionPolicy::PeriodEnd
    ));
}

// Units-Based Pricing Tests

#[test]
fn test_pricing_with_explicit_units() {
    // Arrange
    let basket = Basket::builder()
        .id("UNITS_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    5.0,
                ),
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = equity_market_context();
    let as_of = date(2025, 1, 1);

    // Act
    let basket_value = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // AAPL: 10 units × $150 = $1,500
    // MSFT: 5 units × $300 = $1,500
    // Total: $3,000
    assert_eq!(basket_value.amount(), 3000.0);
    assert_eq!(basket_value.currency(), Currency::USD);
}

// Weight-Based Pricing Tests

#[test]
fn basket_deducts_elected_accrued_expense_once() {
    let mut basket = simple_equity_basket();
    assert!(basket.validate().is_ok());
    let market = equity_market_context();
    let as_of = date(2025, 1, 1);
    assert_eq!(unit_value(&basket, &market, as_of).unwrap().amount(), 210.0);

    basket.expense = BasketExpense::Accrued { amount: usd(0.75) };
    assert_eq!(
        unit_value(&basket, &market, as_of).unwrap().amount(),
        209.25
    );
    basket.expense = BasketExpense::Accrued { amount: usd(-0.75) };
    assert!(basket.validate().is_err());
    basket.expense = BasketExpense::None;
    basket.unit_count = f64::NAN;
    assert!(basket.validate().is_err());
}

// Multi-Currency and FX Conversion Tests

#[test]
fn test_fx_conversion_eur_to_usd() {
    // Arrange
    let basket = Basket::builder()
        .id("FX_BASKET".into())
        .constituents(vec![BasketConstituent {
            id: "EUR_EQUITY".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "EUR_EQUITY".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = multi_currency_market_context();
    let as_of = date(2025, 1, 1);

    // Act
    let basket_value = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // EUR price: €100 × 10 units = €1,000
    // FX rate: 1.1 (EUR/USD)
    // USD value: €1,000 × 1.1 = $1,100
    assert!((basket_value.amount() - 1100.0).abs() < 0.01);
    assert_eq!(basket_value.currency(), Currency::USD);
}

#[test]
fn test_fx_conversion_multiple_currencies() {
    // Arrange
    let basket = Basket::builder()
        .id("MULTI_CCY_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "EUR_EQUITY".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "EUR_EQUITY".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    5.0,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "GBP_EQUITY".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "GBP_EQUITY".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "USD_EQUITY".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "USD_EQUITY".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    2.0,
                ),
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = multi_currency_market_context();
    let as_of = date(2025, 1, 1);

    // Act
    let basket_value = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // EUR: €100 × 5 × 1.1 = $550
    // GBP: £50 × 10 × 1.25 = $625
    // USD: $200 × 2 = $400
    // Total: $1,575
    assert!((basket_value.amount() - 1575.0).abs() < 0.01);
}

#[test]
fn test_fx_conversion_error_without_fx_provider() {
    // Arrange
    let basket = Basket::builder()
        .id("NO_FX_BASKET".into())
        .constituents(vec![BasketConstituent {
            id: "EUR_EQUITY".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "EUR_EQUITY".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    // Context without FX provider
    let context =
        minimal_market_context().insert_price("EUR_EQUITY", MarketScalar::price(eur(100.0)));
    let as_of = date(2025, 1, 1);

    // Act
    let result = unit_value(&basket, &context, as_of);

    // Assert
    assert!(
        matches!(
            result,
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NotFound { ref id }
            )) if id == "fx_matrix"
        ),
        "expected NotFound(fx_matrix) when FX conversion needed without FX matrix, got {result:?}"
    );
}

// Mixed Units and Weights Tests

#[test]
fn test_mixed_units_and_weights() {
    // Arrange
    let basket = Basket::builder()
        .id("MIXED_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ), // Explicit units
                ticker: None,
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.5,
                ), // Weight-based
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = equity_market_context();
    let as_of = date(2025, 1, 1);

    // Act
    let basket_value = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // AAPL: 10 × $150 = $1,500 (units-based)
    // MSFT: 0.5 × $300 = $150 (weight of the constituent price)
    // Total: $1,650
    assert!((basket_value.amount() - 1650.0).abs() < 0.01);
}

// Instrument Reference Tests

#[test]
fn test_constituent_reference_with_bond_instrument() {
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    // Arrange
    let base_date = date(2025, 1, 1);
    let maturity = date(2030, 1, 1);
    let bond = {
    let __issue = base_date;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CORP_BOND".into())
            .notional(usd(1000.0))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    let basket = Basket::builder()
        .id("BOND_BASKET".into())
        .constituents(vec![BasketConstituent {
            id: "CORP_BOND".to_string(),
            reference: ConstituentReference::Instrument(Box::new(InstrumentJson::Bond(bond))),
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = minimal_market_context();
    let as_of = base_date;

    // Act
    let result = unit_value(&basket, &context, as_of);

    // Assert
    // Should successfully price using the bond's value() method
    assert!(result.is_ok());
    let value = result.unwrap();
    assert!(value.amount() > 0.0);
    assert_eq!(value.currency(), Currency::USD);
}

// Asset Type Tests

#[test]
fn test_basket_with_multiple_asset_types() {
    // Arrange
    let basket = Basket::builder()
        .id("MULTI_ASSET".into())
        .constituents(vec![
            BasketConstituent {
                id: "EQUITY".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.4,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "BOND".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "BOND_AAA".into(),
                    asset_type: BasketAssetType::Bond,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.3,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "CASH".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "CASH".into(),
                    asset_type: BasketAssetType::Cash,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.3,
                ),
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();

    // Act & Assert
    assert_eq!(basket.constituents.len(), 3);
    assert!(basket.validate().is_ok());
}

// Metrics Tests

#[test]
fn test_constituent_count_metric() {
    // Arrange
    let basket = simple_equity_basket();
    let context = equity_market_context();
    let instrument: Arc<dyn Instrument> = Arc::new(basket);
    let mut metric_context = MetricContext::new(
        instrument,
        Arc::new(context),
        date(2025, 1, 1),
        usd(0.0),
        MetricContext::default_config(),
    );
    // Act
    let results = finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::ConstituentCount], &mut metric_context)
        .unwrap();

    // Assert
    assert_eq!(results[&MetricId::ConstituentCount], 2.0);
}

// Instrument Trait Implementation Tests

#[test]
fn test_instrument_trait_value() {
    // Arrange
    let basket = simple_equity_basket();
    let context = equity_market_context();
    let as_of = date(2025, 1, 1);
    let instrument: &dyn Instrument = &basket;

    // Act
    let value = instrument.value(&context, as_of);

    // Assert
    assert!(value.is_ok());
    let money = value.unwrap();
    assert!(money.amount() > 0.0);
    assert_eq!(money.currency(), Currency::USD);
}

// Edge Cases and Error Handling Tests

#[test]
fn test_missing_price_data_error() {
    // Arrange
    let basket = simple_equity_basket();
    let context = minimal_market_context(); // No price data
    let as_of = date(2025, 1, 1);

    // Act
    let result = unit_value(&basket, &context, as_of);

    // Assert
    assert!(
        result.is_err(),
        "Should fail when required price data is missing"
    );
}

#[test]
fn test_single_constituent_basket() {
    // Arrange
    let basket = Basket::builder()
        .id("SINGLE".into())
        .constituents(vec![BasketConstituent {
            id: "AAPL".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "AAPL".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    1.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();

    // Act & Assert
    assert!(basket.validate().is_ok());
    assert_eq!(basket.constituent_count(), 1);
}

#[test]
fn test_unitless_scalar_defaults_to_basket_currency() {
    // Arrange
    let basket = Basket::builder()
        .id("UNITLESS_TEST".into())
        .constituents(vec![BasketConstituent {
            id: "ASSET".to_string(),
            reference: ConstituentReference::MarketData {
                price_id: "UNITLESS_PRICE".into(),
                asset_type: BasketAssetType::Equity,
            },
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context =
        minimal_market_context().insert_price("UNITLESS_PRICE", MarketScalar::price(usd(50.0)));
    let as_of = date(2025, 1, 1);

    // Act
    let basket_value = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // 10 units × 50 (unitless, interpreted as USD) = 500 USD
    assert_eq!(basket_value.amount(), 500.0);
    assert_eq!(basket_value.currency(), Currency::USD);
}

// Serialization Tests (if serde feature enabled)

#[test]
fn test_basket_serialization_roundtrip() {
    // Arrange
    let basket = simple_equity_basket();

    // Act
    let json = serde_json::to_string(&basket).unwrap();
    let deserialized: Basket = serde_json::from_str(&json).unwrap();

    // Assert
    assert_eq!(basket.id, deserialized.id);
    assert_eq!(basket.unit_count, deserialized.unit_count);
    assert_eq!(basket.reporting_currency, deserialized.reporting_currency);
    assert_eq!(basket.constituents.len(), deserialized.constituents.len());
}

#[test]
fn test_asset_type_serialization() {
    // Arrange
    let types = vec![
        BasketAssetType::Equity,
        BasketAssetType::Bond,
        BasketAssetType::ETF,
        BasketAssetType::Cash,
        BasketAssetType::Commodity,
        BasketAssetType::Derivative,
    ];

    // Act & Assert
    for asset_type in types {
        let json = serde_json::to_string(&asset_type).unwrap();
        let deserialized: BasketAssetType = serde_json::from_str(&json).unwrap();
        // Can't directly compare due to no PartialEq, but serialization should succeed
        let _ = deserialized;
    }
}

#[test]
fn test_basket_with_mixed_constituents_serialization() {
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    // Arrange - create a basket with both MarketData and Instrument constituents
    let bond = {
    let __issue = date(2025, 1, 1);
    let __maturity = date(2030, 1, 1);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CORP_BOND".into())
            .notional(usd(1000.0))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    let basket = Basket::builder()
        .id("MIXED_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "MARKET_DATA_EQUITY".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.5,
                ),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "INSTRUMENT_BOND".to_string(),
                reference: ConstituentReference::Instrument(Box::new(InstrumentJson::Bond(bond))),
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
                ticker: Some("CORP".to_string()),
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();

    // Act
    let json = serde_json::to_string_pretty(&basket).unwrap();
    let deserialized: Basket = serde_json::from_str(&json).unwrap();

    // Assert
    assert_eq!(basket.id, deserialized.id);
    assert_eq!(basket.unit_count, deserialized.unit_count);
    assert_eq!(basket.reporting_currency, deserialized.reporting_currency);
    assert_eq!(basket.constituents.len(), deserialized.constituents.len());
    assert_eq!(basket.constituents.len(), 2);

    // Verify first constituent is MarketData
    match &deserialized.constituents[0].reference {
        ConstituentReference::MarketData { price_id, .. } => {
            assert_eq!(price_id.as_str(), "AAPL");
        }
        ConstituentReference::Instrument(_) => panic!("Expected MarketData constituent"),
    }

    // Verify second constituent is Instrument
    match &deserialized.constituents[1].reference {
        ConstituentReference::Instrument(instr_json) => match instr_json.as_ref() {
            InstrumentJson::Bond(b) => {
                assert_eq!(b.id.as_str(), "CORP_BOND");
            }
            _ => panic!("Expected Bond instrument"),
        },
        ConstituentReference::MarketData { .. } => panic!("Expected Instrument constituent"),
    }
}

#[test]
fn test_constituent_reference_market_data_roundtrip() {
    // Arrange
    let reference = ConstituentReference::MarketData {
        price_id: "AAPL-SPOT".into(),
        asset_type: BasketAssetType::Equity,
    };

    // Act
    let json = serde_json::to_string(&reference).unwrap();
    let deserialized: ConstituentReference = serde_json::from_str(&json).unwrap();

    // Assert
    match deserialized {
        ConstituentReference::MarketData { price_id, .. } => {
            assert_eq!(price_id.as_str(), "AAPL-SPOT");
        }
        ConstituentReference::Instrument(_) => panic!("Expected MarketData variant"),
    }
}

#[test]
fn test_constituent_reference_instrument_roundtrip() {
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    // Arrange
    let bond = {
    let __issue = date(2025, 1, 1);
    let __maturity = date(2030, 1, 1);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("TEST_BOND".into())
            .notional(usd(1000.0))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let reference = ConstituentReference::Instrument(Box::new(InstrumentJson::Bond(bond)));

    // Act
    let json = serde_json::to_string(&reference).unwrap();
    let deserialized: ConstituentReference = serde_json::from_str(&json).unwrap();

    // Assert
    match deserialized {
        ConstituentReference::Instrument(instr_json) => match instr_json.as_ref() {
            InstrumentJson::Bond(b) => {
                assert_eq!(b.id.as_str(), "TEST_BOND");
            }
            _ => panic!("Expected Bond instrument"),
        },
        ConstituentReference::MarketData { .. } => panic!("Expected Instrument variant"),
    }
}

#[test]
fn test_basket_envelope_roundtrip_with_instruments() {
    use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};

    // Arrange
    let bond = {
    let __issue = date(2025, 1, 1);
    let __maturity = date(2030, 1, 1);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("ENVELOPE_BOND".into())
            .notional(usd(1000.0))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    let basket = Basket::builder()
        .id("ENVELOPE_BASKET".into())
        .constituents(vec![BasketConstituent {
            id: "BOND_CONSTITUENT".to_string(),
            reference: ConstituentReference::Instrument(Box::new(InstrumentJson::Bond(bond))),
            sizing:
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    5.0,
                ),
            ticker: None,
        }])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();

    let envelope = InstrumentEnvelope {
        schema: finstack_quant_valuations::instruments::envelope::InstrumentSchema::CURRENT,
        instrument: InstrumentJson::Basket(basket.clone()),
    };

    // Act
    let json = serde_json::to_string_pretty(&envelope).unwrap();
    let deserialized: InstrumentEnvelope = serde_json::from_str(&json).unwrap();

    // Assert
    assert_eq!(deserialized.schema, envelope.schema);
    match deserialized.instrument {
        InstrumentJson::Basket(b) => {
            assert_eq!(b.id, basket.id);
            assert_eq!(b.unit_count, basket.unit_count);
            assert_eq!(b.constituents.len(), 1);
        }
        _ => panic!("Expected Basket variant"),
    }
}

// Calculator Reusability Tests

// Integration Tests

#[test]
fn test_full_pricing_workflow_units_based() {
    // Arrange
    let basket = Basket::builder()
        .id("WORKFLOW_UNITS".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    50.0,
                ),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    30.0,
                ),
                ticker: Some("MSFT".to_string()),
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = equity_market_context();
    let as_of = date(2025, 1, 1);

    // Act - Calculate the unit NAV
    let nav = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // AAPL: 50 × $150 = $7,500
    // MSFT: 30 × $300 = $9,000
    // Total: $16,500
    assert!((nav.amount() - 16_500.0).abs() < 1e-9);
}

#[test]
fn test_real_world_etf_scenario() {
    // Arrange - Simulate a tech-heavy ETF
    let basket = Basket::builder()
        .id("TECH_ETF".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.25,
                ),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.25,
                ),
                ticker: Some("MSFT".to_string()),
            },
            BasketConstituent {
                id: "GOOGL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "GOOGL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.25,
                ),
                ticker: Some("GOOGL".to_string()),
            },
            BasketConstituent {
                id: "AMZN".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AMZN".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.20,
                ),
                ticker: Some("AMZN".to_string()),
            },
            BasketConstituent {
                id: "CASH".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "CASH".into(),
                    asset_type: BasketAssetType::Cash,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    0.05,
                ),
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1_000_000.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let context = equity_market_context();
    let as_of = date(2025, 1, 1);

    // Act
    assert!(basket.validate().is_ok());
    let nav = unit_value(&basket, &context, as_of).unwrap();

    // Assert
    // Unit NAV before fees: 0.25 × (150 + 300 + 2800) + 0.20 × 3200 + 0.05 × 1 = $1,452.55
    assert_eq!(nav.currency(), Currency::USD);
    assert!((nav.amount() - 1452.55).abs() < 1e-9);
}

#[test]
fn production_risk_basket_weights_are_currency_per_bp() {
    let mut basket = simple_equity_basket();
    basket.unit_count = 100.0;
    // Display tickers may repeat; the source IDs must retain each exposure.
    for constituent in &mut basket.constituents {
        constituent.ticker = Some("DUPLICATE".into());
    }
    let market = equity_market_context();
    let as_of = date(2025, 1, 1);
    let pv = basket.value(&market, as_of).expect("basket PV");
    let mut context = MetricContext::new(
        Arc::new(basket),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let metric = MetricId::WeightRisk;
    assert_eq!(
        metric.unit(),
        finstack_quant_valuations::metrics::MetricUnit::Currency
    );
    finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(std::slice::from_ref(&metric), &mut context)
        .expect("weight risk");
    let aapl = context.computed[&MetricId::composite(&metric, &["AAPL"])];
    let msft = context.computed[&MetricId::composite(&metric, &["MSFT"])];
    // Reallocate one bp from the other asset: (150 - 300) * 100 * 1e-4.
    assert!((aapl + 1.5).abs() < 1e-9, "AAPL={aapl}, MSFT={msft}");
    assert!((msft - 1.5).abs() < 1e-9, "AAPL={aapl}, MSFT={msft}");
}

/// `basket_mark_shock` is the basket PV change for a +1% relative move in
/// each constituent price.
///
/// Reference: with explicit units, no expense ratio and a unit notional the
/// basket PV is `Σ units_i × price_i`, which is linear in each price, so a 1%
/// move in constituent `i` changes PV by exactly `0.01 × units_i × price_i`
/// (AAPL: 0.01 × 10 × 150 = 15; MSFT: 0.01 × 5 × 300 = 15). Only floating-point
/// residuals remain, hence 1e-9.
#[test]
fn basket_mark_shock_is_pv_change_per_one_percent_move() {
    let basket = Basket::builder()
        .id("DELTA_BASKET".into())
        .constituents(vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "AAPL".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    10.0,
                ),
                ticker: None,
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: "MSFT".into(),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Units(
                    5.0,
                ),
                ticker: None,
            },
        ])
        .expense(BasketExpense::None)
        .reporting_currency(Currency::USD)
        .unit_count(1.0)
        .instrument_pricing_overrides(Default::default())
        .metric_pricing_overrides(Default::default())
        .scenario_pricing_overrides(Default::default())
        .attributes(Attributes::new())
        .pricing_config(BasketPricingConfig::default())
        .build()
        .unwrap();
    let mut basket = basket;
    let mut shared_quote = basket.constituents[0].clone();
    shared_quote.id = "AAPL-second-lot".into();
    basket.constituents.push(shared_quote);
    basket.expense = BasketExpense::Accrued { amount: usd(2.0) };
    let market = equity_market_context();
    let as_of = date(2025, 1, 1);

    let result = basket
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BasketMarkShock],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let total = *result.get_measures().get("basket_mark_shock").unwrap();
    assert!(
        (total - 45.0).abs() < 1e-9,
        "total basket mark shock {total}"
    );
    let aapl = *result
        .get_measures()
        .get("basket_mark_shock::price::AAPL")
        .unwrap();
    assert!((aapl - 30.0).abs() < 1e-9, "AAPL mark shock {aapl}");
}

#[test]
fn basket_rejects_retired_currency_key() {
    let basket = Basket::example().unwrap();
    let mut json = serde_json::to_value(&basket).unwrap();
    let object = json.as_object_mut().unwrap();
    let currency = object.remove("reporting_currency").unwrap();
    // schema-rejection-test: the retired `currency` spelling of `reporting_currency`.
    object.insert("currency".to_string(), currency);
    assert!(serde_json::from_value::<Basket>(json).is_err());
}

#[test]
fn weight_reallocation_preserves_partial_and_leveraged_budgets() {
    for weights in [[0.3, 0.2], [1.2, 0.8], [-0.3, 0.2]] {
        let mut basket = simple_equity_basket();
        basket.unit_count = 100.0;
        for (c, weight) in basket.constituents.iter_mut().zip(weights) {
            c.sizing =
                finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    weight,
                );
            c.reference = ConstituentReference::MarketData {
                price_id: "AAPL".into(),
                asset_type: BasketAssetType::Equity,
            };
        }
        let market = equity_market_context();
        let as_of = date(2025, 1, 1);
        let pv = basket.value(&market, as_of).unwrap();
        let mut context = MetricContext::new(
            Arc::new(basket),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );
        finstack_quant_valuations::pricer::STANDARD
            .metrics()
            .compute(&[MetricId::WeightRisk], &mut context)
            .unwrap();
        let mut count = 0usize;
        for (id, risk) in &context.computed {
            if id.as_str().starts_with("weight_risk::") {
                count += 1;
                assert!(
                    risk.abs() < 1e-10,
                    "equal prices cannot create budget-preserving P&L: {risk}"
                );
            }
        }
        assert!(count > 0, "expected weight_risk::* leaves in computed");
    }
}

#[test]
fn repeated_tickers_do_not_merge_distinct_marks_or_charge_unaccrued_expenses() {
    let mut basket = simple_equity_basket();
    basket.unit_count = 1.0;
    for leg in &mut basket.constituents {
        leg.ticker = Some("SHARED".into());
    }
    let result = basket
        .price_with_metrics(
            &equity_market_context(),
            date(2025, 1, 1),
            &[MetricId::BasketMarkShock],
            Default::default(),
        )
        .expect("price the two independent marks");
    // One unit holds USD 90 of AAPL and USD 120 of MSFT. The expense
    // election is None. Each shock is one percent of its own mark.
    assert_eq!(result.value, usd(210.0));
    assert_eq!(
        result.get_metric("basket_mark_shock::price::AAPL"),
        Some(0.9)
    );
    assert_eq!(
        result.get_metric("basket_mark_shock::price::MSFT"),
        Some(1.2)
    );
}

#[test]
fn a_single_weight_has_no_funding_leg() {
    let mut basket = simple_equity_basket();
    basket.constituents.truncate(1);
    basket.constituents[0].sizing =
        finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(1.0);
    let error = basket
        .price_with_metrics(
            &equity_market_context(),
            date(2025, 1, 1),
            &[MetricId::WeightRisk],
            Default::default(),
        )
        .expect_err("a funded reallocation requires another weight");
    assert!(error.to_string().contains("cannot fund"), "{error}");
}
