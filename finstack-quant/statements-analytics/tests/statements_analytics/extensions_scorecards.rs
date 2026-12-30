//! Credit scorecards: evidence, units, weighting, matrices and notches. The
//! expected scores are worked by hand from the scales and weights shown.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec};
use finstack_quant_statements_analytics::extensions::{
    CreditScorecardExtension, MinimumCheck, ScorecardConfig, ScorecardReport, ScorecardStatus,
    internal_scorecard_template,
};
use serde_json::{Value, json};

/// Quarterly USD debt, EBITDA and interest; the last two quarters are forecasts.
fn model_with(debt: [f64; 4], ebitda: [f64; 4], interest: [f64; 4]) -> ModelBuilder {
    let mut builder = ModelBuilder::new("borrower");
    builder.source_snapshot("accounts-2025");
    builder
        .periods("2025Q1..Q4", Some("2025Q2"))
        .expect("periods");
    for (node, values) in [
        ("total_debt", debt),
        ("ebitda", ebitda),
        ("interest_expense", interest),
    ] {
        let cells: Vec<_> = (1..=4)
            .zip(values)
            .map(|(quarter, value)| {
                (
                    PeriodId::quarter(2025, quarter).expect("quarter"),
                    AmountOrScalar::amount(value, finstack_quant_core::currency::Currency::USD)
                        .expect("amount"),
                )
            })
            .collect();
        builder.value(node, &cells);
    }
    builder
}

/// Leverage of 3.0x and coverage of 5.0x in every quarter.
fn borrower() -> (FinancialModelSpec, StatementResult) {
    run(model_with([300.0; 4], [100.0; 4], [20.0; 4]))
}

fn run(builder: ModelBuilder) -> (FinancialModelSpec, StatementResult) {
    let model = builder.build().expect("model");
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    (model, results)
}

/// A of 80 points from 75, B of 60 from 40 and C of 20 from 0.
fn scale() -> Value {
    json!({"id": "policy", "source": "Test policy", "scale": {"scale_name": "Policy", "ratings": [
        {"name": "A", "score": 80.0, "min_score": 75.0},
        {"name": "B", "score": 60.0, "min_score": 40.0},
        {"name": "C", "score": 20.0, "min_score": 0.0}
    ]}})
}

fn metric(name: &str, weight: f64, formula: &str, direction: &str, bands: Value) -> Value {
    json!({"name": name, "weight": weight, "scoring": {
        "kind": "metric", "formula": formula, "unit": {"type": "scalar"},
        "direction": direction, "bands": bands
    }})
}

fn leverage(weight: f64) -> Value {
    metric(
        "leverage",
        weight,
        "total_debt / ebitda",
        "lower_is_better",
        json!({"A": [0.0, 2.0], "B": [2.0, 4.0], "C": [4.0, 10.0]}),
    )
}

fn coverage(weight: f64) -> Value {
    metric(
        "coverage",
        weight,
        "ebitda / interest_expense",
        "higher_is_better",
        json!({"A": [5.0, 100.0], "B": [3.0, 5.0], "C": [0.0, 3.0]}),
    )
}

/// One weighted group of `factors`, graded for 2025Q2.
fn weighted(factors: Value) -> Value {
    json!({
        "template": {
            "name": "Test card", "source": "Test policy", "edition": "3", "date": "2026-01-31",
            "scales": [scale()], "rating_scale": "policy",
            "groups": [{"name": "financial", "factors": factors}],
            "aggregation": {"kind": "weighted", "weights": {"financial": 1.0}}
        },
        "period": "2025Q2"
    })
}

fn config(value: Value) -> ScorecardConfig {
    serde_json::from_value(value).expect("scorecard JSON")
}

fn grade(value: Value, run: &(FinancialModelSpec, StatementResult)) -> ScorecardReport {
    CreditScorecardExtension::new(config(value))
        .expect("valid scorecard")
        .execute(&run.0, &run.1)
        .expect("report")
}

fn rejected(value: Value) -> String {
    config(value).validate().expect_err("rejected").to_string()
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} against {expected}"
    );
}

