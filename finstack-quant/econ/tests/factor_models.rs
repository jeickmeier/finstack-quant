//! Factor estimation checks cover original measurement units, standardization and tied
//! principal subspaces.
//! Independent dense R conditioning and principal component controls in reference/factor_models.R.
use finstack_quant_econ::{FactorBlock, FactorRank, StaticFactorSpec, static_factors};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-8, "actual {a}, reference {b}");
}
fn fixed(columns: Vec<usize>, rank: usize) -> FactorBlock {
    FactorBlock {
        columns,
        cap: rank,
        method: FactorRank::Fixed { rank },
    }
}
fn simple() -> StaticFactorSpec {
    StaticFactorSpec {
        x: vec![vec![-1., -2.], vec![0., 0.], vec![1., 2.]],
        names: vec!["a".into(), "b".into()],
        standardize: false,
        blocks: vec![fixed(vec![0, 1], 1)],
        forecast: None,
    }
}
#[test]
fn centered_rank_one_and_standardized_panel_preserve_units() {
    let mut spec = simple();
    let fit = static_factors(&spec).unwrap();
    close(fit.singular_values[0], 3.1622776601683795);
    close(fit.scores[0][0], -2.23606797749979);
    close(fit.common[2][1], 2.);
    close(fit.residuals[0][0], 0.);
    spec.standardize = true;
    let scaled = static_factors(&spec).unwrap();
    close(scaled.singular_values[0], 2.);
    close(scaled.scales[1], 2.);
    close(scaled.common[0][1], -2.);
    spec.blocks = vec![fixed(vec![0, 1], 2)];
    assert!(static_factors(&spec).is_err());
}

#[test]
fn tied_subspaces_require_complete_selection_and_distinct_blocks() {
    let mut s = simple();
    s.x = vec![vec![-1., 0.], vec![1., 0.], vec![0., -1.], vec![0., 1.]];
    assert!(static_factors(&s).is_err());
    s.blocks = vec![fixed(vec![0, 1], 2)];
    let fit = static_factors(&s).unwrap();
    close(fit.common[3][1], 1.);
    close(fit.common[2][0], 0.);
    s.blocks = vec![fixed(vec![1], 1), fixed(vec![0], 1)];
    let split = static_factors(&s).unwrap();
    close(split.loadings[0][1], 1.);
    close(split.loadings[1][1], 0.);
    s.blocks.pop();
    assert!(static_factors(&s).is_err());
    s.blocks.push(fixed(vec![1], 1));
    assert!(static_factors(&s).is_err());
}

use finstack_quant_econ::{
    DynamicFactorSpec, FactorAggregation, FactorForecast, FactorMethod, FactorRelease,
    FactorResampling, FactorSeries, FactorSystemSpec, factor_system,
};

#[test]
fn rank_criteria_detect_the_separated_first_axis() {
    let x = vec![
        vec![20., 0., 0., 0., 0., 0., 0.],
        vec![-20., 0., 0., 0., 0., 0., 0.],
        vec![0., 5., 0., 0., 0., 0., 0.],
        vec![0., -5., 0., 0., 0., 0., 0.],
        vec![0., 0., 4.9, 0., 0., 0., 0.],
        vec![0., 0., -4.9, 0., 0., 0., 0.],
        vec![0., 0., 0., 4.8, 0., 0., 0.],
        vec![0., 0., 0., -4.8, 0., 0., 0.],
        vec![0., 0., 0., 0., 4.7, 0., 0.],
        vec![0., 0., 0., 0., -4.7, 0., 0.],
        vec![0., 0., 0., 0., 0., 4.6, 0.],
        vec![0., 0., 0., 0., 0., -4.6, 0.],
        vec![0., 0., 0., 0., 0., 0., 4.5],
        vec![0., 0., 0., 0., 0., 0., -4.5],
    ];
    let mut s = StaticFactorSpec {
        x,
        names: ["a", "b", "c", "d", "e", "f", "g"]
            .map(String::from)
            .to_vec(),
        standardize: false,
        blocks: vec![fixed(vec![0, 1, 2, 3, 4, 5, 6], 2)],
        forecast: None,
    };
    for method in [
        FactorRank::BaiNg1,
        FactorRank::BaiNg2,
        FactorRank::BaiNg3,
        FactorRank::EigenRatio,
        FactorRank::GrowthRatio,
        FactorRank::Onatski,
    ] {
        s.blocks[0].method = method;
        let fit = static_factors(&s).unwrap();
        assert_eq!(fit.block_ranks, [1]);
        close(fit.singular_values[0], 28.284271247461902);
    }
    s.blocks[0].cap = 3;
    assert!(static_factors(&s).is_err());
}

