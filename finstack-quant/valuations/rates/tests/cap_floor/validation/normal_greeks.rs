//! Bachelier (Normal) model Greeks validation for interest rate options.
//!
//! Validates that:
//! 1. Normal-vol Greeks have correct signs (cap delta > 0, floor delta < 0, etc.)
//! 2. Normal-vol delta matches an offline Bachelier reference
//! 3. Vega accounts for a holiday at the start of the coupon
//! 4. Normal-vol gamma is non-negative
//! 5. Normal-vol Greeks handle negative forwards correctly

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

fn build_normal_vol_surface(vol: f64, _base_date: Date, vol_surface_id: &str) -> VolSurface {
    VolSurface::builder(vol_surface_id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 1.0, 5.0, 10.0])
        .secondary_values(&[-0.02, 0.0, 0.03, 0.05, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

fn create_normal_cap(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
        id: "CAP_NORMAL".into(),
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
        forward_curve_id: "USD_FWD".into(),
        vol_surface_id: "NORMAL_VOL".into(),
        vol_type: CapFloorVolType::Normal,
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

fn create_normal_floor(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
        id: "FLOOR_NORMAL".into(),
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
        forward_curve_id: "USD_FWD".into(),
        vol_surface_id: "NORMAL_VOL".into(),
        vol_type: CapFloorVolType::Normal,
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

fn normal_market(as_of: Date, fwd_rate: f64) -> MarketContext {
    let disc = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd = build_flat_forward_curve(fwd_rate, as_of, "USD_FWD");
    let vol = build_normal_vol_surface(0.005, as_of, "NORMAL_VOL");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_surface(vol)
}

#[test]
fn live_zero_volatility_coupon_risk_is_unavailable_but_the_cap_still_prices() {
    let as_of = date!(2024 - 01 - 01);
    let mut cap = create_normal_cap(as_of, date!(2027 - 01 - 01), 0.03);
    let market = normal_market(as_of, 0.03);
    cap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    assert!(cap.value(&market, as_of).unwrap().amount().is_finite());
    for metric in [MetricId::Delta, MetricId::Gamma, MetricId::Vega] {
        let err = cap
            .price_with_metrics(&market, as_of, &[metric], Default::default())
            .unwrap_err();
        assert!(err.to_string().contains("unavailable"), "{err}");
    }
}

#[test]
fn normal_floor_delta_negative() {
    let as_of = date!(2024 - 01 - 01);
    let floor = create_normal_floor(as_of, date!(2027 - 01 - 01), 0.05);
    let ctx = normal_market(as_of, 0.05);

    let result = floor
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let delta = *result.get_measures().get("delta").unwrap();

    assert!(
        delta < 0.0,
        "Normal floor delta should be negative: {}",
        delta
    );
}

#[test]
fn normal_gamma_non_negative() {
    let as_of = date!(2024 - 01 - 01);
    let cap = create_normal_cap(as_of, date!(2027 - 01 - 01), 0.05);
    let floor = create_normal_floor(as_of, date!(2027 - 01 - 01), 0.05);
    let ctx = normal_market(as_of, 0.05);

    let cap_gamma = *cap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .unwrap();

    let floor_gamma = *floor
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .unwrap();

    assert!(
        cap_gamma >= 0.0,
        "Normal cap gamma non-negative: {}",
        cap_gamma
    );
    assert!(
        floor_gamma >= 0.0,
        "Normal floor gamma non-negative: {}",
        floor_gamma
    );
}

#[test]
fn normal_vega_positive() {
    let as_of = date!(2024 - 01 - 01);
    let cap = create_normal_cap(as_of, date!(2027 - 01 - 01), 0.05);
    let ctx = normal_market(as_of, 0.05);

    let vega = *cap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    assert!(vega > 0.0, "Normal cap vega should be positive: {}", vega);
    assert!(vega.is_finite(), "Normal cap vega should be finite");
}

#[test]
fn normal_delta_and_vega_match_bachelier() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01);
    let end = date!(2024 - 06 - 01);

    let caplet = CapFloor {
        id: "CAPLET_NORMAL".into(),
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
        forward_curve_id: "USD_FWD".into(),
        vol_surface_id: "NORMAL_VOL".into(),
        vol_type: CapFloorVolType::Normal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let market = normal_market(as_of, 0.05);
    // Offline Bachelier derivatives, 60/365 to fixing,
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
    assert!((delta - 140_800.724_270_582_4).abs() < 1e-6, "{delta}");
    // Normal vega is reported per 1 bp (0.0001) absolute volatility increment (Rec 06 Cl. 4).
    assert!((vega - 3.995_741_393_160_916).abs() < 1e-8, "{vega}");
}

#[test]
fn normal_vega_reflects_new_year_fixing_roll() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 04 - 01);

    let caplet = CapFloor {
        id: "CAPLET_NORMAL_VEGA".into(),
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
        forward_curve_id: "USD_FWD".into(),
        vol_surface_id: "NORMAL_VOL".into(),
        vol_type: CapFloorVolType::Normal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let market = normal_market(as_of, 0.05);
    let result = caplet
        .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
        .unwrap();
    // January 1 rolls to January 2 on the Federal Reserve calendar.
    // Offline one-day option vega in USD per 1 bp (0.0001) Normal vol (Rec 06 Cl. 4).
    let vega = result.get_measures()["vega"];
    assert!((vega - 0.249_924_964_629_707_3).abs() < 1e-8, "{vega}");
}

#[test]
fn normal_greeks_with_negative_forward() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01);
    let end = date!(2027 - 03 - 01);

    let cap = CapFloor {
        id: "CAP_NEG_FWD".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.0).expect("valid decimal"),
        start_date: start,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_FWD".into(),
        vol_surface_id: "NORMAL_VOL".into(),
        vol_type: CapFloorVolType::Normal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc = build_flat_discount_curve(0.02, as_of, "USD_OIS");
    let fwd = build_flat_forward_curve(-0.005, as_of, "USD_FWD");
    let vol = build_normal_vol_surface(0.005, as_of, "NORMAL_VOL");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_surface(vol);

    let pv = cap.value(&ctx, as_of).unwrap();
    assert!(
        pv.amount().is_finite(),
        "Normal PV should be finite with negative fwd"
    );

    let metrics = [MetricId::Delta, MetricId::Gamma, MetricId::Vega];
    for metric in &metrics {
        let result = cap.price_with_metrics(
            &ctx,
            as_of,
            std::slice::from_ref(metric),
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        );
        assert!(
            result.is_ok(),
            "Normal {:?} should succeed with negative fwd",
            metric
        );
        let val = result.unwrap();
        let value = val.get_measures()[metric.as_str()];
        assert!(
            value.is_finite(),
            "Normal {metric:?} should be finite with negative forward, got {value}"
        );
    }
}

