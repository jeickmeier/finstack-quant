use super::generator::*;
use super::*;
use serde_json::json;
use serde_json::{Map, Value};

/// Index a registry by rendering each artifact first.
fn index_of(artifacts: &[SchemaArtifact]) -> crate::Result<Value> {
    let documents = artifacts
        .iter()
        .map(SchemaArtifact::generate)
        .collect::<crate::Result<Vec<_>>>()?;
    build_schema_index(artifacts.iter().zip(&documents))
}

#[allow(dead_code)]
#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
#[schemars(transparent)]
struct ExternalText(String);

#[allow(dead_code)]
#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct SuffixProbe {
    value: String,
}
#[test]
fn output_artifacts_need_no_deserializer() {
    #[derive(serde::Serialize, schemars::JsonSchema)]
    struct Calculated {
        value: f64,
    }
    let artifact = crate::schema_artifact!(
        Calculated,
        "models",
        "calculated",
        Output,
        "Computed value."
    );
    assert_eq!(artifact.kind, SchemaKind::Output);
    for kind in [SchemaKind::Input, SchemaKind::Component] {
        assert!(artifact.with_kind(kind).generate().is_err());
    }
    assert_eq!(
        artifact.generate().unwrap()["properties"]["value"]["type"],
        "number"
    );
}

#[test]
fn generated_schema_preserves_derived_assertions() {
    #[allow(dead_code)]
    #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    struct DerivedProbe {
        value: String,
    }

    let raw = serde_json::to_value(schemars::schema_for!(DerivedProbe))
        .expect("derived schema serializes");
    let schema = registry::generated_schema::<DerivedProbe>(
        "https://example.test/schema/",
        "probe.schema.json",
        "Derived probe",
        "Exercises assertion-preserving schema metadata.",
    )
    .expect("probe schema generates");

    assert_eq!(schema["type"], raw["type"]);
    assert_eq!(schema["properties"], raw["properties"]);
    assert_eq!(schema["required"], raw["required"]);
}

const INDEX_PROBE_ARTIFACTS: &[SchemaArtifact] = &[
    crate::schema_artifact!(
        SuffixProbe,
        "probe",
        "second",
        Output,
        "Registered second but sorts first by path.",
        title = "Second"
    ),
    crate::schema_artifact!(
        SuffixProbe,
        "probe",
        "first",
        Input,
        "Falls back to this description because no summary is set.",
        title = "First"
    )
    .with_summary("An explicit one-line summary."),
];

#[test]
fn schema_index_is_sorted_by_path_and_carries_kind_and_summary() {
    let index = index_of(INDEX_PROBE_ARTIFACTS).expect("index builds");
    let rows = index["artifacts"].as_array().expect("artifacts array");

    assert_eq!(index["schema_index_version"], json!(SCHEMA_INDEX_VERSION));
    // Registration order is second-then-first; the index must not depend on it.
    assert_eq!(rows[0]["path"], json!("schemas/probe/1/first.schema.json"));
    assert_eq!(rows[1]["path"], json!("schemas/probe/1/second.schema.json"));

    assert_eq!(rows[0]["kind"], json!("input"));
    assert_eq!(rows[0]["summary"], json!("An explicit one-line summary."));
    assert_eq!(rows[1]["kind"], json!("output"));
    assert_eq!(
        rows[0]["type_name"],
        json!("SuffixProbe"),
        "each row names the Rust root type, not the display title"
    );
    assert_eq!(
        rows[1]["summary"],
        json!("Registered second but sorts first by path."),
        "an artifact without a summary must fall back to its description"
    );
    assert!(
        rows[0]["bytes"].as_u64().is_some_and(|bytes| bytes > 0),
        "each row reports the rendered artifact size"
    );
}
#[test]
fn schema_index_defaults_to_component() {
    const COMPONENT: &[SchemaArtifact] = &[crate::schema_artifact!(
        SuffixProbe,
        "probe",
        "component",
        Component,
        "Referenced by roots, never submitted alone.",
        title = "Component"
    )];
    let index = index_of(COMPONENT).expect("index builds");
    assert_eq!(index["artifacts"][0]["kind"], json!("component"));
}

