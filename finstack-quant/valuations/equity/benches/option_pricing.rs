//! Equity option pricing benchmarks.
//!
//! Measures performance of Black-Scholes pricing and Greeks:
//! - Present value (call and put)
//! - Full Greeks calculation (delta, gamma, vega, theta, rho)
//! - Bucketed equity vega
//!
//! Barrier option FD Greeks live in `finstack-quant-valuations-exotics`'s
//! `mc_exotics_pricing` target.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_equity::equity_option::EquityOption;

#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/support/options.rs"]
mod option_support;
#[path = "../../benches/support/mod.rs"]
mod support;
use std::hint::black_box;
use time::Month;

fn create_call_option(expiry_months: i64) -> EquityOption {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let expiry = base + time::Duration::days(expiry_months * 30);

    option_support::equity_option_european_call(
        format!("CALL-{}M", expiry_months),
        "AAPL",
        100.0, // ATM strike
        expiry,
        100.0, // 100 shares
    )
    .expect("equity option should build in benchmarks")
}

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.80),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let vol_surface = VolSurface::from_grid(
        "EQUITY-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[80.0, 90.0, 100.0, 110.0, 120.0],
        &[0.25; 20], // Flat 25% vol
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap()
    .with_expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(base));

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

// USD for 100 shares. QuantLib analytic Europeans on the specified dated
// discount factors and 2% continuous dividend yield. American via an offline
// NumPy 201-step Leisen-Reimer rollback with Peizer-Pratt inversion, ±1
// spot delta, ±3.511234 gamma, ±1 vol point vega, next-day theta and ±100 bp
// rate shocks for rho per bp. The bound covers tree and FD roundoff.
struct Reference {
    pv: f64,
    greeks: [f64; 5],
}

const GREEKS: [MetricId; 5] = [
    MetricId::Delta,
    MetricId::Gamma,
    MetricId::Vega,
    MetricId::Theta,
    MetricId::Rho,
];

const EUROPEANS: [(i64, Reference); 4] = [
    (
        3,
        Reference {
            pv: 516.3875446967681,
            greeks: [
                53.80371520922754,
                3.1811627414154158,
                19.609907310095032,
                -2.964468800063865,
                0.11993385146858573,
            ],
        },
    ),
    (
        6,
        Reference {
            pv: 739.8455210437121,
            greeks: [
                55.220422419459695,
                2.2265169064693153,
                27.450208435923077,
                -2.133001140174429,
                0.2358343588390157,
            ],
        },
    ),
    (
        12,
        Reference {
            pv: 1061.6795263355516,
            greeks: [
                57.05545504660565,
                1.5420939090717805,
                38.02423337437268,
                -1.5268810819103726,
                0.45802513758822033,
            ],
        },
    ),
    (
        24,
        Reference {
            pv: 1522.3854308103475,
            greeks: [
                59.30114915763056,
                1.0450224324340451,
                51.53535283236387,
                -1.0729346811220757,
                0.8694699257988906,
            ],
        },
    ),
];
const AMERICAN_24M: Reference = Reference {
    pv: 1522.6601306533485,
    greeks: [
        59.32414931748292,
        1.0467793831539614,
        51.615243266523066,
        -1.0752352940583023,
        0.8596228764183479,
    ],
};

