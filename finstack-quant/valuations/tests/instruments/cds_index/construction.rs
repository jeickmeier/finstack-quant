//! CDS Index construction and builder tests.
//!
//! Tests cover:
//! - Standard constructors with different parameters
//! - Builder methods for constituents
//! - Weight validation and normalization
//! - Index factor configuration
//! - Pricing mode switching
//! - Trait implementations

use super::test_utils::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexConstituent, CdsIndexParams, IndexPricing,
};
use time::macros::date;

const TEST_NOTIONAL: f64 = 10_000_000.0;
const TEST_RECOVERY: f64 = 0.40;

#[test]
fn test_construction_single_curve_default() {
    // Test: Default construction creates single-curve index
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-TEST", start, end, 10_000_000.0);

    assert_eq!(idx.id(), "CDX-TEST");
    assert_eq!(idx.index_name, "CDX.NA.IG");
    assert_eq!(idx.series, 42);
    assert_eq!(idx.version, 1);
    assert_eq!(idx.notional.amount(), 10_000_000.0);
    assert_eq!(idx.notional.currency(), Currency::USD);
    assert_eq!(idx.index_factor, 1.0);
    assert_eq!(idx.pricing, IndexPricing::SingleCurve);
    assert!(idx.constituents.is_empty());
}

#[test]
fn test_construction_with_index_factor() {
    // Test: Index factor is properly set
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let factor = 0.95; // 95% surviving notional

    let idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-FACTOR"),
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
    .with_index_factor(factor);

    assert_eq!(idx.index_factor, factor);
}

#[test]
fn test_construction_with_constituents() {
    // Test: Construction with constituents switches to Constituents mode
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_constituents_index("CDX-CONST", start, end, 10_000_000.0, 5);

    assert_eq!(idx.pricing, IndexPricing::Constituents);
    assert_eq!(idx.constituents.len(), 5);

    idx.validate_for_pricing().expect("unit total weight");
    assert!(idx.constituents.iter().all(|name| name.weight == 0.20));
}

#[test]
fn test_builder_with_explicit_weights() {
    // Test: Builder accepts explicit weights
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-EXPLICIT", start, end, 10_000_000.0);

    let constituents = vec![
        CdsIndexConstituent {
            credit: CreditParams::new("N1", 0.40, "HZ1"),
            weight: 0.5,
            defaulted: false,
        },
        CdsIndexConstituent {
            credit: CreditParams::new("N2", 0.40, "HZ2"),
            weight: 0.3,
            defaulted: false,
        },
        CdsIndexConstituent {
            credit: CreditParams::new("N3", 0.40, "HZ3"),
            weight: 0.2,
            defaulted: false,
        },
    ];

    let idx = idx.with_constituents(constituents);

    assert_eq!(idx.constituents.len(), 3);
    assert_eq!(idx.constituents[0].weight, 0.5);
    assert_eq!(idx.constituents[1].weight, 0.3);
    assert_eq!(idx.constituents[2].weight, 0.2);
}

#[test]
fn test_builder_empty_constituents_reverts_to_single_curve() {
    // Test: Empty constituents list reverts to single-curve mode
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_constituents_index("CDX-REVERT", start, end, 10_000_000.0, 5);
    assert_eq!(idx.pricing, IndexPricing::Constituents);

    let idx = idx.with_constituents(vec![]);

    assert_eq!(idx.pricing, IndexPricing::SingleCurve);
    assert!(idx.constituents.is_empty());
}

#[test]
fn test_weight_sum_validation() {
    // Test: Weights must sum to approximately 1.0
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    // Create index with weights summing to ~1.0
    let constituents = vec![
        CdsIndexConstituent::active(CreditParams::new("N1", 0.40, "HZ1"), 0.34),
        CdsIndexConstituent::active(CreditParams::new("N2", 0.40, "HZ2"), 0.33),
        CdsIndexConstituent::active(CreditParams::new("N3", 0.40, "HZ3"), 0.33),
    ];

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-WEIGHTS"),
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

    idx.validate_for_pricing()
        .expect("valid constituent weights");
    assert_eq!(idx.constituents.len(), 3);
    assert_eq!(idx.constituents[0].weight, 0.34);
    assert_eq!(idx.constituents[1].weight, 0.33);
    assert_eq!(idx.constituents[2].weight, 0.33);

    // Identical names. Independent 12-point quadrature of the flat
    // ACT/360 coupon strip with 1.5% ACT/365F hazard, buyer USD.
    let ctx = multi_constituent_market_context(as_of, 3);
    let value = idx.value(&ctx, as_of).expect("valid constituent pricing");
    assert!((value.amount() + 49_234.146_301_66).abs() < 1e-6);
}

