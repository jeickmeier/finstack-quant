//! Df bootstrap benchmarks for valuations.

#[path = "support/ois.rs"]
mod ois;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{DiscountCurveParams, StepParams};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::IndexId;
#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/support/calibration.rs"]
mod calibration_support;
use calibration_support::execute_step;
use std::hint::black_box;
use time::Month;

fn bench_df_bootstrap(c: &mut Criterion) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let quotes = [
        RateQuote::Deposit {
            id: QuoteId::new("DEP-30D"),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(base_date + time::Duration::days(30)),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-90D"),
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
        RateQuote::Swap {
            id: QuoteId::new("SWP-2Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Date(base_date + time::Duration::days(730)),
            rate: 0.048,
            spread_decimal: None,
        },
    ];
    let ctx = MarketContext::new();
    let settings = CalibrationConfig::default();
    let params = DiscountCurveParams {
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
    };
    let step = StepParams::Discount(params);
    let market_quotes: Vec<MarketQuote> = quotes.iter().cloned().map(MarketQuote::Rates).collect();

    let (market, report) =
        execute_step(&step, &market_quotes, &ctx, &settings).expect("calibration");
    assert!(report.success);
    ois::check_ois(&market);
    // Annual ACT/360 OIS with two-business-day payment lag. Solve par
    // for the Jan 6 payment factor with 364 and 367 day accruals.
    let tail = market
        .get_discount("USD-OIS")
        .expect("discount")
        .df_on_date(time::macros::date!(2027 - 01 - 06))
        .expect("2Y payment");
    assert!(
        (tail - 0.9087054148113847).abs() < 3e-8,
        "2Y OIS factor {tail}"
    );
    c.bench_function("df_bootstrap_small", |b| {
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

criterion_group!(benches, bench_df_bootstrap);
criterion_main!(benches);
