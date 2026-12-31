//! CDS Tranche pricing benchmarks (calibration-free PV, correlation delta, JTD,
//! par spread, Student-t, heterogeneous pools, and prepared reuse).
//!
//! Calibrated CS01 and all-metrics benchmarks live in
//! `finstack-quant-calibration`'s `credit_cs01_pricing` target.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, CreditMember, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, STANDARD_BUCKET_LABELS,
};
use finstack_quant_valuations_credit::cds_tranche::{
    CdsTranche, CdsTrancheParams, CdsTranchePricer, TrancheCopula, TrancheCreditEvent,
    TrancheLimits, TrancheSchedule, TrancheSettlement, TrancheTerms,
};
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

#[path = "../../benches/support/mod.rs"]
mod support;

fn create_tranche(attach_pct: f64, detach_pct: f64, tenor_years: i32) -> CdsTranche {
    tranche_case(
        attach_pct,
        detach_pct,
        tenor_years,
        500.0,
        CopulaSpec::Gaussian,
        vec![],
    )
}

fn tranche_case(
    attach_pct: f64,
    detach_pct: f64,
    tenor_years: i32,
    coupon_bp: f64,
    copula: CopulaSpec,
    events: Vec<TrancheCreditEvent>,
) -> CdsTranche {
    let maturity = match tenor_years {
        5 => time::macros::date!(2029 - 12 - 31),
        10 => time::macros::date!(2034 - 12 - 30),
        _ => unreachable!("benchmark maturities"),
    };

    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        attach_pct,
        detach_pct,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity,
        coupon_bp,
    )
    .and_then(|params| params.with_copula(TrancheCopula::Explicit { spec: copula }))
    .and_then(|params| params.with_credit_events(events))
    .expect("valid tranche parameters");

    CdsTranche::new(
        format!("CDX_IG42_{}_{}_{}", attach_pct, detach_pct, tenor_years),
        &tranche_params,
        TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "weekends_only".into(),
        },
        TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: TrancheSettlement::same_day(),
        },
        "USD-OIS",
        "CDX.NA.IG.42",
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters")
}

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Discount curve
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95),
            (3.0, 0.87),
            (5.0, 0.78),
            (7.0, 0.70),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let source_market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve");
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base)
        .recovery_rate(0.40)
        .knots([
            (1.0, 0.01),
            (3.0, 0.0125),
            (5.0, 0.015),
            (7.0, 0.018333333333333333),
            (10.0, 0.021666666666666667),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    // Base correlation curve
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),  // 0-3% equity
            (7.0, 0.25),  // 0-7% junior mezzanine
            (10.0, 0.25), // 0-10% senior mezzanine
            (15.0, 0.25), // 0-15% senior
            (30.0, 0.25), // 0-30% super senior
        ])
        .build()
        .unwrap();

    // Create credit index data
    let index_data = CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(Arc::new(index_curve.clone()))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            base,
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            base,
            CopulaSpec::StudentT {
                degrees_of_freedom: 48.0,
            }
            .fingerprint()
            .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2034 - 12 - 30),
            base,
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .build()
        .unwrap();

    source_market
        .insert(index_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered")
}

fn create_market_with_issuers(num_issuers: usize) -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95),
            (3.0, 0.87),
            (5.0, 0.78),
            (7.0, 0.70),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let source_market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve");
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base)
        .recovery_rate(0.40)
        .knots([
            (1.0, 0.010833333333333334),
            (3.0, 0.013333333333333334),
            (5.0, 0.015833333333333335),
            (7.0, 0.01916666666666667),
            (10.0, 0.0225),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),
            (7.0, 0.25),
            (10.0, 0.25),
            (15.0, 0.25),
            (30.0, 0.25),
        ])
        .build()
        .unwrap();

    // Create issuer-specific curves with slight variations
    let mut issuer_curves = finstack_quant_core::FxHashMap::default();
    for i in 0..num_issuers {
        let id = format!("ISSUER-{:03}", i + 1);
        let bump = (i as f64 / num_issuers as f64) * 0.003; // Small heterogeneity
        let hz = HazardCurve::builder(id.as_str())
            .base_date(base)
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, 0.012 + bump),
                (3.0, 0.016 + bump),
                (5.0, 0.020 + bump),
                (7.0, 0.024 + bump),
                (10.0, 0.030 + bump),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();
        issuer_curves.insert(id, Arc::new(hz));
    }

    let index_data = CreditIndexData::builder()
        .index_credit_curve(Arc::new(index_curve.clone()))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            base,
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            base,
            CopulaSpec::StudentT {
                degrees_of_freedom: 48.0,
            }
            .fingerprint()
            .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2034 - 12 - 30),
            base,
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .equal_weighted(issuer_curves, 0.40)
        .build()
        .unwrap();

    let mut market = source_market
        .insert(index_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve");
    for curve in index_data
        .members()
        .expect("Issuer curves should exist")
        .values()
        .map(|m| &m.curve)
    {
        market
            .insert_mut(Arc::clone(curve))
            .expect("insert market curve");
    }
    market
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered")
}

