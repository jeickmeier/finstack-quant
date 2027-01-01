//! Linear methods measure rate moves against the forward-rolled opening curve
//! (audit 2026-12-06, Q1; decision D3).
//!
//! Theta rolls the market by conditioning it to T1, which realizes the
//! forwards. A closing market equal to that rolled opening market therefore
//! has no rate move: every P&L is carry. Measuring constant-maturity moves
//! `z1(t) − z0(t)` instead books ≈ DV01 × 2·slope·Δt of rates P&L on a sloped
//! curve and the negative of it in residual.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use std::sync::Arc;
use time::macros::date;

/// Zero curve z(t) = 3% + 10bp·t, sampled every half year to 15y.
fn sloped_curve(base: Date) -> DiscountCurve {
    let knots = [
        (0.0, 1.0),
        (0.5, 0.9848656924003448),
        (1.0, 0.9694755730760259),
        (1.5, 0.9538489055537203),
        (2.0, 0.9380049995307295),
        (2.5, 0.9219631718378983),
        (3.0, 0.9057427080235485),
        (3.5, 0.8893628246623413),
        (4.0, 0.8728426324887193),
        (4.5, 0.8562011004499868),
        (5.0, 0.8394570207692074),
        (5.5, 0.8226289751029447),
        (6.0, 0.8057353018734796),
        (6.5, 0.7887940648495285),
        (7.0, 0.7718230230437034),
        (7.5, 0.7548396019890073),
        (8.0, 0.7378608664505911),
        (8.5, 0.7209034946228396),
        (9.0, 0.703983753855621),
        (9.5, 0.6871174779472747),
        (10.0, 0.6703200460356393),
        (10.5, 0.6536063631121681),
        (11.0, 0.6369908421779825),
        (11.5, 0.6204873880545768),
        (12.0, 0.6041093828558647),
        (12.5, 0.5878696731223465),
        (13.0, 0.5717805586124209),
        (13.5, 0.5558537827402732),
        (14.0, 0.5401005246443706),
        (14.5, 0.5245313928654044),
        (15.0, 0.5091564206075492),
    ];
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("sloped curve")
}

#[test]
fn linear_methods_book_no_rates_pnl_when_the_curve_rolls_down_its_forwards() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 02 - 14);
    let bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2035 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.045).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("SLOPE-BOND".into())
            .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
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
    let market_t0 = MarketContext::new().insert(sloped_curve(as_of_t0)).unwrap();
    // The closing market is the opening one with its forwards realized.
    let market_t1 = market_t0.condition(as_of_t1).unwrap();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    for method in [
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        // Constant-maturity measurement would book ≈ −DV01 × 2·10bp·30/365
        // ≈ −$13k here. The forward-rolled move is exactly zero.
        assert!(
            pnl.rates_curves_pnl.amount().abs() < 1.0,
            "{method:?}: rates {} on an unchanged (forward-realized) market; notes {:?}",
            pnl.rates_curves_pnl.amount(),
            pnl.meta.notes
        );
    }
}

/// Taylor measures DV01 at the horizon (the opening curves rolled to T1,
/// valued at T1), so over a long window it sees the bond's shortened
/// duration. With a T0 DV01 a one-year bond's rates P&L over three months
/// overstates the move's effect by about a quarter and leaves it in residual.
/// What remains without gamma is the convexity term, about 0.2% here.
#[test]
fn taylor_dv01_is_measured_at_the_horizon() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
    use finstack_quant_core::types::CurveId;
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 04 - 15);
    let bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2026 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.045).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("SHORT-BOND".into())
            .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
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
    let market_t0 = MarketContext::new().insert(sloped_curve(as_of_t0)).unwrap();
    let rolled = market_t0.condition(as_of_t1).unwrap();
    let market_t1 = rolled
        .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
            .into_bump(BumpSpec::parallel_bp(50.0))])
        .unwrap();
    // Two remaining payments of USD 225k and USD 10.225m.
    // Independently discounted using log-linear 6m and 12m factors
    // conditioned to Apr 15. Central one bp DV01, no gamma.
    let held = instrument.value(&rolled, as_of_t1).unwrap();
    let bumped = instrument.value(&market_t1, as_of_t1).unwrap();
    assert!(
        (held.amount() - 10_211_014.67990031).abs() < 1e-6,
        "{held:?} {bumped:?}"
    );
    assert!((bumped.amount() - 10_173_182.30934874).abs() < 1e-6);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(
        (pnl.rates_curves_pnl.amount() + 37_903.32405223).abs() < 0.01,
        "rates {}, notes {:?}",
        pnl.rates_curves_pnl.amount(),
        pnl.meta.notes
    );
    assert!(
        (pnl.residual.amount() - 70.95350066).abs() < 0.01,
        "{}",
        pnl.residual
    );
}
