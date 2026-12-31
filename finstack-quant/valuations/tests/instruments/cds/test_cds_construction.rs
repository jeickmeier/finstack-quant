//! CDS construction and conventions tests.
//!
//! Tests basic CDS creation, builder patterns, convention mappings,
//! and structural validation.

use crate::instruments::test_support::credit as test_utils;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::market::conventions::CdsConvention;
use rust_decimal::Decimal;
use time::Month;

/// Helper to create standard test date
fn test_date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

#[test]
fn test_buy_protection_constructor() {
    let notional = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    let cds = test_utils::cds_buy_protection(
        "CDS_BUY_TEST",
        notional,
        100.0, // 100bp
        start,
        end,
        "USD-OIS",
        "CORP-SENIOR",
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.id.as_str(), "CDS_BUY_TEST");
    assert_eq!(cds.notional.amount(), 10_000_000.0);
    assert_eq!(cds.notional.currency(), Currency::USD);
    assert_eq!(cds.side, PayReceive::Pay);
    assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(100));
    assert_eq!(cds.convention, CdsConvention::IsdaNa);
}

#[test]
fn test_sell_protection_constructor() {
    let notional = Money::new(5_000_000.0, Currency::EUR).expect("valid money fixture");
    let start = test_date(2025, Month::March, 20);
    let end = test_date(2028, Month::March, 20);

    let cds = CreditDefaultSwap::from_convention(
        CdsConvention::IsdaEu,
        Decimal::from(150),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            include_valuation_date_cashflows: false,
            id: "CDS_SELL_TEST".into(),
            notional,
            side: PayReceive::Receive,
            start,
            end,
            recovery_rate: finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR,
            discount_curve_id: "EUR-ESTR".into(),
            credit_curve_id: "CORP-SUB".into(),
        },
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.side, PayReceive::Receive);
    assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(150));
    assert_eq!(cds.notional.currency(), Currency::EUR);
}

fn cds_spec(
    currency: Currency,
    convention: CdsConvention,
) -> &'static finstack_quant_valuations::market::conventions::CdsConventionSpec {
    use finstack_quant_valuations::market::conventions::{
        ConventionRegistry, ids::CdsConventionKey,
    };
    ConventionRegistry::try_global()
        .expect("CDS registry")
        .resolve_cds(&CdsConventionKey {
            currency,
            doc_clause: convention.as_doc_clause(),
        })
        .expect("explicit CDS convention row")
}

#[test]
fn test_convention_na_mappings() {
    let spec = cds_spec(Currency::USD, CdsConvention::IsdaNa);
    assert_eq!(spec.day_count, DayCount::Act360);
    assert_eq!(spec.frequency, Tenor::quarterly());
    assert_eq!(spec.settlement_days, 3);
}

#[test]
fn test_convention_eu_mappings() {
    let spec = cds_spec(Currency::EUR, CdsConvention::IsdaEu);
    assert_eq!(spec.day_count, DayCount::Act360);
    assert_eq!(spec.frequency, Tenor::quarterly());
    assert_eq!(spec.settlement_days, 1);
}

#[test]
fn test_convention_as_mappings() {
    let spec = cds_spec(Currency::JPY, CdsConvention::IsdaAs);
    assert_eq!(spec.day_count, DayCount::Act360);
    assert_eq!(spec.frequency, Tenor::quarterly());
    assert_eq!(spec.settlement_days, 3);
}

#[test]
fn test_convention_custom_defaults() {
    let spec = cds_spec(Currency::USD, CdsConvention::Custom);
    assert_eq!(spec.day_count, DayCount::Act360);
    assert_eq!(spec.frequency, Tenor::quarterly());
    assert_eq!(spec.settlement_days, 3);
}

#[test]
fn test_builder_pattern() {
    use finstack_quant_core::types::Attributes;
    use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
    use finstack_quant_valuations::instruments::credit_derivatives::{
        PremiumLegSpec, ProtectionLegSpec,
    };
    use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;

    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);
    let convention = CdsConvention::IsdaNa;
    let spec = cds_spec(Currency::USD, convention);

    let cds = CreditDefaultSwap::builder()
        .include_valuation_date_cashflows(false)
        .id("BUILDER_TEST".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .convention(convention)
        .premium_leg(PremiumLegSpec {
            date_regime:
                finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Standard,
            start,
            end,
            frequency: spec.frequency,
            stub: spec.stub,
            business_day_convention: spec.business_day_convention,
            calendar_id: None,
            day_count: spec.day_count,
            coupon_bp: Decimal::from(200),
            discount_curve_id: "USD-OIS".into(),
        })
        .protection_leg(ProtectionLegSpec {
            credit_curve_id: "CORP".into(),
            recovery_rate: 0.40,
            settlement_delay: 3,
        })
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap();

    assert_eq!(cds.id.as_str(), "BUILDER_TEST");
    assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(200));
    assert_eq!(cds.protection_leg.recovery_rate, 0.40);
    assert_eq!(cds.protection_leg.settlement_delay, 3);
}

