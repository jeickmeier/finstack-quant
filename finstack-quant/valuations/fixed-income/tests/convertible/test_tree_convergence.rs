//! Tree convergence tests for convertible bond pricing.
//!
//! Verifies that the binomial tree pricer converges to a stable value as
//! the number of tree steps increases.
//!
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use time::Month;

use super::fixtures::with_tree_steps;

/// Create a simple convertible bond for convergence testing.
///
/// Parameters chosen for numerical stability:
/// - 5Y maturity (sufficient for tree to demonstrate convergence)
/// - 5% coupon (typical for convertible)
/// - 10:1 conversion ratio (ATM conversion at $100 spot)
fn create_test_convertible() -> ConvertibleBond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let conversion_spec = ConversionSpec {
        ratio: Some(10.0), // 10 shares per $1000 bond → conversion price = $100
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                // 5% coupon
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    ConvertibleBond {
        id: "CONV-TEST".to_string().into(),
        notional: Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        settlement_days: None,
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "EQUITY".into(),
        vol_surface_id: "EQUITY-VOL".into(),
        div_yield_id: Some("EQUITY-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
            fixed_coupon,
        ),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Create a market context with flat curves for deterministic testing.
///
/// Parameters:
/// - 5% discount rate (flat curve)
/// - $100 spot price (ATM for 10:1 conversion ratio)
/// - 25% implied volatility
/// - 2% dividend yield
fn create_test_market(base_date: Date) -> MarketContext {
    let discount_curve = DiscountCurve::flat("USD-OIS", base_date, 0.05, DayCount::Act365F)
        .expect("flat discount curve");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "EQUITY",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        ) // ATM
        .insert_price(
            "EQUITY-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        ) // 25% vol
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        ) // 2% div yield
}

#[test]
fn dated_coupons_preserve_the_minimum_aligned_resolution() {
    let bond = create_test_convertible();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);

    // Independent NumPy CRR with flat 5%, dated ACT/365F coupons and
    // zero-mean exercise correction. Coupons vest at accrual end and
    // retain Following payment dates. USD 1e-7 covers rollback roundoff.
    // The default requests 200 steps, which aligns to 1,826 daily nodes.
    let default_price = price_convertible_bond(&bond, &market, as_of)
        .expect("standard tree")
        .amount();
    assert!(
        (default_price - 1_252.668_223_267_179_7).abs() < 1e-7,
        "{default_price}"
    );
    for (steps, reference) in [
        (100, 1_252.668_223_267_179_7),
        (1_826, 1_252.668_223_267_179_7),
        (1_827, 1_252.665_747_156_991),
        (3_652, 1_252.665_747_156_991),
    ] {
        let actual = price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount();
        assert!(
            (actual - reference).abs() < 1e-7,
            "steps={steps}, price={actual}"
        );
    }
}

#[test]
fn zero_coupon_without_dividends_converges_to_the_european_limit() {
    let mut bond = create_test_convertible();
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.div_yield_id = None;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);

    // Early conversion has no benefit with no dividends and positive rates.
    // Independent Black-Scholes call plus discounted redemption at 5%,
    // T=1826/365, spot and strike 100, vol 25%, scaled by ten shares.
    let limit = 1_103.840_779_582_712;
    for (steps, max_error) in [(100, 0.1), (200, 0.05), (400, 0.025), (1000, 0.01)] {
        let price = price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount();
        assert!((price - limit).abs() < max_error, "{steps}: {price}");
    }
}

