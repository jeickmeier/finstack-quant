//! Juniper investment research replay using synthetic disclosures, loans and markets.
//!
//! Run `cargo run -p finstack-quant-econ --example investment`.
//! Use `-- --export` to emit host-replay JSON on stdout. Add `--full` after
//! generating the 240-name supplement with
//! `uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --full`.
//! The predictors and sample sizes illustrate the calculations. Simulated
//! defaults, transitions and returns provide no evidence about actual markets.
//!
//! Use `-- --check-timing` separately to check the information boundary without
//! exporting calls. Study summaries go to stderr so stdout can carry JSON.
//! See `examples/investment/README.md` for replay and comparison commands.

use finstack_quant_econ as econ;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const JUNIPER: &str = "Juniper Packaging";
const FIRST: i32 = 2018 * 4; // First observed credit risk interval
const REVIEW: i32 = 2025 * 4 + 2; // 30 September
const LISTED: i32 = 2023 * 12 + 2; // March closing month
const FCF_UNIT: f64 = 10_000_000.;

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "unavailable".into(), |v| format!("{v:.4}"))
}

// Keep replay inputs as the hosts would see them. Ordinary runs retain no trace.
type Trace = Option<(String, Vec<Value>)>;
macro_rules! study {
    ($trace:expr, $method:ident, $purpose:expr, $spec:expr $(,)?) => {{
        // Evaluate the purpose before moving an owned specification.
        let record = $trace.as_mut().map(|(panel, calls)| {
            let id = format!("{panel}/{}/{}", stringify!($method), $purpose);
            (id, calls)
        });
        let spec = $spec;
        let fit = econ::$method(&spec)?;
        if let Some((id, calls)) = record {
            calls.push(json!({"id": id, "method": stringify!($method), "args": [&spec], "expected": &fit}));
        }
        fit
    }};
}

#[path = "investment/credit.rs"]
mod credit;
#[path = "investment/forecast.rs"]
mod forecast;
#[path = "investment/markets.rs"]
mod markets;
#[path = "investment/timing.rs"]
mod timing;

#[derive(Deserialize)]
struct Study {
    calendar: Vec<econ::FiscalPeriod>,
    issuers: Vec<Issuer>,
    market: Vec<Month>,
    announcements: econ::EventStudySpec,
}

#[derive(Deserialize)]
struct Month {
    period: i32,
    end: i32,
    available: i32,
    returns: [f64; 5], // Treasury, investment grade, high yield, equity, cash
    shock: f64,
    employment: f64,
    credit: f64,
    inflation: f64,
}

#[derive(Deserialize)]
struct Issuer {
    name: String,
    membership: Vec<Membership>,
    exit: Option<Exit>,
    extra_fcf: Vec<econ::Release>,
    initial_grade: usize,
    grades: Vec<Observation>,
    loans: Vec<Loan>,
    duration: f64,
    log_size: f64,
    beta: f64,
    listed: Vec<Listing>,
}

#[derive(Deserialize)]
struct Observation {
    period: i32,
    grade: usize,
    available: i32,
    observed: i32,
    facility: i32,
    confirmed: i32,
}

#[derive(Deserialize)]
struct Membership {
    available: i32,
    sector: String,
}

#[derive(Deserialize)]
struct Exit {
    period: i32,
    available: i32,
    kind: econ::SignalExitKind,
}

#[derive(Deserialize)]
struct Listing {
    period: i32,
    available: i32,
    bond: f64,
    stock: f64,
    spread_bp: f64,
    value: f64,
    null_signal: f64,
}

#[derive(Deserialize)]
struct Loan {
    start: i32,
    opened: i32,
    end: i32,
    reported: i32,
    event: Option<econ::ExitCause>,
}

fn inputs(data: &Study) -> Result<forecast::StudyArchive> {
    let mut spec: forecast::StudyArchive =
        serde_json::from_str(include_str!("quarterly_borrower.json"))?;
    spec.calendar.extend_from_slice(&data.calendar);
    spec.targets.retain(|t| t.name == "fcf");
    spec.releases
        .retain(|r| r.name == "fcf" || r.entity == "macro");
    spec.decisions
        .retain(|d| d.slot == "close" && d.origin >= 2023 * 4);
    for issuer in &data.issuers {
        spec.releases.extend_from_slice(&issuer.extra_fcf);
    }
    Ok(spec)
}

