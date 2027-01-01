//! Sequential bootstrap of a USD overnight discount curve, from the quotes to a
//! rebuilt market, for three strip lengths.

#[path = "support/discount.rs"]
mod discount;
#[path = "support/ois_quotes.rs"]
mod ois_quotes;
#[path = "support/plan.rs"]
mod plan;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use discount::discount_step;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use ois_quotes::{BASE_DATE, discount_quotes};
use plan::{calibrate, plan};
use std::hint::black_box;

fn bench_df_bootstrap(c: &mut Criterion) {
    let mut group = c.benchmark_group("df_bootstrap");
    for n in [8, 16, 22] {
        let step = discount_step(
            "USD-OIS",
            "USD-OIS",
            BASE_DATE,
            CalibrationMethod::Bootstrap,
            InterpStyle::Linear,
        );
        let envelope = plan("df_bootstrap", [("discount", discount_quotes(n), step)]);
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter(|| {
                MarketContext::try_from(calibrate(black_box(&envelope)).result.final_market)
                    .expect("calibrated market")
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_df_bootstrap);
criterion_main!(benches);
