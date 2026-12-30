//! Panel ARDL tests compare mean-group dispersion with individual regressions and check the
//! pooled profile optimum.
//! See golden/panel_ardl.md and golden/panel_ardl.R for independent references.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    ArdlOrder, PanelArdlMethod, PanelArdlRow, PanelArdlSpec, PanelArdlTrend, panel_ardl,
};

fn data(method: PanelArdlMethod) -> PanelArdlSpec {
    data_with_driver(method, [1., 4., 2., 3., 7., 6., 5., 10., 9., 8.])
}

fn data_with_driver(method: PanelArdlMethod, x: [f64; 10]) -> PanelArdlSpec {
    let outcomes = [
        [1., 2., 5., 2., 3., 6., 7., 7., 11., 10.],
        [2., 6., 5., 4., 8., 12., 11., 14., 18., 17.],
        [2., 1., 0., 2., 4., 4., 6., 7., 6., 4.],
    ];
    let mut rows = Vec::new();
    for (entity, ys) in (1..).zip(outcomes) {
        for (period, (y, value)) in (1..).zip(ys.into_iter().zip(x)) {
            rows.push(PanelArdlRow {
                entity,
                period,
                y,
                x: vec![value],
            });
        }
    }
    PanelArdlSpec {
        names: vec!["x".into()],
        rows,
        order: ArdlOrder { p: 1, q: 1 },
        method,
        trend: PanelArdlTrend::Constant,
        max_iter: 200,
        tolerance: 1e-8,
    }
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "got {actual}, expected {expected} within {tolerance}"
    );
}

