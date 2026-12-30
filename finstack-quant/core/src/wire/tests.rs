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
    assert!(non_finite_f64::parse_sentinel("nan").is_some_and(f64::is_nan));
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
        " NaN ",
        " INF ",
        " -INF ",
        "NaN",
    ] {
        assert_eq!(non_finite_f64::parse_sentinel(text), None);
        assert!(serde_json::from_value::<NonFiniteHolder>(json!({"value": text})).is_err());
    }
}

#[test]
fn date_schema_and_runtime_require_canonical_calendar_strings() {
    let schema = serde_json::to_value(schemars::schema_for!(DateWire)).expect("schema");
    assert_eq!(schema["type"], "string");
    assert!(schema.get("format").is_none());
    assert!(schema["pattern"].is_string());
    for text in ["0000-02-29", "-0001-01-01", "-9999-01-01", "9999-12-31"] {
        let wire = serde_json::from_value::<DateWire>(json!(text)).unwrap();
        assert_eq!(serde_json::to_value(wire).unwrap(), json!(text));
    }
    for value in [
        json!([2024, 1]),
        json!(20240101),
        json!(" 2024-01-01"),
        json!("-0000-01-01"),
        json!("+2024-01-01"),
        json!("2023-02-29"),
    ] {
        assert!(serde_json::from_value::<DateWire>(value).is_err());
    }
    let event = json!({"reference_month":[2024,1],"value":100.0,"available_on":"2024-02-01"});
    assert!(
        serde_json::from_value::<crate::market_data::scalars::InflationObservation>(event).is_err()
    );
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

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Basis {
    CashflowDate,
    PeriodEnd,
    #[serde(rename = "a_label_long_enough_to_spill_past_the_sixty_four_byte_stack_buffer")]
    Long,
}

const LONG_LABEL: &str = "a_label_long_enough_to_spill_past_the_sixty_four_byte_stack_buffer";

#[test]
fn serde_parse_reports_invalid_labels_with_expected_variants() {
    assert_eq!(
        serde_parse::<Basis>("period_end").expect("known label"),
        Basis::PeriodEnd
    );
    let Err(crate::Error::Validation(message)) = serde_parse::<Basis>("PeriodEnd") else {
        panic!("labels are case-sensitive");
    };
    assert!(
        message.starts_with("invalid value \"PeriodEnd\": unknown variant `PeriodEnd`"),
        "{message}"
    );
    assert!(message.contains("`cashflow_date`"), "{message}");

    assert_eq!(
        serde_parse_with_context::<Basis>("unknown basis", " Cashflow_Date ", "cashflow_date")
            .expect("caller-normalized label"),
        Basis::CashflowDate
    );
    let Err(crate::Error::Validation(message)) =
        serde_parse_with_context::<Basis>("unknown basis", " Monthly ", "monthly")
    else {
        panic!("unknown label must fail");
    };
    assert!(
        message.starts_with("unknown basis ' Monthly ': unknown variant `monthly`"),
        "{message}"
    );
}

#[test]
fn ascii_lowercase_parsers_trim_and_fold_case_on_every_path() {
    assert_eq!(
        serde_parse_ascii_lowercase::<Basis>("  period_end\t").expect("already lowercase"),
        Basis::PeriodEnd
    );
    assert_eq!(
        serde_parse_ascii_lowercase::<Basis>(" CashFlow_Date ").expect("stack fold"),
        Basis::CashflowDate
    );
    let long_upper = LONG_LABEL.to_ascii_uppercase();
    assert!(long_upper.len() > 64);
    assert_eq!(
        serde_parse_ascii_lowercase::<Basis>(&long_upper).expect("heap fold"),
        Basis::Long
    );
    let Err(crate::Error::Validation(message)) =
        serde_parse_ascii_lowercase::<Basis>(" Quarterly ")
    else {
        panic!("unknown label must fail");
    };
    assert!(
        message.starts_with("invalid value \"quarterly\""),
        "folded label is reported: {message}"
    );

    assert_eq!(
        serde_parse_ascii_lowercase_with_context::<Basis>("basis", "period_end")
            .expect("already lowercase"),
        Basis::PeriodEnd
    );
    assert_eq!(
        serde_parse_ascii_lowercase_with_context::<Basis>("basis", "\tPERIOD_END ")
            .expect("stack fold"),
        Basis::PeriodEnd
    );
    assert_eq!(
        serde_parse_ascii_lowercase_with_context::<Basis>("basis", &format!(" {long_upper} "))
            .expect("heap fold"),
        Basis::Long
    );
    let unknown_long = format!("{long_upper}_X");
    let Err(crate::Error::Validation(message)) =
        serde_parse_ascii_lowercase_with_context::<Basis>("unknown basis", &unknown_long)
    else {
        panic!("unknown long label must fail");
    };
    assert!(
        message.starts_with(&format!(
            "unknown basis '{unknown_long}': unknown variant `"
        )),
        "caller input is quoted unchanged: {message}"
    );
}

struct CollectedLabel;

impl Serialize for CollectedLabel {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{}-{}", "usd", 3))
    }
}

