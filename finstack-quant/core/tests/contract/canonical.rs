use std::cell::Cell;
use std::fs;
use std::path::Path;

use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash, to_canonical_bytes};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::{Error, InputError};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::json;
use serde_json::value::RawValue;
use time::macros::date;

#[test]
fn canonical_bytes_sort_map_keys_recursively_without_reordering_arrays() {
    let mut nested_first = IndexMap::new();
    nested_first.insert("z", 2);
    nested_first.insert("a", 1);
    let mut first = IndexMap::new();
    first.insert("outer", nested_first);
    first.insert("array", IndexMap::from([("second", 2), ("first", 1)]));

    let mut nested_second = IndexMap::new();
    nested_second.insert("a", 1);
    nested_second.insert("z", 2);
    let mut second = IndexMap::new();
    second.insert("array", IndexMap::from([("first", 1), ("second", 2)]));
    second.insert("outer", nested_second);

    let first_bytes = to_canonical_bytes(&first).unwrap();
    let second_bytes = to_canonical_bytes(&second).unwrap();

    assert_eq!(first_bytes, second_bytes);
    assert_eq!(
        first_bytes,
        br#"{"array":{"first":1,"second":2},"outer":{"a":1,"z":2}}"#
    );

    let value = json!({"items": [3, 1, 2], "z": 0, "a": 1});
    assert_eq!(
        to_canonical_bytes(&value).unwrap(),
        br#"{"a":1,"items":[3,1,2],"z":0}"#
    );
}

#[test]
fn canonical_bytes_use_compact_serde_json_number_and_string_forms() {
    let value = json!({
        "unicode": "é",
        "float": 1.25,
        "integer": 9007199254740991_i64,
        "escaped": "line\nbreak"
    });

    assert_eq!(
        to_canonical_bytes(&value).unwrap(),
        r#"{"escaped":"line\nbreak","float":1.25,"integer":9007199254740991,"unicode":"é"}"#
            .as_bytes()
    );
}

#[derive(Serialize)]
struct NestedFloat {
    values: Vec<f64>,
}

struct FiniteThenNan {
    serializations: Cell<usize>,
}

impl Serialize for FiniteThenNan {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let serializations = self.serializations.get();
        self.serializations.set(serializations + 1);
        if serializations == 0 {
            serializer.serialize_f64(1.0)
        } else {
            serializer.serialize_f64(f64::NAN)
        }
    }
}

#[derive(Serialize)]
struct RawValueContainer<'a> {
    embedded: &'a RawValue,
    stateful: &'a FiniteThenNan,
}

#[test]
fn canonicalization_rejects_nested_raw_json_before_other_callbacks() {
    let embedded = RawValue::from_string(r#"{"z":2,"a":{"y":1,"x":0}}"#.to_string())
        .expect("raw JSON is valid");
    let stateful = FiniteThenNan {
        serializations: Cell::new(0),
    };

    let result = to_canonical_bytes(&RawValueContainer {
        embedded: &embedded,
        stateful: &stateful,
    });
    assert!(matches!(result, Err(Error::Validation(_))));
    assert_eq!(stateful.serializations.get(), 0);
}

#[test]
fn canonicalization_rejects_non_finite_floats_in_nested_values() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let error = to_canonical_bytes(&NestedFloat {
            values: vec![1.0, value],
        })
        .unwrap_err();

        assert!(matches!(
            error,
            Error::Input(InputError::NonFiniteValue { .. })
        ));
    }
}

#[test]
fn canonicalization_uses_the_single_validated_serialization_result() {
    let value = FiniteThenNan {
        serializations: Cell::new(0),
    };

    let bytes = to_canonical_bytes(&value).unwrap();

    assert_eq!(bytes, b"1.0");
    assert_eq!(value.serializations.get(), 1);
}

#[test]
fn content_hash_has_a_stable_versioned_sha256_fixture() {
    let fixture = json!({"b": [3, 2, 1], "a": "value"});

    assert_eq!(CANONICAL_VERSION, "c2");
    assert_eq!(
        content_hash(&fixture).unwrap(),
        "sha256:592b4a40fbac33f6fb20768943454fde8df73f342eed06f63681766499f668ef"
    );
}

#[test]
fn extension_metadata_participates_in_content_hashes() {
    let first = json!({"id": "A", "meta": {"source": "desk-a"}});
    let second = json!({"id": "A", "meta": {"source": "desk-b"}});

    assert_ne!(
        content_hash(&first).unwrap(),
        content_hash(&second).unwrap()
    );
}

