//! Instrumental variables tests cover fixed k-class limits and estimated choices of the k
//! parameter.
//! Offline R and orthogonal-contrast references in reference/instruments.md.
use finstack_quant_econ::{
    AndersonRubinSetSpec, Covariance, IvSpec, KClassMethod, KClassSpec, PanelIndex, TestLaw,
    anderson_rubin_set, k_class,
};

fn close(actual: f64, target: f64) {
    assert!((actual - target).abs() <= 2e-10, "{actual} vs {target}");
}

fn joint(method: KClassMethod) -> KClassSpec {
    KClassSpec {
        y: vec![
            -21., 5., 8., -5., 7., 0., 22., -10., -3., -11., 2., -10., 5., 0., -12., 2.,
        ],
        controls: vec![],
        treatments: vec![
            -8., 2., -3., -2., -3., -6., -2., 6., 3., 4., 2., 7., 9., 0., -7., 4., -8., -6., -5.,
            0., 2., 0., -4., 0., 0., 4., 3., 6., -6., 3., -2., 3.,
        ],
        instruments: vec![
            -3., -4., 3., 4., -4., -5., -1., -5., -5., -1., 1., 3., -1., 2., 5., 1., 0., 4., 4.,
            5., -2., -2., -4., 3., -5., -1., -3., 1., -5., 3., 4., 0., 0., -3., 1., -3., -5., 3.,
            1., 3., -1., 5., -4., 1., 1., -2., 1., 5.,
        ],
        control_names: vec![],
        treatment_names: vec!["d1".into(), "d2".into()],
        instrument_names: vec!["z1".into(), "z2".into(), "z3".into()],
        intercept: true,
        method,
        covariance: Covariance::Classical,
        clusters: None,
    }
}

#[test]
fn fixed_weights_reproduce_ols_and_two_stage_targets() {
    let ols = k_class(&joint(KClassMethod::Fixed { kappa: 0. })).unwrap();
    close(ols.coefficients[0], 4.168816758326106);
    close(ols.coefficients[1], 2.020209963856914);
    close(ols.coefficients[2], -1.164599167254687);
    close(ols.covariance[1][1], 0.06950559101822106);

    let iv = k_class(&joint(KClassMethod::Fixed { kappa: 1. })).unwrap();
    assert_eq!(iv.names, ["intercept", "d1", "d2"]);
    assert_eq!(
        (iv.residual_df, iv.instrument_rank, iv.first_stage_rank),
        (13, 4, 2)
    );
    close(iv.coefficients[0], 4.092062603937262);
    close(iv.coefficients[1], 1.939319097401649);
    close(iv.coefficients[2], -1.209309913533936);
    close(iv.covariance[1][1], 0.08935169933622865);
    close(iv.first_stage[0].partial_r_squared, 0.8507459156199019);
    close(iv.first_stage[1].partial_r_squared, 0.7476571405661053);
    let f = &iv.first_stage[0].test;
    assert_eq!((f.law, f.df, f.denominator_df), (TestLaw::F, 3, Some(12)));
    close(f.statistic.unwrap(), 22.79993660885954);
    close(iv.cragg_donald.unwrap(), 8.196920275369141);
    let s = iv.sargan.unwrap();
    assert_eq!(s.df, 1);
    close(s.statistic, 0.9677053506591246);
    close(s.p_value, 0.3252531252865842);
}

#[test]
fn liml_fuller_and_fractional_k_match_independent_solves() {
    let liml = k_class(&joint(KClassMethod::Liml)).unwrap();
    close(liml.kappa, 1.064316339462894);
    close(liml.coefficients[0], 4.086448507747167);
    close(liml.coefficients[1], 1.933338237816458);
    close(liml.coefficients[2], -1.212654689091095);
    close(liml.covariance[2][2], 0.1589018349629254);
    let fuller = k_class(&joint(KClassMethod::Fuller { alpha: 1. })).unwrap();
    close(fuller.kappa, 0.9809830061295602);
    close(fuller.coefficients[1], 1.9410671643243087);
    close(fuller.coefficients[2], -1.2083336312684583);
    let mut spec = joint(KClassMethod::Fixed { kappa: 0.5 });
    spec.covariance = Covariance::Hc1;
    let robust = k_class(&spec).unwrap();
    close(robust.coefficients[0], 4.132785867587673);
    close(robust.coefficients[1], 1.982406026179157);
    close(robust.covariance[1][1], 0.06061153958015744);
    assert_eq!(robust.first_stage[0].test.law, TestLaw::ChiSquared);
    assert!(robust.cragg_donald.is_none() && robust.sargan.is_none());
}

