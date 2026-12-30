//! Generic ratings and scorecard scales against hand-derived references
//! (record CORE-CONVENTIONS-019).
//!
//! `core/rating_reference.json` is written by
//! `goldens/generators/academic/rating_reference.py` from the published S&P,
//! Moody's and Fitch long-term symbol lists and the record's accepted rules:
//! ladder positions, grade predicates, buckets, Moody's rendering, every
//! ordered comparison and notch distance, the human alias and wire tables, and
//! full-domain classification of two illustrative scales at every boundary,
//! its adjacent binary64 values and the domain ends. The registry and scale
//! boundary rows of the record are arranged literally below.

use std::cmp::Ordering;

use finstack_quant_core::rating_scales::{RatingLevel, ScorecardScale};
use finstack_quant_core::types::CreditRating;
use finstack_quant_goldens::data_path;
use finstack_quant_test_utils::golden::SuiteMeta;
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
    let path = data_path("core/rating_reference.json");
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
