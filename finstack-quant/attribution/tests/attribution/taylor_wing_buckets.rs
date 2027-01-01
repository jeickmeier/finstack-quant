//! Key-rate wing-bucket regression tests for Taylor attribution.
//!
//! REGRESSION: `key_rate_bump_spec` previously passed
//! `prev = 0.0` for the first bucket (understating sub-3M DV01 — a 1M knot
//! got triangular weight 1/3 instead of the flat 1.0 of the left-wing half
//! triangle, breaking the Σwᵢ(t)=1 partition) and `next = f64::INFINITY` for
//! the last bucket (NaN triangular weight for any knot beyond 30Y, which
//! errored the bump and silently dropped the ENTIRE rates factor for that
//! curve into the residual with only a tracing warn).
//!
//! These tests pin the fixed behavior with curves carrying real wing knots:
//! a 1M pillar on the short end and a 40Y pillar on the long end.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use std::sync::Arc;
use time::Month;

fn df_from_rate(rate: f64, years: f64) -> f64 {
    finstack_quant_core::cashflow::flat_discount_factor(rate, years)
        .expect("valid continuous zero quote")
}

/// Flat curve with explicit wing pillars: 1M on the short end, 40Y on the
/// long end (40Y/50Y pillars are routine on EUR/GBP/USD long curves).
fn build_wing_curve(
    curve_id: &str,
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> DiscountCurve {
    let tenors = [
        0.0,
        0.08333333333333333,
        0.25,
        1.0,
        2.0,
        5.0,
        10.0,
        20.0,
        30.0,
        40.0,
    ];
    let knots: Vec<(f64, f64)> = tenors.iter().map(|&t| (t, df_from_rate(rate, t))).collect();
    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn attribute_bond_on_wing_curve(maturity_year: i32) -> finstack_quant_attribution::PnlAttribution {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let bond = {
    let __issue = create_date(2025, Month::January, 1).unwrap();
    let __maturity = create_date(maturity_year, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("WING-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    let market_t0 = MarketContext::new()
        .insert(build_wing_curve("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve");
    // Parallel +10bp move across the whole curve, including the wing pillars.
    let market_t1 = MarketContext::new()
        .insert(build_wing_curve("USD-OIS", as_of_t1, 0.041))
        .expect("insert market curve");

    attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution should succeed on a curve with wing knots")
}

/// A curve with a 40Y pillar must not lose its entire rates factor: before
/// the fix the last-bucket bump errored (NaN weight at t=40 from the ∞
/// sentinel) and the whole curve's rates P&L was dropped into the residual.
#[test]
fn taylor_long_end_wing_knot_does_not_drop_rates_factor() {
    let attribution = attribute_bond_on_wing_curve(2055);

    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "long bond + rates up must show a rates loss, got {}",
        attribution.rates_curves_pnl
    );
    // Offline USNY ladder with linear DF interpolation, conditioned
    // to Jan 16. First moments on the 11 triangular zero-rate buckets
    // give the tangent, the full reprice includes USD 375 of convexity.
    // Allow a dollar for the 1 bp numerical derivative on the long end.
    assert!(
        (attribution.rates_curves_pnl.amount() + 17_524.676045).abs() < 1.0,
        "{}",
        attribution.rates_curves_pnl
    );
    assert!((attribution.residual.amount() - 375.107569).abs() < 1.0);
}

/// A short-dated bond whose PV lives entirely below the 3M bucket must have
/// its rates move fully explained: before the fix the first bucket's
/// rising-triangle weight (t/0.25) understated sub-3M DV01 by up to ~67%,
/// pushing the lost short-end P&L into the residual.
#[test]
fn taylor_short_end_wing_explains_sub_3m_rates_move() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // Zero-coupon style short bond: single principal cashflow ~2 months out,
    // discounted off the 1M/3M segment of the curve.
    let bond = {
    let __issue = create_date(2025, Month::January, 1).unwrap();
    let __maturity = create_date(2025, Month::March, 15).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("WING-BOND-SHORT".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    let market_t0 = MarketContext::new()
        .insert(build_wing_curve("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(build_wing_curve("USD-OIS", as_of_t1, 0.041))
        .expect("insert market curve");

    let attribution = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution should succeed on a short-dated bond");

    let rates = attribution.rates_curves_pnl.amount();
    let residual = attribution.residual.amount();
    assert!(
        rates < 0.0,
        "short bond + rates up must show a rates loss, got {rates}"
    );
    // USD 1m paid Mar 17 (60 days), all in the 3m bucket. A cent
    // covers finite-difference curvature on that one cashflow.
    assert!((rates + 164.25117380).abs() < 0.01, "{rates}, {residual}");
    assert!((residual - 1.40751046).abs() < 0.01);
}