#[test]
fn score_var_projects_recursive_impulses_and_predictive_bands() {
    let mut spec = simple();
    spec.x = vec![
        vec![-1., 1.],
        vec![2., 3.],
        vec![0., 2.],
        vec![1., 4.],
        vec![2., 2.],
        vec![-1., 0.],
    ];
    let options = FactorForecast {
        lags: 1,
        horizon: 2,
        level: 0.9,
        bootstrap: None,
    };
    spec.forecast = Some(options);
    let analytic = static_factors(&spec).unwrap().prediction.unwrap();
    close(analytic.mean[0][0], 2.0530014101742675);
    close(analytic.mean[1][1], 1.460734666561252);
    close(analytic.lower[0][0], 0.3031819032424705);
    close(analytic.upper[1][1], 3.519508891905071);
    close(analytic.responses[0][1][0], 0.9802929601975514);
    close(analytic.responses[1][0][0], -0.5987302867044729);
    close(analytic.responses[2][1][0], 0.3927543597792387);
    spec.forecast = Some(FactorForecast {
        bootstrap: Some(FactorResampling {
            draws: 16,
            seed: 42,
            block_length: 1,
        }),
        ..options
    });
    let bootstrap = static_factors(&spec).unwrap().prediction.unwrap();
    close(bootstrap.lower[0][0], 1.479926966300019);
    close(bootstrap.lower[1][1], -0.9009514477248324);
    close(bootstrap.upper[0][1], 5.025317345832034);
    close(bootstrap.upper[1][0], 1.755479372215767);
    spec.forecast = Some(FactorForecast {
        horizon: usize::MAX,
        ..options
    });
    assert!(static_factors(&spec).is_err());
}

fn add_channel(model: &mut DynamicFactorSpec, name: &str, amounts: &[f64]) {
    model.series.push(FactorSeries {
        name: name.into(),
        aggregation: FactorAggregation::Monthly,
    });
    for (month, &value) in (0..).zip(amounts) {
        model.releases.push(FactorRelease {
            id: format!("{name}{month}"),
            name: name.into(),
            month,
            available: month,
            value,
        });
    }
}

fn system() -> FactorSystemSpec {
    let mut model = DynamicFactorSpec {
        series: vec![],
        releases: vec![],
        first_month: 0,
        last_month: 6,
        cutoff: 5,
        factors: 1,
        max_iterations: 150,
        tolerance: 0.0001,
    };
    add_channel(&mut model, "a", &[-1., 2., 0., 1., 2., -1.]);
    add_channel(&mut model, "b", &[1., 3., 2., 4., 2., 0.]);
    FactorSystemSpec {
        model,
        method: FactorMethod::TwoStep,
        transition_lags: None,
        allowed: vec![vec![true], vec![true]],
        autoregressive: vec![false, false],
        horizon: 2,
        level: 0.9,
        rotation: None,
    }
}

#[test]
fn two_step_smoother_and_vintage_forecasts_match_joint_gaussian_conditioning() {
    let mut spec = system();
    spec.model.releases.push(FactorRelease {
        id: "late".into(),
        name: "a".into(),
        month: 5,
        available: 6,
        value: 100.,
    });
    let f = factor_system(&spec).unwrap();
    assert_eq!(f.iterations, 0);
    assert_eq!(f.source_ids[5][0].as_deref(), Some("a5"));
    assert_eq!(f.source_ids[6][0], None);
    close(f.log_likelihood, -18.224068615972875);
    close(f.persistence[0], -0.4861351402637485);
    close(f.loadings[1][0], 1.0666792252893897);
    close(f.noise[1], 0.2348459612836602);
    close(f.smoothed[0][0], -1.1052198680030227);
    close(f.smoothed[6][0], 0.7456361216398792);
    close(f.nowcasts[5][0].unwrap(), -1.);
    close(f.variance[5][0].unwrap(), 0.);
    close(f.nowcasts[6][0].unwrap(), 1.2752157333165628);
    close(f.variance[6][1].unwrap(), 1.3978559386629485);
    close(f.forecasts[1][1].unwrap(), 2.187964055177087);
}

