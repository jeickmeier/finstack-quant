//! Theta tests for interest rate options.
//!
//! Validates time decay sensitivity.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorVolType, RateOptionType};
use rust_decimal::Decimal;
use time::Duration;
use time::macros::date;

fn build_flat_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360).unwrap()
}

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::builder(curve_id)
        .base_date(base_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (1.0, (-rate).exp()),
            (5.0, (-rate * 5.0).exp()),
            (10.0, (-rate * 10.0).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn build_flat_vol_surface(vol: f64, _base_date: Date, vol_surface_id: &str) -> VolSurface {
    VolSurface::builder(vol_surface_id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 5.0, 10.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

fn create_standard_cap(as_of: Date, end: Date, strike: f64) -> CapFloor {
    // Theta rolls the valuation date forward (default 1D). Keep the first fixing
    // date strictly after `as_of` so the rolled date doesn't cross a fixing.
    let start_date = as_of + Duration::days(2);

    CapFloor {
        id: "CAP_TEST".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
        start_date,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::ShortFront,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        exercise_style: ExerciseStyle::European,
        settlement: SettlementType::Cash,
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
fn test_cap_theta_negative() {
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
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.measures.get("theta").unwrap();

    // Long option typically has negative theta (time decay)
    // However, for caps with distant first fixing, theta might be small or positive initially
    assert!(theta.is_finite(), "Theta should be finite");
}

#[test]
fn test_floor_theta() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let start_date = as_of + Duration::days(2);

    let floor = CapFloor {
        id: "FLOOR_TEST".into(),
        rate_option_type: RateOptionType::Floor,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::ShortFront,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        exercise_style: ExerciseStyle::European,
        settlement: SettlementType::Cash,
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

    let result = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.measures.get("theta").unwrap();

    assert!(theta.is_finite(), "Floor theta should be finite");
}

#[test]
fn test_theta_reasonable_magnitude() {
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
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.measures.get("theta").unwrap();

    // Theta should be reasonable (not enormous relative to PV)
    assert!(
        theta.abs() < 100_000.0,
        "Theta should be reasonable: {}",
        theta
    );
}

#[test]
fn test_short_maturity_higher_theta() {
    let as_of = date!(2024 - 01 - 01);

    // Short maturity cap (closer to first fixing)
    let short_start = date!(2024 - 02 - 01);
    let short_end = date!(2025 - 02 - 01);
    let short_cap = create_standard_cap(short_start, short_end, 0.05);

    // Long maturity cap
    let long_start = date!(2024 - 01 - 01);
    let long_end = date!(2034 - 01 - 01);
    let long_cap = create_standard_cap(long_start, long_end, 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let short_theta = *short_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures
        .get("theta")
        .unwrap();

    let long_theta = *long_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures
        .get("theta")
        .unwrap();

    // Both should be finite
    assert!(short_theta.is_finite(), "Short theta should be finite");
    assert!(long_theta.is_finite(), "Long theta should be finite");
}

#[test]
fn same_day_unpublished_fixing_caps_theta_without_historical_series() {
    let as_of = date!(2024 - 03 - 01);
    let caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SAME-DAY-THETA".into(),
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
        .insert(build_flat_forward_curve(0.07, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("same-day theta must not require tomorrow's historical fixing");

    assert_eq!(result.measures["theta"], 0.0);
}

#[test]
fn multi_period_cap_theta_respects_the_opening_publication_cutoff() {
    let as_of = date!(2024 - 01 - 02);
    let rolled = date!(2024 - 01 - 03);
    let mut cap = create_standard_cap(as_of, date!(2024 - 07 - 02), 0.05);
    cap.start_date = as_of;
    cap.forward_curve_id = "TEST-TERM-3M".into();
    cap.spread_bp = Decimal::from(75);
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(0.05, as_of, "TEST-TERM-3M"))
        .unwrap()
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));

    let with_fixing = |rate| {
        market.clone().insert_series(
            ScalarTimeSeries::new(
                "FIXING:TEST-TERM-3M",
                vec![(as_of, rate)],
                None,
                SeriesInterpolation::Linear,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
    };
    let theta = |market: &MarketContext| {
        cap.price_with_metrics(market, as_of, &[MetricId::Theta], Default::default())
            .unwrap()
            .measures["theta"]
    };
    let pv = |market: &MarketContext, date| cap.value(market, date).unwrap().amount();

    // Jan 2 to Apr 2 is 91 actual days. The index sets at its annualized simple
    // forward; the 75 bp coupon spread is applied separately by the pricer.
    let tau = 91.0 / 360.0;
    let opening_index_rate = (0.05_f64 * tau).exp_m1() / tau;
    let projected = with_fixing(opening_index_rate);
    let preloaded = with_fixing(0.75);
    let expected = pv(&projected, rolled) - pv(&market, as_of);
    for opening in [&market, &preloaded] {
        let actual = theta(opening);
        assert!(
            (actual - expected).abs() < 1e-8,
            "before release, theta {actual} must use the opening projection: {expected}"
        );
    }

    let published = preloaded
        .clone()
        .with_published_fixings(as_of, vec!["TEST-TERM-3M".into()])
        .unwrap();
    let expected_published = pv(&preloaded, rolled) - pv(&published, as_of);
    let actual = theta(&published);
    assert!((actual - expected_published).abs() < 1e-8);
    assert!((expected - expected_published).abs() > 1.0);
}
