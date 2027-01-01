//! Callable bond on the joint rates-credit model.
//!
//! With a rate or hazard volatility the model prices embedded options by
//! least-squares Monte Carlo: 20,000 antithetic estimators (40,000 factor paths)
//! per stage on a daily grid, about 66 million path steps in each of training and
//! pricing for this 4.5-year bond. These benches use the default budget.
//!
//! - `base_pv` is one unquoted PV: one calibration, one policy fit, one pricing
//!   pass.
//! - `oas` solves the OAS to a quoted price: a policy fit and a pricing pass for
//!   every root-search trial.
//!
//! Measure the single-threaded cost, which is what a WASM host pays, with
//! `RAYON_NUM_THREADS=1`.

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::macros::date;

const AS_OF: Date = date!(2024 - 07 - 15);

fn call(on: Date, price_pct_of_par: f64) -> CallPut {
    CallPut {
        start: on,
        end: on,
        price_pct_of_par,
        make_whole: None,
    }
}

fn callable_credit_bond() -> Bond {
    let mut bond = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2029 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0425).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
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
                .id("CALLABLE-CREDIT".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("notional"))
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
                .discount_curve_id("USD-OIS".into())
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
    .expect("bond");
    bond.credit_curve_id = Some(CurveId::new("ACME-HAZARD"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![
            call(date!(2026 - 01 - 15), 102.0),
            call(date!(2028 - 01 - 15), 101.0),
        ],
        puts: Vec::new(),
    });
    let model = &mut bond.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.01);
    model.hw1f_mean_reversion = Some(0.03);
    bond
}

fn market() -> MarketContext {
    let base = date!(2023 - 12 - 28);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (40.0, 0.3)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let hazard =
        HazardCurve::flat("ACME-HAZARD", base, 0.02, 0.4, DayCount::Act365F).expect("hazard curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
}

fn options() -> PricingOptions {
    PricingOptions::default().with_model(ModelKey::RatesCredit)
}

fn bench_rates_credit(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_rates_credit");
    group.bench_function("base_pv", |b| {
        let market = market();
        let unquoted = callable_credit_bond();
        assert!(unquoted.credit_curve_id.is_some());
        assert!(
            unquoted
                .call_put
                .as_ref()
                .is_some_and(CallPutSchedule::has_options)
        );
        assert_eq!(
            unquoted
                .instrument_pricing_overrides
                .model_config
                .hw1f_sigma,
            Some(0.01)
        );
        assert!(
            unquoted
                .instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct
                .is_none()
        );
        support::bench(
            b,
            || {
                unquoted
                    .price_with_metrics(&market, AS_OF, &[], options())
                    .expect("rates-credit base PV")
            },
            |result| {
                assert_eq!(result.value.currency(), Currency::USD);
                assert!(result.value.amount().is_finite());
            },
        );
    });
    group.bench_function("oas", |b| {
        let market = market();
        let mut quoted = callable_credit_bond();
        quoted
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(101.0);
        support::bench(
            b,
            || {
                quoted
                    .price_with_metrics(&market, AS_OF, &[MetricId::Oas], options())
                    .expect("rates-credit OAS")
            },
            |result| {
                assert_eq!(result.value.currency(), Currency::USD);
                assert!(result.value.amount().is_finite());
                assert!(result.get_measures()["oas"].is_finite());
            },
        );
    });
    group.finish();
}

fn bench_credit_pin(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_credit_pin");
    for (name, metrics) in [
        ("implicit", vec![MetricId::BucketedDv01]),
        (
            "explicit_first",
            vec![MetricId::Oas, MetricId::BucketedDv01],
        ),
        ("explicit_last", vec![MetricId::BucketedDv01, MetricId::Oas]),
    ] {
        group.bench_function(name, |b| {
            let market = market();
            let mut bond = callable_credit_bond();
            bond.call_put = None;
            bond.instrument_pricing_overrides = Default::default();
            bond.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(98.0);
            let price = |menu: &[MetricId]| {
                bond.price_with_metrics(
                    &market,
                    AS_OF,
                    menu,
                    PricingOptions::default().with_model(ModelKey::HazardRate),
                )
                .expect("quoted hazard bond risk")
            };
            let reference = price(&[MetricId::Oas, MetricId::BucketedDv01]);
            assert!(reference.get_measures()[&MetricId::BucketedDv01].abs() > 1.0);
            support::bench(
                b,
                || price(&metrics),
                |result| {
                    assert_eq!(result.value, reference.value);
                    for (key, value) in reference.get_measures() {
                        if key != &MetricId::Oas || metrics.contains(key) {
                            assert_eq!(result.get_measures().get(key), Some(value));
                        }
                    }
                },
            );
        });
    }
    group.finish();
}

criterion_group!(benches, bench_rates_credit, bench_credit_pin);
criterion_main!(benches);
