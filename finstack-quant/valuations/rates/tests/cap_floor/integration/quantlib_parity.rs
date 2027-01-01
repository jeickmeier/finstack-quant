//! QuantLib parity tests for interest rate options (caps/floors).
//!
//! These tests validate our cap/floor implementation against QuantLib's behavior
//! and expected results from the QuantLib test suite.
//!
//! Reference: https://github.com/lballabio/QuantLib/blob/master/test-suite/capfloor.cpp

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorVolType, RateOptionType};
use rust_decimal::Decimal;
use time::macros::date;

fn build_flat_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360).unwrap()
}

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(0.0, rate), (1.0, rate), (5.0, rate), (10.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn build_flat_vol_surface(vol: f64, _base_date: Date, vol_surface_id: &str) -> VolSurface {
    VolSurface::builder(vol_surface_id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 1.0, 5.0, 10.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

#[test]
fn test_quantlib_parity_cap_floor_parity() {
    // Test cap-floor parity: Cap - Floor = Swap
    // Reference: QuantLib's testParity test case
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let strike = 0.05;

    let cap = CapFloor {
        id: "CAP_PARITY".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let floor = CapFloor {
        id: "FLOOR_PARITY".into(),
        rate_option_type: RateOptionType::Floor,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let cap_pv = cap.value(&market, as_of).unwrap().amount();
    let floor_pv = floor.value(&market, as_of).unwrap().amount();

    // Offline QuantLib 1.43 BlackCalculator on 20 quarterly ACT/360
    // coupons with Modified Following USD resets and payments and ACT/365F expiries.
    // Keep each leg within one cent on USD 1m.
    assert!((cap_pv - 37_573.030_689_437_204).abs() < 0.01, "{cap_pv}");
    assert!(
        (floor_pv - 36_154.483_704_592_545).abs() < 0.01,
        "{floor_pv}"
    );
}

#[test]
fn test_quantlib_parity_vol_sensitivity() {
    // Test that vega is positive and reasonable
    // Reference: QuantLib's testVega test case
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = CapFloor {
        id: "CAP_VEGA".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");

    // Price with two different volatilities
    let vol_low = build_flat_vol_surface(0.20, as_of, "USD_CAP_VOL");
    let vol_high = build_flat_vol_surface(0.40, as_of, "USD_CAP_VOL");

    let market_low = MarketContext::new()
        .insert(build_flat_discount_curve(0.05, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(vol_low);

    let market_high = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_high);

    // QuantLib 1.43 BlackCalculator on the same quarterly schedule.
    // PV in USD and cash vega per 0.01 Black vol, to one cent.
    for (market, pv, vega) in [
        (market_low, 25_439.017_964_013_903, 1_223.231_027_032_548_1),
        (market_high, 49_454.670_665_731_92, 1_172.921_220_882_533_8),
    ] {
        let result = cap
            .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
            .unwrap();
        assert!(
            (result.value.amount() - pv).abs() < 0.01,
            "{:?}",
            result.value
        );
        assert!(
            (result.get_measures()["vega"] - vega).abs() < 0.01,
            "{}",
            result.get_measures()["vega"]
        );
    }
}

#[test]
fn test_quantlib_parity_caplet_pricing() {
    // Test single period caplet pricing matches Black formula
    // Reference: QuantLib's testCachedValue test case
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01); // Forward starting
    let end = date!(2024 - 06 - 01);

    let caplet = CapFloor {
        id: "CAPLET".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: start,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.20, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let pv = caplet.value(&market, as_of).unwrap().amount();

    // QuantLib 1.43 BlackCalculator, 60 days to expiry (ACT/365F),
    // 92 days of accrual and June 3 payment (ACT/360). USD to one cent.
    assert!((pv - 447.181_525_218_487_25).abs() < 0.01, "{pv}");
}

#[test]
fn test_quantlib_parity_moneyness() {
    // Test that ITM > ATM > OTM for caps
    // Reference: QuantLib's general pricing behavior
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let itm_cap = CapFloor {
        id: "ITM_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.03).expect("valid decimal"), // ITM (forward = 5%)
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let atm_cap = CapFloor {
        id: "ATM_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let otm_cap = CapFloor {
        id: "OTM_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.07).expect("valid decimal"), // OTM (forward = 5%)
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let itm_pv = itm_cap.value(&market, as_of).unwrap().amount();
    let atm_pv = atm_cap.value(&market, as_of).unwrap().amount();
    let otm_pv = otm_cap.value(&market, as_of).unwrap().amount();

    assert!(
        atm_pv > 15_000.0 && atm_pv < 45_000.0,
        "ATM cap PV should be in typical range: {atm_pv}"
    );

    // ITM > ATM > OTM
    assert!(
        itm_pv > atm_pv,
        "ITM ({}) should be > ATM ({})",
        itm_pv,
        atm_pv
    );
    assert!(
        atm_pv > otm_pv,
        "ATM ({}) should be > OTM ({})",
        atm_pv,
        otm_pv
    );
}

#[test]
fn test_quantlib_parity_delta_sign() {
    // Test that cap has positive delta, floor has negative delta
    // Reference: QuantLib's general Greeks behavior
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = CapFloor {
        id: "CAP_DELTA".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let floor = CapFloor {
        id: "FLOOR_DELTA".into(),
        rate_option_type: RateOptionType::Floor,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let cap_result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let floor_result = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let cap_delta = *cap_result.get_measures().get("delta").unwrap();
    let floor_delta = *floor_result.get_measures().get("delta").unwrap();

    // Cap benefits from higher forwards (positive delta)
    assert!(
        cap_delta > 0.0,
        "Cap delta should be positive: {}",
        cap_delta
    );

    // Floor benefits from lower forwards (negative delta)
    assert!(
        floor_delta < 0.0,
        "Floor delta should be negative: {}",
        floor_delta
    );
}

#[test]
fn test_quantlib_parity_gamma_positive() {
    // Test that gamma is positive for both caps and floors
    // Reference: QuantLib's general Greeks behavior
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = CapFloor {
        id: "CAP_GAMMA".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let floor = CapFloor {
        id: "FLOOR_GAMMA".into(),
        rate_option_type: RateOptionType::Floor,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let cap_result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let floor_result = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let cap_gamma = *cap_result.get_measures().get("gamma").unwrap();
    let floor_gamma = *floor_result.get_measures().get("gamma").unwrap();

    // Long options have positive gamma
    assert!(
        cap_gamma >= 0.0,
        "Cap gamma should be non-negative: {}",
        cap_gamma
    );
    assert!(
        floor_gamma >= 0.0,
        "Floor gamma should be non-negative: {}",
        floor_gamma
    );
}

#[test]
fn test_quantlib_parity_time_to_maturity() {
    // Test that longer maturity caps are more valuable
    // Reference: QuantLib's general pricing behavior
    let as_of = date!(2024 - 01 - 01);

    let short_cap = CapFloor {
        id: "SHORT_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: date!(2025 - 01 - 01), // 1Y
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let long_cap = CapFloor {
        id: "LONG_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: date!(2034 - 01 - 01), // 10Y
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let short_pv = short_cap.value(&market, as_of).unwrap().amount();
    let long_pv = long_cap.value(&market, as_of).unwrap().amount();

    // QuantLib Black optionlets with four and forty quarterly coupons.
    assert!((short_pv - 3_282.014_341_977_878).abs() < 0.01);
    assert!((long_pv - 92_272.002_919_968_65).abs() < 0.01);
}

#[test]
fn test_quantlib_parity_zero_vol_itm() {
    // Test that with zero vol, ITM cap has intrinsic value
    // Reference: QuantLib's behavior at zero volatility
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = CapFloor {
        id: "CAP_ZERO_VOL".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.03).expect("valid decimal"), // Deep ITM (forward = 5%)
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    for volatility in [0.0, 0.0001] {
        let vol_surface = build_flat_vol_surface(volatility, as_of, "USD_CAP_VOL");

        let market = MarketContext::new()
            .insert(disc_curve.clone())
            .expect("insert market curve")
            .insert(fwd_curve.clone())
            .expect("insert market curve")
            .insert_surface(vol_surface);

        let pv = cap.value(&market, as_of).unwrap().amount();

        // QuantLib BlackCalculator, 20 quarterly coupons. At this
        // strike both premiums agree to better than one cent.
        assert!(
            (pv - 90_489.118_092_872_07).abs() < 0.01,
            "vol {volatility}: {pv}"
        );
    }
}

#[test]
fn test_quantlib_parity_frequency_impact() {
    // Test that payment frequency affects cap value
    // Reference: QuantLib's handling of different frequencies
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let quarterly_cap = CapFloor {
        id: "QUARTERLY_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let annual_cap = CapFloor {
        id: "ANNUAL_CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::annual(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let quarterly_pv = quarterly_cap.value(&market, as_of).unwrap().amount();
    let annual_pv = annual_cap.value(&market, as_of).unwrap().amount();

    // Separate QuantLib optionlet strips for the two schedules.
    assert!(
        (quarterly_pv - 37_573.030_689_437_204).abs() < 0.01,
        "{quarterly_pv}"
    );
    assert!(
        (annual_pv - 34_506.814_561_476_1).abs() < 0.01,
        "{annual_pv}"
    );
}
