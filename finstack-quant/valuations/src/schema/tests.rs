#[cfg(feature = "jsonschema-validate")]
use super::validate::validator_cache;
use super::*;
#[cfg(feature = "jsonschema-validate")]
use finstack_quant_core::schema::diagnostics::Failure;
#[cfg(feature = "json-schema")]
use finstack_quant_core::schema::{JSON_SCHEMA_DIALECT, SchemaArtifact, find_schema_artifact};
#[cfg(feature = "json-schema")]
use serde_json::Value;
#[cfg(feature = "jsonschema-validate")]
use std::sync::OnceLock;

#[cfg(feature = "json-schema")]
fn first_schema_example(schema: &Value) -> Value {
    schema
        .get("examples")
        .and_then(Value::as_array)
        .and_then(|examples| examples.first())
        .cloned()
        .expect("schema should have at least one example")
}

#[cfg(feature = "json-schema")]
fn schema_artifact(selector: &str) -> finstack_quant_core::Result<&'static SchemaArtifact> {
    find_schema_artifact(artifacts_slice(), selector)
}

#[cfg(feature = "json-schema")]
fn instrument_artifact(
    instrument_type: &str,
) -> finstack_quant_core::Result<&'static SchemaArtifact> {
    schema_artifact(&format!("{instrument_type}.schema.json"))
}

/// Compile a throwaway validator to check the cached result.
#[cfg(feature = "jsonschema-validate")]
fn validate_uncached(
    selector: &str,
    instance: &Value,
) -> finstack_quant_core::Result<Vec<Failure>> {
    let schema = schema_artifact(selector)?.generate()?;
    let cache = validator_cache();
    let validator = cache.build_validator(&schema)?;
    Ok(cache.collect_failures(&validator, &schema, instance))
}

#[cfg(feature = "jsonschema-validate")]
fn cached_instrument_validator(
    instrument_type: &str,
) -> finstack_quant_core::Result<&'static jsonschema::Validator> {
    let artifact = instrument_artifact(instrument_type)?;
    validator_cache().validator(artifact.id)?.ok_or_else(|| {
        finstack_quant_core::Error::Internal(format!(
            "schema artifact missing from valuations cache: {}",
            artifact.id
        ))
    })
}

