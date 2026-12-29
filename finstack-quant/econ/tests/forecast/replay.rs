//! Information timing of the quarterly borrower replay, on the public kernels.

use finstack_quant_econ::{ForecastPoint, ReleasePolicy};
use std::collections::BTreeMap;

#[path = "../../examples/quarterly_borrower/replay.rs"]
mod engine;
use engine::{Archive, Book, Decision, Fixture, Q4, SCORED, replay, score};

const REPLICATIONS: usize = 9;
const BENCHMARKS: [&str; 3] = ["management", "seasonal", "supplied"];

/// Replay the decisions from `first` onward on a copy of the fixture.
fn run(fixture: Fixture, first: &str) -> (Archive, Book) {
    let decisions = since(&fixture, first);
    let mut simulation = fixture.simulation;
    simulation.replications = REPLICATIONS;
    let mut archive = Archive::new(fixture).unwrap();
    let book = replay(&mut archive, &decisions, &simulation, Book::default()).unwrap();
    (archive, book)
}

fn since(fixture: &Fixture, first: &str) -> Vec<Decision> {
    let days = fixture.decisions.iter();
    days.filter(|d| d.id.as_str() >= first).cloned().collect()
}

fn value(book: &Book, id: &str, model: &str) -> Option<f64> {
    let mut rows = book.forecasts.iter();
    rows.find(|f| f.schedule_id == id && f.model == model)
        .unwrap()
        .value
}

/// Signed errors of the benchmarks on one decision, in USD.
fn errors(
    archive: &Archive,
    book: &Book,
    id: &str,
    models: &[&str],
    policy: ReleasePolicy,
) -> Vec<f64> {
    let one = Book {
        schedule: book
            .schedule
            .iter()
            .filter(|s| s.id == id)
            .cloned()
            .collect(),
        forecasts: book
            .forecasts
            .iter()
            .filter(|f| f.schedule_id == id)
            .cloned()
            .collect(),
    };
    let result = score(archive, &one, models, policy).unwrap();
    assert_eq!(result.matched, 1);
    models
        .iter()
        .map(|m| result.summaries[0].scores[*m].bias)
        .collect()
}

#[test]
fn guidance_and_actuals_enter_only_when_published() {
    let fixture = Fixture::load().unwrap();
    let (archive, book) = run(fixture.clone(), "2025-09-30");
    let (september, october) = ("2025-09-30-h1", "2025-10-03-h0");
    // Fixture guidance and the Q4 2024 filing, in USD.
    assert_eq!(value(&book, september, "management"), Some(10e6));
    assert_eq!(value(&book, september, "seasonal"), Some(12e6));
    assert_eq!(value(&book, september, "supplied"), Some(6e6));
    assert_eq!(value(&book, october, "management"), Some(8e6));

    // The first report was 4m and the revision 3m.
    let error = |id, models, policy| errors(&archive, &book, id, models, policy);
    assert_eq!(
        error(september, &BENCHMARKS, ReleasePolicy::First),
        [6e6, 8e6, 2e6]
    );
    assert_eq!(
        error(september, &BENCHMARKS, ReleasePolicy::Latest),
        [7e6, 9e6, 3e6]
    );
    let later = ["management", "dynamic"];
    assert_eq!(error(october, &later, ReleasePolicy::First)[0], 4e6);
    assert_eq!(error(october, &later, ReleasePolicy::Latest)[0], 5e6);

    // Restating the outcome after every decision changes the score alone.
    let mut restated = fixture;
    let last = restated.decisions.last().unwrap().cutoff;
    for r in &mut restated.releases {
        if r.entity == engine::ISSUER && r.name == "fcf" && r.period == Q4 && r.available > last {
            r.value -= 1e6;
        }
    }
    let (archive, revised) = run(restated, "2025-09-30");
    assert_eq!(revised.forecasts, book.forecasts);
    assert_eq!(
        errors(
            &archive,
            &revised,
            september,
            &BENCHMARKS,
            ReleasePolicy::First
        ),
        [7e6, 9e6, 3e6]
    );
}

