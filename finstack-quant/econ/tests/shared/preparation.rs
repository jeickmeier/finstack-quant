//! Panel preparation tests preserve permutations, labels and missing periods across vintage
//! selection and interpolation.
//! Independent R and algebraic controls are recorded in tests/reference/preparation.md.
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_econ::{
    PreparationFit, PreparationMissing, PreparationSpec, PreparationValues, RestorationPath,
    RestorationSpec, SampleReason, prepare_sample, prepared_table, restore_sample,
};
use serde_json::json;

fn near(actual: f64, reference: f64, tolerance: f64) {
    assert!(
        (actual - reference).abs() <= tolerance,
        "{actual} vs {reference}"
    );
}

fn shuffled() -> PreparationSpec {
    serde_json::from_value(json!({
        "rows":[
            {"id":"b3","entity":"b","period":3,"period_end":3,"available":3},
            {"id":"a5","entity":"a","period":5,"period_end":5,"available":5},
            {"id":"a2","entity":"a","period":2,"period_end":2,"available":2,"label":"Quarter, β"},
            {"id":"b1","entity":"b","period":1,"period_end":1,"available":1},
            {"id":"a1","entity":"a","period":1,"period_end":1,"available":1},
            {"id":"b2","entity":"b","period":2,"period_end":2,"available":2},
            {"id":"a3","entity":"a","period":3,"period_end":3,"available":4},
            {"id":"a3-new","entity":"a","period":3,"period_end":3,"available":8,"revision":1}
        ],
        "columns":{
            "p":{"values":{"integer":[104,20,9999,100,10,102,14,98]},
                 "present":[true,true,false,true,true,true,true,true],
                 "unit":"EUR","description":"Quoted level","rename":"price"},
            "flag":{"values":{"boolean":[true,false,null,true,true,false,true,false]},"unit":"indicator"}
        },
        "select":["p","flag"],"peers":["b","a"],"frequency":12,"origin":5,"data_cutoff":5,"as_of":5
    })).unwrap()
}

#[test]
fn shuffled_panel_preserves_permutations_labels_and_missing_months() {
    let fit = prepare_sample(&shuffled()).unwrap();
    let s = &fit.calendar.sample;
    assert_eq!(s.names, ["price", "flag"]);
    assert_eq!(s.source_rows, [4, 2, 6, 1, 3, 5, 0]);
    assert_eq!(
        s.positions,
        [
            Some(6),
            Some(3),
            Some(1),
            Some(4),
            Some(0),
            Some(5),
            Some(2),
            None
        ]
    );
    assert_eq!(s.exclusions[0].reason, SampleReason::NotReleased);
    assert_eq!(s.exclusions[0].id, "a3-new");
    assert_eq!(s.rows[1].id, "a2");
    assert_eq!(fit.labels[1].as_deref(), Some("Quarter, β"));
    assert_eq!(
        fit.variables[0].description.as_deref(),
        Some("Quoted level")
    );
    assert_eq!(fit.variables[0].missing, [2]);
    assert_eq!(fit.variables[1].dropped, [2]);
    assert_eq!(s.lags[3], [None, None]);
    assert_eq!(s.leads[2], [None, None]);
    assert_eq!(fit.calendar.lag[0].gaps, 1);
    assert_eq!(s.differences[6], [Some(2.), Some(1.)]);
    assert_eq!(fit.groups[0].entity, "b");
    assert_eq!(fit.groups[1].gaps, 1);
    assert!(!fit.balanced);
    assert!(!fit.uses_future);
    assert!(fit.dense.is_none());
    assert_eq!(
        fit.column("price").unwrap(),
        [
            Some(10.),
            None,
            Some(14.),
            Some(20.),
            Some(100.),
            Some(102.),
            Some(104.)
        ]
    );
    assert!(fit.column("p").is_err());
}

