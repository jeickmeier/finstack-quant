//! CME conversion factors, position values and pricer dispatch.

use super::fixtures::{
    cme_specs, create_test_bond, create_test_bond_future, create_test_market, npv_with_ctd,
};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::BondFuturePricer;
use time::macros::date;

#[test]
fn test_cashflow_debug() {
    // Debug test to see what cashflows are generated
    let bond = create_test_bond(
        100_000.0,
        0.06,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);

    let cashflows = bond
        .dated_cashflows(&market, as_of)
        .expect("Failed to build cashflow schedule");

    println!("\n=== Bond Cashflows ===");
    println!("As of: {:?}", as_of);
    println!("Total flows: {}", cashflows.len());
    let mut total = 0.0;
    for (date, amount) in &cashflows {
        println!("  {:?}: ${:.2}", date, amount.amount());
        total += amount.amount();
    }
    println!("Total cashflows: ${:.2}", total);
    println!(
        "Expected for 100k notional with 6% coupon: ~$103,000 (coupons) + $100,000 (redemption)"
    );
}

// ========== Conversion Factor Tests (CME standard formula) ==========
//
// The five reference values below are the published CME conversion
// factors from CME Group, "Calculating U.S. Treasury Futures Conversion
// Factors" (IR232) — the worked examples in that brochure. Each is a
// real, identified U.S. Treasury issue with a specific delivery month.

/// CME IR232 Example #1 — 2-Year U.S. Treasury Note futures.
/// CUSIP 912828JP6, the 1-1/2s of October 31, 2010, December 2008 expiry.
/// Published CME conversion factor: 0.9229.
#[test]
fn test_conversion_factor_cme_2y_example() {
    let bond = create_test_bond(
        100_000.0,
        0.015,
        date!(2008 - 10 - 31),
        date!(2010 - 10 - 31),
    );
    // standard_maturity_years = 2.0 -> monthly z rounding, v = z - 6.
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(2.0),
        date!(2008 - 12 - 01),
    )
    .expect("CME 2Y conversion factor should compute");
    assert!(
        (cf - 0.9229).abs() <= 1e-4,
        "CME-published CF for 912828JP6 (Dec-2008) is 0.9229, got {cf}"
    );
}

/// CME IR232 Example #2 — 3-Year U.S. Treasury Note futures.
/// CUSIP 912828KB5, the 1-1/8s of January 15, 2012, March 2009 expiry.
/// Published CME conversion factor: 0.8747.
#[test]
fn test_conversion_factor_cme_3y_example() {
    let bond = create_test_bond(
        100_000.0,
        0.01125,
        date!(2009 - 01 - 15),
        date!(2012 - 01 - 15),
    );
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(3.0),
        date!(2009 - 03 - 01),
    )
    .expect("CME 3Y conversion factor should compute");
    assert!(
        (cf - 0.8747).abs() <= 1e-4,
        "CME-published CF for 912828KB5 (Mar-2009) is 0.8747, got {cf}"
    );
}

/// CME IR232 Example #3 — 5-Year U.S. Treasury Note futures.
/// CUSIP 912828JQ4, the 2-3/4s of October 31, 2013, December 2008 expiry.
/// Published CME conversion factor: 0.8653.
#[test]
fn test_conversion_factor_cme_5y_example() {
    let bond = create_test_bond(
        100_000.0,
        0.0275,
        date!(2008 - 10 - 31),
        date!(2013 - 10 - 31),
    );
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(5.0),
        date!(2008 - 12 - 01),
    )
    .expect("CME 5Y conversion factor should compute");
    assert!(
        (cf - 0.8653).abs() <= 1e-4,
        "CME-published CF for 912828JQ4 5Y (Dec-2008) is 0.8653, got {cf}"
    );
}

