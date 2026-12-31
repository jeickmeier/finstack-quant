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
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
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
    TrancheSchedule, TrancheSettlement, TrancheTerms,
};
#[path = "../../benches/support/record.rs"]
mod record;
#[path = "../../benches/support/mod.rs"]
mod support;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

fn validate_price(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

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

struct CaptureSpec<'a> {
    case_id: &'a str,
    entry_point: &'static str,
    requested_metrics: &'a [&'a str],
}

fn capture_case(
    spec: CaptureSpec<'_>,
    tranche: &CdsTranche,
    market: &MarketContext,
    as_of: Date,
    copula: &CopulaSpec,
    output: impl FnOnce() -> Value,
) {
    record::capture(spec.case_id, || {
        let index = market
            .get_credit_index(&tranche.credit_index_id)
            .expect("captured credit index");
        let issuers: Vec<_> = index
            .members()
            .into_iter()
            .flat_map(|curves| curves.iter())
            .map(|(id, m)| {
                let curve = &m.curve;
                let weight = index.get_issuer_weight(id).expect("known pool member");
                let recovery = index.get_issuer_recovery(id).expect("known pool member");
                let pd = curve
                    .conditional_default_prob_on_dates(as_of, tranche.maturity)
                    .expect("issuer default probability");
                json!({
                    "id": id,
                    "curve_id": curve.id(),
                    "weight": weight,
                    "recovery": recovery,
                    "weight_bits": format!("{:016x}", weight.to_bits()),
                    "recovery_bits": format!("{:016x}", recovery.to_bits()),
                    "maturity_default_probability": pd,
                })
            })
            .collect();
        json!({
            "fixture": {
                "instrument": tranche,
                "market": market,
                "as_of": as_of,
                "model": {
                    "registry_model": tranche.default_model(),
                    "copula": copula,
                    "entry_point": spec.entry_point,
                },
                "requested_metrics": spec.requested_metrics,
                "dimensions": {
                    "registered_names": index.num_constituents(),
                    "issuers": issuers,
                    "index_recovery": index.recovery_rate(),
                    "attach_pct": tranche.attach_pct,
                    "detach_pct": tranche.detach_pct,
                    "maturity": tranche.maturity,
                    "notional": tranche.notional,
                },
            },
            "output": output(),
        })
    });
}

fn flat_control_correlation(correlation: f64) -> BaseCorrelationCurve {
    BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots([3.0, 7.0, 10.0, 15.0, 30.0, 100.0].map(|strike| (strike, correlation)))
        .build()
        .expect("flat control correlation")
}

fn replace_issuer_pool(
    mut market: MarketContext,
    curves: Vec<(String, Arc<HazardCurve>)>,
    weights: Vec<(String, f64)>,
    recoveries: Vec<(String, f64)>,
    correlation: f64,
) -> MarketContext {
    let index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("source index");
    let correlation = Arc::new(flat_control_correlation(correlation));
    let replacement = index
        .to_builder()
        .named(curves.iter().cloned().zip(weights).zip(recoveries).map(
            |(((id, curve), (wid, weight)), (rid, recovery_rate))| {
                assert_eq!(id, wid);
                assert_eq!(id, rid);
                (
                    id,
                    finstack_quant_core::market_data::term_structures::CreditMember {
                        curve,
                        weight,
                        recovery_rate,
                    },
                )
            },
        ))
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
        .expect("control issuer pool");
    for (_, curve) in curves {
        market.insert_mut(curve).expect("insert market curve");
    }
    market
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", replacement)
        .expect("registered control pool")
}