#[test]
fn observed_likelihood_em_uses_exact_cross_moments() {
    let mut spec = system();
    spec.method = FactorMethod::Em;
    let f = factor_system(&spec).unwrap();
    assert_eq!(f.iterations, 46);
    close(f.log_likelihood, -16.63423883167012);
    close(f.persistence[0], -0.6544228436364102);
    close(f.loadings[0][0], 1.0225551334288416);
    close(f.noise[1], 0.7961305111589974);
    close(f.smoothed[3][0], 0.4979503059774488);
    close(f.forecasts[0][0].unwrap(), -0.14638500770837704);
    spec.model.max_iterations = 1;
    assert!(factor_system(&spec).is_err());
}

fn mixed() -> FactorSystemSpec {
    let mut model = DynamicFactorSpec {
        series: vec![],
        releases: vec![],
        first_month: 0,
        last_month: 11,
        cutoff: 11,
        factors: 2,
        max_iterations: 150,
        tolerance: 0.0001,
    };
    add_channel(
        &mut model,
        "a",
        &[-1., 2., 0., 1., 2., -1., 0., 2., 1., 3., -2.],
    );
    add_channel(
        &mut model,
        "b",
        &[1., 3., 2., 4., 2., 0., 1., 0., 2., 4., 3., 1.],
    );
    add_channel(
        &mut model,
        "c",
        &[1., 5., -1., 3., 0., 5., 2., 0., 2., 4., 1., 3.],
    );
    add_channel(
        &mut model,
        "d",
        &[1., 2., -2., 5., 1., 4., 3., -1., 0., 3., 2., 2.],
    );
    model.series.push(FactorSeries {
        name: "q".into(),
        aggregation: FactorAggregation::Sum,
    });
    for (month, value) in [(2, 2.), (5, 5.), (8, 0.), (11, 3.)] {
        model.releases.push(FactorRelease {
            id: format!("q{month}"),
            name: "q".into(),
            month,
            available: month,
            value,
        });
    }
    FactorSystemSpec {
        model,
        method: FactorMethod::TwoStep,
        transition_lags: None,
        allowed: vec![
            vec![true, false],
            vec![true, false],
            vec![false, true],
            vec![false, true],
            vec![true, false],
        ],
        autoregressive: vec![true, false, false, false, false],
        horizon: 3,
        level: 0.9,
        rotation: Some(vec![vec![0., 1.], vec![-1., 0.]]),
    }
}

#[test]
fn mixed_frequency_aggregates_shocks_and_recovers_ragged_ar_errors() {
    let f = factor_system(&mixed()).unwrap();
    close(f.log_likelihood, -93.45863945222794);
    close(f.persistence[0], -0.0710238394947892);
    close(f.idiosyncratic_ar[0].unwrap(), 0.002479161882555389);
    close(f.idiosyncratic_variance[0].unwrap(), 0.45202371230629984);
    assert!(f.idiosyncratic_ar[1].is_none());
    close(f.loadings[2][0], 0.);
    close(f.loadings[4][0], 1.609355055516996);
    close(f.smoothed[11][0], -0.6919761464396691);
    close(f.nowcasts[11][0].unwrap(), -0.1271044952157327);
    close(f.variance[11][0].unwrap(), 1.178353753123487);
    assert!(f.nowcasts[10][4].is_none());
    assert!(f.forecasts[0][4].is_none());
    close(f.forecasts[2][4].unwrap(), 2.573876033321846);
    close(f.latent_responses[0][1][0], -1.);
    close(f.responses[0][2][0], -1.519630753379302);
    close(f.responses[1][4][1], 1.4950524803638299);
    close(f.responses[3][4][1], -0.1067609536859764);
}

#[test]
fn unsupported_factor_blocks_and_ambiguous_vintages_fail() {
    let mut s = system();
    s.rotation = Some(vec![vec![2.]]);
    assert!(factor_system(&s).is_err());
    s.rotation = None;
    s.allowed[0][0] = false;
    assert!(factor_system(&s).is_err());
    s = system();
    s.model.releases.push(FactorRelease {
        id: "duplicate".into(),
        name: "b".into(),
        month: 1,
        available: 1,
        value: 0.,
    });
    assert!(factor_system(&s).is_err());
    s = system();
    s.horizon = usize::MAX;
    assert!(factor_system(&s).is_err());
    s = mixed();
    s.model.releases[0].value = f64::NAN;
    assert!(factor_system(&s).is_err());
}

