//! Tests for variance swap construction and builder pattern.

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;

#[test]
fn test_builder_creates_valid_swap_with_all_required_fields() {
    // Arrange
    let (start, end) = default_dates();

    // Act
    let swap = VarianceSwap::builder()
        .id(InstrumentId::new("VAR-TEST-001"))
        .underlying_ticker(UNDERLYING_ID.to_string())
        .spot_id(PriceId::new(UNDERLYING_ID))
        .vol_surface_id(CurveId::new(VOL_SURFACE_ID))
        .div_yield_id_opt(Some(PriceId::new(format!("{}-DIVYIELD", UNDERLYING_ID))))
        .notional(Money::new(DEFAULT_NOTIONAL, Currency::USD).expect("valid money fixture"))
        .strike_variance(DEFAULT_STRIKE_VAR)
        .start_date(start)
        .maturity(end)
        .settlement_date(end)
        .publication(VariancePublication::released(start))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new(DISC_ID))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build();

    // Assert
    assert!(swap.is_ok());
    let swap = swap.unwrap();
    assert_eq!(swap.id.as_str(), "VAR-TEST-001");
    assert_eq!(swap.underlying_ticker, UNDERLYING_ID);
    assert_eq!(swap.notional.amount(), DEFAULT_NOTIONAL);
    assert_eq!(swap.strike_variance, DEFAULT_STRIKE_VAR);
    assert_eq!(swap.start_date, start);
    assert_eq!(swap.maturity, end);
}

#[test]
fn test_builder_creates_receive_and_pay_sides_correctly() {
    // Act
    let receive = sample_swap(PayReceive::Receive);
    let pay = sample_swap(PayReceive::Pay);

    // Assert
    assert!(matches!(receive.side, PayReceive::Receive));
    assert!(matches!(pay.side, PayReceive::Pay));
    assert_eq!(receive.side.sign(), 1.0);
    assert_eq!(pay.side.sign(), -1.0);
}

#[test]
fn test_strike_variance_stores_variance_not_volatility() {
    // The 20% quote is expressed as variance on the contract.
    let swap = sample_swap(PayReceive::Receive);
    assert_eq!(swap.strike_variance, 0.04);
}

#[test]
fn test_different_observation_frequencies_are_supported() {
    // Arrange & Act
    let frequencies = vec![
        Tenor::daily(),
        Tenor::weekly(),
        Tenor::monthly(),
        Tenor::quarterly(),
        Tenor::semi_annual(),
    ];

    // Assert
    for frequency in frequencies {
        let mut swap = sample_swap(PayReceive::Receive);
        swap.observation_frequency = frequency;
        let dates = swap.observation_dates().expect("observation schedule");
        assert!(!dates.is_empty());
        assert!(dates.len() >= 2); // At minimum start and end
    }
}

#[test]
fn test_different_realized_variance_methods_are_supported() {
    // Arrange & Act
    let methods = vec![
        RealizedVarMethod::CloseToClose,
        RealizedVarMethod::Parkinson,
        RealizedVarMethod::GarmanKlass,
        RealizedVarMethod::RogersSatchell,
        RealizedVarMethod::YangZhang,
    ];

    // Assert
    for method in methods {
        let mut swap = sample_swap(PayReceive::Receive);
        swap.realized_var_method = method;
        if method != RealizedVarMethod::CloseToClose {
            swap.open_series_id = Some("SPX-OPEN".into());
            swap.high_series_id = Some("SPX-HIGH".into());
            swap.low_series_id = Some("SPX-LOW".into());
        }
        if method == RealizedVarMethod::YangZhang {
            swap.previous_close_date = Some(date(2024, 12, 31));
        }
        swap.validate_invariants().unwrap();
    }
}

#[test]
fn test_different_day_count_conventions_are_supported() {
    // Arrange
    let conventions = vec![
        DayCount::Act365F,
        DayCount::Act360,
        DayCount::ActActIsma,
        DayCount::Thirty360,
    ];

    // Act & Assert
    for day_count in conventions {
        let mut swap = sample_swap(PayReceive::Receive);
        swap.day_count = day_count;
        assert_eq!(swap.day_count, day_count);
    }
}

#[test]
fn test_attributes_can_be_accessed_and_modified() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);

    // Act
    let attrs = swap.attributes_mut();
    attrs
        .meta
        .insert("book".to_string(), "EQUITY_VOLS".to_string());

    // Assert
    assert_eq!(
        swap.attributes().meta.get("book"),
        Some(&"EQUITY_VOLS".to_string())
    );
}

#[test]
fn test_discount_curve_id_accessor_returns_correct_value() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);

    // Act
    let discount_curve_id = &swap.discount_curve_id;

    // Assert
    assert_eq!(discount_curve_id.as_str(), DISC_ID);
}

#[test]
fn test_clone_produces_independent_copy() {
    // Arrange
    let original = sample_swap(PayReceive::Receive);

    // Act
    let mut cloned = original.clone();
    cloned.strike_variance = 0.09;

    // Assert
    assert_eq!(original.strike_variance, DEFAULT_STRIKE_VAR);
    assert_eq!(cloned.strike_variance, 0.09);
}

#[test]
fn payment_and_publication_evidence_cannot_be_omitted_or_inferred() {
    let swap = sample_swap(PayReceive::Receive);
    for field in ["settlement_date", "publication", "payment"] {
        let mut payload = serde_json::to_value(&swap).unwrap();
        payload.as_object_mut().unwrap().remove(field).unwrap();
        assert!(
            serde_json::from_value::<VarianceSwap>(payload).is_err(),
            "{field}"
        );
    }
}

#[test]
fn paid_flag_does_not_override_a_late_adjusted_final_observation() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.maturity = date(2025, 1, 18);
    swap.settlement_date = swap.maturity;
    swap.payment = VariancePayment::Discharged {
        date: swap.maturity,
    };
    // USNY settlement on Saturday precedes the first available fixing
    // following the Martin Luther King Jr. Day long weekend.
    assert!(
        swap.value(
            &finstack_quant_core::market_data::context::MarketContext::new(),
            date(2025, 1, 22)
        )
        .is_err()
    );
}