fn constant_control_hazard(id: &str, hazard: f64, recovery: f64) -> Arc<HazardCurve> {
    Arc::new(
        HazardCurve::builder(id)
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .recovery_rate(recovery)
            .knots([(1.0, hazard)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("constant control hazard"),
    )
}

fn create_four_name_market() -> MarketContext {
    // Annual intensities for one-year default probabilities 1%, 4%, 12%, 25%.
    let hazards = [
        0.01005033585350145,
        0.040821994520255166,
        0.12783337150988489,
        0.2876820724517809,
    ];
    let weights = [0.1, 0.2, 0.3, 0.4];
    let recoveries = [0.39863, 0.59731, 0.19619, 0.49579];
    let ids: Vec<_> = (1..=4).map(|i| format!("ISSUER-{i:03}")).collect();
    let curves = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            (
                id.clone(),
                constant_control_hazard(id, hazards[i], recoveries[i]),
            )
        })
        .collect();
    replace_issuer_pool(
        create_market_with_issuers(4),
        curves,
        ids.iter().cloned().zip(weights).collect(),
        ids.into_iter().zip(recoveries).collect(),
        0.30,
    )
}

fn create_concentrated_market() -> MarketContext {
    let ids: Vec<_> = (1..=50).map(|i| format!("ISSUER-{i:03}")).collect();
    let curves = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (hazard, recovery) = if i == 0 { (0.08, 0.20) } else { (0.02, 0.50) };
            (id.clone(), constant_control_hazard(id, hazard, recovery))
        })
        .collect();
    replace_issuer_pool(
        create_market_with_issuers(50),
        curves,
        ids.iter()
            .enumerate()
            .map(|(i, id)| (id.clone(), if i == 0 { 0.40 } else { 0.012244897959183673 }))
            .collect(),
        ids.into_iter()
            .enumerate()
            .map(|(i, id)| (id, if i == 0 { 0.20 } else { 0.50 }))
            .collect(),
        0.30,
    )
}

fn create_recovery_dispersion_market() -> MarketContext {
    let market = create_market_with_issuers(50);
    let index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("source index");
    let curves: Vec<_> = index
        .members()
        .expect("issuer curves")
        .iter()
        .map(|(id, member)| (id.clone(), Arc::clone(&member.curve)))
        .collect();
    let ids: Vec<_> = curves.iter().map(|(id, _)| id.clone()).collect();
    replace_issuer_pool(
        market,
        curves,
        ids.iter().cloned().map(|id| (id, 0.02)).collect(),
        ids.into_iter()
            .enumerate()
            .map(|(i, id)| (id, [0.20, 0.40, 0.60][i % 3]))
            .collect(),
        0.25,
    )
}

fn create_high_hazard_equal_market() -> MarketContext {
    let ids: Vec<_> = (1..=125).map(|i| format!("ISSUER-{i:03}")).collect();
    let curves = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let bump = (i as f64) * 0.00012;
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
            (id.clone(), Arc::new(curve))
        })
        .collect();
    replace_issuer_pool(
        create_market_with_issuers(125),
        curves,
        ids.iter().cloned().map(|id| (id, 0.008)).collect(),
        ids.into_iter().map(|id| (id, 0.40)).collect(),
        0.25,
    )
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
    let correlation = Arc::new(flat_control_correlation(0.25));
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

fn create_student_t_equal_market() -> MarketContext {
    create_market_with_issuers(4)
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
            assert_eq!((tranche.attach_pct, tranche.detach_pct), (attach, detach));
            bench_npv_case(b, &format!("cds_tranche_npv/{name}"), &tranche, as_of);
        });
    }
    group.bench_function("ten_year", |b| {
        let tranche = create_tranche(3.0, 7.0, 10);
        bench_npv_case(b, "cds_tranche_npv/ten_year", &tranche, as_of);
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
        bench_npv_case(b, "cds_tranche_npv/seasoned", &tranche, as_of);
    });
    group.finish();
}

