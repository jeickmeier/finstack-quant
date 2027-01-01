//! `fit` and `predict`: the solve, the clamp, cohorts, weights and
//! categorical effects, reached only through the public entry points.

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_curve_fit::{Outcome, fit};
use serde_json::json;

use crate::common::{
    floats, max_abs_diff, pooled, spec, spread, strings, table, with, x_only, xyw,
};

#[test]
fn usd_spread_profile_holds_the_order_on_supported_knots() {
    let specification = finstack_quant_curve_fit::ModelSpec::from_slice_strict(
        include_bytes!("../../examples/usd_spreads.json"),
        &Default::default(),
    )
    .expect("spread model");
    // The model can fit a single currency on matching ranges under several
    // policies. Check the operating choices even where they are nonbinding.
    let wire = serde_json::to_value(&specification).expect("spread specification");
    assert_eq!(wire["cohort"]["mode"], "joint");
    assert_eq!(wire["response"]["unit"], "bp");
    assert_eq!(
        wire["terms"][0]["knots"],
        json!({
            "kind":"support", "min_count":5,
            "candidates":[0.5,1.,2.,3.,5.,7.,10.,15.,20.,30.]
        })
    );
    assert_eq!(
        wire["loss"],
        json!({
            "kind":"huber","multiple":1.345,"floor":2.0,"burn_in":20
        })
    );
    assert_eq!(wire["control"]["tolerance"], 1e-8);
    assert_eq!(wire["control"]["max_iterations"], 400);
    let ladder = &wire["constraints"][0];
    assert_eq!(
        ladder["across"],
        json!(["AAA", "AA", "A", "BBB", "BB", "B"])
    );
    assert_eq!(ladder["gap"], 0.0);
    assert_eq!(
        ladder["others"],
        json!([{"kind":"level","term":"currency","level":"USD"}])
    );
    assert_eq!(
        ladder["grid"],
        json!({
            "column":"duration","pairing":"same",
            "points":{"kind":"stepped","over":"overlap","step":0.5}
        })
    );
    let data = table(vec![
        strings(
            "rating",
            &["A"; 15].into_iter().chain(["BBB"; 15]).collect::<Vec<_>>(),
        ),
        strings("currency", &["USD"; 30]),
        floats("weight", &[1.; 30]),
        floats("duration", &[1., 2., 3.].repeat(10)),
        floats(
            "spread",
            &[
                82., 92., 102., 82., 92., 102., 82., 92., 102., 82., 92., 102., 82., 92., 102.,
                80., 90., 100., 80., 90., 100., 80., 90., 100., 80., 90., 100., 80., 90., 100.,
            ],
        ),
    ]);
    // Equal masses, crossed by 2 bp. At each knot the unique constrained
    // minimum is the midpoint: residuals +/-1 bp are inside the 2 bp
    // quadratic region. This line pays no curvature or currency penalty
    // and meets all intermediate rows. Allow 1e-8 bp (ten times the
    // absolute feasibility budget) for the QP and off-knot evaluation.
    let model = fit(&specification, &data).expect("joint spread fit");
    let diagnostics = model.get_diagnostics();
    for cohort in &diagnostics.cohorts[2..4] {
        assert_eq!(cohort.knots, [1., 2., 3.]);
        assert_eq!(cohort.threshold, Some(2.));
        assert_eq!(cohort.outcome, Outcome::Converged {});
    }
    assert_eq!(diagnostics.constraints.len(), 5);
    let points: Vec<_> = diagnostics.constraints[2]
        .rows
        .iter()
        .map(|r| r.high_x)
        .collect();
    assert_eq!(points, [1., 1.5, 2., 2.5, 3.]);
    let probes = table(vec![
        strings("rating", &["A", "BBB", "A", "BBB"]),
        strings("currency", &["USD"; 4]),
        floats("duration", &[1.5, 1.5, 2.5, 2.5]),
    ]);
    let predictions = model.predict(&probes).expect("supported currencies");
    assert!(max_abs_diff(&predictions, &[86., 86., 96., 96.]) <= 1e-8);
}

