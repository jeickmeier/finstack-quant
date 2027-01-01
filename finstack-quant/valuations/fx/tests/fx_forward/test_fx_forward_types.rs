//! Tests for FX Forward types and builders.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxPairConvention;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::InstrumentType;
use finstack_quant_valuations_fx::fx_forward::FxForward;
use time::Month;

#[test]
fn test_fx_forward_builder() {
    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .id(InstrumentId::new("TEST-FWD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(1.10)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    assert_eq!(forward.id.as_str(), "TEST-FWD");
    assert_eq!(forward.base_currency, Currency::EUR);
    assert_eq!(forward.quote_currency, Currency::USD);
    assert_eq!(forward.notional.amount(), 1_000_000.0);
    assert_eq!(forward.contract_rate, 1.10);
}

#[test]
fn test_fx_forward_builder_with_optional_fields() {
    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .id(InstrumentId::new("TEST-FWD-FULL"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(1.12)
        .quoted_spot_opt(Some(1.10))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .base_calendar_id_opt(Some("EUR".into()))
        .quote_calendar_id_opt(Some("USD".into()))
        .attributes(Attributes::new().with_tag("test"))
        .build()
        .expect("should build");

    assert_eq!(forward.contract_rate, 1.12);
    assert_eq!(forward.quoted_spot, Some(1.10));
    assert_eq!(forward.base_calendar_id, Some("EUR".into()));
    assert_eq!(forward.quote_calendar_id, Some("USD".into()));
    assert!(forward.attributes.has_tag("test"));
}

#[test]
fn test_fx_forward_example() {
    let forward = FxForward::example().unwrap();

    assert_eq!(forward.id.as_str(), "EURUSD-FWD-6M");
    assert_eq!(forward.base_currency, Currency::EUR);
    assert_eq!(forward.quote_currency, Currency::USD);
    assert!(forward.attributes.has_tag("fx"));
    assert_eq!(forward.attributes.get_meta("pair"), Some("EURUSD"));
}

#[test]
fn test_fx_forward_from_trade_date() {
    let trade_date = Date::from_calendar_date(2024, Month::January, 15).expect("valid date");

    let forward = FxForward::from_trade_date(
        finstack_quant_valuations_fx::fx_forward::FxForwardTradeDateParams {
            id: "EURUSD-3M".into(),
            base_currency: Currency::EUR,
            quote_currency: Currency::USD,
            trade_date,
            tenor: Tenor::parse("3M").expect("valid tenor"),
            notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
            position: finstack_quant_valuations_core::instruments::Position::Long,
            contract_rate: 1.10,
            domestic_discount_curve_id: "USD-OIS".into(),
            foreign_discount_curve_id: "EUR-OIS".into(),
            base_calendar_id: "weekends_only".to_string(),
            quote_calendar_id: "weekends_only".to_string(),
            settlement_days: 2,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            preserve_business_eom: false,
        },
    )
    .expect("should build");

    assert_eq!(
        forward.maturity,
        Date::from_calendar_date(2024, Month::April, 17).expect("valid date")
    );
}

#[test]
fn standard_forward_tenor_preserves_explicit_end_of_month_policy() {
    let forward = FxForward::from_trade_date(
        finstack_quant_valuations_fx::fx_forward::FxForwardTradeDateParams {
            id: "EURUSD-1M-EOM".into(),
            base_currency: Currency::EUR,
            quote_currency: Currency::USD,
            trade_date: Date::from_calendar_date(2024, Month::January, 29).expect("valid date"),
            tenor: Tenor::parse("1M").expect("valid tenor"),
            notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
            position: finstack_quant_valuations_core::instruments::Position::Long,
            contract_rate: 1.10,
            domestic_discount_curve_id: "USD-OIS".into(),
            foreign_discount_curve_id: "EUR-OIS".into(),
            base_calendar_id: "weekends_only".to_string(),
            quote_calendar_id: "weekends_only".to_string(),
            settlement_days: 2,
            business_day_convention: BusinessDayConvention::Unadjusted,
            preserve_business_eom: true,
        },
    )
    .expect("should build");

    assert_eq!(
        forward.maturity,
        Date::from_calendar_date(2024, Month::February, 29).expect("valid date")
    );
}

#[test]
fn test_fx_forward_instrument_trait() {
    let forward = FxForward::example().unwrap();

    assert_eq!(forward.id(), "EURUSD-FWD-6M");
    assert_eq!(forward.key(), InstrumentType::FxForward);
    assert!(forward.attributes().has_tag("fx"));
}

#[test]
fn test_fx_forward_market_dependencies() {
    let forward = FxForward::example().unwrap();
    let deps = forward
        .market_dependencies()
        .expect("market_dependencies")
        .curves;

    assert_eq!(deps.discount_curves.len(), 2);
    assert!(deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"));
    assert!(deps.discount_curves.iter().any(|c| c.as_str() == "EUR-OIS"));
}

#[test]
fn test_fx_forward_required_discount_curves() {
    let forward = FxForward::example().unwrap();
    let curves = forward
        .market_dependencies()
        .expect("market_dependencies")
        .curves
        .discount_curves;

    assert_eq!(curves.len(), 2);
}

#[test]
fn test_fx_forward_with_forward_points_builder() {
    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .id(InstrumentId::new("POINTS-TEST"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(1.10)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("should build")
        .with_forward_points(1.10, 0.0100)
        .expect("valid forward points"); // 100 pips

    assert_eq!(forward.quoted_spot, None);
    assert!((forward.contract_rate - 1.11).abs() < 1e-10);
}

#[test]
fn test_fx_forward_with_forward_pips() {
    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .id(InstrumentId::new("PIPS-TEST"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(1.10)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("should build")
        .with_forward_pips(
            1.10,
            50.0,
            &FxPairConvention::new(Currency::EUR, Currency::USD, 0.0001).expect("valid convention"),
        )
        .expect("valid forward pips");

    assert_eq!(forward.quoted_spot, None);
    assert!((forward.contract_rate - 1.1050).abs() < 1e-10);
}

#[test]
fn test_fx_forward_with_forward_pips_jpy_pair() {
    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .id(InstrumentId::new("PIPS-JPY"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::JPY)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .contract_rate(150.00)
        .domestic_discount_curve_id(CurveId::new("JPY-OIS"))
        .foreign_discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("should build")
        .with_forward_pips(
            150.00,
            50.0,
            &FxPairConvention::new(Currency::USD, Currency::JPY, 0.01).expect("valid convention"),
        )
        .expect("valid JPY pips");

    assert_eq!(forward.quoted_spot, None);
    assert!((forward.contract_rate - 150.50).abs() < 1e-10);
}

#[test]
fn test_fx_forward_clone() {
    let forward = FxForward::example().unwrap();
    let cloned = forward.clone();

    assert_eq!(forward.id.as_str(), cloned.id.as_str());
    assert_eq!(forward.base_currency, cloned.base_currency);
    assert_eq!(forward.contract_rate, cloned.contract_rate);
}
