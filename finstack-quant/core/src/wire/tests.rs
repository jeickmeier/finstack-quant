use super::*;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::json;

#[derive(serde::Serialize, serde::Deserialize, Debug)]
struct NonFiniteHolder {
    #[serde(with = "super::non_finite_f64")]
    value: f64,
}

#[test]
fn non_finite_f64_round_trips_infinities() {
    // serde_json writes these as `null` and then refuses to read `null`
    // back as an f64, so a ratio documented to reach `+inf` used to lose
    // its value on to_json/from_json.
    for (value, expected_json) in [
        (f64::INFINITY, json!({"value": "inf"})),
        (f64::NEG_INFINITY, json!({"value": "-inf"})),
    ] {
        let holder = NonFiniteHolder { value };
        let encoded = serde_json::to_value(&holder).expect("serialize");
        assert_eq!(encoded, expected_json);
        let decoded: NonFiniteHolder = serde_json::from_value(encoded).expect("deserialize");
        assert_eq!(decoded.value, value);
    }
}

#[test]
fn non_finite_f64_round_trips_nan_and_finite() {
    let nan: NonFiniteHolder =
        serde_json::from_value(serde_json::to_value(NonFiniteHolder { value: f64::NAN }).unwrap())
            .expect("nan");
    assert!(nan.value.is_nan());

    let finite: NonFiniteHolder = serde_json::from_value(json!({"value": 1.5})).expect("finite");
    assert_eq!(finite.value, 1.5);
    // Finite values stay ordinary JSON numbers, so the wire format is
    // unchanged for every payload that never hit a zero denominator.
    assert_eq!(
        serde_json::to_value(NonFiniteHolder { value: 1.5 }).unwrap(),
        json!({"value": 1.5})
    );
}

#[test]
fn non_finite_f64_rejects_null() {
    // `null` is not a value this adapter ever emits; accepting it would
    // silently turn a missing field into NaN.
    assert!(serde_json::from_value::<NonFiniteHolder>(json!({"value": null})).is_err());
}

#[test]
fn non_finite_f64_rejects_unknown_sentinel() {
    assert!(serde_json::from_value::<NonFiniteHolder>(json!({"value": "huge"})).is_err());
}

#[test]
fn parse_sentinel_inverts_serialize() {
    for value in [f64::INFINITY, f64::NEG_INFINITY] {
        let encoded = serde_json::to_value(NonFiniteHolder { value }).expect("serialize");
        let text = encoded["value"].as_str().expect("sentinel string");
        assert_eq!(non_finite_f64::parse_sentinel(text), Some(value));
    }
    assert!(non_finite_f64::parse_sentinel(" NaN ").is_some_and(f64::is_nan));
    assert_eq!(non_finite_f64::parse_sentinel("huge"), None);
}

#[test]
fn non_finite_sentinel_parser_rejects_retired_names() {
    for text in [
        "+inf",
        "infinity",
        "+infinity",
        "-infinity",
        " Infinity ",
        " INF INITY ",
    ] {
        assert_eq!(non_finite_f64::parse_sentinel(text), None);
        assert!(serde_json::from_value::<NonFiniteHolder>(json!({"value": text})).is_err());
    }
    assert_eq!(non_finite_f64::parse_sentinel(" INF "), Some(f64::INFINITY));
    assert_eq!(
        non_finite_f64::parse_sentinel(" -INF "),
        Some(f64::NEG_INFINITY)
    );
}

#[test]
fn date_schema_has_date_format() {
    let schema = serde_json::to_value(schemars::schema_for!(DateWire)).expect("schema");
    assert_eq!(schema["type"], "string");
    assert_eq!(schema["format"], "date");
}