#[test]
fn kish_weights_preserve_subnormal_inputs_and_reject_unreportable_values() {
    let knots = [0.0, 1.0, 2.0];
    let specification = spec(with(
        pooled(&knots, 0.0),
        "/weights/kind",
        json!("effective_sample_size"),
    ));
    let data = |weights: &[f64]| xyw(&knots, &[1.0, 4.0, 3.0], weights);
    // Equal weights give Kish size three. At the knots the unpenalized
    // design is the identity, so the midpoint predictions are the natural
    // cubic with interior second derivative -6 (CURVE-FIT-001). Allow
    // 1e-13 bp for binary64 factorization and interpolation on this scale.
    let model = fit(&specification, &data(&[1e-310; 3])).expect("finite fitting weights");
    assert_eq!(
        model.get_diagnostics().cohorts[0].effective_sample_size,
        3.0
    );
    let predictions = model.predict(&x_only(&[0.5, 1.5])).expect("predictions");
    assert!(max_abs_diff(&predictions, &[2.875, 3.875]) < 1e-13);

    // Kish size 8/3 gives W = diag(2,4,2)/3. With unit curvature
    // penalty K = 3 dd'/2, d = (1,-2,1), solving (W+K)v=Wy gives
    // v = (19,31,39)/10. Same binary64 budget at the three knots.
    let penalized = spec(with(
        pooled(&knots, 1.0),
        "/weights/kind",
        json!("effective_sample_size"),
    ));
    let model = fit(&penalized, &data(&[1e-310, 2e-310, 1e-310])).expect("unequal weights");
    let predictions = model.predict(&x_only(&knots)).expect("penalized knots");
    assert!(max_abs_diff(&predictions, &[1.9, 3.1, 3.9]) < 1e-13);

    for (weights, field) in [
        ([1e308; 3], "weight sum"),
        ([1e-310, 1e308, 1.0], "fitting weight"),
    ] {
        let error = fit(&specification, &data(&weights)).expect_err("outside binary64");
        assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Computation);
        assert!(error.to_string().contains(field), "{error}");
    }
}

#[test]
fn a_half_quantum_in_a_weight_total_still_selects_the_middle_residual() {
    let specification = spec(with(
        pooled(&[0., 1., 2.], 0.),
        "/loss",
        json!({"kind":"huber","multiple":1.345,"floor":4.,"burn_in":0}),
    ));
    // Each knot has mean zero. The five equal masses give median zero
    // and ordered deviations 0,0,1,2,3. Half the total is 2.5 quanta,
    // so the third observation determines the MAD. The floor keeps all
    // observations quadratic. Allow 1e-13 bp for the diagonal solve.
    let data = xyw(&[0., 0., 0., 1., 2.], &[-3., 1., 2., 0., 0.], &[5e-324; 5]);
    let model = fit(&specification, &data).expect("raw subnormal weights");
    let summary = &model.get_diagnostics().cohorts[0];
    assert_eq!(summary.outcome, Outcome::Converged {});
    assert!((summary.scale.unwrap() - 1.4826).abs() < 1e-13);
}

#[test]
fn huber_downweighting_keeps_subnormal_observations() {
    let specification = spec(with(
        pooled(&[0., 1., 2.], 0.),
        "/loss",
        json!({"kind":"huber","multiple":1.345,"floor":2.,"burn_in":0}),
    ));
    // The last two knots carry essentially all the mass and have exact
    // zero residual, fixing the threshold at 2 bp. At the first knot
    // the score is 2v-2 for 0 <= v <= 2, so the optimum is 1 bp.
    // Allow ten times the 1e-10 relative stop at this unit-sized root.
    let data = xyw(
        &[0., 0., 0., 1., 2.],
        &[0., 0., 12., 0., 0.],
        &[5e-324, 5e-324, 5e-324, 1., 1.],
    );
    let model = fit(&specification, &data).expect("Huber fit");
    let predictions = model.predict(&x_only(&[0., 1., 2.])).expect("knots");
    assert!(max_abs_diff(&predictions, &[1., 0., 0.]) < 1e-9);
}

