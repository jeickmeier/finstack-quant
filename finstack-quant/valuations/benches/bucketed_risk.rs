//! Parallel and bucketed DV01 and CS01 for bonds, swaps and CDS.
//!
//! Rate risk uses the eleven standard buckets for each curve. Credit risk replays
//! eleven calibrated par-spread pillars. Every bucket bumps a curve and reprices, so
//! the time should grow linearly with the number of buckets.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::quotes::Pillar;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::credit_derivatives::cds::{
    CdsTradeParams, CreditDefaultSwap,
};
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations::market::conventions::CdsConvention;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::metrics::risk::{
    MarketScenario, RiskFactorShift, RiskFactorType, apply_market_scenario,
};
use rust_decimal::Decimal;
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;

#[path = "../../calibration/benches/support/cds.rs"]
mod cds;
#[path = "../../calibration/benches/support/discount.rs"]
mod discount;
#[path = "../../calibration/benches/support/plan.rs"]
mod plan;
#[path = "../rates/tests/support/rates.rs"]
mod rates_support;
mod support;
#[path = "../../calibration/benches/support/usd_strip.rs"]
mod usd_strip;

const AS_OF: Date = date!(2025 - 01 - 01);
const BUCKETS: usize = 11;

fn anniversary(years: i32) -> Date {
    AS_OF.replace_year(2025 + years).expect("anniversary")
}

// Instruments

fn create_bond(tenor_years: i32) -> Bond {
    Bond::builder()
        .id(format!("BOND-{tenor_years}Y").into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(AS_OF)
        .maturity(anniversary(tenor_years))
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("valid bond")
        .with_stub(StubKind::ShortFront)
        .expect("valid stub")
}

fn create_swap(tenor_years: i32) -> InterestRateSwap {
    rates_support::usd_irs_swap(
        format!("IRS-{tenor_years}Y"),
        Money::from((10_000_000_i64, Currency::USD)),
        0.04,
        AS_OF,
        anniversary(tenor_years),
        PayReceive::Pay,
    )
    .expect("valid swap")
}

fn create_cds(tenor_years: i32) -> CreditDefaultSwap {
    CreditDefaultSwap::from_convention(
        CdsConvention::IsdaNa,
        Decimal::from(200),
        CdsTradeParams {
            id: format!("CDS-{tenor_years}Y").into(),
            notional: Money::from((10_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: AS_OF,
            end: anniversary(tenor_years),
            recovery_rate: cds::RECOVERY,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: "CORP-HAZARD".into(),
        },
    )
    .expect("valid CDS")
}

// Markets

fn discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9900),
            (0.5, 0.9800),
            (1.0, 0.9600),
            (2.0, 0.9200),
            (3.0, 0.8850),
            (5.0, 0.8200),
            (7.0, 0.7600),
            (10.0, 0.6800),
            (15.0, 0.5700),
            (20.0, 0.4800),
            (30.0, 0.3500),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

/// 121 nodes to 30 years, denser at the short end. The zero rate rises from 3.5% to 5.1%.
fn projection_curve() -> ForwardCurve {
    let mut points = vec![];
    let mut t: f64 = 0.0;
    for (end, step) in [(7.0, 0.125), (10.0, 0.1875), (20.0, 0.3125), (30.0, 0.625)] {
        while t < end {
            t += step;
            points.push((t, 0.052 - 0.017 * (-t / 12.0).exp()));
        }
    }
    ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        AS_OF,
        &points,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("projection curve")
}

fn create_ir_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve())
        .expect("insert discount curve")
        .insert(projection_curve())
        .expect("insert projection curve")
}

/// The hazard curve is calibrated, so it keeps the quotes that CS01 replays.
fn create_credit_market() -> MarketContext {
    let quotes = [91, 182, 365, 730, 1095, 1825, 2555, 3650, 5475, 7300, 10950]
        .map(|days| (Pillar::Date(AS_OF + time::Duration::days(days)), 200.0));
    let step = cds::hazard_step(
        "CORP-HAZARD",
        "CORP",
        AS_OF,
        "USD-OIS",
        CalibrationMethod::Bootstrap,
    );
    let mut envelope = plan::plan(
        "hazard",
        [("hazard", cds::par_spreads("CORP", quotes), step)],
    );
    envelope.prior_market = vec![PriorMarketObject::DiscountCurve(discount_curve())];
    calibrated_market(&envelope)
}

fn calibrated_market(
    envelope: &finstack_quant_calibration::api::schema::CalibrationEnvelope,
) -> MarketContext {
    MarketContext::try_from(plan::calibrate(envelope).result.final_market)
        .expect("calibrated market")
}

// Timed requests

/// A new provider for every request, so no solve is reused between iterations.
fn credit_options() -> PricingOptions {
    PricingOptions::default()
        .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))
}

