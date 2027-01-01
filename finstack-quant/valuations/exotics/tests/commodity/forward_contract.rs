//! Commodity forward construction, settlement, pricing, and cashflow contracts.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, Position, SettlementType};
use finstack_quant_valuations_exotics::commodity::commodity_forward::CommodityForward;
use finstack_quant_valuations_exotics::commodity::{
    CommodityConvention, CommodityUnderlyingParams,
};
use time::Month;
use time::macros::date;

fn test_market(as_of: Date) -> MarketContext {
    // Create a PriceCurve for WTI forward prices
    let price_curve = PriceCurve::builder("WTI-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 75.0), (0.25, 76.0), (0.5, 77.0), (1.0, 78.0)])
        .build()
        .expect("Valid price curve");

    // Create a discount curve
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (0.25, 0.99), (0.5, 0.98), (1.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid discount curve");

    use finstack_quant_core::market_data::scalars::{
        MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let fixing = ScalarTimeSeries::new(
        "FIXING:WTI-SETTLE",
        vec![(date!(2025 - 04 - 15), 77.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixing");
    MarketContext::new()
        .insert_price("WTI-SETTLE", MarketScalar::unitless(77.0).expect("spot"))
        .insert_series(fixing)
        .insert(price_curve)
        .expect("insert market curve")
        .insert(disc)
        .expect("insert market curve")
}

#[test]
fn delivered_forward_requires_an_observation_instead_of_projected_levels() {
    let market = test_market(date!(2025 - 01 - 15));
    let mut forward = CommodityForward::example().unwrap();
    forward.maturity = date!(2025 - 04 - 15);
    forward.forward_curve_id = CurveId::new("WTI-FORWARD");
    assert!(forward.forward_price(&market, forward.maturity).is_err());
    forward.spot_id = Some("WTI-SETTLE".into());
    assert_eq!(
        forward.forward_price(&market, forward.maturity).unwrap(),
        77.0
    );
    // A later live spot cannot overwrite the contractual settlement fixing.
    let market = market.insert_price(
        "WTI-SETTLE",
        finstack_quant_core::market_data::scalars::MarketScalar::unitless(90.0).unwrap(),
    );
    assert_eq!(
        forward
            .forward_price(&market, date!(2025 - 04 - 16))
            .unwrap(),
        77.0
    );
}

#[test]
fn test_commodity_forward_creation() {
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("TEST-FWD"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(72.0)
        .forward_curve_id(CurveId::new("CL-FWD"))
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

    assert_eq!(forward.id.as_str(), "TEST-FWD");
    assert_eq!(forward.underlying.underlying_ticker, "CL");
    assert_eq!(forward.quantity, 1000.0);
    assert_eq!(forward.underlying.currency, Currency::USD);
    assert_eq!(forward.position, Position::Long);
    assert_eq!(forward.contract_price, 72.0);
}

#[test]
fn validation_rejects_non_finite_or_degenerate_contract_scalars() {
    let mut forward = CommodityForward::example().expect("example");
    forward.quantity = f64::NAN;
    assert!(forward.validate_for_pricing().is_err());

    forward.quantity = 1.0;
    forward.multiplier = 0.0;
    assert!(forward.validate_for_pricing().is_err());

    forward.multiplier = 1.0;
    forward.contract_price = f64::INFINITY;
    assert!(forward.validate_for_pricing().is_err());

    // Omitting required contract_price on wire must fail deserialization.
    let mut wire =
        serde_json::to_value(CommodityForward::example().expect("example")).expect("serialize");
    wire.as_object_mut()
        .expect("object")
        .remove("contract_price");
    assert!(serde_json::from_value::<CommodityForward>(wire).is_err());
}

#[test]
fn test_commodity_forward_example() {
    let forward = CommodityForward::example().expect("example");
    assert_eq!(forward.id.as_str(), "WTI-FWD-2025M03");
    assert_eq!(forward.underlying.commodity_type, "Energy");
    assert_eq!(forward.underlying.underlying_ticker, "CL");
    assert_eq!(forward.position, Position::Long);
    assert!(forward.attributes.has_tag("energy"));
}

#[test]
fn test_commodity_forward_with_quoted_forward() {
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("GC-FWD"))
        .underlying(CommodityUnderlyingParams::new(
            "Metal",
            "GC",
            "OZ",
            Currency::USD,
        ))
        .quantity(100.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
        .contract_price(2000.0)
        .quoted_forward_opt(Some(2000.0))
        .forward_curve_id(CurveId::new("GC-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .attributes(Attributes::new())
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    assert_eq!(forward.quoted_forward, Some(2000.0));

    // When quoted_forward is set, it should be used directly
    let market = MarketContext::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let price = forward
        .forward_price(&market, as_of)
        .expect("should get price");
    assert_eq!(price, 2000.0);
}

#[test]
fn test_commodity_forward_at_market_npv_near_zero() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market = test_market(as_of);

    // Booked at the exact market forward price (day 90 linear interpolation on WTI-FORWARD)
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-AT-MARKET"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(75.986_301_369_863_01)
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
    // At-market: K = F, so NPV = sign × (F - F) × Q × M × DF = 0
    assert!(
        npv.amount().abs() < 1e-10,
        "At-market forward NPV should be ~0, got {}",
        npv.amount()
    );
}

#[test]
fn test_commodity_forward_off_market_long() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market = test_market(as_of);

    // Off-market long forward with contract price below current forward
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-OFF-MARKET-LONG"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(72.0) // Bought at $72, market is ~$76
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
    // Long position, F > K: NPV should be positive
    assert!(
        npv.amount() > 0.0,
        "Long position with F > K should have positive NPV, got {}",
        npv.amount()
    );
}

#[test]
fn test_commodity_forward_off_market_short() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market = test_market(as_of);

    // Off-market short forward with contract price below current forward
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-OFF-MARKET-SHORT"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
        .position(Position::Short)
        .contract_price(72.0) // Sold at $72, market is ~$76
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
    // Short position, F > K: NPV should be negative (loss on short)
    assert!(
        npv.amount() < 0.0,
        "Short position with F > K should have negative NPV, got {}",
        npv.amount()
    );
}

#[test]
fn test_commodity_forward_position_sign_symmetry() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market = test_market(as_of);
    let settlement = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");

    let wti = CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD);
    let long = CommodityForward::builder()
        .id(InstrumentId::new("LONG"))
        .underlying(wti.clone())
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
        .underlying(wti)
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

    let long_npv = long.value(&market, as_of).expect("should price");
    let short_npv = short.value(&market, as_of).expect("should price");

    // Linear WTI forward at day 90, Hagan-West discount at day 92.
    assert!((long_npv.amount() - 3_946.110_704_184_875).abs() < 5e-11);
    assert!((short_npv.amount() - (-3_946.110_704_184_875)).abs() < 5e-11);
}

#[test]
fn test_commodity_forward_instrument_trait() {
    let forward = CommodityForward::example().expect("example");

    assert_eq!(forward.id(), "WTI-FWD-2025M03");
    assert_eq!(
        forward.key(),
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityForward
    );
    assert!(forward.attributes().has_tag("energy"));
}

#[test]
fn test_commodity_forward_market_dependencies() {
    let forward = CommodityForward::example().expect("example");
    let deps = forward
        .market_dependencies()
        .expect("market_dependencies")
        .curves;

    assert_eq!(deps.discount_curves.len(), 1);
    assert_eq!(deps.forward_curves.len(), 1);
}

#[test]
fn test_commodity_forward_convention_defaults() {
    use finstack_quant_core::dates::BusinessDayConvention;

    // Forward with WTI convention
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-CONV-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .convention_opt(Some(CommodityConvention::WtiCrude))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    // WTI convention: T+2, Following, explicit usny settlement calendar
    assert_eq!(forward.effective_settlement_days().expect("days"), 2);
    assert_eq!(forward.settlement_calendar_id.as_deref(), Some("usny"));
    assert_eq!(
        forward
            .effective_settlement_business_day_convention()
            .expect("bdc"),
        BusinessDayConvention::Following
    );

    // Gold convention: T+2, Modified Following, CME calendar (COMEX)
    let gold_forward = CommodityForward::builder()
        .id(InstrumentId::new("GOLD-CONV-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Metal",
            "GC",
            "OZ",
            Currency::USD,
        ))
        .quantity(100.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(2000.0)
        .forward_curve_id(CurveId::new("GC-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .convention_opt(Some(CommodityConvention::Gold))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    assert_eq!(gold_forward.effective_settlement_days().expect("days"), 2);
    assert_eq!(gold_forward.settlement_calendar_id.as_deref(), Some("usny"));
    assert_eq!(
        gold_forward
            .effective_settlement_business_day_convention()
            .expect("bdc"),
        BusinessDayConvention::ModifiedFollowing
    );
}

#[test]
fn test_commodity_forward_explicit_override_convention() {
    use finstack_quant_core::dates::BusinessDayConvention;

    // Explicit settlement lag overrides convention
    let forward = CommodityForward::builder()
        .id(InstrumentId::new("OVERRIDE-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .convention_opt(Some(CommodityConvention::WtiCrude)) // T+2, Following
        .settlement_days_opt(Some(1)) // Override to T+1
        .settlement_business_day_convention_opt(Some(BusinessDayConvention::ModifiedFollowing)) // Override BDC
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect("should build");

    // Explicit values take precedence over convention
    assert_eq!(forward.effective_settlement_days().expect("days"), 1);
    assert_eq!(
        forward
            .effective_settlement_business_day_convention()
            .expect("bdc"),
        BusinessDayConvention::ModifiedFollowing
    );
    // Calendar still comes from convention
    assert_eq!(forward.settlement_calendar_id.as_deref(), Some("usny"));
}

#[test]
fn test_commodity_forward_no_convention_defaults() {
    // No convention or explicit lag/BDC set — must reject instead of defaulting to 2/Following.
    let err = CommodityForward::builder()
        .id(InstrumentId::new("NO-CONV-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect_err("omitted settlement lag and BDC must fail");
    assert!(err.to_string().contains("settlement_days"), "{err}");

    let err_bdc = CommodityForward::builder()
        .id(InstrumentId::new("NO-BDC-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
        .position(Position::Long)
        .contract_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .build()
        .expect_err("omitted settlement BDC must fail");
    assert!(
        err_bdc
            .to_string()
            .contains("settlement_business_day_convention"),
        "{err_bdc}"
    );
}

#[test]
fn test_commodity_forward_serde_roundtrip() {
    let forward = CommodityForward::example().expect("example");
    let json = serde_json::to_string(&forward).expect("serialize");
    let deserialized: CommodityForward = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(forward.id.as_str(), deserialized.id.as_str());
    assert_eq!(
        forward.underlying.underlying_ticker,
        deserialized.underlying.underlying_ticker
    );
    assert_eq!(forward.quantity, deserialized.quantity);
    assert_eq!(forward.position, deserialized.position);
}

#[test]
fn test_cashflow_provider_rejects_outstanding_physical_and_emits_fulfilled_invoice() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::cashflow::CFKind;

    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market = test_market(as_of);

    let mut forward = CommodityForward::builder()
        .id(InstrumentId::new("WTI-INVOICE"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1_000.0)
        .multiplier(1.0)
        .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
        .position(Position::Long)
        .settlement(SettlementType::Physical)
        .contract_price(72.0)
        .forward_curve_id(CurveId::new("WTI-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .settlement_days_opt(Some(2))
        .settlement_business_day_convention_opt(Some(
            finstack_quant_core::dates::BusinessDayConvention::Following,
        ))
        .build()
        .expect("should build");

    // Outstanding physical exchange cannot be exported as a cash-only schedule.
    assert!(forward.raw_cashflow_schedule(&market, as_of).is_err());

    // Once physical delivery is fulfilled, the unpaid invoice exports as DerivativeSettlement
    // with no cash-sign-inferred principal_delta.
    forward.delivery_fulfilled = true;
    let sched = forward
        .raw_cashflow_schedule(&market, date!(2025 - 04 - 16))
        .expect("fulfilled physical invoice schedule");
    assert_eq!(sched.get_flows().len(), 1);
    let flow = &sched.get_flows()[0];
    assert_eq!(flow.get_date(), date!(2025 - 04 - 17));
    assert_eq!(flow.get_kind(), CFKind::DerivativeSettlement);
    assert!(flow.get_principal_delta().is_none());
    assert_eq!(flow.get_amount().currency(), Currency::USD);
    assert!(
        (flow.get_amount().amount() + 72_000.0).abs() < 1e-10,
        "expected invoice flow of -72,000 USD, got {}",
        flow.get_amount().amount()
    );
}

#[test]
fn commodity_forward_physical_exchange_and_fulfilled_invoice_match_independent_calculations() {
    use finstack_quant_valuations_core::metrics::MetricId;

    // COMMODITY-DELIVERY-LISTED independent calculation:
    // Long 1,000 units at K=70, F=74, D_delivery=0.990, D_payment=0.985:
    //   Cash PV = 3,940; Physical PV = 4,310; Physical delta = 990.
    // After cash fixing of 68 at remaining factor 0.998 -> -1,996.
    // After fulfilled physical delivery at remaining factor 0.998 -> invoice PV -69,860, delta 0.
    let as_of = date!(2025 - 01 - 15);
    let delivery = date!(2025 - 04 - 15);
    let payment = date!(2025 - 04 - 17);
    let t_deliv = 90.0 / 365.0;
    let t_pay = 92.0 / 365.0;
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (t_deliv, 0.990), (t_pay, 0.985), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new().insert(disc).expect("insert disc");

    let mut fwd = CommodityForward::example().expect("example");
    fwd.quantity = 1_000.0;
    fwd.multiplier = 1.0;
    fwd.maturity = delivery;
    fwd.payment_date_override = Some(payment);
    fwd.position = Position::Long;
    fwd.contract_price = 70.0;
    fwd.quoted_forward = Some(74.0);

    fwd.settlement = SettlementType::Cash;
    assert!((fwd.value(&market, as_of).expect("cash pv").amount() - 3_940.0).abs() < 1e-8);

    fwd.settlement = SettlementType::Physical;
    let phys_res = fwd
        .price_with_metrics(&market, as_of, &[MetricId::Delta], Default::default())
        .expect("physical pv and delta");
    assert!((phys_res.value.amount() - 4_310.0).abs() < 1e-8);
    assert!((phys_res.metric(MetricId::Delta).expect("delta") - 990.0).abs() < 1e-8);

    // Post-delivery valuation on 2025-04-16 with remaining payment factor 0.998.
    let post_as_of = date!(2025 - 04 - 16);
    let disc_post = DiscountCurve::builder("USD-OIS")
        .base_date(post_as_of)
        .knots([(0.0, 1.0), (1.0 / 365.0, 0.998), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc_post");
    let post_market = MarketContext::new().insert(disc_post).expect("insert");

    // Cash fixing of 68 -> -1,996.
    let mut cash_fixed = fwd.clone();
    cash_fixed.settlement = SettlementType::Cash;
    cash_fixed.quoted_forward = Some(68.0);
    assert!(
        (cash_fixed
            .value(&post_market, post_as_of)
            .expect("cash fixed")
            .amount()
            - (-1_996.0))
            .abs()
            < 1e-8
    );

    // Fulfilled physical delivery -> invoice-only PV -69,860 and delta 0.
    fwd.delivery_fulfilled = true;
    let inv_res = fwd
        .price_with_metrics(
            &post_market,
            post_as_of,
            &[MetricId::Delta],
            Default::default(),
        )
        .expect("invoice only");
    assert!((inv_res.value.amount() - (-69_860.0)).abs() < 1e-8);
    assert_eq!(inv_res.metric(MetricId::Delta).expect("delta"), 0.0);
}

#[test]
fn commodity_forward_cash_schedule_reconciles_pv_and_rejects_outstanding_physical() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let market = test_market(as_of);
    let mut forward = CommodityForward::example().expect("example");
    forward.maturity = Date::from_calendar_date(2025, Month::April, 15).expect("maturity");
    forward.spot_id = Some("WTI-SETTLE".into());
    forward.forward_curve_id = CurveId::new("WTI-FORWARD");
    forward.discount_curve_id = CurveId::new("USD-OIS");
    forward.quantity = 1000.0;
    forward.multiplier = 2.0;
    // WTI on the CME calendar: Tue 2025-04-15 + 2 business days.
    let payment_date = forward.payment_date().expect("payment date");
    assert_eq!(payment_date, date!(2025 - 04 - 17));
    for (quoted, position, strike, projected, delivered) in [
        (
            None,
            Position::Long,
            70.98630136986301,
            [10000.0, 9899.178055171678],
            [12027.397260273972, 12024.734826484122],
        ),
        (
            None,
            Position::Long,
            75.98630136986301,
            [0.0, 0.0],
            [2027.3972602739718, 2026.9484673344527],
        ),
        (
            None,
            Position::Short,
            70.98630136986301,
            [-10000.0, -9899.178055171678],
            [-12027.397260273972, -12024.734826484122],
        ),
        (
            Some(80.0),
            Position::Long,
            75.0,
            [10000.0, 9899.178055171678],
            [10000.0, 9997.78635914967],
        ),
        (
            Some(80.0),
            Position::Short,
            85.0,
            [10000.0, 9899.178055171678],
            [10000.0, 9997.78635914967],
        ),
    ] {
        forward.quoted_forward = quoted;
        forward.position = position;
        forward.contract_price = strike;
        forward.settlement = SettlementType::Cash;
        for (valuation_date, [cash, pv], expected_repr) in [
            (
                as_of,
                projected,
                if quoted.is_some() {
                    CashflowRepresentation::Contractual
                } else {
                    CashflowRepresentation::Projected
                },
            ),
            (
                forward.maturity,
                delivered,
                CashflowRepresentation::Contractual,
            ),
        ] {
            let schedule = forward
                .raw_cashflow_schedule(&market, valuation_date)
                .expect("cash schedule");
            assert_eq!(schedule.get_meta().representation, expected_repr);
            let flows = forward
                .get_settlements(&market, valuation_date, valuation_date, true)
                .expect("flows");
            assert_eq!(flows.len(), 1);
            assert_eq!(flows[0].0, payment_date);
            assert!((flows[0].1.amount() - cash).abs() < 1e-8);
            let actual = forward.value(&market, valuation_date).expect("PV").amount();
            assert!(
                (actual - pv).abs() < 1e-8,
                "{valuation_date}: {actual} vs {pv}"
            );
        }
        assert!(
            forward
                .get_settlements(
                    &market,
                    payment_date + time::Duration::days(1),
                    payment_date + time::Duration::days(1),
                    true
                )
                .expect("expired")
                .is_empty()
        );
        assert_eq!(
            forward
                .value(&market, payment_date + time::Duration::days(1))
                .expect("expired PV")
                .amount(),
            0.0
        );
        forward.settlement = SettlementType::Physical;
        assert!(
            forward.raw_cashflow_schedule(&market, as_of).is_err(),
            "outstanding physical exchange must reject cash-only export"
        );
    }
}

#[test]
fn payment_date_rolls_the_settlement_lag_over_exchange_holidays() {
    let mut forward = CommodityForward::example().expect("example");
    // WTI: T+2 Following on CME. Thu 2025-07-03 + 2 business days skips
    // Independence Day and the weekend.
    forward.maturity = date!(2025 - 07 - 03);
    assert_eq!(forward.payment_date().expect("WTI"), date!(2025 - 07 - 08));
    // An explicit lag and calendar override the convention.
    forward.settlement_days = Some(1);
    forward.settlement_calendar_id = Some("gblo".into());
    assert_eq!(
        forward.payment_date().expect("override"),
        date!(2025 - 07 - 04)
    );
    // No contract calendar: the payment date cannot be computed.
    forward.settlement_calendar_id = None;
    assert!(forward.payment_date().is_err());
    // NERC is a label calendar, never a settlement calendar.
    forward.settlement_calendar_id = Some("nerc".into());
    assert!(forward.validate_invariants().is_err());
}

#[test]
fn unknown_settlement_calendar_fails_at_build() {
    let mut forward = CommodityForward::example().expect("example");
    forward.settlement_calendar_id = Some("not_a_calendar".into());
    assert!(forward.validate_invariants().is_err());
}

#[test]
fn pv_discounts_to_the_payment_date_until_it_passes() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let market = test_market(as_of);
    let mut forward = CommodityForward::example().expect("example");
    forward.maturity = date!(2025 - 04 - 15);
    forward.spot_id = Some("WTI-SETTLE".into());
    forward.forward_curve_id = CurveId::new("WTI-FORWARD");
    forward.discount_curve_id = CurveId::new("USD-OIS");
    forward.contract_price = 70.0;
    let payment_date = forward.payment_date().expect("payment date");
    // USD PV of 1000 units vs K=70 using the same April curve and calendar.
    let expected = 5_925.946_315_219_211;
    let pv = forward.value(&market, as_of).expect("pv").amount();
    assert!((pv - expected).abs() < 1e-8, "{pv} vs {expected}");
    // Fixed but unpaid between maturity and payment: still valued.
    assert!(
        forward
            .value(&market, payment_date)
            .expect("on payment")
            .amount()
            != 0.0
    );
}

#[test]
fn to_builder_round_trip_preserves_builder_default_fields() {
    let mut original = CommodityForward::example().expect("example");
    // Non-default values for `#[builder(default = ...)]` fields (`1.0`, `Cash`).
    original.multiplier = 42.0;
    original.settlement = SettlementType::Physical;
    original.contract_price = 71.5;
    original.quoted_forward = Some(74.25);
    original.attributes = Attributes::new()
        .with_tag("commodities-desk")
        .with_meta("book", "wti");

    let rebuilt = original
        .to_builder()
        .build()
        .expect("rebuilt CommodityForward");
    assert_eq!(
        serde_json::to_value(&rebuilt).expect("ser rebuilt"),
        serde_json::to_value(&original).expect("ser original")
    );
    assert_eq!(rebuilt.multiplier, 42.0);
    assert_eq!(rebuilt.settlement, SettlementType::Physical);
    assert_eq!(rebuilt.contract_price, 71.5);
    assert_eq!(rebuilt.quoted_forward, Some(74.25));
    assert!(rebuilt.attributes.has_tag("commodities-desk"));
}

#[test]
fn spot_fallback_enforces_currency_and_post_maturity_delta_is_zero() {
    let as_of = date!(2025 - 01 - 15);
    let mut forward = CommodityForward::example().expect("example");
    forward.forward_curve_id = CurveId::new("MISSING-FWD");
    forward.spot_id = Some("WTI-EUR-SPOT".into());
    forward.maturity = date!(2025 - 04 - 15);

    let market = test_market(as_of).insert_price(
        "WTI-EUR-SPOT",
        finstack_quant_core::market_data::scalars::MarketScalar::price(
            Money::new(75.0, Currency::EUR).expect("money"),
        ),
    );
    let err = forward
        .forward_price(&market, as_of)
        .expect_err("foreign spot scalar must error");
    assert!(err.to_string().contains("Currency mismatch"), "err={err}");

    // Post-maturity before payment date: fixed forward has zero delta.
    let mut settled_fix_fwd = CommodityForward::example().expect("example");
    settled_fix_fwd.maturity = date!(2025 - 04 - 15);
    settled_fix_fwd.spot_id = Some("WTI-SETTLE".into());
    settled_fix_fwd.contract_price = 70.0;
    let payment_date = settled_fix_fwd.payment_date().expect("payment date");
    let after_maturity = settled_fix_fwd.maturity + time::Duration::days(1);
    assert!(after_maturity <= payment_date);
    let metrics = settled_fix_fwd
        .price_with_metrics(
            &market,
            after_maturity,
            &[finstack_quant_valuations_core::metrics::MetricId::Delta],
            Default::default(),
        )
        .expect("delta after maturity");
    assert_eq!(
        metrics
            .metric(finstack_quant_valuations_core::metrics::MetricId::Delta)
            .expect("delta"),
        0.0
    );
}

#[test]
fn cash_commodity_forward_emits_derivative_settlement_without_principal_delta() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::cashflow::CFKind;

    let as_of = date!(2025 - 01 - 15);
    let market = test_market(as_of);
    let mut forward = CommodityForward::example().expect("example");
    forward.maturity = date!(2025 - 04 - 15);
    forward.settlement = SettlementType::Cash;
    forward.contract_price = 70.0;
    let sched = forward
        .raw_cashflow_schedule(&market, as_of)
        .expect("cash schedule");
    assert_eq!(sched.get_flows().len(), 1);
    let flow = &sched.get_flows()[0];
    assert_eq!(flow.get_kind(), CFKind::DerivativeSettlement);
    assert!(
        flow.get_principal_delta().is_none(),
        "DerivativeSettlement must carry no principal_delta"
    );
}