#[test]
fn registry_selection_and_index_use_the_published_contract() {
    const REGISTRY: &[SchemaArtifact] = &[crate::schema_artifact!(
        SuffixProbe,
        "probe",
        "component",
        Component,
        "A component schema.",
        title = "Component"
    )];
    let artifact = &REGISTRY[0];
    for selector in [artifact.id, artifact.relative_path, "component.schema.json"] {
        assert_eq!(
            super::find_schema_artifact(REGISTRY, selector)
                .expect("match")
                .id,
            artifact.id
        );
    }
    for selector in ["", "json", ".schema.json", "ponent.schema.json"] {
        assert!(
            super::find_schema_artifact(REGISTRY, selector).is_err(),
            "{selector:?}"
        );
    }
    let schema = artifact.generate().expect("schema");
    let index = index_of(REGISTRY).expect("index");
    assert_eq!(
        index["artifacts"][0]["bytes"],
        json!(
            super::deterministic_json_bytes(&schema)
                .expect("bytes")
                .len()
        )
    );
}

#[test]
fn example_from_json_rejects_a_payload_the_contract_does_not_accept() {
    let accepted = example_from_json::<ExternalText>(json!("ok")).expect("a string is accepted");
    assert_eq!(accepted, vec![json!("ok")]);

    let error = example_from_json::<ExternalText>(json!(1)).expect_err("a number is not");
    assert!(
        error.to_string().contains("ExternalText"),
        "the error names the contract type: {error}"
    );
}

#[test]
fn generator_renders_once_and_preserves_unowned_files() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static GENERATIONS: AtomicUsize = AtomicUsize::new(0);
    fn counted_examples() -> crate::Result<Vec<serde_json::Value>> {
        GENERATIONS.fetch_add(1, Ordering::SeqCst);
        Ok(vec![json!({"value": "counted"})])
    }

    let root = tempfile::tempdir().expect("temporary output root");
    let artifact = SchemaArtifact::new::<SuffixProbe>(
        "schemas/probe/1/count.schema.json",
        "https://example.test/schemas/probe/1/count.schema.json",
        "Counting probe",
        "Checks single-pass schema rendering.",
    )
    .with_examples(counted_examples);
    let command = SchemaGenerationCommand {
        mode: SchemaGenerationMode::Write,
        output_root: Some(root.path().to_path_buf()),
    };
    let owned = root.path().join("schemas/probe");
    std::fs::create_dir_all(&owned).expect("owned directory");
    std::fs::write(owned.join("retired.schema.json"), "{}").expect("stale schema");
    std::fs::write(owned.join("notes.txt"), "keep").expect("non-schema file");
    let unowned = root.path().join("schemas/unowned");
    std::fs::create_dir_all(&unowned).expect("unowned directory");
    std::fs::write(unowned.join("keep.schema.json"), "{}").expect("unowned schema");

    run_schema_generator(
        root.path(),
        &["schemas/probe"],
        &[artifact],
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )
    .expect("write schema and index");
    assert_eq!(GENERATIONS.load(Ordering::SeqCst), 1);
    assert!(!owned.join("retired.schema.json").exists());
    assert!(owned.join("notes.txt").exists());
    assert!(unowned.join("keep.schema.json").exists());
    let bytes = std::fs::read(root.path().join(artifact.relative_path)).expect("artifact bytes");
    let index: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.path().join("schemas/index.json")).expect("index bytes"),
    )
    .expect("index JSON");
    assert_eq!(index["artifacts"][0]["bytes"], json!(bytes.len()));

    let mut command = command;
    command.mode = SchemaGenerationMode::List;
    run_schema_generator(
        root.path(),
        &["schemas/probe"],
        &[artifact],
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )
    .expect("list does not render");
    assert_eq!(GENERATIONS.load(Ordering::SeqCst), 1);
    command.mode = SchemaGenerationMode::Check;
    run_schema_generator(
        root.path(),
        &["schemas/probe"],
        &[artifact],
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )
    .expect("clean check");
    assert_eq!(GENERATIONS.load(Ordering::SeqCst), 2);

    std::fs::write(root.path().join(artifact.relative_path), "stale").expect("stale artifact");
    std::fs::remove_file(root.path().join("schemas/index.json")).expect("missing index");
    let error = run_schema_generator(
        root.path(),
        &["schemas/probe"],
        &[artifact],
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )
    .expect_err("check reports document and index drift");
    let message = error.to_string();
    assert!(message.contains("changed schemas/probe/1/count.schema.json"));
    assert!(message.contains("missing schemas/index.json"));
    assert_eq!(
        std::fs::read(root.path().join(artifact.relative_path)).expect("unchanged stale file"),
        b"stale"
    );
}

