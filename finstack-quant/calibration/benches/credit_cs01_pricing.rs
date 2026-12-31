//! Credit risk that recalibrates par spreads: CDS, CDS options, indices and tranches.
//!
//! Every risk call gets a new `CachedRecalibrationProvider`, so no solve is reused
//! between iterations. Only `cds_index_cs01` keeps one provider, so it times cached
//! curves. These benches live here because `finstack-quant-calibration`
//! owns the provider and depends on `finstack-quant-valuations-credit`.

#[path = "support/cds.rs"]
mod cds;
#[path = "support/plan.rs"]
mod plan;

use cds::{RECOVERY, hazard_step, par_spreads};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::quotes::Pillar;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime;
use finstack_quant_valuations::instruments::credit_derivatives::cds::{
    CdsTradeParams, CreditDefaultSwap,
};
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexParams, CdsIndexSettlement, IndexPricing,
};
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionStrike, ProtectionStartConvention,
};
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    CdsTranche, CdsTrancheParams, CdsTranchePricer,
};
use finstack_quant_valuations::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations::market::conventions::CdsConvention;
use finstack_quant_valuations::metrics::MetricId;
use plan::{calibrate, plan};
use rust_decimal::Decimal;
use serde_json::json;
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

fn pricing_options() -> PricingOptions {
    PricingOptions::default()
        .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))
}

fn anniversary(years: i32) -> Date {
    AS_OF.replace_year(2025 + years).expect("anniversary")
}

/// Add a hazard curve calibrated from `(days, par spread in bp)` pillars. The curve
/// keeps its quotes, which spread and rate risk replay.
fn with_calibrated_hazard<const N: usize>(
    discount: DiscountCurve,
    curve_id: &str,
    pillars: [(i64, f64); N],
) -> MarketContext {
    let quotes = pillars.map(|(days, bp)| (Pillar::Date(AS_OF + time::Duration::days(days)), bp));
    let step = hazard_step(
        curve_id,
        curve_id,
        AS_OF,
        "USD-OIS",
        CalibrationMethod::Bootstrap,
    );
    let mut envelope = plan("hazard", [("hazard", par_spreads(curve_id, quotes), step)]);
    envelope.prior_market = vec![PriorMarketObject::DiscountCurve(discount)];
    MarketContext::try_from(calibrate(&envelope).result.final_market).expect("calibrated market")
}

// Single-name CDS CS01

fn create_cds(tenor_years: i32) -> CreditDefaultSwap {
    CreditDefaultSwap::from_convention(
        CdsConvention::IsdaNa,
        Decimal::ONE_HUNDRED,
        CdsTradeParams {
            id: format!("CDS-{tenor_years}Y").into(),
            notional: Money::from((10_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: AS_OF,
            end: anniversary(tenor_years),
            recovery_rate: RECOVERY,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: "ACME-HAZARD".into(),
        },
    )
    .expect("valid CDS")
}

fn create_cds_market(calibrated: bool) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (3.0, 0.94),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    if calibrated {
        return with_calibrated_hazard(
            discount,
            "ACME-HAZARD",
            [(365, 100.0), (1095, 110.0), (1825, 120.0), (3650, 150.0)],
        );
    }
    // Annual ACT/365F intensities near the calibrated ones, on the same dates.
    let hazard = HazardCurve::from_dates(
        "ACME-HAZARD",
        AS_OF,
        &[
            (date!(2026 - 01 - 01), 0.0169),
            (date!(2028 - 01 - 01), 0.0194),
            (date!(2029 - 12 - 31), 0.0230),
            (date!(2034 - 12 - 30), 0.0321),
        ],
        DayCount::Act365F,
        RECOVERY,
        None,
    )
    .expect("direct intensities");
    MarketContext::new()
        .insert(discount)
        .expect("insert discount curve")
        .insert(hazard)
        .expect("insert hazard curve")
}

// Hedge delta and gamma rebootstrap the same par quotes as CS01.
fn bench_cds_option_hedge_greeks(c: &mut Criterion) {
    let surface = VolSurface::flat(
        "CDSOPT-VOL",
        0.30,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )
    .expect("credit volatility");
    let market = create_cds_market(true).insert_surface(surface);
    let option = CdsOption::builder()
        .id("CDSOPT-CALL-CORP-5Y".into())
        .strike(CdsOptionStrike::Spread(Decimal::new(1, 2)))
        .option_type(finstack_quant_models::types::OptionType::Call)
        .expiry(date!(2025 - 06 - 30))
        .underlying_maturity(date!(2029 - 12 - 31))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .recovery_rate(0.4)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("ACME-HAZARD".into())
        .vol_surface_id("CDSOPT-VOL".into())
        .protection_start_convention(ProtectionStartConvention::Forward)
        .build()
        .expect("CDS option");
    let cases: [(&str, &[MetricId]); 3] = [
        ("cds_option_greeks/delta", &[MetricId::Delta]),
        ("cds_option_greeks/spread_gamma", &[MetricId::SpreadGamma]),
        (
            "cds_option_all_greeks/all_greeks_sequential",
            &[
                MetricId::Delta,
                MetricId::SpreadGamma,
                MetricId::Vega,
                MetricId::Theta,
            ],
        ),
    ];
    for (name, metrics) in cases {
        c.bench_function(name, |b| {
            b.iter(|| {
                option
                    .price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(metrics),
                        pricing_options(),
                    )
                    .expect("CDS option quote-replay Greeks")
            });
        });
    }
}