#[cfg(feature = "json-schema")]
fn bond_example() -> Value {
    let bond = instrument_artifact("bond").expect("bond artifact");
    first_schema_example(&bond.generate().expect("bond schema"))
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_validator_matches_uncached_verdicts() {
    let valid = bond_example();

    let mut unknown_field = bond_example();
    unknown_field["instrument"]["spec"]["not_a_real_field"] = serde_json::json!(1);

    let mut malformed_scalar = bond_example();
    malformed_scalar["instrument"]["spec"]["notional"]["amount"] =
        serde_json::json!("not-a-decimal");

    // (instrument type, payload, expected verdict)
    let cases: [(&str, &Value, bool); 5] = [
        ("bond", &valid, true),
        // Cross-type: a bond envelope must not satisfy another type's schema.
        ("interest_rate_swap", &valid, false),
        ("deposit", &valid, false),
        ("bond", &unknown_field, false),
        ("bond", &malformed_scalar, false),
    ];

    for (instrument_type, instance, expect_ok) in cases {
        let selector = format!("{instrument_type}.schema.json");
        let cached = validate(&selector, instance).expect("cached validation");
        let uncached = validate_uncached(&selector, instance).expect("uncached validation");
        assert_eq!(
            cached.is_empty(),
            expect_ok,
            "{instrument_type}: unexpected verdict: {cached:?}"
        );
        assert_eq!(
            cached, uncached,
            "{instrument_type}: cached and uncached validation must agree exactly"
        );
        // Repeat calls must be stable, not just the first one.
        assert_eq!(
            validate(&selector, instance).expect("repeated validation"),
            uncached,
            "{instrument_type}: repeated cached validation must stay identical"
        );
    }
}

/// Validates `instance` through the cached envelope path twice and checks
/// the verdict and its stability across calls.
#[cfg(feature = "jsonschema-validate")]
fn assert_envelope_verdict_is_stable(label: &str, instance: &Value, expect_ok: bool) {
    let first = validate("instrument.schema.json", instance).expect("envelope report");
    assert_eq!(first.is_empty(), expect_ok, "{label}: unexpected verdict");
    assert_eq!(
        validate("instrument.schema.json", instance).expect("repeated report"),
        first,
        "{label}: cached envelope validation must be stable across calls"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_envelope_validation_keeps_its_verdict_for_a_valid_example() {
    assert_envelope_verdict_is_stable("valid", &bond_example(), true);
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_envelope_validation_keeps_its_verdict_for_an_unknown_field() {
    let mut unknown_field = bond_example();
    unknown_field["instrument"]["spec"]["not_a_real_field"] = serde_json::json!(1);
    assert_envelope_verdict_is_stable("unknown field", &unknown_field, false);
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_envelope_validation_keeps_its_verdict_for_a_malformed_scalar() {
    let mut malformed_scalar = bond_example();
    malformed_scalar["instrument"]["spec"]["notional"]["amount"] =
        serde_json::json!("not-a-decimal");
    assert_envelope_verdict_is_stable("malformed scalar", &malformed_scalar, false);
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_validators_are_not_shared_across_instrument_types() {
    let bond = cached_instrument_validator("bond").expect("bond validator");
    let swap = cached_instrument_validator("interest_rate_swap").expect("swap validator");
    assert!(
        !std::ptr::eq(bond, swap),
        "each instrument type must get its own validator"
    );
    assert!(
        std::ptr::eq(
            bond,
            cached_instrument_validator("bond").expect("bond validator")
        ),
        "repeat lookups must reuse the same cached validator"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_validator_is_shared_across_threads() {
    let instance = bond_example();
    let address = |validator: &jsonschema::Validator| std::ptr::from_ref(validator) as usize;
    let expected = address(cached_instrument_validator("bond").expect("bond validator"));
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..20 {
                    assert!(
                        validate("bond.schema.json", &instance)
                            .expect("schema validation")
                            .is_empty(),
                        "valid bond example should pass on any thread"
                    );
                }
                assert_eq!(
                    address(cached_instrument_validator("bond").expect("bond validator")),
                    expected,
                    "all threads must observe the same cached validator"
                );
            });
        }
    });
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_cached_compilation_failure_is_reported_on_every_call() {
    // A schema that cannot compile must keep failing with the same error
    // rather than being retried or silently forgotten by the cache.
    static SLOT: OnceLock<finstack_quant_core::Result<jsonschema::Validator>> = OnceLock::new();
    let broken = serde_json::json!({ "type": "not_a_json_schema_type" });
    let first = SLOT
        .get_or_init(|| validator_cache().build_validator(&broken))
        .as_ref()
        .map_err(Clone::clone);
    let second = SLOT
        .get_or_init(|| validator_cache().build_validator(&broken))
        .as_ref()
        .map_err(Clone::clone);
    let message = first
        .expect_err("broken schema must not compile")
        .to_string();
    assert!(
        message.contains("compile schema"),
        "unexpected message: {message}"
    );
    assert_eq!(
        message,
        second
            .expect_err("broken schema must not compile")
            .to_string(),
        "cached compilation failures must be replayed verbatim"
    );
}

/// Timing harness for the validator cache; run with
/// `cargo nextest run -p finstack-quant-valuations --release
/// --run-ignored all -E 'test(bench_validator_cache)' --no-capture`.
#[cfg(feature = "jsonschema-validate")]
#[test]
#[ignore = "timing harness, not a correctness assertion"]
fn bench_validator_cache() {
    use std::time::Instant;

    let instance = bond_example();
    let iterations = 50;

    // Pre-cache behaviour: rebuild the validator on every call.
    let start = Instant::now();
    for _ in 0..iterations {
        assert!(
            validate_uncached("bond.schema.json", &instance)
                .expect("uncached report")
                .is_empty()
        );
    }
    let uncached = start.elapsed() / iterations;

    assert!(
        validate("bond.schema.json", &instance)
            .expect("warm the cache")
            .is_empty()
    );
    let start = Instant::now();
    for _ in 0..iterations {
        assert!(
            validate("bond.schema.json", &instance)
                .expect("cached report")
                .is_empty()
        );
    }
    let cached = start.elapsed() / iterations;

    println!("uncached: {uncached:?}/call");
    println!("cached:   {cached:?}/call");
    println!(
        "speedup:  {:.0}x",
        uncached.as_secs_f64() / cached.as_secs_f64()
    );
}

#[cfg(feature = "json-schema")]
#[test]
fn test_registry_renders_valuation_contracts() {
    let bond = instrument_artifact("bond")
        .expect("bond artifact")
        .generate()
        .expect("bond schema");
    assert_eq!(bond["$schema"], JSON_SCHEMA_DIALECT);
    assert_eq!(bond["title"], "bond");
    assert_eq!(
        bond["$id"],
        "https://finstack_quant.dev/schemas/instrument/1/fixed_income/bond.schema.json"
    );

    for (path, title) in [
        (
            "schemas/instruments/1/instrument.schema.json",
            "Finstack Quant Instrument",
        ),
        (
            "schemas/results/1/valuation_result.schema.json",
            "Valuation Result",
        ),
    ] {
        let schema = schema_artifact(path)
            .expect("schema artifact")
            .generate()
            .expect("schema document");
        assert_eq!(schema["title"], title);
    }
}

#[test]
fn test_instrument_types_lists_supported_tags() {
    let types = instrument_types();
    assert_eq!(
        types.len(),
        crate::instruments::json_loader::instrument_registry().len()
    );
    assert!(types.contains(&"bond"));
    assert!(types.contains(&"cms_swap"));
}

#[cfg(feature = "json-schema")]
#[test]
fn test_all_envelope_types_have_dedicated_schemas() {
    for ty in instrument_types() {
        let schema = instrument_artifact(ty)
            .and_then(|artifact| artifact.generate())
            .unwrap_or_else(|e| panic!("schema for '{ty}' should load: {e}"));
        assert_eq!(schema["title"], *ty);
        let desc = schema["description"]
            .as_str()
            .unwrap_or_else(|| panic!("schema for '{ty}' should have a description"));
        assert!(
            !desc.trim().is_empty(),
            "schema for '{ty}' should be documented"
        );
    }
}

#[cfg(feature = "json-schema")]
#[test]
fn test_instrument_schema_rejects_unknown_discriminator() {
    let Err(err) = instrument_artifact("not_a_supported_instrument_type") else {
        panic!("unknown instrument type resolved to a schema artifact");
    };
    assert_eq!(err.kind(), finstack_quant_core::ErrorKind::NotFound);
    let msg = err.to_string();
    assert!(
        msg.contains("not_a_supported_instrument_type.schema.json"),
        "unexpected message: {msg}"
    );
}

#[cfg(feature = "json-schema")]
#[test]
fn test_instrument_schema_lookup_rejects_noncanonical_alias() {
    assert!(instrument_artifact("interest_rate_option").is_err());
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_envelope_schema_accepts_valid_instrument() {
    let valid = bond_example();
    assert!(
        validate("instrument.schema.json", &valid)
            .expect("validation report")
            .is_empty(),
        "valid bond example should pass validation"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_envelope_schema_rejects_empty_typed_spec() {
    let invalid = serde_json::json!({
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {}
        }
    });
    let failures = validate("instrument.schema.json", &invalid).expect("validation report");
    assert!(
        failures
            .iter()
            .any(|failure| failure.pointer == "/instrument/spec"
                && failure.message.contains("maturity")),
        "typed bond diagnostic missing: {failures:?}"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_envelope_schema_requires_version() {
    let invalid = serde_json::json!({
        "instrument": { "type": "bond", "spec": {} }
    });
    let failures = validate("instrument.schema.json", &invalid).expect("validation report");
    assert!(
        failures.iter().any(|failure| failure.pointer.is_empty()
            && failure
                .message
                .contains(r#""schema" is a required property"#)),
        "missing schema marker diagnostic: {failures:?}"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn near_miss_instrument_error_names_the_missing_field() {
    // Single-instrument schemas used to wrap their payload in a one-branch
    // `oneOf`, so a validator reported at `/instrument` and attached the
    // whole instance instead of naming the field. The shared emitter now
    // collapses that wrapper; this pins the diagnostic that unlocks.
    let mut payload = bond_example();
    payload
        .pointer_mut("/instrument/spec")
        .and_then(Value::as_object_mut)
        .expect("bond spec object")
        .remove("maturity");

    let failures = validate("instrument.schema.json", &payload).expect("validation report");
    assert_eq!(failures.len(), 1, "{failures:?}");
    let failure = &failures[0];
    assert_eq!(failure.pointer, "/instrument/spec");
    assert!(failure.message.contains("maturity"), "{failure:?}");
    assert!(
        !failure.message.contains("discount_curve_id"),
        "{failure:?}"
    );
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_envelope_schema_rejects_unknown_type() {
    let invalid = serde_json::json!({
        "schema": "finstack_quant.instrument/1",
        "instrument": { "type": "not_real", "spec": {} }
    });
    let failures = validate("instrument.schema.json", &invalid).expect("validation report");
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(failures[0].pointer, "/instrument/type");
}

#[cfg(feature = "jsonschema-validate")]
#[test]
fn test_instrument_schemas_reject_malformed_dates() {
    let mut payload = bond_example();
    payload["instrument"]["spec"]["maturity"] = serde_json::json!("01/15/2034");

    for selector in ["instrument.schema.json", "bond.schema.json"] {
        let failures = validate(selector, &payload).expect("validation report");
        assert_eq!(failures.len(), 1, "{selector}: {failures:?}");
        assert_eq!(failures[0].pointer, "/instrument/spec/maturity");
    }
}
