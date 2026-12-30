//! The published curve as a persisted contract: the strict loader, the
//! structure a fit publishes, equal bytes and the table views.

use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::{
    IdentifiabilityCheck, Outcome, PublishedCurve, PublishedCurveSchema, fit,
};
use serde_json::{Value, json};

use crate::common::{by_rating_with_levels, floats, spec, spread, strings, table};

const KNOTS: [f64; 4] = [2.0, 4.0, 7.0, 9.0];
const RATINGS: [&str; 4] = ["AA", "A", "BBB", "BB"];

/// Rows for three of the four declared ratings: `AA` and `BBB` have enough
/// to fit, `A` has none and `BB` has two rows at one `x`.
fn rows() -> Vec<(&'static str, f64, f64, f64, &'static str)> {
    let mut rows = Vec::new();
    for (index, x) in spread(45, 1.0, 10.0).into_iter().enumerate() {
        let level = ["USD", "EUR", "USD", "GBP"][index % 4];
        let shift = if level == "EUR" { -4.0 } else { 2.0 };
        let wobble = (1.7 * index as f64).sin();
        rows.push((
            "AA",
            x,
            40.0 + 9.0 * x.ln_1p() + shift + wobble,
            1.0 + (index % 3) as f64,
            level,
        ));
        if index % 3 == 0 {
            rows.push((
                "BBB",
                x,
                120.0 + 30.0 * x.ln_1p() + 2.0 * shift - wobble,
                2.0,
                level,
            ));
        }
    }
    rows.push(("BB", 5.0, 300.0, 1.0, "USD"));
    rows.push(("BB", 5.0, 310.0, 1.0, "EUR"));
    rows
}

fn table_of(rows: &[(&str, f64, f64, f64, &str)]) -> TableEnvelope {
    table(vec![
        strings("rating", &rows.iter().map(|row| row.0).collect::<Vec<_>>()),
        floats("x", &rows.iter().map(|row| row.1).collect::<Vec<_>>()),
        floats("y", &rows.iter().map(|row| row.2).collect::<Vec<_>>()),
        floats("w", &rows.iter().map(|row| row.3).collect::<Vec<_>>()),
        strings("level", &rows.iter().map(|row| row.4).collect::<Vec<_>>()),
    ])
}

fn publish(rows: &[(&str, f64, f64, f64, &str)]) -> PublishedCurve {
    fit(
        &spec(by_rating_with_levels(&RATINGS, &KNOTS, "zero")),
        &table_of(rows),
    )
    .expect("fit")
    .publish(parse_iso_date("2026-12-12").expect("a date"))
}

fn published() -> PublishedCurve {
    publish(&rows())
}

fn bytes(curve: &PublishedCurve) -> Vec<u8> {
    serde_json::to_vec(curve).expect("serialize")
}

fn load(value: &Value) -> Result<PublishedCurve, ContractError> {
    PublishedCurve::from_slice_strict(value.to_string().as_bytes(), &LoadLimits::default())
}

/// The published curve as JSON, with the value at `pointer` replaced.
fn with(pointer: &str, replacement: Value) -> Value {
    let mut value = serde_json::to_value(published()).expect("serialize");
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("no {pointer} in the curve")) = replacement;
    value
}

/// The published curve as JSON, with `key` added to the object at `pointer`.
fn with_key(pointer: &str, key: &str, added: Value) -> Value {
    let mut value = serde_json::to_value(published()).expect("serialize");
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer} in the curve"))
        .insert(key.to_string(), added);
    value
}

fn first_code(error: &ContractError) -> &str {
    match error {
        ContractError::Report(report) => report
            .get_diagnostics()
            .first()
            .map(|diagnostic| diagnostic.code.as_str())
            .expect("a report holds a diagnostic"),
        other => panic!("expected a report, got {other}"),
    }
}