#[test]
fn restricted_em_updates_cross_moments_for_the_latent_error() {
    let mut s = mixed();
    s.method = FactorMethod::Em;
    s.model.tolerance = 0.05;
    let f = factor_system(&s).unwrap();
    assert_eq!(f.iterations, 1);
    close(f.log_likelihood, -90.61277652708935);
    close(f.idiosyncratic_ar[0].unwrap(), -0.07784204605773475);
    close(f.idiosyncratic_variance[0].unwrap(), 0.5797978585701461);
    close(f.noise[0], 0.5747594235152388);
    close(f.loadings[4][0], 1.4161300606254252);
    close(f.loadings[4][1], 0.);
    close(f.smoothed[11][0], -0.6448737898460638);
}

#[test]
fn full_var_uses_factor_major_measurements_and_lag_major_dynamics() {
    let mut s = mixed();
    s.transition_lags = Some(2);
    let f = factor_system(&s).unwrap();
    assert!(f.stable);
    close(f.spectral_radius, 0.885379647398224);
    close(f.log_likelihood, -84.51508695686516);
    close(f.transition[0][0][1], -0.7856344607388208);
    close(f.transition[1][1][0], 0.6232909673880165);
    close(f.innovation_covariance[1][0], -0.1382162038608728);
    close(f.factor_forecasts[1][1], -0.9255766988306192);
    close(f.factor_forecast_covariance[2][0][1], 0.1965783753898421);
    close(f.forecasts[2][4].unwrap(), 3.424655927470404);
    close(f.latent_responses[0][1][0], -0.9904020804654489);
    close(f.latent_responses[2][1][1], 0.7040070039983081);
    close(f.responses[3][4][1], -0.4719200844137617);
}

#[test]
fn full_var_em_jointly_estimates_cross_lags_and_innovation_covariance() {
    let mut s = mixed();
    s.transition_lags = Some(2);
    s.method = FactorMethod::Em;
    s.model.tolerance = 0.001;
    let f = factor_system(&s).unwrap();
    assert_eq!(f.iterations, 22);
    close(f.log_likelihood, -71.25807797188952);
    close(f.spectral_radius, 0.9330468212928718);
    close(f.transition[0][0][1], -0.7827223252226148);
    close(f.transition[1][1][0], 0.8296475473162258);
    close(f.innovation_covariance[0][0], 0.1321294950659592);
    close(f.innovation_covariance[0][1], 0.200204898927931);
    close(f.innovation_covariance[1][1], 1.514421909328139);
    close(f.factor_forecasts[0][1], 1.0148387164741);
    close(f.factor_forecast_covariance[2][0][1], 0.7409082879052084);
    close(f.forecasts[2][4].unwrap(), 1.6185052811492324);
    close(f.latent_responses[2][0][1], -0.2323470988499782);
    close(f.responses[2][4][0], 0.7809284682708321);
}

#[test]
fn unrestricted_factor_dynamics_require_estimable_positive_lags() {
    let mut s = system();
    for p in [0, 4, usize::MAX] {
        s.transition_lags = Some(p);
        assert!(factor_system(&s).is_err());
    }
    s.transition_lags = Some(1);
    let fit = factor_system(&s).unwrap();
    close(fit.spectral_radius, 0.4861351402637485);
    close(fit.factor_forecasts[0][0], -0.3624799205791202);
    close(fit.factor_forecasts[1][0], 0.176214227033523);
    close(fit.innovation_covariance[0][0], 1.);
}

#[test]
fn unstable_transition_keeps_finite_horizon_projections_and_flags_radius() {
    let mut s = system();
    s.model.series.clear();
    s.model.releases.clear();
    s.model.last_month = 7;
    s.model.cutoff = 7;
    add_channel(&mut s.model, "a", &[1., 2., 3., 5., 8., 13., 21., 34.]);
    add_channel(&mut s.model, "b", &[0., 1., 3., 4., 9., 11., 23., 33.]);
    s.transition_lags = Some(1);
    let fit = factor_system(&s).unwrap();
    assert!(!fit.stable);
    close(fit.spectral_radius, 1.17975779701429);
    close(fit.factor_forecasts[0][0], 4.47341204983004);
    close(fit.factor_forecast_covariance[1][0][0], 2.401372435845389);
}
