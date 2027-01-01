//! Normal (Bachelier) model Greeks validation tests.
//!
//! Validates that when `vol_type = Normal`, the delta, gamma, and vega calculators
//! use the Bachelier model. The numerical cases use offline analytical values.
//!
//! # Market Context
//!
//! Bachelier (normal) vol is the standard for EUR ESTR caps/floors in negative-rate
//! environments. Getting the Greeks wrong here causes unhedged risk.
//!
//! # References
//!
//! - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models*, Ch. 1.
//! - QuantLib `BachelierCapFloorEngine`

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

fn flat_fwd(rate: f64, base: Date, id: &str) -> ForwardCurve {
    ForwardCurve::flat(id, base, rate, DayCount::Act360).unwrap()
}

fn flat_disc(rate: f64, base: Date, id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        id,
        base,
        &[(0.0, rate), (1.0, rate), (5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn flat_normal_vol_surface(sigma: f64, id: &str) -> VolSurface {
    // Normal vol surface with rate-level strikes (can be negative)
    VolSurface::builder(id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 0.5, 1.0, 2.0])
        .secondary_values(&[-0.02, -0.01, 0.0, 0.01, 0.02])
        .row(&[sigma, sigma, sigma, sigma, sigma])
        .row(&[sigma, sigma, sigma, sigma, sigma])
        .row(&[sigma, sigma, sigma, sigma, sigma])
        .row(&[sigma, sigma, sigma, sigma, sigma])
        .build()
        .unwrap()
}

fn make_caplet(
    _as_of: Date,
    fixing: Date,
    payment: Date,
    _forward_rate: f64,
    strike: f64,
    vol_type: CapFloorVolType,
    is_cap: bool,
) -> CapFloor {
    let rate_option_type = if is_cap {
        RateOptionType::Caplet
    } else {
        RateOptionType::Floorlet
    };
    CapFloor {
        id: "TEST".into(),
        rate_option_type,
        notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        strike: Decimal::try_from(strike).unwrap(),
        start_date: fixing,
        maturity: payment,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "DISC".into(),
        index_id: None,
        forward_curve_id: "FWD".into(),
        vol_surface_id: "VOL".into(),
        vol_type,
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

fn context_from(as_of: Date, fwd_rate: f64, normal_sigma: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_disc(0.02, as_of, "DISC"))
        .expect("insert market curve")
        .insert(flat_fwd(fwd_rate, as_of, "FWD"))
        .expect("insert market curve")
        .insert_surface(flat_normal_vol_surface(normal_sigma, "VOL"))
}

// Sign & non-negativity tests

/// Normal-model gamma must be non-negative for both caplet and floorlet.
#[test]
fn normal_gamma_non_negative() {
    let as_of = date!(2024 - 01 - 01);
    let fixing = date!(2024 - 04 - 01);
    let payment = date!(2024 - 07 - 01);
    let ctx = context_from(as_of, 0.02, 0.005);

    for is_cap in [true, false] {
        let inst = make_caplet(
            as_of,
            fixing,
            payment,
            0.02,
            0.02,
            CapFloorVolType::Normal,
            is_cap,
        );
        let result = inst
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::Gamma],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("pricing should succeed");
        let gamma = *result.get_measures().get("gamma").unwrap();
        assert!(
            gamma >= 0.0,
            "Normal gamma must be non-negative (is_cap={is_cap}): got {gamma}"
        );
    }
}

/// Normal-model vega must be positive for both caplet and floorlet.
#[test]
fn normal_vega_positive() {
    let as_of = date!(2024 - 01 - 01);
    let fixing = date!(2024 - 04 - 01);
    let payment = date!(2024 - 07 - 01);
    let ctx = context_from(as_of, 0.02, 0.005);

    for is_cap in [true, false] {
        let inst = make_caplet(
            as_of,
            fixing,
            payment,
            0.02,
            0.02,
            CapFloorVolType::Normal,
            is_cap,
        );
        let result = inst
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::Vega],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("pricing should succeed");
        let vega = *result.get_measures().get("vega").unwrap();
        assert!(
            vega > 0.0,
            "Normal vega must be positive (is_cap={is_cap}): got {vega}"
        );
    }
}

// Negative-rate environment: normal model handles it, black model fails

/// Normal model must price successfully with negative forward rate.
#[test]
fn normal_model_prices_negative_forward() {
    let as_of = date!(2024 - 01 - 01);
    let fixing = date!(2024 - 04 - 01);
    let payment = date!(2024 - 07 - 01);

    let caplet = make_caplet(
        as_of,
        fixing,
        payment,
        -0.005,
        0.0,
        CapFloorVolType::Normal,
        true,
    );
    let ctx = context_from(as_of, -0.005, 0.003);

    let result = caplet
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Delta, MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("normal model must handle negative forward");

    let pv = result.value.amount();
    let delta = *result.get_measures().get("delta").unwrap();
    let vega = *result.get_measures().get("vega").unwrap();

    assert!(
        pv.is_finite() && pv >= 0.0,
        "PV must be finite and non-negative: {pv}"
    );
    assert!(delta.is_finite(), "Delta must be finite: {delta}");
    assert!(
        vega.is_finite() && vega >= 0.0,
        "Vega must be finite and non-negative: {vega}"
    );
}

// Offline Bachelier derivatives on the 91-day ACT/360 coupon. Expiry
// is 92/365 (TARGET Easter Monday rolls to April 2). Payment is 182/360. Delta is EUR per
// unit forward and vega is EUR per 0.01 normal volatility. The 1e-6
// allowance covers floating-point conversion of the forward factors.
#[test]
fn normal_caplet_delta_and_vega_match_bachelier() {
    let as_of = date!(2024 - 01 - 01);
    let caplet = make_caplet(
        as_of,
        date!(2024 - 04 - 01),
        date!(2024 - 07 - 01),
        0.02,
        0.02,
        CapFloorVolType::Normal,
        true,
    );
    let result = caplet
        .price_with_metrics(
            &context_from(as_of, 0.02, 0.005),
            as_of,
            &[MetricId::Delta, MetricId::Vega],
            Default::default(),
        )
        .unwrap();
    let delta = result.get_measures()["delta"];
    let vega = result.get_measures()["vega"];
    assert!((delta - 127_131.175_048_914_08).abs() < 1e-6, "{delta}");
    // Normal vega is reported per 1 bp (0.0001) absolute volatility increment (Rec 06 Cl. 4).
    assert!((vega - 5.010_913_036_182_218).abs() < 1e-8, "{vega}");
}

/// Differentiating caplet minus floorlet PV by the forward rate gives
/// notional times the discounted accrual fraction.
#[test]
fn normal_caplet_floorlet_delta_parity() {
    let as_of = date!(2024 - 01 - 01);
    let fixing = date!(2024 - 04 - 01);
    let payment = date!(2024 - 07 - 01);
    let ctx = context_from(as_of, 0.02, 0.005);

    let cap_inst = make_caplet(
        as_of,
        fixing,
        payment,
        0.02,
        0.02,
        CapFloorVolType::Normal,
        true,
    );
    let floor_inst = make_caplet(
        as_of,
        fixing,
        payment,
        0.02,
        0.02,
        CapFloorVolType::Normal,
        false,
    );

    let cap_result = cap_inst
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let floor_result = floor_inst
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let cap_delta = *cap_result.get_measures().get("delta").unwrap();
    let floor_delta = *floor_result.get_measures().get("delta").unwrap();

    assert!(
        cap_delta > 0.0,
        "Expected positive caplet delta, got {cap_delta}"
    );
    assert!(
        floor_delta < 0.0,
        "Expected negative floorlet delta, got {floor_delta}"
    );

    // Direct Bachelier references for each side retain the discounted
    // accrual invariant without offsetting a common pricing error.
    assert!(
        (cap_delta - 127_131.175_048_914_08).abs() < 1e-6,
        "{cap_delta}"
    );
    assert!(
        (floor_delta - (-123_103.616_405_025_42)).abs() < 1e-6,
        "{floor_delta}"
    );
}