#[test]
fn multivariate_rank_is_distinct_from_individual_relevance() {
    let mut spec = joint(KClassMethod::Fixed { kappa: 1. });
    // Two individually relevant treatments with identical projections
    // on two orthogonal instruments, but distinct structural columns.
    spec.y = vec![-4., -2., 0., 2., 4., 6., 8., 10.];
    spec.treatments = vec![
        -2., 0., -2., 0., 0., -2., 0., -2., 0., 2., 0., 2., 2., 0., 2., 0.,
    ];
    spec.instrument_names = vec!["a".into(), "b".into()];
    spec.instruments = vec![
        -1., -1., -1., 1., -1., -1., -1., 1., 1., -1., 1., 1., 1., -1., 1., 1.,
    ];
    assert!(k_class(&spec).is_err());
    spec.instrument_names = vec!["a".into()];
    spec.instruments = vec![-1., -1., -1., -1., 1., 1., 1., 1.];
    assert!(k_class(&spec).is_err());
    let mut singular = joint(KClassMethod::Liml);
    singular.y = vec![4.; 16];
    assert!(k_class(&singular).is_err());
    assert!(k_class(&joint(KClassMethod::Fuller { alpha: 0. })).is_err());
    assert!(k_class(&joint(KClassMethod::Fixed { kappa: f64::NAN })).is_err());
}

fn disconnected() -> AndersonRubinSetSpec {
    AndersonRubinSetSpec {
        controls: vec![1., 1., -1., -1., -1., -1., 1., 1.],
        y: vec![-3.25, -2.75, 0.75, 1.25, -1.25, -0.75, 2.75, 3.25],
        treatment: vec![-1., -1., 1., 1., -1., -1., 1., 1.],
        instruments: vec![-1., -1., -1., -1., 1., 1., 1., 1.],
        model: IvSpec {
            controls: vec!["c".into()],
            instruments: vec!["z".into()],
            treatment: "d".into(),
            covariance: Covariance::Classical,
            intercept: true,
            level: 0.95,
            panel: None,
        },
        grid: None,
    }
}

#[test]
fn infinite_tails_differ_from_truncated_runs_and_empty_grids() {
    let mut spec = disconnected();
    let fit = anderson_rubin_set(&spec).unwrap();
    assert_eq!(fit.components.len(), 2);
    let (left, right) = (&fit.components[0], &fit.components[1]);
    assert!(left.lower.is_none() && right.upper.is_none());
    assert!(!left.lower_truncated && !right.upper_truncated);
    close(left.upper.unwrap(), 1.166830701440947);
    close(right.lower.unwrap(), 2.833169298559053);
    spec.grid = Some(vec![0., 1., 2., 3., 4.]);
    let grid = anderson_rubin_set(&spec).unwrap();
    assert_eq!(grid.accepted, [true, true, false, true, true]);
    assert_eq!(grid.components.len(), 2);
    assert!(grid.components[0].lower_truncated);
    assert!(grid.components[1].upper_truncated);
    close(grid.components[0].lower.unwrap(), 0.);
    close(grid.components[1].upper.unwrap(), 4.);
    spec.grid = Some(vec![1.9, 2.1]);
    assert!(anderson_rubin_set(&spec).unwrap().components.is_empty());
    spec.grid = Some(vec![2., 2.]);
    assert!(anderson_rubin_set(&spec).is_err());
}

#[test]
fn analytic_overidentifying_contrasts_can_exclude_every_real_slope() {
    let mut spec = disconnected();
    spec.controls.clear();
    spec.model.controls.clear();
    spec.model.instruments.push("z2".into());
    spec.instruments = vec![
        -1., -1., -1., -1., -1., 1., -1., 1., 1., -1., 1., -1., 1., 1., 1., 1.,
    ];
    spec.y = vec![-1.25, -0.75, -1.25, -0.75, 0.75, 1.25, 0.75, 1.25];
    spec.treatment = vec![-0.75, -0.75, 0.75, 0.75, -1.25, -1.25, 1.25, 1.25];
    assert!(anderson_rubin_set(&spec).unwrap().components.is_empty());
}

