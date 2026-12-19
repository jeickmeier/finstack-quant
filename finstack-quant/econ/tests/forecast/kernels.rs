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

// Dated Juniper panels at the September and December closes. References
// use independent NumPy SVD regressions, block Gaussian conditioning and
// a seasonal ARDL. Monetary comparisons use the QR-vs-SVD budget above.
type Drivers = Vec<(i32, Vec<f64>)>;
#[derive(Deserialize)]
struct September {
    history: Drivers,
    fcf: Vec<(i32, f64)>,
    innovations: Drivers,
    base: Drivers,
}
#[derive(Deserialize)]
struct Scenarios {
    base: Vec<f64>,
    down: Vec<f64>,
    base_cov: Vec<f64>,
    down_cov: Vec<f64>,
    sep_base: Drivers,
    sep_down: Drivers,
    dec_hist: Drivers,
    dec_fcf: Vec<(i32, f64)>,
    dec_base: Drivers,
    news: Vec<Vec<f64>>,
    realized: Vec<Vec<f64>>,
}
fn september() -> September {
    serde_json::from_str(include_str!("../data/quarterly_borrower_inputs.json")).unwrap()
}
fn scenarios() -> Scenarios {
    serde_json::from_str(include_str!("../data/quarterly_forecasts.json")).unwrap()
}

fn compare(values: &[f64], expected: &[f64], budget: f64) {
    assert_eq!(values.len(), expected.len());
    for (value, target) in values.iter().zip(expected) {
        assert!((value - target).abs() <= budget, "{value} vs {target}");
    }
}

fn macro_fit_through(
    fx: &BorrowerFixture,
    decision: &DecisionFixture,
    history: &Drivers,
    end: i32,
) -> finstack_quant_econ::ConditionalVarFit {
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
    let initial = InitialMoments {
        mean: bridge
            .means
            .iter()
            .map(|v| v.expect("bridge mean"))
            .collect(),
        covariance: bridge.covariance.clone().expect("bridge covariance"),
    };
    conditional_var(&ConditionalVarSpec {
        names: targets,
        history: history.clone(),
        initial: Some(initial),
        current: decision.origin,
        end,
        max_lags: fx.max_lags,
        scenarios: fx.scenarios.clone(),
    })
    .expect("conditional var")
}

