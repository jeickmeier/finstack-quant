//! Unit tests for RoundingConvention behavior.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::structured_credit::RoundingConvention;
use finstack_quant_valuations_structured_credit::structured_credit::WaterfallContext;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PaymentCalculation, PaymentType, Recipient, RecipientType,
    TrancheStructure, Waterfall, WaterfallTier,
};

fn fee_payment(rate: f64, rounding: RoundingConvention) -> f64 {
    let currency = Currency::USD;
    let pool = AssetPool::new("TEST", DealType::Clo, currency);
    let tranches = TrancheStructure::new(vec![
        finstack_quant_valuations_structured_credit::structured_credit::Tranche::new(
            "A",
            0.0,
            100.0,
            finstack_quant_valuations_core::results::structured_credit::TrancheSeniority::Senior,
            Money::new(100.0, currency).expect("valid money fixture"),
            finstack_quant_cashflows::builder::RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, time::Month::January, 1).unwrap(),
        )
        .unwrap(),
    ])
    .unwrap();
    let market = MarketContext::new();

    let waterfall = Waterfall::new(currency)
        .add_tier(
            WaterfallTier::new("tier1", 1, PaymentType::Fee).add_recipient(Recipient::new(
                "recipient",
                RecipientType::ServiceProvider("Test".into()),
                PaymentCalculation::PercentageOfCollateral {
                    rate,
                    annualized: false,
                    day_count: None,
                    rounding: Some(rounding),
                },
            )),
        )
        .validated()
        .expect("build waterfall");

    let context = WaterfallContext {
        available_cash: Money::new(1_000_000.0, currency).expect("valid money fixture"),
        interest_collections: Money::new(1_000_000.0, currency).expect("valid money fixture"),
        principal_collections: Money::new(0.0, currency).expect("valid money fixture"),
        payment_date: Date::from_calendar_date(2024, time::Month::January, 1).unwrap(),
        accrual_end: Date::from_calendar_date(2024, time::Month::January, 1).unwrap(),
        period_start: Date::from_calendar_date(2023, time::Month::October, 1).unwrap(),
        valuation_date: Date::from_calendar_date(2023, time::Month::October, 1).unwrap(),
        pool_balance: Money::new(1_000_000.0, currency).expect("valid money fixture"),
        market: &market,
        tranche_balances: None,
        opening_tranche_balances: None,
        asset_balances: None,
        live_collateral: None,
        special_serviced: None,
        deferred_interest: None,
        reserve_balance: Money::new(0.0, currency).expect("valid money fixture"),
        restricted_cash: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        defaulted_collateral_value: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        recovery_proceeds: Money::new(0.0, currency).expect("valid money fixture"),
        floating_rate_shift: 0.0,
        equity_history: None,
        prior_breach_states: None,
    };

    let result = finstack_quant_valuations_structured_credit::structured_credit::execute_waterfall(
        &waterfall, &tranches, &pool, context,
    )
    .unwrap();

    result
        .distributions()
        .expect("distributions")
        .get(&RecipientType::ServiceProvider("Test".into()))
        .expect("service provider paid")
        .amount()
}

#[test]
fn test_rounding_nearest() {
    // 100.125 -> 100.13 (Nearest)
    let val = fee_payment(0.000_100_125, RoundingConvention::Nearest);
    assert!((val - 100.13).abs() < 1e-10, "Expected 100.13, got {}", val);

    // 100.124 -> 100.12 (Nearest)
    let val = fee_payment(0.000_100_124, RoundingConvention::Nearest);
    assert!((val - 100.12).abs() < 1e-10, "Expected 100.12, got {}", val);
}

#[test]
fn test_rounding_floor() {
    // 100.129 -> 100.12 (Floor)
    let val = fee_payment(0.000_100_129, RoundingConvention::Floor);
    assert!((val - 100.12).abs() < 1e-10, "Expected 100.12, got {}", val);
}

#[test]
fn test_rounding_ceiling() {
    // 100.121 -> 100.13 (Ceiling)
    let val = fee_payment(0.000_100_121, RoundingConvention::Ceiling);
    assert!((val - 100.13).abs() < 1e-10, "Expected 100.13, got {}", val);
}