// The original twelve-name comparison remains fixed. Track the additional
// issuer histories separately for security selection and credit estimation.
fn focus_archive(spec: &forecast::StudyArchive, data: &Study) -> forecast::StudyArchive {
    let mut focus = forecast::StudyArchive {
        calendar: spec.calendar.clone(),
        decisions: spec
            .decisions
            .iter()
            .filter(|d| d.origin == REVIEW)
            .cloned()
            .collect(),
        drivers: spec.drivers.clone(),
        targets: spec.targets.clone(),
        issuers: data.issuers[..12].iter().map(|i| i.name.clone()).collect(),
        releases: spec.releases.clone(),
        membership: spec.membership.clone(),
        nowcast: forecast::Bridge {
            monthly: spec.nowcast.monthly.clone(),
            rules: spec.nowcast.rules.clone(),
            min_history: spec.nowcast.min_history,
            min_errors: spec.nowcast.min_errors,
        },
        scenarios: spec.scenarios.clone(),
        max_lags: spec.max_lags,
    };
    focus.issuers.truncate(12);
    focus
}

fn selection_issuers(spec: &forecast::StudyArchive, data: &Study) -> Vec<String> {
    data.issuers
        .iter()
        .filter(|i| {
            i.membership
                .iter()
                .any(|m| spec.decisions.iter().any(|d| m.available <= d.cutoff))
        })
        .map(|i| i.name.clone())
        .collect()
}

fn forecast(spec: &forecast::StudyArchive, data: &Study, trace: &mut Trace) -> Result<()> {
    let focus = focus_archive(spec, data);
    let horizons: Vec<_> = (0..=10).collect();
    let path = forecast::run(
        &focus,
        &focus.issuers,
        &horizons,
        true,
        &["dynamic", "mixed", "seasonal"],
        trace,
        Some("credit/macro"),
    )?;
    for row in &path.rows {
        if row.issuer == JUNIPER && row.scenario == "base" && row.horizon == 1 {
            eprintln!(
                "Juniper Q4 2025 FCF, {} forecast of USD {} million",
                row.point.model,
                number(row.point.value.map(|v| v / 1e6))
            );
        }
    }
    credit::run(data, &focus, &path, trace)?;

    let listed = selection_issuers(spec, data);
    let forecasts = forecast::run(
        spec,
        &listed,
        &[1],
        false,
        &["dynamic", "seasonal"],
        trace,
        None,
    )?;
    challenge(spec, &forecasts, trace)?;
    markets::selection(data, &spec.decisions, &forecasts, trace)
}