#[test]
fn a_tiny_weight_does_not_erase_the_response_before_scaling() {
    let knots = [0., 1., 2.];
    for scheme in ["raw", "effective_sample_size"] {
        let specification = spec(with(pooled(&knots, 0.), "/weights/kind", json!(scheme)));
        // The unique zero-residual line is 0.1 + 0.1x. Even the smallest
        // binary64 weight is positive. Allow 1e-14 bp for the scaled solve.
        let model = fit(
            &specification,
            &xyw(&knots, &[0.1, 0.2, 0.3], &[5e-324, 1., 1.]),
        )
        .expect("positive diagonal");
        let predictions = model.predict(&x_only(&[0.5, 1.5])).expect("midpoints");
        assert!(max_abs_diff(&predictions, &[0.15, 0.25]) < 1e-14);
    }
}

#[test]
fn subnormal_diagonals_preserve_the_unpenalized_interpolant() {
    let knots = [0., 1., 2.];
    // Identity design with strictly positive diagonal W. The natural
    // cubic through (1,4,3) has M1=-6, as in the equal Kish case above.
    for (scheme, weights) in [
        ("raw", [1e-310; 3]),
        ("effective_sample_size", [1e-310, 1e-310, 1.]),
    ] {
        let specification = spec(with(pooled(&knots, 0.), "/weights/kind", json!(scheme)));
        let model = fit(&specification, &xyw(&knots, &[1., 4., 3.], &weights))
            .expect("representable diagonally scaled system");
        let predictions = model.predict(&x_only(&[0.5, 1.5])).expect("midpoints");
        assert!(max_abs_diff(&predictions, &[2.875, 3.875]) < 1e-13);
    }
}

/// A smooth target with a wiggle the spline cannot follow exactly.
fn target(x: f64, index: usize) -> f64 {
    50.0 + 20.0 * x.ln_1p() + 4.0 * (1.3 * index as f64).sin()
}

fn sample(count: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let x = spread(count, 0.5, 11.0);
    let y = x
        .iter()
        .enumerate()
        .map(|(index, x)| target(*x, index))
        .collect();
    let w = (0..count).map(|index| 0.5 + (index % 4) as f64).collect();
    (x, y, w)
}

#[test]
fn an_unpenalized_unit_weight_fit_equals_ordinary_least_squares() {
    // SciPy natural cardinal rows, unpenalized NumPy least squares.
    let knots = [2.0, 5.0, 9.0];
    let (x, y, _) = sample(30);
    let w = vec![1.0; x.len()];
    let model = fit(&spec(pooled(&knots, 0.0)), &xyw(&x, &y, &w)).expect("fit");
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        Outcome::Converged {}
    );
    let fitted = model.predict(&x_only(&x)).expect("predict");

    assert!(
        max_abs_diff(
            &fitted,
            &[
                92.07552495505382,
                76.33462312220664,
                96.9569967051927,
                87.67738797850683,
                67.91715082339174,
                94.10859681601698,
                81.20619139709667,
                98.68457310252384,
                90.5947663362752,
                73.14993224697731,
                95.88922497699377,
                85.46855611372865,
                64.68089768808426,
                92.89618851711316,
                78.2482336495427,
                97.61687217083346,
                88.87873339349945,
                69.91726525731971,
                94.8063175871086,
                82.92246404165829,
                99.34444856816464,
                91.53431954943738,
                75.1282951896471,
                96.54917123914302,
                86.8743903710997,
                66.68101212201223,
                93.65976318367669,
                80.09997305027944,
                98.27674763647424,
                89.96995415736284
            ]
        ) < 1e-9
    );
    let edf = model.get_diagnostics().cohorts[0]
        .degrees_of_freedom
        .expect("converged");
    assert!((edf - 3.0).abs() < 1e-9, "{edf}");
}