/// Validated, optionally captured Gaussian NPV case on the standard market.
fn bench_npv_case(
    b: &mut criterion::Bencher<'_>,
    case_id: &str,
    tranche: &CdsTranche,
    as_of: Date,
) {
    let market = create_market();
    support::bench(
        b,
        || {
            tranche
                .value(black_box(&market), black_box(as_of))
                .expect("CDS tranche PV")
        },
        |value| {
            validate_price(value);
            capture_case(
                CaptureSpec {
                    case_id,
                    entry_point: "Instrument::value",
                    requested_metrics: &[],
                },
                tranche,
                &market,
                as_of,
                &CopulaSpec::Gaussian,
                || json!({"value": value}),
            );
        },
    );
}

// Independent 125-name conditional binomial incomplete-beta moments at each
// of 1,825 civil closes, integrated offline with 384 Gauss–Legendre nodes
// on [-10, 10]. ACT/360 opening premium, daily protection and log-linear
// discounting. Symmetric 1 bp zero-rate shocks apply at each payment date.
// A direct sum over 0..=6 defaults with 512 Gauss–Hermite nodes agreed to
// USD 0.000001 in PV and USD 0.000000001 in each sensitivity.
const PV_USD: f64 = -4_268_994.097_965_119;
const DV01_USD: f64 = 855.970_719_425_383;
const KEY_RATES_USD: [f64; 11] = [
    9.804_949_824_294,
    24.825_522_068_173,
    97.658_379_438_749,
    177.334_967_084_005,
    332.140_949_483_798,
    214.205_944_009_057,
    0.0,
    0.0,
    0.0,
    0.0,
    0.0,
];

/// Generic production discount risk reprices the tranche for every shock.
fn full_discount_risk(
    tranche: &CdsTranche,
    market: &MarketContext,
    as_of: Date,
) -> (Money, f64, MetricContext) {
    let pv = tranche.value(market, as_of).expect("base tranche PV");
    let mut context = MetricContext::new(
        Arc::new(tranche.clone()),
        Arc::new(market.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let dv01 = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_discount_only())
        .calculate(&mut context)
        .expect("parallel discount risk");
    UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_discount_only())
        .calculate(&mut context)
        .expect("bucketed discount risk");
    (pv, dv01, context)
}

