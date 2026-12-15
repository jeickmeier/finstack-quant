//! One checked workload per investment research stage. Match cases and
//! scale factors in the Node Econ benchmark. Setup and checks are untimed.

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

fn measure<S, F>(
    c: &mut Criterion,
    name: &str,
    spec: S,
    estimate: fn(&S) -> Result<F>,
    check: impl Fn(&F),
) {
    let run = || estimate(black_box(&spec)).expect("valid research benchmark");
    c.bench_function(&format!("research/{name}"), |b| {
        check(&run());
        b.iter(run);
    });
}

pub(super) fn stages(c: &mut Criterion) {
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
    measure(c, "penalized", path, econ::penalized, |fit| {
        assert_eq!(fit.splits.refit.len(), 240);
        assert_eq!(fit.selected, 1);
        assert!((fit.model.coefficients[0] - 29. / 11.).abs() < 1e-9);
    });

    #[derive(serde::Deserialize)]
    struct Investment {
        announcements: econ::EventStudySpec,
    }
    let study: Investment = serde_json::from_str(include_str!("../../examples/investment.json"))
        .expect("Juniper announcements");
    measure(
        c,
        "event_study",
        study.announcements,
        econ::event_study,
        |fit| {
            assert_eq!(fit.matched, 6);
            assert!(fit.mean_car.is_some_and(f64::is_finite));
        },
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
    measure(c, "mixed_effects", peers, econ::mixed_effects, |fit| {
        assert_eq!(fit.random.effects.len(), 240);
        assert!(fit.random.issuer_variance > 0.);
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
    measure(c, "competing_risks", loans, econ::competing_risks, |fit| {
        assert_eq!(fit.counts, [200, 80, 80]);
        assert!(fit.log_likelihood.is_finite());
    });

    measure(
        c,
        "panel_projection",
        example("panel_projection"),
        econ::panel_projection,
        |fit| {
            assert_eq!(fit.responses.len(), 2);
            assert!(
                fit.responses
                    .iter()
                    .all(|r| r.effect.is_some_and(f64::is_finite))
            );
        },
    );

    measure(
        c,
        "dynamic_factor",
        example("dynamic_factor"),
        econ::dynamic_factor,
        |fit| {
            assert_eq!(fit.filtered.len(), 18);
            assert!(fit.log_likelihood.is_finite());
        },
    );

    let mut exposures: econ::DynamicRegressionSpec = example("dynamic_regression");
    exposures.x = exposures.x.repeat(60);
    exposures.y = exposures.y.repeat(60);
    measure(
        c,
        "dynamic_regression",
        exposures,
        econ::dynamic_regression,
        |fit| {
            assert_eq!(fit.predicted.len(), 180);
            assert!(fit.variance.iter().all(|&v| v.is_finite() && v > 0.));
        },
    );

    let mut posterior: econ::BvarSpec = example("bvar");
    posterior.draws = 256;
    measure(c, "bvar", posterior, econ::bvar, |fit| {
        assert_eq!(fit.forecasts.len(), 4);
        assert!(fit.forecasts.iter().all(|v| v.is_some_and(f64::is_finite)));
        assert!(fit.forecast_unavailable.iter().all(Option::is_none));
    });
}