fn flat_correlation(correlation: f64) -> BaseCorrelationCurve {
    BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots([3.0, 7.0, 10.0, 15.0, 30.0, 100.0].map(|strike| (strike, correlation)))
        .build()
        .expect("flat correlation")
}

/// Replace the pool and use one flat base correlation.
fn replace_issuer_pool(
    mut market: MarketContext,
    members: Vec<(String, CreditMember)>,
    correlation: f64,
) -> MarketContext {
    let correlation = Arc::new(flat_correlation(correlation));
    let replacement = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("source index")
        .to_builder()
        .named(members.iter().cloned())
        .base_correlation_curve(Arc::clone(&correlation))
        .correlation_bindings(Vec::new())
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            time::macros::date!(2025 - 01 - 01),
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 31),
            time::macros::date!(2025 - 01 - 01),
            CopulaSpec::StudentT {
                degrees_of_freedom: 48.0,
            }
            .fingerprint()
            .expect("copula fingerprint"),
        )
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2034 - 12 - 30),
            time::macros::date!(2025 - 01 - 01),
            CopulaSpec::Gaussian
                .fingerprint()
                .expect("copula fingerprint"),
        )
        .build()
        .expect("issuer pool");
    for (_, member) in members {
        market
            .insert_mut(member.curve)
            .expect("insert market curve");
    }
    market
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", replacement)
        .expect("registered issuer pool")
}