fn check_key_rates(count: usize, get: impl Fn(&MetricId) -> f64) {
    assert_eq!(count, KEY_RATES_USD.len());
    for (label, expected) in STANDARD_BUCKET_LABELS.iter().zip(KEY_RATES_USD) {
        let key = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", label]);
        assert!((get(&key) - expected).abs() < 5e-6, "{label}");
    }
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
                    validate_price(&result.value);
                    assert!((result.value.amount() - PV_USD).abs() < 0.01);
                    if metrics.contains(&MetricId::Dv01) {
                        assert!(
                            (result.metric(MetricId::Dv01).expect("parallel DV01") - DV01_USD)
                                .abs()
                                < 5e-6
                        );
                    }
                    if metrics.contains(&MetricId::BucketedDv01) {
                        check_key_rates(
                            result
                                .get_measures()
                                .keys()
                                .filter(|id| id.as_str().starts_with("bucketed_dv01::USD-OIS::"))
                                .count(),
                            |key| result.get_measures()[key],
                        );
                    }
                },
            );
        });
    }
    group.bench_function("full_reprice_25", |b| {
        support::bench(
            b,
            || full_discount_risk(&tranche, black_box(&market), as_of),
            |(pv, dv01, context)| {
                validate_price(pv);
                assert!((pv.amount() - PV_USD).abs() < 0.01);
                assert!((dv01 - DV01_USD).abs() < 5e-6);
                check_key_rates(
                    context
                        .computed
                        .keys()
                        .filter(|id| id.as_str().starts_with("bucketed_dv01::USD-OIS::"))
                        .count(),
                    |key| context.computed[key],
                );
            },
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
        support::bench(
            b,
            || {
                pricer
                    .calculate_correlation_delta(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche correlation delta")
            },
            |value| {
                assert!(value.is_finite());
                capture_case(
                    CaptureSpec {
                        case_id: "cds_tranche_correlation_delta/correlation_delta",
                        entry_point: "CdsTranchePricer::calculate_correlation_delta",
                        requested_metrics: &["correlation_delta"],
                    },
                    &tranche,
                    &market,
                    as_of,
                    &CopulaSpec::Gaussian,
                    || json!({"scalar": value, "unit": "USD per 0.01 absolute correlation"}),
                );
            },
        );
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
        support::bench(
            b,
            || {
                pricer
                    .calculate_jump_to_default(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche jump to default")
            },
            |value| {
                assert!(value.is_finite());
                capture_case(
                    CaptureSpec {
                        case_id: "cds_tranche_jump_to_default/jump_to_default",
                        entry_point: "CdsTranchePricer::calculate_jump_to_default",
                        requested_metrics: &["jump_to_default"],
                    },
                    &tranche,
                    &market,
                    as_of,
                    &CopulaSpec::Gaussian,
                    || json!({"scalar": value, "unit": "USD"}),
                );
            },
        );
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
        support::bench(
            b,
            || {
                pricer
                    .calculate_par_spread(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche par spread")
            },
            |value| {
                assert!(value.is_finite());
                capture_case(
                    CaptureSpec {
                        case_id: "cds_tranche_par_spread/par_spread",
                        entry_point: "CdsTranchePricer::calculate_par_spread",
                        requested_metrics: &["par_spread"],
                    },
                    &tranche,
                    &market,
                    as_of,
                    &CopulaSpec::Gaussian,
                    || json!({"scalar": value, "unit": "basis_points"}),
                );
            },
        );
    });

    group.finish();
}

fn bench_cds_tranche_student_t_npv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_student_t_npv");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    group.bench_function("junior_mezz_3_7_df48", |b| {
        let market = create_market();
        let copula = CopulaSpec::student_t(48.0).unwrap();
        let tranche = tranche_case(3.0, 7.0, 5, 500.0, copula.clone(), vec![]);
        let pricer = CdsTranchePricer::with_copula(copula.clone()).unwrap();
        support::bench(
            b,
            || {
                pricer
                    .price_tranche(black_box(&tranche), black_box(&market), black_box(as_of))
                    .expect("Student-t CDS tranche PV")
            },
            |value| {
                validate_price(value);
                capture_case(
                    CaptureSpec {
                        case_id: "cds_tranche_student_t_npv/junior_mezz_3_7_df48",
                        entry_point: "CdsTranchePricer::price_tranche",
                        requested_metrics: &[],
                    },
                    &tranche,
                    &market,
                    as_of,
                    &copula,
                    || json!({"value": value}),
                );
            },
        );
    });
    group.finish();
}

fn bench_cds_tranche_heterogeneous(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_heterogeneous");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let pool_sizes = [10, 16, 17, 18, 50, 125];

    for &pool_size in &pool_sizes {
        group.bench_with_input(
            BenchmarkId::new("npv_hetero", pool_size),
            &pool_size,
            |b, _| {
                let market = create_market_with_issuers(pool_size);
                let tranche = create_tranche(3.0, 7.0, 5);
                let index = market
                    .get_credit_index("CDX.NA.IG.42")
                    .expect("credit index fixture");
                assert_eq!(
                    index.members().expect("heterogeneous issuer curves").len(),
                    pool_size
                );
                support::bench(
                    b,
                    || {
                        tranche
                            .value(black_box(&market), black_box(as_of))
                            .expect("heterogeneous CDS tranche PV")
                    },
                    |value| {
                        validate_price(value);
                        capture_case(
                            CaptureSpec {
                                case_id: &format!(
                                    "cds_tranche_heterogeneous/npv_hetero/{pool_size}"
                                ),
                                entry_point: "Instrument::value",
                                requested_metrics: &[],
                            },
                            &tranche,
                            &market,
                            as_of,
                            &CopulaSpec::Gaussian,
                            || json!({"value": value}),
                        );
                    },
                );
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
                support::bench(
                    b,
                    || pricer.calculate_correlation_delta(
                        black_box(&tranche), black_box(&market), black_box(as_of),
                    ).expect("heterogeneous correlation delta"),
                    |value| {
                        assert!(value.is_finite());
                        capture_case(
                            CaptureSpec { case_id: &format!("cds_tranche_heterogeneous/correlation_delta/{pool_size}"), entry_point: "CdsTranchePricer::calculate_correlation_delta", requested_metrics: &["correlation_delta"] },
                            &tranche, &market, as_of, &CopulaSpec::Gaussian,
                            || json!({"scalar": value, "unit": "USD per 0.01 absolute correlation"}),
                        );
                    },
                );
            },
        );
    }
    group.finish();
}

