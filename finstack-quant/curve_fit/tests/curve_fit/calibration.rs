//! Calibration of `control.min_pivot`.
//!
//! Synthetic cohorts are solved at the threshold the examples use, and each
//! is measured without reference to the pivot the fit reports:
//!
//! - a cohort is **singular** by construction when some direction has
//!   neither data nor penalty, so the penalized matrix is singular in exact
//!   arithmetic;
//! - every other cohort is measured by the smallest eigenvalue of its
//!   penalized matrix, scaled to a unit diagonal. The test builds that
//!   matrix itself, from its own basis, and takes the eigenvalues with a
//!   general-purpose routine.
//!
//! The identifiability record under `docs/decisions/financial/curve-fit/`
//! lists every case; these tests hold what that record states.

use finstack_quant_curve_fit::{Outcome, fit};
use nalgebra::DMatrix;
use serde_json::json;

use crate::common::{floats, pooled, spec, spread, strings, table};

/// The threshold of the examples, in units of the scaled matrix.
const THRESHOLD: f64 = 1e-10;
/// The reported pivot is at least the smallest eigenvalue, and exceeds it by
/// less than this factor.
const PIVOT_TO_EIGENVALUE: f64 = 100.0;

/// One synthetic cohort: a spline over `x`, with `terms` categorical terms
/// that all read one label column of `levels` levels.
struct Cohort {
    label: String,
    /// Whether the penalized matrix is singular in exact arithmetic.
    singular: bool,
    knots: Vec<f64>,
    lambda: f64,
    x: Vec<f64>,
    weights: Vec<f64>,
    levels: usize,
    terms: usize,
    ridge: f64,
}

/// What the fit reports of one [`Cohort`], beside the independent measure.
struct Measured {
    /// Smallest eigenvalue of the scaled penalized matrix, from the test's
    /// own construction.
    eigenvalue: f64,
    /// The pivot the fit reports, negative when the factorization met a
    /// negative diagonal.
    pivot: f64,
    converged: bool,
}

impl Cohort {
    fn definite(label: &str, knots: &[f64], lambda: f64, x: Vec<f64>) -> Self {
        Self {
            label: label.to_string(),
            singular: false,
            knots: knots.to_vec(),
            lambda,
            weights: vec![1.0; x.len()],
            x,
            levels: 0,
            terms: 0,
            ridge: 0.0,
        }
    }

    /// A cohort with no curvature penalty whose rows leave a direction free.
    fn singular(label: &str, knots: &[f64], x: Vec<f64>) -> Self {
        Self {
            singular: true,
            ..Self::definite(label, knots, 0.0, x)
        }
    }

    fn weights(mut self, weights: Vec<f64>) -> Self {
        assert_eq!(weights.len(), self.x.len());
        self.weights = weights;
        self
    }

    /// Add `terms` categorical terms over `levels` levels. Two terms on one
    /// column with no ridge leave their difference free.
    fn categorical(mut self, levels: usize, terms: usize, ridge: f64) -> Self {
        (self.levels, self.terms, self.ridge) = (levels, terms, ridge);
        self.singular = terms > 1 && ridge <= 0.0;
        self
    }

    fn level(&self, row: usize) -> usize {
        if self.levels == 0 {
            0
        } else {
            row % self.levels
        }
    }

