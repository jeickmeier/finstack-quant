//! Replay Juniper Packaging's scheduled reviews using synthetic releases.
//!
//! Run `cargo run -p finstack-quant-econ --example quarterly_borrower`.
//! Append `-- --full` to include every measure, origin and simulation draw.

use finstack_quant_econ::{
    self as econ, DecisionResult, ExplanationSpec, ForecastComponent, ForecastEvaluation,
    ForecastEvaluationSpec, ForecastFrequency, ForecastLoss, ForecastOutcome, ForecastRow,
    ForecastRun, ForecastSchedule, ForecastUpdate, FrozenProjection, QuarterlyForecastSpec,
    ReleasePolicy, UpdatedComponent,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const ISSUER: &str = "Juniper Packaging";
const Q4: i32 = 2025 * 4 + 3;
const SEPTEMBER: i32 = 20361; // Whole days since 1970-01-01
const OCTOBER: i32 = 20364;
const MODELS: [&str; 3] = ["management", "seasonal", "supplied"];
const MILLION: f64 = 1_000_000.;

fn focal(row: &ForecastRow) -> bool {
    row.issuer == ISSUER && row.target == "fcf" && row.period == Q4 && row.scenario == "base"
}

fn score(
    run: &ForecastRun,
    names: &[&str],
    as_of: i32,
    policy: ReleasePolicy,
    include: impl Fn(&ForecastSchedule) -> bool,
) -> Result<ForecastEvaluation> {
    let schedule: Vec<_> = run
        .schedule
        .iter()
        .filter(|s| s.issuer == ISSUER && s.target == "fcf" && s.scenario == "base" && include(s))
        .cloned()
        .collect();
    let forecasts = run
        .rows
        .iter()
        .map(|row| &row.point)
        .filter(|f| {
            names.contains(&f.model.as_str()) && schedule.iter().any(|s| s.id == f.schedule_id)
        })
        .cloned()
        .collect();
    Ok(econ::evaluate_forecasts(&ForecastEvaluationSpec {
        as_of,
        frequency: ForecastFrequency::Quarterly,
        policy,
        models: names.iter().map(|m| String::from(*m)).collect(),
        loss: ForecastLoss::Absolute,
        schedule,
        forecasts,
        actuals: run.actuals.clone(),
        bootstrap: None,
    })?)
}

fn compare(run: &ForecastRun) -> Result<()> {
    // Change the actual release policy at the same 6 March scoring date.
    for (policy, expected) in [
        (ReleasePolicy::First, [6., 8., 2.]),
        (ReleasePolicy::Latest, [7., 9., 3.]),
    ] {
        let result = score(run, &MODELS, 20518, policy, |s| {
            s.period == Q4 && s.decision == SEPTEMBER
        })?;
        assert_eq!(result.matched, 1);
        let errors = MODELS.map(|m| result.summaries[0].scores[m].bias / MILLION);
        assert_eq!(errors, expected);
        println!(
            "Q4 {policy:?} errors (forecast minus actual, USD millions) for {MODELS:?} {errors:?}"
        );
    }
    // Regular one-quarter projections from 2023 onwards, scored in March 2027.
    let result = score(
        run,
        &["management", "seasonal", "dynamic"],
        20908,
        ReleasePolicy::First,
        |s| s.slot == "close" && s.period == s.origin + 1 && s.decision >= 19358,
    )?;
    println!(
        "One-quarter FCF across {} matched reviews, {} excluded.",
        result.matched, result.excluded
    );
    for group in &result.summaries {
        for (model, score) in &group.scores {
            println!("{model} MAE ${:.2}m", score.mae / MILLION);
            if let Some(interval) = &score.interval {
                println!(
                    "  Central 80% coverage {:.1}% on {} observations",
                    interval.coverage * 100.,
                    interval.count
                );
            }
        }
    }
    Ok(())
}

fn explain(spec: &QuarterlyForecastSpec, run: &ForecastRun, review: &DecisionResult) -> Result<()> {
    let value = |day, model: &str| {
        run.rows
            .iter()
            .find(|r| focal(r) && r.decision == day && r.point.model == model)
            .and_then(|r| r.point.value)
            .ok_or("missing forecast")
    };
    let management = value(SEPTEMBER, "management")?;
    let revised = value(OCTOBER, "management")?;
    let component = |model: &str, weight, forecast| ForecastComponent {
        model: model.into(),
        weight,
        forecast,
        projection: None,
        realized: None,
    };
    let frozen = ExplanationSpec {
        target: "Juniper Packaging FCF (USD)".into(),
        period: Q4,
        decision: SEPTEMBER,
        components: vec![component("management", 1., management)],
        update: Some(ForecastUpdate {
            decision: OCTOBER,
            components: vec![UpdatedComponent {
                model: "management".into(),
                forecast: revised,
                weight: 1.,
                assumptions: Some(revised),
                revised: None,
                news: None,
                paths: None,
            }],
        }),
        actual: None,
    };
    let update = econ::explain_forecast(&frozen)?;
    assert_eq!(update.change, Some(-2. * MILLION));
    println!(
        "October guidance moved from ${:.2}m to ${:.2}m.",
        management / MILLION,
        revised / MILLION
    );

    // The hand calculation uses prescribed weights. The combination fitted
    // to past decisions is a separate row in the September review.
    let mut releases: Vec<_> = run
        .actuals
        .iter()
        .filter(|a| a.issuer == ISSUER && a.target == "fcf" && a.period == Q4)
        .collect();
    releases.sort_by_key(|a| a.available);
    let [first, latest] = releases.as_slice() else {
        return Err("expected a first release and one revision".into());
    };
    let supplied = value(SEPTEMBER, "supplied")?;
    let outcome = ExplanationSpec {
        actual: Some(ForecastOutcome {
            first: first.value,
            first_day: first.available,
            latest: Some(latest.value),
            latest_day: Some(latest.available),
        }),
        update: None,
        components: vec![
            component("management", 0.8, management),
            component("supplied", 0.2, supplied),
        ],
        ..frozen
    };
    let miss = econ::explain_forecast(&outcome)?;
    assert_eq!(miss.forecast, 9.2 * MILLION);
    assert_eq!(miss.first_error, Some(5.2 * MILLION));
    assert_eq!(miss.latest_error, Some(6.2 * MILLION));
    println!(
        "Prescribed 80/20 forecast ${:.2}m. First error {:+.2}m, revised error {:+.2}m.",
        miss.forecast / MILLION,
        miss.first_error.ok_or("first error")? / MILLION,
        miss.latest_error.ok_or("latest error")? / MILLION
    );
    // Only after the outcomes arrive, replace Q3 and Q4 economic drivers
    // with their first prints. Hold the ARDL fit and borrower history fixed.
    let fit = review
        .fits
        .iter()
        .find(|f| f.model == "ardl" && f.target == "fcf" && f.issuer.as_deref() == Some(ISSUER))
        .and_then(|f| match &f.evidence {
            econ::ForecastEvidence::Dynamic { equation } => Some(equation.clone()),
            _ => None,
        })
        .ok_or("missing original FCF equation")?;
    let initial = run
        .rows
        .iter()
        .find(|r| focal(r) && r.decision == SEPTEMBER && r.point.model == "dynamic")
        .and_then(|r| r.projection.clone())
        .ok_or("missing original FCF path")?;
    let realized = (initial.last_period + 1..=Q4)
        .map(|period| {
            fit.spec
                .names
                .iter()
                .map(|name| {
                    spec.releases
                        .iter()
                        .filter(|r| r.entity == "macro" && r.period == period && r.name == *name)
                        .min_by_key(|r| r.available)
                        .map(|r| r.value)
                        .ok_or("unreleased macro series")
                })
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let dynamic = econ::explain_forecast(&ExplanationSpec {
        components: vec![ForecastComponent {
            projection: Some(FrozenProjection {
                fit,
                initial,
                realized: Some(realized),
            }),
            ..component("dynamic", 1., value(SEPTEMBER, "dynamic")?)
        }],
        ..outcome
    })?;
    let driver = dynamic.driver_error.ok_or("driver error")?;
    let borrower = dynamic.borrower_error.ok_or("borrower error")?;
    let revision = dynamic.revision.ok_or("revision")?;
    assert!(
        (driver + borrower + revision - dynamic.latest_error.ok_or("dynamic error")?).abs() < 1e-6
    );
    println!(
        "Dynamic forecast error ($m), drivers {:+.2}, borrower {:+.2}, revision {:+.2}",
        driver / MILLION,
        borrower / MILLION,
        revision / MILLION
    );
    Ok(())
}

fn main() -> Result<()> {
    let mut spec: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("quarterly_borrower.json"))?;
    if !std::env::args().any(|a| a == "--full") {
        spec.decisions.retain(|d| d.id.as_str() >= "2023-01-01");
        spec.targets
            .retain(|t| matches!(t.name.as_str(), "fcf" | "ebitda_margin"));
        spec.simulation
            .as_mut()
            .ok_or("missing simulation")?
            .replications = 49;
    }
    let run = econ::forecast(&spec)?;
    let review = run
        .decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .ok_or("missing review")?;
    println!(
        "{ISSUER}, 30 September 2025. {} scheduled decisions.",
        run.decisions.len()
    );
    for path in &review.paths {
        println!(
            "{} economic path, quarterly decimal values in {:?} order",
            path.name, path.names
        );
        for (i, values) in path.mean.chunks(path.names.len()).enumerate() {
            println!("  {} {values:.4?}", path.first + i32::try_from(i)?);
        }
    }
    println!("Dynamic borrower outlook, current and forward quarters");
    for r in run.rows.iter().filter(|r| {
        r.issuer == ISSUER
            && r.decision == SEPTEMBER
            && r.point.model == "dynamic"
            && r.target != "fcf"
    }) {
        print!("+{} {:9} {:24} ", r.horizon, r.scenario, r.target);
        match r.point.value {
            Some(v)
                if matches!(
                    r.target.as_str(),
                    "cash_interest" | "working_capital_change"
                ) =>
            {
                print!("${:.2}m", v / MILLION)
            }
            Some(v) => print!("{:.2}%", v * 100.),
            None => print!("{}", r.point.reason.as_deref().ok_or("missing diagnostic")?),
        }
        if let Some(level) = r.level {
            print!(", revenue ${:.2}m", level / MILLION);
        }
        println!();
    }
    println!("Free cash flow in USD millions, current quarter and forward horizons");
    for r in run
        .rows
        .iter()
        .filter(|r| r.issuer == ISSUER && r.decision == SEPTEMBER)
    {
        if r.target == "ebitda_margin"
            && r.scenario == "base"
            && r.period == Q4
            && r.point.model == "pooled"
            && let Some(peers) = &r.comparison
            && let Some(difference) = peers.difference
        {
            println!(
                "Q4 EBITDA margin vs {} peers, difference {:+.2} pp",
                peers.count,
                difference * 100.
            );
        }
        if r.target != "fcf" {
            continue;
        }
        print!("+{} {:9} {:12} ", r.horizon, r.scenario, r.point.model);
        if let Some(value) = r.point.value {
            print!("{:.2}", value / MILLION);
            if let Some(delta) = r.base_delta {
                print!(" vs base {:+.2}", delta / MILLION);
            }
            if let Some(gap) = r.guidance_gap {
                print!(" vs guidance {:+.2}", gap / MILLION);
            }
            if let (Some(low), Some(median), Some(high)) = (r.point.p10, r.point.p50, r.point.p90) {
                print!(
                    " P10/P50/P90 {:.2}/{:.2}/{:.2}",
                    low / MILLION,
                    median / MILLION,
                    high / MILLION
                );
            }
            if let Some(p) = r.distribution.as_ref().and_then(|d| d.negative_frequency) {
                print!(", negative in {:.1}% of draws", 100. * p);
            }
            if let Some(fit) = &r.combination {
                print!(" weights {:?} {:.3?}", fit.models, fit.weights);
            }
            println!();
        } else {
            println!(
                "unavailable ({})",
                r.point.reason.as_deref().ok_or("missing diagnostic")?
            );
        }
    }
    println!("Q4 2025 dynamic FCF as information arrived, USD millions");
    for r in run
        .rows
        .iter()
        .filter(|r| focal(r) && r.point.model == "dynamic" && r.decision >= SEPTEMBER)
    {
        let date = spec
            .decisions
            .iter()
            .find(|d| d.decision == r.decision)
            .ok_or("missing decision")?;
        if let Some(value) = r.point.value {
            println!("{} {:.2}", date.id, value / MILLION);
        } else {
            println!(
                "{} {}",
                date.id,
                r.point.reason.as_deref().ok_or("missing diagnostic")?
            );
        }
    }
    compare(&run)?;
    explain(&spec, &run, review)
}