fn fit_juniper_ardl(macro_history: &Drivers, fcf: &[(i32, f64)], start: Option<i32>) -> ArdlFit {
    let periods: Vec<i32> = macro_history.iter().map(|(p, _)| *p).collect();
    let x_flat: Vec<f64> = macro_history
        .iter()
        .flat_map(|(_, row)| row.iter().copied())
        .collect();
    let y: Vec<_> = fcf.iter().map(|(_, v)| Some(*v)).collect();
    let spec = ArdlSpec {
        names: vec!["output".into(), "cost".into(), "rate".into()],
        orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
        seasonal: true,
        start,
    };
    ardl(&x_flat, &y, &periods, &spec).expect("ardl fit")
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
    assert_eq!(sep_fit.errors, 49);
    assert_eq!(sep_fit.error_periods, (8053..=8101).collect::<Vec<_>>());
    for (row, (mean, ids)) in sep_fit.rows.iter().zip([
        (
            0.02172721031300204,
            &["q61.0", "m62.01", "m62.02", "m61.01", "m61.02"][..],
        ),
        (
            -0.007422584447867818,
            &["q61.1", "m62.11", "m62.12", "m61.11", "m61.12"][..],
        ),
        (0.05070870678428573, &["q61.2", "m62.21", "m62.22"][..]),
    ]) {
        close(row.value.unwrap(), mean);
        assert_eq!(row.equations[0].source_ids, ids);
    }
    compare(
        &sep_fit.covariance.unwrap(),
        &[
            2.6344948356637324e-5,
            3.6145772703692437e-6,
            -8.875218242954578e-7,
            3.6145772703692437e-6,
            1.1705738893969643e-5,
            -5.9360143583509535e-8,
            -8.875218242954578e-7,
            -5.9360143583509535e-8,
            1.6847249110589197e-7,
        ],
        1e-14,
    );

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
    assert_eq!(dec_fit.rows.len(), 3);
    for (row, [prior, news, post]) in dec_fit.rows.iter().zip([
        [
            0.008635610323463515,
            -0.022174682521803216,
            -0.013539072198339702,
        ],
        [
            0.002271899740702352,
            0.008107794119683504,
            0.010379693860385855,
        ],
        [
            0.051016528181088205,
            -0.000927068611661995,
            0.05008945956942621,
        ],
    ]) {
        let u = row.update.unwrap();
        close(u.prior, prior);
        close(u.news, news);
        close(u.current, post);
        close(u.revision, 0.);
        close(u.refit, 0.);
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
    let inputs = september();
    let controls = scenarios();
    let var_fit = macro_fit_through(&fx, sep, &inputs.history, 8106);
    assert!(var_fit.warnings.is_empty());
    assert_eq!(var_fit.paths.len(), 2);
    let base = &var_fit.paths[0];
    let downside = &var_fit.paths[1];
    assert_eq!(base.name, "base");
    assert_eq!(downside.name, "downside");
    assert_eq!(base.first, 8102);
    assert_eq!(base.mean.len(), 15);
    assert_eq!(base.covariance.len(), 225);
    assert_eq!(base.lags, 1);
    // Agreement of two block Gaussian solvers in decimal rate units.
    compare(&base.mean, &controls.base, 1e-11);
    compare(&base.covariance, &controls.base_cov, 1e-14);
    compare(&downside.mean, &controls.down, 1e-11);
    compare(&downside.covariance, &controls.down_cov, 1e-14);
    assert!(base.spectral_radius < 1.0);
    assert!(base.fixed_parameters);
    assert!(base.restrictions.is_empty());
    assert_eq!(fx.scenarios[0].restrictions.len(), 4);
    assert_eq!(downside.restrictions.len(), 4);
    for (r, target) in downside.restrictions.iter().zip([
        -0.02003558009695039,
        -0.022054825166788104,
        0.0160769970386479,
        0.06910647954965385,
    ]) {
        assert!(r.residual.abs() < 1e-10, "residual = {}", r.residual);
        close(r.target, target);
        close(r.conditioned, target);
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
    let inputs = september();
    let controls = scenarios();
    let var_fit = macro_fit_through(&fx, sep, &inputs.history, 8106);
    let fcf_history = inputs.fcf;
    let fit_full = fit_juniper_ardl(&inputs.history, &fcf_history, None);
    let fit_trimmed = fit_juniper_ardl(&inputs.history, &fcf_history, Some(8060));
    assert_eq!(fit_full.order, ArdlOrder { p: 1, q: 0 });
    assert_eq!(fit_full.coefficients.len(), 8);
    for (coef, expected) in fit_full.coefficients.iter().zip([
        9528637.29791872,
        0.02956051950363587,
        128297382.75118613,
        -135322919.64251056,
        -52815624.66694434,
        304909.7803212717,
        868598.5391087339,
        -295643.7003331586,
    ]) {
        close(*coef, expected);
    }
    assert!(
        fit_trimmed.residuals.len() < fit_full.residuals.len()
            && fit_trimmed.residuals[0].0 >= 8060
    );

    let base_drivers = controls.sep_base;
    let down_drivers = controls.sep_down;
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
    // One cent in USD covers double precision solves and recursive projection.
    compare(
        &pred_base.mean,
        &[
            11924861.101634694,
            6164987.4789035935,
            6429543.049598668,
            6904557.40143103,
            7653109.178506565,
        ],
        0.01,
    );
    compare(
        &pred_down.mean,
        &[
            11911595.724815324,
            1189106.0026856866,
            3275860.0055400357,
            5183724.664864671,
            6549914.339302962,
        ],
        0.01,
    );
    let pre_path_drivers = inputs.history;
    let macro_innovations = inputs.innovations;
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
    // 199 PCG64 draws on streams zero and one, principal root of
    // the correlation matrix, four-quarter residual blocks and type-7
    // quantiles. The conditional covariance has four deterministic axes.
    for (step, [p10, p50, p90, negative]) in [
        (
            &sim_base.steps[1],
            [
                365264.45388259576,
                5923793.669684551,
                12201920.396879,
                0.08040201005025126,
            ],
        ),
        (
            &sim_down.steps[1],
            [
                -3753595.2953505176,
                359883.4918236388,
                6436815.900462049,
                0.49246231155778897,
            ],
        ),
    ] {
        compare(
            &[step.p10.unwrap(), step.p50.unwrap(), step.p90.unwrap()],
            &[p10, p50, p90],
            0.01,
        );
        close(step.distribution.negative_frequency.unwrap(), negative);
    }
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

    let inputs = september();
    let controls = scenarios();
    let sep_fit = macro_fit_through(&fx, sep, &inputs.history, 8103);
    compare(&sep_fit.paths[0].mean, &controls.base[..6], 1e-11);
    let fit_sep = fit_juniper_ardl(&inputs.history, &inputs.fcf, None);
    let hist_sep = inputs.fcf;
    let pred_sep = predict_ardl(
        &fit_sep,
        &ArdlPredictionSpec {
            history: hist_sep.clone(),
            drivers: inputs.base.clone(),
            end: 8103,
        },
    )
    .expect("sep prediction");
    let f_sep = *pred_sep.mean.last().expect("q4 forecast");

    let dec_fit = macro_fit_through(&fx, dec, &controls.dec_hist, 8103);
    compare(
        &dec_fit.paths[0].mean,
        &[
            -0.013539072198339702,
            0.010379693860385855,
            0.05008945956942621,
        ],
        1e-11,
    );
    let hist_dec = controls.dec_fcf;
    let fit_dec = fit_juniper_ardl(&controls.dec_hist, &hist_dec, None);
    let drivers_dec = controls.dec_base;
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

    // There were no changes to the pre-8102 macro data. The separate
    // news panel adds realized Q3, keeping the September Q4 assumption.
    let orig_rows: Vec<_> = inputs.base.into_iter().map(|(_, v)| v).collect();
    let revised_rows = orig_rows.clone();
    let news_rows = controls.news;
    let dec_8103_driver = drivers_dec.last().unwrap().1.clone();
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
                realized: Some(controls.realized),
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

    // Frozen model, realized drivers, and refit controls from the
    // independent seasonal regressions, with forecast minus actual signs.
    close(report.forecast, 6164987.4789035935);
    let u = report.update.unwrap();
    close(u.forecast, 3919824.5478476323);
    close(u.change, -2245162.931055961);
    close(u.revisions, 0.);
    close(u.news, 61342.183877880685);
    close(u.assumptions, -2366632.894643096);
    close(u.refit, 60127.779709253926);
    close(u.reweight, 0.);
    close(u.membership, 0.);
    let e = report.error.unwrap();
    close(e.first_error, 2164987.4789035935);
    close(e.latest_error.unwrap(), 3164987.4789035935);
    close(e.revision.unwrap(), 1000000.);
    close(e.driver_error.unwrap(), 1955264.0860117283);
    close(e.residual_error.unwrap(), 209723.39289186522);
    close(e.unattributed, 0.);
    let c = &report.contributions[0];
    close(c.realized.unwrap(), 4209723.392891865);
    close(c.news, 61342.183877880685);
    close(c.assumptions, -2366632.894643096);
    close(c.refit, 60127.779709253926);
    close(c.driver_error, 1955264.0860117283);
    close(c.residual_error, 209723.39289186522);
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
