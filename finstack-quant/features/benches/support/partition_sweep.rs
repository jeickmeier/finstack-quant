//! Fixed cross-sectional targets across partition widths and run counts.
//! Equal-sized negative and positive groups have half the mass on each
//! side. Their Type-7 median is zero and MAD is one, regardless of width.

use criterion::{BenchmarkId, Criterion, Throughput};
use finstack_quant_features::{CrossSectionalOp, risk_scaled_weights, transform_cross_sectional};
use std::hint::black_box;

pub(super) fn scaling_partition_sweep(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_partition");
    for (width, count, weight, high_rank) in [
        (1, 128, 0., 0.),
        (2, 128, 0.5, 1.),
        (95, 128, 0.010638297872340425, 0.5106382978723404),
        (100, 128, 0.01, 0.5050505050505051),
        (1000, 128, 0.001, 0.5005005005005005),
        (10000, 128, 0.0001, 0.5000500050005),
        (100, 1, 0.01, 0.5050505050505051),
        (100, 1024, 0.01, 0.5050505050505051),
        (2, 10000, 0.5, 1.),
    ] {
        let mut values = vec![Some(-1.); width / 2];
        let mut ranks = vec![Some(0.); width / 2];
        let mut scores = vec![Some(-0.6744897501960817); width / 2];
        let mut weights = vec![Some(-weight); width / 2];
        if width % 2 == 1 {
            values.push(Some(0.));
            ranks.push(Some(if width == 1 { 0. } else { 0.5 }));
            scores.push(Some(0.));
            weights.push(Some(0.));
        }
        values.resize(width, Some(1.));
        ranks.resize(width, Some(high_rank));
        scores.resize(width, Some(0.6744897501960817));
        weights.resize(width, Some(weight));
        let x = values.repeat(count);
        let keys = (0..count)
            .flat_map(|i| std::iter::repeat_n(i.to_string(), width))
            .collect::<Vec<_>>();
        let vol = vec![Some(1.); x.len()];
        let label = format!("{width}x{count}");
        group.throughput(Throughput::Elements(x.len() as u64));
        for (op, name, target) in [
            (CrossSectionalOp::Rank, "rank", &ranks),
            (CrossSectionalOp::RobustZscore, "robust", &scores),
            (CrossSectionalOp::LongShortWeights, "weight", &weights),
        ] {
            let run = || transform_cross_sectional(&x, &keys, op, None, None).unwrap();
            assert_eq!(run(), target.repeat(count));
            group.bench_function(BenchmarkId::new(name, &label), |b| {
                b.iter(|| black_box(run()))
            });
        }
        let risk = || risk_scaled_weights(&x, &keys, &vol).unwrap();
        assert_eq!(risk(), weights.repeat(count));
        group.bench_function(BenchmarkId::new("risk", &label), |b| {
            b.iter(|| black_box(risk()))
        });
    }

    // Alternate dense ties, a single eligible tail row, and no eligible
    // rows. All four transforms return exact zeros for the constant groups.
    let mut x = vec![None; 300];
    x[..100].fill(Some(7.0));
    x[199] = Some(-2.0);
    let x = x.repeat(128);
    let mut expected = vec![None; 300];
    expected[..100].fill(Some(0.0));
    expected[199] = Some(0.0);
    let expected = expected.repeat(128);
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
        assert_eq!(run(), expected);
        group.bench_function(BenchmarkId::new(name, "sparse_ties"), |b| {
            b.iter(|| black_box(run()))
        });
    }
    let risk = || risk_scaled_weights(&x, &keys, &vol).unwrap();
    assert_eq!(risk(), expected);
    group.bench_function(BenchmarkId::new("risk", "sparse_ties"), |b| {
        b.iter(|| black_box(risk()))
    });
    group.finish();
}

pub(super) fn scaling_mixed_partitions(c: &mut Criterion) {
    // Ordinary, rounded-tie, proportional, missing/zero-vol and translated
    // two-point comparisons. Nonzero two-point returns have unit gross.
    let mut group = c.benchmark_group("scaling_mixed_partitions");
    for count in [1, 1024] {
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
        assert_eq!(
            risk(),
            [
                Some(-0.5),
                Some(0.5),
                Some(0.5),
                Some(-0.5),
                Some(0.),
                Some(0.),
                Some(0.),
                None,
                None,
                None,
                None,
                None,
                None,
                Some(-0.5),
                Some(0.5)
            ]
            .repeat(count)
        );
        group.throughput(Throughput::Elements(x.len() as u64));
        group.bench_function(BenchmarkId::new("risk", count), |b| {
            b.iter(|| black_box(risk()))
        });
        let robust = || {
            transform_cross_sectional(&x, &keys, CrossSectionalOp::RobustZscore, None, None)
                .unwrap()
        };
        let neg = Some(-0.6744897501960817);
        let pos = Some(0.6744897501960817);
        assert_eq!(
            robust(),
            [
                neg,
                pos,
                neg,
                pos,
                neg,
                Some(0.),
                pos,
                None,
                None,
                None,
                None,
                neg,
                pos,
                neg,
                pos
            ]
            .repeat(count)
        );
        group.bench_function(BenchmarkId::new("robust", count), |b| {
            b.iter(|| black_box(robust()))
        });
    }
    group.finish();
}

// The offline rational sum of the first 1,466 reciprocal odd integers
// below 2^52 has a 65,555-bit denominator. The middle of this odd sample
// lies inside the quotient ambiguity bound. The final row forces another
// budget check before the potentially unbounded reconstruction pass.
pub(super) fn exact_precision_rejection(c: &mut Criterion) {
    let n = 1467;
    let x = vec![Some(1.0); n];
    let keys = vec!["t".to_owned(); n];
    let vol = (0..n)
        .map(|i| Some(4_503_599_627_370_495.0 - 2.0 * i as f64))
        .collect::<Vec<_>>();
    let run = || risk_scaled_weights(&x, &keys, &vol);
    // This expensive rejection must run once before warmup, only when
    // selected. Otherwise even an unrelated scaling filter pays its cost.
    let mut checked = false;
    c.bench_function("risk_scaled_weights/reject_precision", |b| {
        if !checked {
            let err = run().unwrap_err();
            assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Validation);
            assert!(
                err.to_string()
                    .contains("exact centering exceeds precision budget")
            );
            checked = true;
        }
        b.iter(&run)
    });
}
