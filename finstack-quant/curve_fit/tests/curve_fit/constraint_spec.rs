//! The constraints of a `ModelSpec`: strict loading and the rules that need
//! no data.

use finstack_quant_core::ErrorKind;
use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_curve_fit::{ConstraintSpec, GridPoints, ModelSpec, Side, TemplateEffect};
use serde_json::{Value, json};

/// A joint spec over three ratings with a spline in `x` and two level
/// effects, under one comparison and one ladder.
fn base() -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "joint", "column": "rating", "levels": ["A", "BBB", "BB"] },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": [1.0, 3.0, 6.0] },
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "ccy", "column": "ccy", "unseen": "error",
                "scope": "shared", "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            },
            {
                "kind": "categorical", "name": "notch", "column": "notch", "unseen": "zero",
                "scope": "per_cohort", "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": {
            "lambda": { "scalar": 1.0 }, "ridge": { "scalar": 0.5 }
        } },
        "control": {
            "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": [
            {
                "kind": "compare", "name": "floor",
                "high": {
                    "kind": "row", "cohort": "A",
                    "effects": [
                        { "kind": "mix", "term": "ccy", "shares": { "EUR": 0.25, "USD": 0.75 } },
                        { "kind": "level", "term": "notch", "level": "flat" }
                    ]
                },
                "low": { "kind": "constant", "value": 0.0 },
                "grid": {
                    "column": "x",
                    "points": { "kind": "fixed", "values": [1.0, 2.0, 4.0] },
                    "pairing": "same"
                },
                "relation": "ge", "gap": 0.0
            },
            {
                "kind": "ordered_ladder", "name": "ladder", "across": ["A", "BBB", "BB"],
                "within": { "term": "notch", "levels": ["plus", "flat", "minus"] },
                "others": [{ "kind": "average", "term": "ccy" }],
                "grid": {
                    "column": "x",
                    "points": { "kind": "stepped", "over": "overlap", "step": 0.5 },
                    "pairing": "same"
                },
                "gap": 0.0
            }
        ]
    })
}

/// [`base`] with one JSON pointer replaced.
fn with(pointer: &str, replacement: Value) -> Value {
    let mut value = base();
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("no {pointer} in the spec")) = replacement;
    value
}

/// [`base`] with a key added to the object at a JSON pointer.
fn with_key(pointer: &str, key: &str, added: Value) -> Value {
    let mut value = base();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer} in the spec"))
        .insert(key.to_string(), added);
    value
}

/// [`base`] with a key removed from the object at a JSON pointer.
fn without_key(pointer: &str, key: &str) -> Value {
    let mut value = base();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer} in the spec"))
        .remove(key)
        .unwrap_or_else(|| panic!("no {key} at {pointer} in the spec"));
    value
}

