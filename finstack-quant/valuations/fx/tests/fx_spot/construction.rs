//! FX Spot construction and builder pattern tests.

use super::common::*;
use finstack_quant_core::{
    currency::Currency,
    money::Money,
    types::{Attributes, InstrumentId},
};
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_fx::fx_spot::{FxSpot, FxSpotTradeDateParams};

#[test]
fn test_basic_construction() {
    let fx = FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::from((1_i64, Currency::EUR)))
        .contract_rate(1.10)
        .base_calendar_id_opt(Some("weekends_only".into()))
        .quote_calendar_id_opt(Some("weekends_only".into()))
        .build()
        .expect("valid FX spot");

    assert_eq!(fx.id.as_str(), "EURUSD");
    assert_eq!(fx.base_currency, Currency::EUR);
    assert_eq!(fx.quote_currency, Currency::USD);
    assert_eq!(fx.settlement_date, d(2025, 1, 17));
    assert_eq!(fx.position, Position::Long);
    assert_eq!(fx.contract_rate, 1.10);
    assert!(fx.quoted_spot.is_none());
    assert_eq!(
        fx.notional,
        Money::new(1.0, Currency::EUR).expect("valid money fixture")
    );
}

#[test]
fn test_construction_with_mismatched_currency_fails() {
    let result = FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .contract_rate(1.10)
        .build();

    assert!(result.is_err());
    assert!(matches!(
        result.unwrap_err(),
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));
}

#[test]
fn test_construction_full_builder() {
    let fx = FxSpot::builder()
        .id(InstrumentId::new("GBPUSD"))
        .base_currency(Currency::GBP)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::new(5_000_000.0, Currency::GBP).expect("valid money fixture"))
        .position(Position::Short)
        .contract_rate(1.30)
        .quoted_spot_opt(Some(1.32))
        .base_calendar_id_opt(Some("London".into()))
        .quote_calendar_id_opt(Some("USNY".into()))
        .build()
        .expect("valid FX spot");

    assert_eq!(fx.id.as_str(), "GBPUSD");
    assert_eq!(fx.base_currency, Currency::GBP);
    assert_eq!(fx.quote_currency, Currency::USD);
    assert_eq!(fx.notional.amount(), 5_000_000.0);
    assert_eq!(fx.position, Position::Short);
    assert_eq!(fx.contract_rate, 1.30);
    assert_eq!(fx.quoted_spot, Some(1.32));
    assert_eq!(fx.settlement_date, d(2025, 1, 17));
    assert_eq!(fx.base_calendar_id.as_deref(), Some("London"));
    assert_eq!(fx.quote_calendar_id.as_deref(), Some("USNY"));
}

#[test]
fn test_construction_with_various_currencies() {
    let pairs = vec![
        (Currency::EUR, Currency::USD, "EURUSD", 1.10),
        (Currency::GBP, Currency::USD, "GBPUSD", 1.30),
        (Currency::USD, Currency::JPY, "USDJPY", 110.0),
        (Currency::AUD, Currency::USD, "AUDUSD", 0.70),
        (Currency::USD, Currency::CHF, "USDCHF", 0.90),
    ];

    for (base, quote, expected_name, rate) in pairs {
        let fx = FxSpot::builder()
            .id(InstrumentId::new(expected_name))
            .base_currency(base)
            .quote_currency(quote)
            .settlement_date(d(2025, 1, 17))
            .notional(Money::from((1_i64, base)))
            .contract_rate(rate)
            .build()
            .expect("valid FX spot");
        assert_eq!(fx.base_currency, base);
        assert_eq!(fx.quote_currency, quote);
    }
}

#[test]
fn test_clone_preserves_all_fields() {
    let fx = FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(1.15)
        .quoted_spot_opt(Some(1.18))
        .build()
        .expect("valid FX spot");

    let cloned = fx.clone();

    assert_eq!(cloned.id.as_str(), fx.id.as_str());
    assert_eq!(cloned.base_currency, fx.base_currency);
    assert_eq!(cloned.quote_currency, fx.quote_currency);
    assert_eq!(cloned.notional, fx.notional);
    assert_eq!(cloned.contract_rate, fx.contract_rate);
    assert_eq!(cloned.quoted_spot, fx.quoted_spot);
    assert_eq!(cloned.settlement_date, fx.settlement_date);
}

