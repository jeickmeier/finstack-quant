//! Three synthetic research studies shared by Rust, Python and WebAssembly.
//! The small samples illustrate alignment and estimation. They cannot establish
//! forecast superiority or the precision of an estimate on an actual portfolio.
//!
//! Run `cargo run -p finstack-quant-econ --example applied_research`.
//! Compare credit outcomes on mature labels, cash flow forecasts at matching
//! dates and a PCA reconstruction on a held-out panel. For resampling by
//! issuer see Cameron and Miller's [cluster inference guide](https://cameron.econ.ucdavis.edu/research/Cameron_Miller_JHR_2015.pdf).
use finstack_quant_econ::{
    self as econ, EventEvaluationSpec, FeSpec, ForecastActual, ForecastEvaluationSpec,
    ForecastLoss, ForecastPoint, ForecastSchedule, ForecastSummary, LinearSpec, LogitSpec, PcaSpec,
    QuantileSpec, ReleasePolicy, RobustSpec,
};
use serde::Deserialize;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Study {
    quarter_ends: Vec<i32>,
    credit: Credit,
    cash: Cash,
    portfolio: Portfolio,
}

#[derive(Deserialize)]
struct Credit {
    logit: LogitSpec,
    signals: Vec<[f64; 1]>,
    downgrades: Vec<f64>,
    new_signals: Vec<[f64; 1]>,
    incumbent: EventEvaluationSpec,
    within: FeSpec,
    leverage: Vec<[f64; 1]>,
    spread_bp: Vec<f64>,
}

#[derive(Deserialize)]
struct Cash {
    quantile: QuantileSpec,
    robust: RobustSpec,
    ols: LinearSpec,
    growth: Vec<[f64; 1]>,
    cash_flow_m: Vec<f64>,
    new_growth: Vec<[f64; 1]>,
    management_m: Vec<f64>,
    actual_m: Vec<f64>,
}

#[derive(Deserialize)]
struct Portfolio {
    pca: PcaSpec,
    exposure: LinearSpec,
    changes_bp: Vec<[f64; 3]>,
    next_return_bp: Vec<f64>,
    new_changes_bp: Vec<[f64; 3]>,
    actual_bp: Vec<f64>,
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} vs {expected}");
}

// Synthetic quarter-end decisions use inputs from the prior day. Each
// realized outcome is immediately observable at the next quarter end.
fn compare(
    quarter_ends: &[i32],
    target: &str,
    unit: &str,
    scenario: &str,
    paths: &[(&str, &[f64])],
    outcomes: &[f64],
) -> Result<ForecastSummary> {
    assert_eq!(quarter_ends.len(), outcomes.len() + 1);
    let mut schedule = Vec::new();
    let mut forecasts = Vec::new();
    let issuer = "Synthetic holdout";
    let mut actuals = Vec::new();
    for period in [0, 1] {
        actuals.push(ForecastActual {
            id: format!("{target}-release-{period}"),
            issuer: issuer.into(),
            target: target.into(),
            period,
            available: quarter_ends[0] - (1 - period) * 90,
            value: 0.,
        });
    }
    for (i, &value) in outcomes.iter().enumerate() {
        let origin = i32::try_from(i)? + 1;
        let period = origin + 1;
        let decision = quarter_ends[i];
        let period_end = quarter_ends[i + 1];
        let id = format!("{target}-{origin}");
        schedule.push(ForecastSchedule {
            id: id.clone(),
            issuer: issuer.into(),
            target: target.into(),
            unit: unit.into(),
            origin,
            origin_end: decision,
            period,
            period_end,
            decision,
            cutoff: decision - 1,
            slot: "close".into(),
            scenario: scenario.into(),
            cohort: "holdout".into(),
        });
        for &(model, path) in paths {
            assert_eq!(path.len(), outcomes.len());
            forecasts.push(ForecastPoint {
                schedule_id: id.clone(),
                model: model.into(),
                issued: decision - 1,
                value: Some(path[i]),
                steps: Some(2),
                base_period: Some(origin - 1),
                base_id: Some(format!("{target}-release-{}", origin - 1)),
                ..ForecastPoint::default()
            });
        }
        actuals.push(ForecastActual {
            id: format!("{target}-release-{period}"),
            issuer: issuer.into(),
            target: target.into(),
            period,
            available: period_end,
            value,
        });
    }
    let result = econ::evaluate_forecasts(&ForecastEvaluationSpec {
        as_of: *quarter_ends.last().ok_or("no quarter ends")?,
        policy: ReleasePolicy::First,
        models: paths.iter().map(|(model, _)| (*model).into()).collect(),
        loss: ForecastLoss::Absolute,
        schedule,
        forecasts,
        actuals,
        bootstrap: None,
    })?;
    assert_eq!(result.matched, outcomes.len());
    Ok(result
        .summaries
        .into_iter()
        .next()
        .ok_or("missing scores")?)
}

