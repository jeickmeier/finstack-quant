//! Calibrated credit risk benchmarks (CDS, CDS Option, CDS Index, CDS Tranche).
//!
//! These cases exercise par-spread hazard recalibration via
//! `CachedRecalibrationProvider` and therefore live in
//! `finstack-quant-calibration`, which owns the calibration engine and depends
//! on `finstack-quant-valuations-credit`.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::correlation::CopulaSpec;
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
use finstack_quant_valuations::instruments::{Instrument, PayReceive};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use time::{Month, macros::date};

#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../../valuations/tests/support/credit.rs"]
mod credit_support;
#[path = "../../valuations/benches/support/record.rs"]
mod record;
#[path = "../../valuations/benches/support/mod.rs"]
mod support;

// Single-name CDS CS01

fn create_cds(tenor_years: i32) -> CreditDefaultSwap {
    let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + tenor_years, Month::January, 1).unwrap();

    credit_support::cds_buy_protection(
        format!("CDS-{}Y", tenor_years),
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        maturity,
        "USD-OIS",
        "ACME-HAZARD",
    )
    .unwrap()
}

fn create_cds_market(calibrated: bool) -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (3.0, 0.94),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let hazard = if calibrated {
        credit_support::calibrated_hazard_curve_with_pillars(
            &source_market,
            base,
            "ACME-HAZARD",
            "ACME",
            "USD-OIS",
            &[(365, 100.0), (1095, 110.0), (1825, 120.0), (3650, 150.0)],
        )
        .unwrap()
    } else {
        // An independently supplied risk-neutral intensity curve, in annual
        // ACT/365F units at the same dates as the par-spread market.
        HazardCurve::from_dates(
            "ACME-HAZARD",
            base,
            &[
                (date!(2026 - 01 - 01), 0.016854660893476),
                (date!(2028 - 01 - 01), 0.019432673045208),
                (date!(2029 - 12 - 31), 0.023031096705267),
                (date!(2034 - 12 - 30), 0.032104155498436),
            ],
            finstack_quant_core::dates::DayCount::Act365F,
            0.40,
            None,
        )
        .expect("direct intensities")
    };
    source_market.insert(hazard).expect("insert market curve")
}

// Controls from an independent quarterly CDS worksheet. QuantLib 1.43
// US settlement calendar, ACT/360 through maturity, T+3 rebate, 40%
// recovery and daily midpoint integration of default payments. Direct
// hazards use the same dates. Index discount factors use Hagan-West
// interpolation. The USD 0.20 budget covers midpoint vs exact daily
// integration and two 1e-8 per-notional calibration residuals on USD 10m.
fn check_value(result: &ValuationResult, expected: f64, tolerance: f64) {
    assert_eq!(result.value.currency(), Currency::USD);
    let actual = result.value.amount();
    assert!(
        (actual - expected).abs() < tolerance,
        "PV {actual} vs {expected}"
    );
    assert!(
        result
            .get_measures()
            .values()
            .all(|value| value.is_finite())
    );
}
fn check_metric(result: &ValuationResult, name: &str, expected: f64, tolerance: f64) {
    let actual = result.get_measures()[name];
    assert!(
        (actual - expected).abs() < tolerance,
        "{name}: {actual} vs {expected}"
    );
}

fn check_cds(result: &ValuationResult, pv: f64, cs01: f64) {
    check_value(result, pv, 0.20);
    check_metric(result, "cs01", cs01, 0.20);
    check_metric(result, "cs01::ACME-HAZARD", cs01, 0.20);
}

