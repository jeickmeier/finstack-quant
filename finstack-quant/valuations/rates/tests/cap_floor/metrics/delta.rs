//! Delta tests for interest rate options.
//!
//! Validates first-order sensitivity to forward rates.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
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
use finstack_quant_valuations_rates::cap_floor::{
    CapFloor, CapFloorVolType, OvernightCouponConvention, OvernightSpreadCompounding,
    RateOptionType,
};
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

fn create_standard_cap(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
        id: "CAP_TEST".into(),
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

fn create_standard_floor(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
        id: "FLOOR_TEST".into(),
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
fn test_cap_delta_finite() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = create_standard_cap(as_of, end, 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // Delta should be finite and reasonable
    assert!(delta.is_finite(), "Delta should be finite");
    assert!(
        delta.abs() < 1e8,
        "Delta should be reasonable, got: {}",
        delta
    );
}

#[test]
fn same_day_caplet_has_zero_stochastic_delta() {
    let as_of = date!(2024 - 03 - 01);
    let caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SAME-DAY-FIXED-DELTA".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.05,
        start_date: as_of,
        maturity: date!(2024 - 06 - 01),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(0.12, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("fixed caplet delta");

    assert_eq!(result.get_measures()["delta"], 0.0);
}

#[test]
fn test_itm_cap_high_delta() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    // ITM: strike < forward
    let cap = create_standard_cap(as_of, end, 0.03);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // ITM cap should have high positive delta (per caplet ~1, aggregated across many periods)
    assert!(delta > 0.0, "ITM cap delta should be positive: {}", delta);
}

#[test]
fn test_otm_cap_lower_delta() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    // OTM: strike > forward
    let cap = create_standard_cap(as_of, end, 0.10);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // The rolled Jan 2 fixing gives d1 below -43. A price-with-metrics
    // request includes the PV and cannot discard this positive unit tail.
    let error = cap
        .price_with_metrics(&market, as_of, &[MetricId::Delta], Default::default())
        .expect_err("unrepresentable first premium");
    assert!(
        error
            .to_string()
            .contains("Black-76 premium is outside the representable range"),
        "{error}"
    );

    // QuantLib 1.44 BlackCalculator.deltaForward for 19 ACT/360 coupons,
    // Modified Following Fed resets and payments, ACT/365F option times.
    let cap = create_standard_cap(date!(2024 - 04 - 01), end, 0.10);
    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // OTM cap should have lower delta
    assert!((delta - 444_966.580_180_760_8).abs() < 1e-6, "{delta}");
}

#[test]
fn test_floor_delta_negative() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let floor = create_standard_floor(as_of, end, 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // Floor delta should be negative (floor benefits from lower forwards)
    assert!(
        delta <= 0.0,
        "Floor delta should be non-positive: {}",
        delta
    );
}

#[test]
fn test_atm_cap_delta_around_half() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2025 - 01 - 01); // Short maturity for clearer ATM behavior

    // ATM: strike = forward
    let cap = create_standard_cap(as_of, end, 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // ATM cap delta should be positive and reasonable
    // (Note: portfolio of caplets, so aggregate delta not constrained to [0,1])
    assert!(delta > 0.0, "ATM cap delta should be positive: {}", delta);
}

#[test]
fn test_delta_increases_with_moneyness() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2027 - 01 - 01);

    let otm_cap = create_standard_cap(as_of, end, 0.08); // Far OTM
    let atm_cap = create_standard_cap(as_of, end, 0.05); // ATM
    let itm_cap = create_standard_cap(as_of, end, 0.02); // Far ITM

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let otm_delta = *otm_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .unwrap();

    let atm_delta = *atm_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .unwrap();

    let itm_delta = *itm_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .unwrap();

    // Delta should increase as option goes more in-the-money
    assert!(
        itm_delta > atm_delta,
        "ITM delta ({}) should be > ATM delta ({})",
        itm_delta,
        atm_delta
    );
    assert!(
        atm_delta > otm_delta,
        "ATM delta ({}) should be > OTM delta ({})",
        atm_delta,
        otm_delta
    );
}

#[test]
fn test_caplet_delta() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 04 - 01);

    let caplet = CapFloor {
        id: "CAPLET_TEST".into(),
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
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // Caplet delta should be finite and positive for ATM
    assert!(
        delta >= 0.0,
        "Caplet delta should be non-negative: {}",
        delta
    );
    assert!(delta.is_finite(), "Caplet delta should be finite");
}

#[test]
fn compounded_sofr_delta_matches_daily_rate_reference() {
    let as_of = date!(2024 - 12 - 02);
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SOFR-DELTA".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.04,
        start_date: date!(2025 - 01 - 02),
        maturity: date!(2025 - 04 - 02),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    caplet.vol_type = CapFloorVolType::Normal;
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    let discount = build_flat_discount_curve(0.04, as_of, "USD_OIS");
    let surface = finstack_quant_valuations_test_support::volatility::relabel_quote_type(
        &build_flat_vol_surface(0.005, as_of, "USD_CAP_VOL"),
        finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
    )
    .expect("valid quote convention");
    let forward = ForwardCurve::from_zero_rates(
        "USD-SOFR-OIS",
        as_of,
        &[(0.0, 0.03), (0.2, 0.04), (0.5, 0.055), (1.0, 0.06)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("forward");
    let market = MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert(forward)
        .unwrap()
        .insert_surface(surface);
    let delta = caplet
        .price_with_metrics(&market, as_of, &[MetricId::Delta], Default::default())
        .expect("delta")
        .get_measures()["delta"];

    // Offline QuantLib 1.43 Bachelier on the daily compounded coupon with
    // March 31 cutoff and April 4 payment. Parallel daily rate moves of
    // 0.1 and 0.01 bp agree within USD 0.01 per unit decimal rate.
    assert!((delta - 249_859.681_254_565_63).abs() < 0.01, "{delta}");
}
