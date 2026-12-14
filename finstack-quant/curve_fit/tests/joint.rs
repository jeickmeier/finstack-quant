//! Joint fits: every cohort with enough data in one problem.

use finstack_quant_core::ErrorKind;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{Effect, FittedModel, IdentifiabilityCheck, Outcome, fit};
use serde_json::{Value, json};

use crate::common::{floats, max_abs_diff, pooled, spec, spread, strings, table, with, xyw};

/// One training row: cohort, `x`, response, weight and level.
type Row = (&'static str, f64, f64, f64, &'static str);

const RATINGS: [&str; 3] = ["A", "BBB", "BB"];
/// Knots inside the range of `x` of every cohort of [`rows`].
const KNOTS: [f64; 5] = [1.5, 3.0, 5.0, 8.0, 11.0];

/// Thirty-two rows of each of [`RATINGS`], interleaved: three curves at
/// different levels, each more dispersed than the one before, with a level
/// effect and a few gross outliers.
fn rows() -> Vec<Row> {
    let x = spread(96, 0.5, 12.0);
    (0..96)
        .map(|index| {
            let cohort = index % 3;
            let level = ["USD", "EUR", "USD", "GBP", "EUR"][(index / 3) % 5];
            let base = [60.0, 110.0, 240.0][cohort] + [9.0, 16.0, 30.0][cohort] * x[index].ln_1p();
            let effect = match level {
                "USD" => 1.0,
                "EUR" => -4.0,
                _ => 7.0,
            };
            let noise = [1.0, 2.5, 9.0][cohort] * (1.3 * index as f64).sin();
            let outlier = if index % 17 == 5 {
                [25.0, -40.0, 150.0][cohort]
            } else {
                0.0
            };
            let weight = 0.5 + ((index * 5) % 7) as f64 / 3.0;
            (
                RATINGS[cohort],
                x[index],
                base + effect + noise + outlier,
                weight,
                level,
            )
        })
        .collect()
}

/// A table with the columns `rating`, `x`, `y`, `w` and `level`.
fn table_of(rows: &[Row]) -> TableEnvelope {
    let column = |pick: fn(&Row) -> f64| -> Vec<f64> { rows.iter().map(pick).collect() };
    table(vec![
        strings("rating", &rows.iter().map(|row| row.0).collect::<Vec<_>>()),
        floats("x", &column(|row| row.1)),
        floats("y", &column(|row| row.2)),
        floats("w", &column(|row| row.3)),
        strings("level", &rows.iter().map(|row| row.4).collect::<Vec<_>>()),
    ])
}

/// A table to predict from: one row per `x`, all of one cohort and level.
fn points(rating: &str, x: &[f64], level: &str) -> TableEnvelope {
    table(vec![
        strings("rating", &vec![rating; x.len()]),
        floats("x", x),
        strings("level", &vec![level; x.len()]),
    ])
}