#[test]
fn artifact_only_generation_does_not_create_an_index() {
    let root = tempfile::tempdir().expect("temporary output root");
    let command = SchemaGenerationCommand {
        mode: SchemaGenerationMode::Write,
        output_root: Some(root.path().to_path_buf()),
    };
    run_schema_generator(
        root.path(),
        &["schemas/probe"],
        INDEX_PROBE_ARTIFACTS,
        None,
        &command,
    )
    .expect("artifact-only generation");
    assert!(!root.path().join("schemas/index.json").exists());
    for artifact in INDEX_PROBE_ARTIFACTS {
        assert!(root.path().join(artifact.relative_path).exists());
    }
}

#[test]
fn bundle_inlines_reference_chains_and_hoists_nested_definitions() {
    let leaf = "https://finstack_quant.dev/schemas/common/1/decimal.schema.json";
    let branch = "https://finstack_quant.dev/schemas/common/1/money.schema.json";
    let schema = json!({
        "$id": "https://finstack_quant.dev/schemas/results/1/probe.schema.json",
        "type": "object",
        "properties": {"value": {"$ref": branch}},
        "$defs": {"Money": {"type": "null"}},
        "examples": [{"value": {"amount": "1"}}]
    });
    let resolve = |id: &str| match id {
        _ if id == branch => Some(json!({
            "$id": id,
            "examples": [{"amount": "1"}],
            "type": "object",
            "properties": {
                "amount": {"$ref": leaf},
                "inner": {"$ref": "#/$defs/Inner"},
                "again": {"$ref": "#"}
            },
            "$defs": {"Inner": {"type": "boolean"}}
        })),
        _ if id == leaf => Some(json!({"$id": id, "type": "string"})),
        _ => None,
    };
    let bundled = super::bundle(&schema, &resolve).expect("bundles");

    assert_eq!(
        bundled["properties"]["value"]["$ref"],
        json!("#/$defs/Money_")
    );
    assert_eq!(bundled["$defs"]["Money"], json!({"type": "null"}));
    let money = &bundled["$defs"]["Money_"];
    assert_eq!(
        money["properties"]["amount"]["$ref"],
        json!("#/$defs/Decimal")
    );
    assert_eq!(money["properties"]["inner"]["$ref"], json!("#/$defs/Inner"));
    assert_eq!(
        money["properties"]["again"]["$ref"],
        json!("#/$defs/Money_")
    );
    assert!(money.get("$id").is_none() && money.get("examples").is_none());
    assert_eq!(bundled["$defs"]["Inner"], json!({"type": "boolean"}));
    assert_eq!(bundled["$defs"]["Decimal"], json!({"type": "string"}));
    assert_eq!(bundled["$id"], schema["$id"]);
    assert_eq!(bundled["examples"], schema["examples"]);
}

