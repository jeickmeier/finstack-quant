use finstack_quant_core::contract::{
    ContractDescriptor, ContractError, DEFAULT_MAX_BYTES, LoadLimits,
};

#[test]
fn descriptor_defaults_to_a_strict_current_version() {
    let descriptor = ContractDescriptor::new("finstack_quant.instrument");

    assert_eq!(descriptor.id, "finstack_quant.instrument");
    assert_eq!(ContractDescriptor::VERSION, 1);
}

#[test]
fn descriptor_parses_only_its_exact_supported_schema() {
    let descriptor = ContractDescriptor::new("finstack_quant.instrument");

    assert_eq!(
        descriptor
            .parse_schema("finstack_quant.instrument/1")
            .unwrap(),
        1
    );
}

#[test]
fn descriptor_rejects_malformed_alias_zero_and_future_schemas() {
    let descriptor = ContractDescriptor::new("finstack_quant.instrument");

    for malformed in [
        "",
        "finstack_quant.instrument",
        "finstack_quant.instrument/",
        "finstack_quant.instrument/not-a-version",
        "finstack_quant.instrument/1/extra",
        "finstack_quant.instrument/+1",
        "finstack_quant.instrument/01",
        "finstack_quant.instruments/1",
    ] {
        assert!(
            matches!(
                descriptor.parse_schema(malformed),
                Err(ContractError::MalformedSchema { .. })
            ),
            "{malformed:?} should be malformed"
        );
    }

    for unsupported in ["finstack_quant.instrument/0", "finstack_quant.instrument/2"] {
        assert!(
            matches!(
                descriptor.parse_schema(unsupported),
                Err(ContractError::UnsupportedVersion {
                    contract,
                    found,
                    min: 1,
                    max: 1,
                }) if contract == "finstack_quant.instrument"
                    && found == unsupported.rsplit_once('/').unwrap().1.parse::<u32>().unwrap()
            ),
            "{unsupported:?} should be unsupported"
        );
    }
}

#[test]
fn descriptor_requires_an_explicit_v1_version() {
    let strict = ContractDescriptor::new("finstack_quant.instrument");
    assert!(matches!(
        strict.resolve(None),
        Err(ContractError::MissingVersion { contract })
            if contract == "finstack_quant.instrument"
    ));
    assert_eq!(strict.resolve(Some(1)).unwrap(), 1);
    assert!(matches!(
        strict.resolve(Some(2)),
        Err(ContractError::UnsupportedVersion {
            found: 2,
            min: 1,
            max: 1,
            ..
        })
    ));
}

#[test]
fn load_limits_defaults_and_builders_are_explicit() {
    let defaults = LoadLimits::default();
    assert_eq!(defaults.max_bytes, DEFAULT_MAX_BYTES);
    assert_eq!(defaults.max_artifacts, 100_000);
    assert_eq!(defaults.max_positions, 1_000_000);
    assert_eq!(defaults.max_depth, 96);
    assert_eq!(defaults.max_diagnostics, 256);

    let custom = LoadLimits {
        max_artifacts: 2,
        max_positions: 3,
        ..LoadLimits::default()
    }
    .with_max_bytes(1)
    .with_max_depth(4)
    .with_max_diagnostics(5);
    assert_eq!(custom.max_bytes, 1);
    assert_eq!(custom.max_artifacts, 2);
    assert_eq!(custom.max_positions, 3);
    assert_eq!(custom.max_depth, 4);
    assert_eq!(custom.max_diagnostics, 5);
}

#[test]
fn descriptor_requires_exact_id_object_root_and_typed_marker() {
    for id in ["", " ", "a ", " a", "a/b"] {
        assert!(ContractDescriptor::new(id).resolve(Some(1)).is_err());
    }
    let descriptor = ContractDescriptor::new("fixture");
    let limits = LoadLimits::default();
    for (bytes, pointer) in [(b"1".as_slice(), ""), (br#"{"schema":2}"#, "/schema")] {
        let Err(ContractError::Report(report)) =
            descriptor.decode::<serde_json::Value>(bytes, &limits)
        else {
            panic!("expected structured failure");
        };
        assert_eq!(
            report.get_diagnostics()[0].pointer.as_deref(),
            Some(pointer)
        );
    }
    let Err(ContractError::Report(report)) =
        descriptor.decode_versioned::<serde_json::Value>(br#"{"schema_version":1.0}"#, &limits)
    else {
        panic!("expected structured failure");
    };
    assert_eq!(
        report.get_diagnostics()[0].pointer.as_deref(),
        Some("/schema_version")
    );
    assert_eq!(report.get_diagnostics()[0].actual_version, None);
}
