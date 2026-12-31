//! Liquidity estimator and optimal-execution benchmarks.
//!
//! Estimators read one, five and ten years of daily history. Execution schedules
//! split a five-day order into 20 or 252 buckets.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_models::liquidity::{
    AlmgrenChrissModel, TradeParams, amihud_illiquidity, kyle_volume_proxy, roll_effective_spread,
};
use std::hint::black_box;

const REFERENCE_PRICE: f64 = 100.0;

/// Daily returns and share volumes of a stock with a 2% bid-ask spread.
///
/// Each close falls on the bid or the ask, so the bounce gives successive returns
/// the negative covariance that the Roll estimator needs.
fn trading_history(days: usize) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Pcg64Rng::new(2020, 0);
    let mut previous_side = 0.01;
    (0..days)
        .map(|_| {
            let side = if rng.uniform() < 0.5 { -0.01 } else { 0.01 };
            let value_change = rng.normal(0.0, 0.01).expect("normal draw");
            let log_volume = rng.normal(0.0, 0.4).expect("normal draw");
            let daily_return = value_change + side - previous_side;
            previous_side = side;
            (daily_return, 500_000.0 * f64::exp(log_volume))
        })
        .unzip()
}

fn bench_liquidity_estimators(c: &mut Criterion) {
    let mut group = c.benchmark_group("models_liquidity_estimators");

    for days in [252_usize, 1_260, 2_520] {
        group.throughput(Throughput::Elements(days as u64));

        group.bench_function(BenchmarkId::new("roll_effective_spread", days), |b| {
            let (returns, _) = trading_history(days);
            roll_effective_spread(&returns)
                .expect("valid returns")
                .expect("negative covariance");
            b.iter(|| {
                black_box(roll_effective_spread(black_box(&returns)).expect("bench: roll spread"))
            });
        });

        group.bench_function(BenchmarkId::new("amihud_illiquidity", days), |b| {
            let (returns, share_volumes) = trading_history(days);
            let turnover: Vec<f64> = share_volumes.iter().map(|v| v * REFERENCE_PRICE).collect();
            b.iter(|| {
                black_box(
                    amihud_illiquidity(black_box(&returns), black_box(&turnover))
                        .expect("bench: amihud"),
                )
            });
        });

        group.bench_function(BenchmarkId::new("kyle_lambda", days), |b| {
            let (returns, share_volumes) = trading_history(days);
            b.iter(|| {
                black_box(
                    kyle_volume_proxy(
                        black_box(&returns),
                        black_box(&share_volumes),
                        black_box(REFERENCE_PRICE),
                    )
                    .expect("bench: kyle volume proxy"),
                )
            });
        });
    }

    group.finish();
}

fn bench_almgren_chriss(c: &mut Criterion) {
    let mut group = c.benchmark_group("almgren_chriss_trajectory");

    for &(label, num_buckets) in &[("20_steps", 20_usize), ("252_steps", 252_usize)] {
        group.throughput(Throughput::Elements(num_buckets as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &num_buckets, |b, &n| {
            let params = TradeParams::new(250_000.0, 5.0, 0.02, 100.0).expect("valid trade");
            // Linear temporary impact (delta = 1.0) is required by optimal_trajectory.
            let model = AlmgrenChrissModel::new(1e-7, 2e-6, 1.0).expect("valid AC model");
            let risk_aversion = 1e-6_f64;

            let traj = model
                .optimal_trajectory(&params, n, risk_aversion)
                .expect("valid AC trajectory");
            assert_eq!(traj.quantities().len(), n);
            assert_eq!(traj.remaining().len(), n + 1);

            b.iter(|| {
                black_box(
                    model
                        .optimal_trajectory(
                            black_box(&params),
                            black_box(n),
                            black_box(risk_aversion),
                        )
                        .expect("bench: Almgren-Chriss optimal trajectory"),
                )
            });
        });
    }

    group.finish();
}

criterion_group!(benches, bench_liquidity_estimators, bench_almgren_chriss);
criterion_main!(benches);