fn check_credit_buckets(result: &ValuationResult) {
    check_value(result, 91476.4208019333, 0.20);
    // Independent single-quote +/-1 bp recalibrations. The key labels use
    // calendar day offsets expressed in ACT/360 years.
    check_metric(result, "bucketed_cs01", 4529.5874120408, 0.20);
    let expected = [
        ("1y", -4.3234701209),
        ("37m", -17.6348847234),
        ("61m", 4546.2592683074),
        ("122m", 5.2864985776),
    ];
    let prefix = "bucketed_cs01::ACME-HAZARD::";
    assert_eq!(
        result
            .get_measures()
            .keys()
            .filter(|id| id.as_str().starts_with(prefix))
            .count(),
        4
    );
    for (key, reference) in expected {
        check_metric(result, &format!("{prefix}{key}"), reference, 0.20);
    }
}

// Dated lognormal CDSO worksheet. On the 30% market surface, integrate the
// clean exercise payment over the spread distribution (128-point split
// Gauss-Legendre), include front-end losses, and solve the spread mean to
// the forward clean CDS PV. Delta is the +/-1 bp hedge ratio. The old
// 0.090275900464 was its dimensionless change across +/-5 bp. Independent
// six-node daily quadrature and par bootstraps at -1/0/+1 bp yield USD
// 144817.58058623, 148736.56810924 and 152688.20371892 respectively.
// Spread curvature allows USD 0.10 per price with stencil weights 1/2/1,
// divided by (0.0001)^2. Vega moves volatility by one point and
// theta removes one day of variance. Allow one dollar in option PV and
// 0.1 dollar on decay and vega for numerical integration and US holidays.
fn check_option(result: &ValuationResult, metrics: &[MetricId]) {
    check_value(result, 148736.56864786, 1.0);
    for metric in metrics {
        let (expected, tol) = match metric.as_str() {
            "delta" => (0.975991785966, 1e-5),
            "spread_gamma" => (3_264_808_667.77, 40_000_000.0),
            "vega" => (785.646347875, 0.1),
            "theta" => (-65.502754988, 0.1),
            _ => unreachable!("missing hedge reference"),
        };
        check_metric(result, metric.as_str(), expected, tol);
    }
}

// Hedge delta and gamma rebootstrap the same par quotes as CS01.
fn bench_cds_option_hedge_greeks(c: &mut Criterion) {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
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
        .strike(CdsOptionStrike::Spread(rust_decimal::Decimal::new(1, 2)))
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
            support::bench(
                b,
                || {
                    option
                        .price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(metrics),
                            credit_support::pricing_options(),
                        )
                        .expect("CDS option quote-replay Greeks")
                },
                |result| check_option(result, metrics),
            );
        });
    }
}

fn bench_cds_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_cs01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (tenor, pv, cs01) in [
        (1, -13.3077114388, 992.8053256272),
        (3, 28642.1288974222, 2858.4447753674),
        (5, 91476.4208019333, 4529.5879037115),
        (10, 395119.9452078042, 7598.7929198843),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let market = create_cds_market(true);
                let cds = create_cds(tenor);
                support::bench(
                    b,
                    || {
                        cds.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::Cs01]),
                            credit_support::pricing_options(),
                        )
                        .expect("CDS CS01")
                    },
                    |result| check_cds(result, pv, cs01),
                );
            },
        );
    }
    group.finish();
}

fn bench_cds_cs01_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_cs01_metrics");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let cases = [
        ("parallel", MetricId::Cs01),
        ("bucketed", MetricId::BucketedCs01),
    ];

    for (name, metric) in cases {
        let metrics = [metric];
        group.bench_function(name, |b| {
            let market = create_cds_market(true);
            let cds = create_cds(5);
            support::bench(
                b,
                || {
                    cds.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(metrics.as_slice()),
                        credit_support::pricing_options(),
                    )
                    .expect("CDS requested spread risk")
                },
                |result| match metrics[0].as_str() {
                    "cs01" => check_cds(result, 91476.4208019333, 4529.5879037115),
                    "bucketed_cs01" => check_credit_buckets(result),
                    _ => unreachable!("spread metric"),
                },
            );
        });
    }
    group.finish();
}

