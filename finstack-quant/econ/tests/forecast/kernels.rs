//! Integration checks for the six promoted forecasting kernels and forecast attribution.

use finstack_quant_econ::{
    ArdlFit, ArdlOrder, ArdlPredictionSpec, ArdlSimulationSpec, ArdlSpec, BridgeRule, Combination,
    CombinationHistory, CombinationMethod, CombinationSpec, ConditionalVarSpec, ExplanationSpec,
    FiscalPeriod, ForecastComponent, ForecastOutcome, ForecastUpdate, FrozenProjection,
    InitialMoments, MonthlyRelease, NowcastSpec, ProjectionPath, Release, Scenario, SimulationSpec,
    UpdatePaths, UpdatedComponent, ardl, combine_forecasts, conditional_var, explain_forecast,
    nowcast, predict_ardl, simulate_ardl,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct BridgeFixture {
    monthly: Vec<MonthlyRelease>,
    rules: Vec<BridgeRule>,
    min_history: usize,
    min_errors: usize,
}

#[derive(Deserialize)]
struct DecisionFixture {
    id: String,
    origin: i32,
    period_end: i32,
    decision: i32,
    cutoff: i32,
    previous_cutoff: Option<i32>,
}

#[derive(Deserialize)]
struct BorrowerFixture {
    calendar: Vec<FiscalPeriod>,
    decisions: Vec<DecisionFixture>,
    releases: Vec<Release>,
    scenarios: Vec<Scenario>,
    nowcast: BridgeFixture,
    max_lags: usize,
    simulation: SimulationSpec,
}

fn fixture() -> BorrowerFixture {
    serde_json::from_str(include_str!("../../examples/quarterly_borrower.json"))
        .expect("quarterly borrower fixture")
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-8 * (1.0 + expected.abs()),
        "{actual} vs {expected}"
    );
}

fn visible_macro_rows(releases: &[Release], max_period: i32, cutoff: i32) -> Vec<(i32, Vec<f64>)> {
    let names = ["output", "cost", "rate"];
    let mut latest: BTreeMap<(i32, usize), (i32, &str, f64)> = BTreeMap::new();
    for r in releases {
        if r.entity == "macro"
            && r.period <= max_period
            && r.available <= cutoff
            && let Some(col) = names.iter().position(|n| *n == r.name)
        {
            latest
                .entry((r.period, col))
                .and_modify(|cur| {
                    if (r.available, r.id.as_str()) > (cur.0, cur.1) {
                        *cur = (r.available, r.id.as_str(), r.value);
                    }
                })
                .or_insert((r.available, r.id.as_str(), r.value));
        }
    }
    let mut by_period: BTreeMap<i32, [Option<f64>; 3]> = BTreeMap::new();
    for ((period, col), (_, _, value)) in latest {
        by_period.entry(period).or_default()[col] = Some(value);
    }
    by_period
        .into_iter()
        .filter_map(|(period, row)| Some((period, vec![row[0]?, row[1]?, row[2]?])))
        .collect()
}

fn visible_entity_series(
    releases: &[Release],
    entity: &str,
    name: &str,
    max_period: i32,
    cutoff: i32,
) -> BTreeMap<i32, f64> {
    let mut latest: BTreeMap<i32, (i32, &str, f64)> = BTreeMap::new();
    for r in releases {
        if r.entity == entity && r.name == name && r.period <= max_period && r.available <= cutoff {
            latest
                .entry(r.period)
                .and_modify(|cur| {
                    if (r.available, r.id.as_str()) > (cur.0, cur.1) {
                        *cur = (r.available, r.id.as_str(), r.value);
                    }
                })
                .or_insert((r.available, r.id.as_str(), r.value));
        }
    }
    latest
        .into_iter()
        .map(|(period, (_, _, value))| (period, value))
        .collect()
}

