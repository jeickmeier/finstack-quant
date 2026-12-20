//! Frozen fixed-stream controls for the three statistical screening cases.
//! See benches/README.md for the independent method and rounding budgets.

use finstack_quant_models::monte_carlo::results::MoneyEstimate;

#[derive(serde::Deserialize)]
pub struct Reference {
    pub european: [f64; 5],
    pub bermudan: [f64; 5],
    pub exercise: [[usize; 4]; 11],
    pub quadratic: [f64; 3],
}

pub fn reference() -> Reference {
    serde_json::from_str(include_str!("mc_reference.json")).expect("frozen MC reference")
}

pub fn check_sample(sample: &MoneyEstimate, expected: [f64; 5]) {
    let ci = sample.ci_95.expect("Student-t interval");
    let actual = [
        sample.mean.amount(),
        sample.std_dev.unwrap(),
        sample.stderr.unwrap(),
        ci.0.amount(),
        ci.1.amount(),
    ];
    for ((value, target), tolerance) in actual
        .into_iter()
        .zip(expected)
        .zip([1e-10, 1e-10, 1e-11, 1e-9, 1e-9])
    {
        assert!(
            (value - target).abs() <= tolerance,
            "fixed-stream value {value} vs independent {target}"
        );
    }
}

pub fn preflight<T: serde::Serialize>(
    _name: &str,
    request: impl FnOnce() -> finstack_quant_core::Result<T>,
) -> finstack_quant_core::Result<T> {
    request()
}

#[derive(Clone, Copy)]
struct Regression {
    name: &'static str,
    design: &'static [f64],
    y: &'static [f64],
    expected: Option<[f64; 2]>,
}

impl Regression {
    fn solve(&self) -> finstack_quant_core::Result<Vec<f64>> {
        use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
        solve_least_squares(self.design, self.y, 4, 2)
    }

    fn check(&self) {
        let actual = preflight(self.name, || self.solve());
        match self.expected {
            Some(beta) => {
                let actual = actual.expect("valid least squares");
                super::validity::check_lsq(&actual, &beta, self.design, self.y);
                assert_eq!(actual, self.solve().unwrap());
            }
            None => assert!(matches!(
                actual,
                Err(finstack_quant_core::Error::Validation(ref reason))
                    if reason == "LSMC least-squares dimension mismatch: expected design len 8 and y len 4, got 8 and 3"
            )),
        }
    }
}

pub fn bench_regression_cases(c: &mut criterion::Criterion) {
    use std::hint::black_box;
    // Same two-column fit in ordinary and extreme units. For duplicate
    // columns, the minimum-norm solution divides the loading equally.
    const EXACT: Regression = Regression {
        name: "exact",
        design: &[1., 0., 1., 1., 1., 2., 1., 3.],
        y: &[2., 5., 8., 11.],
        expected: Some([2., 3.]),
    };
    const SCALED: Regression = Regression {
        name: "scaled",
        design: &[1e300, 0., 1e300, 1e300, 1e300, 2e300, 1e300, 3e300],
        y: &[2e300, 5e300, 8e300, 11e300],
        ..EXACT
    };
    const SINGULAR: Regression = Regression {
        name: "singular",
        design: &[1., 1., 2., 2., 3., 3., 4., 4.],
        y: &[4., 8., 12., 16.],
        expected: Some([2., 2.]),
    };
    const INVALID: Regression = Regression {
        name: "invalid",
        y: &[2., 5., 8.],
        expected: None,
        ..EXACT
    };
    const TINY: Regression = Regression {
        name: "tiny",
        design: &[1e-300, -1e-300, 1e-300, 0., 1e-300, 1e-300, 1e-300, 2e-300],
        y: &[9e-300, 5e-300, 1e-300, -3e-300],
        expected: Some([5., -4.]),
    };
    let mut group = c.benchmark_group("mc_remediation");
    for (name, sequence) in [
        ("exact", &[EXACT][..]),
        ("scaled", &[SCALED][..]),
        ("singular", &[SINGULAR][..]),
        ("invalid", &[INVALID][..]),
        ("mixed", &[EXACT, EXACT, SCALED, SINGULAR, INVALID][..]),
        ("held_out", &[INVALID, TINY, SINGULAR, EXACT, TINY][..]),
    ] {
        group.throughput(criterion::Throughput::Elements(sequence.len() as u64));
        group.bench_function(name, |b| {
            for input in sequence {
                input.check();
            }
            b.iter(|| {
                for input in black_box(sequence) {
                    drop(black_box(input.solve()));
                }
            });
        });
    }
    group.finish();
}
