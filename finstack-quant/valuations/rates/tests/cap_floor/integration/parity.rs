//! Cap-floor parity tests.
//!
//! Validates the fundamental relationship: Cap - Floor ≈ Swap at strike.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorVolType, RateOptionType};
use rust_decimal::Decimal;
use time::macros::date;

fn build_flat_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(1.0, rate)],
        finstack_quant_core::math::Compounding::QUARTERLY,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(1.0, rate), (5.0, rate), (10.0, rate)],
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

fn create_cap(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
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
    }
}

fn create_floor(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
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
    }
}

#[test]
fn test_cap_floor_parity_atm() {
    // Cap - Floor ≈ 0 when strike = forward (ATM)
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let strike = 0.05; // Equal to forward

    let cap = create_cap(as_of, end, strike);
    let floor = create_floor(as_of, end, strike);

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

    // QuantLib Black optionlets with US Modified Following resets
    // and payments. Quarterly-compounded projection and continuous
    // discount on ACT/360, ACT/365F option expiry.
    assert!((cap_pv - 36_748.128_023_176_774).abs() < 0.01);
    assert!((floor_pv - 36_727.386_381_084_885).abs() < 0.01);
}

#[test]
fn test_cap_floor_parity_itm_cap() {
    // Cap - Floor > 0 when strike < forward (ITM cap)
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let strike = 0.03; // Below forward (5%)

    let cap = create_cap(as_of, end, strike);
    let floor = create_floor(as_of, end, strike);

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

    // ITM cap should be worth more than OTM floor
    assert!(
        cap_pv > floor_pv,
        "ITM cap ({}) should be > OTM floor ({})",
        cap_pv,
        floor_pv
    );
}

#[test]
fn test_cap_floor_parity_otm_cap() {
    // Cap - Floor < 0 when strike > forward (OTM cap, ITM floor)
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let strike = 0.07; // Above forward (5%)

    let cap = create_cap(as_of, end, strike);
    let floor = create_floor(as_of, end, strike);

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

    // OTM cap should be worth less than ITM floor
    assert!(
        cap_pv < floor_pv,
        "OTM cap ({}) should be < ITM floor ({})",
        cap_pv,
        floor_pv
    );
}

#[test]
fn test_parity_with_different_vols() {
    // Parity should hold regardless of vol level
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let strike = 0.05;

    let cap = create_cap(as_of, end, strike);
    let floor = create_floor(as_of, end, strike);

    // Test with low and high vol
    for (vol, expected_cap, expected_floor) in [
        (0.10, 12_372.432_596_459_434, 12_351.690_954_367_537),
        (0.50, 60_113.532_174_461_96, 60_092.790_532_370_076),
    ] {
        let vol_surface = build_flat_vol_surface(vol, as_of, "USD_CAP_VOL");
        let disc_curve_vol = build_flat_discount_curve(0.05, as_of, "USD_OIS");
        let fwd_curve_vol = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");

        let market = MarketContext::new()
            .insert(disc_curve_vol)
            .expect("insert market curve")
            .insert(fwd_curve_vol)
            .expect("insert market curve")
            .insert_surface(vol_surface);

        let cap_pv = cap.value(&market, as_of).unwrap().amount();
        let floor_pv = floor.value(&market, as_of).unwrap().amount();

        assert!((cap_pv - expected_cap).abs() < 0.01, "vol {vol}: {cap_pv}");
        assert!(
            (floor_pv - expected_floor).abs() < 0.01,
            "vol {vol}: {floor_pv}"
        );
    }
}

#[test]
fn test_caplet_floorlet_parity() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 04 - 01);
    let end = date!(2024 - 07 - 01);
    let strike = 0.05;

    let caplet = CapFloor {
        id: "CAPLET".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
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

    let floorlet = CapFloor {
        id: "FLOORLET".into(),
        rate_option_type: RateOptionType::Floorlet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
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
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let caplet_pv = caplet.value(&market, as_of).unwrap().amount();
    let floorlet_pv = floorlet.value(&market, as_of).unwrap().amount();

    // QuantLib BlackCalculator, single April-to-July coupon, USD.
    assert!((caplet_pv - 736.202_217_499_940_6).abs() < 0.01);
    assert!((floorlet_pv - 735.349_929_568_924_7).abs() < 0.01);
}
