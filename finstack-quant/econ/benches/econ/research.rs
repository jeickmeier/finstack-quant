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
    // One independent control per latent-model milestone, plus two scale cases.
    let mut long: econ::LinearStateSpec = example("linear_state");
    long.y.resize(4096, 0.);
    long.observed.resize(4096, false);
    measure(c, "long_filter", long, econ::linear_states, |fit| {
        assert_eq!(fit.states.periods, 4096);
        assert!((fit.states.filtered_covariance[4095] - 1024.5).abs() < 1e-9);
    });
    let mut wide: econ::StaticFactorSpec = example("static_factor");
    wide.x = [vec![-1.; 64], vec![1.; 64]]
        .into_iter()
        .cycle()
        .take(128)
        .collect();
    wide.names = (0..64).map(|i| format!("x{i}")).collect();
    wide.blocks[0].columns = (0..64).collect();
    measure(c, "wide_factors", wide, econ::static_factors, |fit| {
        assert!((fit.singular_values[0] - 90.50966799187809).abs() < 1e-9);
    });
    measure(
        c,
        "linear_states",
        example("linear_state"),
        econ::linear_states,
        |fit| {
            assert!((fit.states.filtered_mean[0] - 1.0).abs() < 1e-9);
        },
    );
    measure(c, "sarima", example("sarima"), econ::sarima, |fit| {
        assert!((fit.forecast_variance[1] - 2.5).abs() < 1e-9);
    });
    measure(
        c,
        "seasonal_adjustment",
        example("seasonal"),
        econ::seasonal_adjustment,
        |fit| {
            assert!((fit.forecasts[0] - 20.0).abs() < 1e-9);
        },
    );
    measure(
        c,
        "markov_switching",
        example("switching"),
        econ::markov_switching,
        |fit| {
            assert!((fit.next[0] - 0.725).abs() < 1e-9);
        },
    );
    measure(
        c,
        "conditional_variance",
        example("conditional_variance"),
        econ::conditional_variance,
        |fit| {
            assert!((fit.forecasts[1].expect("finite estimate") - 2.2).abs() < 1e-9);
        },
    );
    measure(
        c,
        "simulation_smoother",
        example("simulation_smoother"),
        econ::simulation_smoother,
        |fit| {
            assert!((fit.conditional_covariance[0] - 0.5).abs() < 1e-9);
        },
    );
    measure(
        c,
        "mixed_var",
        example("mixed_var"),
        econ::mixed_var,
        |fit| {
            assert!((fit.monthly[5] - 8.0).abs() < 1e-9);
        },
    );
    measure(
        c,
        "static_factors",
        example("static_factor"),
        econ::static_factors,
        |fit| {
            assert!((fit.singular_values[0] - 3.1622776601683795).abs() < 1e-9);
        },
    );
    measure(
        c,
        "vintage_bridge",
        example("vintage_bridge"),
        econ::vintage_bridge,
        |fit| {
            assert!((fit.value.expect("finite estimate") - 11.885856079404467).abs() < 1e-9);
        },
    );
    // One control per time-series milestone. See reference/2026-12-29-stage9.md.
    measure(
        c,
        "ar_spectrum",
        example("ar_spectrum"),
        econ::ar_spectrum,
        |fit| {
            assert!((fit.variance - 0.375).abs() < 1e-12);
        },
    );
    measure(
        c,
        "ardl_bounds",
        example("ardl_bounds"),
        econ::ardl_bounds,
        |fit| {
            assert!((fit.long_run[0] - 1.1209689517368582).abs() < 1e-9);
        },
    );
    measure(
        c,
        "var_analysis",
        example("var_analysis"),
        econ::var_analysis,
        |fit| {
            assert!((fit.corrected_covariance[0] - 0.5).abs() < 1e-12);
        },
    );
    measure(
        c,
        "separate",
        example("separation"),
        econ::separate,
        |fit| {
            assert!((fit.impact[0][0] - 1.0).abs() < 1e-9);
        },
    );
    measure(
        c,
        "panel_var",
        // The dense R control uses instruments at lags 2 and 3. The
        // documentation example now uses only lag 2.
        serde_json::from_str(include_str!("../../tests/data/panel_var_study.json"))
            .expect("panel VAR study from reference/panel_var.R"),
        econ::panel_var,
        |fit| {
            assert!((fit.covariance[0][0] - 12.315977336987542).abs() < 1e-8);
        },
    );
    measure(
        c,
        "forecast_accuracy",
        example("accuracy"),
        econ::forecast_accuracy,
        |fit| {
            assert_eq!(fit.evaluation.matched, 1);
        },
    );
    measure(
        c,
        "bubble_scan",
        example("bubble"),
        econ::bubble_scan,
        |fit| {
            assert!((fit.gsadf - 26.90552294084268).abs() < 1e-8);
        },
    );
    measure(c, "svec", example("svec"), econ::svec, |fit| {
        assert!((fit.long_run[0][0] - 0.9300241688482257).abs() < 1e-8);
    });
    measure(c, "shocks", example("shock"), econ::shocks, |fit| {
        assert!((fit.fevd[4] - 0.9920634920634921).abs() < 1e-10);
    });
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
        assert!((fit.model.coefficients[0] - 2.6363636363636362).abs() < 1e-9);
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
            // NumPy OLS on each 50-session estimation window, three-session CAR.
            assert!((fit.mean_car.unwrap() + 0.0013146061896885978).abs() < 1e-12);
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
        // Balanced REML, 240 two-observation groups with means 2 or 6.
        assert!((fit.random.issuer_variance - 3.01673640167364).abs() < 1e-6);
        assert!((fit.random.residual_variance - 2.).abs() < 1e-6);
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
        // Intercept-only multinomial log likelihood at counts 200, 80, 80.
        assert!((fit.log_likelihood + 358.20971646462766).abs() < 1e-9);
    });

    measure(
        c,
        "panel_projection",
        example("panel_projection"),
        econ::panel_projection,
        |fit| {
            assert_eq!(fit.responses.len(), 2);
            // Explicit issuer dummy regressions in tests/reference/projection.R.
            assert!((fit.responses[0].effect.unwrap() + 0.3683322537672783).abs() < 1e-10);
            assert!((fit.responses[1].effect.unwrap() + 0.04435630973847929).abs() < 1e-10);
        },
    );

    measure(
        c,
        "dynamic_factor",
        example("dynamic_factor"),
        econ::dynamic_factor,
        |fit| {
            assert_eq!(fit.filtered.len(), 18);
            // Dense Gaussian conditioning in tests/reference/factors.R.
            assert!((fit.log_likelihood + 78.69745291593458).abs() < 1e-8);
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
            // Scalar random walk with a missing third measurement each cycle.
            assert!((fit.variance[179] - 7.315911776868223).abs() < 1e-10);
            assert!((fit.predicted[179] - 5.653748194867945).abs() < 1e-10);
            assert!(fit.variance.iter().all(|&v| v.is_finite() && v > 0.));
        },
    );

    let mut posterior: econ::BvarSpec = example("bvar");
    posterior.draws = 256;
    measure(c, "bvar", posterior, econ::bvar, |fit| {
        // tests/reference/bayesian.R, Student posterior means with five
        // simulation standard errors for 256 independent trajectories.
        assert!((fit.forecasts[0].unwrap() - 6.2518736341578975).abs() < 0.542);
        assert!((fit.forecasts[1].unwrap() - 18.268731167148996).abs() < 2.984);
        assert!((fit.log_score.unwrap() + 10.92411022911082).abs() < 1e-9);
        assert_eq!(fit.forecasts.len(), 4);
        assert!(fit.forecasts.iter().all(|v| v.is_some_and(f64::is_finite)));
        assert!(fit.forecast_unavailable.iter().all(Option::is_none));
    });
}