fn bench_cds_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_cs01");

    for tenor in [1, 3, 5, 10] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let market = create_cds_market(true);
                let cds = create_cds(tenor);
                b.iter(|| {
                    cds.price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(&[MetricId::Cs01]),
                        pricing_options(),
                    )
                    .expect("CDS CS01")
                });
            },
        );
    }
    group.finish();
}

fn bench_cds_cs01_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_cs01_metrics");

    let cases = [
        ("parallel", MetricId::Cs01),
        ("bucketed", MetricId::BucketedCs01),
    ];

    for (name, metric) in cases {
        let metrics = [metric];
        group.bench_function(name, |b| {
            let market = create_cds_market(true);
            let cds = create_cds(5);
            b.iter(|| {
                cds.price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    black_box(metrics.as_slice()),
                    pricing_options(),
                )
                .expect("CDS requested spread risk")
            });
        });
    }
    group.finish();
}

/// Two maturities consume the same calibrated hazard under 24 discount shocks.
/// Each iteration starts a new request, so a warm provider never crosses samples.
fn bench_cds_dependency_replay(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_dependency_replay");
    for (case, calibrated, shared) in [
        ("shared_recipe", true, true),
        ("separate_providers", true, false),
        ("direct_hazard", false, true),
    ] {
        group.bench_function(case, |b| {
            let market = create_cds_market(calibrated);
            let hazard = market.get_hazard("ACME-HAZARD").expect("hazard");
            assert_eq!(
                market
                    .get_hazard("ACME-HAZARD")
                    .expect("hazard")
                    .hazard_calibration()
                    .is_some(),
                calibrated
            );
            let mut config = FinstackConfig::default();
            config
                .extensions
                .insert(
                    "valuations.sensitivities.v1",
                    json!({"dv01_buckets_years": [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.]}),
                )
                .expect("discount grid");
            let trades = [create_cds(5), create_cds(10)];
            let metrics = [MetricId::Dv01, MetricId::BucketedDv01];
            let price = |shared: bool| {
                let first = pricing_options().with_config(&config);
                let second = if shared {
                    first.clone()
                } else {
                    pricing_options().with_config(&config)
                };
                let reprice = |trade: &CreditDefaultSwap, options| {
                    trade
                        .price_with_metrics(&market, hazard.base_date(), &metrics, options)
                        .expect("CDS parallel and bucketed discount risk")
                };
                [reprice(&trades[0], first), reprice(&trades[1], second)]
            };
            b.iter(|| price(shared));
        });
    }
    group.finish();
}

// CDS Index CS01

fn create_cds_index_single_curve(tenor_years: i32) -> CdsIndex {
    let preset = CdsIndexParams::cdx_na_ig(42, 1, 100.0);

    let mut index = CdsIndex::from_preset(
        &preset,
        CdsTradeParams {
            id: format!("CDX-{}Y", tenor_years).into(),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: AS_OF,
            end: anniversary(tenor_years),
            recovery_rate: RECOVERY,
            discount_curve_id: CurveId::new("USD-OIS"),
            credit_curve_id: CurveId::new("CDX-HAZARD"),
        },
    )
    .expect("valid benchmark parameters");
    index.settlement = Some(CdsIndexSettlement {
        as_of: start,
        events: vec![],
        earned: vec![],
    });
    index
}