#[test]
fn bundle_shares_identical_definitions_and_renames_clashing_ones() {
    let id = "https://finstack_quant.dev/schemas/common/1/money.schema.json";
    let schema =
        json!({"$ref": id, "$defs": {"Inner": {"type": "string"}, "Leaf": {"type": "null"}}});
    let with = |document: Value| super::bundle(&schema, &|_: &str| Some(document.clone()));

    let shared = with(json!({
        "properties": {"a": {"$ref": "#/$defs/Inner"}},
        "$defs": {"Inner": {"type": "string"}}
    }))
    .expect("bundles");
    assert_eq!(shared["$defs"].as_object().map(Map::len), Some(3));
    assert_eq!(
        shared["$defs"]["Money"]["properties"]["a"]["$ref"],
        json!("#/$defs/Inner")
    );

    // `Leaf` clashes, which unshares `Inner` because `Inner` refers to it.
    let renamed = with(json!({
        "properties": {"a": {"$ref": "#/$defs/Inner"}},
        "$defs": {
            "Inner": {"type": "string", "not": {"$ref": "#/$defs/Leaf"}},
            "Leaf": {"type": "boolean"}
        }
    }))
    .expect("bundles");
    let defs = &renamed["$defs"];
    assert_eq!(defs["Inner"], json!({"type": "string"}));
    assert_eq!(defs["Leaf"], json!({"type": "null"}));
    assert_eq!(defs["Leaf_"], json!({"type": "boolean"}));
    assert_eq!(defs["Inner_"]["not"]["$ref"], json!("#/$defs/Leaf_"));
    assert_eq!(
        defs["Money"]["properties"]["a"]["$ref"],
        json!("#/$defs/Inner_")
    );
}

#[test]
fn bundle_rejects_what_it_cannot_inline_exactly() {
    let id = "https://finstack_quant.dev/schemas/common/1/money.schema.json";
    let schema = json!({"$ref": id, "$defs": {"Inner": {"type": "string"}}});
    let with = |document: Value| super::bundle(&schema, &|_: &str| Some(document.clone()));

    assert!(super::bundle(&schema, &|_| None).is_err(), "unresolved");
    assert!(
        super::bundle(&json!([]), &|_| None).is_err(),
        "not an object"
    );
    assert!(
        with(json!({"properties": {"a": {"$ref": "#/properties/b"}}})).is_err(),
        "pointer that hoisting would break"
    );
    let fragment = json!({"$ref": format!("{id}#/$defs/Inner")});
    assert!(super::bundle(&fragment, &|_| None).is_err(), "fragment");
}

#[test]
fn regression_bundle_preserves_local_refs_in_both_orders() {
    let id = "https://finstack_quant.dev/schemas/common/1/money.schema.json";
    for (leaf, parent) in [("A", "B"), ("B", "A")] {
        let root = json!({"$ref":id,"$defs":{(leaf):{"type":"string"}}});
        let imported = json!({"$ref":format!("#/$defs/{parent}"), "$defs":{
            (leaf):{"type":"integer"}, (parent):{"type":"array","items":{"$ref":format!("#/$defs/{leaf}")}}
        }});
        let bundle = super::bundle(&root, &|_: &str| Some(imported.clone())).expect("bundle");
        let canonical = jsonschema::validator_for(&imported).expect("canonical");
        let validator = jsonschema::validator_for(&bundle).expect("bundled");
        for value in [json!([42]), json!(["42"])] {
            assert_eq!(validator.is_valid(&value), canonical.is_valid(&value));
        }
    }
}

#[test]
fn examples_preserve_boundary_values_and_refuse_implicit_null() {
    let input = [0.999_999_999_999_999_9, 0.500_000_000_000_000_1, -0.0];
    let values = example(&input).unwrap();
    assert_eq!(values[0], json!(input));
    assert!(values[0][2].as_f64().unwrap().is_sign_negative());
    assert!(example(&[f64::NAN]).is_err());
}

