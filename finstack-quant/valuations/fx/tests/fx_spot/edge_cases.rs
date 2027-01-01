//! Edge cases and boundary condition tests for booked two-leg FX Spot.

use super::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::{
    currency::Currency, market_data::context::MarketContext, money::Money, types::InstrumentId,
};
use finstack_quant_valuations_core::instruments::{Instrument, Position};
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_same_currency_pair_rejected() {
    let fx = FxSpot {
        id: InstrumentId::new("USDUSD"),
        base_currency: Currency::USD,
        quote_currency: Currency::USD,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        quoted_spot: Some(1.0),
        ..sample_eurusd()
    };
    let err = fx
        .value(&MarketContext::new(), test_date())
        .expect_err("same-currency FX spot should be rejected");
    assert!(
        err.to_string()
            .contains("base_currency (USD) must differ from quote_currency (USD)"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_negative_or_zero_notional_rejected() {
    let neg = eurusd_builder()
        .notional(Money::new(-1_000_000.0, Currency::EUR).expect("valid money"))
        .build();
    assert!(
        neg.is_err(),
        "negative notional must be rejected; use Position::Short"
    );

    let zero = eurusd_builder()
        .notional(Money::new(0.0, Currency::EUR).expect("valid money"))
        .build();
    assert!(zero.is_err(), "zero notional must be rejected");
}

#[test]
fn test_short_position_schedule_and_settled_state() {
    let fx = FxSpot::builder()
        .id(InstrumentId::new("EURUSD-SHORT"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(d(2025, 1, 17))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money"))
        .position(Position::Short)
        .contract_rate(1.10)
        .quoted_spot_opt(Some(1.20))
        .build()
        .expect("valid FX spot");

    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();
    approx_eq(pv.amount(), -100_000.0, EPSILON, "Short PV");

    let schedule = fx.cashflow_schedule(&market, test_date()).unwrap();
    assert_eq!(schedule.get_flows().len(), 2);
    assert_eq!(schedule.get_flows()[0].get_amount().amount(), -1_000_000.0);
    assert_eq!(schedule.get_flows()[1].get_amount().amount(), 1_100_000.0);

    let no_residual = fx.cashflow_schedule(&market, d(2025, 1, 18)).unwrap();
    assert!(no_residual.get_flows().is_empty());
}

#[test]
fn test_settlement_far_future_and_far_past() {
    let future_fx = FxSpot {
        settlement_date: d(2050, 1, 15),
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let flows = future_fx
        .get_settlements(&MarketContext::new(), test_date(), test_date(), true)
        .unwrap();
    assert_eq!(flows.len(), 2);
    assert_eq!(flows[0].0, d(2050, 1, 15));

    let past_fx = FxSpot {
        settlement_date: d(2000, 1, 15),
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let past_flows = past_fx
        .get_settlements(&MarketContext::new(), test_date(), test_date(), true)
        .unwrap();
    assert!(past_flows.is_empty());
}

#[test]
fn test_leap_day_and_year_boundary_settlement() {
    let leap = FxSpot {
        settlement_date: d(2024, 2, 29),
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let flows = leap
        .get_settlements(&MarketContext::new(), d(2024, 2, 28), d(2024, 2, 28), true)
        .unwrap();
    assert_eq!(flows.len(), 2);
    assert_eq!(flows[0].0, d(2024, 2, 29));

    let ye = FxSpot {
        settlement_date: d(2025, 12, 31),
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let ye_flows = ye
        .get_settlements(
            &MarketContext::new(),
            d(2025, 12, 30),
            d(2025, 12, 30),
            true,
        )
        .unwrap();
    assert_eq!(ye_flows.len(), 2);
    assert_eq!(ye_flows[0].0, d(2025, 12, 31));
}

#[test]
fn test_missing_fx_matrix_error_message() {
    let fx = FxSpot {
        notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    };
    let result = fx.value(&MarketContext::new(), test_date());
    assert!(result.is_err());
}

#[test]
fn test_concurrent_pricing() {
    use std::thread;

    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let market = MarketContext::new();
    let handles: Vec<_> = (0..10)
        .map(|_| {
            let fx_clone = fx.clone();
            let market_clone = market.clone();
            thread::spawn(move || fx_clone.value(&market_clone, test_date()).unwrap())
        })
        .collect();

    for handle in handles {
        let pv = handle.join().unwrap();
        approx_eq(pv.amount(), 100_000.0, EPSILON, "Concurrent pricing");
    }
}