fn create_index_market_single_curve() -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    with_calibrated_hazard(
        discount,
        "CDX-HAZARD",
        [(365, 120.0), (1095, 150.0), (1825, 180.0), (3650, 210.0)],
    )
}

fn bench_cds_index_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_index_cs01");

    for tenor in [1, 3, 5, 10] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let index = create_cds_index_single_curve(tenor);
                let market = create_index_market_single_curve();
                assert_eq!(index.pricing, IndexPricing::SingleCurve);
                let recalibration_provider = CachedRecalibrationProvider::default();
                b.iter(|| {
                    index
                        .cs01(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&recalibration_provider),
                        )
                        .expect("CDS index risk")
                });
            },
        );
    }
    group.finish();
}

fn bench_cds_index_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_index_metrics");
    let metrics = vec![MetricId::ParSpread, MetricId::Cs01, MetricId::RiskyPv01];

    for tenor in [3, 5, 10] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let index = create_cds_index_single_curve(tenor);
                let market = create_index_market_single_curve();
                assert_eq!(index.pricing, IndexPricing::SingleCurve);
                b.iter(|| {
                    index
                        .price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metrics),
                            pricing_options(),
                        )
                        .expect("CDS index risk")
                });
            },
        );
    }
    group.finish();
}

// CDS Tranche CS01

fn create_tranche() -> CdsTranche {
    let maturity = date!(2029 - 12 - 31);

    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        3.0,
        7.0,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");

    CdsTranche::new(
        "CDX_IG42_3_7_5",
        &tranche_params,
        finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "weekends_only".into(),
        },
        finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        "USD-OIS",
        "CDX.NA.IG.42",
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters")
}

fn create_tranche_market() -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95),
            (3.0, 0.87),
            (5.0, 0.78),
            (7.0, 0.70),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let market = with_calibrated_hazard(
        discount,
        "CDX.NA.IG.42",
        [
            (365, 60.0),
            (1095, 75.0),
            (1825, 90.0),
            (2555, 110.0),
            (3650, 130.0),
        ],
    );
    let correlations = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.30),
            (7.0, 0.38),
            (10.0, 0.44),
            (15.0, 0.53),
            (30.0, 0.70),
        ])
        .build()
        .expect("base correlation curve");
    let index = CreditIndexData::builder()
        .homogeneous(125, RECOVERY)
        .index_credit_curve(market.get_hazard("CDX.NA.IG.42").expect("index hazard"))
        .base_correlation_curve(Arc::new(correlations))
        .build()
        .expect("credit index");
    market
        .insert(Arc::clone(index.base_correlation_curve()))
        .expect("insert base correlation curve")
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("insert credit index")
}

fn bench_cds_tranche_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_cs01");
    group.bench_function("cs01", |b| {
        let market = create_tranche_market();
        let tranche = create_tranche();
        b.iter(|| {
            tranche
                .price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    &[MetricId::Cs01],
                    pricing_options(),
                )
                .expect("CDS tranche CS01")
        });
    });
    group.finish();
}

fn bench_cds_tranche_all_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_all_metrics");

    group.bench_function("all_metrics", |b| {
        let market = create_tranche_market();
        let tranche = create_tranche();
        let pricer = CdsTranchePricer::new();
        b.iter(|| {
            let cs01 = tranche
                .price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    &[MetricId::Cs01],
                    pricing_options(),
                )
                .expect("CDS tranche CS01");
            let corr_delta = pricer
                .calculate_correlation_delta(&tranche, black_box(&market), black_box(AS_OF))
                .expect("CDS tranche correlation delta");
            let jtd = pricer
                .calculate_jump_to_default(&tranche, black_box(&market), black_box(AS_OF))
                .expect("CDS tranche jump to default");
            let par = pricer
                .calculate_par_spread(&tranche, black_box(&market), black_box(AS_OF))
                .expect("CDS tranche par spread");
            (cs01, [corr_delta, jtd, par])
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_cds_cs01,
    bench_cds_cs01_metrics,
    bench_cds_option_hedge_greeks,
    bench_cds_dependency_replay,
    bench_cds_index_cs01,
    bench_cds_index_metrics,
    bench_cds_tranche_cs01,
    bench_cds_tranche_all_metrics,
);
criterion_main!(benches);