#[test]
fn compact_preserves_assertions_and_opaque_payloads() {
    let text = "あ".repeat(260);
    let source = json!({
        "$id": "https://example.test/schemas/probe/1/sample.schema.json",
        "description": text, "const": {"description":text},
        "properties": {"description":{"description":text}, "oneOf":true},
        "x-extra": {"description":text}, "$defs":{"a":{"$anchor":"node","type":"string"}},
        "oneOf":[{"$ref":"#node"},{"$ref":"#node"}],
        "prefixItems":[false,{"type":"string"}], "unevaluatedProperties":false
    });
    let view = compact_schema(&source).unwrap();
    assert_eq!(view["x-finstack-view"], "compact-v1");
    assert_eq!(view["x-finstack-canonical-id"], source["$id"]);
    assert_eq!(view["description"].as_str().unwrap().chars().count(), 240);
    assert!(view["description"].as_str().unwrap().ends_with('…'));
    assert_eq!(
        view["properties"]["description"]["description"],
        view["description"]
    );
    for key in [
        "$id",
        "const",
        "x-extra",
        "oneOf",
        "prefixItems",
        "unevaluatedProperties",
        "$defs",
    ] {
        assert_eq!(view[key], source[key]);
    }
    assert!(compact_schema(&view).is_err());
}

#[test]
fn duplicate_ids_and_ambiguous_filenames_are_not_first_match() {
    let first = INDEX_PROBE_ARTIFACTS[0];
    let other = SchemaArtifact::new::<SuffixProbe>(
        "schemas/other/1/second.schema.json",
        "https://example.test/schemas/other/1/second.schema.json",
        "Other",
        "Another owner",
    );
    assert!(find_schema_artifact(&[first, first], first.id).is_err());
    assert!(find_schema_artifact(&[first, other], "second.schema.json").is_err());
    assert!(find_schema_artifact(&[first, other], "1/second.schema.json").is_err());
    assert!(
        ValidatorCache::new([&INDEX_PROBE_ARTIFACTS[0], &INDEX_PROBE_ARTIFACTS[0]])
            .document(first.id)
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn publication_rejects_links_and_raw_aliases_before_mutating_files() {
    use std::os::unix::fs::symlink;
    use std::path::Path;
    let root = tempfile::tempdir().unwrap();
    let command = SchemaGenerationCommand {
        mode: SchemaGenerationMode::Write,
        output_root: None,
    };
    let generate = |dir: &Path, owned: &str| {
        run_schema_generator(
            dir,
            &[owned],
            INDEX_PROBE_ARTIFACTS,
            Some(Path::new("schemas/index.json")),
            &command,
        )
    };
    assert!(generate(&root.path().join("absent"), "schemas/probe").is_err());
    assert!(generate(root.path(), "schemas/./probe").is_err());
    assert!(generate(root.path(), "schemas//probe").is_err());
    let tree = root.path().join("schemas/probe/1");
    std::fs::create_dir_all(&tree).unwrap();
    let first = tree.join("first.schema.json");
    std::fs::write(&first, b"original").unwrap();
    symlink(&first, tree.join("second.schema.json")).unwrap();
    assert!(generate(root.path(), "schemas/probe").is_err());
    assert_eq!(std::fs::read(&first).unwrap(), b"original");
    assert!(!root.path().join("schemas/index.json").exists());
}

#[cfg(unix)]
#[test]
fn publication_rejects_special_files_before_writing() {
    use std::path::Path;
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("schemas/probe");
    std::fs::create_dir_all(&directory).unwrap();
    // A FIFO exercises the special-file boundary without opening a listener.
    let status = std::process::Command::new("mkfifo")
        .arg(directory.join("pipe"))
        .status()
        .unwrap();
    assert!(status.success());
    let command = SchemaGenerationCommand {
        mode: SchemaGenerationMode::Write,
        output_root: None,
    };
    assert!(
        run_schema_generator(
            root.path(),
            &["schemas/probe"],
            INDEX_PROBE_ARTIFACTS,
            Some(Path::new("schemas/index.json")),
            &command
        )
        .is_err()
    );
    assert!(!directory.join("1").exists());
    assert!(!root.path().join("schemas/index.json").exists());
}

#[test]
fn list_detects_file_directory_conflicts_without_creating_the_base() {
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    };
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("missing");
    let expected = BTreeMap::from([
        (PathBuf::from("fixtures/a.json"), vec![]),
        (PathBuf::from("fixtures/a.json/b.json"), vec![]),
    ]);
    assert!(
        sync_generated_files(
            &base,
            Path::new("fixtures"),
            &expected,
            ".json",
            "fixture",
            SchemaGenerationMode::List
        )
        .is_err()
    );
    assert!(!base.exists());
}

#[test]
fn invalid_final_example_blocks_publication() {
    let root = tempfile::tempdir().unwrap();
    let artifact = INDEX_PROBE_ARTIFACTS[0].with_examples(|| Ok(vec![json!({"value":1})]));
    let command = SchemaGenerationCommand {
        mode: SchemaGenerationMode::Write,
        output_root: None,
    };
    assert!(
        run_schema_generator(root.path(), &["schemas/probe"], &[artifact], None, &command).is_err()
    );
    assert!(!root.path().join("schemas").exists());
}

#[cfg(unix)]
#[test]
fn staging_failure_preserves_original_files_and_cleans_temporary_files() {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    let root = tempfile::tempdir().unwrap();
    let fixture = root.path().join("fixtures/a.json");
    std::fs::create_dir(root.path().join("fixtures")).unwrap();
    std::fs::write(&fixture, b"initial").unwrap();
    // A missing directory passes inventory. No POSIX filesystem on our
    // supported hosts admits the next component when staging creates it.
    let impossible = PathBuf::from("fixtures/z")
        .join("x".repeat(5000))
        .join("last.json");
    let expected = BTreeMap::from([
        (PathBuf::from("fixtures/a.json"), b"replacement".to_vec()),
        (impossible, b"unreachable".to_vec()),
    ]);
    assert!(
        sync_generated_files(
            root.path(),
            Path::new("fixtures"),
            &expected,
            ".json",
            "fixture",
            SchemaGenerationMode::Write
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&fixture).unwrap(), b"initial");
    for entry in std::fs::read_dir(root.path().join("fixtures")).unwrap() {
        assert!(
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".finstack-")
        );
    }
}

