//! Forecast monthly growth from vintage data and attribute the nowcast revision.
//!
//! All series are synthetic monthly growth in percent. Set the model parameters
//! before observing the target. The final release is reserved for scoring.
//!
//! Run `cargo run -p finstack-quant-econ --example vintage_forecast`.
//! Keep the original AR and VAR benchmarks fixed while the
//! [Kalman filter](https://doi.org/10.1115/1.3662552) incorporates the revised
//! prior month and the new survey. Changes are in percentage points.
use finstack_quant_core::dates::{days_since_epoch, parse_iso_date};
use finstack_quant_econ::{
    ArimaSpec, ForecastActual, ForecastEvaluationSpec, ForecastLoss, ForecastPoint,
    ForecastSchedule, KalmanSpec, ReleasePolicy, VarSpec, arima, evaluate_forecasts, kalman,
    select_lags, var,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Study {
    months: Vec<String>,
    history: Vec<[f64; 2]>,
    releases: [String; 4],
    revised_output: f64,
    survey: f64,
    actual: f64,
    kalman: KalmanSpec,
    system: VarSpec,
    ar: ArimaSpec,
    expected: Reference,
}

// Independent R calculations in tests/golden/vintages.R.
#[derive(Deserialize)]
struct Reference {
    nowcasts: [f64; 3],
    variances: [f64; 3],
    bic_lags: usize,
    var_forecast: [f64; 2],
    ar_forecast: f64,
    irf: [f64; 8],
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-11, "{a} vs {b}");
}

// The first release fixes the AR and VAR benchmarks. Only the Kalman
// estimate updates. Evaluate each monthly slot on the day after its inputs
// arrive, then score all three slots against the same January release.
fn score(
    releases: &[String; 4],
    estimates: [f64; 3],
    ar: f64,
    system: f64,
    actual: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut days = [0; 4];
    for (day, date) in days.iter_mut().zip(releases) {
        *day = days_since_epoch(parse_iso_date(date)?);
    }
    let mut schedule = Vec::new();
    let mut forecasts = Vec::new();
    let period_end = days_since_epoch(parse_iso_date("2025-12-31")?);
    let issuer = "Synthetic economy";
    let target = "output_growth";
    for (i, slot) in ["early", "middle", "late"].iter().enumerate() {
        let cutoff = days[i];
        schedule.push(ForecastSchedule {
            id: releases[i].clone(),
            issuer: issuer.into(),
            target: target.into(),
            unit: "monthly percent".into(),
            origin: 36,
            origin_end: period_end,
            period: 36,
            period_end,
            cutoff,
            decision: cutoff + 1,
            slot: (*slot).into(),
            scenario: "base".into(),
            cohort: "macro".into(),
        });
        for (model, value, issued) in [
            ("AR(1)", ar, days[0]),
            ("VAR", system, days[0]),
            ("Kalman", estimates[i], cutoff),
        ] {
            forecasts.push(ForecastPoint {
                schedule_id: releases[i].clone(),
                model: model.into(),
                issued,
                value: Some(value),
                ..ForecastPoint::default()
            });
        }
    }
    let report = evaluate_forecasts(&ForecastEvaluationSpec {
        as_of: days[3],
        policy: ReleasePolicy::First,
        models: vec!["AR(1)".into(), "VAR".into(), "Kalman".into()],
        loss: ForecastLoss::Absolute,
        schedule,
        forecasts,
        actuals: vec![ForecastActual {
            id: releases[3].clone(),
            issuer: issuer.into(),
            target: target.into(),
            period: 36,
            available: days[3],
            value: actual,
        }],
        bootstrap: None,
    })?;
    assert_eq!(report.summaries.len(), 3);
    for (i, slot) in ["early", "middle", "late"].iter().enumerate() {
        let summary = report
            .summaries
            .iter()
            .find(|s| s.slot == *slot)
            .ok_or("missing slot")?;
        assert_eq!((summary.horizon, summary.matched), (0, 1));
        assert!(summary.comparisons.iter().all(|p| p.p_value.is_none()));
        let bias = summary.scores["Kalman"].bias;
        close(bias, estimates[i] - actual);
        println!(
            "{}   forecast minus actual (pp)   AR(1) {:+.4}   VAR {:+.4}   Kalman {bias:+.4}",
            releases[i], summary.scores["AR(1)"].bias, summary.scores["VAR"].bias
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let study: Study = serde_json::from_str(include_str!("../tests/golden/vintages.json"))?;
    assert_eq!(study.months.len(), 36);
    assert_eq!(study.history.len(), 35);
    assert!(study.releases.is_sorted() && study.months.is_sorted());
    let target = &study.months[35];
    let reference = &study.expected;

    // Lock the estimation date. Each candidate order is scored on the
    // same rows, then the chosen order is refitted on all available rows.
    let history = study.history.as_flattened();
    let selection = select_lags(history, &study.system)?;
    assert_eq!(selection.bic, reference.bic_lags);
    let system = var(
        history,
        &VarSpec {
            lags: selection.bic,
            ..study.system
        },
    )?;
    let output: Vec<_> = study.history.iter().map(|row| row[0]).collect();
    let baseline = arima(&output, &study.ar)?;
    close(baseline.forecasts[0], reference.ar_forecast);
    assert_eq!(system.forecasts.len(), reference.var_forecast.len());
    assert_eq!(system.irf.len(), reference.irf.len());
    for (&estimate, expected) in system.forecasts.iter().zip(reference.var_forecast) {
        close(estimate, expected);
    }

    // The recursive order is output, then survey. Sum both shock histories
    // and the initial and deterministic components to recover observations.
    for (&estimate, expected) in system.irf.iter().zip(reference.irf) {
        close(estimate, expected);
    }
    for (i, &observed) in history[2 * selection.bic..].iter().enumerate() {
        let shocks = system.history[2 * i] + system.history[2 * i + 1];
        close(
            system.initial[i] + system.deterministic[i] + shocks,
            observed,
        );
    }

    // Both measurements load one-for-one on the same latent growth rate.
    // Independent measurement errors let us use the final filtered state
    // as the conditional mean of the missing output observation.
    let mut inputs: Vec<_> = history.iter().copied().map(Some).collect();
    let last = inputs.len();
    inputs.extend([None, None]);
    let mut estimates = [0.0; 3];
    for (date, estimate) in estimates.iter_mut().enumerate() {
        if date == 1 {
            inputs[last - 2] = Some(study.revised_output);
        }
        if date == 2 {
            inputs[last + 1] = Some(study.survey);
        }
        let fit = kalman(&inputs, &study.kalman)?;
        assert_eq!(fit.observed, last + usize::from(date == 2));
        *estimate = fit.filtered_mean[35];
        let variance = fit.filtered_covariance[35];
        close(*estimate, reference.nowcasts[date]);
        close(variance, reference.variances[date]);
        println!(
            "{}   {target} growth {estimate:.4}%   state SD {:.4} pp",
            study.releases[date],
            variance.sqrt()
        );
    }
    let revision = estimates[1] - estimates[0];
    let news = estimates[2] - estimates[1];
    let prior = reference.variances[1];
    let gain = prior / (prior + study.kalman.measurement_covariance[3]);
    close(news, gain * (study.survey - estimates[1]));
    println!("Prior-month revision {revision:+.4} pp   new survey {news:+.4} pp");

    println!(
        "{}   {target} actual {:.4}%",
        study.releases[3], study.actual
    );
    score(
        &study.releases,
        estimates,
        baseline.forecasts[0],
        system.forecasts[0],
        study.actual,
    )
}