#[test]
fn non_finite_wire_schema_lists_exactly_the_serialized_sentinels() {
    let schema = serde_json::to_value(schemars::schema_for!(NonFiniteF64Wire)).expect("schema");
    let sentinel = &schema["$defs"]["NonFiniteSentinel"];
    let mut spellings: Vec<String> = sentinel["oneOf"]
        .as_array()
        .map(|variants| {
            variants
                .iter()
                .map(|variant| variant["const"].as_str().expect("const").to_string())
                .collect()
        })
        .or_else(|| {
            sentinel["enum"].as_array().map(|values| {
                values
                    .iter()
                    .map(|value| value.as_str().expect("string").to_string())
                    .collect()
            })
        })
        .expect("sentinel spellings");
    spellings.sort();
    assert_eq!(spellings, ["-inf", "inf", "nan"]);
    for value in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let wire = serde_json::to_value(NonFiniteF64Wire::from(value)).expect("serialize");
        let adapter = serde_json::to_value(NonFiniteHolder { value }).expect("serialize");
        assert_eq!(adapter["value"], wire, "adapter and wire type agree");
        assert!(spellings.iter().any(|spelling| wire == json!(spelling)));
    }
    assert_eq!(
        serde_json::to_value(NonFiniteF64Wire::from(1.5)).expect("serialize"),
        json!(1.5)
    );
}

#[test]
fn decimal_wire_is_string_only() {
    let decimal: DecimalWire = serde_json::from_value(json!("-1.25e+2")).expect("decimal");
    assert_eq!(decimal.0, Decimal::new(-125, 0));
    assert!(serde_json::from_value::<DecimalWire>(json!(1.25)).is_err());

    let schema = serde_json::to_value(schemars::schema_for!(DecimalWire)).expect("schema");
    assert_eq!(schema["type"], "string");
    assert_eq!(
        schema["pattern"],
        r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$"
    );
}

#[test]
fn schema_version_accepts_only_numeric_one() {
    assert_eq!(
        serde_json::from_value::<SchemaVersion>(json!(1)).expect("v1"),
        SchemaVersion::CURRENT
    );
    assert!(serde_json::from_value::<SchemaVersion>(json!(0)).is_err());
    assert!(serde_json::from_value::<SchemaVersion>(json!(2)).is_err());
    assert!(serde_json::from_value::<SchemaVersion>(json!("1")).is_err());
    assert_eq!(
        serde_json::to_value(SchemaVersion::CURRENT).expect("serialize v1"),
        json!(1)
    );

    let schema = serde_json::to_value(schemars::schema_for!(SchemaVersion)).expect("schema");
    assert_eq!(schema["minimum"], 1);
    assert_eq!(schema["maximum"], 1);
}

#[test]
fn bounded_numeric_wires_match_runtime_contracts() {
    for invalid in [json!(0.0), json!(-1.0)] {
        assert!(serde_json::from_value::<PositiveF64Wire>(invalid).is_err());
    }
    assert_eq!(
        serde_json::from_value::<PositiveF64Wire>(json!(0.5))
            .expect("positive")
            .into_inner(),
        0.5
    );

    for invalid in [json!(0.0), json!(1.0), json!(-0.1), json!(1.1)] {
        assert!(serde_json::from_value::<OpenUnitIntervalF64Wire>(invalid).is_err());
    }
    for invalid in [json!(-0.1), json!(1.1)] {
        assert!(serde_json::from_value::<ClosedUnitIntervalF64Wire>(invalid).is_err());
    }
    assert!(serde_json::from_value::<NonNegativeF64Wire>(json!(-0.1)).is_err());
    for invalid in [json!(-1.1), json!(1.1)] {
        assert!(serde_json::from_value::<CorrelationWire>(invalid).is_err());
    }
    for invalid in [json!(-100.1), json!(100.1)] {
        assert!(serde_json::from_value::<PercentageQuantityWire>(invalid).is_err());
    }

    let positive =
        serde_json::to_value(schemars::schema_for!(PositiveF64Wire)).expect("positive schema");
    assert_eq!(positive["exclusiveMinimum"], 0.0);
    let probability = serde_json::to_value(schemars::schema_for!(OpenUnitIntervalF64Wire))
        .expect("probability schema");
    assert_eq!(probability["exclusiveMinimum"], 0.0);
    assert_eq!(probability["exclusiveMaximum"], 1.0);
    let closed_probability = serde_json::to_value(schemars::schema_for!(ClosedUnitIntervalF64Wire))
        .expect("closed probability schema");
    assert_eq!(closed_probability["minimum"], 0.0);
    assert_eq!(closed_probability["maximum"], 1.0);
    let non_negative = serde_json::to_value(schemars::schema_for!(NonNegativeF64Wire))
        .expect("non-negative schema");
    assert_eq!(non_negative["minimum"], 0.0);
    let correlation =
        serde_json::to_value(schemars::schema_for!(CorrelationWire)).expect("correlation schema");
    assert_eq!(correlation["minimum"], -1.0);
    assert_eq!(correlation["maximum"], 1.0);
    let percentage = serde_json::to_value(schemars::schema_for!(PercentageQuantityWire))
        .expect("percentage schema");
    assert_eq!(percentage["minimum"], -100.0);
    assert_eq!(percentage["maximum"], 100.0);
}