fn credit(c: Credit) -> Result<()> {
    let fit = econ::logit(c.signals.as_flattened(), &c.downgrades, &c.logit)?;
    let probabilities = econ::predict_logit(&fit, c.new_signals.as_flattened(), &c.logit.names)?;
    let incumbent = econ::evaluate_events(&c.incumbent)?.overall;
    let mut challenger = c.incumbent;
    assert_eq!(probabilities.len(), challenger.rows.len());
    for (row, p) in challenger.rows.iter_mut().zip(probabilities) {
        row.probability = p;
    }
    let logit = econ::evaluate_events(&challenger)?.overall;
    // The fourth issuer's downgrade is reported after the March cutoff.
    assert_eq!((incumbent.count, logit.count), (3, 3));
    let brier = logit.brier.ok_or("no logit outcomes")?;
    let base = incumbent.brier.ok_or("no incumbent outcomes")?;
    close(brier, 0.0625);
    close(base, 0.25);

    // Absorb issuer intercepts and cluster uncertainty by issuer and quarter.
    let within = econ::fixed_effects(c.leverage.as_flattened(), &c.spread_bp, &c.within)?;
    let cd = econ::panel_dependence(&within)?;
    let slope = within.fit.coefficients[0];
    close(slope, 30.0);
    close(within.fit.covariance[0][0], 223.0 / 14.0);
    assert_eq!(cd.valid_pairs, 3);
    println!(
        "Downgrade Brier {brier:.4} vs {base:.4}, spread {slope:.1} bp per leverage turn, two-way SE {:.2}, CD {:.2}",
        within.fit.std_errors[0],
        cd.cd.ok_or("missing CD")?
    );
    Ok(())
}