fn macro_fit_through(
    fx: &BorrowerFixture,
    decision: &DecisionFixture,
    end: i32,
) -> (
    finstack_quant_econ::NowcastFit,
    Vec<(i32, Vec<f64>)>,
    finstack_quant_econ::ConditionalVarFit,
) {
    let targets = vec!["output".into(), "cost".into(), "rate".into()];
    let bridge = nowcast(&NowcastSpec {
        entity: "macro".into(),
        targets: targets.clone(),
        releases: fx.releases.clone(),
        monthly: fx.nowcast.monthly.clone(),
        rules: fx.nowcast.rules.clone(),
        calendar: fx.calendar.clone(),
        first: decision.origin,
        last: decision.origin,
        period_end: decision.period_end,
        cutoff: decision.cutoff,
        previous_cutoff: decision.previous_cutoff,
        window: None,
        min_history: fx.nowcast.min_history,
        min_errors: fx.nowcast.min_errors,
        factor: None,
    })
    .expect("bridge fit");
    let macro_history = visible_macro_rows(&fx.releases, decision.origin - 1, decision.cutoff);
    let initial = InitialMoments {
        mean: bridge
            .means
            .iter()
            .map(|v| v.expect("bridge mean"))
            .collect(),
        covariance: bridge.covariance.clone().expect("bridge covariance"),
    };
    let var_fit = conditional_var(&ConditionalVarSpec {
        names: targets,
        history: macro_history.clone(),
        initial: Some(initial),
        current: decision.origin,
        end,
        max_lags: fx.max_lags,
        scenarios: fx.scenarios.clone(),
    })
    .expect("conditional var");
    (bridge, macro_history, var_fit)
}

fn path_drivers_through(
    macro_history: &[(i32, Vec<f64>)],
    path: &finstack_quant_econ::MacroPath,
    end: i32,
) -> Vec<(i32, Vec<f64>)> {
    let k = path.names.len();
    let mut rows: BTreeMap<i32, Vec<f64>> = macro_history
        .iter()
        .filter(|(p, _)| *p < path.first)
        .cloned()
        .collect();
    let n_quarters = (end - path.first + 1) as usize;
    for step in 0..n_quarters {
        rows.insert(
            path.first + step as i32,
            path.mean[step * k..(step + 1) * k].to_vec(),
        );
    }
    rows.into_iter().collect()
}

fn fit_juniper_ardl(
    releases: &[Release],
    macro_history: &[(i32, Vec<f64>)],
    cutoff: i32,
    start: Option<i32>,
) -> (ArdlFit, Vec<(i32, f64)>) {
    let last_macro = macro_history.last().expect("macro history").0;
    let fcf = visible_entity_series(releases, "Juniper Packaging", "fcf", last_macro, cutoff);
    let periods: Vec<i32> = macro_history.iter().map(|(p, _)| *p).collect();
    let x_flat: Vec<f64> = macro_history
        .iter()
        .flat_map(|(_, row)| row.iter().copied())
        .collect();
    let y: Vec<Option<f64>> = periods.iter().map(|p| fcf.get(p).copied()).collect();
    let spec = ArdlSpec {
        names: vec!["output".into(), "cost".into(), "rate".into()],
        orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
        seasonal: true,
        start,
    };
    let fit = ardl(&x_flat, &y, &periods, &spec).expect("ardl fit");
    let history: Vec<(i32, f64)> = periods
        .iter()
        .filter_map(|p| fcf.get(p).map(|&v| (*p, v)))
        .collect();
    (fit, history)
}

