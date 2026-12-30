//! Validation of rating scales and their registry (record CORE-CONVENTIONS-019).

use finstack_quant_core::rating_scales::{
    RatingLevel, RatingScaleEntry, RatingScaleRegistry, ScorecardScale,
};

fn level(name: &str, score: f64, min_score: f64) -> RatingLevel {
    RatingLevel::new(name, score, min_score).expect("valid level")
}

fn validation_error(result: finstack_quant_core::Result<ScorecardScale>) -> String {
    result.expect_err("scale must be rejected").to_string()
}

#[test]
fn record_019_scale_boundary_rows() {
    // Medium representative 80 with High minimum 80 classifies into High.
    let err = validation_error(ScorecardScale::new(
        "illustrative",
        vec![
            level("High", 90.0, 80.0),
            level("Medium", 80.0, 40.0),
            level("Low", 20.0, 0.0),
        ],
        None,
    ));
    assert!(err.contains("not below the preceding minimum 80"), "{err}");
    // Lowest minimum 0.01 leaves [0, 0.01) unclassified.
    let err = validation_error(ScorecardScale::new(
        "gap",
        vec![level("Ca", 5.0, 2.0), level("C", 1.0, 0.01)],
        None,
    ));
    assert!(err.contains("leaves [0, 0.01) unclassified"), "{err}");
    // Labels AAA and ' aaa ' collide after normalization.
    let err = validation_error(ScorecardScale::new(
        "collide",
        vec![level("AAA", 90.0, 50.0), level(" aaa ", 10.0, 0.0)],
        None,
    ));
    assert!(err.contains("duplicate level"), "{err}");
    // Duplicate and unsorted levels are errors, not repaired.
    let err = validation_error(ScorecardScale::new(
        "unsorted",
        vec![level("Low", 20.0, 0.0), level("High", 90.0, 80.0)],
        None,
    ));
    assert!(err.contains("not ordered best-to-worst"), "{err}");
    // A numeric unrated band is a missing status, not a number.
    for label in ["NR", "not rated", " Unrated ", "NOTRATED"] {
        let err = RatingLevel::new(label, 10.0, 0.0)
            .expect_err("unrated band")
            .to_string();
        assert!(err.contains("unrated status"), "{err}");
    }
    // Unknown band labels error rather than return false compliance.
    let scale = ScorecardScale::new(
        "illustrative",
        vec![
            level("High", 90.0, 80.0),
            level("Medium", 60.0, 40.0),
            level("Low", 20.0, 0.0),
        ],
        None,
    )
    .expect("illustrative scale");
    assert_eq!(scale.level_position(" medium ").expect("known label"), 1);
    let err = scale
        .level_position("Med")
        .expect_err("unknown label")
        .to_string();
    assert!(err.contains("has no band 'Med'"), "{err}");
}

fn illustrative_entry(id: &str) -> RatingScaleEntry {
    let scale = ScorecardScale::new(
        "Internal corporate",
        vec![
            level("High", 90.0, 80.0),
            level("Medium", 60.0, 40.0),
            level("Low", 20.0, 0.0),
        ],
        Some("illustrative bands".to_string()),
    )
    .expect("illustrative scale");
    RatingScaleEntry::new(id, "credit policy 2026-12", scale).expect("entry")
}

#[test]
fn record_019_registry_boundary_rows() {
    // A custom scale id that is neither sp nor moodys is valid on its own.
    let registry =
        RatingScaleRegistry::new(vec![illustrative_entry(" Internal-Corp ")]).expect("registry");
    assert_eq!(registry.scale_ids(), ["internal-corp"]);
    assert!(registry.is_known_rating_scale("INTERNAL-CORP"));
    // Missing or misspelled scales error; no embedded or brand fallback.
    for id in ["sp", "moodys", "internal_corp", "internal corp"] {
        let err = registry
            .rating_scale(id)
            .expect_err("unknown scale")
            .to_string();
        assert!(err.contains("does not contain scale"), "{err}");
    }
    // Scale ids Foo and ' foo ' collide.
    assert!(
        RatingScaleRegistry::new(vec![illustrative_entry("Foo"), illustrative_entry(" foo ")])
            .is_err()
    );
    // A full snapshot replays row order, ids and source exactly.
    let json = serde_json::to_string(&registry).expect("serialize");
    let replay = RatingScaleRegistry::from_json(&json).expect("replay");
    assert_eq!(replay, registry);
    let names: Vec<&str> = replay
        .rating_scale("internal-corp")
        .expect("replayed scale")
        .get_ratings()
        .iter()
        .map(RatingLevel::get_name)
        .collect();
    assert_eq!(names, ["High", "Medium", "Low"]);
    assert_eq!(
        replay.entry("internal-corp").expect("entry").get_source(),
        "credit policy 2026-12"
    );
}

#[test]
fn record_019_restore_revalidates_every_level() {
    let valid = serde_json::to_value(illustrative_entry("internal")).expect("serialize entry");
    let document = |entry: serde_json::Value| {
        serde_json::json!({
            "schema": "finstack_quant.rating_scales/2",
            "rating_scales": [entry],
        })
        .to_string()
    };
    assert!(RatingScaleRegistry::from_json(&document(valid.clone())).is_ok());

    let mut tampered = valid.clone();
    tampered["scale"]["ratings"][1]["score"] = serde_json::json!(85.0);
    let err = RatingScaleRegistry::from_json(&document(tampered))
        .expect_err("representative in the better band")
        .to_string();
    assert!(err.contains("not below the preceding minimum"), "{err}");

    let mut gap = valid.clone();
    gap["scale"]["ratings"][2]["min_score"] = serde_json::json!(0.01);
    let err = RatingScaleRegistry::from_json(&document(gap))
        .expect_err("uncovered floor")
        .to_string();
    assert!(err.contains("unclassified"), "{err}");

    let mut extra = valid.clone();
    extra["scale"]["ratings"][0]["default_score"] = serde_json::json!(50.0);
    assert!(RatingScaleRegistry::from_json(&document(extra)).is_err());

    let mut out_of_range = valid;
    out_of_range["scale"]["ratings"][0]["score"] = serde_json::json!(100.5);
    let err = RatingScaleRegistry::from_json(&document(out_of_range))
        .expect_err("score above 100")
        .to_string();
    assert!(err.contains("must be finite in [0, 100]"), "{err}");

    assert!(RatingScaleRegistry::from_json("{").is_err());
    assert!(
        RatingScaleRegistry::from_json("{\"schema\": \"finstack_quant.rating_scales/2\"}").is_err()
    );
}
