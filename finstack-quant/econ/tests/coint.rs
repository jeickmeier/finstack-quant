//! Cointegrating regression checks cover fully modified and canonical estimators and the
//! sample retained by dynamic OLS.
//! Dense R references and independent NumPy draw starts in reference/coint.R.
use finstack_quant_econ::{
    AdfRegression, CointBootstrap, CointData, CointDiagnostic, CointEstimator, CointShift,
    CointegratingSpec, HacKernel, PanelCointMethod, PanelCointSpec, ResidualCointSpec,
    cointegrating_regression, panel_cointegration, residual_cointegration,
};

fn data() -> CointData {
    CointData {
        y: vec![
            3., 8., 8., 10., 10., 19., 18., 12., 21., 28., 19., 22., 30., 30., 33., 35.,
        ],
        x: [
            2., 4., 3., 5., 6., 9., 8., 7., 10., 13., 11., 12., 15., 14., 16., 18.,
        ]
        .map(|x| vec![x])
        .to_vec(),
    }
}

fn other() -> CointData {
    CointData {
        y: vec![
            6., 9., 4., 11., 12., 10., 12., 15., 16., 18., 15., 21., 19., 20., 24., 28.,
        ],
        x: [
            0., 1., 3., 2., 5., 4., 6., 9., 10., 11., 9., 14., 12., 13., 14., 19.,
        ]
        .map(|x| vec![x])
        .to_vec(),
    }
}

fn close(actual: f64, target: f64) {
    assert!(
        (actual - target).abs() <= 2e-8,
        "{actual} differs from {target}"
    );
}

fn compare(actual: &[f64], target: &[f64]) {
    assert_eq!(actual.len(), target.len());
    for (a, b) in actual.iter().zip(target) {
        close(*a, *b)
    }
}

fn estimator(method: CointEstimator) -> CointegratingSpec {
    CointegratingSpec {
        data: data(),
        method,
        regression: AdfRegression::Constant,
        lags: 0,
        leads: 0,
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
    }
}

fn test_spec(test: CointDiagnostic) -> ResidualCointSpec {
    ResidualCointSpec {
        data: data(),
        test,
        regression: AdfRegression::Constant,
        lags: 0,
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
        bootstrap: None,
    }
}

fn panel(method: PanelCointMethod) -> PanelCointSpec {
    PanelCointSpec {
        units: vec![data(), other()],
        method,
        regression: AdfRegression::Constant,
        lags: 0,
        leads: 0,
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
        bootstrap: None,
    }
}

fn bootstrap() -> CointBootstrap {
    CointBootstrap {
        seed: 42,
        replications: 19,
        block_length: 3,
    }
}

#[test]
fn fully_modified_and_canonical_estimates_match_dense_reference() {
    let fm = cointegrating_regression(&estimator(CointEstimator::Fmols)).unwrap();
    assert_eq!(fm.n_obs, 15);
    close(fm.deterministic[0], 0.4907312094991724);
    close(fm.slopes[0], 1.9578743831623346);
    close(fm.variance, 2.513295138541897);
    close(fm.correction[0], 0.479157174970473);
    close(fm.covariance[0][0], 0.008521570316032658);
    let ccr = cointegrating_regression(&estimator(CointEstimator::Ccr)).unwrap();
    close(ccr.deterministic[0], 0.5206485604170634);
    close(ccr.slopes[0], 1.9548389112959754);
    assert!(ccr.correction.is_empty());
}