#[test]
fn every_declared_cohort_is_listed_with_a_curve_only_when_it_converged() {
    let curve = published();
    assert_eq!(curve.schema, PublishedCurveSchema::CurveFitPublishedCurve);
    assert_eq!(curve.as_of.to_string(), "2026-12-12");
    let listed: Vec<(&str, Outcome, bool)> = curve
        .cohorts
        .iter()
        .map(|cohort| {
            (
                cohort.summary.cohort.as_str(),
                cohort.summary.outcome,
                cohort.curve.is_some(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            ("AA", Outcome::Converged {}, true),
            ("A", Outcome::NoData {}, false),
            ("BBB", Outcome::Converged {}, true),
            (
                "BB",
                Outcome::Unidentified {
                    check: IdentifiabilityCheck::DistinctX
                },
                false
            ),
        ]
    );
    curve.validate().expect("a fit publishes a valid curve");
}

#[test]
fn serialize_then_load_gives_equal_bytes() {
    let curve = published();
    let first = bytes(&curve);
    let loaded = PublishedCurve::from_slice_strict(&first, &LoadLimits::default()).expect("loads");
    assert_eq!(loaded, curve);
    assert_eq!(bytes(&loaded), first);
    // The date is an ISO string and the marker is the first key.
    let text = String::from_utf8(first).expect("utf-8");
    assert!(
        text.starts_with(
            r#"{"schema":"finstack_quant.curve_fit_published_curve/1","as_of":"2026-12-12","spec":{"#
        ),
        "{}",
        &text[..120]
    );
}

#[test]
fn reordering_rows_across_cohorts_does_not_change_the_order_of_results() {
    let original = rows();
    let baseline = bytes(&publish(&original));
    assert_eq!(bytes(&publish(&original)), baseline, "repeated fit");

    // The same rows with the cohorts interleaved the other way: each
    // cohort's own rows keep their order, so each cohort's fit is unchanged.
    let mut regrouped: Vec<_> = original
        .iter()
        .filter(|row| row.0 == "BB")
        .copied()
        .collect();
    regrouped.extend(original.iter().filter(|row| row.0 == "BBB").copied());
    regrouped.extend(original.iter().filter(|row| row.0 == "AA").copied());
    assert_eq!(bytes(&publish(&regrouped)), baseline, "regrouped fit");
}

#[test]
fn a_wrong_or_missing_marker_is_a_version_finding() {
    let newer = load(&with(
        "/schema",
        json!("finstack_quant.curve_fit_published_curve/2"),
    ))
    .unwrap_err();
    assert_eq!(first_code(&newer), "contract/version-unsupported");

    let other = load(&with("/schema", json!("finstack_quant.curve_fit_spec/1"))).unwrap_err();
    assert_eq!(first_code(&other), "contract/schema-malformed");

    let mut missing = serde_json::to_value(published()).expect("serialize");
    missing.as_object_mut().expect("an object").remove("schema");
    assert_eq!(
        first_code(&load(&missing).unwrap_err()),
        "contract/version-missing"
    );
}

#[test]
fn an_unknown_field_is_rejected_at_every_level() {
    let cases = [
        ("the root", with_key("", "extra", json!(1))),
        ("the spec", with_key("/spec", "extra", json!(1))),
        ("a cohort", with_key("/cohorts/0", "extra", json!(1))),
        (
            "a summary",
            with_key("/cohorts/0/summary", "extra", json!(1)),
        ),
        ("a curve", with_key("/cohorts/0/curve", "extra", json!(1))),
        (
            "a node",
            with_key("/cohorts/0/curve/nodes/0", "extra", json!(1)),
        ),
        (
            "an effect",
            with_key("/cohorts/0/curve/effects/0", "extra", json!(1)),
        ),
    ];
    for (place, value) in cases {
        let error = load(&value).expect_err(place);
        assert_eq!(first_code(&error), "contract/structure-invalid", "{place}");
    }
}

#[test]
fn malformed_and_oversize_input_is_rejected() {
    let limits = LoadLimits::default();
    assert!(matches!(
        PublishedCurve::from_slice_strict(b"{ not json", &limits),
        Err(ContractError::Report(_))
    ));
    let tight = limits.with_max_bytes(64);
    assert!(matches!(
        PublishedCurve::from_slice_strict(&bytes(&published()), &tight),
        Err(ContractError::LimitExceeded { .. })
    ));
    assert_eq!(
        first_code(&load(&with("/as_of", json!("12 December 2026"))).unwrap_err()),
        "contract/structure-invalid"
    );
}

/// One case per rule a loaded curve must meet beyond its shape.
#[test]
fn a_curve_no_fit_can_have_published_is_a_semantic_finding() {
    let curve = serde_json::to_value(published()).expect("serialize");
    let nodes = curve["cohorts"][0]["curve"]["nodes"].clone();
    let mut reversed = nodes.as_array().expect("nodes").clone();
    reversed.reverse();
    let mut swapped = curve["cohorts"].as_array().expect("cohorts").clone();
    swapped.swap(0, 2);
    let mut effects = curve["cohorts"][0]["curve"]["effects"]
        .as_array()
        .expect("effects")
        .clone();
    effects.reverse();
    let cases = [
        (
            "a spec that fails its own rules",
            with("/spec/control/max_iterations", json!(0)),
        ),
        (
            "cohorts out of declared order",
            with("/cohorts", json!(swapped)),
        ),
        (
            "a cohort missing",
            with(
                "/cohorts",
                json!(curve["cohorts"].as_array().expect("cohorts")[..3]),
            ),
        ),
        (
            "a converged cohort with no curve",
            with("/cohorts/0/curve", Value::Null),
        ),
        (
            "a curve on a cohort with no data",
            with("/cohorts/1/curve", curve["cohorts"][0]["curve"].clone()),
        ),
        (
            "a reversed range",
            with("/cohorts/0/curve/x_min", json!(99.0)),
        ),
        (
            "nodes not ascending",
            with("/cohorts/0/curve/nodes", json!(reversed)),
        ),
        (
            "fewer than three nodes",
            with(
                "/cohorts/0/curve/nodes",
                json!(nodes.as_array().expect("nodes")[..2]),
            ),
        ),
        (
            "an effect of a term the spec does not have",
            with("/cohorts/0/curve/effects/0/term", json!("sector")),
        ),
        (
            "an effect of the spline",
            with("/cohorts/0/curve/effects/0/term", json!("base")),
        ),
        (
            "an effect with an empty level",
            with("/cohorts/0/curve/effects/0/level", json!("")),
        ),
        (
            "effects out of level order",
            with("/cohorts/0/curve/effects", json!(effects)),
        ),
        (
            "shared degrees of freedom on a fit that is not joint",
            with("/shared_degrees_of_freedom", json!(1.5)),
        ),
    ];
    for (name, value) in cases {
        let error = load(&value).expect_err(name);
        assert_eq!(first_code(&error), "contract/semantic-invalid", "{name}");
        // The same value built in memory fails `validate` for the same reason.
        let in_memory: PublishedCurve = serde_json::from_value(value).expect(name);
        assert!(in_memory.validate().is_err(), "{name}");
    }
}

/// The rows of [`published`] fitted jointly, with the level effect shared.
fn published_jointly() -> PublishedCurve {
    let mut value = by_rating_with_levels(&RATINGS, &KNOTS, "zero");
    value["cohort"]["mode"] = json!("joint");
    value["terms"][1]["scope"] = json!("shared");
    fit(&spec(value), &table_of(&rows()))
        .expect("fit")
        .publish(parse_iso_date("2026-12-12").expect("a date"))
}

#[test]
fn a_joint_fit_publishes_what_its_cohorts_share() {
    let curve = published_jointly();
    // `AA` and `BBB` were fitted together; `A` and `BB` were left out.
    let outcomes: Vec<Outcome> = curve.cohorts.iter().map(|c| c.summary.outcome).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Converged {},
            Outcome::NoData {},
            Outcome::Converged {},
            Outcome::Unidentified {
                check: IdentifiabilityCheck::DistinctX
            },
        ]
    );
    // Three levels are two free effects under a ridge.
    let shared = curve.shared_degrees_of_freedom.expect("a joint fit");
    assert!(shared > 0.0 && shared < 2.0, "{shared}");
    // Each fitted cohort carries the one set of effects, so each is served
    // on its own.
    let effects = |cohort: usize| {
        &curve.cohorts[cohort]
            .curve
            .as_ref()
            .expect("a curve")
            .effects
    };
    assert_eq!(effects(0).len(), 3);
    assert_eq!(effects(0), effects(2));

    let loaded =
        PublishedCurve::from_slice_strict(&bytes(&curve), &LoadLimits::default()).expect("loads");
    assert_eq!(loaded, curve);
    assert_eq!(bytes(&loaded), bytes(&curve));

    // The number is stated by a joint fit that converged, and is a number.
    let mut missing = serde_json::to_value(&curve).expect("serialize");
    missing["shared_degrees_of_freedom"] = Value::Null;
    let error = load(&missing).expect_err("a joint fit states it");
    assert_eq!(first_code(&error), "contract/semantic-invalid");
    let mut in_memory = curve.clone();
    in_memory.shared_degrees_of_freedom = Some(f64::NAN);
    assert!(in_memory.validate().is_err());

    // A joint fit in which nothing was fitted has none to state.
    let mut value = by_rating_with_levels(&RATINGS, &KNOTS, "zero");
    value["cohort"]["mode"] = json!("joint");
    let thin: Vec<_> = rows().into_iter().filter(|row| row.0 == "BB").collect();
    let empty = fit(&spec(value), &table_of(&thin))
        .expect("fit")
        .publish(parse_iso_date("2026-12-12").expect("a date"));
    assert_eq!(empty.shared_degrees_of_freedom, None);
    empty.validate().expect("nothing fitted is a valid result");
}

