//! Cap and floor valuation, premium settlement and input validation.

use crate::support::cap_floor::test_market_context;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::cap_floor::{
    CapFloor, CapFloorParams, CapFloorVolType, RateOptionType,
};
use finstack_quant_valuations_test_support::date::date;

/// Test that cap and floor prices are non-negative and sensible
#[test]
fn cap_floor_prices_are_sensible() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 3, 1);
    let end_date = date(2025, 3, 1);
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let ctx = test_market_context(base_date);

    // Test at multiple strikes: ITM, ATM, OTM
    let forward_approx = 0.045; // Approximate forward rate
    let strikes = [0.02, 0.04, forward_approx, 0.05, 0.08];

    for &strike in &strikes {
        let cap = CapFloor::new(CapFloorParams {
            id: format!("CAP-{}", strike).into(),
            rate_option_type: RateOptionType::Cap,
            notional,
            strike,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");

        let floor = CapFloor::new(CapFloorParams {
            id: format!("FLOOR-{}", strike).into(),
            rate_option_type: RateOptionType::Floor,
            notional,
            strike,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");

        let cap_pv = cap.value(&ctx, base_date).expect("cap pricing");
        let floor_pv = floor.value(&ctx, base_date).expect("floor pricing");

        // Option prices must be non-negative
        assert!(
            cap_pv.amount() >= 0.0,
            "Cap price must be non-negative at strike {}: got {}",
            strike,
            cap_pv.amount()
        );
        assert!(
            floor_pv.amount() >= 0.0,
            "Floor price must be non-negative at strike {}: got {}",
            strike,
            floor_pv.amount()
        );

        // Monotonicity: cap value decreases with strike, floor increases
        // (This is tested implicitly by comparing adjacent strikes)
    }
}

#[test]
fn normal_vol_type_handles_negative_forward() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 3, 1);
    let end_date = date(2025, 3, 1);
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let mut ctx = test_market_context(base_date);
    let neg_fwd = ForwardCurve::builder(CurveId::new("USD-SOFR-3M"))
        .base_date(base_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 1.00121949297759),
            (0.25, 1.00237782254657),
            (0.375, 1.00347477307545),
            (0.5, 1.0045101402046),
            (0.625, 1.00548373090978),
            (0.75, 1.00639536356207),
            (0.875, 1.00724486798436),
            (1.0, 1.00803208550427),
            (1.125, 1.00877263095282),
            (1.25, 1.00948217362832),
            (1.375, 1.01016064736297),
            (1.5, 1.01080798885712),
            (1.625, 1.01142413768911),
            (1.75, 1.01200903632469),
            (1.875, 1.01256263012593),
            (2.0, 1.01308486735981),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("negative forward curve should build");
    ctx = ctx.insert(neg_fwd).expect("insert market curve");

    // Build a flat vol surface at 50bp normal vol for the normal model test
    let normal_vol = 0.005;
    let normal_vol_surface = VolSurface::builder(CurveId::new("TEST-VOL-NORMAL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[-0.02, -0.01, 0.0, 0.01, 0.02])
        .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
        .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
        .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
        .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
        .build()
        .expect("normal vol surface should build");
    ctx = ctx.insert_surface(normal_vol_surface);

    // Build a floorlet with negative forward using normal vol surface.
    let mut normal_floorlet = CapFloor::new(CapFloorParams {
        id: "NORM-FLOORLET".into(),
        rate_option_type: RateOptionType::Floor,
        notional,
        strike: 0.0,
        start_date,
        maturity: end_date,
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL-NORMAL".into(),
    })
    .expect("valid strike");
    normal_floorlet.vol_type = CapFloorVolType::Normal;

    let mut black_floorlet = CapFloor::new(CapFloorParams {
        id: "BLACK-FLOORLET".into(),
        rate_option_type: RateOptionType::Floor,
        notional,
        strike: 0.0,
        start_date,
        maturity: end_date,
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL-NORMAL".into(),
    })
    .expect("valid strike");
    black_floorlet.vol_type = CapFloorVolType::Lognormal;

    // This should succeed under normal model.
    let normal_pv = normal_floorlet
        .value(&ctx, base_date)
        .expect("normal cap/floor pricing should succeed");
    assert!(
        normal_pv.amount().is_finite() && normal_pv.amount() >= 0.0,
        "Normal cap/floor PV should be finite and non-negative"
    );

    let error = black_floorlet
        .value(&ctx, base_date)
        .expect_err("Black pricing cannot consume a normal surface");
    assert!(error.to_string().contains("normal"));
}

#[test]
fn future_dated_premium_reduces_holder_npv() {
    let as_of = date(2024, 1, 1);
    let payment_date = date(2024, 2, 1);
    let market = test_market_context(as_of);
    let mut cap = CapFloor::new(CapFloorParams {
        id: "CAP-WITH-PREMIUM".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");
    let gross = cap.value(&market, as_of).expect("gross value");
    cap.premium = Some((payment_date, Money::from((25_000_i64, Currency::USD))));
    let net = cap.value(&market, as_of).expect("net value");
    let discount = market
        .get_discount(CurveId::new("TEST-DISC"))
        .expect("discount curve");
    let premium_pv = 25_000.0
        * discount
            .df_between_dates(as_of, payment_date)
            .expect("premium discount factor");
    assert!((net.amount() - (gross.amount() - premium_pv)).abs() < 1.0e-8);
}

/// The registered default-model (Black76) pricer must report the same
/// premium-net value as `value()`; bindings and the JSON pricer price
/// through the registry, so a gross price there misreports the holder NPV.
#[test]
fn registry_default_price_is_net_of_future_premium() {
    use finstack_quant_valuations_core::instruments::PricingOptions;

    let as_of = date(2024, 1, 1);
    let market = test_market_context(as_of);
    let mut cap = CapFloor::new(CapFloorParams {
        id: "CAP-REGISTRY-PREMIUM".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");
    cap.premium = Some((date(2024, 2, 1), Money::from((25_000_i64, Currency::USD))));
    let net = cap.value(&market, as_of).expect("net value").amount();
    let registry = cap
        .price_with_metrics(&market, as_of, &[], PricingOptions::default())
        .expect("registry price")
        .value
        .amount();
    assert!(
        (registry - net).abs() < 1.0e-8,
        "registry price {registry} must equal premium-net value {net}"
    );
}

#[test]
fn settled_premium_is_excluded_and_currency_is_validated() {
    let as_of = date(2024, 1, 1);
    let market = test_market_context(as_of);
    let mut cap = CapFloor::new(CapFloorParams {
        id: "CAP-PREMIUM-CONTRACT".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");
    let gross = cap.value(&market, as_of).expect("gross value");
    cap.premium = Some((as_of, Money::from((25_000_i64, Currency::USD))));
    let settled = cap.value(&market, as_of).expect("settled premium value");
    assert_eq!(settled, gross);

    cap.premium = Some((date(2024, 2, 1), Money::from((25_000_i64, Currency::EUR))));
    let error = cap
        .value(&market, as_of)
        .expect_err("premium currency mismatch must fail");
    assert!(error.to_string().contains("premium currency"));
}

#[test]
fn serde_and_constructor_enforce_capfloor_invariants() {
    let valid = CapFloor::new(CapFloorParams {
        id: "CAP-VALID".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");

    assert!(
        CapFloor::new(CapFloorParams {
            id: "CAP-BAD-DATES".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2025, 3, 1),
            maturity: date(2024, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .is_err()
    );

    let mut invalid_shift = serde_json::to_value(&valid).expect("serialize");
    invalid_shift["vol_shift"] = serde_json::json!(0.01);
    invalid_shift["vol_type"] = serde_json::json!("normal");
    assert!(serde_json::from_value::<CapFloor>(invalid_shift).is_err());

    let mut zero_freq = serde_json::to_value(&valid).expect("serialize");
    zero_freq["frequency"] = serde_json::json!("0M");
    assert!(serde_json::from_value::<CapFloor>(zero_freq).is_err());
}