#[test]
fn nowcast_estimates_unfinished_macro_block_and_reconciles_updates() {
    let fx = fixture();
    let sep = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .expect("sep decision");
    let sep_fit = nowcast(&NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into(), "cost".into(), "rate".into()],
        releases: fx.releases.clone(),
        monthly: fx.nowcast.monthly.clone(),
        rules: fx.nowcast.rules.clone(),
        calendar: fx.calendar.clone(),
        first: sep.origin,
        last: sep.origin,
        period_end: sep.period_end,
        cutoff: sep.cutoff,
        previous_cutoff: None,
        window: None,
        min_history: fx.nowcast.min_history,
        min_errors: fx.nowcast.min_errors,
        factor: None,
    })
    .expect("sep nowcast");
    assert_eq!(sep_fit.rows.len(), 3);
    assert!(sep_fit.means.iter().all(Option::is_some));
    assert!(sep_fit.errors >= fx.nowcast.min_errors);
    assert_eq!(sep_fit.error_periods.len(), sep_fit.errors);
    let cov = sep_fit.covariance.expect("3x3 bridge covariance");
    assert_eq!(cov.len(), 9);
    for i in 0..3 {
        assert!(cov[i * 3 + i] >= 0.0);
        for j in 0..3 {
            close(cov[i * 3 + j], cov[j * 3 + i]);
        }
    }

    let dec = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-12-30")
        .expect("dec decision");
    let dec_fit = nowcast(&NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into(), "cost".into(), "rate".into()],
        releases: fx.releases,
        monthly: fx.nowcast.monthly,
        rules: fx.nowcast.rules,
        calendar: fx.calendar,
        first: dec.origin,
        last: dec.origin,
        period_end: dec.period_end,
        cutoff: dec.cutoff,
        previous_cutoff: dec.previous_cutoff,
        window: None,
        min_history: fx.nowcast.min_history,
        min_errors: fx.nowcast.min_errors,
        factor: None,
    })
    .expect("dec nowcast");
    let updated_rows: Vec<_> = dec_fit.rows.iter().filter_map(|r| r.update).collect();
    assert!(!updated_rows.is_empty());
    for u in updated_rows {
        close(u.revision + u.news + u.refit, u.current - u.prior);
    }
}

#[test]
fn conditional_var_propagates_bridge_moments_and_enforces_restrictions() {
    let fx = fixture();
    let sep = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .expect("sep decision");
    let (_bridge, _history, var_fit) = macro_fit_through(&fx, sep, 8106);
    assert!(var_fit.warnings.is_empty());
    assert_eq!(var_fit.paths.len(), 2);
    let base = &var_fit.paths[0];
    let downside = &var_fit.paths[1];
    assert_eq!(base.name, "base");
    assert_eq!(downside.name, "downside");
    assert_eq!(base.first, 8102);
    assert_eq!(base.mean.len(), 15);
    assert_eq!(base.covariance.len(), 225);
    assert!(base.lags >= 1 && base.lags <= fx.max_lags);
    assert!(base.spectral_radius < 1.0);
    assert!(base.fixed_parameters);
    assert!(base.restrictions.is_empty());
    assert_eq!(
        downside.restrictions.len(),
        fx.scenarios[0].restrictions.len()
    );
    for r in &downside.restrictions {
        assert!(r.residual.abs() < 1e-10, "residual = {}", r.residual);
        if r.restriction.relative {
            close(r.target, r.base + r.restriction.value);
        }
        close(r.conditioned, r.target);
    }
}

