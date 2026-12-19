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

// NumPy weighted least squares on SciPy natural splines with the exact
// integrated squared curvature penalty. The ridge acts on the full effect
// vector under the weighted zero-mean constraint. These well-conditioned
// systems permit absolute rounding error below 1e-10 bp and 1e-11 in df.
const LEVELS: [&str; 3] = ["EUR", "GBP", "USD"];
fn check_effects(model: &FittedModel, cohort: usize, expected: [f64; 3]) {
    let actual = effects(model, cohort);
    assert_eq!(actual.len(), 3);
    for ((effect, level), reference) in actual.iter().zip(LEVELS).zip(expected) {
        assert_eq!((&*effect.term, &*effect.level), ("ccy", level));
        assert!(
            (effect.value - reference).abs() <= 1e-10,
            "effect {level}: {} vs {reference}",
            effect.value
        );
    }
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

    // The independent pivot bounds include each possible first pivot on
    // the normalized diagonal. The joint matrix has one minimum pivot.
    let expected = [
        (
            46.0,
            26.44999999999999,
            6.374839067784451,
            [-5.963087383546475, 11.833856577050962, 0.6105206149661786],
            [0.7272305998487426, 0.7826493414296294],
        ),
        (
            48.0,
            26.381679389312986,
            6.037661466774098,
            [-3.1860092944865026, 10.040527229017854, -1.4772890882438352],
            [0.7245980749804365, 0.7802190863716907],
        ),
        (
            50.0,
            27.173913043478258,
            6.513621420210362,
            [4.540092868501041, 7.628826547363737, -7.989780415436752],
            [0.8254070433650661, 0.8291906694070329],
        ),
    ];
    let joint_pivot = [0.7245980749804365, 0.7802190863716907];
    let predictions = [
        83.90945115875718,
        126.43301561003607,
        315.5249585339716,
        72.49070256931105,
        118.84427523312914,
        332.1366336228869,
        76.70147279414007,
        146.99120726560355,
        302.6879699228173,
        85.84104403688268,
        154.69655072545362,
        299.3369392785099,
        61.02987895545629,
        139.04306345634964,
        304.87807781478216,
        83.76659982195761,
        139.95466140067896,
        273.1842225748037,
        78.81983108456559,
        133.27578505932357,
        318.3515637085375,
        83.29837933725805,
        125.19226825137363,
        316.93541406112405,
        89.6468626492556,
        131.4657888528266,
        334.2638540778772,
        70.07854353078851,
        144.7054861659545,
        311.56541197737147,
        73.76810763648284,
        142.69663353878457,
        283.36512023366004,
        59.94215860188427,
        138.90521562771818,
        305.57879976871436,
        84.11588397147825,
        139.66193261182815,
        266.91355067799503,
        96.61292423251072,
        145.11750883893816,
        323.1290523470831,
        76.04585425736676,
        122.41648015011675,
        330.6809533431167,
        77.8636159230835,
        119.34296706863447,
        317.13471019865943,
        70.0051225783822,
        144.12862309380267,
        307.9939257707075,
        72.81233271012137,
        142.24942739054336,
        283.98864510708626,
        93.22788146284493,
        152.0382976986378,
        308.29483393912903,
        77.86973638457329,
        137.54800998624086,
        272.9780143344594,
        85.29437176846754,
        132.12070812314258,
        309.1992003439655,
        75.3207896348122,
        121.50161516284021,
        331.6501477441451,
        77.40627599426568,
        118.73796160170394,
        315.02503022575917,
        87.66370784605414,
        156.78130091248292,
        307.72891279568285,
        65.20812266500363,
        140.1338591289214,
        297.92446139869435,
        82.36807980718373,
        140.4485337285426,
        290.9252116312526,
        78.16522702429774,
        137.0074473466228,
        266.4934626434188,
        85.09764354323268,
        130.5964942321583,
        310.88795530364837,
        92.36821915038296,
        133.9350798267152,
        335.40992215908113,
        70.49950990055257,
        116.42423592853085,
        324.870091892034,
        76.1962373975729,
        144.69800084826906,
        289.1110932618305,
        64.13404086595712,
        139.77283253809966,
        299.79616904070923,
    ];
    let independent_pivots = expected.map(|row| row.4);
    for (model, ranges) in [(&joint, [joint_pivot; 3]), (&apart, independent_pivots)] {
        let diagnostics = model.get_diagnostics();
        assert_eq!(diagnostics.cohorts.len(), 3);
        for (j, c) in diagnostics.cohorts.iter().enumerate() {
            let (weight, size, df, effect, _) = expected[j];
            assert_eq!(c.cohort, RATINGS[j]);
            assert_eq!(c.outcome, Outcome::Converged {});
            assert_eq!(c.observations, 32);
            assert!((c.weight_sum - weight).abs() < 1e-11);
            assert!((c.effective_sample_size - size).abs() < 1e-11);
            assert_eq!((c.iterations, c.scale, c.threshold), (0, None, None));
            assert!((c.degrees_of_freedom.unwrap() - df).abs() <= 1e-11);
            let [lo, hi] = ranges[j];
            let pivot = c.min_pivot.unwrap();
            assert!(
                (lo..=hi).contains(&pivot),
                "pivot {pivot} outside {lo}..={hi}"
            );
            check_effects(model, j, effect);
        }
        assert!(max_abs_diff(&model.predict(&data).unwrap(), &predictions) <= 1e-10);
    }

    // One matrix has one smallest pivot: the smallest of the cohorts' own.
    // Both fits solve the same blocks scaled to a unit diagonal, eliminated
    // in a different order, so the two agree to rounding.
    let smallest = theirs
        .cohorts
        .iter()
        .map(|cohort| cohort.min_pivot.expect("solved"))
        .fold(f64::INFINITY, f64::min);
    for cohort in &ours.cohorts {
        let pivot = cohort.min_pivot.expect("solved");
        assert!(
            (pivot - smallest).abs() <= 1e-11 * pivot.abs().max(smallest.abs()),
            "joint pivot {pivot} against the smallest independent pivot {smallest}"
        );
    }
}