struct FailingLabel;

impl Serialize for FailingLabel {
    fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("label unavailable"))
    }
}

#[derive(Serialize)]
struct Wrapped(&'static str);

#[test]
fn serde_label_reads_string_like_serde_forms() {
    assert_eq!(serde_label(&Basis::PeriodEnd).expect("unit"), "period_end");
    assert_eq!(serde_label(&'x').expect("char"), "x");
    assert_eq!(serde_label(&Wrapped("inner")).expect("newtype"), "inner");
    assert_eq!(serde_label(&Some("present")).expect("some"), "present");
    assert_eq!(serde_label(&CollectedLabel).expect("collect_str"), "usd-3");

    assert!(matches!(
        serde_label(&FailingLabel),
        Err(crate::Error::Internal(ref msg)) if msg == "label unavailable"
    ));
    assert!(matches!(
        serde_label(&true),
        Err(crate::Error::Internal(ref msg)) if msg == "expected a string serde form, got true"
    ));
    assert!(matches!(
        serde_label(&None::<&str>),
        Err(crate::Error::Internal(ref msg)) if msg == "expected a string serde form, got null"
    ));
    let tuple_keys = std::collections::BTreeMap::from([((1_u8, 2_u8), 3_u8)]);
    assert!(matches!(
        serde_label(&tuple_keys),
        Err(crate::Error::Internal(_))
    ));
}

#[test]
fn serde_label_reads_collected_numbers_and_four_byte_chars() {
    struct Number;

    impl Serialize for Number {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(&42)
        }
    }

    assert_eq!(serde_label(&Number).expect("collected number"), "42");
    assert_eq!(serde_label(&'🦀').expect("four-byte char"), "🦀");
}