// Freeze one penalized challenger after walk-forward development. The
// decision in q knows q-1, and its q+1 label is first available in q+2.
fn challenge(
    spec: &forecast::StudyArchive,
    run: &forecast::ForecastRun,
    trace: &mut Trace,
) -> Result<()> {
    let mut first = BTreeMap::new();
    for r in spec.releases.iter().filter(|r| r.entity == JUNIPER) {
        let release = first.entry(r.period).or_insert(r);
        if r.available < release.available {
            *release = r;
        }
    }
    let predictors = |q| {
        vec![
            Some(first[&(q - 1)].value / FCF_UNIT),
            Some(first[&(q - 3)].value / FCF_UNIT),
        ]
    };
    let origins = 2011 * 4..2022 * 4 + 2;
    let fit = study!(
        trace,
        penalized,
        "Juniper Packaging/development/2022Q4",
        econ::PenalizedSpec {
            names: vec!["latest".into(), "seasonal".into()],
            x: origins.clone().map(predictors).collect(),
            y: origins
                .clone()
                .map(|q| Some(first[&(q + 1)].value / FCF_UNIT))
                .collect(),
            splits: econ::FoldsSpec {
                rows: origins
                    .clone()
                    .map(|q| econ::FoldRow {
                        entity: JUNIPER.into(),
                        period: q,
                        through: q + 1,
                        available: Some(q + 2)
                    })
                    .collect(),
                origins: (FIRST..origins.end).collect(),
                as_of: 2022 * 4 + 3,
                window: None,
                gap: 0,
                holdouts: vec![],
            },
            alpha: 0.5,
            lambdas: vec![0.1, 0.03, 0.01],
            impute: false,
        }
    );
    let schedule: Vec<_> = run
        .schedule
        .iter()
        .filter(|s| s.issuer == JUNIPER)
        .cloned()
        .collect();
    let held = study!(
        trace,
        predict_penalized,
        "Juniper Packaging/holdout/2023-25",
        econ::PredictPenalizedSpec {
            names: fit.model.names.clone(),
            model: fit.model,
            x: schedule.iter().map(|s| predictors(s.origin)).collect()
        }
    );
    let mut forecasts: Vec<_> = run
        .rows
        .iter()
        .filter(|r| r.issuer == JUNIPER)
        .map(|r| r.point.clone())
        .collect();
    for (s, y) in schedule.iter().zip(held.mean) {
        let base = first[&(s.origin - 1)];
        assert!(base.available <= s.cutoff);
        forecasts.push(econ::ForecastPoint {
            schedule_id: s.id.clone(),
            model: "elastic_net".into(),
            issued: s.cutoff,
            value: Some(y * FCF_UNIT),
            steps: Some(2),
            base_period: Some(base.period),
            base_id: Some(base.id.clone()),
            ..Default::default()
        });
    }
    let evaluation = econ::ForecastEvaluationSpec {
        as_of: spec
            .calendar
            .iter()
            .find(|q| q.period == 2026 * 4 + 3)
            .ok_or("missing scoring close")?
            .period_end,
        policy: econ::ReleasePolicy::First,
        models: ["dynamic", "seasonal", "elastic_net"]
            .map(String::from)
            .to_vec(),
        loss: econ::ForecastLoss::Absolute,
        bootstrap: Some(econ::ForecastBootstrap {
            seed: 20261215,
            replications: 999,
            block_length: 2,
        }),
        schedule,
        forecasts,
        actuals: run
            .actuals
            .iter()
            .filter(|r| r.issuer == JUNIPER)
            .cloned()
            .collect(),
    };
    let scores = study!(
        trace,
        evaluate_forecasts,
        "Juniper Packaging/holdout/2023-25",
        &evaluation
    );
    assert_eq!(scores.matched, 12);
    for (model, score) in &scores.summaries[0].scores {
        eprintln!(
            "Juniper 2023–25 one-quarter {model} MAE of USD {:.3} million",
            score.mae / 1e6
        );
    }
    let confidence = study!(
        trace,
        model_confidence_set,
        "Juniper Packaging/holdout/2023-25",
        econ::ModelConfidenceSetSpec {
            evaluation,
            level: 0.90
        }
    );
    let group = &confidence.groups[0];
    assert_eq!(group.sample.tested_depth, Some(2));
    if let Some(reason) = &group.unavailable {
        eprintln!("90% confidence set unavailable ({reason})");
    } else {
        eprintln!("90% confidence set retains {}", group.retained.join(", "));
    }
    Ok(())
}

fn main() -> Result<()> {
    let full = std::env::args().any(|s| s == "--full");
    let panel = if full { "expanded" } else { "compact" };
    let data: Study = if full {
        serde_json::from_slice(&std::fs::read("target/investment.json")?)?
    } else {
        serde_json::from_str(include_str!("investment.json"))?
    };
    let spec = inputs(&data)?;
    let cutoff = spec
        .decisions
        .iter()
        .find(|d| d.origin == REVIEW)
        .ok_or("missing review")?
        .cutoff;
    if std::env::args().any(|s| s == "--check-timing") {
        return timing::check(data, spec, cutoff);
    }
    let mut trace = std::env::args()
        .any(|s| s == "--export")
        .then(|| (format!("{panel}@{cutoff}"), Vec::new()));
    let records = &mut trace;
    eprintln!(
        "Synthetic research replay on {} issuers",
        data.issuers.len()
    );
    markets::macro_view(&data.market, &spec, records)?;
    forecast(&spec, &data, records)?;
    markets::rotation(&data.market, &spec.decisions, records)?;
    let events = study!(records, event_study, "filings/2025H1", data.announcements);
    assert_eq!(events.matched, 6);
    eprintln!(
        "Mean abnormal return around {} filings was {} bp",
        events.matched,
        number(events.mean_car.map(|x| x * 10_000.))
    );
    if let Some((_, calls)) = trace {
        serde_json::to_writer(std::io::stdout().lock(), &calls)?;
    }
    Ok(())
}
