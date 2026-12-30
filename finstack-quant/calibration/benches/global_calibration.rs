//! Global calibration solver benchmarks.
//!
//! Benchmarks the `CalibrationMethod::GlobalSolve` pathway
//! that is absent from the existing `calibration.rs` (which only exercises
//! sequential bootstrap plans).
//!
//! Covers:
//! - Discount curve LM fit to 16 quotes with both Jacobians
//! - Hazard curve LM fit to six tenors after an eight-quote discount solve
//! - Bootstrap vs. GlobalSolve head-to-head at equal quote counts

#![allow(clippy::unwrap_used)]

#[path = "support/checked_calibration.rs"]
mod checked;
use checked::{checked_calibrate, checked_market};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, DiscountCurveParams, HazardCurveParams,
    StepParams,
};
use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::term_structures::Seniority;
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::hint::black_box;
use time::{Month, macros::date};

fn quote_set_ids(quotes: &[MarketQuote]) -> Vec<QuoteId> {
    quotes
        .iter()
        .map(|quote| QuoteId::new(quote.id()))
        .collect()
}

fn quotes_to_data(quotes: &[MarketQuote]) -> Vec<MarketDatum> {
    quotes.iter().cloned().map(MarketDatum::from).collect()
}

// Helpers — rate quote builders

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 2).unwrap()
}

/// Build n deposit + swap quotes covering the short end then 1Y..30Y IRS.
///
/// Quote count layout (n=8/16/22):
///   n=8  → 2 deposits + 6 swaps (1Y..6Y)
///   n=16 → 4 deposits + 12 swaps (1Y..10Y, 12Y, 15Y)
///   n=22 → 4 deposits + 18 swaps (1Y..10Y, 12Y, 15Y, 20Y, 25Y, 30Y, 35Y, 40Y, 50Y)
fn make_discount_quotes(n: usize) -> Vec<MarketQuote> {
    let base = base_date();
    let mut quotes: Vec<MarketQuote> = Vec::with_capacity(n);

    // Short end deposits (always included)
    let dep_pillars: &[(i64, f64)] = &[(30, 0.0450), (90, 0.0455), (180, 0.0460), (270, 0.0462)];
    let dep_count = if n <= 8 { 2 } else { 4 };
    for &(days, rate) in dep_pillars.iter().take(dep_count) {
        quotes.push(MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new(format!("DEP-{days}D")),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(base + time::Duration::days(days)),
            rate,
        }));
    }

    // Swap quotes
    let swap_tenors: &[(u32, f64)] = &[
        (1, 0.0475),
        (2, 0.0485),
        (3, 0.0490),
        (4, 0.0492),
        (5, 0.0493),
        (6, 0.0494),
        (7, 0.0495),
        (8, 0.0495),
        (9, 0.0496),
        (10, 0.0496),
        (12, 0.0497),
        (15, 0.0498),
        (20, 0.0499),
        (25, 0.0499),
        (30, 0.0500),
        (35, 0.0500),
        (40, 0.0500),
        (50, 0.0500),
    ];
    let swap_count = n - dep_count;
    for &(years, rate) in swap_tenors.iter().take(swap_count) {
        quotes.push(MarketQuote::Rates(RateQuote::Swap {
            id: QuoteId::new(format!("OIS-{years}Y")),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::parse(&format!("{years}Y")).unwrap()),
            rate,
            spread_decimal: None,
        }));
    }

    quotes
}

/// Build m CDS par-spread quotes (3 or 6 tenors).
fn make_cds_quotes(m: usize) -> Vec<MarketQuote> {
    let currency = Currency::USD;
    let pillars: &[(i32, f64)] = &[
        (1, 80.0),
        (3, 120.0),
        (5, 150.0),
        (7, 170.0),
        (10, 190.0),
        (15, 210.0),
    ];
    pillars
        .iter()
        .take(m)
        .map(|&(years, spread_bp)| {
            let maturity = Date::from_calendar_date(2025 + years, Month::March, 20).unwrap();
            MarketQuote::Cds(CdsQuote::CdsParSpread {
                id: QuoteId::new(format!("CDS-{years}Y")),
                entity: "BENCH-ENTITY".to_string(),
                pillar: Pillar::Date(maturity),
                spread_bp,
                recovery_rate: 0.40,
                convention: CdsConventionKey {
                    currency,
                    doc_clause: CdsDocClause::IsdaNa,
                },
            })
        })
        .collect()
}

// Envelope builders

fn discount_envelope(
    quotes: Vec<MarketQuote>,
    method: CalibrationMethod,
    curve_suffix: &str,
) -> CalibrationEnvelope {
    let base = base_date();
    let market_data = quotes_to_data(&quotes);
    let ids = quote_set_ids(&quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("disc".to_string(), ids);

    let curve_id = CurveId::from(format!("USD-OIS-{curve_suffix}"));
    CalibrationEnvelope {
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        schema_url: None,
        market_data,
        prior_market: Vec::new(),
        plan: CalibrationPlan {
            id: format!("global_disc_{curve_suffix}"),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: curve_id.clone(),
                    currency: Currency::USD,
                    base_date: base,
                    method,
                    interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: Some(
                        finstack_quant_core::market_data::term_structures::OvernightProjection {
                            index_id: "USD-OIS".into(),
                            projection_curve_id: curve_id,
                        },
                    ),
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            }],
        },
    }
}