#[test]
fn mean_group_matches_unit_regressions_and_dispersion() {
    let fit = panel_ardl(&data(PanelArdlMethod::Mg)).unwrap();
    assert!(fit.converged && fit.hausman.is_none() && fit.warnings.is_empty());
    assert_eq!(fit.iterations, 0);
    assert_eq!(fit.short_run_names, ["d(x)[0]"]);
    assert_eq!(fit.units.len(), 3);
    assert_eq!(fit.units[0].rows, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    close(
        fit.units[0].long_run.as_ref().unwrap()[0],
        1.1209689517368582,
        1e-10,
    );
    close(fit.units[0].residuals[0], 0.5179103765462969, 1e-10);
    close(fit.units[1].adjustment, -0.8408151361391742, 1e-10);
    close(fit.units[2].intercept.unwrap(), -0.3614509551405902, 1e-10);
    close(fit.adjustment, -0.8183387990914414, 1e-10);
    close(fit.short_run[0], 0.5074186319266144, 1e-10);
    close(fit.long_run.unwrap()[0], 1.2798997775502625, 1e-10);
    close(fit.covariance.unwrap()[0][0], 0.1429704917438444, 1e-10);
    close(fit.std_errors.unwrap()[0], 0.3781143897603533, 1e-10);
    close(fit.log_likelihood, -33.62866779757363, 1e-10);
}

#[test]
fn pooled_profile_matches_brent_search_and_hausman_tail() {
    let fit = panel_ardl(&data(PanelArdlMethod::Pmg)).unwrap();
    assert!(fit.converged && fit.iterations > 0);
    close(fit.long_run.unwrap()[0], 1.939814299567224, 2e-7);
    close(fit.log_likelihood, -40.04371910185414, 1e-10);
    close(fit.covariance.unwrap()[0][0], 0.0146554917987765, 2e-7);
    close(fit.std_errors.unwrap()[0], 0.121059868655044, 2e-7);
    close(fit.adjustment, -0.4067648294730362, 2e-7);
    close(fit.short_run[0], 0.383494983052292, 2e-7);
    assert_eq!(fit.units.len(), 3);
    for (unit, expected) in fit.units.iter().zip([
        -0.4428732837811228,
        -0.8588174468240022,
        0.08139624218601656,
    ]) {
        close(unit.adjustment, expected, 2e-7);
        close(unit.long_run.as_ref().unwrap()[0], 1.939814299567224, 2e-7);
    }
    assert!(
        fit.warnings
            .iter()
            .any(|x| x.contains("Entity 3") && x.contains("unstable"))
    );
    let test = fit.hausman.unwrap();
    assert_eq!(test.df, 1);
    close(test.mean_group[0], 1.2798997775502625, 1e-10);
    close(test.statistic, 3.39389141219116, 2e-6);
    close(test.p_value, 0.06543833781625023, 2e-7);
}

#[test]
fn pmg_step_tolerance_respects_driver_units() {
    let spec = data_with_driver(
        PanelArdlMethod::Pmg,
        [1e10, 4e10, 2e10, 3e10, 7e10, 6e10, 5e10, 1e11, 9e10, 8e10],
    );
    let fit = panel_ardl(&spec).unwrap();
    assert!(fit.converged && fit.iterations > 0);
    close(fit.long_run.unwrap()[0], 1.939814299567224e-10, 2e-17);
    close(fit.log_likelihood, -40.04371910185414, 1e-10);
}

#[test]
fn dynamic_fixed_effects_matches_explicit_indicators_and_cluster_delta() {
    let fit = panel_ardl(&data(PanelArdlMethod::Dfe)).unwrap();
    assert!(fit.converged && fit.hausman.is_none());
    assert!(fit.warnings.iter().any(|w| w.contains("positive definite")));
    close(fit.long_run.unwrap()[0], 1.3422395727361316, 1e-10);
    close(fit.covariance.unwrap()[0][0], 0.2186229249674656, 1e-10);
    close(fit.log_likelihood, -49.1772232099841, 1e-10);
    close(fit.units[0].intercept.unwrap(), -0.6226270769486331, 1e-10);
    assert_eq!(fit.units.len(), 3);
    for unit in fit.units {
        close(unit.adjustment, -0.6048401496541413, 1e-10);
        close(unit.short_run[0], 0.4371588895977975, 1e-10);
        close(unit.variance, 2.2364285774249635, 1e-10);
        close(unit.long_run.unwrap()[0], 1.3422395727361316, 1e-10);
    }
}

#[test]
fn two_lags_and_current_drivers_match_direct_level_regressions() {
    let mut spec = data(PanelArdlMethod::Mg);
    spec.order = ArdlOrder { p: 2, q: 0 };
    spec.trend = PanelArdlTrend::Linear;
    spec.names.push("z".into());
    for (row, z) in spec
        .rows
        .iter_mut()
        .zip([2., 1., 3., 3., 5., 2., 1., 1., 0., 2.].into_iter().cycle())
    {
        row.x.push(z);
    }
    let fit = panel_ardl(&spec).unwrap();
    assert_eq!(fit.short_run_names, ["dy[1]", "trend"]);
    close(fit.units[0].short_run[0], -0.8340127173899188, 1e-10);
    close(fit.units[0].short_run[1], 1.7224969806464048, 1e-10);
    let slopes = fit.long_run.unwrap();
    close(slopes[0], -0.08663845209287478, 1e-10);
    close(slopes[1], -0.5837040272915932, 1e-10);
}

#[test]
fn unbalanced_shuffled_sample_keeps_calendar_windows_and_original_indices() {
    let mut spec = data(PanelArdlMethod::Mg);
    spec.rows.remove(4);
    spec.rows.swap(1, 9);
    let fit = panel_ardl(&spec).unwrap();
    assert_eq!(fit.units[0].entity, 1);
    assert_eq!(fit.units[0].rows, [9, 2, 3, 5, 6, 7, 8]);
    assert_eq!(fit.units[1].rows, [10, 11, 12, 13, 14, 15, 16, 17, 18]);
    close(fit.units[0].adjustment, -1.10277126200061, 1e-10);
}

#[test]
fn weak_adjustment_removes_ratios_and_nonconvergence_removes_inference() {
    let mut spec = data(PanelArdlMethod::Mg);
    spec.trend = PanelArdlTrend::None;
    spec.order.q = 0;
    spec.rows.retain(|r| r.entity != 1);
    for (period, (y, x)) in (1..).zip([(0., 1.), (2., 1.), (4., 1.), (3., 4.), (3., 2.), (3., 3.)])
    {
        spec.rows.push(PanelArdlRow {
            entity: 1,
            period,
            y,
            x: vec![x],
        });
    }
    let fit = panel_ardl(&spec).unwrap();
    assert!(fit.units[0].weak_adjustment);
    assert!(fit.units[0].long_run.is_none() && fit.units[0].intercept.is_none());
    assert!(fit.long_run.is_none() && fit.covariance.is_none());
    assert!(fit.warnings.iter().any(|w| w.contains("near-zero")));
    let mut spec = data(PanelArdlMethod::Pmg);
    spec.max_iter = 1;
    let fit = panel_ardl(&spec).unwrap();
    assert!(!fit.converged);
    assert!(fit.covariance.is_none() && fit.hausman.is_none());
    assert!(fit.warnings.iter().any(|w| w.contains("did not converge")));
}

#[test]
fn rejects_missing_support_bad_dimensions_and_invalid_controls() {
    let invalid =
        |spec: PanelArdlSpec| assert!(matches!(panel_ardl(&spec), Err(Error::Validation(_))));
    for (p, q) in [(0, 1), (1, usize::MAX), (9, 1)] {
        let mut spec = data(PanelArdlMethod::Mg);
        spec.order = ArdlOrder { p, q };
        invalid(spec);
    }
    let mut spec = data(PanelArdlMethod::Mg);
    spec.rows.push(spec.rows[0].clone());
    invalid(spec);
    let mut spec = data(PanelArdlMethod::Mg);
    spec.rows[0].x.clear();
    invalid(spec);
    let mut spec = data(PanelArdlMethod::Pmg);
    spec.tolerance = f64::NAN;
    invalid(spec);
    let mut spec = data(PanelArdlMethod::Dfe);
    spec.rows[3].y = f64::INFINITY;
    invalid(spec);
    let mut spec = data(PanelArdlMethod::Mg);
    for row in &mut spec.rows {
        row.x[0] = 1.;
    }
    invalid(spec);
}

#[test]
fn multivariate_profile_matches_bfgs_and_full_nuisance_information() {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        spec: PanelArdlSpec,
        long_run: [f64; 2],
        covariance: [[f64; 2]; 2],
        short_run: [f64; 5],
        log_likelihood: f64,
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "golden/panel_ardl.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 1);
    let case = &suite.cases[0];
    let fit = panel_ardl(&case.spec).unwrap();
    assert!(fit.converged);
    assert_eq!(fit.units.len(), 6);
    assert_eq!(fit.units[0].rows.len(), 38);
    assert_eq!(fit.names, ["x", "z"]);
    assert_eq!(
        fit.short_run_names,
        ["dy[1]", "d(x)[0]", "d(z)[0]", "d(x)[1]", "d(z)[1]"]
    );
    close(fit.log_likelihood, case.log_likelihood, 1e-9);
    for (actual, expected) in fit.short_run.iter().zip(case.short_run) {
        close(*actual, expected, 2e-7);
    }
    let slopes = fit.long_run.unwrap();
    let covariance = fit.covariance.unwrap();
    assert_eq!(slopes.len(), 2);
    assert_eq!(covariance.len(), 2);
    for (i, expected) in case.long_run.iter().enumerate() {
        close(slopes[i], *expected, 2e-7);
        assert_eq!(covariance[i].len(), 2);
        for (j, entry) in case.covariance[i].iter().enumerate() {
            close(covariance[i][j], *entry, 2e-7);
        }
    }
}