/// Leverage earns 60 points at 60% and coverage 80 at 40%: 68 points, a B.
#[test]
fn complete_evidence_gives_the_weighted_grade_and_its_source() {
    let report = grade(weighted(json!([leverage(0.6), coverage(0.4)])), &borrower());

    assert_eq!(report.status, ScorecardStatus::Complete);
    close(report.total_score.expect("score"), 68.0);
    assert_eq!(report.rating.as_deref(), Some("B"));
    assert_eq!(report.message, "Internal score: B");
    assert_eq!(
        (
            report.template.as_str(),
            report.source.as_str(),
            report.edition.as_str()
        ),
        ("Test card", "Test policy", "3")
    );
    assert_eq!(report.rating_scale_source, "Test policy");
    assert!(!report.forecast);
    assert_eq!(report.minimum_check, None);
    close(report.factors[0].value.expect("leverage"), 3.0);
    close(report.factors[1].effective_weight, 0.4);
}

/// Record 14: 60% of the weight scores 80 points and the other 40% is missing.
#[test]
fn short_evidence_withholds_the_grade_unless_a_share_is_elected() {
    let missing = metric(
        "coverage",
        0.4,
        "lag(ebitda, 3) / ebitda",
        "higher_is_better",
        json!({"A": [0.0, 100.0]}),
    );
    let run = run(model_with([150.0; 4], [100.0; 4], [20.0; 4]));
    let mut card = weighted(json!([leverage(0.6), missing]));
    card["min_rating"] = json!("C");

    let report = grade(card.clone(), &run);
    assert_eq!(report.status, ScorecardStatus::Incomplete);
    close(report.coverage, 0.6);
    assert_eq!((report.rating, report.total_score), (None, None));
    assert_eq!(report.minimum_check, Some(MinimumCheck::Incomplete));
    assert!(report.factors[1].reason.is_some());

    card["template"]["min_evidence"] = json!(0.6);
    let report = grade(card.clone(), &run);
    assert_eq!(report.status, ScorecardStatus::Partial);
    close(report.total_score.expect("score"), 80.0);
    assert_eq!(report.rating.as_deref(), Some("A"));
    assert_eq!(report.minimum_check, Some(MinimumCheck::Incomplete));
    close(report.factors[0].weight, 0.6);
    close(report.factors[0].effective_weight, 1.0);
    assert_eq!(
        report.message,
        "Advisory internal score on 60% of the evidence: A"
    );

    card["template"]["min_evidence"] = json!(0.61);
    assert_eq!(grade(card, &run).status, ScorecardStatus::Incomplete);
}

#[test]
fn a_minimum_passes_on_equality_and_fails_below() {
    let run = borrower();
    for (minimum, expected) in [
        ("A", MinimumCheck::Failed),
        ("B", MinimumCheck::Passed),
        ("C", MinimumCheck::Passed),
    ] {
        let mut card = weighted(json!([leverage(1.0)]));
        card["min_rating"] = json!(minimum);
        let report = grade(card, &run);
        assert_eq!(report.minimum_check, Some(expected), "{minimum}");
        assert_eq!(report.rating.as_deref(), Some("B"));
    }
}

/// 200 and 400 of debt on 100 of EBITDA sit on leverage's shared ends; EBITDA of 100
/// on interest of 20 on coverage's.
#[test]
fn a_shared_band_end_gets_the_better_grade() {
    for (debt, expected) in [(200.0, "A"), (200.1, "B"), (400.0, "B"), (400.1, "C")] {
        let run = run(model_with([debt; 4], [100.0; 4], [20.0; 4]));
        let report = grade(weighted(json!([leverage(0.5), coverage(0.5)])), &run);
        assert_eq!(
            report.factors[0].rating.as_deref(),
            Some(expected),
            "{debt}"
        );
        assert_eq!(report.factors[1].rating.as_deref(), Some("A"));
    }
}