#[test]
fn joint_and_independent_huber_fits_recover_the_per_cohort_optima() {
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

    let loose = fitted("independent", 1e-6);
    let tight = fitted("independent", 1e-12);
    // NumPy Huber fixed points using three reweightings before freezing
    // each weighted MAD (binary64 sums in input order decide ties). Budgets in bp allow up to three final steps at
    // the 330 bp scale. The burn-in scale is independent of stopping.
    let expected = [
        (
            [
                65.99416060143066,
                74.54348451179253,
                77.17943600771726,
                78.88156227913723,
                83.50457403311279,
            ],
            2.8786293866172614,
            3.8717565250002166,
        ),
        (
            [
                123.51715319112955,
                131.22677878566557,
                138.3412846916215,
                143.79206974485547,
                150.16970133910348,
            ],
            5.358277383701559,
            7.206883081078597,
        ),
        (
            [
                265.7518746245882,
                278.6687725910907,
                293.0323364523308,
                307.06669575708776,
                316.74306796140445,
            ],
            7.091190817218101,
            9.537651649158345,
        ),
    ];
    for (model, tolerance) in [
        (&joint, 1e-6),
        (&apart, 1e-6),
        (&loose, 1e-3),
        (&tight, 1e-9),
    ] {
        let d = model.get_diagnostics();
        assert_eq!(d.cohorts.len(), 3);
        for (j, knots) in knot_values(model).iter().enumerate() {
            let (reference, scale, threshold) = expected[j];
            assert!(
                max_abs_diff(knots, &reference) <= tolerance,
                "{knots:?} vs {reference:?}"
            );
            let cohort = &d.cohorts[j];
            assert!((cohort.scale.unwrap() - scale).abs() <= 1e-10);
            assert!((cohort.threshold.unwrap() - threshold).abs() <= 1e-10);
        }
    }
    for (a, b) in tight
        .get_diagnostics()
        .cohorts
        .iter()
        .zip(&loose.get_diagnostics().cohorts)
    {
        assert!(a.iterations > b.iterations);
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
    let predictions = [
        82.78725892033219,
        126.47169596741914,
        73.84371944619812,
        117.1247438544519,
        75.79648876959875,
        148.61904703179664,
        85.47251590880076,
        155.60798112561258,
        61.272789989047396,
        137.01746911514448,
        82.93203176820082,
        141.66581126265277,
        80.30359821324411,
        132.59577756478615,
        82.16278848805433,
        125.10304083056002,
        89.25583378956702,
        132.78892626718638,
        71.70069757808803,
        143.77720040297154,
        72.53219470739911,
        143.057562457311,
        60.00555811217433,
        137.0220114697499,
        83.25456543194593,
        141.54399096417563,
        96.31334428615891,
        146.97007121971745,
        77.39217046737224,
        119.92581081250543,
        76.76428242747399,
        120.46212529504129,
        71.64846808699028,
        143.01676398146716,
        71.42112908219983,
        142.52279984234207,
        93.2555499760521,
        153.14517731293742,
        79.47436810814645,
        137.1871000861644,
        84.2418153210388,
        133.22571618741804,
        76.65996902466884,
        119.06829493832362,
        76.33721978838548,
        120.09024451796506,
        87.54859452236859,
        158.29764731690767,
        66.14033022465767,
        137.97711201084323,
        81.63724182360932,
        141.32537028823023,
        79.74375671409301,
        136.72298412891195,
        84.02491849725763,
        131.3818675900002,
        91.94332787514955,
        134.43775291328876,
        71.96068409182202,
        115.63719341776553,
        75.32784968376414,
        145.60209693633144,
        64.88924049066537,
        137.5923488573902,
    ];
    for fit in [&model, &alone] {
        assert!(max_abs_diff(&fit.predict(&table_of(&kept)).unwrap(), &predictions) <= 1e-10);
    }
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

    // One constrained effect vector for the pooled Kish-weighted mix.
    // Degrees of freedom come from block traces of the penalized smoother.
    let expected = [
        [77.37553845031091, 88.86621486627556, 75.37135796766047],
        [140.64461753061892, 152.13529394658354, 138.64043704796848],
        [297.5963349979518, 309.08701141391646, 295.59215451530133],
    ];
    let diagnostics = model.get_diagnostics();
    assert_eq!(diagnostics.cohorts.len(), 3);
    assert!((diagnostics.shared_degrees_of_freedom.unwrap() - 1.954193504193296).abs() < 1e-11);
    let own = [4.525168635564851, 4.536231532904788, 4.355594090669683];
    for (j, rating) in RATINGS.iter().enumerate() {
        check_effects(
            &model,
            j,
            [-1.3249390137823231, 10.165737402182316, -3.3291194964327664],
        );
        assert!((diagnostics.cohorts[j].degrees_of_freedom.unwrap() - own[j]).abs() < 1e-11);
        for (level, value) in LEVELS.iter().zip(expected[j]) {
            let served = model.predict(&points(rating, &[6.0], level)).unwrap();
            assert!(max_abs_diff(&served, &[value]) <= 1e-10);
        }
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
    for df in [
        diagnostics.shared_degrees_of_freedom,
        pooled_summary.degrees_of_freedom,
    ] {
        assert!((df.unwrap() - 3.9330641037368075).abs() <= 1e-11);
    }
    // The independent spline is clamped at each cohort's observed limits.
    for (x, short, long, pooled) in [
        (1.0, 84.83452212284352, 98.39546035847519, 84.83452212284352),
        (3.5, 99.8935644516259, 99.8935644516259, 99.8935644516259),
        (
            5.0,
            106.18787769694758,
            106.18787769694758,
            106.18787769694758,
        ),
        (
            6.5,
            110.38760294963977,
            110.38760294963977,
            110.38760294963977,
        ),
        (
            11.0,
            111.81135877665649,
            119.88264586553595,
            119.88264586553595,
        ),
        (
            3.214781741250001,
            98.39546035847519,
            98.39546035847519,
            98.39546035847519,
        ),
        (
            7.117807436875019,
            111.81135877665649,
            111.81135877665649,
            111.81135877665649,
        ),
    ] {
        for (rating, expected) in [("SHORT", short), ("LONG", long)] {
            let row = table(vec![strings("rating", &[rating]), floats("x", &[x])]);
            assert!(max_abs_diff(&joint.predict(&row).unwrap(), &[expected]) <= 1e-10);
        }
        assert!(
            max_abs_diff(
                &whole.predict(&table(vec![floats("x", &[x])])).unwrap(),
                &[pooled]
            ) <= 1e-10
        );
    }
    let range_of = |label: &str| {
        x.iter()
            .zip(&rating)
            .filter(|(_, r)| **r == label)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (&v, _)| {
                (lo.min(v), hi.max(v))
            })
    };
    let short_range = range_of("SHORT");
    let long_range = range_of("LONG");
    let at = |label: &str, value: f64| {
        joint
            .predict(&table(vec![
                strings("rating", &[label]),
                floats("x", &[value]),
            ]))
            .unwrap()[0]
    };
    assert_eq!(
        at("SHORT", 11.0).to_bits(),
        at("SHORT", short_range.1).to_bits()
    );
    assert_eq!(
        at("LONG", 1.0).to_bits(),
        at("LONG", long_range.0).to_bits()
    );
    for shared_x in [3.5, 5.0, 6.5] {
        assert_eq!(
            at("SHORT", shared_x).to_bits(),
            at("LONG", shared_x).to_bits()
        );
    }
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
