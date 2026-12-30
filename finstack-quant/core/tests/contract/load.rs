use finstack_quant_core::contract::{ContractError, LoadLimits, check_json_limits};

#[test]
fn lexical_depth_scan_counts_objects_and_arrays() {
    let limits = LoadLimits::default().with_max_depth(3);
    check_json_limits(br#"{"items":[{"value":1}]}"#, &limits).expect("depth three is accepted");

    let error = check_json_limits(br#"{"items":[[{"value":1}]]}"#, &limits)
        .expect_err("depth four must be rejected");
    assert!(matches!(
        error,
        ContractError::LimitExceeded {
            what: "JSON depth",
            found: 4,
            limit: 3,
        }
    ));
}

#[test]
fn lexical_depth_scan_ignores_delimiters_inside_strings_and_escapes() {
    let document = br#"{"text":"[{\"nested\":\"}\",\"slash\":\"\\\\[\"}]","value":[]}"#;
    check_json_limits(document, &LoadLimits::default().with_max_depth(2))
        .expect("quoted and escaped delimiters do not increase depth");
}

#[test]
fn lexical_depth_scan_leaves_json_syntax_validation_to_deserializer() {
    for malformed in [
        br#"{"unterminated":"[{"#.as_slice(),
        br#"{"mismatched":[}"#.as_slice(),
        br#"}{"#.as_slice(),
    ] {
        check_json_limits(malformed, &LoadLimits::default().with_max_depth(8))
            .expect("the lexical limit pass does not validate JSON syntax");
        assert!(serde_json::from_slice::<serde_json::Value>(malformed).is_err());
    }
}

#[test]
fn admission_rejects_integer_demotion_and_invalid_depth_controls() {
    use finstack_quant_core::contract::parse_json_value;
    let limits = LoadLimits::default();
    for bad in [
        br#"{"x":[-9223372036854775809]}"#.as_slice(),
        b"18446744073709551616",
        b"99999999999999999999999",
    ] {
        assert!(parse_json_value(bad, &limits).is_err());
    }
    parse_json_value(br#"[-9223372036854775808,18446744073709551615,18446744073709551616.0,"18446744073709551616"]"#, &limits).unwrap();
    assert!(parse_json_value(b"null", &limits.with_max_depth(97)).is_err());
    assert!(parse_json_value(b"[]", &limits.with_max_depth(0)).is_err());
    assert!(parse_json_value(b"true", &limits.with_max_depth(0)).is_ok());
}

#[test]
fn owner_limits_precede_collection_allocation_and_count_invalid_items() {
    use finstack_quant_core::contract::check_json_collections;
    let limits = LoadLimits::default();
    let bounds = [("/positions", "positions", 1), ("/nested/a~1b", "books", 1)];
    let failure = check_json_collections(br#"{"positions":[null,null,{},{}]}"#, &limits, &bounds);
    assert!(matches!(
        failure,
        Err(ContractError::LimitExceeded {
            what: "positions",
            found: 2,
            limit: 1
        })
    ));
    let failure = check_json_collections(
        br#"{"nested":{"a/b":{"x":null,"y":null}}}"#,
        &limits,
        &bounds,
    );
    assert!(matches!(
        failure,
        Err(ContractError::LimitExceeded {
            what: "books",
            found: 2,
            limit: 1
        })
    ));
    let failure = check_json_collections(br#"{"positions":[{"k":0,"k":1}]}"#, &limits, &bounds);
    let Err(ContractError::Report(report)) = failure else {
        panic!("duplicate key accepted")
    };
    assert_eq!(
        report.get_diagnostics()[0].pointer.as_deref(),
        Some("/positions/0/k")
    );
}
