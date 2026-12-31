//! CDS Index edge cases and error handling tests.
//!
//! Tests cover:
//! - Matured positions
//! - Zero notional
//! - Invalid weight configurations
//! - Missing market data
//! - Extreme parameter values
//! - Recovery rate bounds
//! - Date ordering validation

use super::test_utils::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexSettlement;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexConstituent, CdsIndexParams,
};
use time::macros::date;

const TEST_NOTIONAL: f64 = 10_000_000.0;
const TEST_RECOVERY: f64 = 0.40;

#[test]
fn test_zero_notional() {
    // Edge Case: Zero notional is rejected as invalid trade state.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let build_err = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-ZERO"),
            notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect_err("zero notional must fail construction");
    assert!(
        build_err
            .to_string()
            .contains("notional must be finite and positive")
    );

    let mut idx = standard_single_curve_index("CDX-ZERO", start, end, TEST_NOTIONAL);
    idx.notional = Money::new(0.0, Currency::USD).expect("valid money fixture");
    let ctx = standard_market_context(as_of);

    let err = idx.value(&ctx, as_of).expect_err("zero notional must fail");
    assert!(
        err.to_string()
            .contains("notional must be finite and positive")
    );
}

#[test]
fn test_matured_position() {
    // Edge Case: Pricing after maturity
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = date!(2031 - 01 - 01); // After maturity

    let mut idx = standard_single_curve_index("CDX-MATURED", start, end, 10_000_000.0);
    idx.settlement = Some(no_events_at(as_of));
    let ctx = standard_market_context(as_of);

    let npv = idx.value(&ctx, as_of).expect("fully settled index");
    assert_eq!(npv, Money::zero(Currency::USD));
}

#[test]
fn test_at_maturity_with_an_unpaid_rolled_coupon() {
    let start = date!(2025 - 01 - 01);
    // New Year's Day is a scheduled termination date. Its final coupon
    // follows to the next business day and remains payable at termination.
    let end = date!(2030 - 01 - 01);
    let mut idx = standard_single_curve_index("CDX-AT-MAT", start, end, 10_000_000.0);
    idx.settlement = Some(no_events_at(end));
    let ctx = standard_market_context(end);

    let principal = idx
        .pv_protection_leg(&ctx, end)
        .expect("expired protection");
    assert_eq!(principal.amount(), 0.0);
    let premium = idx.pv_premium_leg(&ctx, end).expect("pending final coupon");
    assert!(premium.amount() > 0.0);
    let npv = idx.value(&ctx, end).expect("rolled final coupon");
    assert_eq!(npv.amount(), -premium.amount());
    let payment = end.next_day().expect("payment date");
    idx.settlement = Some(no_events_at(payment));
    assert_eq!(idx.value(&ctx, payment).expect("settled").amount(), 0.0);
}