#[test]
fn a_heavy_curvature_penalty_gives_the_weighted_least_squares_line() {
    // The penalty leaves constants and straight lines free and nothing
    // else, so its limit is the weighted regression line. The distance to
    // the line falls as one over the penalty weight; a weight far beyond
    // this one costs digits instead, because the scaled pivot falls at the
    // same rate (see the identifiability tests).
    let (x, y, w) = sample(40);
    let model = fit(&spec(pooled(&[1.0, 3.0, 6.0, 10.0], 1e8)), &xyw(&x, &y, &w)).expect("fit");
    let fitted = model.predict(&x_only(&x)).expect("predict");

    // Limit of heavy smoothing from an independent weighted linear regression.
    assert!(
        max_abs_diff(
            &fitted,
            &[
                90.46330264247322,
                76.69797450196,
                98.97074329961569,
                85.20541515910249,
                71.44008701858928,
                93.71285581624495,
                79.94752767573176,
                102.22029647338744,
                88.45496833287422,
                74.68964019236103,
                96.9624089900167,
                83.19708084950348,
                69.43175270899026,
                91.70452150664599,
                77.93919336613278,
                100.21196216378846,
                86.44663402327524,
                72.68130588276202,
                94.95407468041775,
                81.18874653990453,
                103.4615153375602,
                89.69618719704698,
                75.93085905653376,
                98.20362785418942,
                84.43829971367627,
                70.672971573163,
                92.94574037081878,
                79.18041223030556,
                101.45318102796124,
                87.68785288744802,
                73.9225247469348,
                96.19529354459047,
                82.42996540407725,
                68.66463726356403,
                90.9374060612197,
                77.17207792070649,
                99.44484671836216,
                85.67951857784907,
                71.91419043733585,
                94.18695923499152
            ]
        ) < 1e-4
    );
    let edf = model.get_diagnostics().cohorts[0]
        .degrees_of_freedom
        .expect("converged");
    assert!((edf - 2.0).abs() < 1e-5, "{edf}");
}

#[test]
fn predictions_are_flat_outside_the_range_the_cohort_was_fitted_on() {
    let (x, y, w) = sample(30);
    let low = x.iter().copied().fold(f64::INFINITY, f64::min);
    let high = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Knots beyond the data on both sides, so the range ends lie on the
    // spline proper and not on a boundary knot.
    let model = fit(&spec(pooled(&[0.0, 4.0, 8.0, 14.0], 0.5)), &xyw(&x, &y, &w)).expect("fit");
    let at = model
        .predict(&x_only(&[
            low,
            high,
            low - 0.25,
            low - 100.0,
            high + 0.25,
            high + 100.0,
        ]))
        .expect("predict");
    assert_eq!(at[2], at[0]);
    assert_eq!(at[3], at[0]);
    assert_eq!(at[4], at[1]);
    assert_eq!(at[5], at[1]);
    // Inside the range the curve is not flat.
    let inside = model
        .predict(&x_only(&[low + 0.25, high - 0.25]))
        .expect("predict");
    assert!((inside[0] - at[0]).abs() > 1e-3);
    assert!((inside[1] - at[1]).abs() > 1e-3);
}

/// Two cohorts in one table, with the rows of `B` before the rows of `A`
/// when `b_first` is set and interleaved otherwise.
fn two_cohorts(b_first: bool) -> finstack_quant_core::table::TableEnvelope {
    let (x, y, w) = sample(24);
    let mut rows: Vec<(String, f64, f64, f64)> = Vec::new();
    for index in 0..x.len() {
        let cohort = if index % 2 == 0 { "A" } else { "B" };
        let shift = if cohort == "A" { 0.0 } else { 30.0 };
        rows.push((cohort.to_string(), x[index], y[index] + shift, w[index]));
    }
    if b_first {
        // A stable sort keeps each cohort's rows in their original order.
        rows.sort_by(|left, right| right.0.cmp(&left.0));
    }
    table(vec![
        strings(
            "rating",
            &rows.iter().map(|row| row.0.clone()).collect::<Vec<_>>(),
        ),
        floats("x", &rows.iter().map(|row| row.1).collect::<Vec<_>>()),
        floats("y", &rows.iter().map(|row| row.2).collect::<Vec<_>>()),
        floats("w", &rows.iter().map(|row| row.3).collect::<Vec<_>>()),
    ])
}

fn by_rating(levels: &[&str]) -> serde_json::Value {
    with(
        pooled(&[1.0, 4.0, 8.0], 1.0),
        "/cohort",
        json!({ "mode": "independent", "column": "rating", "levels": levels }),
    )
}

