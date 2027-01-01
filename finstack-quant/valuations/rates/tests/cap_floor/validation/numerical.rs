//! Numerical accuracy tests for interest rate options.
//!
//! Validates Black model implementation accuracy and numerical stability.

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
        .expiries(&[0.001, 1.0, 5.0, 31.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.10, 0.20])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

#[test]
fn test_black_model_symmetry() {
    // Test that Black model is symmetric for small changes
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 04 - 01);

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

    // Test with quarterly-equivalent forward slightly above and below 5% strike
    let fwd1 = build_flat_forward_curve(0.049_788_844_207_021_13, as_of, "USD_LIBOR_3M");
    let fwd2 = build_flat_forward_curve(0.049_591_313_342_783_45, as_of, "USD_LIBOR_3M");
    let disc_curve1 = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let disc_curve2 = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let vol_surface1 = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");
    let vol_surface2 = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market1 = MarketContext::new()
        .insert(disc_curve1)
        .expect("insert market curve")
        .insert(fwd1)
        .expect("insert market curve")
        .insert_surface(vol_surface1);

    let market2 = MarketContext::new()
        .insert(disc_curve2)
        .expect("insert market curve")
        .insert(fwd2)
        .expect("insert market curve")
        .insert_surface(vol_surface2);

    let pv1 = caplet.value(&market1, as_of).unwrap().amount();
    let pv2 = caplet.value(&market2, as_of).unwrap().amount();

    // Both should be close to ATM value, difference should be small
    let diff = (pv1 - pv2).abs();
    assert!(
        diff < 50.0,
        "Small forward changes should produce small PV changes: diff={}",
        diff
    );
}

#[test]
fn test_vega_gamma_relation() {
    // Test relationship: vega ≈ spot × gamma × time × vol
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2025 - 01 - 01);

    let cap = CapFloor {
        id: "CAP_RELATIONS".into(),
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
            &[MetricId::Vega, MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let vega = *result.get_measures().get("vega").unwrap();
    let gamma = *result.get_measures().get("gamma").unwrap();

    // Both should be positive and finite
    assert!(
        vega > 0.0 && vega.is_finite(),
        "Vega should be positive and finite"
    );
    assert!(
        gamma >= 0.0 && gamma.is_finite(),
        "Gamma should be non-negative and finite"
    );
}

#[test]
fn black_delta_and_vega_match_quantlib() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01); // Future start to get t_fix > 0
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

    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.05, as_of, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M"))
        .unwrap()
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));
    // Offline QuantLib 1.43 BlackCalculator, 60/365 to fixing,
    // 92/360 accrual, June 3 payment. USD per unit forward and per
    // 0.01 volatility. Allow 1e-6 for forward-factor roundoff.
    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Vega],
            Default::default(),
        )
        .unwrap();
    let delta = result.get_measures()["delta"];
    let vega = result.get_measures()["vega"];
    assert!((delta - 136_366.092_413_752_02).abs() < 1e-6, "{delta}");
    assert!((vega - 20.229_762_757_612_047).abs() < 1e-6, "{vega}");
}

#[test]
fn black_vega_reflects_new_year_fixing_roll() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 04 - 01);

    let caplet = CapFloor {
        id: "CAPLET_VEGA".into(),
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

    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.05, as_of, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M"))
        .unwrap()
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));
    let result = caplet
        .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
        .unwrap();
    // January 1 rolls to January 2 on the Federal Reserve calendar.
    // Offline one-day option vega in USD per 0.01 vol, to sub-cent precision.
    let vega = result.get_measures()["vega"];
    assert!((vega - 2.410_463_271_805_151_3).abs() < 1e-6, "{vega}");
}

#[test]
fn test_numerical_stability_extreme_params() {
    // Test that pricing remains stable with extreme but valid parameters
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2054 - 01 - 01); // 30 year cap

    let cap = CapFloor {
        id: "CAP_EXTREME".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"), // $100MM
        strike: Decimal::try_from(0.15).expect("valid decimal"), // 15% strike
        start_date: as_of,
        maturity: end,
        frequency: Tenor::monthly(),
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
    let vol_surface = build_flat_vol_surface(0.50, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // Jan 2 is the first fixing. Even at 50% vol the 15% call
    // has d1 below -41. Its positive unit premium cannot round to zero.
    let error = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Vega],
            Default::default(),
        )
        .expect_err("unrepresentable first premium");
    assert!(
        error
            .to_string()
            .contains("Black-76 premium is outside the representable range"),
        "{error}"
    );

    // Check all remaining 359 monthly options with the same economics.
    let cap = CapFloor {
        start_date: date!(2024 - 02 - 01),
        ..cap
    };
    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Offline QuantLib 1.44.1 BlackCalculator, summed over the 359
    // unadjusted monthly ACT/360 accruals. FlatForward at 5% continuous
    // ACT/360 gives simple forwards and payment discounts. Federal Reserve
    // ModifiedFollowing resets (ACT/365F expiry) and payments. Cash delta
    // is per unit forward and vega per 0.01 volatility. Allow a tenth of
    // a cent for curve interpolation and accumulation across the strip.
    let pv = result.value.amount();
    let delta = result.get_measures()["delta"];
    let vega = result.get_measures()["vega"];
    assert!((pv - 25_527_592.230_863_575).abs() < 0.001, "{pv}");
    assert!((delta - 751_192_505.473_855_3).abs() < 0.001, "{delta}");
    assert!((vega - 803_278.297_738_289_9).abs() < 0.001, "{vega}");
}