#[test]
fn normal_delta_increases_with_moneyness() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2027 - 01 - 01);
    let ctx = normal_market(as_of, 0.05);

    let delta = |start, strike| {
        create_normal_cap(start, end, strike)
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .map(|result| result.get_measures()["delta"])
    };
    // The one-day Bachelier 8% call is over 110 standard deviations
    // OTM. Its required unit premium is positive below binary64 range.
    let error = delta(as_of, 0.08).expect_err("unrepresentable first premium");
    assert!(
        error
            .to_string()
            .contains("Bachelier premium is outside the representable range"),
        "{error}"
    );
    let atm_full = delta(as_of, 0.05).expect("ATM full strip");
    let itm_full = delta(as_of, 0.02).expect("ITM full strip");
    assert!(itm_full > atm_full && atm_full > 0.0);

    // Independent QuantLib 1.44 normal CDF with quarterly ACT/360
    // accruals, Fed Modified Following resets and ACT/365F option time.
    let start = date!(2024 - 04 - 01);
    let otm_delta = delta(start, 0.08).expect("OTM strip");
    let atm_delta = delta(start, 0.05).expect("ATM strip");
    let itm_delta = delta(start, 0.02).expect("ITM strip");
    assert!(
        (otm_delta - 69.563_124_617_083_13).abs() < 1e-6,
        "{otm_delta}"
    );
    assert!(
        (atm_delta - 1_341_941.363_797_416_2).abs() < 1e-6,
        "{atm_delta}"
    );
    assert!(
        (itm_delta - 2_556_366.794_472_497).abs() < 1e-6,
        "{itm_delta}"
    );

    assert!(
        atm_delta.is_finite(),
        "Normal ATM cap delta should be finite"
    );
    assert!(
        atm_delta > 0.0,
        "Normal ATM cap delta should be positive: {atm_delta}"
    );
    assert!(
        itm_delta > atm_delta,
        "Normal ITM delta ({itm_delta}) > ATM ({atm_delta})"
    );
    assert!(
        atm_delta > otm_delta,
        "Normal ATM delta ({atm_delta}) > OTM ({otm_delta})"
    );
}