#[test]
fn clustered_grid_uses_the_same_pruned_panel_at_each_null() {
    let spec = AndersonRubinSetSpec {
        controls: vec![],
        y: vec![
            -23., 4., 0., -4., 28., 14., 0., 38., 28., 18., 62., 42., 22.,
        ],
        treatment: vec![84., 3., 0., -3., 7., 2., -3., 9., 4., -1., 13., 6., -1.],
        instruments: vec![15., -2., 0., 2., -1., 1., 3., 2., 2., 2., 3., 3., 3.],
        model: IvSpec {
            controls: vec![],
            instruments: vec!["z".into()],
            treatment: "dose".into(),
            covariance: Covariance::Cr0,
            intercept: false,
            level: 0.95,
            panel: Some(PanelIndex {
                entities: vec![-42, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3],
                periods: vec![0, -1, 0, 1, -1, 0, 1, -1, 0, 1, -1, 0, 1],
                time_effects: true,
            }),
        },
        grid: Some(vec![2., 3., 4.]),
    };
    let fit = anderson_rubin_set(&spec).unwrap();
    assert_eq!(fit.panel.unwrap().singleton_rows, [0]);
    assert_eq!(fit.rows, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    assert_eq!(fit.accepted, [true, true, false]);
    close(fit.tests[0].statistic.unwrap(), 0.4444444444444444);
    assert_eq!(fit.tests[0].law, TestLaw::ChiSquared);
}

#[test]
fn bounded_analytic_inversion_and_robust_candidate_tests() {
    let mut spec = disconnected();
    spec.controls.clear();
    spec.model.controls.clear();
    spec.y = vec![-4., -2., 0., 2., 4., 6., 8., 10.];
    spec.treatment = vec![-3., -3., -1., -1., 1., 1., 3., 3.];
    let exact = anderson_rubin_set(&spec).unwrap();
    assert_eq!(exact.components.len(), 1);
    close(exact.components[0].lower.unwrap(), 1.423459458079759);
    close(exact.components[0].upper.unwrap(), 2.576540541920241);
    spec.model.covariance = Covariance::Hc1;
    assert!(anderson_rubin_set(&spec).is_err());
    spec.grid = Some(vec![0., 2., 4.]);
    let robust = anderson_rubin_set(&spec).unwrap();
    assert_eq!(robust.accepted, [false, true, false]);
    assert_eq!(robust.tests[0].law, TestLaw::ChiSquared);
    close(robust.tests[0].statistic.unwrap(), 19.2);
    // A perfectly null-adjusted response has no residual variation.
    spec.y = vec![-6., -6., -2., -2., 2., 2., 6., 6.];
    assert!(anderson_rubin_set(&spec).is_err());
}

#[test]
fn exactly_identified_liml_partials_controls_in_both_stages() {
    // Orthogonal contrasts and a level shift. See reference/instruments.md.
    let spec = KClassSpec {
        y: vec![39.5, 41.5, 4.5, 6.5, 8.5, 10.5, 51.5, 53.5],
        controls: vec![1., 1., -1., -1., -1., -1., 1., 1.],
        treatments: vec![19., 19., 1., 1., 3., 3., 25., 25.],
        instruments: vec![-1., -1., -1., -1., 1., 1., 1., 1.],
        control_names: vec!["c".into()],
        treatment_names: vec!["d".into()],
        instrument_names: vec!["z".into()],
        intercept: true,
        method: KClassMethod::Liml,
        covariance: Covariance::Classical,
        clusters: None,
    };
    let fit = k_class(&spec).unwrap();
    assert_eq!(fit.names, ["intercept", "c", "d"]);
    close(fit.kappa, 1.);
    close(fit.coefficients[0], 3.);
    close(fit.coefficients[1], -0.5);
    close(fit.coefficients[2], 2.);
    close(fit.cragg_donald.unwrap(), 20.);
    close(fit.first_stage[0].partial_r_squared, 0.8);
    assert!(fit.sargan.is_none());
}

#[test]
fn panel_inversion_preserves_disconnected_runs_after_singleton_identification_is_lost() {
    let spec = AndersonRubinSetSpec {
        controls: vec![],
        y: vec![
            11., -3.25, 0., 3.25, 1.25, 0., -1.25, -0.75, 0., 0.75, 2.75, 0., -2.75,
        ],
        treatment: vec![10., -1., 0., 1., 1., 0., -1., -1., 0., 1., 1., 0., -1.],
        instruments: vec![10., -1., 0., 1., -1., 0., 1., 1., 0., -1., 1., 0., -1.],
        model: IvSpec {
            controls: vec![],
            instruments: vec!["z".into()],
            treatment: "dose".into(),
            covariance: Covariance::Cr0,
            intercept: false,
            level: 0.95,
            panel: Some(PanelIndex {
                entities: vec![-42, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3],
                periods: vec![0, -1, 0, 1, -1, 0, 1, -1, 0, 1, -1, 0, 1],
                time_effects: true,
            }),
        },
        grid: Some(vec![0., 1., 2., 3., 4.]),
    };
    assert!(
        finstack_quant_econ::iv(
            &spec.controls,
            &spec.y,
            &spec.treatment,
            &spec.instruments,
            &spec.model
        )
        .is_err()
    );
    let fit = anderson_rubin_set(&spec).unwrap();
    assert_eq!(fit.panel.unwrap().singleton_rows, [0]);
    assert_eq!(fit.accepted, [true, true, false, true, true]);
    assert_eq!(fit.components.len(), 2);
    close(fit.tests[2].statistic.unwrap(), 64.);
}