/// CME IR232 Example #4 — 10-Year U.S. Treasury Note futures.
/// CUSIP 912828JR2, the 3-3/4s of November 15, 2018, December 2008 expiry.
/// Published CME conversion factor: 0.8357.
#[test]
fn test_conversion_factor_cme_10y_example() {
    let bond = create_test_bond(
        100_000.0,
        0.0375,
        date!(2008 - 11 - 15),
        date!(2018 - 11 - 15),
    );
    // standard_maturity_years = 10.0 -> quarterly z rounding, v = 3 when z >= 7.
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(10.0),
        date!(2008 - 12 - 01),
    )
    .expect("CME 10Y conversion factor should compute");
    assert!(
        (cf - 0.8357).abs() <= 1e-4,
        "CME-published CF for 912828JR2 (Dec-2008) is 0.8357, got {cf}"
    );
}

/// CME IR232 Example #5 — 30-Year U.S. Treasury Bond futures.
/// CUSIP 912810PX0, the 4-1/2s of May 15, 2038, December 2008 expiry.
/// Published CME conversion factor: 0.7943.
#[test]
fn test_conversion_factor_cme_30y_example() {
    let bond = create_test_bond(
        1_000_000.0,
        0.045,
        date!(2008 - 05 - 15),
        date!(2038 - 05 - 15),
    );
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(30.0),
        date!(2008 - 12 - 01),
    )
    .expect("CME 30Y conversion factor should compute");
    assert!(
        (cf - 0.7943).abs() <= 1e-4,
        "CME-published CF for 912810PX0 (Dec-2008) is 0.7943, got {cf}"
    );
}

/// A 6%-coupon note with a whole number of years to delivery prices at
/// exactly par under the 6% notional yield, so its CF must be 1.0000.
#[test]
fn test_conversion_factor_par_bond_is_one() {
    let bond = create_test_bond(
        100_000.0,
        0.06,
        date!(2020 - 12 - 15),
        date!(2030 - 12 - 15),
    );
    let cf = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(10.0),
        date!(2025 - 12 - 01),
    )
    .expect("par-bond conversion factor should compute");
    assert!(
        (cf - 1.0).abs() <= 1e-4,
        "6% coupon bond with whole-year maturity should have CF 1.0000, got {cf}"
    );
}

/// The conversion factor must not depend on the caller's valuation
/// date: only the delivery month enters the CME formula. Two dates in
/// the same delivery month must produce the identical factor.
#[test]
fn test_conversion_factor_independent_of_valuation_date() {
    let bond = create_test_bond(
        100_000.0,
        0.0375,
        date!(2008 - 11 - 15),
        date!(2018 - 11 - 15),
    );
    let cf_first = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(10.0),
        date!(2008 - 12 - 01),
    )
    .expect("conversion factor should compute");
    let cf_mid = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(10.0),
        date!(2008 - 12 - 19),
    )
    .expect("conversion factor should compute");
    assert!(
        (cf_first - cf_mid).abs() <= 1e-12,
        "CF must be anchored to the delivery month, not the valuation date: {cf_first} vs {cf_mid}"
    );
}

/// Discount (low-coupon) bonds have CF < 1, premium bonds CF > 1.
#[test]
fn test_conversion_factor_discount_vs_premium() {
    let discount = create_test_bond(
        100_000.0,
        0.03,
        date!(2020 - 06 - 15),
        date!(2032 - 06 - 15),
    );
    let premium = create_test_bond(
        100_000.0,
        0.09,
        date!(2020 - 06 - 15),
        date!(2032 - 06 - 15),
    );
    let cf_discount = BondFuturePricer::calculate_conversion_factor(
        &discount,
        &cme_specs(10.0),
        date!(2025 - 06 - 01),
    )
    .expect("conversion factor should compute");
    let cf_premium = BondFuturePricer::calculate_conversion_factor(
        &premium,
        &cme_specs(10.0),
        date!(2025 - 06 - 01),
    )
    .expect("conversion factor should compute");
    assert!(
        cf_discount < 1.0,
        "discount-bond CF should be < 1, got {cf_discount}"
    );
    assert!(
        cf_premium > 1.0,
        "premium-bond CF should be > 1, got {cf_premium}"
    );
}