/// Time one risk request. Each bucketed metric must report `buckets` values, so that
/// no skipped risk run is timed.
fn bench_risk(
    b: &mut criterion::Bencher<'_>,
    instrument: &dyn Instrument,
    market: &MarketContext,
    metrics: &[MetricId],
    options: fn() -> PricingOptions,
    buckets: usize,
) {
    support::bench(
        b,
        || {
            instrument
                .price_with_metrics(
                    black_box(market),
                    black_box(AS_OF),
                    black_box(metrics),
                    options(),
                )
                .expect("requested risk metrics")
        },
        |result| {
            for metric in [MetricId::BucketedDv01, MetricId::BucketedCs01] {
                if metrics.contains(&metric) {
                    assert_eq!(result.metric_series(&metric).len(), buckets, "{metric}");
                }
            }
        },
    );
}

// DV01

fn bench_bond_schedule_reuse(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_schedule_reuse");
    let (kappa, sigma) = finstack_quant_models::rates::hull_white::hw1f_scalar_keys("USD-OIS");
    // The first floating coupon fixes two business days before the valuation date.
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2024 - 12 - 30), 0.035)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("historical floating coupon fixing");
    let market = create_ir_market()
        .insert_series(fixing)
        .insert_price(kappa, MarketScalar::unitless(0.03).expect("HW1F kappa"))
        .insert_price(sigma, MarketScalar::unitless(0.01).expect("HW1F sigma"));
    let fixed = create_bond(5);
    let mut floating = Bond::example_floating().expect("floating bond");
    floating.issue_date = AS_OF;
    floating.maturity = fixed.maturity;
    let mut callable = fixed.clone();
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    for (case, bond, metrics, buckets) in [
        ("fixed_11", &fixed, &[MetricId::BucketedDv01][..], BUCKETS),
        (
            "floating_22",
            &floating,
            &[MetricId::BucketedDv01][..],
            2 * BUCKETS,
        ),
        ("callable_pv", &callable, &[][..], 0),
    ] {
        group.bench_function(case, |b| {
            bench_risk(b, bond, &market, metrics, PricingOptions::default, buckets);
        });
    }
    group.finish();
}

fn bench_bond_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_bucketed_dv01");
    for (case, metric) in [
        ("10Y_bond_11_buckets", MetricId::BucketedDv01),
        ("10Y_bond_parallel", MetricId::Dv01),
    ] {
        group.bench_function(case, |b| {
            bench_risk(
                b,
                &create_bond(10),
                &create_ir_market(),
                std::slice::from_ref(&metric),
                PricingOptions::default,
                BUCKETS,
            );
        });
    }
    group.finish();
}

fn bench_swap_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("swap_bucketed_dv01");
    for tenor in [5, 10, 30] {
        for (case, metric) in [
            ("bucketed", MetricId::BucketedDv01),
            ("parallel", MetricId::Dv01),
        ] {
            group.bench_function(
                BenchmarkId::from_parameter(format!("{tenor}Y_{case}")),
                |b| {
                    bench_risk(
                        b,
                        &create_swap(tenor),
                        &create_ir_market(),
                        std::slice::from_ref(&metric),
                        PricingOptions::default,
                        2 * BUCKETS,
                    );
                },
            );
        }
    }
    group.finish();
}

fn bench_bond_bucketed_dv01_by_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_bucketed_dv01_by_tenor");
    for tenor in [2, 5, 10, 20, 30] {
        group.bench_function(BenchmarkId::from_parameter(format!("{tenor}Y")), |b| {
            bench_risk(
                b,
                &create_bond(tenor),
                &create_ir_market(),
                &[MetricId::BucketedDv01],
                PricingOptions::default,
                BUCKETS,
            );
        });
    }
    group.finish();
}

// CS01

fn bench_cds_bucketed_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_bucketed_cs01");
    for (case, metric) in [
        ("10Y_cds_11_buckets", MetricId::BucketedCs01),
        ("10Y_cds_parallel", MetricId::Cs01),
    ] {
        group.bench_function(case, |b| {
            bench_risk(
                b,
                &create_cds(10),
                &create_credit_market(),
                std::slice::from_ref(&metric),
                credit_options,
                BUCKETS,
            );
        });
    }
    group.finish();
}

fn bench_cds_bucketed_cs01_by_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_bucketed_cs01_by_tenor");
    for tenor in [2, 5, 10, 20, 30] {
        group.bench_function(BenchmarkId::from_parameter(format!("{tenor}Y")), |b| {
            bench_risk(
                b,
                &create_cds(tenor),
                &create_credit_market(),
                &[MetricId::BucketedCs01],
                credit_options,
                BUCKETS,
            );
        });
    }
    group.finish();
}

// Parallel risk, bucketed risk, and both in one request

