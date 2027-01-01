//! One workload per investment research stage, mostly the registered schema example
//! or a scaled copy of it. Match cases and scale factors in the Node Econ benchmark.

use crate::empirical::noise;
use criterion::Criterion;
use finstack_quant_core::Result;
use finstack_quant_econ as econ;
use serde::de::DeserializeOwned;
use std::hint::black_box;

fn example<S: DeserializeOwned>(name: &str) -> S {
    let suffix = format!("/{name}_spec.schema.json");
    let mut schema = econ::schema::ARTIFACTS
        .iter()
        .find(|a| a.relative_path.ends_with(&suffix))
        .expect("registered research specification")
        .generate()
        .expect("valid research schema");
    serde_json::from_value(schema["examples"][0].take()).expect("typed research example")
}

fn measure<S, F>(c: &mut Criterion, name: &str, spec: S, estimate: fn(&S) -> Result<F>) {
    c.bench_function(&format!("research/{name}"), |b| {
        b.iter(|| estimate(black_box(&spec)).expect("valid research benchmark"));
    });
}

/// As `measure`, after one untimed run that must return a complete estimate.
fn measure_complete<S, F>(
    c: &mut Criterion,
    name: &str,
    spec: S,
    estimate: fn(&S) -> Result<F>,
    complete: impl Fn(&F) -> bool,
) {
    c.bench_function(&format!("research/{name}"), |b| {
        let run = || estimate(black_box(&spec)).expect("valid research benchmark");
        assert!(complete(&run()), "{name} is incomplete");
        b.iter(run);
    });
}

/// Eight entities over ten periods, two series that load on each other's first lag.
fn panel_var_spec() -> econ::PanelVarSpec {
    let mut panel = econ::PanelVarData {
        names: vec!["a".into(), "b".into()],
        entities: vec![],
        periods: vec![],
        values: vec![],
    };
    for entity in 0..8 {
        let mut previous = [0.; 2];
        for period in 0..10 {
            let k = 2 * (10 * entity + period);
            let effect = 2. * noise(entity);
            previous = [
                effect + 0.4 * previous[0] + 0.1 * previous[1] + 8. * noise(k),
                effect + 0.2 * previous[0] + 0.3 * previous[1] + 8. * noise(k + 1),
            ];
            panel.entities.push(entity as i32);
            panel.periods.push(period as i32);
            panel.values.push(previous.to_vec());
        }
    }
    econ::PanelVarSpec {
        panel,
        transform: econ::PanelVarTransform::Fd,
        system: true,
        collapse: true,
        two_step: true,
        windmeijer: true,
        models: vec![econ::PanelVarModel {
            lags: 1,
            min_lag: 2,
            max_lag: 3,
        }],
        selection: econ::PanelVarCriterion::Bic,
        horizon: 3,
        bootstrap: vec![],
    }
}

/// Two announcements for each of three issuers in 39 weeks of daily returns.
fn event_study_spec() -> econ::EventStudySpec {
    // Weekdays from Wednesday 1 January 2025, in days since 1970.
    let sessions: Vec<i32> = (20_089..20_362).filter(|day| (day + 3) % 7 < 5).collect();
    let market: Vec<f64> = (0..sessions.len()).map(|i| 0.024 * noise(i)).collect();
    let assets = (0..3)
        .map(|issuer| {
            let beta = 0.8 + 0.2 * issuer as f64;
            econ::EventAsset {
                issuer: format!("Issuer {issuer}"),
                returns: market
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Some(beta * m + 0.018 * noise(200 * (issuer + 1) + i)))
                    .collect(),
                announcements: vec![sessions[84 + 2 * issuer], sessions[149 + 4 * issuer]],
            }
        })
        .collect();
    econ::EventStudySpec {
        sessions,
        market,
        assets,
        estimation: 50,
        gap: 3,
        before: 1,
        after: 1,
        level: 0.95,
    }
}

