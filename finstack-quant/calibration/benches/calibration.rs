//! Calibration benchmarks (canonical plan-driven API).
//!
//! This benchmark suite focuses on the plan-driven calibration step engine.

#[path = "support/checked_calibration.rs"]
mod checked;
use checked::{checked_calibrate, checked_market};

#[path = "support/ois.rs"]
mod ois;

#[path = "support/fras.rs"]
mod fras;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, DiscountCurveParams, ForwardCurveParams,
    StepParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use rust_decimal::Decimal;
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

fn quote_set_ids(quotes: &[MarketQuote]) -> Vec<QuoteId> {
    quotes
        .iter()
        .map(|quote| QuoteId::new(quote.id()))
        .collect()
}

fn quotes_to_data(quotes: &[MarketQuote]) -> Vec<MarketDatum> {
    quotes.iter().cloned().map(MarketDatum::from).collect()
}

fn bench_discount_and_forward_steps(c: &mut Criterion) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settings = CalibrationConfig::default();

    // Discount curve inputs
    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(base_date + time::Duration::days(30)),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-3M"),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(base_date + time::Duration::days(90)),
            rate: 0.046,
        },
        RateQuote::Swap {
            id: QuoteId::new("SWP-1Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Date(base_date + time::Duration::days(365)),
            rate: 0.047,
            spread_decimal: None,
        },
    ];
    let disc_mq: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let disc_step = StepParams::Discount(DiscountCurveParams {
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        overnight_projection: Some(
            finstack_quant_core::market_data::term_structures::OvernightProjection {
                index_id: "USD-SOFR-OIS".into(),
                projection_curve_id: "USD-OIS".into(),
            },
        ),
        pricing_forward_id: None,
        conventions: Default::default(),
    });

    // Forward curve inputs
    let fwd_quotes: Vec<RateQuote> = vec![
        RateQuote::Fra {
            id: QuoteId::new("FRA-3x6"),
            index: IndexId::new("USD-SOFR-3M"),
            start: Pillar::Date(time::macros::date!(2025 - 04 - 01)),
            end: Pillar::Date(time::macros::date!(2025 - 07 - 01)),
            rate: 0.047,
        },
        RateQuote::Fra {
            id: QuoteId::new("FRA-6x9"),
            index: IndexId::new("USD-SOFR-3M"),
            start: Pillar::Date(time::macros::date!(2025 - 07 - 01)),
            end: Pillar::Date(time::macros::date!(2025 - 10 - 01)),
            rate: 0.048,
        },
    ];
    let fwd_mq: Vec<MarketQuote> = fwd_quotes.iter().cloned().map(MarketQuote::Rates).collect();
    let fwd_step = StepParams::Forward(ForwardCurveParams {
        curve_id: "USD-SOFR-3M-FWD".into(),
        currency: Currency::USD,
        base_date,
        index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
        discount_curve_id: "USD-OIS".into(),
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        conventions: Default::default(),
    });

    let disc_ids = quote_set_ids(&disc_mq);
    let disc_data = quotes_to_data(&disc_mq);
    let fwd_ids = quote_set_ids(&fwd_mq);

    c.bench_function("calibration_discount_step", |b| {
        let prepare = || {
            let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
            quote_sets.insert("disc".to_string(), disc_ids.clone());
            let plan = CalibrationPlan {
                id: "bench_discount".to_string(),
                description: None,
                quote_sets: quote_sets.into_iter().collect(),
                steps: vec![CalibrationStep {
                    id: "disc".to_string(),
                    quote_set: "disc".to_string(),
                    params: disc_step.clone(),
                }],
                settings: settings.clone(),
            };
            CalibrationEnvelope {
                schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
                schema_url: None,
                market_data: disc_data.clone(),
                prior_market: Vec::new(),
                plan,
            }
        };
        let market = checked_market(&prepare());
        ois::check_ois(&market);
        b.iter(|| checked_calibrate(black_box(&prepare())))
    });

    c.bench_function("calibration_discount_then_forward_steps", |b| {
        let mut combined_data = disc_data.clone();
        combined_data.extend(quotes_to_data(&fwd_mq));
        let prepare = || {
            let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
            quote_sets.insert("disc".to_string(), disc_ids.clone());
            quote_sets.insert("fwd".to_string(), fwd_ids.clone());
            let plan = CalibrationPlan {
                id: "bench_disc_fwd".to_string(),
                description: None,
                quote_sets: quote_sets.into_iter().collect(),
                steps: vec![
                    CalibrationStep {
                        id: "disc".to_string(),
                        quote_set: "disc".to_string(),
                        params: disc_step.clone(),
                    },
                    CalibrationStep {
                        id: "fwd".to_string(),
                        quote_set: "fwd".to_string(),
                        params: fwd_step.clone(),
                    },
                ],
                settings: settings.clone(),
            };
            CalibrationEnvelope {
                schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
                schema_url: None,
                market_data: combined_data.clone(),
                prior_market: Vec::new(),
                plan,
            }
        };
        let market = checked_market(&prepare());
        ois::check_ois(&market);
        fras::check_fras(&market);
        b.iter(|| checked_calibrate(black_box(&prepare())))
    });
}