#[test]
fn the_published_schema_example_loads() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../schemas/curve_fit/1/published_curve.schema.json"
    ))
    .expect("the checked-in schema");
    let example = &schema["examples"][0];
    let curve = load(example).expect("the example loads");
    assert_eq!(serde_json::to_value(&curve).expect("serialize"), *example);
}

fn text_column<'a>(table: &'a TableEnvelope, name: &str) -> &'a [String] {
    match &table.column(name).expect(name).data {
        TableColumnData::String(values) => values,
        other => panic!("{name} is {other:?}"),
    }
}

fn number_column<'a>(table: &'a TableEnvelope, name: &str) -> &'a [f64] {
    match &table.column(name).expect(name).data {
        TableColumnData::Float64(values) => values,
        other => panic!("{name} is {other:?}"),
    }
}

#[test]
fn the_table_views_agree_with_the_struct() {
    let curve = published();
    let converged: Vec<_> = curve
        .cohorts
        .iter()
        .filter_map(|cohort| {
            cohort
                .curve
                .as_ref()
                .map(|curve| (cohort.summary.cohort.as_str(), curve))
        })
        .collect();
    assert_eq!(converged.len(), 2);

    let rows = curve.get_curve_rows().expect("curve rows");
    let names: Vec<&str> = rows
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert_eq!(names, ["cohort", "x", "value"]);
    let expected: Vec<(&str, f64, f64)> = converged
        .iter()
        .flat_map(|(label, curve)| curve.nodes.iter().map(|node| (*label, node.x, node.value)))
        .collect();
    assert_eq!(rows.get_row_count(), expected.len());
    for (index, (label, x, value)) in expected.iter().enumerate() {
        assert_eq!(text_column(&rows, "cohort")[index], *label);
        assert_eq!(number_column(&rows, "x")[index], *x);
        assert_eq!(number_column(&rows, "value")[index], *value);
    }

    let effects = curve.get_effect_rows().expect("effect rows");
    let names: Vec<&str> = effects
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert_eq!(names, ["cohort", "term", "level", "value", "unit"]);
    let expected: Vec<(&str, &str, &str, f64)> = converged
        .iter()
        .flat_map(|(label, curve)| {
            curve.effects.iter().map(|effect| {
                (
                    *label,
                    effect.term.as_str(),
                    effect.level.as_str(),
                    effect.value,
                )
            })
        })
        .collect();
    // Two published cohorts with three levels each.
    assert_eq!(expected.len(), 6);
    assert_eq!(effects.get_row_count(), expected.len());
    for (index, (label, term, level, value)) in expected.iter().enumerate() {
        assert_eq!(text_column(&effects, "cohort")[index], *label);
        assert_eq!(text_column(&effects, "term")[index], *term);
        assert_eq!(text_column(&effects, "level")[index], *level);
        assert_eq!(number_column(&effects, "value")[index], *value);
        assert_eq!(text_column(&effects, "unit")[index], "bp");
    }
}