#[test]
fn masked_revision_interpolation_uses_only_same_entity_and_known_donors() {
    let mut spec = shuffled();
    spec.missing = PreparationMissing::Interpolate;
    spec.select = vec!["p".to_string()];
    let fit = prepare_sample(&spec).unwrap();
    assert_eq!(fit.repairs.len(), 1);
    let r = &fit.repairs[0];
    assert_eq!(r.method, PreparationMissing::Interpolate);
    assert_eq!(r.source_row, 2);
    assert_eq!(r.usable, 4);
    assert_eq!(r.last_period, 3);
    assert!(r.uses_future && fit.uses_future);
    near(r.value, 12., 1e-12);
    assert_eq!(fit.calendar.sample.lags[2], [Some(12.)]);
    assert_eq!(fit.calendar.sample.lags[3], [None]);
    assert_eq!(fit.usable[1], [Some(4)]);
    let stats = &fit.groups[1].summaries[0];
    assert_eq!(stats.count, 4);
    assert_eq!(stats.missing, 0);
    near(stats.mean.unwrap(), 14., 1e-12);
    near(stats.std_dev.unwrap(), 4.320493798938574, 1e-12);
    near(stats.median.unwrap(), 13., 1e-12);
    assert_eq!(fit.dense.unwrap()[1], [12.]);
    spec.as_of = 3;
    let early = prepare_sample(&spec).unwrap();
    assert!(early.repairs.is_empty());
    assert_eq!(early.matrix[1], [None]);
    spec.as_of = 8;
    let revised = prepare_sample(&spec).unwrap();
    assert_eq!(revised.matrix[1], [Some(54.)]);
    assert_eq!(revised.usable[1], [Some(8)]);
    assert_eq!(revised.calendar.sample.rows[2].id, "a3-new");
}

#[test]
fn group_means_and_common_deletion_have_separate_audits() {
    let mut s = shuffled();
    s.missing = PreparationMissing::GroupMean;
    let filled = prepare_sample(&s).unwrap();
    near(filled.matrix[1][0].unwrap(), 14.666666666666666, 1e-12);
    assert_eq!(filled.repairs[0].usable, 5);
    assert_eq!(filled.repairs[1].source_row, 2);
    s.missing = PreparationMissing::Keep;
    s.common_sample = true;
    s.columns.get_mut("p").unwrap().code = 2;
    let fit = prepare_sample(&s).unwrap();
    assert_eq!(fit.retained, [5, 6]);
    assert_eq!(fit.dense.unwrap(), [vec![2., 0.], vec![2., 1.]]);
    assert_eq!(fit.matrix[3], [None, Some(0.)]);
    assert_eq!(fit.paths[0].entity, "b");
    assert_eq!(fit.paths[0].anchors, [100.]);
    assert_eq!(fit.variables[0].dropped, [4, 2, 6, 1, 3]);
}

#[test]
fn seven_transformations_and_held_out_forecasts_stay_with_their_units() {
    let mut s: PreparationSpec = serde_json::from_value(json!({
        "rows":[
            {"id":"a1","entity":"a","period":1,"period_end":1,"available":1},
            {"id":"b1","entity":"b","period":1,"period_end":1,"available":1},
            {"id":"a2","entity":"a","period":2,"period_end":2,"available":2},
            {"id":"b2","entity":"b","period":2,"period_end":2,"available":2},
            {"id":"a3","entity":"a","period":3,"period_end":3,"available":3},
            {"id":"b3","entity":"b","period":3,"period_end":3,"available":3}
        ],
        "columns":{"value":{"unit":"USD","values":{"float":[100,4,110,8,121,16]}}},
        "peers":["a","b"],"frequency":4,"origin":3,"data_cutoff":3,"as_of":3
    }))
    .unwrap();
    for (code, a, b, next_a, next_b) in [
        (1, 121., 16., 133.1, 32.),
        (2, 11., 8., 12.1, 16.),
        (3, 1., 4., 1.1, 8.),
        (
            4,
            4.795790545596741,
            2.772588722239781,
            4.891100725401066,
            3.4657359027997265,
        ),
        (
            5,
            0.09531017980432477,
            std::f64::consts::LN_2,
            0.09531017980432477,
            std::f64::consts::LN_2,
        ),
        (6, 0., 0., 0., 0.),
        (7, 0., 0., 0., 0.),
    ] {
        s.columns.get_mut("value").unwrap().code = code;
        let fit = prepare_sample(&s).unwrap();
        assert!(fit.balanced);
        assert_eq!(fit.paths.len(), 2);
        near(fit.matrix[2][0].unwrap(), a, 1e-12);
        near(fit.matrix[5][0].unwrap(), b, 1e-12);
        if code == 7 {
            assert_eq!(fit.paths[0].anchors, [100., 110.]);
            assert_eq!(fit.paths[1].anchors, [4., 8.]);
            assert_eq!(fit.paths[0].first, 3);
            assert_eq!(fit.variables[0].dropped, [0, 2, 1, 3]);
        }
        let mut paths = fit.paths;
        paths[0].values.push(next_a);
        paths[1].values.push(next_b);
        let out = restore_sample(&RestorationSpec { paths }).unwrap();
        assert_eq!(out.paths[0].unit, "USD");
        assert_eq!(out.paths[1].entity, "b");
        assert_eq!(out.paths[0].periods.last(), Some(&4));
        near(*out.paths[0].levels.last().unwrap(), 133.1, 1e-10);
        near(*out.paths[1].levels.last().unwrap(), 32., 1e-10);
    }
}

