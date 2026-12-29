//! Covenant bridge and borrower watchlist on the Juniper filings.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_covenants::{
    Covenant, CovenantEngine, CovenantOutcome, CovenantScope, CovenantSpec, CovenantType,
};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CovenantObservationBinding, CovenantStatementUnit,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements_analytics::analysis::{
    CovenantBridge, CovenantBridgePoint, CovenantCushionBinding, CreditWatchlistSpec,
    FinancialReviewSpec, StatementCovenantAssessment, StatementCovenantSpec, WatchStatus,
    WatchlistBorrower, WatchlistRow, assess_statement_covenants, covenant_bridge, credit_watchlist,
    financial_review,
};
use std::collections::BTreeMap;
use time::macros::date;

const STUDY: &str = include_str!("../../../tests/fixtures/credit_review.json");
const REVIEW: Date = date!(2026 - 02 - 15);

type Run = (StatementCovenantAssessment, StatementResult);

/// Maximum 5.0x leverage tested on trailing amounts in USD millions.
fn leverage(amounts: &[(f64, f64)], cutoff: Date) -> Run {
    leverage_of("borrower", amounts, cutoff)
}

fn leverage_of(model_id: &str, amounts: &[(f64, f64)], cutoff: Date) -> Run {
    let quarters: Vec<_> = (0..amounts.len())
        .map(|i| PeriodId::quarter(2025, 5 - amounts.len() as u8 + i as u8).unwrap())
        .collect();
    let usd = |value: fn(&(f64, f64)) -> f64| -> Vec<_> {
        let money = |row| Money::new(value(row), Currency::USD).unwrap();
        quarters
            .iter()
            .copied()
            .zip(amounts.iter().map(money))
            .collect()
    };
    let mut model = ModelBuilder::new(model_id);
    let (first, last) = (quarters[0], quarters[quarters.len() - 1]);
    model.periods(&format!("{first}..{last}"), None).unwrap();
    model.source_snapshot(format!("filings-{cutoff}"));
    model.value_money("debt", &usd(|row| row.0));
    model.value_money("ebitda", &usd(|row| row.1));
    model.compute("leverage", "ratio(debt, ebitda)").unwrap();
    let model = model.build().unwrap();
    let cut = ObservationCutoff::Through(cutoff);
    let results = Evaluator::new()
        .evaluate_with_market(&model, &MarketContext::new(), cutoff, cut)
        .unwrap();

    let mut engine = CovenantEngine::default();
    let covenant = Covenant::new(
        CovenantType::MaxTotalLeverage { threshold: 5.0 },
        "max_leverage",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    engine.add_spec(
        CovenantSpec::with_metric(covenant, "leverage").with_denominator_metric("ebitda"),
    );
    let binding = |node: &str, unit| CovenantObservationBinding {
        node: node.into(),
        unit,
    };
    let currency = Currency::USD;
    let spec = StatementCovenantSpec {
        scope: CovenantScope::Maintenance,
        covenant_ids: vec!["max_leverage".into()],
        periods: quarters,
        observed_through: cutoff,
        bindings: BTreeMap::from([
            (
                "leverage".into(),
                binding("leverage", CovenantStatementUnit::Ratio),
            ),
            (
                "ebitda".into(),
                binding("ebitda", CovenantStatementUnit::Money { currency }),
            ),
        ]),
    };
    let tests = assess_statement_covenants(&engine, &model, &results, &spec).unwrap();
    (tests, results)
}

fn point((assessment, results): &Run, quarter: u8) -> CovenantBridgePoint<'_> {
    CovenantBridgePoint {
        assessment,
        results,
        period: PeriodId::quarter(2025, quarter).unwrap(),
    }
}

fn binding() -> CovenantCushionBinding {
    CovenantCushionBinding {
        covenant_id: "max_leverage".into(),
        numerator_node: Some("debt".into()),
        denominator_node: Some("ebitda".into()),
    }
}

fn check(bridge: &CovenantBridge, effects: [f64; 3], change: f64) {
    let actual = [
        bridge.numerator_effect,
        bridge.denominator_effect,
        bridge.interaction,
        bridge.change,
        actual_ratio_change(bridge),
    ];
    let expected = [effects[0], effects[1], effects[2], change, change];
    for (a, e) in actual.into_iter().zip(expected) {
        assert!((a - e).abs() < 1e-12, "{actual:?} != {expected:?}");
    }
}

/// The three effects must add up to the change in the tested ratio.
fn actual_ratio_change(bridge: &CovenantBridge) -> f64 {
    bridge.numerator_effect + bridge.denominator_effect + bridge.interaction
}

