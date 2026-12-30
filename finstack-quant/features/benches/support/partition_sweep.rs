//! Cross-sections of different widths and counts, and partitions that leave
//! the ordinary path.

use super::fixtures::{FeaturePanel, feature_panel};
use criterion::{BenchmarkId, Criterion, Throughput};
use finstack_quant_features::{CrossSectionalOp, risk_scaled_weights, transform_cross_sectional};
use std::hint::black_box;

pub(super) fn scaling_partition_sweep(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_partition");
    for (width, count) in [
        // One year of ten sectors, for universes of 100, 500 and 2,000 names.
        (10, 2520),
        (50, 2520),
        (200, 2520),
        // One, five and ten years of a 100-name universe.
        (100, 252),
        (100, 1260),
        (100, 2520),
    ] {
        let FeaturePanel {
            values,
            time_key,
            volatility,
            n_rows,
            ..
        } = feature_panel(width, count, 0, 61);
        let label = format!("{width}x{count}");
        group.throughput(Throughput::Elements(n_rows as u64));
        for (name, op) in [
            ("rank", CrossSectionalOp::Rank),
            ("robust", CrossSectionalOp::RobustZscore),
            ("weight", CrossSectionalOp::LongShortWeights),
        ] {
            let run = || transform_cross_sectional(&values, &time_key, op, None, None).unwrap();
            group.bench_function(BenchmarkId::new(name, &label), |b| {
                b.iter(|| black_box(run()))
            });
        }
        let risk = || risk_scaled_weights(&values, &time_key, &volatility).unwrap();
        group.bench_function(BenchmarkId::new("risk", &label), |b| {
            b.iter(|| black_box(risk()))
        });
    }

    // Alternate a constant group, a group with one observation and an empty one.
    let mut x = vec![None; 300];
    x[..100].fill(Some(7.0));
    x[199] = Some(-2.0);
    let x = x.repeat(128);
    let keys = (0..384)
        .flat_map(|i| std::iter::repeat_n(i.to_string(), 100))
        .collect::<Vec<_>>();
    let vol = vec![Some(1.0); x.len()];
    group.throughput(Throughput::Elements(x.len() as u64));
    for (name, op) in [
        ("rank", CrossSectionalOp::Rank),
        ("robust", CrossSectionalOp::RobustZscore),
        ("weight", CrossSectionalOp::LongShortWeights),
    ] {
        let run = || transform_cross_sectional(&x, &keys, op, None, None).unwrap();
        group.bench_function(BenchmarkId::new(name, "sparse_ties"), |b| {
            b.iter(|| black_box(run()))
        });
    }
    let risk = || risk_scaled_weights(&x, &keys, &vol).unwrap();
    group.bench_function(BenchmarkId::new("risk", "sparse_ties"), |b| {
        b.iter(|| black_box(risk()))
    });
    group.finish();
}

pub(super) fn scaling_mixed_partitions(c: &mut Criterion) {
    // Five small groups: ordinary, rounded tie, signal proportional to
    // volatility, missing or zero volatility, and a large common offset.
    let mut group = c.benchmark_group("scaling_mixed_partitions");
    for count in [1, 32, 1024] {
        let x = [
            Some(-1.),
            Some(2.),
            Some(1.),
            Some(1.0000000000000002),
            Some(0.25),
            Some(0.5),
            Some(0.75),
            None,
            None,
            None,
            None,
            Some(1.),
            Some(2.),
            Some(1e16),
            Some(10000000000000002.),
        ]
        .repeat(count);
        let vol = [
            1.,
            1.,
            0.9999999999999998,
            1.,
            1.,
            2.,
            3.,
            1.,
            1.,
            1.,
            1.,
            0.,
            0.,
            1.,
            1.,
        ]
        .map(Some)
        .repeat(count);
        let keys = (0..count)
            .flat_map(|i| {
                [
                    "a", "a", "b", "b", "c", "c", "c", "d", "d", "d", "d", "d", "d", "e", "e",
                ]
                .map(|name| format!("{i}{name}"))
            })
            .collect::<Vec<_>>();
        let risk = || risk_scaled_weights(&x, &keys, &vol).unwrap();
        group.throughput(Throughput::Elements(x.len() as u64));
        group.bench_function(BenchmarkId::new("risk", count), |b| {
            b.iter(|| black_box(risk()))
        });
        let robust = || {
            transform_cross_sectional(&x, &keys, CrossSectionalOp::RobustZscore, None, None)
                .unwrap()
        };
        group.bench_function(BenchmarkId::new("robust", count), |b| {
            b.iter(|| black_box(robust()))
        });
    }
    group.finish();
}

// The exact sum of the first 1,466 reciprocal odd integers below 2^52 has a
// 65,555-bit denominator, which exceeds the precision budget.
pub(super) fn exact_precision_rejection(c: &mut Criterion) {
    let n = 1467;
    let x = vec![Some(1.0); n];
    let keys = vec!["t".to_owned(); n];
    let vol = (0..n)
        .map(|i| Some(4_503_599_627_370_495.0 - 2.0 * i as f64))
        .collect::<Vec<_>>();
    let run = || risk_scaled_weights(&x, &keys, &vol);
    c.bench_function("risk_scaled_weights/reject_precision", |b| {
        assert!(run().is_err(), "the call must reject");
        b.iter(&run)
    });
}
