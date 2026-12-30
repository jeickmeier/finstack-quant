//! Fwd curve benchmarks for valuations.

#[path = "support/fras.rs"]
mod fras;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::schema::{ForwardCurveParams, StepParams};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::IndexId;
#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/support/calibration.rs"]
mod calibration_support;
use calibration_support::execute_step;
use std::hint::black_box;
use time::Month;

fn bench_forward_curve(c: &mut Criterion) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let quotes = [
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
    let settings = CalibrationConfig::default();
    let params = ForwardCurveParams {
        curve_id: "USD-SOFR-3M-FWD".into(),
        currency: Currency::USD,
        base_date,
        index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
        discount_curve_id: "USD-OIS".into(),
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        conventions: Default::default(),
    };
    let step = StepParams::Forward(params);
    let market_quotes: Vec<MarketQuote> = quotes.iter().cloned().map(MarketQuote::Rates).collect();
    let (market, report) =
        execute_step(&step, &market_quotes, &ctx, &settings).expect("calibration");
    assert!(report.success);
    fras::check_fras(&market);
    c.bench_function("fwd_curve_fra_strip", |b| {
        b.iter(|| {
            execute_step(
                black_box(&step),
                black_box(&market_quotes),
                black_box(&ctx),
                black_box(&settings),
            )
            .unwrap()
        })
    });
}

criterion_group!(benches, bench_forward_curve);
criterion_main!(benches);