#[test]
fn a_value_outside_the_bands_is_not_evidence() {
    let run = run(model_with([1_100.0; 4], [100.0; 4], [20.0; 4]));
    let report = grade(weighted(json!([leverage(1.0)])), &run);
    assert_eq!(report.status, ScorecardStatus::Incomplete);
    assert_eq!(report.factors[0].value, Some(11.0));
    let reason = report.factors[0].reason.as_deref().expect("reason");
    assert!(reason.contains("outside the scored range"), "{reason}");
}

#[test]
fn a_zero_weight_turns_a_factor_off() {
    let missing = metric(
        "off",
        0.0,
        "lag(ebitda, 3) / ebitda",
        "higher_is_better",
        json!({"A": [0.0, 1.0]}),
    );
    let report = grade(weighted(json!([leverage(2.0), missing])), &borrower());
    assert_eq!(report.status, ScorecardStatus::Complete);
    close(report.coverage, 1.0);
    assert!(rejected(weighted(json!([leverage(0.0)]))).contains("total weight"));
    assert!(rejected(weighted(json!([leverage(-1.0)]))).contains("leverage"));
}

#[test]
fn bands_must_cover_one_domain_in_order() {
    let with = |direction: &str, bands: Value| {
        rejected(weighted(json!([metric("m", 1.0, "1", direction, bands)])))
    };
    for (direction, bands) in [
        ("lower_is_better", json!({"A": [0.0, 1.0], "B": [1.5, 2.0]})),
        ("lower_is_better", json!({"A": [0.0, 1.5], "B": [1.0, 2.0]})),
        (
            "higher_is_better",
            json!({"A": [0.0, 1.0], "B": [1.0, 2.0]}),
        ),
    ] {
        let error = with(direction, bands);
        assert!(error.contains("gap, overlap"), "{error}");
    }
    assert!(with("lower_is_better", json!({"A": [1.0, 1.0]})).contains("band [1, 1]"));
    assert!(with("lower_is_better", json!({})).contains("no bands"));
    assert!(with("lower_is_better", json!({"D": [0.0, 1.0]})).contains("'m' band"));
    assert!(
        with(
            "lower_is_better",
            json!({"A": [0.0, 1.0], " a ": [1.0, 2.0]})
        )
        .contains("repeats")
    );
}

#[test]
fn a_formula_must_have_the_declared_units() {
    let (model, results) = borrower();
    let error = |formula: &str, unit: Value| {
        let mut factor = leverage(1.0);
        factor["scoring"]["formula"] = json!(formula);
        factor["scoring"]["unit"] = unit;
        CreditScorecardExtension::new(config(weighted(json!([factor]))))
            .expect("valid scorecard")
            .execute(&model, &results)
            .expect_err("units")
            .to_string()
    };
    let scalar = json!({"type": "scalar"});
    assert!(error("total_debt", scalar.clone()).contains("declares Scalar"));
    assert!(
        error("total_debt", json!({"type": "monetary", "currency": "EUR"})).contains("declares")
    );
    assert!(error("total_debt / cash", scalar.clone()).contains("cash"));
    let error = error("total_debt + ratio(ebitda, ebitda)", scalar);
    assert!(error.contains("total_debt"), "{error}");
}

#[test]
fn results_must_come_from_the_model_and_a_named_snapshot() {
    let (model, results) = borrower();
    let (other, _) = run(model_with([301.0; 4], [100.0; 4], [20.0; 4]));
    let card = CreditScorecardExtension::new(config(weighted(json!([leverage(1.0)]))))
        .expect("valid scorecard");
    let error = card.execute(&other, &results).expect_err("other model");
    assert!(error.to_string().contains("does not match"), "{error}");

    let mut unsourced = model;
    unsourced.source_snapshot = None;
    let results = Evaluator::new().evaluate(&unsourced).expect("evaluation");
    let error = card.execute(&unsourced, &results).expect_err("no snapshot");
    assert!(error.to_string().contains("source_snapshot"), "{error}");
}