fn bench_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("option_pv");
    for (months, reference) in &EUROPEANS {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}M", months)),
            months,
            |b, months| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let option = create_call_option(*months);
                assert_eq!(option.exercise_style, ExerciseStyle::European);
                assert_eq!(option.default_model(), ModelKey::BlackScholes);
                assert!(option.expiry > as_of);
                support::bench(
                    b,
                    || {
                        option
                            .value(black_box(&market), black_box(as_of))
                            .expect("equity option PV")
                    },
                    |value| {
                        assert_eq!(value.currency(), Currency::USD);
                        assert!((value.amount() - reference.pv).abs() < 1e-8);
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_option_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("option_greeks");
    for (months, reference) in &EUROPEANS[..3] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}M", months)),
            months,
            |b, months| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let option = create_call_option(*months);
                assert_eq!(option.exercise_style, ExerciseStyle::European);
                assert_eq!(option.default_model(), ModelKey::BlackScholes);
                assert!(option.expiry > as_of);
                support::bench(
                    b,
                    || {
                        option
                            .price_with_metrics(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&GREEKS),
                                PricingOptions::default(),
                            )
                            .expect("equity option Greeks")
                    },
                    |result| {
                        assert_eq!(result.value.currency(), Currency::USD);
                        assert!((result.value.amount() - reference.pv).abs() < 1e-8);
                        for (metric, expected) in GREEKS.iter().zip(reference.greeks) {
                            assert!(
                                (result.get_measures()[metric] - expected).abs() < 1e-8,
                                "{metric}"
                            );
                        }
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_greek_menus(c: &mut Criterion) {
    let market = create_market();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut group = c.benchmark_group("option_greek_menus");
    for (style, reference) in [
        (ExerciseStyle::American, &AMERICAN_24M),
        (ExerciseStyle::European, &EUROPEANS[3].1),
    ] {
        let mut option = create_call_option(24);
        option.exercise_style = style;
        let price = |ids: &[MetricId]| {
            option
                .price_with_metrics(&market, as_of, ids, PricingOptions::default())
                .expect("live equity option")
        };
        let bundle = price(&GREEKS);
        assert!((bundle.value.amount() - reference.pv).abs() < 1e-8);
        for (metric, expected) in GREEKS.iter().zip(reference.greeks) {
            assert!(
                (bundle.get_measures()[metric] - expected).abs() < 1e-8,
                "{metric}"
            );
        }
        for (name, ids) in [
            ("pv", &[][..]),
            ("delta", &[MetricId::Delta][..]),
            ("gamma", &[MetricId::Gamma][..]),
            ("vega", &[MetricId::Vega][..]),
            ("rho", &[MetricId::Rho][..]),
            ("theta", &[MetricId::Theta][..]),
            ("delta_theta", &[MetricId::Delta, MetricId::Theta][..]),
            ("theta_delta", &[MetricId::Theta, MetricId::Delta][..]),
            ("bundle", &GREEKS[..]),
        ] {
            group.bench_function(BenchmarkId::new(format!("{style:?}"), name), |b| {
                support::bench(
                    b,
                    || price(black_box(ids)),
                    |result| {
                        assert_eq!(result.value, bundle.value);
                        for id in ids {
                            assert_eq!(result.metric(id.clone()), bundle.metric(id.clone()));
                        }
                    },
                );
            });
        }
    }
    group.finish();
}

fn bench_option_bucketed_vega(c: &mut Criterion) {
    c.bench_function("equity_option_bucketed_vega_4x5", |b| {
        let market = create_market();
        let option = create_call_option(12);
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        assert_eq!(option.exercise_style, ExerciseStyle::European);
        assert_eq!(option.default_model(), ModelKey::BlackScholes);
        assert_eq!(
            market.get_surface("EQUITY-VOL").unwrap().grid_shape(),
            (4, 5)
        );
        support::bench(
            b,
            || {
                option
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&[MetricId::BucketedVega]),
                        PricingOptions::default(),
                    )
                    .expect("equity option bucketed vega")
            },
            |result| {
                assert_eq!(result.value.currency(), Currency::USD);
                // QuantLib Black formula, 360/365 to expiry and USD per vol point
                // from separate ±0.01 shifts at each source node (linear vol).
                assert!((result.value.amount() - EUROPEANS[2].1.pv).abs() < 1e-8);
                assert!(
                    (result.get_measures()[&MetricId::BucketedVega] - 38.023_898_724_167_34).abs()
                        < 1e-8
                );
                let nodes = [
                    ("0.25y", [0.0; 5]),
                    ("0.5y", [0.0, 0.0, 1.041_759_811_002_18, 0.0, 0.0]),
                    ("1y", [0.0, 0.0, 36.982_138_913_165_16, 0.0, 0.0]),
                    ("2y", [0.0; 5]),
                ];
                assert_eq!(
                    result
                        .get_measures()
                        .keys()
                        .filter(|id| id.decode_components(&MetricId::BucketedVega).is_some())
                        .count(),
                    20,
                    "one bucket per source surface node",
                );
                for (expiry, row) in nodes {
                    for (strike, expected) in ["80", "90", "100", "110", "120"].into_iter().zip(row)
                    {
                        let id = MetricId::composite(
                            &MetricId::BucketedVega,
                            &["EQUITY-VOL", expiry, strike],
                        );
                        assert!((result.get_measures()[&id] - expected).abs() < 1e-8, "{id}");
                    }
                }
            },
        );
    });
}

criterion_group!(
    benches,
    bench_option_pv,
    bench_option_greeks,
    bench_greek_menus,
    bench_option_bucketed_vega
);
criterion_main!(benches);