/// Regression test for Rec 03 / Rec 17 TF ATM gamma convergence:
/// Replays the exact `usd_convertible_tf_atm_3y` specification (3Y zero-coupon
/// American convertible, $1M face, 10,000 shares, spot 100, r=4%, q=3%,
/// hazard=2%, R=0%, vol=30%) under `ModelKey::TsiveriotisFernandes` across
/// step counts 100..2192 and verifies that:
/// 1. American TF ATM gamma converges smoothly without lattice-phase
///    oscillation (previously oscillated 137.8 -> 99.7 -> 60.3 -> 126.5 ->
///    134.5 -> 71.6; now settles tightly near 82.58 shares/USD).
/// 2. European (maturity-only) TF ATM delta and gamma converge monotonically
///    to the independent closed-form asset-or-nothing + cash-or-nothing
///    values (Delta = 6096.760245, Gamma = 64.305126 at ±1% spot bump).
#[test]
fn tf_atm_gamma_converges_cleanly_across_step_counts() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = Date::from_calendar_date(2026, Month::April, 30).expect("date");
    let maturity = Date::from_calendar_date(2029, Month::April, 30).expect("date");

    let build_tf_bond = |policy: ConversionPolicy, steps: usize| -> ConvertibleBond {
        let mut bond = ConvertibleBond {
            id: "USD-CONVERTIBLE-TF-ATM-3Y".to_string().into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            issue_date: as_of,
            maturity,
            settlement_days: None,
            quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: Some("ACME-HAZARD".into()),
            recovery_rate: Some(0.0),
            conversion: ConversionSpec {
                ratio: Some(10_000.0),
                price: None,
                policy,
                anti_dilution: AntiDilutionPolicy::None,
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            },
            spot_id: "ACME-SPOT".into(),
            vol_surface_id: "ACME-VOL".into(),
            div_yield_id: Some("ACME-DIVYIELD".into()),
            call_put: None,
            soft_call_trigger: None,
            resolved_settlement: None,
            cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: rust_decimal::Decimal::ZERO,
                    schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: Tenor::annual(),
                            day_count: DayCount::Act365F,
                            business_day_convention: BusinessDayConvention::Unadjusted,
                            calendar_id: Some("weekends_only".into()),
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("schedule"),
                },
            ),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        };
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
        bond
    };

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("disc")
        .insert(HazardCurve::flat("ACME-HAZARD", as_of, 0.02, 0.0, DayCount::Act365F).expect("hzd"))
        .expect("hzd")
        .insert_price(
            "ACME-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price("ACME-VOL", MarketScalar::unitless(0.30).expect("vol"))
        .insert_price("ACME-DIVYIELD", MarketScalar::unitless(0.03).expect("div"));

    // 1. American voluntary TF ATM gamma across 100..2192 steps.
    let step_grid = [100_usize, 200, 400, 800, 1096, 2192];
    let mut american_gammas = Vec::with_capacity(step_grid.len());
    for &steps in &step_grid {
        let bond = build_tf_bond(ConversionPolicy::Voluntary, steps);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Gamma],
                PricingOptions::default().with_model(ModelKey::TsiveriotisFernandes),
            )
            .expect("TF American greeks");
        let delta = result.get_measures()["delta"];
        let gamma = result.get_measures()["gamma"];
        assert!(
            (delta - 6_833.5).abs() < 5.0,
            "steps={steps}: delta={delta}"
        );
        assert!(
            (gamma - 82.58).abs() < 0.30,
            "steps={steps}: gamma={gamma} drifted from smooth limit ~82.58"
        );
        american_gammas.push(gamma);
    }
    // High-resolution convergence: 400 -> 800 -> 1096 -> 2192 stay within 0.06 shares/USD (< 0.08%).
    let max_hi = american_gammas[2..]
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let min_hi = american_gammas[2..]
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    assert!(
        max_hi - min_hi < 0.06,
        "TF ATM gamma dispersion across 400..2192 steps too wide: {american_gammas:?}"
    );
    // Fine-grid step-doubling difference (1096 vs 2192) is under 0.02 shares/USD (< 0.025%).
    assert!(
        (american_gammas[5] - american_gammas[4]).abs() < 0.02,
        "1096 vs 2192 gamma diff: {} vs {}",
        american_gammas[4],
        american_gammas[5]
    );

    // 2. European maturity-only TF ATM delta & gamma vs closed-form analytical
    //    asset-or-nothing call + cash-or-nothing put (1% central bump:
    //    Delta = 6096.760245, Gamma = 64.305126).
    let analytical_delta = 6_096.760_245;
    let analytical_gamma = 64.305_126;
    let mut prev_err = f64::INFINITY;
    for &steps in &step_grid {
        let bond = build_tf_bond(
            ConversionPolicy::Window {
                start: maturity,
                end: maturity,
            },
            steps,
        );
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Gamma],
                PricingOptions::default().with_model(ModelKey::TsiveriotisFernandes),
            )
            .expect("TF European greeks");
        let delta = result.get_measures()["delta"];
        let gamma = result.get_measures()["gamma"];
        let gamma_err = (gamma - analytical_gamma).abs();
        assert!(
            gamma_err < prev_err,
            "European TF gamma error must decrease monotonically: steps={steps}, err={gamma_err}, prev={prev_err}"
        );
        prev_err = gamma_err;
        if steps >= 1096 {
            assert!(
                (delta - analytical_delta).abs() / analytical_delta < 5e-5,
                "steps={steps}: delta={delta} vs {analytical_delta}"
            );
            assert!(
                gamma_err / analytical_gamma < 5e-4,
                "steps={steps}: gamma={gamma} vs {analytical_gamma}"
            );
        }
    }
}