#[test]
fn ardl_predict_and_simulate_ardl_compose_on_borrower_fixture() {
    let fx = fixture();
    let sep = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .expect("sep decision");
    let (_bridge, macro_history, var_fit) = macro_fit_through(&fx, sep, 8106);
    let (fit_full, fcf_history) = fit_juniper_ardl(&fx.releases, &macro_history, sep.cutoff, None);
    let (fit_trimmed, _) = fit_juniper_ardl(&fx.releases, &macro_history, sep.cutoff, Some(8060));
    assert!(
        fit_trimmed.residuals.len() < fit_full.residuals.len()
            && fit_trimmed.residuals[0].0 >= 8060
    );

    let base_drivers = path_drivers_through(&macro_history, &var_fit.paths[0], 8106);
    let down_drivers = path_drivers_through(&macro_history, &var_fit.paths[1], 8106);
    let pred_base = predict_ardl(
        &fit_full,
        &ArdlPredictionSpec {
            history: fcf_history.clone(),
            drivers: base_drivers,
            end: 8106,
        },
    )
    .expect("base prediction");
    let pred_down = predict_ardl(
        &fit_full,
        &ArdlPredictionSpec {
            history: fcf_history.clone(),
            drivers: down_drivers,
            end: 8106,
        },
    )
    .expect("downside prediction");
    assert_eq!(pred_base.periods, vec![8102, 8103, 8104, 8105, 8106]);
    assert_eq!(pred_down.periods, pred_base.periods);
    assert!(pred_base.mean[1] > pred_down.mean[1]);

    let pre_path_drivers: Vec<(i32, Vec<f64>)> = macro_history
        .iter()
        .filter(|(p, _)| *p < var_fit.paths[0].first)
        .cloned()
        .collect();
    let k = var_fit.paths[0].names.len();
    let var_n = var_fit.paths[0].n_obs;
    let first_innov_period = pre_path_drivers.last().expect("macro rows").0 - var_n as i32 + 1;
    let macro_innovations: Vec<(i32, Vec<f64>)> = (0..var_n)
        .map(|i| {
            (
                first_innov_period + i as i32,
                var_fit.paths[0].innovations[i * k..(i + 1) * k].to_vec(),
            )
        })
        .collect();
    let sim_spec_cfg = SimulationSpec {
        retain_draws: true,
        ..fx.simulation
    };
    let sim_base = simulate_ardl(&ArdlSimulationSpec {
        fit: fit_full.clone(),
        history: fcf_history.clone(),
        drivers: pre_path_drivers.clone(),
        path: var_fit.paths[0].clone(),
        end: 8106,
        macro_innovations: Some(macro_innovations.clone()),
        simulation: sim_spec_cfg,
    })
    .expect("base simulation");
    let sim_repeat = simulate_ardl(&ArdlSimulationSpec {
        fit: fit_full.clone(),
        history: fcf_history.clone(),
        drivers: pre_path_drivers.clone(),
        path: var_fit.paths[0].clone(),
        end: 8106,
        macro_innovations: Some(macro_innovations),
        simulation: sim_spec_cfg,
    })
    .expect("repeat simulation");
    assert_eq!(sim_base, sim_repeat);
    let sim_down = simulate_ardl(&ArdlSimulationSpec {
        fit: fit_full,
        history: fcf_history,
        drivers: pre_path_drivers,
        path: var_fit.paths[1].clone(),
        end: 8106,
        macro_innovations: None,
        simulation: sim_spec_cfg,
    })
    .expect("downside simulation");
    assert_eq!(sim_base.steps.len(), 5);
    let dep = sim_base
        .residual_dependence
        .expect("residual dependence computed");
    assert!(dep.n_obs > 0 && dep.pairs == 3);
    for step in &sim_base.steps {
        let p10 = step.p10.expect("p10");
        let p50 = step.p50.expect("p50");
        let p90 = step.p90.expect("p90");
        assert!(p10 <= p50 && p50 <= p90);
        assert_eq!(step.distribution.successful, sim_spec_cfg.replications);
        assert_eq!(
            step.distribution.draws.as_ref().map(Vec::len),
            Some(sim_spec_cfg.replications)
        );
        let nf = step.distribution.negative_frequency.expect("neg freq");
        assert!((0.0..=1.0).contains(&nf));
    }
    assert!(sim_base.steps[1].p50.unwrap() > sim_down.steps[1].p50.unwrap());
}