/// EBITDA over the last four quarters is 400 in 2025Q4, so 1,200 of debt is 3.0x.
/// In 2025Q2 there are only two quarters, so there is no value yet.
#[test]
fn formulas_read_history_and_never_later_periods() {
    let trailing = |period: &str| {
        let mut card = weighted(json!([metric(
            "leverage",
            1.0,
            "total_debt / ttm(ebitda)",
            "lower_is_better",
            json!({"A": [0.0, 2.0], "B": [2.0, 4.0]}),
        )]));
        card["period"] = json!(period);
        let run = run(model_with(
            [1_200.0; 4],
            [70.0, 90.0, 110.0, 130.0],
            [20.0; 4],
        ));
        grade(card, &run)
    };
    let year = trailing("2025Q4");
    close(year.factors[0].value.expect("value"), 3.0);
    assert!(year.forecast);
    let half = trailing("2025Q2");
    assert_eq!(half.status, ScorecardStatus::Incomplete);
    assert!(!half.forecast);

    let mut card = weighted(json!([leverage(1.0)]));
    card["period"] = json!("2030Q1");
    let (model, results) = borrower();
    let error = CreditScorecardExtension::new(config(card))
        .expect("valid scorecard")
        .execute(&model, &results)
        .expect_err("unknown period");
    assert!(error.to_string().contains("2030Q1"), "{error}");
}

fn analyst(name: &str) -> Value {
    json!({"name": name, "weight": 1.0, "scoring": {"kind": "analyst"}})
}

/// Business grade by financial grade, both entered by the analyst.
fn matrix(business: &str, financial: &str) -> Value {
    let mut card = weighted(json!([analyst("financial")]));
    card["template"]["groups"] = json!([
        {"name": "business", "factors": [analyst("business")]},
        {"name": "financial", "factors": [analyst("financial")]}
    ]);
    card["template"]["aggregation"] = json!({
        "kind": "matrix", "rows": "business", "columns": "financial",
        "grades": {
            "A": {"A": "A", "B": "A", "C": "B"},
            "B": {"A": "A", "B": "B", "C": "C"},
            "C": {"A": "B", "B": "C", "C": "C"}
        }
    });
    card["analyst_scores"] = json!({
        "business": {"rating": business, "rationale": "Site visit"},
        "financial": {"rating": financial, "rationale": "Audited accounts"}
    });
    card
}

#[test]
fn a_matrix_reads_every_cell_by_row_and_column() {
    let run = borrower();
    for (business, financial, expected) in [
        ("A", "A", "A"),
        ("A", "B", "A"),
        ("A", "C", "B"),
        ("B", "A", "A"),
        ("B", "B", "B"),
        ("B", "C", "C"),
        ("C", "A", "B"),
        ("C", "B", "C"),
        ("C", "C", "C"),
    ] {
        let report = grade(matrix(business, financial), &run);
        assert_eq!(
            report.rating.as_deref(),
            Some(expected),
            "{business} {financial}"
        );
        assert_eq!(report.total_score, None);
        assert_eq!(report.factors[0].rationale.as_deref(), Some("Site visit"));
    }

    let mut unscored = matrix("A", "A");
    unscored["analyst_scores"]
        .as_object_mut()
        .expect("scores")
        .remove("financial");
    let report = grade(unscored, &run);
    assert_eq!(report.status, ScorecardStatus::Incomplete);
    assert_eq!(report.coverage, 0.0);
    assert_eq!(report.groups[0].rating.as_deref(), Some("A"));
}

#[test]
fn a_matrix_and_analyst_scores_are_checked() {
    let mut hole = matrix("A", "A");
    hole["template"]["aggregation"]["grades"]["B"]
        .as_object_mut()
        .expect("row")
        .remove("C");
    let error = rejected(hole);
    assert!(
        error.contains("row 'B'") && error.contains("'C'"),
        "{error}"
    );

    let mut same = matrix("A", "A");
    same["template"]["aggregation"]["columns"] = json!("business");
    assert!(rejected(same).contains("exactly two groups"));

    let mut silent = matrix("A", "A");
    silent["analyst_scores"]["business"]["rationale"] = json!("  ");
    assert!(rejected(silent).contains("'business'"));

    let mut stray = matrix("A", "A");
    stray["analyst_scores"]["managment"] = json!({"rating": "A", "rationale": "x"});
    assert!(rejected(stray).contains("'managment'"));
}