#[test]
fn test_recovery_rate_applied() {
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    let mut cds = test_utils::cds_buy_protection(
        "RECOVERY_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    // Default recovery for senior unsecured
    assert_eq!(cds.protection_leg.recovery_rate, 0.40);

    // Override recovery rate
    cds.protection_leg.recovery_rate = 0.25;
    assert_eq!(cds.protection_leg.recovery_rate, 0.25);
}

#[test]
fn test_different_currencies() {
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    for (currency, convention) in [
        (Currency::USD, CdsConvention::IsdaNa),
        (Currency::EUR, CdsConvention::IsdaEu),
        (Currency::GBP, CdsConvention::IsdaEu),
        (Currency::JPY, CdsConvention::IsdaAs),
    ] {
        let cds = CreditDefaultSwap::from_convention(
            convention,
            Decimal::from(100),
            finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
                include_valuation_date_cashflows: false,
                id: format!("CDS_{}", currency).into(),
                notional: Money::new(10_000_000.0, currency).expect("valid money fixture"),
                side: PayReceive::Pay,
                start,
                end,
                recovery_rate: finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR,
                discount_curve_id: "DISC".into(),
                credit_curve_id: "CREDIT".into(),
            },
        )
        .expect("explicit CDS convention should succeed");

        assert_eq!(cds.notional.currency(), currency);
        assert_eq!(cds.convention, convention);
    }
    // Mismatched currency/family must fail without ANY fallback.
    assert!(
        CreditDefaultSwap::from_convention(
            CdsConvention::IsdaNa,
            Decimal::from(100),
            finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
                include_valuation_date_cashflows: false,
                id: "CDS_EUR_WRONG_FAMILY".into(),
                notional: Money::new(10_000_000.0, Currency::EUR).expect("valid money fixture"),
                side: PayReceive::Pay,
                start,
                end,
                recovery_rate: finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR,
                discount_curve_id: "DISC".into(),
                credit_curve_id: "CREDIT".into(),
            },
        )
        .is_err()
    );
}

#[test]
fn test_maturity_after_start() {
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    let cds = test_utils::cds_buy_protection(
        "MATURITY_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    assert!(cds.premium_leg.end > cds.premium_leg.start);
}

#[test]
fn test_short_tenor_cds() {
    // 3-month CDS
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2025, Month::April, 1);

    let cds = test_utils::cds_buy_protection(
        "SHORT_TENOR",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.premium_leg.start, start);
    assert_eq!(cds.premium_leg.end, end);
}

#[test]
fn test_long_tenor_cds() {
    // 30-year CDS
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2055, Month::January, 1);

    let cds = test_utils::cds_buy_protection(
        "LONG_TENOR",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.premium_leg.end, end);
}

#[test]
fn test_premium_leg_spec_fields() {
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    let cds = test_utils::cds_buy_protection(
        "PREMIUM_SPEC",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.premium_leg.start, start);
    assert_eq!(cds.premium_leg.end, end);
    assert_eq!(cds.premium_leg.frequency, Tenor::quarterly());
    assert_eq!(cds.premium_leg.day_count, DayCount::Act360);
    assert_eq!(cds.premium_leg.discount_curve_id.as_str(), "USD-OIS");
}

#[test]
fn test_protection_leg_spec_fields() {
    let start = test_date(2025, Month::January, 1);
    let end = test_date(2030, Month::January, 1);

    let cds = test_utils::cds_buy_protection(
        "PROTECTION_SPEC",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD-OIS",
        "CORP-CREDIT",
    )
    .expect("CDS construction should succeed");

    assert_eq!(cds.protection_leg.credit_curve_id.as_str(), "CORP-CREDIT");
    assert_eq!(cds.protection_leg.recovery_rate, 0.40);
    assert_eq!(cds.protection_leg.settlement_delay, 0);
}