#[test]
fn combine_forecasts_supports_point_weights_and_mixtures() {
    let history = vec![
        CombinationHistory {
            decision: 100,
            actual: Some(10.0),
            forecasts: vec![Some(11.0), Some(13.0)],
        },
        CombinationHistory {
            decision: 200,
            actual: Some(8.0),
            forecasts: vec![Some(9.0), Some(11.0)],
        },
    ];
    let inv = combine_forecasts(&CombinationSpec {
        combination: Combination {
            models: vec!["m1".into(), "m2".into()],
            method: CombinationMethod::InverseMse,
            window: 2,
            distribution: true,
        },
        history: history.clone(),
        current: Some(vec![Some(10.0), Some(5.0)]),
        draws: Some(vec![vec![-1.0, 1.0], vec![3.0, 5.0]]),
        probabilities: None,
    })
    .expect("inverse mse blend");
    assert_eq!(inv.fit.weights.len(), 2);
    close(inv.fit.weights[0], 0.9);
    close(inv.fit.weights[1], 0.1);
    close(inv.point.expect("point"), 9.5);
    assert_eq!(inv.probabilities, vec![0.1, 0.5, 0.9]);
    close(inv.negative_frequency.expect("neg freq"), 0.45);
    assert_eq!(inv.quantiles.expect("quantiles"), vec![-1.0, 1.0, 1.0]);

    let eq = combine_forecasts(&CombinationSpec {
        combination: Combination {
            models: vec!["m1".into(), "m2".into()],
            method: CombinationMethod::Equal,
            window: 8,
            distribution: false,
        },
        history,
        current: Some(vec![Some(10.0), Some(6.0)]),
        draws: Some(vec![vec![9.0, 11.0], vec![5.0, 7.0]]),
        probabilities: Some(vec![0.25, 0.5, 0.75]),
    })
    .expect("equal blend");
    assert_eq!(eq.fit.weights, vec![0.5, 0.5]);
    close(eq.point.expect("equal point"), 8.0);
    assert_eq!(eq.probabilities, vec![0.25, 0.5, 0.75]);
    assert_eq!(eq.quantiles.expect("quantiles"), vec![5.0, 7.0, 9.0]);
}