pub(super) fn stages(c: &mut Criterion) {
    // One case per latent-model stage, and two larger cases.
    let mut long: econ::LinearStateSpec = example("linear_state");
    long.y.resize(4096, 0.);
    long.observed.resize(4096, false);
    measure_complete(c, "long_filter", long, econ::linear_states, |fit| {
        fit.states.periods == 4096
    });
    let mut wide: econ::StaticFactorSpec = example("static_factor");
    wide.x = [vec![-1.; 64], vec![1.; 64]]
        .into_iter()
        .cycle()
        .take(128)
        .collect();
    wide.names = (0..64).map(|i| format!("x{i}")).collect();
    wide.blocks[0].columns = (0..64).collect();
    measure(c, "wide_factors", wide, econ::static_factors);
    measure(
        c,
        "linear_states",
        example("linear_state"),
        econ::linear_states,
    );
    measure(c, "sarima", example("sarima"), econ::sarima);
    measure(
        c,
        "seasonal_adjustment",
        example("seasonal"),
        econ::seasonal_adjustment,
    );
    measure(
        c,
        "markov_switching",
        example("switching"),
        econ::markov_switching,
    );
    measure(
        c,
        "conditional_variance",
        example("conditional_variance"),
        econ::conditional_variance,
    );
    measure(
        c,
        "simulation_smoother",
        example("simulation_smoother"),
        econ::simulation_smoother,
    );
    measure(c, "mixed_var", example("mixed_var"), econ::mixed_var);
    measure(
        c,
        "static_factors",
        example("static_factor"),
        econ::static_factors,
    );
    measure(
        c,
        "vintage_bridge",
        example("vintage_bridge"),
        econ::vintage_bridge,
    );

    // One case per time-series stage.
    measure(c, "ar_spectrum", example("ar_spectrum"), econ::ar_spectrum);
    measure(c, "ardl_bounds", example("ardl_bounds"), econ::ardl_bounds);
    measure(
        c,
        "var_analysis",
        example("var_analysis"),
        econ::var_analysis,
    );
    measure(c, "separate", example("separation"), econ::separate);
    measure_complete(c, "panel_var", panel_var_spec(), econ::panel_var, |fit| {
        fit.covariance.iter().flatten().all(|v| v.is_finite())
    });
    measure(
        c,
        "forecast_accuracy",
        example("accuracy"),
        econ::forecast_accuracy,
    );
    measure(c, "bubble_scan", example("bubble"), econ::bubble_scan);
    measure(c, "svec", example("svec"), econ::svec);
    measure(c, "shocks", example("shock"), econ::shocks);

    // 30 issuers on the same eight dates, with two validation origins.
    let mut path: econ::PenalizedSpec = example("penalized");
    let rows = std::mem::take(&mut path.splits.rows);
    for i in 0..30 {
        for row in &rows {
            let mut copy = row.clone();
            copy.entity = format!("{}-{i}", row.entity);
            path.splits.rows.push(copy);
        }
    }
    path.x = path
        .x
        .iter()
        .cycle()
        .take(30 * rows.len())
        .cloned()
        .collect();
    path.y = path.y.repeat(30);
    measure_complete(c, "penalized", path, econ::penalized, |fit| {
        fit.splits.refit.len() == 240
    });

    measure_complete(
        c,
        "event_study",
        event_study_spec(),
        econ::event_study,
        |fit| fit.matched == 6 && fit.mean_car.is_some(),
    );

    let mut peers: econ::MixedEffectsSpec = example("mixed_effects");
    let rows = std::mem::take(&mut peers.rows);
    for i in 0..120 {
        for row in &rows {
            let mut copy = row.clone();
            copy.issuer = format!("{}-{i}", row.issuer);
            peers.rows.push(copy);
        }
    }
    measure_complete(c, "mixed_effects", peers, econ::mixed_effects, |fit| {
        fit.random.effects.len() == 240
    });

    let mut loans: econ::CompetingRisksSpec = example("competing_risks");
    let histories = std::mem::take(&mut loans.sample.histories);
    for i in 0..40 {
        for loan in &histories {
            let mut copy = loan.clone();
            copy.issuer = format!("{}-{i}", loan.issuer);
            loans.sample.histories.push(copy);
        }
    }
    measure(c, "competing_risks", loans, econ::competing_risks);

    measure_complete(
        c,
        "panel_projection",
        example("panel_projection"),
        econ::panel_projection,
        |fit| fit.responses.len() == 2,
    );
    measure_complete(
        c,
        "dynamic_factor",
        example("dynamic_factor"),
        econ::dynamic_factor,
        |fit| fit.filtered.len() == 18,
    );

    let mut exposures: econ::DynamicRegressionSpec = example("dynamic_regression");
    exposures.x = exposures.x.repeat(60);
    exposures.y = exposures.y.repeat(60);
    measure_complete(
        c,
        "dynamic_regression",
        exposures,
        econ::dynamic_regression,
        |fit| fit.predicted.len() == 180,
    );

    let mut posterior: econ::BvarSpec = example("bvar");
    posterior.draws = 256;
    measure_complete(c, "bvar", posterior, econ::bvar, |fit| {
        fit.forecasts.len() == 4
            && fit.forecasts.iter().all(|v| v.is_some_and(f64::is_finite))
            && fit.forecast_unavailable.iter().all(Option::is_none)
    });
}