#[test]
fn test_very_short_maturity() {
    // Edge Case: Very short maturity (1 day)
    let start = date!(2025 - 01 - 01);
    let end = date!(2025 - 01 - 02); // 1 day
    let as_of = start;

    let idx = standard_single_curve_index("CDX-1D", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx.value(&ctx, as_of);
    assert!(result.is_ok());
}

#[test]
fn test_very_long_maturity() {
    // Edge Case: Very long maturity (30Y)
    let start = date!(2025 - 01 - 01);
    let end = date!(2055 - 01 - 01); // 30Y
    let as_of = start;

    let idx = standard_single_curve_index("CDX-30Y", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx.value(&ctx, as_of);
    assert!(result.is_ok());
}

#[test]
fn test_missing_discount_curve() {
    // Edge Case: Missing discount curve in market context
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-MISSING", start, end, 10_000_000.0);
    let ctx = MarketContext::new(); // Empty context

    let result = idx.value(&ctx, as_of);
    assert!(result.is_err(), "Should error with missing discount curve");
}

#[test]
fn test_missing_hazard_curve() {
    // Edge Case: Missing hazard curve in market context
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-NO-HZ", start, end, 10_000_000.0);

    // Context with only discount curve
    let disc = flat_discount_curve("USD-OIS", as_of, 0.03);
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let result = idx.value(&ctx, as_of);
    assert!(result.is_err(), "Should error with missing hazard curve");
}

#[test]
fn test_constituents_weights_dont_sum_to_one() {
    // Edge Case: Constituent weights that don't sum to 1.0 should error during pricing
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let constituents = vec![
        CdsIndexConstituent::active(CreditParams::new("N1", 0.40, "HZ1"), 0.3),
        CdsIndexConstituent::active(CreditParams::new("N2", 0.40, "HZ2"), 0.3),
        CdsIndexConstituent::active(CreditParams::new("N3", 0.40, "HZ3"), 0.3),
        // Sum = 0.9, not 1.0
    ];

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-BAD-WEIGHTS"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(constituents);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = multi_constituent_market_context(as_of, 3);
    let result = idx.value(&ctx, as_of);

    // Should error or handle gracefully
    assert!(result.is_err(), "Bad weights should error during pricing");
}

#[test]
fn test_negative_weights() {
    // Edge Case: Negative weights should error
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let constituents = vec![
        CdsIndexConstituent::active(CreditParams::new("N1", 0.40, "HZ1"), -0.5),
        CdsIndexConstituent::active(CreditParams::new("N2", 0.40, "HZ2"), 1.5),
    ];

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-NEG-WEIGHTS"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(constituents);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = multi_constituent_market_context(as_of, 2);
    let result = idx.value(&ctx, as_of);

    assert!(result.is_err(), "Negative weights should error");
}

#[test]
fn test_recovery_rate_zero() {
    // Edge Case: Zero recovery rate (100% LGD)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-ZERO-REC"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: 0.0,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters");
    idx.settlement = Some(no_events_at(as_of));

    // The hazard curve's bootstrap recovery must agree with the index trade
    // recovery (ISDA "same R in both legs"); build HZ-INDEX at 0.0 to match.
    let ctx = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", as_of, 0.03))
        .expect("insert market curve")
        .insert(flat_hazard_curve(
            "HZ-INDEX",
            as_of,
            0.0,
            STANDARD_HAZARD_RATE,
        ))
        .expect("insert market curve");
    let result = idx.value(&ctx, as_of);

    assert!(result.is_ok(), "Zero recovery should be valid");
}

#[test]
fn test_recovery_rate_one() {
    // Edge Case: 100% recovery rate (zero LGD) is outside the valid [0.0, 1.0) domain.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let build_err = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-FULL-REC"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: 1.0,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect_err("recovery rate 1.0 must fail construction");
    assert!(
        build_err.to_string().contains("Recovery rate")
            || build_err.to_string().contains("[0.0, 1.0)"),
        "unexpected error: {build_err}"
    );

    let mut idx = standard_single_curve_index("CDX-FULL-REC", start, end, TEST_NOTIONAL);
    idx.protection_leg.recovery_rate = 1.0;
    let ctx = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", as_of, 0.03))
        .expect("insert market curve")
        .insert(flat_hazard_curve(
            "HZ-INDEX",
            as_of,
            0.4,
            STANDARD_HAZARD_RATE,
        ))
        .expect("insert market curve");
    let result = idx.value(&ctx, as_of);

    assert!(result.is_err(), "Full recovery should be rejected");
}

#[test]
fn test_index_factor_zero() {
    // Edge Case: Index factor of 0 (all constituents defaulted)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-ZERO-FACTOR"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(0.0);
    idx.settlement = Some(CdsIndexSettlement {
        as_of,
        events: vec![],
        earned: vec![],
    });

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    // Should handle gracefully
    // Note: Zero index factor doesn't necessarily produce zero NPV due to
    // fixed coupon payments and protection leg interactions
    assert!(
        result.is_ok(),
        "Zero index factor should price without error"
    );
}

#[test]
fn test_index_factor_greater_than_one() {
    // Edge Case: Index factor > 1.0 (invalid but should handle)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-BIG-FACTOR"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(1.5);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    let err = result.expect_err("index factor above one must fail");
    assert!(err.to_string().contains("index_factor"));
}

#[test]
fn test_par_spread_rejects_invalid_index_factor() {
    // Regression (2026-07 credit-derivatives audit Mi1): the SingleCurve
    // par-spread path must enforce the same top-level trade invariants
    // (`index.validate()`) as npv/leg-PV/CS01/RPV01. Previously it built the
    // synthetic CDS directly, so an invalid index_factor > 1 silently priced.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-PAR-BAD-FACTOR"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(1.5);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = standard_market_context(as_of);
    let err = idx
        .par_spread(&ctx, as_of)
        .expect_err("par spread on index_factor > 1 must fail validation");
    assert!(
        err.to_string().contains("index_factor"),
        "error should name index_factor, got: {err}"
    );
}

#[test]
fn test_empty_constituents_list() {
    // Edge Case: Empty constituents list reverts to single-curve
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-EMPTY"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(vec![]);

    // Should be single-curve mode
    assert!(idx.constituents.is_empty());
}

#[test]
fn test_missing_constituent_hazard_curve() {
    // Edge Case: Constituent references non-existent hazard curve
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let constituents = vec![CdsIndexConstituent::active(
        CreditParams::new("N1", 0.40, "MISSING-CURVE"),
        1.0,
    )];

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-MISSING-CONST"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(constituents);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    assert!(
        result.is_err(),
        "Should error with missing constituent curve"
    );
}

#[test]
fn test_upfront_payment_larger_than_npv() {
    // Edge Case: Large upfront payment
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = standard_single_curve_index("CDX-BIG-UPFRONT", start, end, 10_000_000.0);
    idx.upfront = Some((
        as_of,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
    ));

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    assert!(result.is_ok(), "Large upfront should be handled");
}

#[test]
fn test_negative_upfront_payment() {
    // Edge Case: Negative upfront (payment from protection buyer)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let mut idx = standard_single_curve_index("CDX-NEG-UPFRONT", start, end, 10_000_000.0);
    idx.upfront = Some((
        as_of,
        Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
    ));

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    assert!(result.is_ok(), "Negative upfront should be handled");
}

#[test]
fn test_extremely_high_hazard_rate() {
    // Edge Case: Very high hazard rate (near certain default)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-HIGH-HZ", start, end, 10_000_000.0);

    // Create context with very high hazard rate
    let disc = flat_discount_curve("USD-OIS", as_of, 0.03);
    let hz = flat_hazard_curve("HZ-INDEX", as_of, 0.40, 0.50); // 50% hazard rate
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve");

    let result = idx.value(&ctx, as_of);
    assert!(result.is_ok(), "High hazard rate should be handled");
}

#[test]
fn test_zero_hazard_rate() {
    // Edge Case: Zero hazard rate (no default risk)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-ZERO-HZ", start, end, 10_000_000.0);

    // Create context with zero hazard rate
    let disc = flat_discount_curve("USD-OIS", as_of, 0.03);
    let hz = flat_hazard_curve("HZ-INDEX", as_of, 0.40, 0.0); // Zero hazard
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve");

    let result = idx.value(&ctx, as_of);
    assert!(result.is_ok(), "Zero hazard rate should be handled");
}