fn market_state_with_tags(tags: &str) -> (Vec<u8>, MarketContextState) {
    let json = format!(
        r#"{{
            "schema_version": 1,
            "curves": [],
            "fx": null,
            "surfaces": [],
            "prices": {{}},
            "series": [],
            "inflation_indices": [],
            "dividends": [],
            "credit_indices": [],
            "fx_delta_vol_surfaces": [],
            "vol_cubes": [],
            "hierarchy": {{
                "roots": [
                    {{
                        "name": "Rates",
                        "node": {{
                            "tags": {tags},
                            "children": [],
                            "targets": []
                        }}
                    }}
                ]
            }}
        }}"#
    );
    let bytes = json.into_bytes();
    MarketContext::from_state_slice(&bytes, &LoadLimits::default()).expect("market state is valid");
    let state = serde_json::from_slice(&bytes).expect("market state deserializes");
    (bytes, state)
}

#[test]
fn market_context_state_has_pinned_canonical_bytes_hash_and_order_invariance() {
    let (_, first) = market_state_with_tags(r#"{"desk":"rates","region":"us"}"#);
    let (_, second) = market_state_with_tags(r#"{"region":"us","desk":"rates"}"#);

    let canonical = to_canonical_bytes(&first).expect("market state canonicalizes");
    let fixture = include_bytes!("../data/canonical/market_context_state.json");
    let fixture = fixture.strip_suffix(b"\n").unwrap_or(fixture);
    assert_eq!(canonical, fixture);
    assert_eq!(
        content_hash(&first).expect("market state hashes"),
        include_str!("../data/canonical/market_context_state.sha256").trim()
    );
    assert_eq!(
        canonical,
        to_canonical_bytes(&second).expect("reverse-order state canonicalizes")
    );
}

#[test]
fn market_state_with_a_curve_and_a_price_has_pinned_canonical_bytes_and_hash() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 15))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.85)])
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert curve")
        .insert_price("SPOT", MarketScalar::unitless(101.25).expect("scalar"));
    let state = MarketContextState::try_from(&market).expect("state");

    // Compact sorted JSON and its SHA-256 in the c2 domain, prepared in Python.
    assert_eq!(
        String::from_utf8(to_canonical_bytes(&state).expect("canonical state")).expect("UTF-8"),
        r#"{"credit_indices":[],"curves":[{"base":"2025-01-15","day_count":"act_365f","extrapolation":"extend","fx_policy":null,"id":"USD-OIS","interp_style":"log_linear","knot_points":[[0.0,1.0],[1.0,0.96],[5.0,0.85]],"rate_calibration":null,"type":"discount"}],"dividends":[],"fx":null,"fx_delta_vol_surfaces":[],"hierarchy":null,"inflation_indices":[],"prices":{"SPOT":{"unitless":101.25}},"schema_version":1,"series":[],"surfaces":[],"vol_cubes":[]}"#
    );
    assert_eq!(
        content_hash(&state).expect("state hash"),
        "sha256:9afd6b8e412b7debaec6d2ab6d214d20e1787b1ce077335de6178945e4803ec8"
    );
}

fn persisted_struct_block<'a>(source: &'a str, type_name: &str) -> &'a str {
    let marker = format!("pub struct {type_name}");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("missing persisted type {type_name}"));
    let tail = &source[start..];
    let end = tail
        .find("\n}")
        .unwrap_or_else(|| panic!("unterminated persisted type {type_name}"));
    &tail[..=end]
}

#[test]
fn persisted_contract_fields_do_not_use_fx_hash_maps() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("core crate is inside workspace");
    let checks = [
        ("core/src/market_data/hierarchy/tree.rs", "HierarchyNode"),
        ("models/src/credit/rating_factors.rs", "RatingFactorTable"),
        (
            "models/src/volatility/arbitrage/types.rs",
            "ArbitrageReport",
        ),
        (
            "core/src/market_data/term_structures/credit_index.rs",
            "CreditIndexData",
        ),
        ("calibration/src/api/schema/envelope.rs", "CalibrationPlan"),
        (
            "valuations/structured-credit/src/structured_credit/types/deal.rs",
            "MarketConditions",
        ),
        (
            "valuations/structured-credit/src/structured_credit/types/waterfall/spec.rs",
            "WaterfallDistribution",
        ),
        (
            "valuations/structured-credit/src/structured_credit/types/waterfall/coverage.rs",
            "CoverageRules",
        ),
        ("margin/src/regulatory/sa_ccr/types.rs", "EadResult"),
        ("margin/src/regulatory/frtb/types.rs", "FrtbSbaResult"),
    ];

    let mut violations = Vec::new();
    for (relative, type_name) in checks {
        let source = fs::read_to_string(workspace.join(relative)).expect("source is readable");
        let block = persisted_struct_block(&source, type_name);
        if block.contains("HashMap<") {
            violations.push(format!("{relative}:{type_name}"));
        }
    }

    assert!(
        violations.is_empty(),
        "serialized FxHashMap fields remain in persisted contract types: {violations:?}"
    );
}