fn notched(rules: Value, cap: Option<u32>, entries: &[(&str, i32)]) -> Value {
    let mut card = matrix("B", "B");
    card["template"]["adjustments"] = rules;
    if let Some(cap) = cap {
        card["template"]["max_total_notches"] = json!(cap);
    }
    card["adjustments"] = entries
        .iter()
        .map(|(name, notches)| {
            json!({"name": name, "notches": notches, "date": "2026-02-01", "rationale": "Committee"})
        })
        .collect();
    card
}

#[test]
fn notches_are_capped_by_rule_in_total_and_by_the_scale() {
    let run = borrower();
    let rules = || {
        json!([
            {"name": "liquidity", "max_up": 0, "max_down": 2},
            {"name": "peers", "max_up": 2, "max_down": 2}
        ])
    };
    // The anchor is B, one level from either end of the scale.
    for (cap, entries, notches, rating) in [
        (None, vec![("peers", 1)], 1, "A"),
        (None, vec![("peers", 1), ("liquidity", -1)], 0, "B"),
        (None, vec![("peers", 2)], 1, "A"),
        (None, vec![("peers", -2), ("liquidity", -2)], -1, "C"),
        (Some(0), vec![("peers", 2)], 0, "B"),
    ] {
        let report = grade(notched(rules(), cap, &entries), &run);
        assert_eq!(report.anchor_rating.as_deref(), Some("B"));
        assert_eq!(report.notches, Some(notches), "{entries:?}");
        assert_eq!(report.rating.as_deref(), Some(rating), "{entries:?}");
        assert_eq!(report.adjustments.len(), entries.len());
    }

    let error = rejected(notched(rules(), None, &[("liquidity", 1)]));
    assert!(error.contains("'liquidity' allows 0 notches up"), "{error}");
    assert!(rejected(notched(rules(), None, &[("esg", 1)])).contains("'esg'"));
    let mut silent = notched(rules(), None, &[("peers", 1)]);
    silent["adjustments"][0]["rationale"] = json!("");
    assert!(rejected(silent).contains("'peers'"));
}

/// Business risk is 85 x 70% + 50 x 30% = 74.5, Strong. Debt of 1,600 on 400 of
/// EBITDA is 4.0x and EBITDA over 100 of interest is 4.0x, both Fair. Strong by Fair
/// is a 2, and one notch down for liquidity makes it a 3.
#[test]
fn the_bundled_template_grades_a_borrower() {
    let run = run(model_with([1_600.0; 4], [100.0; 4], [25.0; 4]));
    let card = json!({
        "template": internal_scorecard_template().expect("template"),
        "period": "2025Q4",
        "analyst_scores": {
            "market_position": {"rating": "Strong", "rationale": "Leading share"},
            "diversification": {"rating": "Fair", "rationale": "Two products"},
            "earnings_stability": {"rating": "Strong", "rationale": "Long contracts"}
        },
        "adjustments": [{
            "name": "liquidity", "notches": -1, "date": "2026-02-01",
            "rationale": "Revolver matures within a year"
        }],
        "min_rating": "4"
    });
    let report = grade(card, &run);
    close(report.groups[0].score.expect("business risk"), 74.5);
    assert_eq!(report.groups[1].rating.as_deref(), Some("Fair"));
    assert_eq!(report.anchor_rating.as_deref(), Some("2"));
    assert_eq!(report.rating.as_deref(), Some("3"));
    assert_eq!(report.minimum_check, Some(MinimumCheck::Passed));
    assert!(report.forecast);

    let table = report.to_factors_table().expect("table");
    assert_eq!(table.get_row_count(), 5);
    assert_eq!(report.to_groups_table().expect("table").get_row_count(), 2);
    assert_eq!(report.to_table().expect("table").get_row_count(), 1);
}