#[test]
fn dynamic_regression_retains_complete_change_windows() {
    let mut spec = estimator(CointEstimator::Dols);
    spec.lags = 1;
    spec.leads = 1;
    let fit = cointegrating_regression(&spec).unwrap();
    assert_eq!(fit.rows, [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
    close(fit.slopes[0], 1.9804411418569412);
    compare(
        &fit.dynamics,
        &[0.3110971426545805, 0.3114421347438932, -0.1816434558900927],
    );
    spec.leads = usize::MAX;
    assert!(cointegrating_regression(&spec).is_err());
}

#[test]
fn residual_statistics_use_separate_reference_laws() {
    let mut spec = test_spec(CointDiagnostic::EngleGranger);
    let eg = residual_cointegration(&spec).unwrap();
    close(eg.statistics[0], -3.959161714976153);
    close(eg.slopes[0], 2.022475856014047);
    assert!(eg.p_values[0].is_some());
    spec.bootstrap = Some(bootstrap());
    let boot = residual_cointegration(&spec).unwrap();
    close(boot.p_values[0].unwrap(), 0.1);
    let po = residual_cointegration(&test_spec(CointDiagnostic::PhillipsOuliaris)).unwrap();
    compare(
        &po.statistics,
        &[
            -16.716466807112067,
            -4.103119282035079,
            13.68670915605791,
            15.61513493193952,
        ],
    );
    assert_eq!(po.lower_tail, [true, true, false, false]);
    assert_eq!(po.p_values, [None, None, None, None]);
}

#[test]
fn gregory_hansen_reports_each_minimizing_split() {
    for (shift, rows, adf) in [
        (CointShift::Level, [12, 12, 12], -4.256827619204621),
        (CointShift::LevelTrend, [12, 12, 12], -4.127345161967403),
        (CointShift::Regime, [9, 9, 9], -4.2408881934077),
        (CointShift::RegimeTrend, [12, 9, 12], -4.078981742044818),
    ] {
        let fit = residual_cointegration(&test_spec(CointDiagnostic::GregoryHansen {
            shift,
            trim: 0.25,
        }))
        .unwrap();
        assert_eq!(fit.profile.len(), 9);
        assert_eq!(fit.break_rows, rows);
        close(fit.statistics[0], adf);
    }
}

#[test]
fn stable_null_tests_use_fully_modified_score_and_added_trends() {
    let fit = residual_cointegration(&test_spec(CointDiagnostic::Hansen)).unwrap();
    close(fit.statistics[0], 0.09071912615316974);
    assert_eq!(fit.lower_tail, [false]);
    let park = residual_cointegration(&test_spec(CointDiagnostic::Park { degree: 2 })).unwrap();
    close(park.statistics[0], 1.812888405920909);
    assert!(park.p_values[0].is_some());
}

#[test]
fn common_and_heterogeneous_long_run_slopes_differ() {
    let mut spec = panel(PanelCointMethod::Pooled(CointEstimator::Fmols));
    let pooled = panel_cointegration(&spec).unwrap();
    close(pooled.slopes[0], 1.44826705961027);
    close(pooled.fits[1].slopes[0], 1.158790859319641);
    spec.method = PanelCointMethod::MeanGroup(CointEstimator::Fmols);
    let heterogeneous = panel_cointegration(&spec).unwrap();
    close(heterogeneous.slopes[0], 1.558332621240988);
}

#[test]
fn pedroni_group_and_panel_variants_have_distinct_weights() {
    let test = panel_cointegration(&panel(PanelCointMethod::Pedroni)).unwrap();
    compare(
        &test.statistics,
        &[
            26.824791510709094,
            -28.275240882284123,
            -7.487046613074297,
            -7.39680769124204,
            -27.396132589379434,
            -7.25275872952334,
            -7.151168252497294,
        ],
    );
    assert_eq!(test.unit_statistics.len(), 2);
    assert_eq!(test.lower_tail, [false, true, true, true, true, true, true]);
}

#[test]
fn kao_common_slope_bootstrap_draws_same_dates_in_all_units() {
    let mut spec = panel(PanelCointMethod::Kao);
    let fit = panel_cointegration(&spec).unwrap();
    close(fit.statistics[0], -1.462280355683454);
    close(fit.statistics[1], -1.882694685545043);
    close(fit.statistics[4], -2.657412171233211);
    spec.bootstrap = Some(bootstrap());
    let boot = panel_cointegration(&spec).unwrap();
    close(boot.p_values[0].unwrap(), 0.25);
    close(boot.p_values[1].unwrap(), 0.2);
    close(boot.p_values[4].unwrap(), 0.2);
}

#[test]
fn westerlund_adjustment_tests_reproduce_ecm_reference() {
    let result = panel_cointegration(&panel(PanelCointMethod::Westerlund)).unwrap();
    compare(
        &result.statistics,
        &[
            -3.871346354903925,
            -22.103300896305736,
            -6.638762802640221,
            -22.345931671003903,
        ],
    );
}

#[test]
fn rank_zero_fisher_combines_independent_marginal_nulls() {
    let mut spec = panel(PanelCointMethod::FisherJohansen);
    spec.bandwidth = 0;
    assert!(panel_cointegration(&spec).is_err());
    spec.bootstrap = Some(bootstrap());
    let fit = panel_cointegration(&spec).unwrap();
    compare(
        &fit.unit_statistics[0],
        &[12.16100883575535, 12.13381373814398],
    );
    compare(
        &fit.unit_statistics[1],
        &[19.87610894728924, 19.87483195460375],
    );
    compare(&fit.unit_p_values[0], &[0.15, 0.1]);
    compare(&fit.unit_p_values[1], &[0.05, 0.05]);
    compare(&fit.statistics, &[9.785704516879743, 10.596634733096073]);
    close(fit.p_values[0].unwrap(), 0.04419639193829907);
    close(fit.p_values[1].unwrap(), 0.0314915868327402);
}

#[test]
fn invalid_designs_and_unsupported_calibrations_fail() {
    let mut spec = estimator(CointEstimator::Ccr);
    spec.lags = 1;
    assert!(cointegrating_regression(&spec).is_err());
    spec.lags = 0;
    spec.data.x = vec![vec![1.]; 16];
    assert!(cointegrating_regression(&spec).is_err());
    let mut exact = estimator(CointEstimator::Dols);
    exact.data.y = vec![
        2., 4., 3., 5., 6., 9., 8., 7., 10., 13., 11., 12., 15., 14., 16., 18.,
    ];
    assert!(cointegrating_regression(&exact).is_err());
    let mut test = test_spec(CointDiagnostic::Park { degree: 0 });
    assert!(residual_cointegration(&test).is_err());
    test.test = CointDiagnostic::GregoryHansen {
        shift: CointShift::RegimeTrend,
        trim: 0.01,
    };
    assert!(residual_cointegration(&test).is_err());
    let mut p = panel(PanelCointMethod::Kao);
    p.regression = AdfRegression::Trend;
    assert!(panel_cointegration(&p).is_err());
    p.regression = AdfRegression::Constant;
    p.units[0].y.pop();
    assert!(panel_cointegration(&p).is_err());
    p = panel(PanelCointMethod::Westerlund);
    p.bootstrap = Some(CointBootstrap {
        replications: usize::MAX,
        ..bootstrap()
    });
    assert!(panel_cointegration(&p).is_err());
}

#[test]
fn two_regressors_retain_current_by_lagged_covariance_orientation() {
    let mut spec = estimator(CointEstimator::Fmols);
    for (row, second) in spec.data.x.iter_mut().zip(other().x) {
        row.extend(second);
    }
    let fm = cointegrating_regression(&spec).unwrap();
    compare(&fm.slopes, &[2.306585550438234, -0.3007935786519169]);
    compare(&fm.correction, &[0.07282105729540805, 0.5007555817194079]);
    close(fm.one_sided[1][2], 0.3571851851851851);
    close(fm.one_sided[2][1], -0.7850370370370371);
    spec.method = CointEstimator::Ccr;
    let ccr = cointegrating_regression(&spec).unwrap();
    compare(&ccr.slopes, &[2.3127286355470336, -0.308182145174706]);
    let eg = residual_cointegration(&ResidualCointSpec {
        data: spec.data,
        ..test_spec(CointDiagnostic::EngleGranger)
    })
    .unwrap();
    close(eg.statistics[0], -4.10709316779314);
    assert_eq!(eg.p_values, [None]);
}

#[test]
fn panel_lags_and_leads_stay_inside_each_unit() {
    let mut spec = panel(PanelCointMethod::Westerlund);
    spec.lags = 1;
    spec.leads = 1;
    let west = panel_cointegration(&spec).unwrap();
    compare(
        &west.statistics,
        &[
            -3.543259811667148,
            -72.0881752119365,
            -7.316789249898392,
            -73.02605690945313,
        ],
    );
    spec.method = PanelCointMethod::Kao;
    assert!(panel_cointegration(&spec).is_err());
    spec.leads = 0;
    let kao = panel_cointegration(&spec).unwrap();
    close(kao.statistics[2], -0.7413951692010641);
}

#[test]
fn malformed_shift_designs_and_draws_fail_before_search() {
    let mut spec = test_spec(CointDiagnostic::GregoryHansen {
        shift: CointShift::Level,
        trim: 0.25,
    });
    spec.regression = AdfRegression::Trend;
    assert!(residual_cointegration(&spec).is_err());
    spec.regression = AdfRegression::Constant;
    spec.bootstrap = Some(CointBootstrap {
        block_length: 15,
        ..bootstrap()
    });
    assert!(residual_cointegration(&spec).is_err());
    spec.bootstrap = None;
    spec.data.y[7] = f64::NAN;
    assert!(residual_cointegration(&spec).is_err());
    let mut p = panel(PanelCointMethod::FisherJohansen);
    p.bootstrap = Some(bootstrap());
    assert!(panel_cointegration(&p).is_err());
}