#[test]
fn bridge_explains_the_juniper_restatement() {
    // The March amendment cut Q4 EBITDA from 30 to 28, so trailing EBITDA
    // fell from 100 to 98 against debt of 400.
    let filed = leverage(&[(400.0, 100.0)], REVIEW);
    let restated = leverage(&[(400.0, 98.0)], date!(2026 - 03 - 06));
    let bridge = covenant_bridge(point(&filed, 4), point(&restated, 4), &binding()).unwrap();
    check(&bridge, [0.0, 0.0816326530612245, 0.0], 0.0816326530612245);
    assert_eq!(bridge.before.observed_through, REVIEW);
    assert_eq!(bridge.after.observed_through, date!(2026 - 03 - 06));
    assert_eq!(bridge.before.outcome, CovenantOutcome::Passed);
    assert_eq!(bridge.before.threshold, Some(5.0));
    assert!((bridge.before.headroom.unwrap() - 1.0).abs() < 1e-12);
    assert!((bridge.after.headroom.unwrap() - 0.9183673469387755).abs() < 1e-12);

    // 5 of leases reclassified as debt in the same amendment.
    let leases = leverage(&[(405.0, 98.0)], date!(2026 - 03 - 06));
    let bridge = covenant_bridge(point(&filed, 4), point(&leases, 4), &binding()).unwrap();
    let effects = [0.05, 0.0816326530612245, 0.0010204081632653062];
    check(&bridge, effects, 0.1326530612244898);
}

#[test]
fn bridge_compares_two_quarters_and_rejects_unusable_sides() {
    let run = leverage(&[(400.0, 100.0), (450.0, 80.0)], REVIEW);
    let bridge = covenant_bridge(point(&run, 3), point(&run, 4), &binding()).unwrap();
    check(&bridge, [0.5, 1.0, 0.125], 1.625);
    assert_eq!(bridge.after.outcome, CovenantOutcome::Breached);

    let other = leverage(&[(400.0, 100.0), (450.0, 90.0)], REVIEW);
    let mixed = CovenantBridgePoint {
        results: &other.1,
        ..point(&run, 4)
    };
    assert!(covenant_bridge(point(&run, 3), mixed, &binding()).is_err());
    assert!(covenant_bridge(point(&run, 2), point(&run, 4), &binding()).is_err());
    for (numerator, denominator) in [(None, Some("ebitda")), (Some("ebitda"), Some("ebitda"))] {
        let wrong = CovenantCushionBinding {
            numerator_node: numerator.map(str::to_owned),
            denominator_node: denominator.map(str::to_owned),
            ..binding()
        };
        assert!(covenant_bridge(point(&run, 3), point(&run, 4), &wrong).is_err());
    }
    let negative = leverage(&[(400.0, -10.0)], REVIEW);
    assert!(covenant_bridge(point(&run, 3), point(&negative, 4), &binding()).is_err());
}

#[test]
fn bridge_rejects_two_different_borrowers() {
    let juniper = leverage_of("juniper", &[(400.0, 100.0)], REVIEW);
    let alder = leverage_of("alder", &[(336.0, 70.0)], REVIEW);
    let error = covenant_bridge(point(&juniper, 4), point(&alder, 4), &binding())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("juniper") && error.contains("alder"),
        "{error}"
    );
}

fn filings(issuer: &str, as_of: Date) -> FinancialReviewSpec {
    let mut study: serde_json::Value = serde_json::from_str(STUDY).unwrap();
    let mut spec: FinancialReviewSpec =
        serde_json::from_value(study["financial_review"].take()).unwrap();
    spec.issuer = issuer.into();
    spec.as_of = as_of;
    spec
}

fn borrower(issuer: &str, ebitda: Option<f64>) -> WatchlistBorrower {
    WatchlistBorrower {
        review: financial_review(&filings(issuer, REVIEW)).unwrap(),
        covenants: ebitda.map(|ebitda| leverage(&[(400.0, ebitda)], REVIEW).0),
    }
}

fn watchlist(borrowers: Vec<WatchlistBorrower>) -> CreditWatchlistSpec {
    CreditWatchlistSpec {
        as_of: REVIEW,
        maximum_filing_age: 60,
        minimum_headroom: 0.1,
        flags: Vec::new(),
        borrowers,
    }
}

fn order(rows: &[WatchlistRow]) -> Vec<(usize, &str, WatchStatus)> {
    rows.iter()
        .map(|row| (row.rank, row.issuer.as_str(), row.status))
        .collect()
}

