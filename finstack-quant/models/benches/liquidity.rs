//! Liquidity estimator and optimal-execution benchmarks.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::liquidity::{
    AlmgrenChrissModel, TradeParams, amihud_illiquidity, kyle_volume_proxy, roll_effective_spread,
};
use std::hint::black_box;

fn bench_liquidity_estimators(c: &mut Criterion) {
    let mut group = c.benchmark_group("models_liquidity_estimators");
    group.throughput(Throughput::Elements(16_384));

    group.bench_function("roll_effective_spread_16384", |b| {
        let returns: Vec<f64> = (0..16_384)
            .map(|index| if index % 2 == 0 { 0.01 } else { -0.01 })
            .collect();
        let spread = roll_effective_spread(&returns)
            .expect("valid bid-ask bounce fixture")
            .expect("negative covariance");
        let repeat = roll_effective_spread(&returns)
            .expect("valid bid-ask bounce repeat")
            .expect("negative covariance");
        // Even alternating +/- 1% returns have zero mean and covariance -0.01².
        assert!(spread.is_finite() && (spread - 0.02).abs() <= 1e-12);
        assert_eq!(spread.to_bits(), repeat.to_bits());
        b.iter(|| {
            black_box(roll_effective_spread(black_box(&returns)).expect("bench: roll spread"))
        });
    });

    group.bench_function("amihud_illiquidity_16384", |b| {
        let returns: Vec<f64> = (0..16_384)
            .map(|index| if index % 2 == 0 { 0.01 } else { -0.01 })
            .collect();
        let volumes: Vec<f64> = (0..16_384)
            .map(|index| 1_000_000.0 + index as f64)
            .collect();
        // 56-digit Decimal mean over the complete dollar-volume grid.
        let expected = 9.918_968_851_314_001e-9;
        let illiquidity = amihud_illiquidity(&returns, &volumes)
            .expect("valid Amihud fixture")
            .expect("nonempty observations");
        let repeat = amihud_illiquidity(&returns, &volumes)
            .expect("valid Amihud repeat")
            .expect("nonempty observations");
        assert!(illiquidity.is_finite() && illiquidity > 0.0);
        assert!((illiquidity - expected).abs() <= expected * 1e-12);
        assert_eq!(illiquidity.to_bits(), repeat.to_bits());
        b.iter(|| {
            black_box(
                amihud_illiquidity(black_box(&returns), black_box(&volumes))
                    .expect("bench: amihud"),
            )
        });
    });

    group.bench_function("kyle_lambda_16384", |b| {
        let returns: Vec<f64> = (0..16_384)
            .map(|index| if index % 2 == 0 { 0.01 } else { -0.01 })
            .collect();
        let share_volumes: Vec<f64> = (0..16_384).map(|index| 10_000.0 + index as f64).collect();
        let reference_price = 100.0_f64;
        // Decimal mean in dollars per share over the 16,384 observations.
        let expected = 5.921_653_580_673_205_5e-5;
        let lambda = kyle_volume_proxy(&returns, &share_volumes, reference_price)
            .expect("valid Kyle volume proxy fixture")
            .expect("nonempty observations");
        let repeat = kyle_volume_proxy(&returns, &share_volumes, reference_price)
            .expect("valid Kyle repeat")
            .expect("nonempty observations");
        assert!(lambda.is_finite() && lambda > 0.0);
        assert!((lambda - expected).abs() <= expected * 1e-12);
        assert_eq!(lambda.to_bits(), repeat.to_bits());
        b.iter(|| {
            black_box(
                kyle_volume_proxy(
                    black_box(&returns),
                    black_box(&share_volumes),
                    black_box(reference_price),
                )
                .expect("bench: kyle volume proxy"),
            )
        });
    });

    group.finish();
}

// Prepared offline using the continuous Almgren-Chriss sinh inventory,
// sampled at all bucket endpoints. Costs use linear temporary impact and
// exact piecewise-linear inventory variance in 56-digit Decimal arithmetic.
#[derive(serde::Deserialize)]
struct Execution {
    quantities: Vec<f64>,
    remaining: Vec<f64>,
    cost: f64,
    variance: f64,
    uniform: f64,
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
            let repeat = model
                .optimal_trajectory(&params, n, risk_aversion)
                .expect("valid AC trajectory repeat");
            assert_eq!(traj.quantities().len(), n);
            assert_eq!(traj.remaining().len(), n + 1);
            assert_eq!(traj.remaining()[0], 250_000.0);
            assert!(traj.remaining()[n].abs() < 1e-9);
            let cases: std::collections::BTreeMap<String, Execution> =
                serde_json::from_str(include_str!("support/execution.json"))
                    .expect("execution references");
            let reference = &cases[&n.to_string()];
            assert_eq!(reference.quantities.len(), n);
            assert_eq!(reference.remaining.len(), n + 1);
            // A nanoshare accommodates binary64 subtraction of nearby holdings.
            for (actual, target) in traj.quantities().iter().zip(&reference.quantities) {
                assert!((actual - target).abs() < 1e-9);
            }
            for (actual, target) in traj.remaining().iter().zip(&reference.remaining) {
                assert!((actual - target).abs() < 1e-9);
            }
            assert!((traj.expected_cost() - reference.cost).abs() < 1e-12 * reference.cost);
            assert!((traj.cost_variance() - reference.variance).abs() < 1e-12 * reference.variance);
            assert!(
                traj.quantities()[0] > traj.quantities()[n - 1],
                "risk-averse schedule must front-load execution"
            );
            assert!(traj.expected_cost().is_finite() && traj.expected_cost() > 0.0);
            assert!(traj.cost_variance().is_finite() && traj.cost_variance() > 0.0);
            assert_eq!(
                traj.expected_cost().to_bits(),
                repeat.expected_cost().to_bits()
            );
            assert_eq!(
                traj.cost_variance().to_bits(),
                repeat.cost_variance().to_bits()
            );
            assert!(
                traj.quantities()
                    .iter()
                    .map(|q| q.to_bits())
                    .eq(repeat.quantities().iter().map(|q| q.to_bits()))
            );
            let twap = model
                .optimal_trajectory(&params, n, 0.0)
                .expect("valid TWAP trajectory");
            let expected_slice = reference.uniform;
            assert!(
                twap.quantities()
                    .iter()
                    .all(|&q| (q - expected_slice).abs() < 1e-9),
                "zero risk aversion must reproduce uniform TWAP schedule"
            );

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