#[derive(Clone, Copy)]
enum Workload {
    Standard,
    Senior125,
    StudentT4,
}

struct TrancheControl {
    workload: Workload,
    name: &'static str,
    market: fn() -> MarketContext,
    attach_pct: f64,
    detach_pct: f64,
    coupon_bp: f64,
    copula: CopulaSpec,
    names: usize,
    exact_equal_exposure: bool,
}

fn bench_cds_tranche_p5_controls(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_p5_controls");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let controls = [
        TrancheControl {
            workload: Workload::Standard,
            name: "gaussian_heterogeneous_four_3_7",
            market: create_four_name_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            names: 4,
            exact_equal_exposure: false,
        },
        TrancheControl {
            workload: Workload::Standard,
            name: "gaussian_concentrated_50_3_7",
            market: create_concentrated_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            names: 50,
            exact_equal_exposure: false,
        },
        TrancheControl {
            workload: Workload::Standard,
            name: "gaussian_recovery_dispersion_50_3_7",
            market: create_recovery_dispersion_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            names: 50,
            exact_equal_exposure: false,
        },
        TrancheControl {
            workload: Workload::Senior125,
            name: "gaussian_equal_exposure_125_40_80_extended",
            market: create_high_hazard_equal_market,
            attach_pct: 40.0,
            detach_pct: 80.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            names: 125,
            exact_equal_exposure: true,
        },
        TrancheControl {
            workload: Workload::Standard,
            name: "gaussian_homogeneous_125_40_80",
            market: create_high_hazard_homogeneous_market,
            attach_pct: 40.0,
            detach_pct: 80.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::Gaussian,
            names: 125,
            exact_equal_exposure: true,
        },
        TrancheControl {
            workload: Workload::Standard,
            name: "gaussian_homogeneous_125_60_100",
            market: create_high_hazard_homogeneous_market,
            attach_pct: 60.0,
            detach_pct: 100.0,
            coupon_bp: 25.0,
            copula: CopulaSpec::Gaussian,
            names: 125,
            exact_equal_exposure: true,
        },
        TrancheControl {
            workload: Workload::StudentT4,
            name: "student_t_equal_exposure_4_3_7_df48_extended",
            market: create_student_t_equal_market,
            attach_pct: 3.0,
            detach_pct: 7.0,
            coupon_bp: 500.0,
            copula: CopulaSpec::student_t(48.0).expect("Student-t control"),
            names: 4,
            exact_equal_exposure: true,
        },
    ];
    for control in controls {
        group.bench_function(control.name, |b| {
            let market = (control.market)();
            let mut tranche = tranche_case(
                control.attach_pct,
                control.detach_pct,
                5,
                control.coupon_bp,
                control.copula.clone(),
                vec![],
            );
            let index = market
                .get_credit_index(&tranche.credit_index_id)
                .expect("control index");
            assert_eq!(usize::from(index.num_constituents()), control.names);
            if let Some(curves) = index.members() {
                let positive: Vec<_> = curves
                    .keys()
                    .filter_map(|id| {
                        let weight = index.get_issuer_weight(id).expect("known pool member");
                        (weight > 0.0).then_some((
                            weight,
                            index.get_issuer_recovery(id).expect("known pool member"),
                        ))
                    })
                    .collect();
                assert_eq!(positive.len(), control.names);
                assert_eq!(
                    positive.iter().all(|entry| *entry == positive[0]),
                    control.exact_equal_exposure,
                );
            }
            let pricer =
                CdsTranchePricer::with_copula(control.copula.clone()).expect("control pricer");
            // Only the explicitly named extended runs request more work.
            // The senior default rejection also has a sealed-input regression.
            match control.workload {
                Workload::Standard => {}
                Workload::Senior125 => {
                    tranche.settlement.limits.max_state_visits = 200_000_000_000;
                }
                Workload::StudentT4 => {
                    use finstack_quant_core::{Error, InputError};
                    assert_eq!(tranche.settlement.limits.max_factor_evaluations, 100_000_000);
                    let err = pricer.price_tranche(&tranche, &market, as_of)
                        .expect_err("daily Student-t quadrature exceeds the standard factor budget");
                    assert!(matches!(&err,
                        Error::Input(InputError::SolverConvergenceFailed { reason, .. })
                            if reason.contains("evaluation limit") && reason.contains("root comparison")
                    ), "{err}");
                    // Both loss caps integrate separately. Two caps × 1,825
                    // closes × 96 scales × up to 32 panels × 24 evaluations
                    // require up to 269,107,200 initial samples, plus marginal
                    // checks and any adaptive panel subdivisions.
                    tranche.settlement.limits.max_factor_evaluations = 300_000_000;
                }
            }
            support::bench(
                b,
                || {
                    pricer
                        .price_tranche(black_box(&tranche), black_box(&market), black_box(as_of))
                        .expect("tranche control PV")
                },
                |value| {
                    validate_price(value);
                    match control.workload {
                        Workload::Standard => {}
                        Workload::Senior125 => {
                            // Sealed daily reference and unchanged USD uncertainty allowance.
                            assert!((value.amount() - 2_149_562.253_457_125_3).abs()
                                + 1e-5 <= 0.380_647_087_448_275_36, "{value:?}");
                        }
                        Workload::StudentT4 => {
                            // Each loss exceeds detachment. Offline SciPy integration of
                            // the four conditional survivals (df 48, correlation 0.25)
                            // gave USD 1,975,252.567649 in premium and 2,352,729.759879
                            // in protection. Laguerre 80 × Hermite 96 and Laguerre 112 ×
                            // Legendre 192 on [-11,11] agreed within USD 0.000001.
                            // CREDIT-18 §4 uses the prior close for each accrual day.
                            // Separate enumeration by first default date, with the default
                            // day included in earned premium, reproduced the premium leg.
                            // The 1e-8 loss allowance on USD 10m, including the full
                            // 1,838 days of premium at 500 bp ACT/360, is below USD 0.13.
                            assert!((value.amount() + 377_477.192_230).abs() <= 0.13, "{value:?}");
                        }
                    }
                    capture_case(
                        CaptureSpec {
                            case_id: &format!("cds_tranche_p5_controls/{}", control.name),
                            entry_point: "CdsTranchePricer::price_tranche",
                            requested_metrics: &[],
                        },
                        &tranche,
                        &market,
                        as_of,
                        &control.copula,
                        || json!({"value": value}),
                    );
                },
            );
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
    assert_eq!(
        prepared.price(correlation).unwrap(),
        pricer.price_tranche(&tranche, &market, as_of).unwrap()
    );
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
    for trial in &trials {
        assert_eq!(
            prepared_noncontiguous.price(trial).unwrap(),
            pricer
                .prepare(&noncontiguous, &market, as_of)
                .unwrap()
                .price(trial)
                .unwrap()
        );
    }
    // Alternate the detachment knot so the actual interpolated attachment
    // correlation changes on every trial: this is a cache-invalidation control.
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
    bench_cds_tranche_p5_controls,
    bench_cds_tranche_prepared
);
criterion_main!(benches);
