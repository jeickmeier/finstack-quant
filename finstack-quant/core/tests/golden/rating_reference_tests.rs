//! Generic ratings and scorecard scales against hand-derived references
//! (record CORE-CONVENTIONS-019).
//!
//! `data/rating_reference.json` is written by
//! `goldens/generators/academic/rating_reference.py` from the published S&P,
//! Moody's and Fitch long-term symbol lists and the record's accepted rules:
//! ladder positions, grade predicates, buckets, Moody's rendering, every
//! ordered comparison and notch distance, the human alias and wire tables, and
//! full-domain classification of two illustrative scales at every boundary,
//! its adjacent binary64 values and the domain ends. The registry and scale
//! boundary rows of the record are arranged literally below.

use std::cmp::Ordering;

use finstack_quant_core::rating_scales::{
    RatingLevel, RatingScaleEntry, RatingScaleRegistry, ScorecardScale,
};
use finstack_quant_core::types::CreditRating;
use finstack_quant_test_utils::golden::SuiteMeta;
use finstack_quant_test_utils::golden_path;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LadderRow {
    label: String,
    position: Option<u8>,
    investment_grade: bool,
    speculative_grade: bool,
    default_marker: bool,
    bucket: String,
    moodys: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRow {
    from: String,
    to: String,
    order: Option<String>,
    notches: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HumanRow {
    input: String,
    rating: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRows {
    accepted: Vec<String>,
    rejected: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BandRow {
    name: String,
    score: f64,
    min_score: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClassifyRow {
    score: f64,
    band: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScaleCase {
    id: String,
    bands: Vec<BandRow>,
    classify: Vec<ClassifyRow>,
    out_of_domain: Vec<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RatingSuite {
    meta: SuiteMeta,
    ladder: Vec<LadderRow>,
    pairs: Vec<PairRow>,
    human_accepted: Vec<HumanRow>,
    human_rejected: Vec<String>,
    wire: WireRows,
    scales: Vec<ScaleCase>,
}

fn load() -> RatingSuite {
    let path = golden_path!("data/rating_reference.json");
    let text = std::fs::read_to_string(&path).expect("read rating_reference.json");
    let suite: RatingSuite = serde_json::from_str(&text).expect("parse rating_reference.json");
    assert_eq!(suite.meta.suite_id, "rating_reference");
    assert_eq!(
        suite.meta.generated.by,
        "goldens.generators.academic.rating_reference"
    );
    suite
}

/// Canonical labels restore through the wire form, the one path that accepts
/// only them.
fn canonical(label: &str) -> CreditRating {
    serde_json::from_value(serde_json::Value::String(label.to_string()))
        .unwrap_or_else(|e| panic!("canonical label {label} rejected: {e}"))
}

#[test]
fn ladder_grades_buckets_and_moodys_rendering_match_reference() {
    let suite = load();
    assert_eq!(suite.ladder.len(), 23);
    for row in &suite.ladder {
        let rating = canonical(&row.label);
        assert_eq!(rating.to_string(), row.label);
        assert_eq!(rating.ladder_position(), row.position, "{}", row.label);
        assert_eq!(
            rating.is_investment_grade(),
            row.investment_grade,
            "{}",
            row.label
        );
        assert_eq!(
            rating.is_speculative_grade(),
            row.speculative_grade,
            "{}",
            row.label
        );
        assert_eq!(rating.is_default(), row.default_marker, "{}", row.label);
        assert_eq!(rating.bucket().to_string(), row.bucket, "{}", row.label);
        match &row.moodys {
            Some(symbol) => assert_eq!(
                rating.to_moodys_string().expect(&row.label),
                symbol.as_str()
            ),
            None => assert!(
                rating.to_moodys_string().is_err(),
                "{} has no Moody's grade",
                row.label
            ),
        }
    }
}

#[test]
fn every_pair_compares_and_counts_notches_as_reference() {
    let suite = load();
    assert_eq!(suite.pairs.len(), 23 * 23);
    for row in &suite.pairs {
        let (from, to) = (canonical(&row.from), canonical(&row.to));
        let expected_order = row.order.as_deref().map(|order| match order {
            "less" => Ordering::Less,
            "equal" => Ordering::Equal,
            "greater" => Ordering::Greater,
            other => panic!("unknown order {other}"),
        });
        assert_eq!(
            from.partial_cmp(&to),
            expected_order,
            "{} vs {}",
            row.from,
            row.to
        );
        match row.notches {
            Some(notches) => assert_eq!(
                from.notches_to(to).expect("rated pair"),
                notches,
                "{} to {}",
                row.from,
                row.to
            ),
            None => {
                let err = from
                    .notches_to(to)
                    .expect_err("NR has no notch distance")
                    .to_string();
                assert!(err.contains("NR has no ladder distance"), "{err}");
            }
        }
    }
}

#[test]
fn human_alias_tables_accept_and_reject_as_reference() {
    let suite = load();
    assert_eq!(suite.human_accepted.len(), 142);
    for row in &suite.human_accepted {
        let parsed = CreditRating::from_name(&row.input)
            .unwrap_or_else(|e| panic!("'{}' rejected: {e}", row.input));
        assert_eq!(parsed.to_string(), row.rating, "'{}'", row.input);
    }
    assert_eq!(suite.human_rejected.len(), 23);
    for input in &suite.human_rejected {
        assert!(
            CreditRating::from_name(input).is_err(),
            "'{input}' must be rejected"
        );
    }
}

#[test]
fn wire_form_accepts_only_canonical_labels() {
    let suite = load();
    for label in &suite.wire.accepted {
        let rating = canonical(label);
        assert_eq!(
            serde_json::to_value(rating).expect("serialize"),
            serde_json::Value::String(label.clone())
        );
    }
    for json in &suite.wire.rejected {
        assert!(
            serde_json::from_str::<CreditRating>(json).is_err(),
            "wire {json} must be rejected"
        );
    }
}

fn build_scale(case: &ScaleCase) -> ScorecardScale {
    let levels = case
        .bands
        .iter()
        .map(|band| {
            RatingLevel::new(band.name.as_str(), band.score, band.min_score)
                .unwrap_or_else(|e| panic!("{}: band {} rejected: {e}", case.id, band.name))
        })
        .collect();
    ScorecardScale::new(case.id.as_str(), levels, None)
        .unwrap_or_else(|e| panic!("{}: scale rejected: {e}", case.id))
}

#[test]
fn scorecard_classification_covers_the_domain_as_reference() {
    let suite = load();
    assert_eq!(suite.scales.len(), 2);
    for case in &suite.scales {
        let scale = build_scale(case);
        for row in &case.classify {
            let level = scale
                .classify(row.score)
                .unwrap_or_else(|e| panic!("{}: score {:e} rejected: {e}", case.id, row.score));
            assert_eq!(
                level.get_name(),
                row.band,
                "{}: score {:e}",
                case.id,
                row.score
            );
        }
        for &score in case
            .out_of_domain
            .iter()
            .chain(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY])
        {
            let err = scale
                .classify(score)
                .expect_err("score outside [0, 100]")
                .to_string();
            assert!(err.contains("must be finite in [0, 100]"), "{err}");
        }
    }
}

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