/// A spec over `ratings` with a spline of the given scope in `x` and a
/// level effect of the given scope in `level`, under squared loss with
/// effective-sample-size weights.
fn rated(mode: &str, ratings: &[&str], spline: &str, levels: &str) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": mode, "column": "rating", "levels": ratings },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "effective_sample_size", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": KNOTS },
                "scope": spline,
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "ccy", "column": "level", "unseen": "error",
                "scope": levels,
                "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": {
            "lambda": { "scalar": 1.0 },
            "ridge": { "scalar": 0.5 }
        } },
        "control": {
            "tolerance": 1e-10, "max_iterations": 400, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

/// [`rated`] without its level effect, every term per cohort, under the
/// Huber loss with the given stop tolerance. A coefficient is then the
/// curve's value at its knot, and `predict` reads it back.
fn spline_only(mode: &str, tolerance: f64) -> Value {
    let mut value = rated(mode, &RATINGS, "per_cohort", "per_cohort");
    value["terms"].as_array_mut().expect("terms").pop();
    value["search"]["values"]
        .as_object_mut()
        .expect("values")
        .remove("ridge");
    value["loss"] = json!({ "kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 3 });
    value["control"]["tolerance"] = json!(tolerance);
    value
}

/// The effects a converged cohort publishes, in level order.
fn effects(model: &FittedModel, cohort: usize) -> Vec<Effect> {
    let as_of = parse_iso_date("2026-06-30").expect("a date");
    let published = model.publish(as_of);
    published.cohorts[cohort]
        .curve
        .as_ref()
        .expect("a converged cohort")
        .effects
        .clone()
}

fn outcomes(model: &FittedModel) -> Vec<Outcome> {
    model
        .get_diagnostics()
        .cohorts
        .iter()
        .map(|cohort| cohort.outcome)
        .collect()
}

/// `ours` within `relative` of `theirs`, relative to the larger magnitude.
fn assert_near(ours: f64, theirs: f64, relative: f64, what: &str) {
    let size = ours.abs().max(theirs.abs());
    assert!(
        (ours - theirs).abs() <= relative * size,
        "{what}: {ours} against {theirs}"
    );
}

#[test]
fn with_no_shared_term_a_joint_fit_reproduces_the_independent_fits() {
    let rows = rows();
    let data = table_of(&rows);
    let per_cohort = |mode: &str| {
        with(
            rated(mode, &RATINGS, "per_cohort", "per_cohort"),
            "/search/values/lambda",
            json!({ "per_cohort": { "A": 1.0, "BBB": 2.5, "BB": 0.4 } }),
        )
    };
    let joint = fit(&spec(per_cohort("joint")), &data).expect("fit");
    let apart = fit(&spec(per_cohort("independent")), &data).expect("fit");
    let (ours, theirs) = (joint.get_diagnostics(), apart.get_diagnostics());

    // No coefficient is shared, and only a joint fit says so.
    assert_eq!(ours.shared_degrees_of_freedom, Some(0.0));
    assert_eq!(theirs.shared_degrees_of_freedom, None);

    // Both solve the same blocks, eliminated in a different order, so they
    // agree to rounding: the blocks are scaled to a unit diagonal and their
    // smallest pivot is far above the threshold.
    const ROUNDING: f64 = 1e-11;
    let mut smallest = f64::INFINITY;
    for (ours, theirs) in ours.cohorts.iter().zip(&theirs.cohorts) {
        assert_eq!(ours.outcome, Outcome::Converged {});
        // What is read from the rows alone is the same number.
        assert_eq!(ours.cohort, theirs.cohort);
        assert_eq!(ours.observations, theirs.observations);
        assert_eq!(ours.weight_sum, theirs.weight_sum);
        assert_eq!(ours.effective_sample_size, theirs.effective_sample_size);
        assert_eq!(
            (ours.iterations, ours.scale, ours.threshold),
            (0, None, None)
        );
        assert_near(
            ours.degrees_of_freedom.expect("converged"),
            theirs.degrees_of_freedom.expect("converged"),
            ROUNDING,
            "degrees of freedom",
        );
        smallest = smallest.min(theirs.min_pivot.expect("solved"));
    }
    // One matrix has one smallest pivot: the smallest of the cohorts' own.
    for cohort in &ours.cohorts {
        assert_near(
            cohort.min_pivot.expect("solved"),
            smallest,
            ROUNDING,
            "pivot",
        );
    }

    let fitted = joint.predict(&data).expect("predict");
    let reference = apart.predict(&data).expect("predict");
    let largest = reference.iter().fold(0.0_f64, |size, v| size.max(v.abs()));
    assert!(max_abs_diff(&fitted, &reference) <= ROUNDING * largest);
    for (cohort, _) in RATINGS.iter().enumerate() {
        for (ours, theirs) in effects(&joint, cohort).iter().zip(effects(&apart, cohort)) {
            assert_eq!((&ours.term, &ours.level), (&theirs.term, &theirs.level));
            assert!((ours.value - theirs.value).abs() <= ROUNDING * largest);
        }
    }
}

#[test]
fn under_the_huber_loss_a_joint_fit_is_within_the_stated_multiple_of_the_tolerance() {
    const TOLERANCE: f64 = 1e-9;
    let rows = rows();
    let data = table_of(&rows);
    // Every knot lies inside every cohort's range, so `predict` at the
    // knots returns the coefficients.
    for rating in RATINGS {
        let own = rows.iter().filter(|row| row.0 == rating).map(|row| row.1);
        let (low, high) = own.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        assert!(low <= KNOTS[0] && high >= KNOTS[KNOTS.len() - 1]);
    }
    let fitted = |mode: &str, tolerance: f64| {
        let model = fit(&spec(spline_only(mode, tolerance)), &data).expect("fit");
        assert!(outcomes(&model).iter().all(|o| *o == Outcome::Converged {}));
        model
    };
    let knot_values = |model: &FittedModel| -> Vec<Vec<f64>> {
        RATINGS
            .iter()
            .map(|rating| {
                let at_knots = table(vec![
                    strings("rating", &[*rating; KNOTS.len()]),
                    floats("x", &KNOTS),
                ]);
                model.predict(&at_knots).expect("predict")
            })
            .collect()
    };
    let joint = fitted("joint", TOLERANCE);
    let apart = fitted("independent", TOLERANCE);

    // The reweighting steps of a cohort shrink geometrically once its scale
    // is frozen. The rate is read from how many more solves a tolerance a
    // million times tighter costs. One solve is added to that count, since
    // a stop test can land a solve early or late; a longer count is a
    // slower rate, so the estimate errs high.
    let loose = fitted("independent", 1e-6);
    let tight = fitted("independent", 1e-12);
    let rate = loose
        .get_diagnostics()
        .cohorts
        .iter()
        .zip(&tight.get_diagnostics().cohorts)
        .map(|(loose, tight)| {
            assert!(tight.iterations > loose.iterations);
            1e-6_f64.powf(1.0 / f64::from(tight.iterations - loose.iterations + 1))
        })
        .fold(0.0, f64::max);

    // A stop test bounds the last step, not the distance still to go, and
    // what is left after a step of size `s` is at most `s * rate / (1 -
    // rate)`. With no shared term the joint fit and each independent fit
    // take the same steps and stop at different ones, so they differ by at
    // most that multiple of the tolerance, relative to the largest
    // coefficient of the joint fit, which is what its stop test divides by.
    let multiple = rate / (1.0 - rate);
    let (ours, theirs) = (knot_values(&joint), knot_values(&apart));
    let largest = ours
        .iter()
        .flatten()
        .fold(0.0_f64, |size, value| size.max(value.abs()));
    for ((ours, theirs), rating) in ours.iter().zip(&theirs).zip(RATINGS) {
        let moved = max_abs_diff(ours, theirs);
        assert!(
            moved <= multiple * TOLERANCE * largest,
            "{rating}: moved {moved}, rate {rate}, multiple {multiple}"
        );
    }

    // One stop test: every cohort reports the one count of solves.
    let (ours, theirs) = (joint.get_diagnostics(), apart.get_diagnostics());
    let solves = ours.cohorts[0].iterations;
    assert!(
        ours.cohorts
            .iter()
            .all(|cohort| cohort.iterations == solves)
    );
    assert!(
        theirs
            .cohorts
            .iter()
            .any(|cohort| cohort.iterations != solves)
    );

    // The scale is each cohort's own. It is frozen after the burn-in, where
    // the two fits have taken the same steps, so it agrees to rounding; and
    // one cohort's dispersion does not set another's threshold.
    for (ours, theirs) in ours.cohorts.iter().zip(&theirs.cohorts) {
        let scale = ours.scale.expect("huber");
        assert_near(scale, theirs.scale.expect("huber"), 1e-10, "scale");
        assert_eq!(ours.threshold, Some(1.345 * scale));
    }
    let scale = |cohort: usize| ours.cohorts[cohort].scale.expect("huber");
    assert!(scale(2) > 2.0 * scale(0), "{} {}", scale(2), scale(0));
}

#[test]
fn a_cohort_without_enough_data_is_left_out_of_a_joint_fit() {
    // Every row of `BB` sits at one `x` and holds a level no other cohort
    // has; the fourth declared cohort has no rows.
    let mut all = rows();
    for row in all.iter_mut().filter(|row| row.0 == "BB") {
        row.1 = 4.0;
        row.4 = "JPY";
    }
    let declared = ["A", "BBB", "BB", "B"];
    let shared = |ratings: &[&str]| spec(rated("joint", ratings, "per_cohort", "shared"));
    let model = fit(&shared(&declared), &table_of(&all)).expect("fit");
    let diagnostics = model.get_diagnostics();
    assert_eq!(
        outcomes(&model),
        [
            Outcome::Converged {},
            Outcome::Converged {},
            Outcome::Unidentified {
                check: IdentifiabilityCheck::DistinctX
            },
            Outcome::NoData {},
        ]
    );
    let thin = &diagnostics.cohorts[2];
    assert_eq!((thin.observations, thin.iterations), (32, 0));
    assert_eq!((thin.degrees_of_freedom, thin.min_pivot), (None, None));
    assert_eq!(diagnostics.cohorts[3].observations, 0);

    // The other two are fitted as if the thin cohort's rows were not in
    // the table: the same numbers to the bit.
    let kept: Vec<Row> = all.iter().copied().filter(|row| row.0 != "BB").collect();
    let alone = fit(&shared(&["A", "BBB"]), &table_of(&kept)).expect("fit");
    assert_eq!(
        diagnostics.cohorts[..2],
        alone.get_diagnostics().cohorts[..]
    );
    assert_eq!(
        diagnostics.shared_degrees_of_freedom,
        alone.get_diagnostics().shared_degrees_of_freedom
    );
    assert_eq!(
        model.predict(&table_of(&kept)).expect("predict"),
        alone.predict(&table_of(&kept)).expect("predict")
    );

    // Its rows took no part in the shared effect, so the level only they
    // hold is one the term did not see.
    let error = model
        .predict(&points("A", &[5.0], "JPY"))
        .expect_err("a level outside the fit");
    assert_eq!(error.kind(), ErrorKind::Validation);
    let message = error.to_string();
    assert!(
        message.contains("'JPY'") && message.contains("in any fitted cohort"),
        "{message}"
    );
    // And it is not predicted.
    let error = model
        .predict(&points("BB", &[4.0], "USD"))
        .expect_err("no fit to predict from");
    assert!(error.to_string().contains("unidentified"), "{error}");
}

#[test]
fn a_shared_effect_is_one_set_of_numbers_centred_on_the_pooled_mix() {
    let rows = rows();
    let model = fit(
        &spec(rated("joint", &RATINGS, "per_cohort", "shared")),
        &table_of(&rows),
    )
    .expect("fit");
    assert!(outcomes(&model).iter().all(|o| *o == Outcome::Converged {}));

    // Every cohort publishes the same effects.
    let shared = effects(&model, 0);
    assert_eq!(shared.len(), 3);
    assert_eq!(shared, effects(&model, 1));
    assert_eq!(shared, effects(&model, 2));
    let effect = |level: &str| -> f64 {
        let found = shared.iter().find(|effect| effect.level == level);
        found.expect("a level of the fit").value
    };
    // They differ, so the centring below is not the trivial one.
    assert!(effect("GBP") - effect("EUR") > 5.0);

    // The effects sum to zero over the weights the rows were fitted with:
    // each cohort's weights rescaled to sum to its effective sample size.
    let mut weighted_sum = 0.0;
    let mut weighted_size = 0.0;
    for rating in RATINGS {
        let own: Vec<&Row> = rows.iter().filter(|row| row.0 == rating).collect();
        let sum: f64 = own.iter().map(|row| row.3).sum();
        let squares: f64 = own.iter().map(|row| row.3 * row.3).sum();
        // Kish size over the sum: the factor that takes the sum to the size.
        let factor = sum / squares;
        for row in own {
            weighted_sum += factor * row.3 * effect(row.4);
            weighted_size += factor * row.3 * effect(row.4).abs();
        }
    }
    assert!(
        weighted_sum.abs() <= 1e-12 * weighted_size,
        "{weighted_sum}"
    );

    // The effect is the same step in every cohort's curve.
    for rating in RATINGS {
        let at = |level: &str| {
            model
                .predict(&points(rating, &[6.0], level))
                .expect("predict")[0]
        };
        let step = at("GBP") - at("EUR");
        assert!((step - (effect("GBP") - effect("EUR"))).abs() <= 1e-10 * at("GBP").abs());
    }

    // The degrees of freedom of the shared coefficients are counted once,
    // beside the cohorts' own. Two free effects under a ridge: between
    // zero and two.
    let diagnostics = model.get_diagnostics();
    let shared_part = diagnostics.shared_degrees_of_freedom.expect("joint");
    assert!(shared_part > 1.0 && shared_part < 2.0, "{shared_part}");
    for cohort in &diagnostics.cohorts {
        let own = cohort.degrees_of_freedom.expect("converged");
        assert!(own > 2.0 && own < KNOTS.len() as f64, "{own}");
    }
}

#[test]
fn a_shared_spline_is_the_pooled_curve_served_on_each_cohorts_own_range() {
    // Two cohorts on one curve over different ranges of `x`. Raw weights:
    // a pooled fit has one cohort, so it cannot rescale them per cohort.
    let x = spread(60, 0.5, 12.0);
    // Below 3 every row is `SHORT`, above 7.5 every row is `LONG`, and in
    // between the rows alternate.
    let rating: Vec<&str> = x
        .iter()
        .enumerate()
        .map(|(index, x)| {
            if *x < 3.0 || (*x < 7.5 && index % 2 == 0) {
                "SHORT"
            } else {
                "LONG"
            }
        })
        .collect();
    let y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(index, x)| 70.0 + 20.0 * x.ln_1p() + 2.0 * (2.1 * index as f64).sin())
        .collect();
    let w: Vec<f64> = (0..x.len()).map(|i| 1.0 + (i % 4) as f64 / 2.0).collect();
    let range = |name: &str| -> (f64, f64) {
        let own = x.iter().zip(&rating).filter(|(_, r)| **r == name);
        own.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), (x, _)| {
            (low.min(*x), high.max(*x))
        })
    };
    let (short_range, long_range) = (range("SHORT"), range("LONG"));
    assert!(short_range.1 < 7.5 && long_range.0 >= 3.0 && long_range.1 > 11.0);

    let knots = [1.0, 4.0, 7.0, 10.0];
    let mut value = with(
        pooled(&knots, 2.0),
        "/cohort",
        json!({ "mode": "joint", "column": "rating", "levels": ["SHORT", "LONG"] }),
    );
    value["terms"][0]["scope"] = json!("shared");
    let data = table(vec![
        strings("rating", &rating),
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
    ]);
    let joint = fit(&spec(value), &data).expect("fit");
    let whole = fit(&spec(pooled(&knots, 2.0)), &xyw(&x, &y, &w)).expect("fit");

    // No cohort owns a coefficient; the shared part is the pooled fit's.
    let diagnostics = joint.get_diagnostics();
    for cohort in &diagnostics.cohorts {
        assert_eq!(cohort.outcome, Outcome::Converged {});
        assert_eq!(cohort.degrees_of_freedom, Some(0.0));
    }
    let pooled_summary = &whole.get_diagnostics().cohorts[0];
    assert_near(
        diagnostics.shared_degrees_of_freedom.expect("joint"),
        pooled_summary.degrees_of_freedom.expect("converged"),
        1e-11,
        "degrees of freedom",
    );

    let at = |rating: &str, x: f64| -> f64 {
        let row = table(vec![strings("rating", &[rating]), floats("x", &[x])]);
        joint.predict(&row).expect("predict")[0]
    };
    let pooled_at = |x: f64| -> f64 {
        whole
            .predict(&table(vec![floats("x", &[x])]))
            .expect("predict")[0]
    };
    // Inside both ranges the two cohorts are one curve, the pooled one. The
    // rows are summed in a different order, hence rounding.
    for x in [3.5, 5.0, 6.5] {
        assert!(x > long_range.0 && x < short_range.1);
        assert_eq!(at("SHORT", x), at("LONG", x));
        assert_near(at("SHORT", x), pooled_at(x), 1e-11, "the pooled curve");
    }
    // Each cohort is served on the range of its own rows: flat beyond it,
    // where the other cohort still follows the curve.
    assert_eq!(at("SHORT", 11.0), at("SHORT", short_range.1));
    assert_near(at("LONG", 11.0), pooled_at(11.0), 1e-11, "the pooled curve");
    assert!((at("LONG", 11.0) - at("SHORT", 11.0)).abs() > 1.0);
    assert_eq!(at("LONG", 1.0), at("LONG", long_range.0));
}