// Same T+2, linear ACT/360 deposit worksheet as the OIS case. The
// 365-day maturity rolls from New Year to Jan 2. Two solver residuals
// cover spot and maturity.
fn check_deposits(market: &MarketContext, id: &str) {
    use time::macros::date;
    let curve = market.get_discount(id).expect("deposit curve");
    for (date, expected) in [
        (date!(2025 - 01 - 31), 0.9962640099626402),
        (date!(2025 - 04 - 01), 0.9887537945712228),
        (date!(2025 - 06 - 30), 0.9775178339302297),
        (date!(2026 - 01 - 02), 0.9548567523575009),
    ] {
        let factor = curve.df_on_date(date).expect("discount factor");
        assert!(
            (factor - expected).abs() < 2e-8,
            "{id} {date}: {factor} vs {expected}"
        );
    }
}

/// The discount target owns its fixed USD 1m residual normalization.
/// Exercise the same deposit strip through the two production solvers.
fn bench_residual_normalization(c: &mut Criterion) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let settings = CalibrationConfig::default();

    // Create discount curve with 4 deposits (small but realistic)
    let make_quotes = || -> Vec<RateQuote> {
        vec![
            RateQuote::Deposit {
                id: QuoteId::new("DEP-1M"),
                index: IndexId::new("USD-SOFR"),
                pillar: Pillar::Date(base_date + time::Duration::days(30)),
                rate: 0.0450,
            },
            RateQuote::Deposit {
                id: QuoteId::new("DEP-3M"),
                index: IndexId::new("USD-SOFR"),
                pillar: Pillar::Date(base_date + time::Duration::days(90)),
                rate: 0.0455,
            },
            RateQuote::Deposit {
                id: QuoteId::new("DEP-6M"),
                index: IndexId::new("USD-SOFR"),
                pillar: Pillar::Date(base_date + time::Duration::days(180)),
                rate: 0.0460,
            },
            RateQuote::Deposit {
                id: QuoteId::new("DEP-1Y"),
                index: IndexId::new("USD-SOFR"),
                pillar: Pillar::Date(base_date + time::Duration::days(365)),
                rate: 0.0465,
            },
        ]
    };

    let disc_mq: Vec<MarketQuote> = make_quotes().into_iter().map(MarketQuote::Rates).collect();

    for (label, method) in [
        ("bootstrap", CalibrationMethod::Bootstrap),
        (
            "global",
            CalibrationMethod::GlobalSolve {
                use_analytical_jacobian: true,
            },
        ),
    ] {
        c.bench_function(&format!("calibration_deposit_residuals/{label}"), |b| {
            let disc_step = StepParams::Discount(DiscountCurveParams {
                curve_id: "USD-OIS".into(),
                currency: Currency::USD,
                base_date,
                method: method.clone(),
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                overnight_projection: None,
                pricing_forward_id: None,
                conventions: Default::default(),
            });
            let disc_ids = quote_set_ids(&disc_mq);
            let disc_data = quotes_to_data(&disc_mq);
            let prepare = || {
                let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
                quote_sets.insert("disc".to_string(), disc_ids.clone());
                let plan = CalibrationPlan {
                    id: format!("deposit_residuals_{label}"),
                    description: None,
                    quote_sets: quote_sets.into_iter().collect(),
                    steps: vec![CalibrationStep {
                        id: "disc".to_string(),
                        quote_set: "disc".to_string(),
                        params: disc_step.clone(),
                    }],
                    settings: settings.clone(),
                };
                CalibrationEnvelope {
                    schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
                    schema_url: None,
                    market_data: disc_data.clone(),
                    prior_market: Vec::new(),
                    plan,
                }
            };
            let market = checked_market(&prepare());
            check_deposits(&market, "USD-OIS");
            b.iter(|| checked_calibrate(black_box(&prepare())))
        });
    }
}

fn load_example(json: &str) -> CalibrationEnvelope {
    CalibrationEnvelope::from_slice_strict(json.as_bytes(), &LoadLimits::default())
        .map(|(envelope, _report)| envelope)
        .expect("benchmark envelope should pass strict loading")
}

