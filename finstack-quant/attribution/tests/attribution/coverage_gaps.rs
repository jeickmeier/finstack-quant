//! Coverage for scenario classes previously untested: a coupon paying inside
//! the attribution window, negative-rate regimes, discount-vs-forward basis
//! moves, and vol smile/skew changes.

use crate::attribution_support::TestInstrument;
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, attribute_pnl,
    attribute_pnl_metrics_based,
};
use finstack_quant_core::config::{FinstackConfig, results_meta};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use std::sync::Arc;
use time::macros::date;

fn flat_discount(id: &str, as_of: finstack_quant_core::dates::Date, rate: f64) -> DiscountCurve {
    let tenors = [0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0];
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();
    DiscountCurve::builder(id)
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

/// A coupon paying strictly inside `(T0, T1]` must satisfy the
/// total-return identity — `total_pnl = mark_to_market_pnl + coupon` with the
/// coupon visible in `carry_detail.coupon_income` — the classic
/// dirty-price/total-return defect class.
#[test]
fn coupon_payment_inside_window_keeps_total_return_identity() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 25);

    // Semiannual 5% bond with coupon dates Jan-20 / Jul-20: the window
    // contains exactly one coupon (2025-01-20, a Monday).
    let bond = {
    let __issue = date!(2024 - 07 - 20);
    let __maturity = date!(2029 - 07 - 20);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            .id("COUPON-WINDOW-BOND".into())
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

    // IDENTICAL markets (the same curve object on both dates): every market
    // factor is zero and the entire P&L is the date roll + the coupon.
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve");

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market,
                &market,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("attribution over a coupon date should succeed");

    let cd = attribution
        .carry_detail
        .as_ref()
        .expect("carry_detail must be present");
    // US settlement calendar, Jan 21 coupon USD 25,000. Eleven days
    // earned on 30/360 between Jan 16 and Jan 27 settlements. Flat Street yield at Jan 16 settlement is
    // 4.0389822496% semiannual. Under VALUATIONS-BONDS-19 §4–§5 direct horizon
    // settlement-yield repricing `VY = F_H * Q_H(y) + Δ_H` at Jan 25 (T+1 Jan 27),
    // offline 50-digit Decimal gives pull_to_par = -358.1014273948 and
    // roll_down = -14.4156992928. One cent covers solver precision.
    assert!(
        (cd.coupon_income.as_ref().unwrap().total.amount() - 1_527.77777778).abs() < 1e-6,
        "{cd:?}"
    );
    assert!(
        (cd.pull_to_par.unwrap().amount() + 358.10142739).abs() < 0.01,
        "{cd:?}"
    );
    assert!((cd.roll_down.as_ref().unwrap().total.amount() + 14.41569929).abs() < 0.01);
    assert!((cd.total.amount() - 1_155.26065109).abs() < 1e-6);
    assert!((attribution.carry.amount() - 1_155.26065109).abs() < 1e-6);
    assert!((attribution.total_pnl.amount() - 1_155.26065109).abs() < 1e-6);
    assert!((attribution.mark_to_market_pnl.unwrap().amount() + 23_844.73934891).abs() < 1e-6);
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual must be ~0, got {}",
        attribution.residual.amount()
    );
}

/// Negative-rate regimes (EUR/JPY/CHF history) must attribute cleanly:
/// the sign convention holds (rates up → long bond loses) and nothing in the
/// measurement chain clamps or NaNs on negative zero rates / DF > 1.
#[test]
fn negative_rates_regime_attribution_succeeds() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.01).expect("valid rate fixture");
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
            .id("NEG-RATES-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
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
            .discount_curve_id("EUR-OIS".into())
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

    // -50bp → -40bp: rates rise (less negative).
    let market_t0 = MarketContext::new()
        .insert(flat_discount("EUR-OIS", as_of_t0, -0.0050))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_discount("EUR-OIS", as_of_t1, -0.0040))
        .expect("insert market curve");

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("negative-rate attribution should succeed");

    // Independent EUR 1% semiannual coupon ladder (usny ModifiedFollowing)
    // with log-linear ACT/365F discounts at -50bp and -40bp.
    assert!(
        (attribution.total_pnl.amount() + 5228.96287).abs() < 0.01,
        "{}",
        attribution.total_pnl
    );
    assert!((attribution.rates_curves_pnl.amount() + 5214.22556).abs() < 0.01);
    assert!((attribution.carry.amount() + 14.73731).abs() < 0.01);
    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "rates up (−50bp → −40bp) must show a loss on a long bond, got {}",
        attribution.rates_curves_pnl.amount()
    );
    assert!(
        attribution.carry.amount().is_finite(),
        "carry must be finite in a negative-rate regime"
    );
    assert!(
        attribution.residual_within_tolerance(None, None),
        "residual must stay within the parallel-method tolerance, got {}",
        attribution.residual.amount()
    );
}

/// A basis move (forward/projection curve moves, discount curve does
/// not) must be attributed to the rates factor via the forward curve's
/// key-rate DV01 — the metrics-based path previously measured discount curves
/// only and sent the entire move to the residual.
#[test]
fn metrics_based_attributes_forward_curve_basis_move() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let fwd = |as_of: finstack_quant_core::dates::Date, rate: f64| {
        ForwardCurve::flat(
            "USD-SOFR-3M",
            as_of,
            rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .unwrap()
    };

    // Discount unchanged; forward +10bp — a pure basis move.
    let market_t0 = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve")
        .insert(fwd(as_of_t0, 0.0200))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of_t1, 0.04))
        .expect("insert market curve")
        .insert(fwd(as_of_t1, 0.0210))
        .expect("insert market curve");

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "BASIS-SWAP",
            Money::new(0.0, Currency::USD).expect("valid money fixture"),
        )
        .with_discount_curves(&["USD-OIS"])
        .with_forward_curves(&["USD-SOFR-3M"]),
    );

    // Per-tenor key-rate DV01 on BOTH curves; only the forward curve moves.
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Theta, 0.0);
    measures.insert(MetricId::custom("bucketed_dv01::USD-OIS::1y"), -300.0);
    measures.insert(MetricId::custom("bucketed_dv01::USD-OIS::5y"), -900.0);
    measures.insert(MetricId::custom("bucketed_dv01::USD-SOFR-3M::1y"), -120.0);
    measures.insert(MetricId::custom("bucketed_dv01::USD-SOFR-3M::5y"), -480.0);

    // Expected: forward DV01s × +10bp; discount contributes 0.
    let expected_rates = -6_000.0;

    let meta = results_meta();
    let p0 = 1_000_000.0;
    let val_t0 = ValuationResult::stamped_with_meta(
        "BASIS-SWAP",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures.clone())
    .expect("finite measures");
    let val_t1 = ValuationResult::stamped_with_meta(
        "BASIS-SWAP",
        as_of_t1,
        Money::new(994_125.0, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures)
    .expect("finite measures");

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    assert!(
        (attribution.rates_curves_pnl.amount() - expected_rates).abs() < 1.0,
        "the basis move must be attributed via the forward key-rate DV01: \
         expected {expected_rates}, got {}",
        attribution.rates_curves_pnl.amount()
    );
    assert!(
        (attribution.residual.amount() - 125.0).abs() < 1.0,
        "the independent USD 125 unexplained component must remain in residual, got {}",
        attribution.residual.amount()
    );
}
