//! Bond future pricing benchmarks.
//!
//! Measures performance of bond future operations:
//! - Conversion factor calculation (target: <1ms)
//! - NPV calculation (target: <5ms)
//! - DV01 calculation (target: <50ms)
//! - Bucketed DV01 (target: <200ms)

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{
    BondFuture, DeliverableBond, UstContract, ust_conversion_factor,
};
use std::hint::black_box;
use time::Month;

// Offline projection in bench_model_price, ten long contracts at USD 1,000
// per point from 125.50, before any rounding of the quoted delivery price.
const MARK_USD: f64 = -87_890.131_743_818_55;

fn check_money(value: &Money, currency: Currency) {
    assert_eq!(value.currency(), currency);
    assert!(value.amount().is_finite());
}

// Decimal ±1 bp zero-rate shocks to both the coupon leg and delivery
// discount factor, applied in parallel or with standard triangular weights.
// No intervening coupon or delivery occurs over the one-day theta roll.
fn check_valuation(
    result: &finstack_quant_valuations_core::results::ValuationResult,
    metrics: &[MetricId],
) {
    check_money(&result.value, Currency::USD);
    assert!((result.value.amount() - MARK_USD).abs() < 1e-8);
    assert!(
        result
            .get_measures()
            .values()
            .all(|value| value.is_finite())
    );
    if metrics.contains(&MetricId::Dv01) {
        assert!((result.get_measures()[&MetricId::Dv01] + 421.551_001_880_471_8).abs() < 1e-8);
    }
    if metrics.contains(&MetricId::Theta) {
        assert!(result.get_measures()[&MetricId::Theta].abs() < 1e-8);
    }
    if metrics.contains(&MetricId::BucketedDv01) {
        assert!(
            (result.get_measures()[&MetricId::BucketedDv01] + 421.550_994_894_987_64).abs() < 1e-8
        );
        let expected = [
            ("3m", 20.905_845_081_850_17),
            ("6m", -1.021_999_627_968_309_4),
            ("1y", -3.558_120_165_832_746),
            ("2y", -7.809_666_156_109_796),
            ("3y", -219.455_114_651_588_74),
            ("5y", -210.611_939_375_338_2),
            ("7y", 0.0),
            ("10y", 0.0),
            ("15y", 0.0),
            ("20y", 0.0),
            ("30y", 0.0),
        ];
        assert_eq!(
            result.metric_series(&MetricId::BucketedDv01).len(),
            expected.len()
        );
        for (tenor, amount) in expected {
            let key = MetricId::composite(&MetricId::BucketedDv01, &["USD-TREASURY", tenor]);
            assert!((result.get_measures()[&key] - amount).abs() < 1e-8, "{key}");
        }
    }
}

/// Create a synthetic UST 10Y contract fixture with a one-bond basket.
fn create_ust_10y_future() -> BondFuture {
    let expiry = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let delivery_start = Date::from_calendar_date(2025, Month::March, 21).unwrap();
    let last_delivery_date = Date::from_calendar_date(2025, Month::March, 31).unwrap();

    let basket = vec![DeliverableBond {
        bond: create_ctd_bond(),
        conversion_factor: 0.8234,
    }];

    BondFuture::builder()
        .id(InstrumentId::from("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                expiry,
                last_delivery_date,
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(delivery_start)
        .repo_day_count(finstack_quant_core::dates::DayCount::Act360)
        .deliverable_basket(basket)
        .discount_curve_id(CurveId::from("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

/// Create a CTD bond for testing
fn create_ctd_bond() -> Bond {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2029, Month::January, 15).unwrap();

    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.035).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id(InstrumentId::from("US912828XG33"))
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id(CurveId::from("USD-TREASURY"))
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters")
}

/// Create a realistic market with USD Treasury curve
fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    // Realistic USD Treasury discount curve
    let disc = DiscountCurve::builder("USD-TREASURY")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9890),
            (0.5, 0.9780),
            (1.0, 0.9560),
            (2.0, 0.9140),
            (3.0, 0.8730),
            (5.0, 0.7950),
            (7.0, 0.7210),
            (10.0, 0.6230),
            (15.0, 0.4980),
            (20.0, 0.3920),
            (30.0, 0.2710),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

/// Benchmark conversion factor calculation
fn bench_conversion_factor(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_conversion_factor");
    group.bench_function("ust_10y", |b| {
        let ctd_bond = create_ctd_bond();
        let delivery_month = Date::from_calendar_date(2025, Month::March, 1).unwrap();
        support::bench(
            b,
            || {
                ust_conversion_factor(
                    black_box(UstContract::Zn),
                    black_box(&ctd_bond),
                    black_box(delivery_month),
                )
                .expect("CTD conversion factor")
            },
            |factor| {
                // CME 6% semiannual yield, eight remaining payments and
                // three months to the first. Published to four decimals.
                assert_eq!(*factor, 0.9171);
            },
        );
    });
    group.finish();
}

/// Benchmark model futures price calculation
fn bench_model_price(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_model_price");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        support::bench(
            b,
            || {
                future
                    .fair_price(black_box(&market), black_box(as_of))
                    .expect("bond future fair price")
            },
            |price| {
                // Independently discounted USD 3.5% coupons on QuantLib US
                // settlement dates using 45-digit Hagan-West interpolation,
                // 30/360 accrued to March 21 and the basket factor 0.8234.
                assert!((*price - 116.710_986_825_618_15).abs() < 1e-12);
            },
        );
    });
    group.finish();
}

/// Benchmark Instrument trait value() method
fn bench_instrument_value(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_instrument_value");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        support::bench(
            b,
            || {
                future
                    .value(black_box(&market), black_box(as_of))
                    .expect("bond future instrument value")
            },
            |value| {
                check_money(value, Currency::USD);
                assert!((value.amount() - MARK_USD).abs() < 1e-8);
            },
        );
    });
    group.finish();
}

/// Benchmark DV01 calculation via metrics registry
fn bench_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_dv01");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let metrics = [MetricId::Dv01];
        support::bench(
            b,
            || {
                // Keep the original per-operation request allocation timed.
                let metrics = vec![MetricId::Dv01];
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_valuation(result, &metrics),
        );
    });
    group.finish();
}

/// Benchmark bucketed DV01 calculation
fn bench_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_bucketed_dv01");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let metrics = [MetricId::BucketedDv01];
        support::bench(
            b,
            || {
                // Keep the original per-operation request allocation timed.
                let metrics = vec![MetricId::BucketedDv01];
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_valuation(result, &metrics),
        );
    });
    group.finish();
}

/// Benchmark full pricing with all metrics
fn bench_full_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_full_metrics");
    group.bench_function("ust_10y_all", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let metrics = [MetricId::Dv01, MetricId::BucketedDv01, MetricId::Theta];
        support::bench(
            b,
            || {
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_valuation(result, &metrics),
        );
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_conversion_factor,
    bench_model_price,
    bench_instrument_value,
    bench_dv01,
    bench_bucketed_dv01,
    bench_full_metrics
);
criterion_main!(benches);