#[test]
fn late_values_of_unused_series_leave_the_forecast_unchanged() {
    let fixture = Fixture::load().unwrap();
    let (_, book) = run(fixture.clone(), "2025-09-30");
    // Debt drives the interest equation, not the cash-flow equation.
    let mut changed = fixture;
    let mut moved = 0;
    for r in &mut changed.releases {
        if r.entity == engine::ISSUER && r.name == "debt" {
            r.available += 400;
            r.value *= 2.0;
            moved += 1;
        }
    }
    assert_eq!(moved, 69);
    assert_eq!(run(changed, "2025-09-30").1.forecasts, book.forecasts);
}

#[test]
fn one_decision_reproduces_its_rows_of_the_longer_run() {
    let fixture = Fixture::load().unwrap();
    let (mut archive, book) = run(fixture.clone(), "2025-03-31");
    let day = since(&fixture, "2025-12-30").remove(0);
    let earlier = |id: &str| {
        book.schedule
            .iter()
            .any(|s| s.id == id && s.decision < day.decision)
    };
    let history = Book {
        schedule: book
            .schedule
            .iter()
            .filter(|s| s.decision < day.decision)
            .cloned()
            .collect(),
        forecasts: book
            .forecasts
            .iter()
            .filter(|f| earlier(&f.schedule_id))
            .cloned()
            .collect(),
    };
    let mut simulation = fixture.simulation;
    simulation.replications = REPLICATIONS;
    let alone = replay(
        &mut archive,
        std::slice::from_ref(&day),
        &simulation,
        history,
    )
    .unwrap();
    let rows = |book: &Book| -> Vec<ForecastPoint> {
        let rows = book.forecasts.iter();
        rows.filter(|f| f.schedule_id.starts_with(&day.id))
            .cloned()
            .collect()
    };
    let expected = rows(&book);
    assert_eq!(expected.len(), 8 * day.horizons.len());
    assert_eq!(rows(&alone), expected);
}

#[test]
fn reordered_releases_give_the_same_replay() {
    let fixture = Fixture::load().unwrap();
    let (_, book) = run(fixture.clone(), "2025-09-30");
    let mut reversed = fixture;
    reversed.releases.reverse();
    reversed.guidance.reverse();
    assert_eq!(run(reversed, "2025-09-30").1.forecasts, book.forecasts);
}

#[test]
fn a_post_close_estimate_is_not_a_forecast_horizon() {
    let (archive, book) = run(Fixture::load().unwrap(), "2025-12-30");
    let result = score(
        &archive,
        &book,
        &["management", "dynamic"],
        ReleasePolicy::Latest,
    )
    .unwrap();
    let late = result
        .summaries
        .iter()
        .find(|s| s.slot == "post_close")
        .unwrap();
    assert_eq!(late.horizon, 0);
    assert!(late.post_close);
    assert_eq!(late.matched, 1);
    assert!(late.inference_unavailable.is_some());
    assert!(late.comparisons.iter().all(|c| c.p_value.is_none()));
}

#[test]
fn every_attempt_is_recorded() {
    let (archive, book) = run(Fixture::load().unwrap(), "2023-01-01");
    assert_eq!((book.schedule.len(), book.forecasts.len()), (51, 408));
    let mut issued = BTreeMap::new();
    for f in &book.forecasts {
        assert_ne!(f.value.is_some(), f.reason.is_some(), "{f:?}");
        *issued.entry(f.model.as_str()).or_insert(0) += i32::from(f.value.is_some());
    }
    // The Python and JavaScript tests expect the same counts.
    let expected = [
        ("arima", 51),
        ("dynamic", 51),
        ("equal", 39),
        ("inverse_mse", 7),
        ("management", 39),
        ("quantile", 50),
        ("seasonal", 51),
        ("supplied", 5),
    ];
    assert_eq!(issued, BTreeMap::from(expected));
    // Independent seasonal OLS on conditional VAR means, in USD.
    let dynamic = value(&book, "2025-09-30-h1", "dynamic").unwrap();
    assert!((dynamic - 6_164_987.478_903_594).abs() < 0.001);
    let result = score(&archive, &book, &SCORED, ReleasePolicy::Latest).unwrap();
    assert_eq!(result.counts.planned, SCORED.len() * book.schedule.len());
    assert_eq!(result.counts.missing, 0);
}