#[test]
fn serde_tag_reads_unit_and_data_variants() {
    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    enum Shape {
        Constant,
        InversePower { exponent: f64 },
    }

    assert_eq!(serde_tag(&Shape::Constant).expect("unit tag"), "constant");
    assert_eq!(
        serde_tag(&Shape::InversePower { exponent: 2.0 }).expect("data tag"),
        "inverse_power"
    );
    assert_eq!(serde_label(&Shape::Constant).expect("label"), "constant");
    assert!(serde_label(&Shape::InversePower { exponent: 2.0 }).is_err());
}

#[test]
fn serde_tag_rejects_untagged_forms() {
    assert!(serde_tag(&1.5_f64).is_err());
    assert!(serde_tag(&json!({})).is_err());
    assert!(serde_tag(&json!({"a": 1, "b": 2})).is_err());
}

#[test]
fn serde_label_handles_raw_value_strings_and_128bit_integers() {
    let raw_str =
        serde_json::value::RawValue::from_string("\"hello\"".to_string()).expect("valid json");
    assert_eq!(serde_label(&raw_str).expect("raw json string"), "hello");

    let raw_num = serde_json::value::RawValue::from_string("123".to_string()).expect("valid json");
    assert!(matches!(
        serde_label(&raw_num),
        Err(crate::Error::Internal(ref msg)) if msg == "expected a string serde form, got 123"
    ));

    assert!(matches!(
        serde_label(&123_i128),
        Err(crate::Error::Internal(ref msg)) if msg == "expected a string serde form, got 123"
    ));
    assert!(matches!(
        serde_label(&123_u128),
        Err(crate::Error::Internal(ref msg)) if msg == "expected a string serde form, got 123"
    ));
    assert!(matches!(
        serde_label(&i128::MAX),
        Err(crate::Error::Internal(ref msg)) if msg == "number out of range"
    ));
}

#[test]
fn finite_or_nan_json_round_trips_exactly_numbers_and_lowercase_nan() {
    for value in [
        json!(-f64::MAX),
        json!(-1.0),
        json!(0.0),
        json!(f64::from_bits(1)),
        json!(f64::MAX),
        json!("nan"),
    ] {
        let decoded: FiniteOrNanWire =
            serde_json::from_value(value.clone()).expect("admitted wire value");
        assert_eq!(
            serde_json::to_value(decoded).expect("wire round trip"),
            value
        );
    }
    assert_eq!(
        serde_json::to_value(NanSentinel::Nan).expect("undefined sentinel"),
        json!("nan")
    );
    for value in [
        json!("inf"),
        json!("-inf"),
        json!("NaN"),
        json!(" nan "),
        json!("infinity"),
        json!("undefined"),
        json!("0.5"),
        json!(null),
        json!(true),
        json!([]),
        json!({}),
    ] {
        assert!(
            serde_json::from_value::<FiniteOrNanWire>(value.clone()).is_err(),
            "rejected wire value: {value}"
        );
    }
    assert!(serde_json::from_str::<FiniteOrNanWire>("1e999").is_err());
}