fn constant_hazard(id: &str, hazard: f64, recovery: f64) -> Arc<HazardCurve> {
    Arc::new(
        HazardCurve::builder(id)
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .recovery_rate(recovery)
            .knots([(1.0, hazard)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("constant hazard"),
    )
}

/// Issuer with one constant intensity.
fn flat_member(i: usize, hazard: f64, recovery_rate: f64, weight: f64) -> (String, CreditMember) {
    let id = format!("ISSUER-{i:03}");
    let member = CreditMember {
        curve: constant_hazard(&id, hazard, recovery_rate),
        weight,
        recovery_rate,
    };
    (id, member)
}

fn create_four_name_market() -> MarketContext {
    // One-year default probability, recovery and weight.
    let members = [
        (0.01_f64, 0.39863, 0.1),
        (0.04, 0.59731, 0.2),
        (0.12, 0.19619, 0.3),
        (0.25, 0.49579, 0.4),
    ];
    replace_issuer_pool(
        create_market_with_issuers(4),
        members
            .into_iter()
            .zip(1..)
            .map(|((pd, recovery, weight), i)| flat_member(i, -(1.0 - pd).ln(), recovery, weight))
            .collect(),
        0.30,
    )
}

/// One name holds 40% of the pool and 49 names share the rest.
fn create_concentrated_market() -> MarketContext {
    let mut members = vec![flat_member(1, 0.08, 0.20, 0.40)];
    members.extend((2..=50).map(|i| flat_member(i, 0.02, 0.50, 0.60 / 49.0)));
    replace_issuer_pool(create_market_with_issuers(50), members, 0.30)
}

fn create_recovery_dispersion_market() -> MarketContext {
    let market = create_market_with_issuers(50);
    let index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("source index");
    let members = index
        .members()
        .expect("issuer curves")
        .iter()
        .zip([0.20, 0.40, 0.60].into_iter().cycle())
        .map(|((id, member), recovery_rate)| {
            let member = CreditMember {
                recovery_rate,
                ..member.clone()
            };
            (id.clone(), member)
        })
        .collect();
    replace_issuer_pool(market, members, 0.25)
}

fn create_high_hazard_equal_market() -> MarketContext {
    let members = (1..=125)
        .map(|i| {
            let id = format!("ISSUER-{i:03}");
            let bump = f64::from(i - 1) * 0.00012;
            let curve = HazardCurve::builder(id.as_str())
                .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
                .recovery_rate(0.40)
                .knots([
                    (1.0, 0.06 + bump),
                    (3.0, 0.08 + bump),
                    (5.0, 0.10 + bump),
                    (7.0, 0.12 + bump),
                    (10.0, 0.15 + bump),
                ])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("high-hazard issuer curve");
            let member = CreditMember {
                curve: Arc::new(curve),
                weight: 0.008,
                recovery_rate: 0.40,
            };
            (id, member)
        })
        .collect();
    replace_issuer_pool(create_market_with_issuers(125), members, 0.25)
}

fn create_high_hazard_homogeneous_market() -> MarketContext {
    let market = create_market();
    let index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("source index");
    let hazard = Arc::new(
        HazardCurve::builder("CDX.NA.IG.42")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .recovery_rate(0.40)
            .knots([(1.0, 0.05), (3.0, 0.075), (5.0, 0.10), (10.0, 0.125)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("high-hazard homogeneous curve"),
    );
    let correlation = Arc::new(flat_correlation(0.25));
    let replacement = index
        .to_builder()
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .build()
        .expect("high-hazard homogeneous index");
    market
        .insert(hazard)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", replacement)
        .expect("registered high-hazard homogeneous index")
}

fn bench_cds_tranche_npv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_npv");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Test different tranche types
    let tranches = vec![
        ("equity_0_3", 0.0, 3.0),
        ("junior_mezz_3_7", 3.0, 7.0),
        ("senior_mezz_7_10", 7.0, 10.0),
        ("senior_10_15", 10.0, 15.0),
        ("thin_6_6_1", 6.0, 6.1),
        ("high_60_100", 60.0, 100.0),
    ];

    for (name, attach, detach) in tranches {
        group.bench_with_input(BenchmarkId::from_parameter(name), name, |b, _| {
            let tranche = create_tranche(attach, detach, 5);
            bench_npv_case(b, &tranche, as_of);
        });
    }
    group.bench_function("ten_year", |b| {
        let tranche = create_tranche(3.0, 7.0, 10);
        bench_npv_case(b, &tranche, as_of);
    });
    group.bench_function("seasoned", |b| {
        let tranche = tranche_case(
            7.0,
            15.0,
            5,
            500.0,
            CopulaSpec::Gaussian,
            vec![TrancheCreditEvent {
                exited_issuers: Vec::new(),
                date: time::macros::date!(2000 - 01 - 01),
                loss: 0.02,
                recovered: 0.004,
            }],
        );
        bench_npv_case(b, &tranche, as_of);
    });
    group.finish();
}

/// Time one Gaussian price on the standard market.
fn bench_npv_case(b: &mut criterion::Bencher<'_>, tranche: &CdsTranche, as_of: Date) {
    let market = create_market();
    b.iter(|| {
        tranche
            .value(black_box(&market), black_box(as_of))
            .expect("CDS tranche PV")
    });
}

/// The generic discount risk calculator reprices the tranche for every shock.
fn full_discount_risk(tranche: &CdsTranche, market: &MarketContext, as_of: Date) -> MetricContext {
    let pv = tranche.value(market, as_of).expect("base tranche PV");
    let mut context = MetricContext::new(
        Arc::new(tranche.clone()),
        Arc::new(market.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_discount_only())
        .calculate(&mut context)
        .expect("parallel discount risk");
    UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_discount_only())
        .calculate(&mut context)
        .expect("bucketed discount risk");
    context
}

/// Every standard bucket must be present, so that no skipped risk run is timed.
fn assert_all_buckets<'a>(ids: impl Iterator<Item = &'a MetricId>) {
    let buckets = ids
        .filter(|id| id.as_str().starts_with("bucketed_dv01::USD-OIS::"))
        .count();
    assert_eq!(buckets, STANDARD_BUCKET_LABELS.len());
}

fn bench_cds_tranche_direct_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_direct_dv01");
    let as_of = time::macros::date!(2025 - 01 - 01);
    let tranche = create_tranche(0.0, 3.0, 5);
    let market = create_market();
    for (name, metrics) in [
        ("pv", vec![]),
        ("parallel", vec![MetricId::Dv01]),
        (
            "parallel_plus_11",
            vec![MetricId::Dv01, MetricId::BucketedDv01],
        ),
    ] {
        group.bench_function(name, |b| {
            support::bench(
                b,
                || {
                    tranche
                        .price_with_metrics(black_box(&market), as_of, &metrics, Default::default())
                        .expect("direct discount risk")
                },
                |result| {
                    if metrics.contains(&MetricId::BucketedDv01) {
                        assert_all_buckets(result.get_measures().keys());
                    }
                },
            );
        });
    }
    group.bench_function("full_reprice_25", |b| {
        support::bench(
            b,
            || full_discount_risk(&tranche, black_box(&market), as_of),
            |context| assert_all_buckets(context.computed.keys()),
        );
    });
    group.finish();
}

fn bench_cds_tranche_correlation_delta(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_correlation_delta");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    group.bench_function("correlation_delta", |b| {
        let market = create_market();
        let tranche = create_tranche(3.0, 7.0, 5);
        let pricer = CdsTranchePricer::gaussian();
        b.iter(|| {
            pricer
                .calculate_correlation_delta(&tranche, black_box(&market), black_box(as_of))
                .expect("CDS tranche correlation delta")
        });
    });

    group.finish();
}