#[test]
fn the_fitted_cohorts_of_a_joint_fit_share_one_outcome() {
    let data = table_of(&rows());

    // A budget that runs out: nobody converged, whoever was close.
    let mut starved = spline_only("joint", 1e-14);
    starved["loss"]["burn_in"] = json!(1);
    starved["control"]["max_iterations"] = json!(2);
    let model = fit(&spec(starved), &data).expect("fit");
    let diagnostics = model.get_diagnostics();
    assert_eq!(outcomes(&model), [Outcome::NotConverged {}; 3]);
    assert_eq!(diagnostics.shared_degrees_of_freedom, None);
    for cohort in &diagnostics.cohorts {
        assert_eq!(cohort.iterations, 2);
        assert_eq!(cohort.degrees_of_freedom, None);
        // Each still reports the scale it reached and its threshold.
        assert!(cohort.scale.expect("huber") > 0.0 && cohort.threshold.is_some());
    }
    assert!(model.predict(&points("A", &[5.0], "USD")).is_err());

    // One matrix: a cohort the data cannot identify fails the pivot check
    // for all of them. Fitted apart, only that cohort is unidentified.
    let unidentified = Outcome::Unidentified {
        check: IdentifiabilityCheck::Pivot,
    };
    for (second, zero_pivot) in [(3.0, true), (1.0 + 1e-9, false)] {
        // Every row of `BBB` on two points. On the first two knots with no
        // penalty, three coefficients have neither data nor penalty; a hair
        // apart, the line the penalty leaves free has no slope.
        let mut thin = rows();
        for (index, row) in thin.iter_mut().filter(|row| row.0 == "BBB").enumerate() {
            row.1 = if index % 2 == 0 { 1.0 } else { second };
        }
        let lambda = if zero_pivot { 0.0 } else { 1.0 };
        let by_mode = |mode: &str| {
            let value = with(
                rated(mode, &RATINGS, "per_cohort", "per_cohort"),
                "/search/values/lambda",
                json!({ "per_cohort": { "A": 1.0, "BBB": lambda, "BB": 1.0 } }),
            );
            fit(&spec(value), &table_of(&thin)).expect("fit")
        };
        let joint = by_mode("joint");
        assert_eq!(outcomes(&joint), [unidentified; 3]);
        let pivot = joint.get_diagnostics().cohorts[0].min_pivot;
        if zero_pivot {
            // Nothing is left of those coefficients: the diagonal the
            // factorization stops at is zero up to the square of a rounding
            // error, of either sign. Measured: -1.6e-32.
            assert!(pivot.expect("the failing pivot").abs() < 1e-24, "{pivot:?}");
        } else {
            assert!(pivot.expect("the failing pivot") < 1e-10);
        }
        for cohort in &joint.get_diagnostics().cohorts {
            assert_eq!(cohort.min_pivot, pivot);
            assert_eq!(cohort.degrees_of_freedom, None);
        }
        assert_eq!(joint.get_diagnostics().shared_degrees_of_freedom, None);
        assert_eq!(
            outcomes(&by_mode("independent")),
            [Outcome::Converged {}, unidentified, Outcome::Converged {}]
        );
    }
}

