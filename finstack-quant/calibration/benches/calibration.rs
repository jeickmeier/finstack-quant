//! Multi-step calibration plans, and rate risk that replays a calibration.
//!
//! The two-step plans run on 8, 16 and 22 discount quotes; `df_bootstrap` times the
//! discount step alone. The deposit strip compares the two solvers, and the forward
//! rate agreements compare a shared recalibration cache with a new one per trade.

#[path = "support/discount.rs"]
mod discount;
#[path = "support/fra_quotes.rs"]
mod fra_quotes;
#[path = "support/ois_quotes.rs"]
mod ois_quotes;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/usd_strip.rs"]
mod usd_strip;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use discount::discount_step;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{DiscountCurveParams, StepParams};
use finstack_quant_calibration::quotes::{MarketQuote, Pillar, QuoteId, RateQuote};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, ShortRatePeriod, ShortRateQuotes,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, IndexId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use fra_quotes::{forward_step, fra_quote, fra_strip};
use ois_quotes::{BASE_DATE, discount_quotes};
use plan::{calibrate, plan};
use rust_decimal::Decimal;
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;
use usd_strip::{AS_OF, rate_quotes};

fn ois_step() -> StepParams {
    discount_step(
        "USD-OIS",
        "USD-OIS",
        BASE_DATE,
        CalibrationMethod::Bootstrap,
        InterpStyle::Linear,
    )
}

fn bench_discount_then_forward_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("calibration_discount_then_forward_steps");
    for (swaps, fras) in [(8, 4), (16, 8), (22, 12)] {
        let forward = forward_step(BASE_DATE, InterpStyle::Linear);
        let envelope = plan(
            "discount_then_forward",
            [
                ("discount", discount_quotes(swaps), ois_step()),
                ("forward", fra_strip(fras), forward),
            ],
        );
        group.bench_function(format!("{swaps}_{fras}"), |b| {
            b.iter(|| calibrate(black_box(&envelope)))
        });
    }
    group.finish();
}

/// The same four deposits through the bootstrap and the global solve.
fn bench_deposit_residuals(c: &mut Criterion) {
    let base_date = date!(2025 - 01 - 01);
    for (label, method) in [
        ("bootstrap", CalibrationMethod::Bootstrap),
        (
            "global",
            CalibrationMethod::GlobalSolve {
                use_analytical_jacobian: true,
            },
        ),
    ] {
        let deposits = [(30, 0.0450), (90, 0.0455), (180, 0.0460), (365, 0.0465)]
            .map(|(days, rate)| {
                MarketQuote::Rates(RateQuote::Deposit {
                    id: QuoteId::new(format!("DEP-{days}D")),
                    index: IndexId::new("USD-SOFR"),
                    pillar: Pillar::Date(base_date + time::Duration::days(days)),
                    rate,
                })
            })
            .to_vec();
        let step = StepParams::Discount(DiscountCurveParams {
            curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            method,
            interpolation: InterpStyle::Linear,
            extrapolation: ExtrapolationPolicy::Extend,
            overnight_projection: None,
            pricing_forward_id: None,
            conventions: Default::default(),
        });
        let envelope = plan("deposit_residuals", [("discount", deposits, step)]);
        c.bench_function(&format!("calibration_deposit_residuals/{label}"), |b| {
            // Each call takes its own copy of the plan and quotes.
            b.iter(|| calibrate(black_box(&envelope.clone())))
        });
    }
}

/// Discount and three-month curves calibrated from cash, swaps and five contracts.
fn calibrated_market() -> MarketContext {
    let discount = discount_step(
        "USD-OIS",
        "USD-SOFR-OIS",
        AS_OF,
        CalibrationMethod::Bootstrap,
        InterpStyle::LogLinear,
    );
    let contracts = [
        (date!(2026 - 05 - 12), date!(2026 - 08 - 12), 0.0495),
        (date!(2026 - 08 - 12), date!(2026 - 11 - 12), 0.05),
        (date!(2026 - 11 - 12), date!(2027 - 02 - 12), 0.051),
        (date!(2027 - 02 - 12), date!(2027 - 05 - 12), 0.0515),
        (date!(2027 - 05 - 12), date!(2027 - 08 - 12), 0.052),
    ]
    .map(|(start, end, rate)| fra_quote(Pillar::Date(start), Pillar::Date(end), rate))
    .to_vec();
    let forward = forward_step(AS_OF, InterpStyle::CubicHermite);
    let envelope = plan(
        "usd_curves",
        [
            ("discount", rate_quotes(), discount),
            ("forward", contracts, forward),
        ],
    );
    MarketContext::try_from(calibrate(&envelope).result.final_market).expect("calibrated market")
}

/// Curves that hold two 90-day cash rates, so that rate risk replays the quotes.
fn cash_market() -> MarketContext {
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
    let forward =
        ForwardCurve::from_discount_curve("USD-SOFR-3M", &discount, Some(Tenor::quarterly()))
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

fn fras() -> Vec<ForwardRateAgreement> {
    (0..4)
        .map(|index| {
            ForwardRateAgreement::builder()
                .id(InstrumentId::new(format!("CACHE-BENCH-FRA-{index}")))
                .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .start_date(AS_OF + time::Duration::days(90))
                .maturity(AS_OF + time::Duration::days(180))
                .fixed_rate(Decimal::new(47, 3))
                .day_count(DayCount::Act360)
                .reset_lag_days(2)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .forward_curve_id(CurveId::new("USD-SOFR-3M"))
                .side(PayReceive::Pay)
                .attributes(Default::default())
                .build()
                .expect("benchmark FRA")
        })
        .collect()
}

fn bench_rate_quote_risk_cache(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_quote_risk_portfolio");
    group.sample_size(10);
    let as_of: Date = AS_OF;
    let fras = fras();
    for (label, market) in [("direct", calibrated_market()), ("replay", cash_market())] {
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
            b.iter_batched(setup, price, BatchSize::SmallInput)
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_discount_then_forward_steps,
    bench_deposit_residuals,
    bench_rate_quote_risk_cache
);
criterion_main!(benches);