// USD per bp from separate +/-1 bp parallel and triangular zero-rate
// shocks applied at cashflow dates. Each table carries the 5Y then 10Y
// buyer. REPLAY refits the original par spreads for every rate scenario,
// DIRECT keeps independent supplied hazard intensities fixed. A 0.0001
// USD tolerance covers day-cell integration in these central differences.
struct DiscountRisk {
    pv: f64,
    dv01: f64,
    total: f64,
    buckets: [f64; 11],
}
const DIRECT: [DiscountRisk; 2] = [
    DiscountRisk {
        pv: 91476.4208019333,
        dv01: -24.9502846213,
        total: -24.9502842355,
        buckets: [
            -0.1093806159,
            0.0003758796,
            -0.9109168892,
            -2.7482549308,
            -7.1305895614,
            -12.2331813892,
            -1.8259193319,
            0.0075826033,
            0.0000000000,
            0.0000000000,
            0.0000000000,
        ],
    },
    DiscountRisk {
        pv: 395119.9452078042,
        dv01: -243.6413581031,
        total: -243.6413465185,
        buckets: [
            -0.1093806159,
            0.0003758797,
            -0.9109168892,
            -2.7482549308,
            -7.1305895614,
            -12.2331813891,
            -25.6624277196,
            -40.2120660527,
            -43.3493967881,
            -69.8433535674,
            -41.4421548838,
        ],
    },
];
const REPLAY: [DiscountRisk; 2] = [
    DiscountRisk {
        pv: 91476.4208019333,
        dv01: -23.2333984673,
        total: -23.2333982449,
        buckets: [
            -0.2034898122,
            -0.4300601302,
            -1.6956759193,
            -3.7597957067,
            -5.3820383596,
            -6.8562158347,
            -4.9659825820,
            0.0194527920,
            0.0126856969,
            0.0205677241,
            0.0071538867,
        ],
    },
    DiscountRisk {
        pv: 395119.9452078042,
        dv01: -183.7290814270,
        total: -183.7290745129,
        buckets: [
            -0.4019243749,
            -1.0478561450,
            -4.1619954901,
            -9.2459350137,
            -13.3556949107,
            -17.1086158918,
            -20.1626365820,
            -22.8186017147,
            -24.7609626245,
            -39.7053334769,
            -30.9595182886,
        ],
    },
];
fn check_discount_risk(result: &ValuationResult, expected: &DiscountRisk) {
    check_value(result, expected.pv, 0.20);
    check_metric(result, "dv01", expected.dv01, 0.0001);
    check_metric(result, "bucketed_dv01", expected.total, 0.0001);
    let prefix = "bucketed_dv01::USD-OIS::";
    assert_eq!(
        result
            .get_measures()
            .keys()
            .filter(|id| id.as_str().starts_with(prefix))
            .count(),
        11
    );
    for (key, val) in [
        "3m", "6m", "1y", "2y", "3y", "4y", "5y", "6y", "7y", "8y", "10y",
    ]
    .into_iter()
    .zip(expected.buckets)
    {
        check_metric(result, &format!("{prefix}{key}"), val, 0.0001);
    }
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
                let first = credit_support::pricing_options().with_config(&config);
                let second = if shared {
                    first.clone()
                } else {
                    credit_support::pricing_options().with_config(&config)
                };
                let reprice = |trade: &CreditDefaultSwap, options| {
                    trade
                        .price_with_metrics(&market, hazard.base_date(), &metrics, options)
                        .expect("CDS parallel and bucketed discount risk")
                };
                [reprice(&trades[0], first), reprice(&trades[1], second)]
            };
            support::bench(
                b,
                || price(shared),
                |results| {
                    let expected = if calibrated { &REPLAY } else { &DIRECT };
                    for ((result, standalone), reference) in
                        results.iter().zip(price(false)).zip(expected)
                    {
                        check_discount_risk(result, reference);
                        check_discount_risk(&standalone, reference);
                        assert_eq!(result.value, standalone.value);
                        assert_eq!(result.get_measures(), standalone.get_measures());
                    }
                },
            );
        });
    }
    group.finish();
}

