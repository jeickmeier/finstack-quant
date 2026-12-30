//! Archive tests check reconstruction of predictions from stored regression inputs and
//! replay of compressed studies.
//! Independent wire bytes, analytical controls and corruption cases in reference/archive.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    BvarSpec, Covariance, LinearSpec, ReportModel, ReportOptions, ReportSpec, StudyArchiveSpec,
    StudyDependency, StudyEntry, StudyInput, StudyResult, StudySource, VarSpec, linear,
    study_archive,
};

fn linear_spec() -> LinearSpec {
    LinearSpec {
        names: vec!["x".into()],
        intercept: true,
        covariance: Covariance::Hc0,
        level: 0.95,
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}
fn regression(y: Vec<f64>) -> StudyEntry {
    StudyEntry {
        key: "ols".into(),
        functions: vec![],
        input: StudyInput::Regression {
            spec: linear_spec(),
            x: vec![-2., -1., 0., 1., 2.],
            y,
            predict: Some(vec![3.]),
        },
    }
}
fn ols() -> StudyEntry {
    regression(vec![0., 0., 2., 3., 5.])
}
fn var_spec() -> VarSpec {
    VarSpec {
        names: vec!["y".into()],
        lags: 1,
        intercept: false,
        horizon: 2,
    }
}
fn posterior(seed: u32) -> StudyEntry {
    StudyEntry {
        key: "draws".into(),
        functions: vec![],
        input: StudyInput::Posterior(Box::new(BvarSpec {
            model: var_spec(),
            x: vec![1., 1., 0., 0., 1.],
            own_lag: vec![0.],
            tightness: vec![1.],
            decay: 1.,
            scales: Some(vec![1.]),
            seed,
            draws: 8,
            retain_draws: true,
            actuals: None,
        })),
    }
}
fn pack(entries: Vec<StudyEntry>, compress: bool) -> StudyArchiveSpec {
    StudyArchiveSpec::Pack {
        name: "example".into(),
        entries,
        compress,
        sources: vec![],
        dependencies: vec![],
        timestamp: None,
    }
}
fn read(bytes: Vec<u8>) -> StudyArchiveSpec {
    StudyArchiveSpec::Read { bytes, keys: None }
}
fn reference() -> Vec<u8> {
    [REFERENCE_HEADER, REFERENCE_INDEX, PAYLOAD].concat()
}

#[test]
fn regression_matches_independent_binary_and_rebuilds_predictions() -> Result<()> {
    let built = study_archive(&pack(vec![ols()], false))?;
    assert_eq!(built.bytes, reference());
    assert_eq!(built.json.as_bytes(), REFERENCE_INDEX);
    assert!(built.toml.contains("method = \"regression\""));
    assert!(built.examples.python.contains("econ.study_archive"));
    assert!(built.examples.wasm.contains("econ.studyArchive"));
    assert!(built.examples.rust.contains("StudyArchiveSpec::Read"));
    let restored = study_archive(&read(reference()))?;
    assert_eq!(restored.keys, ["ols"]);
    assert!(restored.bytes.is_empty());
    let StudyResult::Regression { fit, prediction } = &restored.records[0].result else {
        panic!("wrong archive family")
    };
    assert!((fit.coefficients[1] - 1.3).abs() < 1e-10);
    assert!((fit.rss - 1.1).abs() < 1e-10);
    assert!((prediction.as_ref().unwrap().mean[0] - 5.9).abs() < 1e-10);
    Ok(())
}

#[test]
fn compressed_bundle_replays_in_requested_order_and_keeps_draws() -> Result<()> {
    let series = StudyEntry {
        key: "ar".into(),
        functions: vec![],
        input: StudyInput::Series {
            spec: var_spec(),
            x: vec![1., 1., 0., 0., 1.],
        },
    };
    let structural:StudyEntry=serde_json::from_str(r#"{"key":"policy","input":{"structural":{"policy":{"model":{"variables":[{"name":"x","initial":0}],"shocks":["e"],"equations":[{"label":"law","residual":[{"current":"x"},{"lag":"x"},{"constant":0.8},"mul","sub",{"shock":"e"},{"constant":0.3},"mul","sub"]}]}},"horizon":2,"innovations":[[1],[0],[0]]}}}"#).unwrap();
    let data:StudyEntry=serde_json::from_str(r#"{"key":"data","input":{"data":{"rows":[{"id":"x3","entity":"a","period":3,"period_end":3,"available":3},{"id":"x1","entity":"a","period":1,"period_end":1,"available":1},{"id":"x2","entity":"a","period":2,"period_end":2,"available":2}],"columns":{"price":{"unit":"USD","values":{"integer":[121,100,110]},"code":7}},"peers":["a"],"as_of":3,"data_cutoff":3,"origin":3,"frequency":12}}}"#).unwrap();
    let generator:StudyEntry=serde_json::from_str(r#"{"key":"sample","input":{"generator":{"design":{"family":"cross","parameters":{"beta":[1,0.5],"outcome":{"kind":"ols"}}},"observations":2,"source":{"kind":"fixed","innovations":[[2,0],[-2,1]]}}}}"#).unwrap();
    let x = vec![-2., -1., 0., 1., 2.];
    let y = vec![0., 0., 2., 3., 5.];
    let report = StudyEntry {
        key: "report".into(),
        functions: vec![],
        input: StudyInput::Report(Box::new(ReportSpec {
            model: ReportModel::Linear {
                fit: Box::new(linear(&x, &y, &linear_spec())?),
                x,
                y,
                predict: Some(vec![3.]),
                response: "output".into(),
                weights: None,
            },
            options: Some(ReportOptions {
                level: Some(0.9),
                terms: Some(vec!["x".into(), "intercept".into()]),
                ..Default::default()
            }),
            scope: None,
        })),
    };
    let saved = study_archive(&pack(
        vec![posterior(17), series, structural, data, generator, report],
        true,
    ))?;
    let directory = study_archive(&StudyArchiveSpec::Read {
        bytes: saved.bytes.clone(),
        keys: Some(vec![]),
    })?;
    assert!(directory.records.is_empty());
    assert_eq!(
        directory.keys,
        ["draws", "ar", "policy", "data", "sample", "report"]
    );
    assert_eq!(
        directory.manifest.members[0].descriptor.seed.as_deref(),
        Some("17")
    );
    assert_eq!(directory.manifest.members[0].descriptor.shape, [5, 1, 8]);
    let selected = study_archive(&StudyArchiveSpec::Read {
        bytes: saved.bytes.clone(),
        keys: Some(vec!["policy".into(), "ar".into()]),
    })?;
    assert_eq!(selected.records.len(), 2);
    let StudyResult::Structural(policy) = &selected.records[0].result else {
        panic!("expected a solved policy")
    };
    assert!((policy.simulation[2][0] - 0.192).abs() < 1e-10);
    let StudyResult::Series(series) = &selected.records[1].result else {
        panic!("expected a vector autoregression")
    };
    assert!((series.forecasts[1] - 0.25).abs() < 1e-10);
    assert!((series.covariance[0] - 0.375).abs() < 1e-10);
    let all = study_archive(&read(saved.bytes))?;
    let StudyResult::Posterior(draws) = &all.records[0].result else {
        panic!("expected retained draws")
    };
    assert_eq!(draws.draws.len(), 8);
    assert!((draws.coefficients[0] - 0.3333333333333333).abs() < 1e-10);
    assert!((draws.covariance[0] - 0.5333333333333333).abs() < 1e-10);
    let StudyResult::Data(sample) = &all.records[3].result else {
        panic!("expected a prepared sample")
    };
    assert!(sample.balanced);
    assert!(sample.matrix[2][0].unwrap().abs() < 1e-10);
    let StudyResult::Generator(generated) = &all.records[4].result else {
        panic!("expected sample generator")
    };
    assert_eq!(
        generated.values,
        vec![vec![Some(2.), Some(2.)], vec![Some(1.), Some(-2.)]]
    );
    let StudyResult::Report(report) = &all.records[5].result else {
        panic!("expected fitted report")
    };
    assert!((report.predictions[0].estimate.unwrap() - 5.9).abs() < 1e-10);
    assert!((report.log_likelihood.unwrap() + 3.309373334448933).abs() < 1e-9);
    Ok(())
}

#[test]
fn missing_external_sources_are_distinct_from_mismatches() -> Result<()> {
    let mut entry = ols();
    entry.functions = vec!["vendor_transform".into()];
    assert!(study_archive(&pack(vec![entry.clone()], false)).is_err());
    let saved = study_archive(&StudyArchiveSpec::Pack {
        name: "external".into(),
        timestamp: None,
        compress: false,
        entries: vec![entry.clone()],
        dependencies: vec![StudyDependency {
            name: "vendor_transform".into(),
            version: "2".into(),
            external_function: true,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        }],
        sources: vec![StudySource {
            name: "raw".into(),
            bytes: b"abc".to_vec(),
        }],
    })?;
    assert_eq!(
        saved.manifest.sources[0].sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let absent = study_archive(&StudyArchiveSpec::Verify {
        bytes: saved.bytes.clone(),
        entries: vec![],
        sources: vec![],
    })?;
    assert_eq!(absent.missing, ["ols", "source/raw"]);
    assert!(absent.differences.is_empty());
    let changed = study_archive(&StudyArchiveSpec::Verify {
        bytes: saved.bytes,
        entries: vec![entry],
        sources: vec![StudySource {
            name: "raw".into(),
            bytes: b"abd".to_vec(),
        }],
    })?;
    assert_eq!(changed.differences[0].location, "source/raw");
    assert_eq!(changed.differences[0].field, "sha256");
    assert!(changed.missing.is_empty());
    Ok(())
}

#[test]
fn changed_row_seed_and_optional_timestamp_are_reported() -> Result<()> {
    let mut altered = pack(
        vec![regression(vec![0., 0., 2., 3., 6.]), posterior(19)],
        true,
    );
    if let StudyArchiveSpec::Pack { timestamp, .. } = &mut altered {
        *timestamp = Some("2026-12-13".into());
    }
    let first = study_archive(&pack(vec![ols(), posterior(17)], false))?;
    let second = study_archive(&altered)?;
    for timestamps in [false, true] {
        let diff = study_archive(&StudyArchiveSpec::Compare {
            bytes: first.bytes.clone(),
            other: second.bytes.clone(),
            timestamps,
        })?;
        assert!(
            diff.differences
                .iter()
                .any(|d| d.location == "ols" && d.field == "data_sha256")
        );
        assert!(
            diff.differences
                .iter()
                .any(|d| d.location == "draws" && d.field == "seed")
        );
        assert_eq!(
            diff.differences.iter().any(|d| d.field == "timestamp"),
            timestamps
        );
    }
    let same = study_archive(&StudyArchiveSpec::Compare {
        bytes: reference(),
        other: study_archive(&pack(vec![ols()], true))?.bytes,
        timestamps: false,
    })?;
    assert!(same.differences.is_empty());
    Ok(())
}

#[test]
fn invalid_keys_and_payloads_are_rejected() {
    assert!(study_archive(&pack(vec![ols(), ols()], false)).is_err());
    assert!(
        study_archive(&StudyArchiveSpec::Read {
            bytes: reference(),
            keys: Some(vec!["ols".into(), "ols".into()])
        })
        .is_err()
    );
    assert!(
        study_archive(&StudyArchiveSpec::Read {
            bytes: reference(),
            keys: Some(vec!["absent".into()])
        })
        .is_err()
    );
    assert!(
        serde_json::from_str::<StudyArchiveSpec>(r#"{"read":{"bytes":[],"callback":"invoke"}}"#)
            .is_err()
    );
    for bytes in [
        b"FQS2".to_vec(),
        [REFERENCE_HEADER, REFERENCE_INDEX].concat(),
        [REFERENCE_HEADER, SHAPE_INDEX, PAYLOAD].concat(),
        [REFERENCE_HEADER, REFERENCE_INDEX, ALTERED].concat(),
        [EXPANSION_HEADER, EXPANSION_INDEX, PAYLOAD].concat(),
        [SHAPE_HEADER, SHAPE_INDEX, PAYLOAD].concat(),
        [TAG_HEADER, TAG_INDEX, PAYLOAD].concat(),
        [DIGEST_HEADER, DIGEST_INDEX, PAYLOAD].concat(),
        [SPEC_DIGEST_HEADER, SPEC_DIGEST_INDEX, PAYLOAD].concat(),
        [ZLIB_HEADER, ZLIB_INDEX, ZLIB_DATA].concat(),
    ] {
        assert!(study_archive(&read(bytes)).is_err());
    }
}

#[test]
fn inspect_never_inflates_a_block() -> Result<()> {
    // Its stored digest is valid but it expands beyond the declared length.
    let bytes = [ZLIB_HEADER, ZLIB_INDEX, ZLIB_DATA].concat();
    let inspected = study_archive(&StudyArchiveSpec::Read {
        bytes,
        keys: Some(vec![]),
    })?;
    assert_eq!(inspected.keys, ["ols"]);
    assert!(inspected.records.is_empty());
    Ok(())
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn interrupting_an_atomic_write_preserves_the_prior_file() -> Result<()> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("study.fqs");
    let original = study_archive(&pack(vec![ols()], false))?;
    original.save(&path)?;
    let bytes = [ZLIB_HEADER, ZLIB_INDEX, ZLIB_DATA].concat();
    let invalid = finstack_quant_econ::StudyArchiveFit {
        bytes: bytes.clone(),
        ..study_archive(&StudyArchiveSpec::Read {
            bytes,
            keys: Some(vec![]),
        })?
    };
    assert!(invalid.stage(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), reference());
    let replacement = study_archive(&pack(vec![posterior(17)], true))?;
    drop(replacement.stage(&path)?);
    assert_eq!(std::fs::read(&path).unwrap(), reference());
    replacement.save(&path)?;
    let reloaded = study_archive(&read(std::fs::read(&path).unwrap()))?;
    assert_eq!(reloaded.keys, ["draws"]);
    Ok(())
}

// Independent Python stdlib byte fixtures. No production encoder was used.
const REFERENCE_HEADER: &[u8]=b"\x46\x51\x53\x31\x2b\x03\x00\x00\xdd\x78\xa6\x7c\x54\xe1\x4d\xd2\x2f\xee\x8a\x5b\xe2\x26\x22\x9c\xa0\x5f\x31\xf3\x8d\xdd\xce\x6a\x1e\xca\x06\x96\xe8\xd0\x44\xd1";
const REFERENCE_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":false,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":284,"expanded":284,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const PAYLOAD:&[u8]=br#"{"entry":{"key":"ols","input":{"regression":{"spec":{"names":["x"],"intercept":true,"covariance":"hc0","level":0.95,"weights":null,"periods":null,"clusters":null,"other_clusters":null},"x":[-2.0,-1.0,0.0,1.0,2.0],"y":[0.0,0.0,2.0,3.0,5.0],"predict":[3.0]}},"functions":[]},"draws":[]}"#;
const ALTERED:&[u8]=br#"{"entry":{"key":"ols","input":{"regression":{"spec":{"names":["x"],"intercept":true,"covariance":"hc0","level":0.95,"weights":null,"periods":null,"clusters":null,"other_clusters":null},"x":[-2.0,-1.0,0.0,1.0,2.0],"y":[0.0,0.0,2.0,3.0,6.0],"predict":[3.0]}},"functions":[]},"draws":[]}"#;
const EXPANSION_HEADER: &[u8]=b"\x46\x51\x53\x31\x2f\x03\x00\x00\xf2\x4a\xb9\xbb\x01\x44\xcf\x48\x35\x74\x71\xe4\x8a\xc1\xfd\x99\xe7\x4f\xda\x23\xdd\x6e\x8f\x67\x30\x9d\x01\xfc\x8d\xbf\x97\xd4";
const EXPANSION_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":true,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":284,"expanded":16777217,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const SHAPE_HEADER: &[u8]=b"\x46\x51\x53\x31\x2b\x03\x00\x00\xb5\xd2\xb7\xa5\x36\x77\xa7\x19\x8c\x65\xda\xdc\xa9\x1a\x3e\x8b\x5b\x8c\xeb\x7b\xfe\xf7\xa9\x43\xa5\x1a\xd9\xed\x42\x18\xf8\x95";
const SHAPE_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":false,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[8,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":284,"expanded":284,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const TAG_HEADER: &[u8]=b"\x46\x51\x53\x31\x2f\x03\x00\x00\x3e\x6e\xb5\x82\x63\x84\xd4\xf7\xc3\xc5\x7e\x86\xb8\x99\xa3\x09\xd8\x25\xf0\x8d\xa8\xe4\x1f\x60\x10\x05\xb0\xaf\x67\xdf\xfd\x34";
const TAG_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":false,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"arbitrary_code","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":284,"expanded":284,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const DIGEST_HEADER: &[u8]=b"\x46\x51\x53\x31\x2b\x03\x00\x00\xe9\x4b\xa1\x3d\x68\xe1\x21\xa7\x09\x81\x88\x8d\xaa\x99\x88\xaf\xcb\xf1\x77\x7c\xaa\xb3\x1b\x40\xfe\x10\x82\x93\x42\x86\xf1\x56";
const DIGEST_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":false,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"0000000000000000000000000000000000000000000000000000000000000000","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":284,"expanded":284,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const SPEC_DIGEST_HEADER: &[u8]=b"\x46\x51\x53\x31\x2b\x03\x00\x00\x74\x60\x10\xeb\x60\x7c\xa7\x2a\x59\x7b\x8e\x1d\xc7\xc9\xc9\x80\x0d\xe2\x0c\xea\xdb\x2d\xc3\x7b\xf3\x64\x86\x6e\x95\x27\xff\x26";
const SPEC_DIGEST_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":false,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"0000000000000000000000000000000000000000000000000000000000000000","completed":true},"offset":0,"length":284,"expanded":284,"stored_sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const ZLIB_HEADER: &[u8]=b"\x46\x51\x53\x31\x29\x03\x00\x00\x94\x18\x99\x15\x98\x9e\x46\x11\xe6\x26\xe9\xd8\xeb\x34\x67\x7f\x05\xef\x44\xde\x91\x06\xb7\xe3\xd9\xfe\x2b\x84\x54\xb0\x99\x4c";
const ZLIB_INDEX: &[u8]=br#"{"version":1,"quant_version":"0.11.0","name":"example","timestamp":null,"compressed":true,"sources":[],"dependencies":[],"members":[{"descriptor":{"key":"ols","method":"regression","method_version":1,"shape":[5,1],"order":["x"],"seed":null,"settings":"{\"names\":[\"x\"],\"intercept\":true,\"covariance\":\"hc0\",\"level\":0.95,\"weights\":null,\"periods\":null,\"clusters\":null,\"other_clusters\":null}","functions":[],"data_sha256":"18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499","specification_sha256":"f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00","completed":true},"offset":0,"length":86,"expanded":284,"stored_sha256":"ed97898944c770a6b06560dfa44d748870e96b874ea8cfe9aedd23e53760a8a4","sha256":"55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2"}]}"#;
const ZLIB_DATA:&[u8]=b"\x78\xda\xed\xc1\x81\x00\x00\x00\x00\xc3\x20\xb6\xf9\x4b\xfd\x20\x55\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xc0\x0d\x22\x98\x04\x11";

#[test]
fn archive_rejects_excessive_dimensions_and_incomplete_rows_before_replay() {
    let mut draws = posterior(7);
    if let StudyInput::Posterior(spec) = &mut draws.input {
        spec.draws = usize::MAX;
    }
    assert!(study_archive(&pack(vec![draws], false)).is_err());
    let mut series = var_spec();
    series.names.push("z".into());
    let entry = StudyEntry {
        key: "incomplete".into(),
        functions: vec![],
        input: StudyInput::Series {
            spec: series,
            x: vec![1., 2., 3.],
        },
    };
    assert!(study_archive(&pack(vec![entry], false)).is_err());
    let mut unsafe_key = ols();
    unsafe_key.key = "../outside".into();
    assert!(study_archive(&pack(vec![unsafe_key], false)).is_err());
}

fn fitted_inputs() -> Vec<StudyEntry> {
    serde_json::from_str(include_str!("../data/archive_inputs.json")).unwrap()
}

#[test]
fn archive_refits_predictions_and_uncertainty_across_families() -> Result<()> {
    let packed = study_archive(&pack(fitted_inputs(), true))?;
    let restored = study_archive(&read(packed.bytes))?;
    let results = &restored.records;
    assert_eq!(results.len(), 8);
    assert_eq!(
        restored.manifest.members[1].descriptor.seed.as_deref(),
        Some("17")
    );
    assert_eq!(restored.manifest.members[6].descriptor.shape, [2, 1, 1]);

    let StudyResult::Logit {
        fit,
        prediction: Some(probs),
    } = &results[0].result
    else {
        panic!("expected binary choice predictions")
    };
    assert_eq!(fit.n_obs, 8);
    assert!((probs[0] - 0.25).abs() < 1e-9);
    assert!((probs[1] - 0.75).abs() < 1e-9);

    let StudyResult::Robust {
        fit,
        prediction: Some(location),
    } = &results[1].result
    else {
        panic!("expected Huber predictions")
    };
    let inference = fit.uncertainty.as_ref().unwrap();
    assert_eq!(inference.cluster_count, Some(4));
    assert_eq!(inference.successful, [true; 20]);
    assert!((location[0] - 5.).abs() < 1e-9);
    assert!((location[1] + 1.).abs() < 1e-9);

    let StudyResult::Quantile {
        fit,
        prediction: Some(q),
    } = &results[2].result
    else {
        panic!("expected conditional quartiles")
    };
    assert_eq!(fit.crossings, 0);
    assert_eq!(q.crossings, 1);
    assert!((q.predictions[0][1] + 11.).abs() < 1e-9);
    assert!((q.predictions[1][1] + 13.).abs() < 1e-9);

    let StudyResult::Pca {
        fit,
        projection: Some(scores),
    } = &results[3].result
    else {
        panic!("expected component projection")
    };
    assert_eq!(fit.rank, 2);
    assert!((fit.explained_variance[0] - 0.8).abs() < 1e-12);
    assert!((scores[0][0] - 3.).abs() < 1e-12);

    let StudyResult::Arima(fit) = &results[4].result else {
        panic!("expected forecasts in levels")
    };
    assert!((fit.forecasts[1] - 13.).abs() < 1e-12);
    assert!((fit.forecast_variance[1] - 1.).abs() < 1e-12);

    let StudyResult::Ardl {
        fit,
        prediction: Some(path),
    } = &results[5].result
    else {
        panic!("expected conditional distributed lags")
    };
    assert_eq!(fit.rank, 3);
    assert_eq!(path.periods, [12]);
    assert!((path.mean[0] - 3.7221801294559453).abs() < 1e-10);

    let StudyResult::Kalman(fit) = &results[6].result else {
        panic!("expected a filtered state")
    };
    assert_eq!(fit.observed, 1);
    assert!((fit.forecast_mean[0] - 1.).abs() < 1e-12);
    assert!((fit.forecast_covariance[0] - 3.5).abs() < 1e-12);

    let StudyResult::Garch {
        fit,
        forecast: Some(path),
    } = &results[7].result
    else {
        panic!("expected conditional volatility")
    };
    assert!((fit.log_likelihood - 89.5011802648649).abs() < 1e-9);
    assert!((path.variance[0] - 5.069066681934672e-5).abs() < 1e-10);
    Ok(())
}

#[test]
fn archive_rejects_partial_rows_and_invalid_forecast_requests() {
    let mut entries = fitted_inputs();
    if let StudyInput::Pca { project, .. } = &mut entries[3].input {
        *project = Some(vec![1.]);
    }
    assert!(study_archive(&pack(vec![entries[3].clone()], false)).is_err());
    if let StudyInput::Ardl {
        predict: Some(path),
        ..
    } = &mut entries[5].input
    {
        path.end = 11;
    }
    assert!(study_archive(&pack(vec![entries[5].clone()], false)).is_err());
    if let StudyInput::Kalman { spec, .. } = &mut entries[6].input {
        spec.horizon = usize::MAX;
    }
    assert!(study_archive(&pack(vec![entries[6].clone()], false)).is_err());
}
