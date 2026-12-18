//! Calibration of `control.min_pivot`.
//!
//! Independent NumPy eigenvalues and pivot envelopes from the normalized
//! penalized matrix, with SciPy natural splines and exact Gauss integration.
//! Every scaled diagonal is initially one. The envelope includes every first
//! pivot tie break plus a binary64 rounding allowance, respecting decision 05.
//! Singular designs are known by construction and have a zero target.

use finstack_quant_curve_fit::{IdentifiabilityCheck, Outcome, fit};
use serde_json::json;

use crate::common::{floats, pooled, spec, spread, strings, table};

/// The threshold of the examples, in units of the scaled matrix.
const THRESHOLD: f64 = 1e-10;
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
    /// The pivot the fit reports, negative when the factorization met a
    /// negative diagonal.
    pivot: f64,
    outcome: Outcome,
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
        self
    }

    fn duplicate_terms(mut self, levels: usize) -> Self {
        self.singular = true;
        self.categorical(levels, 2, 0.)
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
            pivot: cohort.min_pivot.expect("every case reaches a solve"),
            outcome: cohort.outcome,
        }
    }
}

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
        .duplicate_terms(3),
        Cohort::definite(
            "12 levels in two terms, no ridge",
            &four,
            0.5,
            spread(120, 0.5, 11.0),
        )
        .duplicate_terms(12),
        Cohort::definite(
            "12 levels in two terms, no ridge, weights over six decades",
            &four,
            0.5,
            spread(120, 0.5, 11.0),
        )
        .duplicate_terms(12)
        .weights(decades(120)),
    ]);
    cases
}

/// What the threshold must do with one measured cohort.
#[derive(serde::Deserialize)]
struct Reference {
    eigenvalue: f64,
    low: f64,
    high: f64,
    converged: bool,
}
fn check(cohort: &Cohort, measured: &Measured) {
    let label = &cohort.label;
    let pivot = measured.pivot;
    let rejected = Outcome::Unidentified {
        check: IdentifiabilityCheck::Pivot,
    };
    if cohort.singular {
        assert_eq!(measured.outcome, rejected, "{label}");
        assert!(pivot.abs() <= 1e-12, "{label}: {pivot}");
        return;
    }
    let refs: std::collections::BTreeMap<String, Reference> =
        serde_json::from_str(include_str!("../data/checks/pivots.json")).unwrap();
    let r = &refs[label];
    let expected = if r.converged {
        Outcome::Converged {}
    } else {
        rejected
    };
    assert_eq!(measured.outcome, expected, "{label}");
    assert!(
        (r.low..=r.high).contains(&pivot),
        "{label}: pivot {pivot}, range {}..={}, minimum eigenvalue {}",
        r.low,
        r.high,
        r.eigenvalue
    );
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