#[test]
fn recursive_growth_inverse_validates_anchor_count_dates_and_identity() {
    let p = RestorationPath {
        code: 7,
        entity: "a".into(),
        name: "price".into(),
        unit: "USD".into(),
        first: 3,
        anchors: vec![100., 110.],
        values: vec![0., 0.],
    };
    let run = |paths| restore_sample(&RestorationSpec { paths });
    let restored = run(vec![p.clone()]).unwrap();
    near(restored.paths[0].levels[0], 121., 1e-11);
    near(restored.paths[0].levels[1], 133.1, 1e-11);
    let accelerating = run(vec![RestorationPath {
        values: vec![0.1, 0.1],
        ..p.clone()
    }])
    .unwrap();
    near(accelerating.paths[0].levels[0], 132., 1e-11);
    near(accelerating.paths[0].levels[1], 171.6, 1e-11);
    assert!(run(vec![]).is_err());
    assert!(run(vec![p.clone(), p.clone()]).is_err());
    for bad in [
        RestorationPath {
            anchors: vec![110.],
            ..p.clone()
        },
        RestorationPath {
            anchors: vec![0., 110.],
            ..p.clone()
        },
        RestorationPath {
            first: i32::MAX,
            ..p.clone()
        },
        RestorationPath {
            first: i32::MIN,
            ..p.clone()
        },
        RestorationPath {
            code: 0,
            ..p.clone()
        },
        RestorationPath {
            values: vec![f64::INFINITY],
            ..p.clone()
        },
    ] {
        assert!(run(vec![bad]).is_err());
    }
    assert!(
        run(vec![
            p.clone(),
            RestorationPath {
                unit: "GBP".into(),
                first: 5,
                ..p
            }
        ])
        .is_err()
    );
}

#[test]
fn table_round_trip_keeps_nulls_labels_aliases_and_units() {
    let fit = prepare_sample(&shuffled()).unwrap();
    let bytes = serde_json::to_vec(&fit).unwrap();
    let loaded: PreparationFit = serde_json::from_slice(&bytes).unwrap();
    let table = prepared_table(&loaded).unwrap();
    let bytes = serde_json::to_vec(&table).unwrap();
    let t: TableEnvelope = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(t.get_row_count(), 7);
    assert_eq!(
        t.get_columns()[0].data,
        TableColumnData::String(vec![
            "a1".into(),
            "a2".into(),
            "a3".into(),
            "a5".into(),
            "b1".into(),
            "b2".into(),
            "b3".into()
        ])
    );
    assert_eq!(
        t.get_columns()[7].data,
        TableColumnData::NullableString(vec![
            None,
            Some("Quarter, β".into()),
            None,
            None,
            None,
            None,
            None
        ])
    );
    assert_eq!(t.get_columns()[8].name, "price");
    assert_eq!(t.get_columns()[8].metadata["unit"], "EUR");
    assert_eq!(t.get_columns()[8].metadata["source_name"], "p");
    assert_eq!(
        t.get_columns()[8].data,
        TableColumnData::NullableFloat64(vec![
            Some(10.),
            None,
            Some(14.),
            Some(20.),
            Some(100.),
            Some(102.),
            Some(104.)
        ])
    );
    let mut bad = fit.clone();
    bad.matrix[0].clear();
    assert!(prepared_table(&bad).is_err());
    let mut bad = fit.clone();
    bad.calendar.sample.source_rows[1] = 0;
    assert!(prepared_table(&bad).is_err());
    let mut bad = fit.clone();
    bad.variables[0].unit = "CHF".into();
    assert!(prepared_table(&bad).is_err());
    let mut bad = fit;
    bad.calendar.sample.rows[1].id = "a1".into();
    assert!(prepared_table(&bad).is_err());
}