#[test]
fn test_cdx_na_ig_params() {
    // Test: CDX NA IG constructor
    let params = CdsIndexParams::cdx_na_ig(42, 1, 100.0);

    assert_eq!(params.index_name, "CDX.NA.IG");
    assert_eq!(params.series, 42);
    assert_eq!(params.version, 1);
    assert_eq!(params.coupon_bp, 100.0);
}

#[test]
fn test_cdx_na_hy_params() {
    // Test: CDX NA HY constructor
    let params = CdsIndexParams::cdx_na_hy(39, 2, 500.0);

    assert_eq!(params.index_name, "CDX.NA.HY");
    assert_eq!(params.series, 39);
    assert_eq!(params.version, 2);
    assert_eq!(params.coupon_bp, 500.0);
}

#[test]
fn test_itraxx_europe_params() {
    // Test: iTraxx Europe constructor
    let params = CdsIndexParams::itraxx_europe(41, 1, 25.0);

    assert_eq!(params.index_name, "iTraxx Europe");
    assert_eq!(params.series, 41);
    assert_eq!(params.version, 1);
    assert_eq!(params.coupon_bp, 25.0);
}

#[test]
fn test_to_synthetic_cds_conversion() {
    // Test: Conversion to synthetic CDS preserves key fields
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-SYNTH", start, end, 10_000_000.0);
    let cds = idx
        .to_synthetic_cds()
        .expect("valid to_synthetic_cds fixture");

    assert_eq!(cds.id, idx.id);
    assert_eq!(cds.notional, idx.notional);
    assert_eq!(cds.side, idx.side);
    assert_eq!(cds.convention, idx.convention);
    assert_eq!(cds.premium_leg.coupon_bp, idx.premium_leg.coupon_bp);
    assert_eq!(
        cds.protection_leg.recovery_rate,
        idx.protection_leg.recovery_rate
    );
}

#[test]
fn test_discount_curve_dependency() {
    // Test: discount curve dependency returns correct curve ID

    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-DISC", start, end, 10_000_000.0);

    let disc_id = idx
        .market_dependencies()
        .expect("market_dependencies")
        .curves
        .discount_curves
        .first()
        .cloned()
        .expect("CDS index should declare a discount curve");
    assert_eq!(disc_id.as_str(), "USD-OIS");
}

#[test]
fn test_attributes_default() {
    // Test: Attributes are initialized empty
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-ATTR", start, end, 10_000_000.0);

    assert!(idx.attributes.tags.is_empty());
}

#[test]
fn test_pricing_overrides_default() {
    // Test: Pricing overrides are initialized with defaults
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX-OVERRIDE", start, end, 10_000_000.0);

    assert!(idx.upfront.is_none());
}

#[test]
fn test_multiple_index_types_construction() {
    // Test: Can construct different index types
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let indices = vec![
        (
            "CDX.NA.IG",
            Currency::USD,
            CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        ),
        (
            "CDX.NA.HY",
            Currency::USD,
            CdsIndexParams::cdx_na_hy(39, 1, 500.0),
        ),
        (
            "iTraxx Europe",
            Currency::EUR,
            CdsIndexParams::itraxx_europe(41, 1, 25.0),
        ),
    ];

    for (name, currency, params) in indices {
        let idx = CdsIndex::from_preset(
            &params,
            finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
                id: format!("{}-TEST", name).into(),
                notional: Money::new(TEST_NOTIONAL, currency).expect("valid money fixture"),
                side: PayReceive::Pay,
                include_valuation_date_cashflows: false,
                start,
                end,
                recovery_rate: TEST_RECOVERY,
                discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
                credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
            },
        )
        .expect("valid test parameters");

        assert_eq!(idx.index_name, name);
    }
}