#[test]
fn a_joint_fit_does_not_depend_on_how_the_cohorts_rows_interleave() {
    let interleaved = rows();
    // A stable sort keeps each cohort's rows in their original order.
    let mut grouped = interleaved.clone();
    grouped.sort_by_key(|row| std::cmp::Reverse(row.0));
    assert_ne!(
        interleaved.iter().map(|row| row.0).collect::<Vec<_>>(),
        grouped.iter().map(|row| row.0).collect::<Vec<_>>()
    );
    let mut value = rated("joint", &RATINGS, "per_cohort", "shared");
    value["loss"] = json!({ "kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 3 });
    let fitted = |rows: &[Row]| fit(&spec(value.clone()), &table_of(rows)).expect("fit");
    let (first, second) = (fitted(&interleaved), fitted(&grouped));
    assert!(outcomes(&first).iter().all(|o| *o == Outcome::Converged {}));

    // The rows are summed cohort by cohort in declared order, and within a
    // cohort in row order, so the two tables give the same bits.
    assert_eq!(first.get_diagnostics(), second.get_diagnostics());
    let probe = table_of(&interleaved);
    assert_eq!(
        first.predict(&probe).expect("predict"),
        second.predict(&probe).expect("predict")
    );
    // And equal input gives equal output.
    assert_eq!(
        first.get_diagnostics(),
        fitted(&interleaved).get_diagnostics()
    );
}