#[test]
fn historical_hp_components_are_selected_and_dated_per_spell() {
    let mut spec = shuffled();
    let p = spec.columns.get_mut("p").unwrap();
    p.hp_lambda = Some(1.);
    p.values = PreparationValues::Integer(vec![
        Some(2),
        Some(20),
        None,
        Some(1),
        Some(10),
        Some(4),
        Some(14),
        Some(98),
    ]);
    let out = prepare_sample(&spec).unwrap();
    let hp = out.variables[0].components.as_ref().unwrap();
    assert!(out.uses_future);
    assert!(out.variables[1].components.is_none());
    assert_eq!(hp.trend[3], None);
    assert_eq!(
        hp.usable,
        [None, None, None, None, Some(3), Some(3), Some(3)]
    );
    near(hp.trend[4].unwrap(), 1.7142857142857142, 1e-12);
    near(hp.trend[5].unwrap(), 2.571428571428571, 1e-12);
    near(hp.cycle[6].unwrap(), -0.7142857142857143, 1e-12);
}

#[test]
fn common_factor_reconstruction_uses_observed_columns_and_respects_the_vintage() {
    let mut spec: PreparationSpec = serde_json::from_value(json!({
        "rows":[
            {"id":"1","entity":"a","period":1,"period_end":1,"available":1},
            {"id":"2","entity":"a","period":2,"period_end":2,"available":2},
            {"id":"3","entity":"a","period":3,"period_end":3,"available":3},
            {"id":"4","entity":"a","period":4,"period_end":4,"available":4},
            {"id":"5","entity":"a","period":5,"period_end":5,"available":5},
            {"id":"6","entity":"a","period":6,"period_end":6,"available":6},
            {"id":"7","entity":"a","period":6,"period_end":6,"available":7,"revision":1}
        ],
        "columns":{
            "x":{"unit":"index","values":{"float":[1,2,3,4,5,6,71]}},
            "y":{"unit":"index","values":{"float":[2,null,6,8,10,12,55]}}
        },
        "peers":["a"],"frequency":12,"origin":6,"data_cutoff":6,"as_of":6,
        "missing":{"factors":{"rank":1}}
    }))
    .unwrap();
    let out = prepare_sample(&spec).unwrap();
    assert_eq!(out.repairs.len(), 1);
    near(out.matrix[1][1].unwrap(), 4., 1e-8);
    assert_eq!(out.matrix[5], [Some(6.), Some(12.)]);
    assert_eq!(out.repairs[0].source_row, 1);
    assert_eq!(out.repairs[0].usable, 6);
    assert!(out.uses_future);
    spec.missing = PreparationMissing::Factors { rank: 2 };
    assert!(prepare_sample(&spec).is_err());
}

#[test]
fn invalid_masks_keys_metadata_and_domains_fail_before_estimation() {
    let mut s = shuffled();
    s.columns.get_mut("p").unwrap().present = Some(vec![true]);
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.columns.get_mut("flag").unwrap().present = Some(vec![true; 8]);
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.columns.get_mut("p").unwrap().values =
        PreparationValues::Integer(vec![Some(9_007_199_254_740_993); 8]);
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.rows[2].id = "a1".into();
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.rows[7].revision = 0;
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.columns.get_mut("p").unwrap().values = PreparationValues::Float(vec![
        Some(1.),
        Some(1.),
        Some(f64::NAN),
        None,
        None,
        None,
        None,
        None,
    ]);
    assert!(prepare_sample(&s).is_err());
    let mut s = shuffled();
    s.select = vec!["p".into(), "p".into()];
    assert!(prepare_sample(&s).is_err());
    for name in ["flag", "label", "period", "id", "  "] {
        let mut s = shuffled();
        s.columns.get_mut("p").unwrap().rename = Some(name.into());
        assert!(prepare_sample(&s).is_err());
    }
    for code in [0, 4, 5, 6, 7, 8] {
        let mut s = shuffled();
        s.columns.get_mut("flag").unwrap().code = code;
        assert!(prepare_sample(&s).is_err());
    }
}

#[test]
fn a_cross_section_never_lags_another_entity_and_retains_empty_members() {
    let spec: PreparationSpec = serde_json::from_value(json!({
        "rows":[
            {"id":"b1","entity":"b","period":1,"period_end":1,"available":2},
            {"id":"a1","entity":"a","period":1,"period_end":1,"available":2}
        ],
        "columns":{"size":{"unit":"people","values":{"integer":[8,2]}}},
        "peers":["a","b","c"],"frequency":1,"origin":1,"data_cutoff":1,"as_of":2
    }))
    .unwrap();
    let out = prepare_sample(&spec).unwrap();
    assert_eq!(out.groups[2].count, 0);
    assert_eq!(out.groups[2].summaries[0].mean, None);
    assert!(!out.balanced);
    assert_eq!(out.calendar.sample.lags, [vec![None], vec![None]]);
    assert_eq!(out.dense.unwrap(), [vec![2.], vec![8.]]);
}