// CDS Index CS01

fn create_cds_index_single_curve(tenor_years: i32) -> CdsIndex {
    let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let end = Date::from_calendar_date(2025 + tenor_years, Month::January, 1).unwrap();
    let preset = CdsIndexParams::cdx_na_ig(42, 1, 100.0);

    let mut index = CdsIndex::from_preset(
        &preset,
        CdsTradeParams {
            id: format!("CDX-{}Y", tenor_years).into(),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: 0.40,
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
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let hazard = credit_support::calibrated_hazard_curve_with_pillars(
        &source_market,
        base,
        "CDX-HAZARD",
        "CDX",
        "USD-OIS",
        &[(365, 120.0), (1095, 150.0), (1825, 180.0), (3650, 210.0)],
    )
    .expect("calibrated index hazard with replay metadata");

    source_market.insert(hazard).expect("insert market curve")
}

fn bench_cds_index_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_index_cs01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (tenor, cs01) in [
        (1, 989.4866711716),
        (3, 2805.0846543613),
        (5, 4335.1640057919),
        (10, 6947.6787094712),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let index = create_cds_index_single_curve(tenor);
                let market = create_index_market_single_curve();
                assert_eq!(index.pricing, IndexPricing::SingleCurve);
                let recalibration_provider = CachedRecalibrationProvider::default();
                support::bench(
                    b,
                    || {
                        index
                            .cs01(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&recalibration_provider),
                            )
                            .expect("CDS index risk")
                    },
                    |value| assert!((*value - cs01).abs() < 0.20, "index CS01 {value} vs {cs01}"),
                );
            },
        );
    }
    group.finish();
}