fn bench_cds_tranche_jump_to_default(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_jump_to_default");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    group.bench_function("jump_to_default", |b| {
        let market = create_market();
        let tranche = create_tranche(3.0, 7.0, 5);
        let pricer = CdsTranchePricer::gaussian();
        b.iter(|| {
            pricer
                .calculate_jump_to_default(&tranche, black_box(&market), black_box(as_of))
                .expect("CDS tranche jump to default")
        });
    });

    group.finish();
}

fn bench_cds_tranche_par_spread(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_par_spread");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    group.bench_function("par_spread", |b| {
        let market = create_market();
        let tranche = create_tranche(3.0, 7.0, 5);
        let pricer = CdsTranchePricer::gaussian();
        b.iter(|| {
            pricer
                .calculate_par_spread(&tranche, black_box(&market), black_box(as_of))
                .expect("CDS tranche par spread")
        });
    });

    group.finish();
}

fn bench_cds_tranche_student_t_npv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_student_t_npv");
    // One price takes up to a minute.
    group.sample_size(10);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    group.bench_function("junior_mezz_3_7_df48", |b| {
        let market = create_market();
        let copula = CopulaSpec::student_t(48.0).unwrap();
        let tranche = tranche_case(3.0, 7.0, 5, 500.0, copula.clone(), vec![]);
        let pricer = CdsTranchePricer::with_copula(copula).unwrap();
        b.iter(|| {
            pricer
                .price_tranche(black_box(&tranche), black_box(&market), black_box(as_of))
                .expect("Student-t CDS tranche PV")
        });
    });
    group.finish();
}

fn bench_cds_tranche_heterogeneous(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_heterogeneous");
    // One price takes up to a minute.
    group.sample_size(10);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for pool_size in [10, 16, 17, 18, 50, 125] {
        group.bench_with_input(
            BenchmarkId::new("npv_hetero", pool_size),
            &pool_size,
            |b, &pool_size| {
                let market = create_market_with_issuers(pool_size);
                let tranche = create_tranche(3.0, 7.0, 5);
                b.iter(|| {
                    tranche
                        .value(black_box(&market), black_box(as_of))
                        .expect("heterogeneous CDS tranche PV")
                });
            },
        );
    }
    for pool_size in [18, 125] {
        group.bench_with_input(
            BenchmarkId::new("correlation_delta", pool_size),
            &pool_size,
            |b, &pool_size| {
                let market = create_market_with_issuers(pool_size);
                let tranche = create_tranche(3.0, 7.0, 5);
                let pricer = CdsTranchePricer::gaussian();
                b.iter(|| {
                    pricer
                        .calculate_correlation_delta(
                            black_box(&tranche),
                            black_box(&market),
                            black_box(as_of),
                        )
                        .expect("heterogeneous correlation delta")
                });
            },
        );
    }
    group.finish();
}

struct PoolCase {
    name: &'static str,
    market: fn() -> MarketContext,
    attach_pct: f64,
    detach_pct: f64,
    coupon_bp: f64,
    copula: CopulaSpec,
    /// Raises the work limits of a case that needs more than the defaults.
    limits: fn(&mut TrancheLimits),
}

