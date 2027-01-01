//! FX Spot cashflow generation and settlement tests (two-leg booked exchanges).

use super::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{currency::Currency, market_data::context::MarketContext, money::Money};
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition, Position};
use finstack_quant_valuations_fx::fx_spot::{FxSpot, FxSpotTradeDateParams};

#[test]
fn test_full_schedule_emits_two_notional_exchange_legs() {
    let settlement = d(2025, 1, 17);
    let fx = FxSpot {
        settlement_date: settlement,
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let market = MarketContext::new();

    let schedule = fx
        .cashflow_schedule(&market, test_date())
        .expect("full schedule should build");

    assert_eq!(
        schedule.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = schedule.get_flows();
    assert_eq!(flows.len(), 2);
    assert_eq!(flows[0].get_kind(), CFKind::Notional);
    assert_eq!(flows[0].get_amount().currency(), Currency::EUR);
    approx_eq(
        flows[0].get_amount().amount(),
        1_000_000.0,
        EPSILON,
        "base leg",
    );
    assert_eq!(
        flows[0].get_principal_delta(),
        Some(flows[0].get_amount().checked_neg())
    );
    assert_eq!(flows[1].get_kind(), CFKind::Notional);
    assert_eq!(flows[1].get_amount().currency(), Currency::USD);
    approx_eq(
        flows[1].get_amount().amount(),
        -1_100_000.0,
        EPSILON,
        "quote leg",
    );
    assert_eq!(
        flows[1].get_principal_delta(),
        Some(flows[1].get_amount().checked_neg())
    );
}

#[test]
fn test_settlement_already_settled() {
    let settlement = d(2025, 1, 10);
    let fx = FxSpot {
        settlement_date: settlement,
        ..eurusd_with_notional(1_000_000.0, 1.20)
    };
    let market = MarketContext::new();
    let as_of = d(2025, 1, 15);

    let cashflows = fx.get_settlements(&market, as_of, as_of, true).unwrap();
    assert_eq!(cashflows.len(), 0);
}

#[test]
fn test_same_day_clean_close_vs_explicit_entitled_cut() {
    // Independent numerical check #2 from fx-delivery-cip.md:
    // Same-day base EUR 10,000 bought at 1.17 with cash FX 1.22 gives USD 500
    // when explicitly entitled (`Pending`). Ordinary clean-close (`None`) is zero.
    let settlement = d(2025, 1, 15);
    let mut fx = FxSpot::builder()
        .id(InstrumentId::new("EURUSD-SAMEDAY"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(settlement)
        .notional(Money::from((10_000_i64, Currency::EUR)))
        .position(Position::Long)
        .contract_rate(1.17)
        .quoted_spot_opt(Some(1.22))
        .build()
        .expect("valid fx spot");

    let market = MarketContext::new();
    // Clean close excludes same-day cash.
    assert!(!fx.includes_valuation_date_cashflows());
    assert_eq!(fx.value(&market, settlement).unwrap().amount(), 0.0);
    assert!(
        fx.get_settlements(&market, settlement, settlement, true)
            .unwrap()
            .is_empty()
    );

    // Explicit entitled cut includes same-day cash at factor 1.
    fx.payment_status = Some(PaymentDisposition::Pending);
    assert!(fx.includes_valuation_date_cashflows());
    let pv = fx.value(&market, settlement).unwrap();
    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(
        pv.amount(),
        500.0,
        1e-10,
        "ADR check #2 same-day entitled PV",
    );
    let cashflows = fx
        .get_settlements(&market, settlement, settlement, true)
        .unwrap();
    assert_eq!(cashflows.len(), 2);
}

#[test]
fn test_from_trade_date_rolls_over_weekend_once() {
    let fx = FxSpot::from_trade_date(FxSpotTradeDateParams {
        id: InstrumentId::new("EURUSD-WKND"),
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        trade_date: d(2025, 1, 17), // Friday
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        position: Position::Long,
        contract_rate: 1.20,
        settlement_days: 2,
        base_calendar_id: "weekends_only".into(),
        quote_calendar_id: "weekends_only".into(),
        domestic_discount_curve_id: None,
        foreign_discount_curve_id: None,
    })
    .expect("from_trade_date");

    // T+2 business days from Fri Jan 17 = Tue Jan 21 (fixed at booking).
    assert_eq!(fx.effective_settlement_date(), d(2025, 1, 21));
}