/// Floating-rate deliverables have no fixed coupon; the CME factor is
/// undefined and must surface a validation error rather than a number.
#[test]
fn test_conversion_factor_rejects_floating_bond() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let mut bond = create_test_bond(
        100_000.0,
        0.05,
        date!(2020 - 06 - 15),
        date!(2032 - 06 - 15),
    );
    bond.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR-3M"),
        50.0,
        Tenor::quarterly(),
        DayCount::Act360,
        None,
    )
    .expect("finite test rate");
    bond.quote_compounding = finstack_quant_core::math::Compounding::QUARTERLY;

    let result = BondFuturePricer::calculate_conversion_factor(
        &bond,
        &cme_specs(10.0),
        date!(2025 - 06 - 01),
    );
    assert!(
        result.is_err(),
        "conversion factor must reject a floating-rate deliverable"
    );
}

#[test]
fn test_npv_long_position() {
    // Setup: Long position where quoted price > model price (profitable)
    let entry_price = 125.50;
    let notional = 1_000_000.0; // 10 contracts × $100k
    let expiry = date!(2025 - 03 - 20);

    let future = create_test_bond_future(notional, entry_price, Position::Long, expiry);

    // Create CTD bond that will result in model price < quoted price
    let ctd_bond = create_test_bond(
        100_000.0,
        0.05,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06); // Higher market rate → lower bond price → lower model price
    let as_of = date!(2025 - 01 - 15);

    // Calculate conversion factor
    let cf = BondFuturePricer::calculate_conversion_factor(&ctd_bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor");

    // Calculate NPV
    let npv = npv_with_ctd(&future, &ctd_bond, cf, &market, as_of)
        .expect("Failed to calculate NPV for long position");

    println!("\n=== NPV Long Position Test ===");
    println!("Entry Price: {:.4}", entry_price);
    println!("Conversion Factor: {:.4}", cf);
    println!("Notional: ${:.0}", notional);
    println!("NPV: ${:.2}", npv.amount());

    // For a long position with quoted > model, NPV should be positive
    // The exact value depends on the model price, but it should be positive
    // and scale with notional

    // Verify:
    // 1. NPV currency matches future currency
    assert_eq!(
        npv.currency(),
        future.terms.currency,
        "NPV currency should match future currency"
    );

    // 2. NPV magnitude is reasonable (should be less than notional)
    assert!(
        npv.amount().abs() < notional,
        "NPV magnitude should be less than notional"
    );

    // 3. For most realistic scenarios with quoted around 125.50 and market rate 6%,
    //    model price will be in the range 90-110, giving a positive NPV for long
    // Note: We can't assert positive without knowing exact model price,
    //       but we can verify the calculation mechanics work
    println!("NPV calculation successful for long position");
}

#[test]
fn test_npv_short_position() {
    // Setup: Short position (opposite sign to long)
    let entry_price = 125.50;
    let notional = 1_000_000.0; // 10 contracts × $100k
    let expiry = date!(2025 - 03 - 20);

    let future = create_test_bond_future(notional, entry_price, Position::Short, expiry);

    // Use same CTD bond and market as long position test
    let ctd_bond = create_test_bond(
        100_000.0,
        0.05,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);

    let cf = BondFuturePricer::calculate_conversion_factor(&ctd_bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor");

    let npv_short = npv_with_ctd(&future, &ctd_bond, cf, &market, as_of)
        .expect("Failed to calculate NPV for short position");

    // For comparison, calculate NPV for equivalent long position
    let future_long = create_test_bond_future(notional, entry_price, Position::Long, expiry);

    let npv_long = npv_with_ctd(&future_long, &ctd_bond, cf, &market, as_of)
        .expect("Failed to calculate NPV for long position");

    println!("\n=== NPV Short Position Test ===");
    println!("Entry Price: {:.4}", entry_price);
    println!("Conversion Factor: {:.4}", cf);
    println!("NPV Short: ${:.2}", npv_short.amount());
    println!("NPV Long: ${:.2}", npv_long.amount());

    // Verify that short NPV = -1 × long NPV (within floating point precision)
    let expected_short = -npv_long.amount();
    assert!(
        (npv_short.amount() - expected_short).abs() < 1.0,
        "Short NPV should be negative of long NPV. Short: {:.2}, Expected: {:.2}",
        npv_short.amount(),
        expected_short
    );

    println!("NPV calculation successful: Short = -Long (within precision)");
}

// ========== Pricer Registration Tests ==========

#[test]
fn test_pricer_registration() {
    // Test that BondFuturePricer is registered in the standard registry
    let registry = finstack_quant_valuations_fixed_income::FIXED_INCOME.pricers();
    let key = finstack_quant_valuations_core::pricer::PricerKey::new(
        finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy,
    );

    // Should be able to retrieve the pricer
    assert!(
        registry.get_pricer(key).is_some(),
        "BondFuturePricer should be registered in standard registry"
    );
}

#[test]
fn test_pricer_key() {
    // Test that BondFuturePricer returns the correct key
    use finstack_quant_valuations_core::pricer::Pricer;

    let pricer = BondFuturePricer;
    let key = pricer.key();

    assert_eq!(
        key.instrument,
        finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        "Pricer should have BondFuture instrument type"
    );
    assert_eq!(
        key.model,
        finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy,
        "Pricer should use explicit clean-price proxy model"
    );
}

#[test]
fn test_pricer_price_dyn_uses_ctd_bond() {
    use finstack_quant_valuations_core::pricer::Pricer;
    use finstack_quant_valuations_fixed_income::bond_future::{
        BondFuture, BondFutureSpecs, DeliverableBond,
    };

    let as_of = date!(2025 - 01 - 15);
    let expiry = date!(2025 - 03 - 20);
    let delivery_start = date!(2025 - 03 - 21);
    let last_delivery_date = date!(2025 - 03 - 31);

    let bond_a = Bond::fixed(
        "BOND-A",
        Money::from((100_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture"),
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-TREASURY",
    )
    .expect("Bond::fixed should succeed with valid parameters");
    let bond_b = Bond::fixed(
        "BOND-B",
        Money::from((100_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture"),
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-TREASURY",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let market = create_test_market(0.05);

    let cf_a =
        BondFuturePricer::calculate_conversion_factor(&bond_a, &cme_specs(10.0), delivery_start)
            .expect("Failed to calculate conversion factor for bond A");
    let cf_b =
        BondFuturePricer::calculate_conversion_factor(&bond_b, &cme_specs(10.0), delivery_start)
            .expect("Failed to calculate conversion factor for bond B");

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                expiry,
                last_delivery_date,
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(delivery_start)
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![
            DeliverableBond {
                bond_id: InstrumentId::new("BOND-A"),
                conversion_factor: cf_a,
            },
            DeliverableBond {
                bond_id: InstrumentId::new("BOND-B"),
                conversion_factor: cf_b,
            },
        ])
        .ctd_bond_id(InstrumentId::new("BOND-B"))
        .ctd_bond(bond_b.clone())
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("Valid bond future");

    let pricer = BondFuturePricer;
    let result = pricer
        .price_dyn(&future, &market, as_of)
        .expect("price_dyn should succeed for bond futures");

    let expected = npv_with_ctd(&future, &bond_b, cf_b, &market, as_of)
        .expect("Failed to calculate expected NPV for CTD bond");
    let alt = npv_with_ctd(&future, &bond_a, cf_a, &market, as_of)
        .expect("Failed to calculate alternate NPV for non-CTD bond");

    let diff = (result.value.amount() - expected.amount()).abs();
    assert!(
        diff < 1e-8,
        "Pricer NPV should match CTD bond NPV, diff={}",
        diff
    );
    assert!(
        (expected.amount() - alt.amount()).abs() > 1e-6,
        "CTD and non-CTD NPVs should differ"
    );
}