/// Pools that differ in size, concentration, recovery and hazard level. The
/// `_extended` cases need more work than the default limits allow.
fn bench_cds_tranche_pools(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_p5_controls");
    // One price takes up to a minute.
    group.sample_size(10);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cases = [
        PoolCase {
            name: "gaussian_heterogeneous_four_3_7",
            market: create_four_name_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            limits: |_| {},
        },
        PoolCase {
            name: "gaussian_concentrated_50_3_7",
            market: create_concentrated_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            limits: |_| {},
        },
        PoolCase {
            name: "gaussian_recovery_dispersion_50_3_7",
            market: create_recovery_dispersion_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            limits: |_| {},
        },
        PoolCase {
            name: "gaussian_equal_exposure_125_40_80_extended",
            market: create_high_hazard_equal_market,
            attach_pct: 40.0,
            detach_pct: 80.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            limits: |limits| limits.max_state_visits = 200_000_000_000,
        },
        PoolCase {
            name: "gaussian_homogeneous_125_40_80",
            market: create_high_hazard_homogeneous_market,
            attach_pct: 40.0,
            detach_pct: 80.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            limits: |_| {},
        },
        PoolCase {
            name: "gaussian_homogeneous_125_60_100",
            market: create_high_hazard_homogeneous_market,
            attach_pct: 60.0,
            detach_pct: 100.0,
            coupon_bp: 25.0,
            copula: CopulaSpec::Gaussian,
            limits: |_| {},
        },
        PoolCase {
            name: "student_t_equal_exposure_4_3_7_df48_extended",
            market: || create_market_with_issuers(4),
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::student_t(48.0).expect("Student-t copula"),
            limits: |limits| limits.max_factor_evaluations = 300_000_000,
        },
    ];
    for case in cases {
        group.bench_function(case.name, |b| {
            let market = (case.market)();
            let mut tranche = tranche_case(
                case.attach_pct,
                case.detach_pct,
                5,
                case.coupon_bp,
                case.copula.clone(),
                vec![],
            );
            (case.limits)(&mut tranche.settlement.limits);
            let pricer = CdsTranchePricer::with_copula(case.copula.clone()).expect("pool pricer");
            b.iter(|| {
                pricer
                    .price_tranche(black_box(&tranche), black_box(&market), black_box(as_of))
                    .expect("tranche pool PV")
            });
        });
    }
    group.finish();
}

fn bench_cds_tranche_prepared(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_prepared");
    let market = create_market();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let tranche = create_tranche(3.0, 7.0, 5);
    let pricer = CdsTranchePricer::gaussian();
    let prepared = pricer.prepare(&tranche, &market, as_of).unwrap();
    let index = market.get_credit_index("CDX.NA.IG.42").unwrap();
    let correlation = index.base_correlation_curve();
    group.bench_function("prepare_only_3_7", |b| {
        b.iter(|| {
            pricer
                .prepare(black_box(&tranche), black_box(&market), black_box(as_of))
                .unwrap()
        })
    });
    group.bench_function("reuse_3_7", |b| {
        b.iter(|| prepared.price(black_box(correlation)).unwrap())
    });
    let noncontiguous = create_tranche(4.0, 7.0, 5);
    let prepared_noncontiguous = pricer.prepare(&noncontiguous, &market, as_of).unwrap();
    let trials: Vec<_> = [0.26, 0.27]
        .into_iter()
        .map(|rho| {
            BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
                .knots([(3.0, 0.25), (7.0, rho), (100.0, rho)])
                .build()
                .unwrap()
        })
        .collect();
    // Alternate the detachment knot, so the interpolated attachment correlation
    // changes on every call and its cached value never fits.
    group.bench_function("reuse_interpolated_4_7", |b| {
        let mut trial = 0usize;
        b.iter(|| {
            trial ^= 1;
            prepared_noncontiguous
                .price(black_box(&trials[trial]))
                .unwrap()
        })
    });
    group.bench_function("prepare_and_price_interpolated_4_7", |b| {
        let mut trial = 0usize;
        b.iter(|| {
            trial ^= 1;
            pricer
                .prepare(black_box(&noncontiguous), black_box(&market), as_of)
                .unwrap()
                .price(black_box(&trials[trial]))
                .unwrap()
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_cds_tranche_npv,
    bench_cds_tranche_direct_dv01,
    bench_cds_tranche_correlation_delta,
    bench_cds_tranche_jump_to_default,
    bench_cds_tranche_par_spread,
    bench_cds_tranche_student_t_npv,
    bench_cds_tranche_heterogeneous,
    bench_cds_tranche_pools,
    bench_cds_tranche_prepared
);
criterion_main!(benches);