fn bench_combined_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("combined_risk_metrics");
    let rate_cases: [(&str, &[MetricId]); 3] = [
        ("bond_parallel_only", &[MetricId::Dv01]),
        ("bond_bucketed_only", &[MetricId::BucketedDv01]),
        ("bond_both", &[MetricId::Dv01, MetricId::BucketedDv01]),
    ];
    for (case, metrics) in rate_cases {
        group.bench_function(case, |b| {
            bench_risk(
                b,
                &create_bond(10),
                &create_ir_market(),
                metrics,
                PricingOptions::default,
                BUCKETS,
            );
        });
    }
    let credit_cases: [(&str, &[MetricId]); 3] = [
        ("cds_parallel_only", &[MetricId::Cs01]),
        ("cds_bucketed_only", &[MetricId::BucketedCs01]),
        ("cds_both", &[MetricId::Cs01, MetricId::BucketedCs01]),
    ];
    for (case, metrics) in credit_cases {
        group.bench_function(case, |b| {
            bench_risk(
                b,
                &create_cds(10),
                &create_credit_market(),
                metrics,
                credit_options,
                BUCKETS,
            );
        });
    }
    group.finish();
}

fn bench_quoted_credit_risk(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_quoted_credit_risk");
    let implicit = [
        MetricId::BucketedDv01,
        MetricId::Cs01,
        MetricId::BucketedCs01,
    ];
    let oas_first = [
        MetricId::Oas,
        MetricId::BucketedDv01,
        MetricId::Cs01,
        MetricId::BucketedCs01,
    ];
    let cases: [(&str, &[MetricId]); 2] = [("implicit", &implicit), ("oas_first", &oas_first)];
    for (case, metrics) in cases {
        group.bench_function(case, |b| {
            let mut bond = create_bond(5);
            bond.credit_curve_id = Some("CORP-HAZARD".into());
            // Every spread measure starts from this observed clean price.
            bond.instrument_pricing_overrides = bond
                .instrument_pricing_overrides
                .with_quoted_clean_price_pct(98.0);
            bench_risk(
                b,
                &bond,
                &create_credit_market(),
                metrics,
                credit_options,
                BUCKETS,
            );
        });
    }
    group.finish();
}

/// A 10 bp shift of one par spread, with a cached and with a new recalibration.
fn bench_historical_credit_quote_replay(c: &mut Criterion) {
    let spreads =
        [(1, 80.0), (3, 110.0), (5, 130.0), (7, 145.0), (10, 155.0)].map(|(years, bp)| {
            let tenor = Tenor::new(years, TenorUnit::Years).expect("CDS tenor");
            (Pillar::Tenor(tenor), bp)
        });
    let market = calibrated_market(&plan::plan(
        "issuer_a_hazard",
        [
            (
                "USD-OIS",
                usd_strip::rate_quotes(),
                discount::discount_step(
                    "USD-OIS",
                    "USD-SOFR-OIS",
                    usd_strip::AS_OF,
                    CalibrationMethod::Bootstrap,
                    InterpStyle::LogLinear,
                ),
            ),
            (
                "ISSUER-A-CDS",
                cds::par_spreads("Issuer-A", spreads),
                cds::hazard_step(
                    "ISSUER-A-CDS",
                    "Issuer-A",
                    usd_strip::AS_OF,
                    "USD-OIS",
                    CalibrationMethod::Bootstrap,
                ),
            ),
        ],
    ));
    let scenario = MarketScenario::new(
        usd_strip::AS_OF,
        vec![RiskFactorShift {
            factor: RiskFactorType::CreditSpread {
                curve_id: "ISSUER-A-CDS".into(),
                // The 1Y quote matures on 20 June 2027, 408 days on ACT/360.
                tenor_years: 408.0 / 360.0,
            },
            shift: 0.001,
        }],
    );
    let replay = |provider: &CachedRecalibrationProvider| {
        apply_market_scenario(black_box(&scenario), black_box(&market), Some(provider))
            .expect("quote replay")
    };
    let cached = CachedRecalibrationProvider::default();
    // Fill the cache, so that every timed call finds its result.
    replay(&cached);
    c.bench_function("historical_credit_quote_replay_10bp/cached_result", |b| {
        b.iter(|| replay(&cached));
    });
    c.bench_function("historical_credit_quote_replay_10bp/fresh_provider", |b| {
        b.iter(|| replay(&CachedRecalibrationProvider::default()));
    });
}

criterion_group!(
    benches,
    bench_bond_schedule_reuse,
    bench_quoted_credit_risk,
    bench_historical_credit_quote_replay,
    bench_bond_bucketed_dv01,
    bench_swap_bucketed_dv01,
    bench_bond_bucketed_dv01_by_tenor,
    bench_cds_bucketed_cs01,
    bench_cds_bucketed_cs01_by_tenor,
    bench_combined_metrics,
);
criterion_main!(benches);