#[test]
fn watchlist_ranks_breach_then_missing_evidence_then_headroom() {
    use WatchStatus::{Breach, Clear, LowHeadroom, Unresolved};
    // Leverage of 5.33x, 4.17x, 4.60x and 4.55x against 5.0x.
    let mut spec = watchlist(vec![
        borrower("Clear B", Some(96.0)),
        borrower("Clear A", Some(96.0)),
        borrower("Tight", Some(88.0)),
        borrower("Tighter", Some(87.0)),
        borrower("Untested", None),
        borrower("Broken", Some(75.0)),
    ]);
    let rows = credit_watchlist(&spec).unwrap();
    assert_eq!(
        order(&rows),
        [
            (1, "Broken", Breach),
            (2, "Untested", Unresolved),
            (3, "Tighter", LowHeadroom),
            (4, "Tight", LowHeadroom),
            (5, "Clear A", Clear),
            (6, "Clear B", Clear),
        ]
    );
    assert_eq!(rows[0].covenant_id.as_deref(), Some("max_leverage"));
    assert!((rows[2].headroom.unwrap() - 0.08045977011494253).abs() < 1e-12);
    assert_eq!(rows[1].headroom, None);
    assert_eq!(rows[1].reasons[0].detail, "covenant_tests");
    assert!(rows[4].reasons.is_empty());
    // The year ended 46 days before the review.
    assert_eq!(rows[4].filing_age, Some(46));

    // A borrower without any filing is unresolved as well.
    spec.borrowers.truncate(2);
    spec.borrowers[0].review.quarters.clear();
    let rows = credit_watchlist(&spec).unwrap();
    assert_eq!(order(&rows)[0], (1, "Clear B", Unresolved));
    assert_eq!(rows[0].reasons[0].detail, "filings");
}

#[test]
fn stale_filings_and_escalated_flags_follow_headroom() {
    use WatchStatus::{Clear, Flagged, StaleFiling};
    // At this date the last published quarter is Q3.
    let mut late = borrower("Late", Some(96.0));
    late.review.quarters.pop();
    let mut flagged = borrower("Flagged", Some(96.0));
    let quarter = flagged.review.quarters.last_mut().unwrap();
    quarter.flags = vec!["check:one".into(), "check:two".into()];
    let mut spec = watchlist(vec![borrower("Clear", Some(96.0)), flagged, late]);
    spec.flags = vec!["check:two".into()];
    let rows = credit_watchlist(&spec).unwrap();
    assert_eq!(
        order(&rows),
        [
            (1, "Late", StaleFiling),
            (2, "Flagged", Flagged),
            (3, "Clear", Clear),
        ]
    );
    assert_eq!(rows[0].filing_age, Some(138));
    assert_eq!(rows[1].reasons.len(), 1);
    assert_eq!(rows[1].reasons[0].detail, "check:two");
    spec.maximum_filing_age = 138;
    let rows = credit_watchlist(&spec).unwrap();
    assert_eq!(rows[0].issuer, "Flagged");
}

#[test]
fn filings_after_the_review_date_never_change_a_rank() {
    let spec = watchlist(vec![borrower("Juniper", Some(96.0))]);
    let before = credit_watchlist(&spec).unwrap();
    let mut later = filings("Juniper", REVIEW);
    let amendment = later.observations.last_mut().unwrap();
    assert!(amendment.available > REVIEW);
    amendment.ebitda = Some(1.0);
    let mut changed = spec.clone();
    changed.borrowers[0].review = financial_review(&later).unwrap();
    assert_eq!(credit_watchlist(&changed).unwrap(), before);

    // Evidence prepared at another date is refused.
    let mut ahead = spec.clone();
    let next = filings("Juniper", date!(2026 - 03 - 06));
    ahead.borrowers[0].review = financial_review(&next).unwrap();
    assert!(credit_watchlist(&ahead).is_err());
    ahead.borrowers[0].review.as_of = REVIEW;
    assert!(credit_watchlist(&ahead).is_err());
    let mut ahead = spec;
    let tests = leverage(&[(400.0, 96.0)], date!(2026 - 03 - 06)).0;
    ahead.borrowers[0].covenants = Some(tests);
    assert!(credit_watchlist(&ahead).is_err());
}

#[test]
fn watchlist_rejects_bad_limits_and_repeated_issuers() {
    let spec = watchlist(vec![borrower("Juniper", None)]);
    let mut bad = spec.clone();
    bad.maximum_filing_age = -1;
    assert!(credit_watchlist(&bad).is_err());
    for headroom in [-0.1, f64::NAN] {
        let mut bad = spec.clone();
        bad.minimum_headroom = headroom;
        assert!(credit_watchlist(&bad).is_err());
    }
    let mut bad = spec;
    bad.borrowers.push(bad.borrowers[0].clone());
    assert!(credit_watchlist(&bad).is_err());
}