#[test]
fn canonical_c2_independent_literal_vectors() {
    // CORE-NUMERICS-24 independent byte vectors, including signed zero.
    for (input, bytes, digest) in [
        (
            json!(1),
            "1",
            "sha256:68fe447fdd097424ed321c44f359947982a487261dc404579e96738b4efeff79",
        ),
        (
            json!(1.0),
            "1.0",
            "sha256:74eeb9967af2daf657a8278663dc4a35aba72031afd6ead0119c1d5f19329cbd",
        ),
        (
            json!(0.0),
            "0.0",
            "sha256:a3e2eff77f83898e994b08a9a8c53c8ec4b43dd5ff53fe3197a8d0b7beb372e7",
        ),
        (
            json!(-0.0),
            "-0.0",
            "sha256:65dbe1872529c515fa06199fe326a51a05247592b655af4d9ed40361bb4f5bea",
        ),
    ] {
        assert_eq!(to_canonical_bytes(&input).unwrap(), bytes.as_bytes());
        assert_eq!(content_hash(&input).unwrap(), digest);
    }
    let keys = IndexMap::from([("\u{10000}", 2), ("\u{e000}", 1)]);
    assert_eq!(
        to_canonical_bytes(&keys).unwrap(),
        "{\"\u{e000}\":1,\"\u{10000}\":2}".as_bytes()
    );
    let ordinary = json!({"$serde_json::private::Number":"1.00"});
    assert_eq!(
        to_canonical_bytes(&ordinary).unwrap(),
        br#"{"$serde_json::private::Number":"1.00"}"#
    );
}

#[test]
fn canonical_map_key_admission_and_protocol_failures() {
    use serde::ser::SerializeMap;
    enum InvalidMap {
        Float,
        Collision,
        TwoKeys,
        Dangling,
        ValueFirst,
    }
    impl Serialize for InvalidMap {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(Some(usize::MAX))?;
            match self {
                Self::Float => map.serialize_entry(&0.1, &1)?,
                Self::Collision => {
                    map.serialize_entry(&1, &1)?;
                    map.serialize_entry("1", &2)?;
                }
                Self::TwoKeys => {
                    map.serialize_key("a")?;
                    map.serialize_key("b")?;
                    map.serialize_value(&2)?;
                }
                Self::Dangling => map.serialize_key("a")?,
                Self::ValueFirst => map.serialize_value(&2)?,
            }
            map.end()
        }
    }
    for input in [
        InvalidMap::TwoKeys,
        InvalidMap::Dangling,
        InvalidMap::ValueFirst,
    ] {
        assert!(matches!(content_hash(&input), Err(Error::Computation(_))));
    }
    for input in [InvalidMap::Float, InvalidMap::Collision] {
        assert!(matches!(content_hash(&input), Err(Error::Validation(_))));
    }
    assert_eq!(
        to_canonical_bytes(&IndexMap::from([(18446744073709551616u128, true)])).unwrap(),
        br#"{"18446744073709551616":true}"#
    );
}

#[test]
fn canonical_guards_struct_names_duplicates_and_emitted_depth() {
    #[derive(Serialize)]
    #[serde(rename = "$serde_json::private::Number")]
    struct Reserved {
        value: i32,
    }
    #[derive(Serialize)]
    struct Duplicate {
        value: i32,
        #[serde(rename = "value")]
        other: i32,
    }
    assert!(matches!(
        to_canonical_bytes(&Reserved { value: 1 }),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        to_canonical_bytes(&Duplicate { value: 1, other: 2 }),
        Err(Error::Validation(_))
    ));
    let mut nested = json!(true);
    for _ in 0..96 {
        nested = serde_json::Value::Array(vec![nested]);
    }
    assert!(to_canonical_bytes(&nested).is_ok());
    assert!(matches!(
        to_canonical_bytes(&[nested]),
        Err(Error::Validation(_))
    ));
}

#[test]
fn canonical_depth_counts_enum_wrappers_and_ignores_length_hints() {
    #[derive(Serialize)]
    enum Outer {
        Single(serde_json::Value),
        Pair(serde_json::Value, i32),
        Fields { value: serde_json::Value },
    }
    let mut nested = json!(null);
    for _ in 0..95 {
        nested = serde_json::Value::Array(vec![nested]);
    }
    assert!(to_canonical_bytes(&Outer::Single(nested.clone())).is_ok());
    assert!(matches!(
        content_hash(&Outer::Pair(nested.clone(), 0)),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        content_hash(&Outer::Fields { value: nested }),
        Err(Error::Validation(_))
    ));

    struct Hint;
    impl Serialize for Hint {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeSeq;
            let mut values = serializer.serialize_seq(Some(usize::MAX))?;
            values.serialize_element(&1)?;
            values.end()
        }
    }
    assert_eq!(to_canonical_bytes(&Hint).unwrap(), b"[1]");
}
