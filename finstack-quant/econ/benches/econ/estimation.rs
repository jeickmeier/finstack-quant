//! VAR, Kalman and sample construction benchmarks on synthetic designs built in code.

use crate::empirical::noise;
use criterion::Criterion;
use finstack_quant_econ::{
    KalmanSpec, SampleReason, SampleRow, SampleSpec, VarSpec, kalman, sample, var,
};
use std::hint::black_box;

pub(super) fn checks(c: &mut Criterion) {
    for (names, lags) in [
        (vec!["prices", "output"], 3),
        (vec!["output", "prices", "policy"], 2),
    ] {
        for periods in [100, 1000] {
            let k = names.len();
            let mut x = vec![0.; k];
            for i in k..periods * k {
                x.push(0.5 * x[i - k] + 0.2 * x[i - 1] + noise(i));
            }
            let spec = VarSpec {
                names: names.iter().map(|&name| name.into()).collect(),
                lags,
                intercept: true,
                horizon: 4,
            };
            c.bench_function(&format!("multiple_responses/var{k}/{periods}"), |b| {
                b.iter(|| var(black_box(&x), black_box(&spec)).unwrap())
            });
        }
    }
    // Two states and three correlated measurements. Every fourth reading is missing.
    let spec = KalmanSpec {
        initial_mean: vec![1., -0.5],
        initial_covariance: vec![2., 0.3, 0.3, 1.],
        transition: vec![0.8, 0.25, -0.1, 0.6],
        state_offset: vec![0.2, -0.1],
        process_covariance: vec![0.3, -0.05, -0.05, 0.1],
        observation: vec![1., 0.5, -0.25, 1., 1., -1.],
        observation_offset: vec![0.5, -0.5, 1.],
        measurement_covariance: vec![2., 0.2, 0.3, 0.2, 1., -0.1, 0.3, -0.1, 1.5],
        horizon: 2,
    };
    for periods in [32, 1024] {
        let y: Vec<_> = (0..3 * periods)
            .map(|i| (i % 4 != 3).then(|| noise(i)))
            .collect();
        c.bench_function(&format!("filter/kalman/{periods}"), |b| {
            b.iter(|| kalman(black_box(&y), black_box(&spec)).unwrap())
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
