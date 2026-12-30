//! Whole-corpus checks on canonical schemas and description-only compact views.

use finstack_quant::schema::{artifacts, render_profile};
use finstack_quant_core::schema::ValidatorCache;
use serde_json::Value;

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn every_compact_view_preserves_the_root_identity_and_examples() {
    for artifact in artifacts() {
        let canonical = render_profile(artifact, "canonical").unwrap();
        let compact = render_profile(artifact, "compact").unwrap();
        assert_eq!(compact["$id"], canonical["$id"]);
        assert_eq!(compact["x-finstack-canonical-id"], canonical["$id"]);
        assert_eq!(compact["x-finstack-view"], "compact-v1");
        assert_eq!(compact["examples"], canonical["examples"]);
        assert_eq!(compact["required"], canonical["required"]);
        assert_eq!(
            compact["additionalProperties"],
            canonical["additionalProperties"]
        );
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn every_published_artifact_carries_a_valid_example() {
    // An example is the cheapest thing a payload author can copy, and a schema
    // without one makes them guess. This is also the guard that a *new*
    // artifact cannot ship without one.
    let artifacts = artifacts();
    let cache = ValidatorCache::new(artifacts.iter().copied());

    let mut missing = Vec::new();
    let mut invalid = Vec::new();
    let mut payloads = 0usize;
    for artifact in &artifacts {
        let schema = cache
            .document(artifact.id)
            .expect("renders")
            .expect("registered artifact");
        let examples = schema.get("examples").and_then(Value::as_array);
        let Some(examples) = examples.filter(|entries| !entries.is_empty()) else {
            missing.push(artifact.relative_path);
            continue;
        };
        let validator = cache
            .build_validator(schema)
            .unwrap_or_else(|error| panic!("compile {}: {error}", artifact.relative_path));
        for example in examples {
            payloads += 1;
            if let Err(error) = validator.validate(example) {
                invalid.push(format!("{}: {error}", artifact.relative_path));
            }
        }
    }

    assert!(
        missing.is_empty(),
        "artifacts without an example:\n{}",
        missing.join("\n")
    );
    assert!(
        invalid.is_empty(),
        "examples that do not validate:\n{}",
        invalid.join("\n")
    );
    assert!(
        !artifacts.is_empty(),
        "the published registry must not be empty"
    );
    assert!(
        payloads >= artifacts.len(),
        "{payloads} payloads across {} artifacts",
        artifacts.len()
    );
}
