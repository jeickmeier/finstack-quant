//! Accrued-interest queries concentrated in one contractual band of the schedule.

use super::{common, monthly_schedule};
use criterion::{BenchmarkId, Criterion, Throughput};
use finstack_quant_cashflows::accrual::AccrualIndex;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use std::hint::black_box;

pub(super) fn register(c: &mut Criterion) {
    let mut group = c.benchmark_group("ccm_accrued_contractual_band");
    for years in [5i32, 10, 20, 40] {
        let periods = 12 * years;
        group.throughput(Throughput::Elements(periods as u64));
        for (label, first_coupon) in [
            ("early", 0),
            ("middle", periods / 2),
            ("late", 3 * periods / 4),
        ] {
            group.bench_with_input(
                BenchmarkId::new(label, periods),
                &first_coupon,
                |b, &first_coupon| {
                    let base = common::base_date();
                    let schedule = monthly_schedule(base, years);
                    // Four queries on each of `periods / 4` consecutive mid-coupon dates.
                    let dates: Vec<Date> = (0..periods)
                        .map(|i| {
                            base.add_months(first_coupon + i / 4)
                                .expect("valid coupon date")
                                + time::Duration::days(15)
                        })
                        .collect();
                    b.iter(|| {
                        let index = AccrualIndex::build(
                            black_box(&schedule),
                            Currency::USD,
                            black_box(&[]),
                        )
                        .expect("timed accrual index");

                        for &date in &dates {
                            black_box(
                                index
                                    .get_accrued(black_box(date))
                                    .expect("timed query")
                                    .amount(),
                            );
                        }
                    });
                },
            );
        }
    }
    group.finish();
}