    fn measure(&self) -> Measured {
        let mut value = pooled(&self.knots, self.lambda);
        for term in 0..self.terms {
            value["terms"].as_array_mut().expect("terms").push(json!({
                "kind": "categorical", "name": format!("term{term}"), "column": "level",
                "unseen": "zero", "scope": "per_cohort", "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }));
        }
        if self.terms > 0 {
            value["search"]["values"]["ridge"] = json!({ "scalar": self.ridge });
        }
        let labels: Vec<String> = (0..self.x.len())
            .map(|row| format!("L{:02}", self.level(row)))
            .collect();
        let response: Vec<f64> = self
            .x
            .iter()
            .enumerate()
            .map(|(index, x)| 50.0 + 20.0 * x.ln_1p() + 4.0 * (1.3 * index as f64).sin())
            .collect();
        let data = table(vec![
            floats("x", &self.x),
            floats("y", &response),
            floats("w", &self.weights),
            strings("level", &labels),
        ]);
        let model = fit(&spec(value), &data).expect("a fit never fails for a thin cohort");
        let cohort = &model.get_diagnostics().cohorts[0];
        Measured {
            eigenvalue: self
                .scaled_matrix()
                .symmetric_eigenvalues()
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min),
            pivot: cohort.min_pivot.expect("every case reaches a solve"),
            converged: cohort.outcome == Outcome::Converged {},
        }
    }

    fn width(&self) -> usize {
        self.knots.len() + self.terms * self.levels.saturating_sub(1)
    }

    /// The penalized matrix `H'WH + lambda K + ridge Z'Z`, scaled to a unit
    /// diagonal, built without the crate.
    fn scaled_matrix(&self) -> DMatrix<f64> {
        let knots = self.knots.len();
        let free = self.levels.saturating_sub(1);
        let width = self.width();
        let basis = Basis::new(&self.knots);
        let coding = self.coding();
        let mut design = DMatrix::zeros(self.x.len(), width);
        for (row, x) in self.x.iter().enumerate() {
            for (column, entry) in basis.row(*x).into_iter().enumerate() {
                design[(row, column)] = entry;
            }
            for term in 0..self.terms {
                for column in 0..free {
                    design[(row, knots + term * free + column)] = coding[(self.level(row), column)];
                }
            }
        }
        let weights = DMatrix::from_diagonal(&nalgebra::DVector::from_column_slice(&self.weights));
        let mut matrix = design.transpose() * weights * &design;
        let curvature = basis.penalty();
        let ridge = coding.transpose() * &coding;
        for row in 0..knots {
            for column in 0..knots {
                matrix[(row, column)] += self.lambda * curvature[(row, column)];
            }
        }
        for term in 0..self.terms {
            let offset = knots + term * free;
            for row in 0..free {
                for column in 0..free {
                    matrix[(offset + row, offset + column)] += self.ridge * ridge[(row, column)];
                }
            }
        }
        // A coefficient with neither data nor penalty has a zero diagonal:
        // its row stays zero, and so does an eigenvalue.
        let scale: Vec<f64> = (0..width)
            .map(|index| {
                let diagonal: f64 = matrix[(index, index)];
                if diagonal > 0.0 {
                    1.0 / diagonal.sqrt()
                } else {
                    1.0
                }
            })
            .collect();
        DMatrix::from_fn(width, width, |row, column| {
            scale[row] * scale[column] * matrix[(row, column)]
        })
    }

    /// Sum-to-zero coding with level zero dependent: effects are `Z beta`,
    /// and the weighted shares times the effects sum to zero.
    fn coding(&self) -> DMatrix<f64> {
        let free = self.levels.saturating_sub(1);
        let mut share = vec![0.0; self.levels];
        for (row, weight) in self.weights.iter().enumerate() {
            if self.levels > 0 {
                share[self.level(row)] += weight;
            }
        }
        let mut coding = DMatrix::zeros(self.levels, free);
        for column in 0..free {
            coding[(column + 1, column)] = 1.0;
            coding[(0, column)] = -share[column + 1] / share[0];
        }
        coding
    }
}

/// The cardinal natural-cubic basis and its curvature penalty, from the
/// knot-value form `K = Q R^-1 Q'` of Green and Silverman (1994).
struct Basis {
    knots: Vec<f64>,
    q: DMatrix<f64>,
    /// `R^-1 Q'`: column `j` holds the interior second derivatives of the
    /// basis function of knot `j`.
    second: DMatrix<f64>,
}

impl Basis {
    fn new(knots: &[f64]) -> Self {
        let count = knots.len();
        let gap: Vec<f64> = knots.windows(2).map(|pair| pair[1] - pair[0]).collect();
        let mut q = DMatrix::zeros(count, count - 2);
        let mut r = DMatrix::zeros(count - 2, count - 2);
        for column in 0..count - 2 {
            q[(column, column)] = 1.0 / gap[column];
            q[(column + 1, column)] = -1.0 / gap[column] - 1.0 / gap[column + 1];
            q[(column + 2, column)] = 1.0 / gap[column + 1];
            r[(column, column)] = (gap[column] + gap[column + 1]) / 3.0;
            if column + 3 < count {
                r[(column, column + 1)] = gap[column + 1] / 6.0;
                r[(column + 1, column)] = gap[column + 1] / 6.0;
            }
        }
        let second = r
            .cholesky()
            .expect("R is positive definite")
            .solve(&q.transpose());
        Self {
            knots: knots.to_vec(),
            q,
            second,
        }
    }

    /// The curvature penalty `Q R^-1 Q'`.
    fn penalty(&self) -> DMatrix<f64> {
        &self.q * &self.second
    }

    /// The value of every basis function at `x`, linear beyond the end knots.
    fn row(&self, x: f64) -> Vec<f64> {
        let knots = &self.knots;
        let last = knots.len() - 1;
        (0..=last)
            .map(|function| {
                let value = |knot: usize| if knot == function { 1.0 } else { 0.0 };
                let second = |knot: usize| {
                    if knot == 0 || knot == last {
                        0.0
                    } else {
                        self.second[(knot - 1, function)]
                    }
                };
                if x <= knots[0] {
                    let gap = knots[1] - knots[0];
                    let slope = (value(1) - value(0)) / gap - gap * second(1) / 6.0;
                    value(0) + slope * (x - knots[0])
                } else if x >= knots[last] {
                    let gap = knots[last] - knots[last - 1];
                    let slope =
                        (value(last) - value(last - 1)) / gap + gap * second(last - 1) / 6.0;
                    value(last) + slope * (x - knots[last])
                } else {
                    let left = (0..last)
                        .rev()
                        .find(|knot| knots[*knot] <= x)
                        .expect("x is inside");
                    let gap = knots[left + 1] - knots[left];
                    let (above, below) = (x - knots[left], knots[left + 1] - x);
                    (above * value(left + 1) + below * value(left)) / gap
                        - above * below / 6.0
                            * ((1.0 + above / gap) * second(left + 1)
                                + (1.0 + below / gap) * second(left))
                }
            })
            .collect()
    }
}

/// Weights spread over six decades, from `1e-3` to `1e3`.
fn decades(count: usize) -> Vec<f64> {
    spread(count, -3.0, 3.0)
        .into_iter()
        .map(|power| 10.0_f64.powf(power))
        .collect()
}

/// `count` rows cycling through `values`.
fn cycle(values: &[f64], count: usize) -> Vec<f64> {
    (0..count).map(|row| values[row % values.len()]).collect()
}

/// `count` knots a quarter apart, from `0.25`.
fn quarter_knots(count: usize) -> Vec<f64> {
    (1..=count).map(|knot| 0.25 * knot as f64).collect()
}

/// The cases the identifiability record lists.
fn cohorts() -> Vec<Cohort> {
    let three = [1.0, 4.0, 8.0];
    let four = [1.0, 3.0, 6.0, 10.0];
    let eight = [0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0];
    let many = quarter_knots(24);
    let wide = || spread(40, 0.5, 11.0);
    let left = || spread(30, 0.5, 3.0);
    let sparse = || cycle(&spread(20, 0.1, 6.5), 80);
    let pair = |gap: f64| cycle(&[4.0, 4.0 + gap], 6);
    let mut cases = vec![
        // Rows across the knot range.
        Cohort::definite(
            "12 rows, 3 knots, lambda 1",
            &three,
            1.0,
            spread(12, 0.5, 11.0),
        ),
        Cohort::definite("40 rows, 4 knots, no penalty", &four, 0.0, wide()),
        Cohort::definite("40 rows, 4 knots, lambda 0.5", &four, 0.5, wide()),
        Cohort::definite(
            "40 rows of weight 1e6, 4 knots, lambda 5e5",
            &four,
            5e5,
            wide(),
        )
        .weights(vec![1e6; 40]),
        Cohort::definite(
            "40 rows, weights over six decades, 4 knots, lambda 0.5",
            &four,
            0.5,
            wide(),
        )
        .weights(decades(40)),
        Cohort::definite(
            "200 rows, 8 knots, no penalty",
            &eight,
            0.0,
            spread(200, 0.3, 16.0),
        ),
        Cohort::definite(
            "200 rows, 8 knots, lambda 1",
            &eight,
            1.0,
            spread(200, 0.3, 16.0),
        ),
        Cohort::definite(
            "400 rows, 24 knots, no penalty",
            &many,
            0.0,
            spread(400, 0.1, 6.5),
        ),
        Cohort::definite(
            "400 rows, 24 knots, lambda 1",
            &many,
            1.0,
            spread(400, 0.1, 6.5),
        ),
        // Fewer distinct x than coefficients: the penalty supplies the rest.
        Cohort::definite(
            "6 rows, 8 knots, lambda 0.1",
            &eight,
            0.1,
            spread(6, 0.3, 16.0),
        ),
        Cohort::definite(
            "10 rows, 24 knots, lambda 0.1",
            &many,
            0.1,
            spread(10, 0.1, 6.5),
        ),
        // Categorical terms.
        Cohort::definite("3 levels, ridge 0.5", &four, 0.5, spread(30, 0.5, 11.0))
            .categorical(3, 1, 0.5),
        Cohort::definite("3 levels, no ridge", &four, 0.5, spread(30, 0.5, 11.0))
            .categorical(3, 1, 0.0),
        Cohort::definite("12 levels, no ridge", &four, 0.5, spread(120, 0.5, 11.0))
            .categorical(12, 1, 0.0),
        Cohort::definite(
            "12 levels in two terms, ridge 0.5",
            &four,
            0.5,
            spread(120, 0.5, 11.0),
        )
        .categorical(12, 2, 0.5),
    ];
    // A curvature penalty that grows: the limit is a straight line.
    for (label, lambda) in [
        ("40 rows, 4 knots, lambda 1e4", 1e4),
        ("40 rows, 4 knots, lambda 1e6", 1e6),
        ("40 rows, 4 knots, lambda 1e8", 1e8),
        ("40 rows, 4 knots, lambda 1e10", 1e10),
        ("40 rows, 4 knots, lambda 1e12", 1e12),
        ("40 rows, 4 knots, lambda 1e14", 1e14),
    ] {
        cases.push(Cohort::definite(label, &four, lambda, wide()));
    }
    // Two distinct x values that approach one another.
    for (label, gap) in [
        ("two x values 1e-3 apart, lambda 1", 1e-3),
        ("two x values 1e-5 apart, lambda 1", 1e-5),
        ("two x values 1e-7 apart, lambda 1", 1e-7),
        ("two x values 1e-9 apart, lambda 1", 1e-9),
    ] {
        cases.push(Cohort::definite(label, &three, 1.0, pair(gap)));
    }
    // A penalty that fades, over rows that leave directions to it.
    for (label, lambda) in [
        ("rows left of knot 2 of 4, lambda 1e-6", 1e-6),
        ("rows left of knot 2 of 4, lambda 1e-9", 1e-9),
        ("rows left of knot 2 of 4, lambda 1e-12", 1e-12),
    ] {
        cases.push(Cohort::definite(label, &four, lambda, left()));
    }
    for (label, lambda) in [
        ("20 distinct x, 24 knots, lambda 1e-5", 1e-5),
        ("20 distinct x, 24 knots, lambda 1e-8", 1e-8),
        ("20 distinct x, 24 knots, lambda 1e-11", 1e-11),
        ("20 distinct x, 24 knots, lambda 1e-13", 1e-13),
        ("20 distinct x, 24 knots, lambda 1e-15", 1e-15),
    ] {
        cases.push(Cohort::definite(label, &many, lambda, sparse()));
    }
    // No penalty, and fewer directions in the data than coefficients.
    cases.extend([
        Cohort::singular("rows on 2 of 3 knots", &three, cycle(&[1.0, 4.0], 4)),
        Cohort::singular("rows left of knot 2 of 4", &four, left()),
        Cohort::singular("rows left of knot 4 of 8", &eight, spread(80, 0.3, 2.9)),
        Cohort::singular(
            "rows left of knot 4 of 8, weights over six decades",
            &eight,
            spread(80, 0.3, 2.9),
        )
        .weights(decades(80)),
        Cohort::singular("3 distinct x, 8 knots", &eight, cycle(&[1.5, 4.0, 9.0], 6)),
        Cohort::singular("6 rows, 8 knots", &eight, spread(6, 0.3, 16.0)),
        Cohort::singular("3 distinct x, 24 knots", &many, cycle(&[1.5, 4.0, 5.5], 30)),
        Cohort::singular("20 distinct x, 24 knots", &many, sparse()),
        Cohort::singular(
            "20 distinct x, 24 knots, weights over six decades",
            &many,
            sparse(),
        )
        .weights(decades(80)),
        Cohort::singular("rows left of knot 10 of 24", &many, spread(120, 0.1, 2.4)),
        Cohort::singular(
            "rows left of knot 10 of 24, weights over six decades",
            &many,
            spread(120, 0.1, 2.4),
        )
        .weights(decades(120)),
        Cohort::definite(
            "3 levels in two terms, no ridge",
            &four,
            0.5,
            spread(30, 0.5, 11.0),
        )
        .categorical(3, 2, 0.0),
        Cohort::definite(
            "12 levels in two terms, no ridge",
            &four,
            0.5,
            spread(120, 0.5, 11.0),
        )
        .categorical(12, 2, 0.0),
        Cohort::definite(
            "12 levels in two terms, no ridge, weights over six decades",
            &four,
            0.5,
            spread(120, 0.5, 11.0),
        )
        .categorical(12, 2, 0.0)
        .weights(decades(120)),
    ]);
    cases
}

/// What the threshold must do with one measured cohort.
fn check(cohort: &Cohort, measured: &Measured) {
    let label = &cohort.label;
    let (pivot, eigenvalue) = (measured.pivot, measured.eigenvalue);
    // The outcome is what the threshold says of the pivot.
    assert_eq!(measured.converged, pivot >= THRESHOLD, "{label}");
    if cohort.singular {
        // Two decades below the threshold, on either side of zero.
        assert!(pivot.abs() <= THRESHOLD / 100.0, "{label}: pivot {pivot:e}");
        assert!(
            eigenvalue.abs() <= THRESHOLD / 100.0,
            "{label}: eigenvalue {eigenvalue:e}"
        );
    } else if eigenvalue >= THRESHOLD / 100.0 {
        // The pivot follows the eigenvalue, so the threshold admits every
        // cohort whose eigenvalue is two decades above it and rejects every
        // one whose eigenvalue is two decades below.
        let ratio = pivot / eigenvalue;
        assert!(
            (1.0..PIVOT_TO_EIGENVALUE).contains(&ratio),
            "{label}: {pivot:e} / {eigenvalue:e}"
        );
    } else {
        assert!(!measured.converged, "{label}: eigenvalue {eigenvalue:e}");
    }
}

#[test]
fn the_reported_pivot_follows_the_smallest_eigenvalue() {
    for cohort in cohorts() {
        check(&cohort, &cohort.measure());
    }
}

#[test]
fn singular_designs_of_up_to_sixty_coefficients_end_at_rounding_level() {
    let mut designs = 0;
    for knots in [8_usize, 16, 24, 40, 60] {
        let grid = quarter_knots(knots);
        let top = 0.25 * knots as f64 + 0.5;
        for distinct in [2_usize, 3, 5, 10, 20, 30, 50] {
            if distinct >= knots {
                continue;
            }
            for high in [top, top / 3.0] {
                for uneven in [false, true] {
                    let x = cycle(&spread(distinct, 0.1, high), distinct * 6);
                    let weights = if uneven {
                        decades(x.len())
                    } else {
                        vec![1.0; x.len()]
                    };
                    let label = format!(
                        "{knots} knots, {distinct} distinct x up to {high}, uneven {uneven}"
                    );
                    let cohort = Cohort::singular(&label, &grid, x).weights(weights);
                    check(&cohort, &cohort.measure());
                    designs += 1;
                }
            }
        }
    }
    assert_eq!(designs, 100);
}

#[test]
fn the_calibration_uses_the_threshold_of_the_examples() {
    assert_eq!(
        pooled(&[1.0, 2.0, 3.0], 1.0)["control"]["min_pivot"],
        json!(THRESHOLD)
    );
}