#[cfg(feature = "jsonschema-validate")]
fn assert_finite_or_nan_schema<T>(accepted: &[serde_json::Value], rejected: &[serde_json::Value])
where
    T: serde::Serialize + serde::de::DeserializeOwned + schemars::JsonSchema,
{
    let schema = serde_json::to_value(schemars::schema_for!(T)).expect("derived schema");
    let validator = jsonschema::validator_for(&schema).expect("valid derived schema");
    for value in accepted {
        assert!(validator.is_valid(value), "schema admits {value}");
        let decoded: T = serde_json::from_value(value.clone()).expect("serde agrees with schema");
        assert_eq!(
            serde_json::to_value(decoded).expect("wire round trip"),
            *value
        );
    }
    for value in rejected {
        assert!(!validator.is_valid(value), "schema rejects {value}");
        assert!(
            serde_json::from_value::<T>(value.clone()).is_err(),
            "serde rejects {value}"
        );
    }
}

#[test]
#[cfg(feature = "jsonschema-validate")]
fn finite_or_nan_schema_preserves_bounded_numeric_domains() {
    let invalid_sentinels = [
        json!("inf"),
        json!("-inf"),
        json!(null),
        json!("NaN"),
        json!("missing"),
    ];
    assert_finite_or_nan_schema::<FiniteOrNanWire>(
        &[
            json!(-f64::MAX),
            json!(0.0),
            json!(f64::from_bits(1)),
            json!(f64::MAX),
            json!("nan"),
        ],
        &invalid_sentinels,
    );
    let mut outside_probability = invalid_sentinels.to_vec();
    outside_probability.extend([json!(-f64::EPSILON), json!(1.0 + f64::EPSILON)]);
    assert_finite_or_nan_schema::<FiniteOrNanWire<ClosedUnitIntervalF64Wire>>(
        &[json!(0.0), json!(0.5), json!(1.0), json!("nan")],
        &outside_probability,
    );
    let mut outside_nonnegative = invalid_sentinels.to_vec();
    outside_nonnegative.push(json!(-f64::from_bits(1)));
    assert_finite_or_nan_schema::<FiniteOrNanWire<NonNegativeF64Wire>>(
        &[
            json!(0.0),
            json!(f64::from_bits(1)),
            json!(f64::MAX),
            json!("nan"),
        ],
        &outside_nonnegative,
    );
    for value in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        assert!(ClosedUnitIntervalF64Wire::try_from(value).is_err());
        assert!(NonNegativeF64Wire::try_from(value).is_err());
    }
}

#[test]
#[cfg(feature = "jsonschema-validate")]
fn finite_or_nan_sequence_schema_applies_the_item_contract() {
    assert_finite_or_nan_schema::<Vec<FiniteOrNanWire>>(
        &[json!([]), json!([0.0, "nan", -3.0])],
        &[
            json!(["inf"]),
            json!(["-inf"]),
            json!([null]),
            json!([["nan"]]),
            json!("nan"),
        ],
    );
}

#[test]
fn finite_or_nan_generic_schema_names_are_independent_of_registration_order() {
    use schemars::{JsonSchema, SchemaGenerator};

    type Probability = FiniteOrNanWire<ClosedUnitIntervalF64Wire>;
    type Nonnegative = FiniteOrNanWire<NonNegativeF64Wire>;

    assert_eq!(
        Probability::schema_name(),
        "FiniteOrNanWireForClosedUnitIntervalF64Wire"
    );
    assert_eq!(
        Nonnegative::schema_name(),
        "FiniteOrNanWireForNonNegativeF64Wire"
    );
    assert_ne!(
        Probability::schema_name(),
        FiniteOrNanWire::<f64>::schema_name()
    );

    let mut forward = SchemaGenerator::default();
    let probability_forward = forward.subschema_for::<Probability>();
    let nonnegative_forward = forward.subschema_for::<Nonnegative>();
    let unrestricted_forward = forward.subschema_for::<FiniteOrNanWire>();

    let mut reverse = SchemaGenerator::default();
    let unrestricted_reverse = reverse.subschema_for::<FiniteOrNanWire>();
    let nonnegative_reverse = reverse.subschema_for::<Nonnegative>();
    let probability_reverse = reverse.subschema_for::<Probability>();

    assert_ne!(probability_forward, nonnegative_forward);
    assert_eq!(probability_forward, probability_reverse);
    assert_eq!(nonnegative_forward, nonnegative_reverse);
    assert_eq!(unrestricted_forward, unrestricted_reverse);
    assert_eq!(forward.definitions(), reverse.definitions());
}
