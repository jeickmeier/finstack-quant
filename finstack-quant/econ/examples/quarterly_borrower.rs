//! Juniper Packaging's quarterly forecast decisions, replayed one at a time.
//!
//! Run `cargo run -p finstack-quant-econ --example quarterly_borrower` for the
//! decisions from 2023 with 49 simulations. Append `-- --full` for all 35
//! decisions with 199 simulations, or `-- --json` for the schedule, all model
//! attempts and scores. Join `forecasts[].schedule_id` to `schedule[].id`.
//! A non-null value marks an issued point. Failed attempts retain a reason.
//! Amounts are unscaled USD in JSON and USD millions otherwise.
//! All data are synthetic.

use finstack_quant_econ::ReleasePolicy;
use serde_json::json;
use std::collections::BTreeMap;

#[path = "quarterly_borrower/replay.rs"]
mod replay;
use replay::{Archive, Book, Fixture, Q4, Result, SCORED, project, replay, review, score};

fn main() -> Result<()> {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let full = has("--full");
    let fixture = Fixture::load()?;
    let decisions: Vec<_> = fixture
        .decisions
        .iter()
        .filter(|d| full || d.id.as_str() >= "2023-01-01")
        .cloned()
        .collect();
    let mut simulation = fixture.simulation;
    if !full {
        simulation.replications = 49;
    }
    let mut archive = Archive::new(fixture)?;
    let book = replay(&mut archive, &decisions, &simulation, Book::default())?;
    let scores = score(&archive, &book, &SCORED, ReleasePolicy::Latest)?;
    if has("--json") {
        println!(
            "{}",
            json!({"schedule": book.schedule, "forecasts": book.forecasts, "scores": scores})
        );
        return Ok(());
    }

    println!(
        "{} decisions, {} targets, {} forecast attempts",
        decisions.len(),
        book.schedule.len(),
        book.forecasts.len()
    );
    let mut counts: BTreeMap<_, usize> = BTreeMap::new();
    for f in &book.forecasts {
        let outcome = f.reason.as_deref().unwrap_or("issued");
        *counts.entry((&f.model, outcome)).or_default() += 1;
    }
    for ((model, outcome), count) in counts {
        println!("  {model:<12}{count:>5}  {outcome}");
    }

    let september = decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .ok_or("missing September review")?;
    let study = review(&mut archive, september)?;
    for path in &study.outlook.paths {
        for step in project(&study, path, &simulation)? {
            if step.period == Q4
                && let (Some(p10), Some(p90)) = (step.p10, step.p90)
            {
                println!(
                    "Q4 2025 {}: ${:.2}m, 80% range ${:.2}m to ${:.2}m",
                    path.name,
                    step.mean / 1e6,
                    p10 / 1e6,
                    p90 / 1e6
                );
            }
        }
    }

    println!("Errors at quarter-end reviews on the common sample, USD millions");
    for group in scores.summaries.iter().filter(|g| g.slot == "close") {
        println!(
            "  {} quarters ahead, {} reviews",
            group.horizon, group.matched
        );
        for (model, s) in &group.scores {
            println!("    {model:<12} mean absolute error {:.2}", s.mae / 1e6);
        }
    }
    Ok(())
}