fn bench_cds_index_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_index_metrics");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let metrics = vec![MetricId::ParSpread, MetricId::Cs01, MetricId::RiskyPv01];

    for (tenor, pv, par, risky_pv01, cs01) in [
        (
            3,
            141994.5243046733,
            149.9929544048,
            2840.2907168641,
            2805.0846543613,
        ),
        (
            5,
            358528.3397443889,
            180.0284966964,
            4480.0084288027,
            4335.1640057919,
        ),
        (
            10,
            833212.9147516306,
            210.0112433522,
            7573.8887168483,
            6947.6787094712,
        ),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, _| {
                let index = create_cds_index_single_curve(tenor);
                let market = create_index_market_single_curve();
                assert_eq!(index.pricing, IndexPricing::SingleCurve);
                support::bench(
                    b,
                    || {
                        index
                            .price_with_metrics(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&metrics),
                                credit_support::pricing_options(),
                            )
                            .expect("CDS index risk")
                    },
                    |result| {
                        check_value(result, pv, 0.20);
                        check_metric(result, "cs01", cs01, 0.20);
                        check_metric(result, "par_spread", par, 0.0001);
                        check_metric(result, "risky_pv01", risky_pv01, 0.01);
                    },
                );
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
    let index_curve = credit_support::calibrated_hazard_curve_with_pillars(
        &source_market,
        base,
        "CDX.NA.IG.42",
        "CDX.NA.IG.42",
        "USD-OIS",
        &[
            (365, 60.0),
            (1095, 75.0),
            (1825, 90.0),
            (2555, 110.0),
            (3650, 130.0),
        ],
    )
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

    let index_data = CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(Arc::new(index_curve.clone()))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .numeric_tranche(
            42,
            1,
            date!(2029 - 12 - 31),
            base,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .expect("Gaussian law"),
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

// The independent worksheet in support/tranche_daily_reference.md prices
// 1,825 daily closes and 21 ACT/360 coupons for the protection seller.
// It checks Gaussian binomial moments against direct summation and
// recalibrates to the five dated par spreads at ±1 bp. The USD limits
// cover integration and calibration error on USD 10 million.
fn validate_tranche_cs01(result: &ValuationResult) {
    check_value(result, -807_904.850_280, 1.0);
    check_metric(result, "cs01", -37_571.706_897, 0.25);
}

fn capture_tranche_case(
    case_id: &str,
    entry_point: &'static str,
    requested_metrics: &[&str],
    tranche: &CdsTranche,
    market: &MarketContext,
    as_of: Date,
    copula: &CopulaSpec,
    output: impl FnOnce() -> Value,
) {
    record::capture(case_id, || {
        let index = market
            .get_credit_index(&tranche.credit_index_id)
            .expect("captured credit index");
        json!({
            "fixture": {
                "instrument": tranche,
                "market": market,
                "as_of": as_of,
                "model": {
                    "registry_model": tranche.default_model(),
                    "copula": copula,
                    "entry_point": entry_point,
                },
                "requested_metrics": requested_metrics,
                "dimensions": {
                    "registered_names": index.num_constituents(),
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

fn bench_cds_tranche_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_cs01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    group.bench_function("cs01", |b| {
        let market = create_tranche_market();
        let tranche = create_tranche();
        support::bench(
            b,
            || {
                tranche
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        &[MetricId::Cs01],
                        credit_support::pricing_options(),
                    )
                    .expect("CDS tranche CS01")
            },
            |result| {
                validate_tranche_cs01(result);
                capture_tranche_case(
                    "cds_tranche_cs01/cs01",
                    "Instrument::price_with_metrics",
                    &["cs01"],
                    &tranche,
                    &market,
                    as_of,
                    &CopulaSpec::Gaussian,
                    || json!({"value": result.value, "metrics": result.get_measures()}),
                );
            },
        );
    });
    group.finish();
}

fn bench_cds_tranche_all_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_tranche_all_metrics");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    group.bench_function("all_metrics", |b| {
        let market = create_tranche_market();
        let tranche = create_tranche();
        let pricer = CdsTranchePricer::gaussian();
        support::bench(
            b,
            || {
                let cs01 = tranche
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        &[MetricId::Cs01],
                        credit_support::pricing_options(),
                    )
                    .expect("CDS tranche CS01");
                let corr_delta = pricer
                    .calculate_correlation_delta(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche correlation delta");
                let jtd = pricer
                    .calculate_jump_to_default(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche jump to default");
                let par = pricer
                    .calculate_par_spread(&tranche, black_box(&market), black_box(as_of))
                    .expect("CDS tranche par spread");
                (cs01, [corr_delta, jtd, par])
            },
            |(cs01, values)| {
                validate_tranche_cs01(cs01);
                // The worksheet moves all correlation knots by ±0.01.
                // One default costs 0.48% of the pool, below attachment.
                // The 124-name residual is worth −1,128,082.63 USD with
                // zero immediate payout. Par uses the dirty annuity.
                assert!((values[0] - 19_617.927_959).abs() < 0.25, "correlation delta {}", values[0]);
                assert!((values[1] + 320_177.781_789).abs() < 0.25, "jump to default {}", values[1]);
                assert!((values[2] - 702.605_832).abs() < 0.001, "par spread {}", values[2]);
                capture_tranche_case(
                    "cds_tranche_all_metrics/all_metrics",
                    "price_with_metrics + calculate_correlation_delta + calculate_jump_to_default + calculate_par_spread",
                    &["cs01", "correlation_delta", "jump_to_default", "par_spread"],
                    &tranche,
                    &market,
                    as_of,
                    &CopulaSpec::Gaussian,
                    || {
                        json!({
                            "value": cs01.value,
                            "metrics": {
                                "cs01_result": cs01.get_measures(),
                                "correlation_delta": values[0],
                                "jump_to_default": values[1],
                                "par_spread": values[2],
                            },
                        })
                    },
                );
            },
        );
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