#[test]
fn test_debug_representation() {
    let fx = FxSpot {
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };
    let debug_str = format!("{:?}", fx);

    assert!(debug_str.contains("FxSpot"));
    assert!(debug_str.contains("EUR"));
    assert!(debug_str.contains("USD"));
}

#[test]
fn test_fx_spot_notional_currency_validation() {
    let wrong_notional = Money::from((1000_i64, Currency::GBP));

    let result = eurusd_builder().notional(wrong_notional).build();
    assert!(result.is_err(), "Should reject notional in wrong currency");
}

#[test]
fn test_fx_spot_rejects_negative_rate() {
    let result = eurusd_builder().quoted_spot_opt(Some(-1.10)).build();
    assert!(result.is_err(), "Should reject negative rate");
}

#[test]
fn test_fx_spot_rejects_nan_rate() {
    let result = eurusd_builder().quoted_spot_opt(Some(f64::NAN)).build();
    assert!(result.is_err(), "Should reject NaN rate");
}

#[test]
fn test_fx_spot_rejects_infinity_rate() {
    let result = eurusd_builder()
        .quoted_spot_opt(Some(f64::INFINITY))
        .build();
    assert!(result.is_err(), "Should reject Infinity rate");
}

#[test]
fn test_fx_spot_rejects_zero_rate() {
    let result = eurusd_builder().quoted_spot_opt(Some(0.0)).build();
    assert!(result.is_err(), "Should reject zero rate");
    let result_k = eurusd_builder().contract_rate(0.0).build();
    assert!(result_k.is_err(), "Should reject zero contract_rate");
}

#[test]
fn builder_rejects_same_base_and_quote_currency() {
    let result = FxSpot::builder()
        .id(InstrumentId::new("USDUSD"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .contract_rate(1.0)
        .attributes(Attributes::new())
        .build();

    assert!(
        result.is_err(),
        "FX spot builder must reject identical base and quote currencies"
    );
}

#[test]
// schema-rejection-test: retired `settlement` / `settlement_days` / `settlement_lag_days` keys
fn retired_settlement_keys_are_rejected() {
    for retired in ["settlement", "settlement_days", "settlement_lag_days"] {
        let mut value = serde_json::to_value(FxSpot::example().expect("example")).expect("ser");
        let map = value.as_object_mut().expect("object");
        map.insert(retired.to_string(), serde_json::json!(2));
        let err = serde_json::from_value::<FxSpot>(value).expect_err("retired key");
        assert!(err.to_string().contains(retired), "{retired}: {err}");
    }
}

#[test]
fn from_trade_date_fixes_settlement_date_once() {
    let spot = FxSpot::from_trade_date(FxSpotTradeDateParams {
        id: InstrumentId::new("EURUSD-TD"),
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        trade_date: d(2025, 1, 15),
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        position: Position::Long,
        contract_rate: 1.10,
        settlement_days: 2,
        base_calendar_id: "weekends_only".into(),
        quote_calendar_id: "weekends_only".into(),
        domestic_discount_curve_id: None,
        foreign_discount_curve_id: None,
    })
    .expect("from_trade_date");
    assert_eq!(spot.settlement_date, d(2025, 1, 17));
}

#[test]
fn builder_and_serde_reject_invalid_quoted_spot() {
    let result = eurusd_builder().quoted_spot_opt(Some(-1.10)).build();
    assert!(result.is_err(), "builder must reject a negative spot rate");

    let result = eurusd_builder().quoted_spot_opt(Some(0.0)).build();
    assert!(result.is_err(), "builder must reject a zero spot rate");

    let mut json = serde_json::to_value(FxSpot::example().expect("example")).expect("ser");
    json["quoted_spot"] = serde_json::json!(-1.10);
    let parsed: std::result::Result<FxSpot, _> = serde_json::from_value(json);
    assert!(parsed.is_err(), "serde must reject a negative spot rate");
}
