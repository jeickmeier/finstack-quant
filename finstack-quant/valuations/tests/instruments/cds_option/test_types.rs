//! Unit tests for CdsOption type construction and basic methods.

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionSpreadModel, CdsOptionStrike,
};
use rust_decimal::Decimal;
use time::macros::date;

#[test]
fn test_cds_option_construction() {
    let _as_of = date!(2025 - 01 - 01);
    let expiry = date!(2026 - 01 - 01);
    let maturity = date!(2031 - 01 - 01);

    let option = CdsOption::builder()
        .id(InstrumentId::new("TEST-CDSOPT"))
        .strike(CdsOptionStrike::Spread(Decimal::new(1, 2))) // 0.01 = 100bp
        .option_type(OptionType::Call)
        .expiry(expiry)
        .underlying_maturity(maturity)
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .settlement(SettlementType::Cash)
        .recovery_rate(0.40)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id(CurveId::new("HZ-CORP"))
        .vol_surface_id(CurveId::new("CDS-VOL"))
        .build()
        .expect("valid CDS option");

    assert_eq!(option.id(), "TEST-CDSOPT");
    assert_eq!(option.strike.spread_decimal(), Some(Decimal::new(1, 2)));
    assert!(matches!(option.option_type, OptionType::Call));
    assert_eq!(option.expiry, expiry);
    assert_eq!(option.underlying_maturity, maturity);
    assert_eq!(option.notional.amount(), 10_000_000.0);
    assert_eq!(option.notional.currency(), Currency::USD);
    assert_eq!(option.discount_curve_id.as_str(), "USD-OIS");
    assert_eq!(option.credit_curve_id.as_str(), "HZ-CORP");
    assert_eq!(option.vol_surface_id.as_str(), "CDS-VOL");
}

#[test]
fn test_single_name_option_defaults() {
    let as_of = date!(2025 - 01 - 01);
    let option = CdsOptionBuilder::new().build(as_of);

    assert!(!option.underlying_is_index);
    assert!(option.knockout);
    assert_eq!(option.effective_spread_model(), CdsOptionSpreadModel::Dated);
    assert_eq!(option.index_factor, 1.0);
    assert_eq!(option.realized_loss, 0.0);
    assert_eq!(option.coupon_bp, None);
}

#[test]
fn test_index_option_construction() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = CdsOptionBuilder::new()
        .with_index(0.88)
        .strike_index_factor(1.0)
        .coupon_bp(100.0)
        .build(as_of);

    assert!(option.underlying_is_index);
    assert_eq!(option.index_factor, 0.88);
    assert_eq!(option.strike_index_factor, Some(1.0));
    // Standard CDX coupon = 100 bp.
    assert_eq!(option.coupon_bp, Some(Decimal::new(100, 0)));
    assert_eq!(option.spread_model, None);
    assert_eq!(
        option.effective_spread_model(),
        CdsOptionSpreadModel::CdxMarket
    );
    option.knockout = true;
    assert_eq!(option.effective_spread_model(), CdsOptionSpreadModel::Dated);
}

#[test]
fn explicit_spread_models_round_trip_and_market_requires_non_knockout_index() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = CdsOptionBuilder::new()
        .with_index(1.0)
        .strike_index_factor(1.0)
        .coupon_bp(100.0)
        .build(as_of);
    for model in [CdsOptionSpreadModel::Dated, CdsOptionSpreadModel::CdxMarket] {
        option.spread_model = Some(model);
        let json = serde_json::to_value(&option).expect("serialize option");
        let restored: CdsOption = serde_json::from_value(json).expect("read option");
        assert_eq!(restored.spread_model, Some(model));
        restored.validate_invariants().expect("valid index model");
    }
    option.knockout = true;
    let mut single_name = CdsOptionBuilder::new().build(as_of);
    single_name.spread_model = Some(CdsOptionSpreadModel::CdxMarket);
    for invalid in [option, single_name] {
        let error = invalid
            .validate_invariants()
            .expect_err("invalid CDX model");
        assert!(error.to_string().contains("cdx_market"));
    }
}

#[test]
fn test_call_option() {
    let as_of = date!(2025 - 01 - 01);
    let option = CdsOptionBuilder::new().call().build(as_of);

    assert!(matches!(option.option_type, OptionType::Call));
}

#[test]
fn test_put_option() {
    let as_of = date!(2025 - 01 - 01);
    let option = CdsOptionBuilder::new().put().build(as_of);

    assert!(matches!(option.option_type, OptionType::Put));
}

#[test]
fn test_various_strikes() {
    let as_of = date!(2025 - 01 - 01);

    for (strike_bp, expected) in [
        (25.0, Decimal::new(25, 4)),
        (50.0, Decimal::new(5, 3)),
        (100.0, Decimal::new(1, 2)),
        (200.0, Decimal::new(2, 2)),
        (500.0, Decimal::new(5, 2)),
    ] {
        let option = CdsOptionBuilder::new().strike(strike_bp).build(as_of);
        assert_eq!(option.strike.spread_decimal(), Some(expected));
    }
}

#[test]
fn test_various_maturities() {
    let as_of = date!(2025 - 01 - 01);

    for expiry_months in [3, 6, 12, 24] {
        for cds_months in [36, 60, 84, 120] {
            let option = CdsOptionBuilder::new()
                .expiry_months(expiry_months)
                .cds_maturity_months(cds_months)
                .build(as_of);

            // Verify dates are correctly set
            assert!(option.expiry > as_of);
            assert!(option.underlying_maturity > option.expiry);
        }
    }
}

#[test]
fn test_pricing_overrides() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = CdsOptionBuilder::new().implied_vol(0.45).build(as_of);

    assert_eq!(
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility,
        Some(0.45)
    );

    // Test modification
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.25);
    assert_eq!(
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility,
        Some(0.25)
    );
}

#[test]
fn test_attributes_access() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = CdsOptionBuilder::new().build(as_of);

    // Test mutable access
    option
        .attributes_mut()
        .meta
        .insert("test_key".to_string(), "test_value".to_string());

    assert_eq!(
        option.attributes().meta.get("test_key"),
        Some(&"test_value".to_string())
    );
}

#[test]
fn test_physical_settlement_prices_as_cash_equivalent_before_expiry() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let cash = CdsOptionBuilder::new().build(as_of);
    let mut physical = cash.clone();
    physical.settlement = SettlementType::Physical;

    // Pre-expiry, cash- and physical-settled European options have the same
    // cash-equivalent model NPV under the current assumptions.
    let cash_npv = cash.value(&market, as_of).expect("cash npv");
    let physical_npv = physical.value(&market, as_of).expect("physical npv");
    assert_eq!(cash_npv.amount(), physical_npv.amount());
}

#[test]
fn test_physical_settlement_is_rejected_at_exercise_boundary() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let mut option = CdsOptionBuilder::new().build(as_of);
    option.settlement = SettlementType::Physical;

    // At (or after) expiry the physical exercise lifecycle boundary is
    // reached; delivery is not modelled, so valuation must fail closed.
    let err = option
        .value(&market, option.expiry)
        .expect_err("physical valuation at expiry must be rejected");
    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
}