fn hazard_envelope(
    disc_quotes: Vec<MarketQuote>,
    cds_quotes: Vec<MarketQuote>,
    method: CalibrationMethod,
    suffix: &str,
) -> CalibrationEnvelope {
    let base = base_date();
    let currency = Currency::USD;
    let mut market_data = quotes_to_data(&disc_quotes);
    market_data.extend(quotes_to_data(&cds_quotes));
    let disc_ids = quote_set_ids(&disc_quotes);
    let cds_ids = quote_set_ids(&cds_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("disc".to_string(), disc_ids);
    quote_sets.insert("cds".to_string(), cds_ids);

    let disc_curve = CurveId::from(format!("USD-OIS-{suffix}"));
    let haz_curve = CurveId::from(format!("BENCH-ENTITY-HZD-{suffix}"));

    CalibrationEnvelope {
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        schema_url: None,
        market_data,
        prior_market: Vec::new(),
        plan: CalibrationPlan {
            id: format!("global_hazard_{suffix}"),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig::default(),
            steps: vec![
                CalibrationStep {
                    id: "disc".to_string(),
                    quote_set: "disc".to_string(),
                    params: StepParams::Discount(DiscountCurveParams {
                        curve_id: disc_curve.clone(),
                        currency,
                        base_date: base,
                        method: CalibrationMethod::Bootstrap,
                        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                        extrapolation: ExtrapolationPolicy::Extend,
                        overnight_projection: Some(finstack_quant_core::market_data::term_structures::OvernightProjection { index_id: "USD-OIS".into(), projection_curve_id: disc_curve.clone() }),
                        pricing_forward_id: None,
                        conventions: Default::default(),
                    }),
                },
                CalibrationStep {
                    id: "hzd".to_string(),
                    quote_set: "cds".to_string(),
                    params: StepParams::Hazard(HazardCurveParams {
                        curve_id: haz_curve,
                        entity: "BENCH-ENTITY".to_string(),
                        seniority: Seniority::Senior,
                        currency,
                        base_date: base,
                        discount_curve_id: disc_curve,
                        recovery_rate: 0.40,
                        notional: 1.0,
                        method,

                        doc_clause: None,
                        cds_valuation_convention: None,
                    }),
                },
            ],
        },
    }
}

// QuantLib 1.43 US SOFR calendar and an independent annual OIS par
// worksheet with ACT/360 deposits from Jan 6 spot, linear discount factors
// and a two-business-day payment lag. Check at the actual payment pillars.
// A one-day roll difference costs roughly 1.3e-4 at these rates.
fn check_discount(envelope: &CalibrationEnvelope, id: &str) {
    let market = checked_market(envelope);
    let curve = market.get_discount(id).expect("discount");
    for (date, expected) in [
        (date!(2025 - 02 - 03), 0.996015936255),
        (date!(2025 - 04 - 02), 0.988754776915),
        (date!(2025 - 07 - 01), 0.977518682983),
        (date!(2025 - 09 - 29), 0.966508609789),
        (date!(2026 - 01 - 08), 0.953316717583),
        (date!(2027 - 01 - 08), 0.907713405155),
        (date!(2028 - 01 - 10), 0.863610121039),
        (date!(2029 - 01 - 10), 0.821960009741),
        (date!(2030 - 01 - 09), 0.782589771486),
        (date!(2031 - 01 - 08), 0.744940426340),
        (date!(2032 - 01 - 08), 0.708849364410),
        (date!(2033 - 01 - 10), 0.674702865832),
        (date!(2034 - 01 - 10), 0.641765679129),
        (date!(2035 - 01 - 10), 0.611052311886),
        (date!(2037 - 01 - 08), 0.553136696094),
        (date!(2040 - 01 - 10), 0.476076244221),
    ] {
        let factor = curve.df_on_date(date).expect("discount factor");
        assert!(
            (factor - expected).abs() < 1e-5,
            "{id} {date}: {factor} vs {expected}"
        );
    }
}

// Independent quarterly clean CDS fit. Use US settlement dates,
// daily midpoint default integration, ACT/360 coupons and 40% recovery.
// The eight-quote OIS strip ends at six years. Allow 0.5 bp in survival
// for calendar and long-end extrapolation differences.
fn check_hazard(envelope: &CalibrationEnvelope, discount_id: &str, hazard_id: &str) {
    let market = checked_market(envelope);
    let curve = market.get_discount(discount_id).expect("discount");
    for (date, expected) in [
        (date!(2025 - 02 - 03), 0.996015936255),
        (date!(2025 - 04 - 02), 0.988754776915),
        (date!(2026 - 01 - 08), 0.953316717583),
        (date!(2027 - 01 - 08), 0.907713405155),
        (date!(2028 - 01 - 10), 0.863610121039),
        (date!(2029 - 01 - 10), 0.821960009741),
        (date!(2030 - 01 - 09), 0.782589771486),
        (date!(2031 - 01 - 08), 0.744940426340),
    ] {
        let factor = curve.df_on_date(date).expect("discount factor");
        assert!(
            (factor - expected).abs() < 1e-5,
            "{discount_id} {date}: {factor} vs {expected}"
        );
    }
    let hazard = market.get_hazard(hazard_id).expect("hazard");
    for (date, expected) in [
        (date!(2026 - 03 - 20), 0.983861484625),
        (date!(2028 - 03 - 20), 0.936401704946),
        (date!(2030 - 03 - 20), 0.872938523637),
        (date!(2032 - 03 - 20), 0.805110833023),
        (date!(2035 - 03 - 20), 0.703837041851),
        (date!(2040 - 03 - 20), 0.546587390124),
    ] {
        let prob = hazard.sp_on_date(date).expect("survival");
        assert!(
            (prob - expected).abs() < 5e-5,
            "{hazard_id} {date}: {prob} vs {expected}"
        );
    }
}

// Benchmark: GlobalSolve discount curve — representative quote count

fn bench_global_discount_quote_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_discount_curve");

    let n = 16;
    let quotes = make_discount_quotes(n);
    let env = discount_envelope(
        quotes,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
        &format!("{n}q"),
    );
    check_discount(&env, "USD-OIS-16q");
    group.bench_with_input(BenchmarkId::new("numeric_jac", n), &n, |b, _| {
        b.iter(|| checked_calibrate(black_box(&env)));
    });

    group.finish();
}

