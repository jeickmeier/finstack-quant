//! Tests for collateral specification, valuation, and adequacy.

use super::fixtures::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_rates::repo::{CollateralSpec, CollateralType, Repo};
use rust_decimal::Decimal;

use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;

fn coverage(
    repo: &Repo,
    market: &MarketContext,
) -> Result<f64, finstack_quant_valuations_core::pricer::PricingError> {
    let result = repo.price_with_metrics(
        market,
        base_date(),
        &[MetricId::CollateralCoverage],
        PricingOptions::default(),
    )?;
    Ok(result.get_measures()[MetricId::CollateralCoverage.as_str()])
}

#[test]
fn test_general_collateral_creation() {
    let collateral = CollateralSpec::new("TREASURY", 1_000_000.0, "TREASURY_BOND_PRICE");

    assert_eq!(collateral.instrument_id.as_str(), "TREASURY");
    assert_eq!(collateral.quantity, 1_000_000.0);
    assert_eq!(collateral.market_value_id, "TREASURY_BOND_PRICE");
    assert!(matches!(
        collateral.collateral_type,
        CollateralType::General
    ));
}

#[test]
fn test_special_collateral_creation() {
    let collateral = CollateralSpec::special(
        "TREASURY_10Y",
        1_000_000.0,
        "TREASURY_10Y_PRICE",
        Some(-25.0),
    );

    assert_eq!(collateral.instrument_id.as_str(), "TREASURY_10Y");

    match &collateral.collateral_type {
        CollateralType::Special { rate_adjustment_bp } => {
            assert_eq!(*rate_adjustment_bp, Some(-25.0));
        }
        _ => panic!("Expected special collateral type"),
    }
}

#[test]
fn test_collateral_market_value_calculation() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let market_value = collateral.market_value(&context).unwrap();

    // 1,000,000 * 1.02 = 1,020,000
    assert_money_approx_eq(
        market_value,
        Money::new(1_020_000.0, Currency::USD).expect("valid money fixture"),
        1.0,
        "treasury collateral market value",
    );
}

#[test]
fn test_collateral_value_different_prices() {
    let context = create_standard_market_context();

    // Corporate bond at 98%
    let corp_collateral = corporate_collateral();
    let corp_value = corp_collateral.market_value(&context).unwrap();
    assert_money_approx_eq(
        corp_value,
        Money::new(980_000.0, Currency::USD).expect("valid money fixture"),
        1.0,
        "corporate collateral market value",
    );

    // Special bond at 105%
    let special = CollateralSpec::new("SPECIAL_BOND", 500_000.0, "SPECIAL_BOND_PRICE");
    let special_value = special.market_value(&context).unwrap();
    assert_money_approx_eq(
        special_value,
        Money::new(525_000.0, Currency::USD).expect("valid money fixture"),
        1.0,
        "special collateral market value",
    );
}

#[test]
fn test_collateral_value_requires_currency_price() {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let context = create_standard_market_context().insert_price(
        "UNITLESS",
        MarketScalar::unitless(1.0).expect("valid scalar"),
    );

    let collateral = CollateralSpec::new("BOND", 1_000_000.0, "UNITLESS");

    // Should error because unitless prices don't provide currency
    assert!(collateral.market_value(&context).is_err());
}

#[test]
fn test_collateral_value_missing_price() {
    let context = create_standard_market_context();
    let collateral = CollateralSpec::new("MISSING", 1_000_000.0, "NONEXISTENT_PRICE");

    assert!(collateral.market_value(&context).is_err());
}

#[test]
fn test_required_collateral_with_haircut() {
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "HAIRCUT_TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let required = repo.required_collateral_value();

    // 1,000,000 / (1 - 0.05) = 1,052,631.58 (Repo::term uses rate as haircut? No, Repo::term defaults haircut to 0.02)
    // Repo::term implementation: haircut(0.02)
    // 1,000,000 / (1 - 0.02) = 1,020,408.16
    assert_money_approx_eq(
        required.unwrap(),
        Money::new(1_020_408.16, Currency::USD).expect("valid money fixture"),
        1.0,
        "required collateral with 2% haircut",
    );
}