#[test]
fn parse_json_prefixes_errors_with_context() {
    let parsed: std::collections::BTreeMap<String, Basis> =
        parse_json(r#"{"basis": "period_end"}"#, "Invalid basis JSON").expect("valid json");
    assert_eq!(parsed["basis"], Basis::PeriodEnd);

    let Err(crate::Error::Validation(message)) =
        parse_json::<Basis>(r#""weekly""#, "Invalid basis JSON")
    else {
        panic!("unknown variant must fail");
    };
    assert!(
        message.starts_with("Invalid basis JSON: unknown variant `weekly`"),
        "{message}"
    );
    let Err(crate::Error::Validation(message)) = parse_json::<Basis>("{", "Invalid basis JSON")
    else {
        panic!("malformed json must fail");
    };
    assert!(
        message.starts_with("Invalid basis JSON: JSON parse error") && message.contains("EOF"),
        "{message}"
    );
}

#[test]
fn typed_wire_checks_original_tokens_before_json_value_materialization() {
    for bad in [
        r#"{"a":1,"\u0061":2}"#,
        "18446744073709551616",
        "-9223372036854775809",
    ] {
        assert!(parse_json::<serde_json::Value>(bad, "wire").is_err());
    }
    assert_eq!(
        parse_json::<serde_json::Value>("18446744073709551615", "wire").unwrap(),
        json!(u64::MAX)
    );
}

#[test]
fn merge_json_merges_objects_and_replaces_everything_else() {
    let mut base = json!({
        "keep": 1,
        "nested": {"a": 1, "b": {"c": 2}, "list": [1, 2]},
        "scalar": "old",
        "nulled": {"x": 1}
    });
    merge_json(
        &mut base,
        &json!({
            "nested": {"b": {"d": 3}, "list": [9], "new": true},
            "scalar": {"now": "object"},
            "nulled": null,
            "added": [1]
        }),
    );
    assert_eq!(
        base,
        json!({
            "keep": 1,
            "nested": {"a": 1, "b": {"c": 2, "d": 3}, "list": [9], "new": true},
            "scalar": {"now": "object"},
            "nulled": null,
            "added": [1]
        })
    );

    let mut scalar = json!(5);
    merge_json(&mut scalar, &json!({"k": "v"}));
    assert_eq!(scalar, json!({"k": "v"}));
}

#[test]
fn serde_default_helpers_return_documented_defaults() {
    assert!(default_true());
    assert_eq!(stub_short_front(), crate::dates::StubKind::ShortFront);
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct SeedCarrier {
    #[serde(with = "super::seed")]
    #[schemars(with = "super::SeedWire")]
    seed: u64,
    #[serde(default, with = "super::optional_seed")]
    #[schemars(with = "Option<super::SeedWire>")]
    replay: Option<u64>,
}

#[test]
fn seeds_are_canonical_decimal_strings_and_never_json_numbers() {
    let full = SeedCarrier {
        seed: u64::MAX,
        replay: Some(9_007_199_254_740_993),
    };
    let text = serde_json::to_string(&full).expect("serialize");
    assert_eq!(
        text,
        r#"{"seed":"18446744073709551615","replay":"9007199254740993"}"#
    );
    assert_eq!(
        serde_json::from_str::<SeedCarrier>(&text).expect("restore"),
        full
    );

    // An omitted optional seed and an explicit null both restore `None`.
    for text in [r#"{"seed":"0"}"#, r#"{"seed":"0","replay":null}"#] {
        let restored = serde_json::from_str::<SeedCarrier>(text).expect("optional seed");
        assert_eq!(
            restored,
            SeedCarrier {
                seed: 0,
                replay: None
            }
        );
    }
    assert_eq!(
        serde_json::to_string(&SeedCarrier {
            seed: 0,
            replay: None
        })
        .expect("serialize"),
        r#"{"seed":"0","replay":null}"#
    );

    for rejected in [
        r#"{"seed":42}"#,
        r#"{"seed":"042"}"#,
        r#"{"seed":"+42"}"#,
        r#"{"seed":" 42"}"#,
        r#"{"seed":"4e1"}"#,
        r#"{"seed":""}"#,
        r#"{"seed":"-1"}"#,
        r#"{"seed":"18446744073709551616"}"#,
        r#"{"seed":"1","replay":7}"#,
    ] {
        assert!(
            serde_json::from_str::<SeedCarrier>(rejected).is_err(),
            "{rejected} must be rejected"
        );
    }
}

#[test]
fn seed_schema_is_a_digit_string_and_keeps_an_optional_seed_optional() {
    let schema = serde_json::to_value(schemars::schema_for!(SeedCarrier)).expect("schema");
    assert_eq!(schema["required"], serde_json::json!(["seed"]));
    let seed = &schema["properties"]["seed"];
    let seed = seed
        .get("$ref")
        .and_then(serde_json::Value::as_str)
        .and_then(|reference| reference.strip_prefix("#/$defs/"))
        .map_or(seed, |name| &schema["$defs"][name]);
    assert_eq!(seed["type"], "string");
    assert_eq!(seed["pattern"], "^(?:0|[1-9][0-9]{0,19})$");
    assert!(seed.get("format").is_none());
}

#[test]
fn non_finite_numeric_tokens_and_direct_finite_arm_bypasses_fail() {
    for invalid in [json!({"nan": null}), json!({"inf": null}), json!(" NAN ")] {
        assert!(serde_json::from_value::<FiniteOrNanWire>(invalid.clone()).is_err());
        assert!(serde_json::from_value::<NonFiniteF64Wire>(invalid).is_err());
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(serde_json::to_value(NonFiniteF64Wire::Finite(value)).is_err());
        assert!(serde_json::to_value(FiniteOrNanWire::Finite(value)).is_err());
        let raw = serde::de::value::F64Deserializer::<serde::de::value::Error>::new(value);
        assert!(non_finite_f64::deserialize(raw).is_err());
        assert!(<FiniteOrNanWire as serde::Deserialize>::deserialize(raw).is_err());
        assert!(<NonFiniteF64Wire as serde::Deserialize>::deserialize(raw).is_err());
    }
}

#[test]
fn counts_have_symmetric_integer_token_limits() {
    #[derive(serde::Deserialize, Serialize)]
    struct Counts {
        #[serde(with = "count")]
        n: usize,
        #[serde(with = "counts")]
        items: Vec<usize>,
        #[serde(with = "signed_count")]
        days: i64,
    }
    let accepted = r#"{"n":4294967295,"items":[0,4294967295],"days":-2147483648}"#;
    let result: Counts = serde_json::from_str(accepted).unwrap();
    assert_eq!(serde_json::to_string(&result).unwrap(), accepted);
    for rejected in [
        r#"{"n":4294967296,"items":[],"days":1}"#,
        r#"{"n":3.0,"items":[],"days":1}"#,
        r#"{"n":3,"items":[4294967296],"days":1}"#,
        r#"{"n":3,"items":[3e0],"days":1}"#,
        r#"{"n":3,"items":[],"days":2147483648}"#,
        r#"{"n":3,"items":[],"days":-2147483649}"#,
        r#"{"n":3,"items":[],"days":1.0}"#,
    ] {
        assert!(serde_json::from_str::<Counts>(rejected).is_err());
    }
}