#[test]
fn cohorts_are_reported_in_declared_order_whatever_the_row_order() {
    let model = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    let reordered = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(true)).expect("fit");
    assert_eq!(model.get_diagnostics(), reordered.get_diagnostics());
    let labels: Vec<&str> = model
        .get_diagnostics()
        .cohorts
        .iter()
        .map(|cohort| cohort.cohort.as_str())
        .collect();
    assert_eq!(labels, ["A", "B"]);

    // Declaring the cohorts the other way round reverses the report and
    // changes no number.
    let swapped = fit(&spec(by_rating(&["B", "A"])), &two_cohorts(false)).expect("fit");
    assert_eq!(
        swapped.get_diagnostics().cohorts[0],
        model.get_diagnostics().cohorts[1]
    );
    assert_eq!(
        swapped.get_diagnostics().cohorts[1],
        model.get_diagnostics().cohorts[0]
    );

    let grid = table(vec![
        strings("rating", &["A", "B", "A", "B"]),
        floats("x", &[2.0, 2.0, 7.5, 7.5]),
    ]);
    let values = model.predict(&grid).expect("predict");
    assert_eq!(values, reordered.predict(&grid).expect("predict"));
    assert_eq!(values, swapped.predict(&grid).expect("predict"));
    // The cohorts are different curves.
    assert!((values[1] - values[0]).abs() > 10.0);
}

#[test]
fn a_cohort_is_fitted_from_its_own_rows_alone() {
    let both = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    // The same rows of `A` as a pooled table.
    let (x, y, w) = sample(24);
    let keep = |values: &[f64]| -> Vec<f64> { values.iter().copied().step_by(2).collect() };
    let alone = fit(
        &spec(pooled(&[1.0, 4.0, 8.0], 1.0)),
        &xyw(&keep(&x), &keep(&y), &keep(&w)),
    )
    .expect("fit");
    let grid = [1.0, 3.3, 6.0, 9.5];
    let from_both = both
        .predict(&table(vec![
            strings("rating", &["A"; 4]),
            floats("x", &grid),
        ]))
        .expect("predict");
    assert_eq!(from_both, alone.predict(&x_only(&grid)).expect("predict"));
}

#[test]
fn a_per_cohort_hyperparameter_applies_to_its_own_cohort() {
    let per_cohort = with(
        by_rating(&["A", "B"]),
        "/search/values/lambda",
        json!({ "per_cohort": { "A": 1.0, "B": 1e8 } }),
    );
    let model = fit(&spec(per_cohort), &two_cohorts(false)).expect("fit");
    let scalar = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    let cohorts = &model.get_diagnostics().cohorts;
    assert_eq!(cohorts[0], scalar.get_diagnostics().cohorts[0]);
    // The heavily penalized cohort is a straight line.
    assert!((cohorts[1].degrees_of_freedom.expect("converged") - 2.0).abs() < 1e-5);
}