#[test]
fn explain_forecast_reconciles_grouped_update_error_and_residual_error() {
    let fx = fixture();
    let sep = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-09-30")
        .expect("sep decision");
    let dec = fx
        .decisions
        .iter()
        .find(|d| d.id == "2025-12-30")
        .expect("dec decision");

    let (_b_sep, macro_sep, var_sep) = macro_fit_through(&fx, sep, 8103);
    let (fit_sep, hist_sep) = fit_juniper_ardl(&fx.releases, &macro_sep, sep.cutoff, None);
    let pred_sep = predict_ardl(
        &fit_sep,
        &ArdlPredictionSpec {
            history: hist_sep.clone(),
            drivers: path_drivers_through(&macro_sep, &var_sep.paths[0], 8103),
            end: 8103,
        },
    )
    .expect("sep prediction");
    let f_sep = *pred_sep.mean.last().expect("q4 forecast");

    let (_b_dec, macro_dec, var_dec) = macro_fit_through(&fx, dec, 8103);
    let (fit_dec, hist_dec) = fit_juniper_ardl(&fx.releases, &macro_dec, dec.cutoff, None);
    let drivers_dec = path_drivers_through(&macro_dec, &var_dec.paths[0], 8103);
    let pred_dec = predict_ardl(
        &fit_dec,
        &ArdlPredictionSpec {
            history: hist_dec.clone(),
            drivers: drivers_dec.clone(),
            end: 8103,
        },
    )
    .expect("dec prediction");
    let f_dec = *pred_dec.mean.last().expect("dec q4 forecast");

    let mut path_sep_drivers = path_drivers_through(&macro_sep, &var_sep.paths[0], 8103);
    let mut path_revised_drivers = path_sep_drivers.clone();
    // Apply any macro revision prior to 8101 while keeping 8102..=8103 at September forecast.
    for (p, row) in &mut path_revised_drivers {
        if *p <= 8101
            && let Some((_, r)) = macro_dec.iter().find(|(dp, _)| dp == p)
        {
            *row = r.clone();
        }
    }
    let revised_rows: Vec<Vec<f64>> = path_revised_drivers
        .iter()
        .map(|(_, r)| r.clone())
        .collect();
    let orig_rows: Vec<Vec<f64>> = path_sep_drivers.iter().map(|(_, r)| r.clone()).collect();
    // News path adds observed 8102 outcome & 8102 realized macro while holding 8103 at September assumption.
    let mut news_rows = revised_rows.clone();
    let idx_8102 = path_sep_drivers
        .iter()
        .position(|(p, _)| *p == 8102)
        .expect("8102 position");
    let row_8102 = macro_dec
        .iter()
        .find(|(p, _)| *p == 8102)
        .expect("released 8102 macro")
        .1
        .clone();
    news_rows[idx_8102] = row_8102.clone();
    let dec_8103_driver = drivers_dec.last().expect("dec 8103 assumption").1.clone();
    let macro_actual_8103 = visible_macro_rows(&fx.releases, 8103, 20500)
        .into_iter()
        .find(|(p, _)| *p == 8103)
        .expect("realized 8103 macro")
        .1;

    path_sep_drivers.clear();
    let report = explain_forecast(&ExplanationSpec {
        target: "Juniper Packaging:fcf:USD".into(),
        period: 8103,
        decision: sep.decision,
        components: vec![ForecastComponent {
            model: "dynamic".into(),
            weight: 1.0,
            forecast: f_sep,
            realized: None,
            projection: Some(FrozenProjection {
                fit: fit_sep,
                initial: ProjectionPath {
                    last_period: 8101,
                    history: hist_sep.iter().map(|(_, v)| *v).collect(),
                    drivers: orig_rows,
                },
                realized: Some(vec![row_8102, macro_actual_8103]),
            }),
        }],
        update: Some(ForecastUpdate {
            decision: dec.decision,
            components: vec![UpdatedComponent {
                model: "dynamic".into(),
                weight: 1.0,
                forecast: f_dec,
                revised: None,
                news: None,
                assumptions: None,
                paths: Some(UpdatePaths {
                    revised: Some(ProjectionPath {
                        last_period: 8101,
                        history: hist_sep.iter().map(|(_, v)| *v).collect(),
                        drivers: revised_rows,
                    }),
                    news: Some(ProjectionPath {
                        last_period: 8102,
                        history: hist_dec.iter().map(|(_, v)| *v).collect(),
                        drivers: news_rows,
                    }),
                    assumptions: Some(vec![dec_8103_driver]),
                    refit: Some(fit_dec),
                }),
            }],
        }),
        actual: Some(ForecastOutcome {
            first: 4_000_000.0,
            first_day: 20494,
            latest: Some(3_000_000.0),
            latest_day: Some(20518),
        }),
    })
    .expect("forecast explanation");

    let u = report.update.expect("grouped update breakdown");
    close(
        u.revisions + u.news + u.assumptions + u.refit + u.reweight + u.membership,
        u.change,
    );
    close(u.forecast - report.forecast, u.change);
    let e = report.error.expect("grouped error breakdown");
    close(
        e.driver_error.expect("driver error")
            + e.residual_error.expect("residual error")
            + e.unattributed,
        e.first_error,
    );
    close(
        e.first_error + e.revision.expect("revision"),
        e.latest_error.expect("latest error"),
    );
    close(
        report.contributions[0].residual_error,
        e.residual_error.expect("residual error"),
    );
}