/// Rec 02 §1 & Rec 03 §7: Vega on a surface with an ACT/360 `expiry_clock`
/// bumps the native Black surface grid by ±h_vol in its source clock and
/// reapplies the variance-clock bridge `σ_tree = σ_source * sqrt(T_source/T_tree)`,
/// so Vega is scaled by `sqrt(365/360)` relative to an ACT/365F scalar bump
/// at the same bridged volatility.
#[test]
fn vega_bumps_active_vol_surface_grid_with_variance_clock_bridge() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date"); // 365 days
    let mut bond = create_test_convertible();
    bond.issue_date = as_of;
    bond.maturity = maturity;
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        Tenor::annual(),
        DayCount::Act365F,
    )
    .expect("zero coupon");

    let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
        .expect("ACT/360 clock");
    let surface = VolSurface::builder("EQUITY-VOL")
        .expiries(&[0.5, 1.5])
        .secondary_values(&[80.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(clock)
        .row(&[0.25, 0.25])
        .row(&[0.25, 0.25])
        .build()
        .expect("surface");

    let base_market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("disc")
        .insert_price("EQUITY", MarketScalar::unitless(100.0).expect("spot"))
        .insert_price("EQUITY-DIVYIELD", MarketScalar::unitless(0.0).expect("div"));

    let surface_market = base_market.clone().insert_surface(surface);
    let surface_res = bond
        .price_with_metrics(
            &surface_market,
            as_of,
            &[MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("surface vega");

    // Independent offline Black-Scholes closed-form references for 1Y zero-coupon
    // zero-dividend convertible (T = 1.0 ACT/365F, S = K = 100, r = 4%, N = 1000,
    // ratio = 10, ACT/360 sigma = 0.25 => bridged ACT/365F sigma = 0.2517301244498869):
    // - PV = 1079.822675779967 USD
    // - Vega (ACT/365F scalar ±0.01) = 3.830812026771 USD/vol-pt
    // - Vega (ACT/360 surface ±0.01, re-bridged) = 3.857321860306 USD/vol-pt
    const BRIDGED_VOL: f64 = 0.251_730_124_449_886_9;
    const BS_PV: f64 = 1_079.822_675_779_967;
    const BS_VEGA_ACT365F: f64 = 3.830_812_026_771;
    const BS_VEGA_ACT360: f64 = 3.857_321_860_306;

    let scalar_market = base_market.insert_price(
        "EQUITY-VOL",
        MarketScalar::unitless(BRIDGED_VOL).expect("bridged scalar"),
    );
    let scalar_res = bond
        .price_with_metrics(
            &scalar_market,
            as_of,
            &[MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("scalar vega");

    assert!(
        (surface_res.value.amount() - BS_PV).abs() < 0.05,
        "surface PV {} vs BS {BS_PV}",
        surface_res.value.amount()
    );
    assert!(
        (surface_res.value.amount() - scalar_res.value.amount()).abs() < 1e-10,
        "PV mismatch: {} vs {}",
        surface_res.value.amount(),
        scalar_res.value.amount()
    );
    let vega_surface = surface_res.get_measures()["vega"];
    let vega_scalar = scalar_res.get_measures()["vega"];
    assert!(
        (vega_scalar - BS_VEGA_ACT365F).abs() < 0.01,
        "ACT/365F scalar vega {vega_scalar} vs BS {BS_VEGA_ACT365F}"
    );
    assert!(
        (vega_surface - BS_VEGA_ACT360).abs() < 0.01,
        "ACT/360 surface vega {vega_surface} vs BS {BS_VEGA_ACT360}"
    );
    assert!(
        vega_surface > vega_scalar + 0.02,
        "ACT/360 surface vega ({vega_surface}) must exceed ACT/365F scalar vega ({vega_scalar}) by variance-clock bridge"
    );
}