fn load(value: &Value) -> Result<ModelSpec, ContractError> {
    ModelSpec::from_slice_strict(value.to_string().as_bytes(), &LoadLimits::default())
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

/// The message `validate` rejects `value` with.
fn rejection(value: Value) -> String {
    let spec: ModelSpec = serde_json::from_value(value).expect("the wire shape of a spec");
    let error = spec.validate().expect_err("an invalid spec");
    assert_eq!(error.kind(), ErrorKind::Validation);
    error.to_string()
}

#[test]
fn the_base_spec_loads_and_writes_itself_back() {
    let spec = load(&base()).expect("a valid spec");
    assert_eq!(spec.constraints.len(), 2);
    assert_eq!(serde_json::to_value(&spec).expect("JSON"), base());
}

#[test]
fn the_constraints_and_the_feasibility_tolerance_are_required() {
    for (place, value) in [
        ("no constraints", without_key("", "constraints")),
        (
            "no feasibility tolerance",
            without_key("/control", "feasibility_tolerance"),
        ),
        ("no within", without_key("/constraints/1", "within")),
        ("no gap", without_key("/constraints/0", "gap")),
        ("no relation", without_key("/constraints/0", "relation")),
        ("no pairing", without_key("/constraints/0/grid", "pairing")),
        ("no effects", without_key("/constraints/0/high", "effects")),
        ("no others", without_key("/constraints/1", "others")),
    ] {
        let error = load(&value).expect_err(place);
        assert_eq!(first_code(&error), "contract/structure-invalid", "{place}");
    }
    // An empty list is a spec with no constraint.
    load(&with("/constraints", json!([]))).expect("no constraint");

    // A `within` of `null` is a ladder across cohorts only; the key must
    // still be there.
    let mut across = with("/constraints/1/within", Value::Null);
    across["constraints"][1]["others"] = json!([
        { "kind": "average", "term": "ccy" },
        { "kind": "average", "term": "notch" }
    ]);
    load(&across).expect("a ladder across cohorts only");
}

#[test]
fn an_unknown_field_or_tag_in_a_constraint_is_rejected() {
    let cases = [
        (
            "a comparison",
            with_key("/constraints/0", "extra", json!(1)),
        ),
        (
            "a row side",
            with_key("/constraints/0/high", "extra", json!(1)),
        ),
        (
            "a constant side",
            with_key("/constraints/0/low", "extra", json!(1)),
        ),
        (
            "a template effect",
            with_key("/constraints/0/high/effects/0", "extra", json!(1)),
        ),
        ("a grid", with_key("/constraints/0/grid", "extra", json!(1))),
        (
            "fixed points",
            with_key("/constraints/0/grid/points", "extra", json!(1)),
        ),
        (
            "stepped points",
            with_key("/constraints/1/grid/points", "extra", json!(1)),
        ),
        ("a ladder", with_key("/constraints/1", "extra", json!(1))),
        (
            "ordered levels",
            with_key("/constraints/1/within", "extra", json!(1)),
        ),
        (
            "a constraint kind",
            with("/constraints/0/kind", json!("bound")),
        ),
        (
            "a side kind",
            with("/constraints/0/low/kind", json!("value")),
        ),
        (
            "an effect kind",
            with("/constraints/0/high/effects/1/kind", json!("zero")),
        ),
        (
            "a points kind",
            with("/constraints/0/grid/points/kind", json!("knots")),
        ),
        ("a relation", with("/constraints/0/relation", json!("le"))),
        (
            "a pairing",
            with("/constraints/0/grid/pairing", json!("next")),
        ),
        (
            "a span",
            with("/constraints/1/grid/points/over", json!("both")),
        ),
    ];
    for (place, value) in cases {
        let error = load(&value).expect_err(place);
        assert_eq!(first_code(&error), "contract/structure-invalid", "{place}");
    }
}

#[test]
fn validation_rejects_each_structural_error_in_a_constraint() {
    let effects = |effects: Value| with("/constraints/0/high/effects", effects);
    let mix = |shares: Value| {
        with(
            "/constraints/0/high/effects/0",
            json!({ "kind": "mix", "term": "ccy", "shares": shares }),
        )
    };
    let points = |points: Value| with("/constraints/0/grid/points", points);
    let cases = [
        (
            "a feasibility tolerance of zero",
            with("/control/feasibility_tolerance", json!(0.0)),
            "feasibility_tolerance",
        ),
        (
            "a negative feasibility tolerance",
            with("/control/feasibility_tolerance", json!(-1e-9)),
            "feasibility_tolerance",
        ),
        (
            "an empty name",
            with("/constraints/0/name", json!("")),
            "constraints[0].name is empty",
        ),
        (
            "a name used twice",
            with("/constraints/1/name", json!("floor")),
            "'floor' is used more than once",
        ),
        (
            "two constants",
            with(
                "/constraints/0/high",
                json!({ "kind": "constant", "value": 1.0 }),
            ),
            "both sides are constants",
        ),
        (
            "a side's undeclared cohort",
            with("/constraints/0/high/cohort", json!("CCC")),
            "names cohort 'CCC', which the spec does not declare",
        ),
        (
            "a template without one of the terms",
            effects(json!([{ "kind": "average", "term": "ccy" }])),
            "high does not say how term 'notch' enters",
        ),
        (
            "a template naming the spline",
            effects(json!([
                { "kind": "average", "term": "ccy" },
                { "kind": "average", "term": "notch" },
                { "kind": "average", "term": "base" }
            ])),
            "high names 'base', which is not a categorical term",
        ),
        (
            "a template stating a term twice",
            effects(json!([
                { "kind": "average", "term": "ccy" },
                { "kind": "level", "term": "ccy", "level": "USD" },
                { "kind": "average", "term": "notch" }
            ])),
            "high states term 'ccy' more than once",
        ),
        (
            "an empty level",
            with("/constraints/0/high/effects/1/level", json!("")),
            "an empty level of term 'notch'",
        ),
        ("no share", mix(json!({})), "shares"),
        (
            "a negative share",
            mix(json!({ "EUR": -0.25, "USD": 1.25 })),
            "shares",
        ),
        (
            "shares that do not sum to one",
            mix(json!({ "EUR": 0.25, "USD": 0.7 })),
            "sum to one",
        ),
        (
            "a share of an empty level",
            mix(json!({ "": 0.25, "USD": 0.75 })),
            "shares",
        ),
        (
            "a grid in another column",
            with("/constraints/0/grid/column", json!("maturity")),
            "grid.column is 'maturity', which is not the spline's x column",
        ),
        (
            "no fixed point",
            points(json!({ "kind": "fixed", "values": [] })),
            "at least one point",
        ),
        (
            "fixed points out of order",
            points(json!({ "kind": "fixed", "values": [1.0, 4.0, 2.0] })),
            "strictly increasing",
        ),
        (
            "a fixed point given twice",
            points(json!({ "kind": "fixed", "values": [1.0, 1.0] })),
            "strictly increasing",
        ),
        (
            "one fixed point under the consecutive pairing",
            {
                let mut value = points(json!({ "kind": "fixed", "values": [2.0] }));
                value["constraints"][0]["grid"]["pairing"] = json!("consecutive");
                value
            },
            "at least two fixed grid points",
        ),
        (
            "a step of zero",
            points(json!({ "kind": "stepped", "over": "union", "step": 0.0 })),
            "grid step must be finite and positive",
        ),
        (
            "a negative step",
            with("/constraints/1/grid/points/step", json!(-0.5)),
            "grid step must be finite and positive",
        ),
        (
            "a ladder across nothing",
            with("/constraints/1/across", json!([])),
            "across names no cohort",
        ),
        (
            "a ladder's undeclared cohort",
            with("/constraints/1/across", json!(["A", "CCC"])),
            "names cohort 'CCC'",
        ),
        (
            "a ladder naming a cohort twice",
            with("/constraints/1/across", json!(["A", "BBB", "A"])),
            "across names cohort 'A' more than once",
        ),
        (
            "a ladder within the spline",
            with("/constraints/1/within/term", json!("base")),
            "within names 'base', which is not a categorical term",
        ),
        (
            "a ladder within no level",
            with("/constraints/1/within/levels", json!([])),
            "within names no level",
        ),
        (
            "a ladder naming a level twice",
            with(
                "/constraints/1/within/levels",
                json!(["plus", "flat", "plus"]),
            ),
            "within names level 'plus' more than once",
        ),
        (
            "a ladder with an empty level",
            with("/constraints/1/within/levels", json!(["plus", ""])),
            "within holds an empty level",
        ),
        (
            "a ladder that orders nothing",
            {
                let mut value = with("/constraints/1/across", json!(["A"]));
                value["constraints"][1]["within"]["levels"] = json!(["flat"]);
                value
            },
            "orders nothing",
        ),
        (
            "a ladder whose others restate its own term",
            with(
                "/constraints/1/others",
                json!([
                    { "kind": "average", "term": "ccy" },
                    { "kind": "average", "term": "notch" }
                ]),
            ),
            "others names 'notch'",
        ),
        (
            "a ladder whose others leave a term out",
            with("/constraints/1/others", json!([])),
            "others does not say how term 'ccy' enters",
        ),
    ];
    for (what, value, fragment) in cases {
        let message = rejection(value);
        assert!(message.contains(fragment), "{what}: {message}");
    }
    load(&base()).expect("the base spec is valid");
}

#[test]
fn comparing_two_cohorts_needs_the_joint_mode() {
    let independent = |constraints: Value| {
        let mut value = with(
            "/cohort",
            json!({ "mode": "independent", "column": "rating", "levels": ["A", "BBB", "BB"] }),
        );
        value["terms"][1]["scope"] = json!("per_cohort");
        value["constraints"] = constraints;
        value
    };
    let base = base();
    let (floor, ladder) = (&base["constraints"][0], &base["constraints"][1]);

    // One cohort on both sides, or one cohort and a constant, is allowed.
    load(&independent(json!([floor]))).expect("one cohort and a constant");
    let mut one = ladder.clone();
    one["across"] = json!(["BBB"]);
    load(&independent(json!([one]))).expect("a ladder inside one cohort");

    let mut two = floor.clone();
    two["low"] = floor["high"].clone();
    two["low"]["cohort"] = json!("BBB");
    let message = rejection(independent(json!([two])));
    assert!(
        message.contains("compares cohorts 'A' and 'BBB', which needs the cohort mode 'joint'"),
        "{message}"
    );
    let message = rejection(independent(json!([ladder])));
    assert!(
        message.contains("orders 3 cohorts, which needs the cohort mode 'joint'"),
        "{message}"
    );
}

#[test]
fn validation_rejects_numbers_that_are_not_finite() {
    let spec = || load(&base()).expect("a valid spec");
    let rejected = |spec: ModelSpec, fragment: &str| {
        let message = spec.validate().expect_err("not finite").to_string();
        assert!(message.contains(fragment), "{message}");
    };
    let comparison = |spec: &mut ModelSpec,
                      change: fn(&mut finstack_quant_curve_fit::Comparison)| {
        let ConstraintSpec::Compare(comparison) = &mut spec.constraints[0] else {
            panic!("the first constraint is a comparison")
        };
        change(comparison);
    };

    let mut gap = spec();
    comparison(&mut gap, |comparison| comparison.gap = f64::NAN);
    rejected(gap, "gap must be finite");

    let mut value = spec();
    comparison(&mut value, |comparison| {
        comparison.low = Side::Constant {
            value: f64::INFINITY,
        };
    });
    rejected(value, "low.value must be finite");

    let mut point = spec();
    comparison(&mut point, |comparison| {
        comparison.grid.points = GridPoints::Fixed {
            values: vec![1.0, f64::NAN],
        };
    });
    rejected(point, "is not finite");

    let mut share = spec();
    comparison(&mut share, |comparison| {
        let Side::Row(template) = &mut comparison.high else {
            panic!("the high side is a row")
        };
        let TemplateEffect::Mix { shares, .. } = &mut template.effects[0] else {
            panic!("the first effect is a mix")
        };
        shares.insert("EUR".into(), f64::NAN);
    });
    rejected(share, "shares");

    let mut ladder = spec();
    let ConstraintSpec::OrderedLadder(ordered) = &mut ladder.constraints[1] else {
        panic!("the second constraint is a ladder")
    };
    ordered.gap = f64::NEG_INFINITY;
    rejected(ladder, "gap must be finite");

    let mut step = spec();
    let ConstraintSpec::OrderedLadder(ordered) = &mut step.constraints[1] else {
        panic!("the second constraint is a ladder")
    };
    ordered.grid.points = GridPoints::Stepped {
        over: finstack_quant_curve_fit::GridSpan::Union,
        step: f64::INFINITY,
    };
    rejected(step, "grid step must be finite and positive");
}