#[test]
fn promoted_kernels_reject_malformed_inputs() {
    // 1. ardl: duplicate period
    assert!(
        ardl(
            &[1.0, 2.0],
            &[Some(1.0), Some(2.0)],
            &[1, 1],
            &ArdlSpec {
                names: vec!["x".into()],
                orders: vec![ArdlOrder { p: 0, q: 0 }],
                seasonal: false,
                start: None,
            },
        )
        .is_err()
    );

    // 2. predict_ardl: end not strictly after history
    let fit = ardl(
        &(0..12)
            .map(|t| ((t * 3 + 1) % 7) as f64)
            .collect::<Vec<_>>(),
        &(0..12)
            .map(|t| Some(1.0 + 0.4 * (t % 5) as f64 + 0.5 * ((t * 3 + 1) % 7) as f64))
            .collect::<Vec<_>>(),
        &(0..12).collect::<Vec<_>>(),
        &ArdlSpec {
            names: vec!["orders".into()],
            orders: vec![ArdlOrder { p: 1, q: 0 }],
            seasonal: false,
            start: None,
        },
    )
    .expect("valid ardl");
    assert!(
        predict_ardl(
            &fit,
            &ArdlPredictionSpec {
                history: vec![(11, 5.0)],
                drivers: vec![(11, vec![3.0])],
                end: 11,
            },
        )
        .is_err()
    );

    // 3. nowcast: previous_cutoff >= cutoff and >2 quarter span
    let fx = fixture();
    assert!(
        nowcast(&NowcastSpec {
            entity: "macro".into(),
            targets: vec!["output".into()],
            releases: fx.releases.clone(),
            monthly: fx.nowcast.monthly.clone(),
            rules: vec![fx.nowcast.rules[0].clone()],
            calendar: fx.calendar.clone(),
            first: 8100,
            last: 8102,
            period_end: 20361,
            cutoff: 20360,
            previous_cutoff: None,
            window: None,
            min_history: 4,
            min_errors: 2,
            factor: None,
        })
        .is_err()
    );
    assert!(
        nowcast(&NowcastSpec {
            entity: "macro".into(),
            targets: vec!["output".into()],
            releases: fx.releases,
            monthly: fx.nowcast.monthly,
            rules: vec![fx.nowcast.rules[0].clone()],
            calendar: fx.calendar,
            first: 8102,
            last: 8102,
            period_end: 20361,
            cutoff: 20360,
            previous_cutoff: Some(20360),
            window: None,
            min_history: 4,
            min_errors: 2,
            factor: None,
        })
        .is_err()
    );

    // 4. conditional_var: duplicate history & mismatched InitialMoments
    assert!(
        conditional_var(&ConditionalVarSpec {
            names: vec!["x".into()],
            history: vec![(1, vec![0.1]), (1, vec![0.2])],
            initial: None,
            current: 1,
            end: 2,
            max_lags: 1,
            scenarios: vec![],
        })
        .is_err()
    );
    assert!(
        conditional_var(&ConditionalVarSpec {
            names: vec!["x".into()],
            history: (1..=8).map(|t| (t, vec![0.01 * t as f64])).collect(),
            initial: Some(InitialMoments {
                mean: vec![0.1],
                covariance: vec![0.01],
            }),
            current: 8,
            end: 9,
            max_lags: 1,
            scenarios: vec![],
        })
        .is_err()
    );

    // 5. combine_forecasts: probabilities without draws
    assert!(
        combine_forecasts(&CombinationSpec {
            combination: Combination {
                models: vec!["a".into(), "b".into()],
                method: CombinationMethod::Equal,
                window: 2,
                distribution: false,
            },
            history: vec![],
            current: None,
            draws: None,
            probabilities: Some(vec![0.5]),
        })
        .is_err()
    );

    // 6. simulate_ardl: missing fitted driver column in MacroPath
    let var_fit = conditional_var(&ConditionalVarSpec {
        names: vec!["other".into()],
        history: (0..=11)
            .map(|t| (t, vec![((t * 3 + 1) % 7) as f64]))
            .collect(),
        initial: None,
        current: 11,
        end: 12,
        max_lags: 1,
        scenarios: vec![],
    })
    .expect("var fit");
    assert!(
        simulate_ardl(&ArdlSimulationSpec {
            fit,
            history: vec![(11, 5.0)],
            drivers: vec![],
            path: var_fit.paths[0].clone(),
            end: 12,
            macro_innovations: None,
            simulation: SimulationSpec {
                seed: 7,
                replications: 4,
                retain_draws: false,
            },
        })
        .is_err()
    );
}