#[test]
fn the_diagnostics_report_the_weights_as_given_and_their_kish_size() {
    let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let y = [3.0, 5.0, 4.0, 6.0, 7.0, 6.5];
    let w = [1.0, 2.0, 3.0, 4.0, 2.0, 2.0];
    let model = fit(&spec(pooled(&[1.0, 3.5, 6.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.observations, 6);
    assert_eq!(cohort.weight_sum, 14.0);
    // (1 + 2 + 3 + 4 + 2 + 2)^2 / (1 + 4 + 9 + 16 + 4 + 4) = 196 / 38.
    assert!((cohort.effective_sample_size - 5.157894736842105).abs() < 1e-12);
    assert_eq!(cohort.iterations, 0);
    assert_eq!(cohort.scale, None);
    assert_eq!(cohort.threshold, None);
}

#[test]
fn scaling_every_weight_and_every_lambda_by_one_factor_leaves_the_fit_unchanged() {
    let (x, y, w) = sample(40);
    let knots = [1.0, 3.0, 6.0, 10.0];
    let base = fit(&spec(pooled(&knots, 2.0)), &xyw(&x, &y, &w)).expect("fit");
    let scaled_w = [125., 375., 625., 875.].repeat(10);
    let scaled = fit(&spec(pooled(&knots, 500.)), &xyw(&x, &y, &scaled_w)).expect("fit");
    let grid = x_only(&spread(15, 0.5, 11.0));
    let reference = [
        91.37173683163267,
        77.94076168980958,
        97.6613468675199,
        87.49896289383801,
        67.04869286981348,
        93.76852832536795,
        82.59532983344805,
        100.0708314271967,
        89.89581523642298,
        74.17160743638809,
        96.17299941886924,
        85.87901386809406,
        62.3638772406435,
        92.28609898833037,
        79.92072058501725,
    ];
    for model in [base, scaled] {
        assert!(max_abs_diff(&reference, &model.predict(&grid).unwrap()) < 1e-9);
    }
    let rougher = fit(&spec(pooled(&knots, 2.0)), &xyw(&x, &y, &scaled_w)).unwrap();
    assert!(
        max_abs_diff(
            &[
                91.24266244938757,
                78.10246930016329,
                97.67628577215109,
                87.48459596702489,
                66.8487163505685,
                93.6605240773041,
                82.76795244908767,
                100.18341279695964,
                89.7861562165776,
                74.23602961747163,
                96.13239334405593,
                85.94658303888201,
                61.970974488783654,
                92.15825142684402,
                80.10626355173693
            ],
            &rougher.predict(&grid).unwrap()
        ) < 1e-9
    );
}

#[test]
fn effective_sample_size_weights_do_not_depend_on_the_scale_of_the_column() {
    let (x, y, w) = sample(40);
    let knots = [1.0, 3.0, 6.0, 10.0];
    let scheme = with(
        pooled(&knots, 2.0),
        "/weights",
        json!({ "kind": "effective_sample_size", "column": "w" }),
    );
    let base = fit(&spec(scheme.clone()), &xyw(&x, &y, &w)).expect("fit");
    let scaled_w = [0.5e6, 1.5e6, 2.5e6, 3.5e6].repeat(10);
    let scaled = fit(&spec(scheme), &xyw(&x, &y, &scaled_w)).unwrap();
    // The 40 raw weights sum to 80 with sum of squares 210. Matching
    // the normalized penalty 2 in raw units requires lambda 5.25.
    let cohort = &base.get_diagnostics().cohorts[0];
    assert_eq!(cohort.weight_sum, 80.);
    assert!((cohort.effective_sample_size - 30.476190476190474).abs() < 1e-12);
    let raw = fit(&spec(pooled(&knots, 5.25)), &xyw(&x, &y, &w)).unwrap();
    let grid = x_only(&spread(15, 0.5, 11.));
    let expected = [
        91.51899585778266,
        77.74265280569894,
        97.65119182407649,
        87.50281285033037,
        67.31001336254582,
        93.89577842209857,
        82.37629185343151,
        99.95015191109532,
        90.01709644317025,
        74.09847880224379,
        96.22547657976358,
        85.78386388336091,
        62.86838125476423,
        92.43377863402188,
        79.69023300844673,
    ];
    for model in [base, scaled, raw] {
        assert!(max_abs_diff(&expected, &model.predict(&grid).unwrap()) < 1e-9);
    }
}

/// A pooled spec with a spline and one categorical in column `level`.
fn with_categorical(unseen: &str, ridge: f64) -> serde_json::Value {
    let mut value = pooled(&[1.0, 4.0, 8.0], 1.0);
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": unseen,
        "scope": "per_cohort",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": ridge });
    value
}

fn categorical_sample() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<&'static str>) {
    let (x, mut y, w) = sample(36);
    let levels: Vec<&str> = (0..x.len())
        .map(|index| ["USD", "EUR", "USD", "GBP", "USD", "EUR"][index % 6])
        .collect();
    for (y, level) in y.iter_mut().zip(&levels) {
        *y += match *level {
            "EUR" => -6.0,
            "GBP" => 11.0,
            _ => 1.5,
        };
    }
    (x, y, w, levels)
}

#[test]
fn categorical_effects_sum_to_zero_over_the_weighted_mix() {
    let (x, y, w, levels) = categorical_sample();
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let model = fit(&spec(with_categorical("zero", 0.25)), &data).expect("fit");
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        Outcome::Converged {}
    );

    // Explicit constrained NumPy fit with all levels and a weighted
    // centering equation, independent of which level is eliminated.
    let published = model.publish(parse_iso_date("2026-06-30").unwrap());
    let effects = &published.cohorts[0].curve.as_ref().unwrap().effects;
    assert_eq!(effects.len(), 3);
    for (effect, amount) in
        effects
            .iter()
            .zip([-5.788260422913809, 8.948773052090678, 1.4598598854094114])
    {
        assert!((effect.value - amount).abs() < 1e-9);
    }
    let at = model
        .predict(&table(vec![
            floats("x", &[5.0; 4]),
            strings("level", &["EUR", "GBP", "USD", "JPY"]),
        ]))
        .expect("predict");
    assert!(
        max_abs_diff(
            &at,
            &[
                81.26087650472229,
                95.99790997972677,
                88.50899681304551,
                87.0491369276361
            ]
        ) < 1e-9
    );
    let elsewhere = model
        .predict(&table(vec![
            floats("x", &[2.0; 2]),
            strings("level", &["GBP", "JPY"]),
        ]))
        .expect("predict");
    assert!(max_abs_diff(&elsewhere, &[80.93529650573642, 71.98652345364575]) < 1e-9);
}

#[test]
fn a_single_level_categorical_has_an_effect_of_zero() {
    let (x, y, w) = sample(20);
    let levels = vec!["USD"; x.len()];
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let model = fit(&spec(with_categorical("zero", 0.25)), &data).expect("fit");
    let at = model
        .predict(&table(vec![
            floats("x", &[3.0, 3.0]),
            strings("level", &["USD", "EUR"]),
        ]))
        .expect("predict");
    assert_eq!(at[0], at[1]);
    // And the fit is the fit without the term.
    let plain = fit(&spec(pooled(&[1.0, 4.0, 8.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    assert!((at[0] - plain.predict(&x_only(&[3.0])).expect("predict")[0]).abs() < 1e-9);
}

#[test]
fn the_fit_is_reproduced_bit_for_bit_from_equal_input() {
    let (x, y, w, levels) = categorical_sample();
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let huber = with(
        with_categorical("zero", 0.25),
        "/loss",
        json!({ "kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 3 }),
    );
    let first = fit(&spec(huber.clone()), &data).expect("fit");
    let second = fit(&spec(huber), &data).expect("fit");
    assert_eq!(first.get_diagnostics(), second.get_diagnostics());
    let bits = |values: Vec<f64>| -> Vec<u64> { values.into_iter().map(f64::to_bits).collect() };
    assert_eq!(
        bits(first.predict(&data).expect("predict")),
        bits(second.predict(&data).expect("predict"))
    );
}

// The four labels have equal shares. Rotating their assignment makes
// the production tie break eliminate a different economic level.
// Independent closed form for three balanced observations per label
// and centered offsets -6, -1, 2, 5 with a ridge on all four effects.
#[test]
fn tied_label_permutations_preserve_each_fitted_effect() {
    let x = [1., 4., 8.].repeat(4);
    let y = [44., 54., 64., 49., 59., 69., 52., 62., 72., 55., 65., 75.];
    for labels in [
        ["A", "B", "C", "D"],
        ["D", "A", "B", "C"],
        ["C", "D", "A", "B"],
        ["B", "C", "D", "A"],
    ] {
        let levels: Vec<_> = labels.iter().flat_map(|id| [*id; 3]).collect();
        let data = table(vec![
            floats("x", &x),
            floats("y", &y),
            floats("w", &[1.; 12]),
            strings("level", &levels),
        ]);
        for (ridge, expected) in [
            (0.0, [-6.0, -1.0, 2.0, 5.0]),
            (
                0.7,
                [
                    -4.864864864864865,
                    -0.8108108108108107,
                    1.6216216216216215,
                    4.0540540540540535,
                ],
            ),
            (
                25.0,
                [
                    -0.6428571428571429,
                    -0.10714285714285714,
                    0.21428571428571427,
                    0.5357142857142857,
                ],
            ),
        ] {
            let model = fit(&spec(with_categorical("zero", ridge)), &data).unwrap();
            let published = model.publish(parse_iso_date("2026-06-30").unwrap());
            let effects = &published.cohorts[0].curve.as_ref().unwrap().effects;
            assert_eq!(effects.len(), 4);
            for (label, amount) in labels.iter().zip(expected) {
                let effect = effects
                    .iter()
                    .find(|e| e.level == *label)
                    .expect("declared level");
                assert!((effect.value - amount).abs() < 1e-12);
            }
        }
    }
}