fn cash(c: Cash, quarter_ends: &[i32]) -> Result<()> {
    // Eleven firms observed twice. Resample both records together for each
    // issuer. The small 99-draw bootstrap keeps this example quick to run.
    let x = c.growth.as_flattened();
    let y = &c.cash_flow_m;
    let new_x = c.new_growth.as_flattened();
    let names = &c.quantile.names;
    let quantiles = econ::quantile(x, y, &c.quantile)?;
    let forecast = econ::predict_quantile(&quantiles, new_x, names)?;
    let flat = econ::predict_quantile(&quantiles, &vec![0.0; new_x.len()], names)?;
    assert_eq!(forecast.crossings, 0);
    close(forecast.predictions[0][0], 6.0);
    close(forecast.predictions[1][0], 10.0);
    let uncertainty = quantiles.uncertainty.ok_or("missing bootstrap")?;
    assert_eq!(uncertainty.cluster_count, Some(11));
    // The first two bootstrap entries are the downside intercept and slope.
    let errors = uncertainty.std_errors.ok_or("bootstrap did not resolve")?;
    assert_eq!(errors.len(), 4);
    println!(
        "At −1% sales growth, cash flow ($m) P10 {:.2}, median {:.2}. P10 slope SE {:.2} per percentage point",
        forecast.predictions[0][0], forecast.predictions[1][0], errors[1]
    );

    // A one-off $40m observation stands out among the low-growth firms.
    let huber = econ::robust(x, y, &c.robust)?;
    assert!(huber.weights[10] < 0.25);
    let robust = econ::predict_robust(&huber, new_x, names)?;
    let ordinary = econ::predict(&econ::linear(x, y, &c.ols)?, new_x, names)?;
    let scores = compare(
        quarter_ends,
        "cash_flow",
        "USD millions",
        "supplied_growth",
        &[
            ("median", &forecast.predictions[1]),
            ("management", &c.management_m),
            ("huber", &robust),
            ("ols", &ordinary.mean),
        ],
        &c.actual_m,
    )?;
    let median = &scores.scores["median"];
    close(median.mae, 10.0 / 6.0);
    let flat_scores = compare(
        quarter_ends,
        "cash_flow",
        "USD millions",
        "flat_growth",
        &[
            ("median", &flat.predictions[1]),
            ("management", &c.management_m),
        ],
        &c.actual_m,
    )?;
    close(flat_scores.scores["median"].mae, 4.0);
    close(
        flat_scores.scores["management"].mae,
        scores.scores["management"].mae,
    );
    assert_eq!(scores.comparisons.len(), 6);
    assert_eq!((scores.horizon, scores.tested_depth), (1, Some(2)));
    close(scores.comparisons[0].mean_difference, -2.0);
    // Depth two gives Bartlett variance 23/3 and corrected t = -sqrt(40/23).
    let dm_p = scores.comparisons[0].p_value.ok_or("missing paired test")?;
    close(dm_p, 0.244419000965796);
    close(
        scores.scores["management"]
            .calibration
            .slope
            .ok_or("missing slope")?,
        17.0 / 12.0,
    );
    println!(
        "Cash flow MAE ($m) under supplied growth · median {:.2}, management {:.2}, Huber {:.2}, OLS {:.2}. Management calibration p {:.3e}, median vs management DM p {:.3}",
        median.mae,
        scores.scores["management"].mae,
        scores.scores["huber"].mae,
        scores.scores["ols"].mae,
        scores.scores["management"]
            .calibration
            .p_value
            .ok_or("missing calibration")?,
        dm_p
    );
    println!(
        "With flat growth the median MAE is ${:.2}m. Both estimates condition on assumed growth.",
        flat_scores.scores["median"].mae
    );
    Ok(())
}

fn portfolio(p: Portfolio, quarter_ends: &[i32]) -> Result<()> {
    // Train on three sector spread changes and cluster consecutive observations
    // in pairs. The response is the following period's excess return in bp.
    let factors = econ::pca(p.changes_bp.as_flattened(), &p.pca)?;
    let training = factors.scores.iter().flatten().copied().collect::<Vec<_>>();
    let exposure = econ::linear(&training, &p.next_return_bp, &p.exposure)?;
    let projected = econ::project_pca(&factors, p.new_changes_bp.as_flattened(), &p.pca.names)?;
    let holdout = projected.into_iter().flatten().collect::<Vec<_>>();
    let common = econ::reconstruct_pca(&factors, &holdout)?;
    close(common[1][0], -6.0);
    let forecast = econ::predict(&exposure, &holdout, &p.exposure.names)?;
    let flat = vec![0.0; p.actual_bp.len()];
    let scores = compare(
        quarter_ends,
        "excess_return",
        "bp",
        "base",
        &[("pc1", &forecast.mean), ("flat", &flat)],
        &p.actual_bp,
    )?;
    close(scores.scores["pc1"].mae, 7.0 / 6.0);
    close(scores.scores["flat"].mae, 17.0 / 6.0);
    println!(
        "PC1 explains {:.1}% of training variance. Exposure {:.3}, clustered SE {:.3}. Holdout MAE {:.2} vs {:.2} bp",
        100.0 * factors.explained_variance[0],
        exposure.coefficients[1],
        exposure.std_errors[1],
        scores.scores["pc1"].mae,
        scores.scores["flat"].mae
    );
    Ok(())
}

fn main() -> Result<()> {
    let study: Study = serde_json::from_str(include_str!("applied_research.json"))?;
    credit(study.credit)?;
    cash(study.cash, &study.quarter_ends)?;
    portfolio(study.portfolio, &study.quarter_ends)
}
