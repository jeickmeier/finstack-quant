//! Tests for repo pricing, interest calculations, and present value.

use super::fixtures::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::repo::Repo;
use rust_decimal::Decimal;

#[test]
fn test_interest_calculation_act360() {
    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("INTEREST_360".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15)) // 90 days
        .haircut(0.02)
        .day_count(DayCount::Act360)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let interest = repo.interest_amount().unwrap();

    // 1,000,000 * 0.05 * (90/360) = 12,500
    let expected = 12_500.0;
    assert_money_approx_eq(
        interest,
        Money::new(expected, Currency::USD).expect("valid money fixture"),
        0.01,
        "repo interest",
    );
}

#[test]
fn test_interest_calculation_act365() {
    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("INTEREST_365".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.02)
        .day_count(DayCount::Act365F)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let interest = repo.interest_amount().unwrap();

    // Act/365F: 90/365 * 0.05 * 1,000,000
    let expected = 12_328.767_123_287_671;
    assert_money_approx_eq(
        interest,
        Money::new(expected, Currency::USD).expect("valid money fixture"),
        0.01,
        "repo interest",
    );
}

#[test]
fn test_daycount_360_vs_365_difference() {
    let collateral1 = treasury_collateral();
    let collateral2 = treasury_collateral();

    let repo_360 = Repo::builder()
        .id("DC360".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral1)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.02)
        .day_count(DayCount::Act360)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let repo_365 = Repo::builder()
        .id("DC365".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral2)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.02)
        .day_count(DayCount::Act365F)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-OIS".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let interest_360 = repo_360.interest_amount().unwrap();
    let interest_365 = repo_365.interest_amount().unwrap();

    // Act/360 should yield higher interest than Act/365 for same period
    assert!(
        interest_360.amount() > interest_365.amount(),
        "Act/360 should give higher interest than Act/365"
    );
}

#[test]
fn test_zero_rate_interest() {
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "ZERO_RATE".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.0,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let interest = repo.interest_amount().unwrap();

    assert_money_approx_eq(
        interest,
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        0.01,
        "zero-rate repo interest",
    );
}

#[test]
fn test_high_rate_interest() {
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
    id: "HIGH_RATE".into(),
    cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
    collateral,
    repo_rate: 0.25,
    start_date: // 25% annual rate
        date(2025, 1, 15),
    maturity: date(2025, 4, 15),
    haircut: 0.02,
    day_count: finstack_quant_core::dates::DayCount::Act360,
    business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
    calendar_id: "usny".into(),
    discount_curve_id: "USD-OIS".into(),
})
    .expect("Repo construction should succeed");

    let interest = repo.interest_amount().unwrap();

    // 90 ACT/360 days at 25% simple on USD 1m.
    assert_eq!(interest.amount(), 62_500.0);
}

#[test]
fn test_total_repayment() {
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "REPAYMENT".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let total = repo.total_repayment().unwrap();
    let interest = repo.interest_amount().unwrap();
    // 90 ACT/360 days at 5% simple, on USD 1m.
    assert_eq!(interest.amount(), 12_500.0);
    let expected_total = Money::from((1_012_500_i64, Currency::USD));

    assert_money_approx_eq(total, expected_total, 0.01, "repo total repayment");
    assert!(
        total.amount() > 1_000_000.0,
        "Total should include interest"
    );
}

#[test]
fn test_pv_before_start() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "PV_BEFORE_START".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let valuation_date = date(2025, 1, 10); // Before start
    let pv = repo.value(&context, valuation_date).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    // Linear ACT/365F discount factors rebased at January 10.
    assert!((pv.amount() - (-6.857_769_853_243_725)).abs() < 1e-7);
}

#[test]
fn test_pv_at_start() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "PV_AT_START".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let pv = repo.value(&context, date(2025, 1, 15)).unwrap();

    // Linear ACT/365F discounting at January 15, excluding same-day funding per Rec 15 cl. 4.
    assert!((pv.amount() - 999_993.137_524_018_7).abs() < 1e-7);
}