fn rate_quote_risk_fixture() -> (MarketContext, Date, Vec<ForwardRateAgreement>) {
    let envelope = load_example(include_str!(
        "../examples/market_bootstrap/02_usd_3m_forward_curve.json"
    ));
    let result = checked_calibrate(&envelope);
    let market =
        MarketContext::try_from(result.result.final_market).expect("market state should rebuild");
    let as_of = Date::from_calendar_date(2026, Month::May, 8).expect("base date");
    let start = as_of + time::Duration::days(90);
    let maturity = as_of + time::Duration::days(180);
    let fras = (0..4)
        .map(|index| {
            ForwardRateAgreement::builder()
                .id(InstrumentId::new(format!("CACHE-BENCH-FRA-{index}")))
                .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .start_date(start)
                .maturity(maturity)
                .fixed_rate(Decimal::try_from(0.047).expect("decimal rate"))
                .day_count(DayCount::Act360)
                .reset_lag_days(2)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .forward_curve_id(CurveId::new("USD-SOFR-3M"))
                .side(PayReceive::Pay)
                .attributes(Default::default())
                .build()
                .expect("benchmark FRA")
        })
        .collect::<Vec<_>>();
    (market, as_of, fras)
}

// Two consecutive 90 day simple cash rates on ACT/360, with their
// independently compounded factors for production short-rate replay.
// The linked projection uses the strip's ACT/365F curve clock.
fn cash_market() -> MarketContext {
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, ForwardCurve, ShortRatePeriod, ShortRateQuotes,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;
    let base = date!(2026 - 05 - 08);
    let start = date!(2026 - 08 - 06);
    let end = date!(2026 - 11 - 04);
    let discount = DiscountCurve::from_dates(
        "USD-OIS",
        base,
        &[(start, 0.987776268675145), (end, 0.9755814999260692)],
        DayCount::Act365F,
        InterpStyle::PiecewiseQuadraticForward,
        ExtrapolationPolicy::Error,
        None,
    )
    .expect("cash strip");
    let forward = ForwardCurve::from_discount_curve(
        "USD-SOFR-3M",
        &discount,
        Some(finstack_quant_core::dates::Tenor::quarterly()),
    )
    .to_builder_with_id("USD-SOFR-3M")
    .short_rate_quotes(ShortRateQuotes {
        currency: Currency::USD,
        discount_curve_id: "USD-OIS".into(),
        basis: None,
        periods: vec![
            ShortRatePeriod {
                start: base,
                end: start,
                rate: 0.0495,
            },
            ShortRatePeriod {
                start,
                end,
                rate: 0.05,
            },
        ],
    })
    .build()
    .expect("dated cash quotes");
    MarketContext::new()
        .insert(discount)
        .expect("discount")
        .insert(forward)
        .expect("projection")
}

// Independent ACT/360 worksheet for the Aug 6 to Nov 4 FRA. The example
// projects on PCHIP factors chained from the May 12, Aug 12 and Nov 12
// resets, with log-linear discounting at upfront settlement. Parallel
// +/-1 bp zero shifts use ACT/360 projection and ACT/365F discount clocks.
// The cash strip reprices both simple quotes +/-1 bp, reporting the gain
// on a decline. This exercises actual replay on each provider configuration.
// The 1e-8 per-unit solver budget corresponds to USD 0.10 on USD 10m.
fn check_fra_risk(
    results: &[finstack_quant_valuations_core::results::ValuationResult],
    expected_pv: f64,
    expected_dv01: f64,
) {
    assert_eq!(results.len(), 4);
    for result in results {
        assert_eq!(result.value.currency(), Currency::USD);
        let pv = result.value.amount();
        let dv01 = result.get_measures()[&MetricId::Dv01];
        assert!((pv - expected_pv).abs() < 0.10, "FRA PV {pv}");
        assert!((dv01 - expected_dv01).abs() < 0.10, "FRA DV01 {dv01}");
    }
}

fn bench_rate_quote_risk_cache(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_quote_risk_portfolio");
    group.sample_size(10);
    let (market, as_of, fras) = rate_quote_risk_fixture();
    for (label, market, pv, dv01) in [
        ("direct", market, 7158.554404900133, 246.43318776417846),
        (
            "replay",
            cash_market(),
            7316.861249445525,
            -243.53402663890938,
        ),
    ] {
        group.bench_function(format!("{label}/4_fras_uncached"), |b| {
            let price = || {
                fras.iter()
                    .map(|fra| {
                        fra.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::Dv01]),
                            PricingOptions::default().with_recalibration_provider(Arc::new(
                                CachedRecalibrationProvider::default(),
                            )),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .expect("uncached FRA DV01 should price")
            };
            check_fra_risk(&price(), pv, dv01);
            b.iter(price)
        });
        group.bench_function(format!("{label}/4_fras_batch_cached"), |b| {
            let setup = || {
                PricingOptions::default()
                    .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))
            };
            let price = |options: PricingOptions| {
                fras.iter()
                    .map(|fra| {
                        fra.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::Dv01]),
                            options.clone(),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .expect("cached FRA DV01 should price")
            };
            check_fra_risk(&price(setup()), pv, dv01);
            b.iter_batched(setup, price, BatchSize::SmallInput)
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_discount_and_forward_steps,
    bench_residual_normalization,
    bench_rate_quote_risk_cache
);
criterion_main!(benches);
