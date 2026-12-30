//! VAR, Kalman and sample construction benchmarks. The VAR and filter checks compare
//! outputs with independent R suites before entering the timed loops.

use criterion::Criterion;
use finstack_quant_econ::{
    KalmanFit, KalmanSpec, SampleReason, SampleRow, SampleSpec, VarFit, kalman, sample, var,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;
use std::hint::black_box;

#[derive(Deserialize)]
struct Responses {
    x: Vec<f64>,
    fit: VarFit,
}

#[derive(Deserialize)]
struct Filter {
    y: Vec<Option<f64>>,
    spec: KalmanSpec,
    expected: KalmanFit,
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        assert!((a - e).abs() <= tolerance * (1. + e.abs()), "{a} vs {e}");
    }
}

pub(super) fn checks(c: &mut Criterion) {
    let suite =
        load_suite_from_str::<Responses>(include_str!("../../tests/golden/var.json")).unwrap();
    for case in suite.cases {
        let expected = case.fit;
        let spec = &expected.spec;
        let result = var(&case.x, spec).unwrap();
        close(&result.coefficients, &expected.coefficients, 2e-12);
        close(&result.innovations, &expected.innovations, 2e-12);
        close(&result.forecasts, &expected.forecasts, 2e-12);
        c.bench_function(
            &format!("multiple_responses/var{}", spec.names.len()),
            |b| b.iter(|| var(black_box(&case.x), black_box(spec)).unwrap()),
        );
    }
    let suite =
        load_suite_from_str::<Filter>(include_str!("../../tests/golden/kalman.json")).unwrap();
    for (i, case) in suite.cases.into_iter().enumerate() {
        let actual = kalman(&case.y, &case.spec).unwrap();
        let expected = case.expected;
        assert_eq!(actual.observed, expected.observed);
        close(&[actual.log_likelihood], &[expected.log_likelihood], 1e-12);
        close(&actual.filtered_mean, &expected.filtered_mean, 1e-12);
        close(
            &actual.filtered_covariance,
            &expected.filtered_covariance,
            1e-12,
        );
        close(
            &actual.smoothed_covariance,
            &expected.smoothed_covariance,
            1e-12,
        );
        c.bench_function(&format!("filter/kalman{i}"), |b| {
            b.iter(|| kalman(black_box(&case.y), black_box(&case.spec)).unwrap())
        });
    }
    // The later revision of period one is unavailable at the cutoff.
    // A null period two and absent period four have distinct lag audit codes.
    let rows = [
        ("first", 1, 1, Some(3.)),
        ("late", 1, 7, Some(300.)),
        ("empty", 2, 2, None),
        ("third", 3, 3, Some(5.)),
        ("last", 5, 5, Some(7.)),
    ]
    .into_iter()
    .map(|(id, period, available, value)| SampleRow {
        id: id.into(),
        entity: "A".into(),
        period,
        available,
        revision: available as u32,
        period_end: period,
        values: vec![value],
    })
    .collect();
    let spec = SampleSpec {
        names: vec!["cash".into()],
        units: vec!["USD".into()],
        peers: vec!["A".into()],
        data_cutoff: 5,
        as_of: 5,
        lag: 1,
        lead: 1,
        rows,
    };
    let selected = sample(&spec).unwrap();
    assert_eq!(selected.source_rows, [0, 2, 3, 4]);
    assert_eq!(selected.lags, [[None], [Some(3.)], [None], [None]]);
    use SampleReason::{MissingPeriod, MissingValue};
    assert_eq!(
        selected.lag_reasons,
        [
            [Some(MissingPeriod)],
            [None],
            [Some(MissingValue)],
            [Some(MissingPeriod)]
        ]
    );
    c.bench_function("exact_period/gap_null_revision", |b| {
        b.iter(|| sample(black_box(&spec)).unwrap())
    });
}
