//! Integration tests for CommodityForward pricing.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_forward::CommodityForward;
use time::Month;

/// Helper to create a test market with discount and price curves.
fn create_test_market() -> MarketContext {
    // Create a flat 5% discount curve for USD-OIS
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (5.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");

    // Create a price curve for WTI forward prices
    let price_curve = PriceCurve::builder("WTI-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(base_date)
        .knots([
            (0.0, 75.0),
            (0.25, 76.0),
            (0.5, 77.0),
            (1.0, 78.0),
            (2.0, 80.0),
        ])
        .build()
        .expect("price curve should build");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
}

#[test]
fn test_commodity_forward_pricing_with_quoted_forward() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    // Create an off-market forward with contract_price below market
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(72.0) // Entry price below market for positive MTM
        .quoted_forward_opt(Some(75.0)) // Quoted market price at $75/BBL
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .attributes(Attributes::new())
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let npv = forward.value(&market, as_of).expect("should price");

    // Verify basic properties
    assert_eq!(npv.currency(), Currency::USD);
    // NPV = sign × (F - K) × Q × M × DF
    // = +1 × (75 - 72) × 1000 × 1 × DF
    // = 3000 × DF
    // Should be positive because we're long and F > K
    assert!(
        npv.amount() > 0.0,
        "NPV should be positive for a long forward with F > K, got {}",
        npv.amount()
    );

    // NPV should be roughly 3000 × DF (where DF ≈ 0.97 for ~6 months at 5%)
    assert!(
        npv.amount() < 3500.0 && npv.amount() > 2500.0,
        "NPV should be around 2800-3000, got {}",
        npv.amount()
    );
}

#[test]
fn test_commodity_forward_pricing_expired() {
    // Test that an expired forward has zero value
    let as_of = Date::from_calendar_date(2025, Month::June, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::May, 15).unwrap(); // Already settled
    let market = create_test_market();

    let forward = CommodityForward::builder()
        .id(InstrumentId::new("EXPIRED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(75.0)
        .quoted_forward_opt(Some(75.0))
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .attributes(Attributes::new())
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let npv = forward.value(&market, as_of).expect("should price");

    // Expired forward should have zero value
    assert_eq!(npv.amount(), 0.0);
}

#[test]
fn test_commodity_forward_forward_price_from_curve() {
    // Test forward price calculation from PriceCurve (no quoted price)
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::March, 15).unwrap();
    let market = create_test_market();

    let forward = CommodityForward::builder()
        .id(InstrumentId::new("CURVE-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(100.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(75.0)
        // No quoted_forward - should use PriceCurve
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .attributes(Attributes::new())
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let price = forward
        .forward_price(&market, as_of)
        .expect("should get price from PriceCurve");

    // Should interpolate from PriceCurve: ~2.5 months out from base
    // Spot = 75, 3M = 76, so ~2.5M should be around 75.8
    assert!(
        price > 75.0 && price < 76.0,
        "Forward price should be around 75.8, got {}",
        price
    );
}

#[test]
fn test_commodity_forward_at_market_npv_zero() {
    // Forward booked at the exact market forward price has NPV ≈ 0
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    let forward = CommodityForward::builder()
        .id(InstrumentId::new("AT-MARKET"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(76.808_219_178_082_2)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .attributes(Attributes::new())
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let npv = forward.value(&market, as_of).expect("should price");

    // At-market: K = F, so NPV = 0
    assert!(
        npv.amount().abs() < 1e-10,
        "At-market NPV should be ~0, got {}",
        npv.amount()
    );
}

#[test]
fn test_commodity_forward_long_short_symmetry() {
    // Long and short positions should have opposite NPVs
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    let long = CommodityForward::builder()
        .id(InstrumentId::new("LONG"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(72.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let short = CommodityForward::builder()
        .id(InstrumentId::new("SHORT"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Short)
        .contract_price(72.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let long_npv = long.value(&market, as_of).expect("long should price");
    let short_npv = short.value(&market, as_of).expect("short should price");

    // Linear WTI forward at day 165, Hagan-West discount at day 167.
    assert!((long_npv.amount() - 4_698.220_055_549_482).abs() < 5e-11);
    assert!((short_npv.amount() - (-4_698.220_055_549_482)).abs() < 5e-11);
}

// Round-trip and Parity Tests

/// Round-trip test: Construct forward at quoted price → NPV = 0
///
/// This is a key validation requirement: a forward entered at the current
/// market price should have NPV = 0 at inception.
#[test]
fn test_commodity_forward_round_trip_at_market() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    // Step 1: Get market forward price
    let probe = CommodityForward::builder()
        .id(InstrumentId::new("PROBE"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let market_fwd_price = probe
        .forward_price(&market, as_of)
        .expect("should get price");

    // Independent linear quote on day 165 of the WTI curve.
    let quote = 76.808_219_178_082_2;
    assert!((market_fwd_price - quote).abs() < 1e-12);
    let forward_at_market = CommodityForward::builder()
        .id(InstrumentId::new("AT-MARKET-RT"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(quote)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let npv = forward_at_market
        .value(&market, as_of)
        .expect("should price");

    // Round-trip test: NPV should be zero (< 0.01bp = 0.000001 relative)
    let tolerance_abs = 1e-8; // Absolute tolerance for near-zero
    assert!(
        npv.amount().abs() < tolerance_abs,
        "Round-trip test failed: forward at market price should have NPV = 0, got {} (market_price={})",
        npv.amount(),
        market_fwd_price
    );
}

/// Analytical verification: NPV = (F - K) × Q × DF
///
/// Verifies the pricing formula matches the expected analytical result.
#[test]
fn test_commodity_forward_analytical_parity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    let forward_price = 77.5; // Quoted price
    let contract_price = 72.0; // Entry price
    let quantity = 1000.0;
    let multiplier = 1.0;

    let forward = CommodityForward::builder()
        .id(InstrumentId::new("ANALYTICAL-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(quantity)
        .multiplier(multiplier)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(contract_price)
        .quoted_forward_opt(Some(forward_price))
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    let npv = forward.value(&market, as_of).expect("should price");

    // Offline Hagan-West discounting of USD 5,500 to the June 17 payment.
    // Preserve the one-bp notional bound against the June 15 maturity proxy too.
    assert!((npv.amount() - 5_374.174_792_886_372).abs() < 1e-8);
    let expected_npv = 5_375.680_449_532_852;
    let tolerance = 7.75;

    let error = (npv.amount() - expected_npv).abs();
    assert!(
        error < tolerance,
        "Analytical parity failed: expected {:.6}, got {:.6}, error={:.6} (tolerance={:.6})",
        expected_npv,
        npv.amount(),
        error,
        tolerance
    );
}

/// Test delta matches the analytical formula
///
/// Delta = sign(position) × Q × M × DF
#[test]
fn test_commodity_forward_delta_analytical() {
    use finstack_quant_valuations_core::metrics::MetricId;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settlement = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = create_test_market();

    let quantity = 1000.0;
    let multiplier = 1.0;

    let forward = CommodityForward::builder()
        .id(InstrumentId::new("DELTA-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(quantity)
        .multiplier(multiplier)
        .maturity(settlement)
        .position(Position::Long)
        .contract_price(72.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    // Get delta from metric calculation
    use finstack_quant_valuations_core::instruments::Instrument;
    let result = forward
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("should price with delta");

    let delta = result
        .get_measures()
        .get(&MetricId::Delta)
        .expect("should have delta");

    // Hagan-West discounted quantity, per USD move, T+2 on June 17.
    // Also retain the original 0.1% check against the June 15 proxy.
    assert!((delta - 977.122_689_615_704_2).abs() < 1e-8);
    let expected_delta = 977.396_445_369_609_5;
    let tolerance = 0.977_396_445_369_609_5;
    let error = (delta - expected_delta).abs();

    assert!(
        error < tolerance,
        "Delta analytical parity failed: expected {:.6}, got {:.6}, error={:.6}",
        expected_delta,
        delta,
        error
    );
}

#[test]
fn test_commodity_forward_serialization() {
    let forward = CommodityForward::example().expect("example");

    let json = serde_json::to_string_pretty(&forward).expect("serialize");
    let parsed: CommodityForward = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(forward.id.as_str(), parsed.id.as_str());
    assert_eq!(
        forward.underlying.underlying_ticker,
        parsed.underlying.underlying_ticker
    );
    assert_eq!(forward.quantity, parsed.quantity);
    assert_eq!(forward.underlying.currency, parsed.underlying.currency);
    assert_eq!(forward.position, parsed.position);
}