#[test]
fn test_pv_mid_term() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "PV_MID".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let mid_date = date(2025, 3, 1); // Mid-term
    let pv = repo.value(&context, mid_date).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    // Only repayment remains. Linear ACT/365F discounting at March 1.
    assert!((pv.amount() - 1_006_207.706_117_939_6).abs() < 1e-7);
}

#[test]
fn test_pv_at_maturity() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "PV_AT_MAT".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let pv = repo.value(&context, date(2025, 4, 15)).unwrap();

    // The payment has settled on the adjusted maturity date.
    assert_eq!(pv.currency(), Currency::USD);
    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn test_pv_with_flat_curve() {
    let flat_curve = create_flat_discount_curve();
    let context = create_standard_market_context()
        .insert(flat_curve)
        .expect("insert market curve");

    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("FLAT_CURVE".into())
        .cash_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .collateral(collateral)
        .repo_rate(Decimal::try_from(0.05).expect("valid decimal"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .haircut(0.02)
        .day_count(DayCount::Act360)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(Some("target2".into()))
        .discount_curve_id("USD-FLAT".into())
        .attributes(Attributes::default())
        .build()
        .unwrap();

    let pv = repo.value(&context, date(2025, 1, 10)).unwrap();

    // Zero discounting leaves only the 90-day ACT/360 interest.
    assert_eq!(pv.amount(), 12_500.0);
    assert_eq!(repo.interest_amount().unwrap().amount(), 12_500.0);
}

#[test]
fn test_pv_currency_matches_cash_currency() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    // EUR repo
    let eur_repo = Repo::builder()
        .id("EXPLICIT-EUR".into())
        .cash_amount(Money::new(1_000_000.0, Currency::EUR).expect("cash"))
        .collateral(collateral)
        .repo_rate(rust_decimal::Decimal::try_from(0.035).expect("rate"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .calendar_id_opt(Some("target2".into()))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .haircut(0.02)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("explicit repo terms");

    let pv = eur_repo.value(&context, date(2025, 1, 10)).unwrap();

    assert_eq!(pv.currency(), Currency::EUR);
}

#[test]
fn test_special_collateral_uses_contractual_repo_rate_without_overlay() {
    let context = create_standard_market_context();

    let general_collateral = treasury_collateral();
    let special_collateral = special_collateral();

    let repo_general = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "GENERAL".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral: general_collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let repo_special = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "SPECIAL".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral: special_collateral,
        // Special basis already resolved into final contractual rate (Rec 15 Cl. 1)
        repo_rate: 0.045,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let interest_general = repo_general.interest_amount().unwrap();
    let interest_special = repo_special.interest_amount().unwrap();

    assert!(
        interest_special.amount() < interest_general.amount(),
        "Lower contractual repo rate should yield lower interest"
    );

    // This should affect PV as well
    let pv_general = repo_general.value(&context, date(2025, 1, 10)).unwrap();
    let pv_special = repo_special.value(&context, date(2025, 1, 10)).unwrap();

    assert!(
        pv_special.amount() < pv_general.amount(),
        "Special collateral repo should have lower PV"
    );
}

#[test]
fn test_overnight_repo_minimal_interest() {
    let collateral = treasury_collateral();

    let repo = Repo::overnight(finstack_quant_valuations_rates::repo::OvernightRepoParams {
        id: "OVERNIGHT".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .unwrap();

    let interest = repo.interest_amount().unwrap();

    // Overnight ACT/360 at 5% on USD 1m.
    assert!((interest.amount() - 138.888_888_888_888_89).abs() < 1e-9);
}

#[test]
fn test_long_term_repo_interest() {
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "LONG_TERM".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 1),
        maturity: date(2026, 1, 1),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: (
            // 1 year (365 days)
            "USD-OIS"
        )
        .into(),
    })
    .expect("Repo construction should succeed");

    let interest = repo.interest_amount().unwrap();

    // With Act/360: 365/360 = 1.0139 year fraction
    // Expected: 1M * 5% * (365/360) = $50,694.44
    let expected = 50_694.444_444_444_445;
    assert_money_approx_eq(
        interest,
        Money::new(expected, Currency::USD).expect("valid money fixture"),
        0.01,
        "repo interest",
    );
}