#[test]
fn test_required_collateral_high_haircut() {
    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("HIGH_HAIRCUT".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.20) // 20% haircut
        .day_count(DayCount::Act360)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let required = repo.required_collateral_value();

    // 1,000,000 / (1 - 0.20) = 1,250,000
    assert_money_approx_eq(
        required.unwrap(),
        Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
        1.0,
        "required collateral with 20% haircut",
    );
}

#[test]
fn test_required_collateral_zero_haircut() {
    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("ZERO_HAIRCUT".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.0)
        .day_count(DayCount::Act360)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let required = repo.required_collateral_value();

    assert_money_approx_eq(
        required.unwrap(),
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        1.0,
        "required collateral with zero haircut",
    );
}

#[test]
fn test_adequately_collateralized() {
    let context = create_standard_market_context();
    let mut collateral = treasury_collateral();
    // Increase quantity slightly to cover the 1/(1-h) calculation which requires ~1,020,408
    collateral.quantity = 1_000_500.0; // Value = 1,020,510

    let repo = Repo::term(
        "ADEQUATE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    // Coverage ratio for the quoted collateral at the contractual 2% haircut.
    approx_eq(
        coverage(&repo, &context).unwrap(),
        1.000_099_8,
        1e-12,
        "collateral coverage",
    );
}

#[test]
fn test_undercollateralized() {
    let context = create_standard_market_context();
    let collateral = insufficient_collateral(); // High yield at 85%

    let repo = Repo::term(
        "INSUFFICIENT",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    // Coverage ratio for the quoted collateral at the contractual 2% haircut.
    approx_eq(
        coverage(&repo, &context).unwrap(),
        0.833,
        1e-12,
        "collateral coverage",
    );
}

#[test]
fn test_overcollateralized() {
    let context = create_standard_market_context();

    // Use special bond at 105% price
    let collateral = CollateralSpec::new("SPECIAL_BOND", 1_000_000.0, "SPECIAL_BOND_PRICE");

    let repo = Repo::term(
        "OVERCOLLATERALIZED",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    // Coverage ratio for the quoted collateral at the contractual 2% haircut.
    approx_eq(
        coverage(&repo, &context).unwrap(),
        1.029,
        1e-12,
        "collateral coverage",
    );
}

#[test]
fn test_special_collateral_rate_adjustment_negative() {
    let collateral = special_collateral(-25.0); // 25bp lower

    let repo = Repo::term(
        "SPECIAL_NEGATIVE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05, // Base 5%
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let effective_rate = repo.effective_rate().expect("effective rate");

    // 5% - 25bp = 4.75%
    approx_eq(effective_rate, 0.0475, 1e-9, "effective_rate");
}

#[test]
fn test_special_collateral_rate_adjustment_positive() {
    let collateral = special_collateral(10.0); // 10bp higher

    let repo = Repo::term(
        "SPECIAL_POSITIVE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05, // Base 5%
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let effective_rate = repo.effective_rate().expect("effective rate");

    // 5% + 10bp = 5.10%
    approx_eq(effective_rate, 0.0510, 1e-9, "effective_rate");
}

#[test]
fn test_general_collateral_effective_rate() {
    let collateral = treasury_collateral(); // General collateral

    let repo = Repo::term(
        "GENERAL",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let effective_rate = repo.effective_rate().expect("effective rate");

    // No adjustment for general collateral
    approx_eq(effective_rate, 0.05, 1e-9, "effective_rate");
}

#[test]
fn test_collateral_currency_safety() {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    // Mix EUR and USD
    let context = create_standard_market_context().insert_price(
        "EUR_BOND_PRICE",
        MarketScalar::price(Money::new(1.0, Currency::EUR).expect("valid money fixture")),
    );

    let eur_collateral = CollateralSpec::new("EUR_BOND", 1_000_000.0, "EUR_BOND_PRICE");

    let repo = Repo::term(
        "CURRENCY_MIX",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"), // USD cash
        eur_collateral,                                                       // EUR collateral
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let err = coverage(&repo, &context).expect_err("EUR collateral needs an FX matrix");
    assert!(err.to_string().contains("FxMatrix is required"), "{err}");
    let provider = finstack_quant_core::money::fx::SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .unwrap();
    let context = context.insert_fx(finstack_quant_core::money::fx::FxMatrix::new(
        std::sync::Arc::new(provider),
        None,
    ));
    approx_eq(
        coverage(&repo, &context).unwrap(),
        1.078,
        1e-12,
        "EUR collateral, USD cash",
    );
}