// Benchmark: Analytical vs. numerical Jacobian (fixed 16 quotes)

fn bench_global_discount_jacobian(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_discount_jacobian");
    let quotes = make_discount_quotes(16);

    let env_numeric = discount_envelope(
        quotes.clone(),
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
        "jac_numeric",
    );
    let env_analytic = discount_envelope(
        quotes,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: true,
        },
        "jac_analytic",
    );

    check_discount(&env_numeric, "USD-OIS-jac_numeric");
    check_discount(&env_analytic, "USD-OIS-jac_analytic");
    group.bench_function("numeric_jac_16q", |b| {
        b.iter(|| checked_calibrate(black_box(&env_numeric)));
    });
    group.bench_function("analytical_jac_16q", |b| {
        b.iter(|| checked_calibrate(black_box(&env_analytic)));
    });

    group.finish();
}

// Benchmark: Bootstrap vs. GlobalSolve head-to-head (16 quotes)

fn bench_global_vs_bootstrap(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_vs_bootstrap");

    let n = 16;
    let quotes = make_discount_quotes(n);

    let env_bootstrap = discount_envelope(
        quotes.clone(),
        CalibrationMethod::Bootstrap,
        &format!("bs_{n}q"),
    );
    let env_global = discount_envelope(
        quotes,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: true,
        },
        &format!("gs_{n}q"),
    );

    check_discount(&env_bootstrap, "USD-OIS-bs_16q");
    check_discount(&env_global, "USD-OIS-gs_16q");
    group.bench_with_input(BenchmarkId::new("bootstrap", n), &n, |b, _| {
        b.iter(|| checked_calibrate(black_box(&env_bootstrap)));
    });
    group.bench_with_input(BenchmarkId::new("global_solve", n), &n, |b, _| {
        b.iter(|| checked_calibrate(black_box(&env_global)));
    });

    group.finish();
}

// Benchmark: Hazard curve GlobalSolve — representative tenor count

fn bench_global_hazard_tenor_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_hazard_curve");
    let disc_quotes = make_discount_quotes(8);

    let m = 6;
    let cds_quotes = make_cds_quotes(m);
    let env = hazard_envelope(
        disc_quotes.clone(),
        cds_quotes,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: true,
        },
        &format!("{m}t"),
    );
    check_hazard(&env, "USD-OIS-6t", "BENCH-ENTITY-HZD-6t");
    group.bench_with_input(BenchmarkId::new("global_solve", m), &m, |b, _| {
        b.iter(|| checked_calibrate(black_box(&env)));
    });

    let cds_quotes = make_cds_quotes(m);
    let env = hazard_envelope(
        disc_quotes,
        cds_quotes,
        CalibrationMethod::Bootstrap,
        &format!("bs_{m}t"),
    );
    check_hazard(&env, "USD-OIS-bs_6t", "BENCH-ENTITY-HZD-bs_6t");
    group.bench_with_input(BenchmarkId::new("bootstrap", m), &m, |b, _| {
        b.iter(|| checked_calibrate(black_box(&env)));
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_global_discount_quote_count,
    bench_global_discount_jacobian,
    bench_global_vs_bootstrap,
    bench_global_hazard_tenor_count,
);
criterion_main!(benches);
