//! Calibration of a three-month forward curve on a fixed discount curve, from the
//! quotes to a rebuilt market. The strips span one, two and three years.

#[path = "support/fra_quotes.rs"]
mod fra_quotes;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/prior.rs"]
mod prior;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use fra_quotes::{forward_step, fra_strip};
use plan::{calibrate, plan};
use prior::discount_curve;
use std::hint::black_box;
use time::macros::date;

fn bench_forward_curve(c: &mut Criterion) {
    const BASE_DATE: Date = date!(2025 - 01 - 02);
    let discount = discount_curve(BASE_DATE);
    let mut group = c.benchmark_group("fwd_curve_fra_strip");
    for n in [4, 8, 12] {
        let step = forward_step(BASE_DATE, InterpStyle::Linear);
        let mut envelope = plan("fwd_curve", [("forward", fra_strip(n), step)]);
        envelope.prior_market = vec![PriorMarketObject::DiscountCurve(discount.clone())];
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter(|| {
                MarketContext::try_from(calibrate(black_box(&envelope)).result.final_market)
                    .expect("calibrated market")
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_forward_curve);
criterion_main!(benches);