#[test]
fn direct_generation_rejects_unversioned_ids_and_conflicting_views() {
    for id in [
        "https://example.test/schemas/probe/second.schema.json",
        "https://example.test/schemas/probe/1/second.schema.json#node",
        "https://example.test/schemas/probe/1/not-second.schema.json",
    ] {
        let mut artifact = INDEX_PROBE_ARTIFACTS[0];
        artifact.id = id;
        assert!(artifact.generate().is_err());
    }
    let mut source = INDEX_PROBE_ARTIFACTS[0].generate().unwrap();
    source["x-finstack-canonical-id"] = json!("reserved");
    assert!(compact_schema(&source).is_err());
}

#[test]
fn references_keep_anchor_and_unevaluated_scope() {
    let source = json!({
        "$id":"https://example.test/schemas/probe/1/node.schema.json",
        "$defs":{"leaf":{"$anchor":"node","properties":{"x":{"type":"integer"}}}},
        "$ref":"#node",
        "unevaluatedProperties":false
    });
    let cache = ValidatorCache::new([]);
    let validator = cache.build_validator(&source).unwrap();
    assert!(validator.is_valid(&json!({"x":1})));
    assert!(!validator.is_valid(&json!({"x":1,"y":0})));
    let compact = compact_schema(&source).unwrap();
    assert_eq!(compact["$ref"], "#node");
    assert_eq!(compact["unevaluatedProperties"], false);
    assert_eq!(compact["$defs"], source["$defs"]);
}
