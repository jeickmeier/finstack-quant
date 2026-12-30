//! Structural VARMA tests compare reciprocal roots with the same covariance structure and
//! check two-sided filtering.
//! Reference controls in reference/svarma.R and reference/svarma.md.
use finstack_quant_econ::{
    FundamentalnessSpec, SvarmaClass, SvarmaMethod, SvarmaSpec, fundamentalness, svarma,
};

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b}");
}

fn scalar() -> SvarmaSpec {
    SvarmaSpec {
        y: vec![
            vec![1.],
            vec![0.],
            vec![-1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![-1.],
            vec![0.],
        ],
        ar: vec![],
        ma: vec![vec![vec![0.5]]],
        impact: vec![vec![1.]],
        method: SvarmaMethod::Filter,
        degrees_of_freedom: 6.,
        root_tolerance: 1e-6,
        max_regimes: 2,
        trim: 1,
    }
}

#[test]
fn reciprocal_roots_match_covariances_and_two_sided_reference() {
    let result = svarma(&scalar()).unwrap();
    assert_eq!(result.n_obs, 6);
    assert_eq!(result.regime_count, 2);
    assert_eq!(result.selected, 0);
    for r in &result.regimes {
        close(r.autocovariances[0][0][0], 1.25, 1e-9);
        close(r.autocovariances[1][0][0], 0.5, 1e-9);
    }
    let f = &result.regimes[0];
    let u = &result.regimes[1];
    assert_eq!(f.regime, SvarmaClass::Fundamental);
    assert_eq!(u.regime, SvarmaClass::NonFundamental);
    assert_eq!(u.flipped_blocks, [0]);
    close(u.ma[0][0][0], 2., 1e-9);
    close(u.covariance[0][0], 0.25, 1e-9);
    close(f.log_likelihood, -6.531605464936932, 1e-9);
    close(u.log_likelihood, -6.6553945614208025, 1e-9);
    for (row, expected) in f
        .shocks
        .iter()
        .zip([-0.5, -0.75, 0.375, 0.8125, -0.40625, -0.796875])
    {
        close(row[0], expected, 1e-9);
    }
    for (row, expected) in u.shocks.iter().zip([-0.8125, -0.375, 0.75, 0.5, -1., 0.]) {
        close(row[0], expected, 1e-9);
    }
}

fn paired() -> SvarmaSpec {
    SvarmaSpec {
        y: vec![
            vec![0., 1.],
            vec![-0.5, 0.25],
            vec![0., 0.],
            vec![2., 1.],
            vec![-2.5, -0.75],
            vec![1.5, -0.25],
        ],
        ar: vec![],
        ma: vec![vec![vec![2., 0.5], vec![0., 0.25]]],
        impact: vec![vec![1., 0.], vec![0., 1.]],
        max_regimes: 4,
        trim: 0,
        ..scalar()
    }
}

#[test]
fn mixed_upper_triangular_system_recovers_planted_shocks() {
    let result = svarma(&paired()).unwrap();
    assert_eq!(result.regime_count, 4);
    let initial = &result.regimes[0];
    assert_eq!(initial.regime, SvarmaClass::Mixed);
    assert_eq!(initial.unstable, 1);
    assert_eq!(initial.shocks.len(), 6);
    for (row, expected) in initial.shocks.iter().zip([
        [0., 1.],
        [-1., 0.],
        [2., 0.],
        [-2., 1.],
        [1., -1.],
        [0., 0.],
    ]) {
        close(row[0], expected[0], 1e-9);
        close(row[1], expected[1], 1e-9);
    }
    for r in result.regimes {
        close(r.autocovariances[0][0][0], 5.25, 1e-9);
        close(r.autocovariances[0][1][0], 0.125, 1e-9);
        close(r.autocovariances[0][1][1], 1.0625, 1e-9);
        close(r.autocovariances[1][0][1], 0.5, 1e-9);
    }
}

#[test]
fn conjugate_pair_flips_together_and_real_second_order_zeros_flip_separately() {
    let mut pair = paired();
    pair.ma = vec![vec![vec![0., -0.5], vec![0.5, 0.]]];
    let result = svarma(&pair).unwrap();
    assert_eq!(result.regime_count, 2);
    assert_eq!(result.regimes[1].unstable, 2);
    close(result.regimes[1].ma[0][1][0], 2., 1e-9);
    close(result.regimes[1].covariance[0][0], 0.25, 1e-9);
    let mut second = scalar();
    second.ma = vec![vec![vec![0.75]], vec![vec![0.125]]];
    second.max_regimes = 4;
    let result = svarma(&second).unwrap();
    assert_eq!(result.regime_count, 4);
    assert_eq!(result.regimes[1].regime, SvarmaClass::Mixed);
    assert_eq!(result.regimes[2].regime, SvarmaClass::Mixed);
    for r in result.regimes {
        close(r.autocovariances[0][0][0], 1.578125, 1e-9);
        close(r.autocovariances[1][0][0], 0.84375, 1e-9);
        close(r.autocovariances[2][0][0], 0.125, 1e-9);
    }
}

#[test]
fn rejects_near_unit_roots_invalid_ar_unresolved_estimation_and_oversized_search() {
    let mut spec = scalar();
    spec.ma = vec![vec![vec![1.0000001]]];
    assert!(svarma(&spec).is_err());
    spec = scalar();
    spec.ar = vec![vec![vec![1.5]]];
    assert!(svarma(&spec).is_err());
    spec = scalar();
    spec.max_regimes = 1;
    assert!(svarma(&spec).is_err());
    spec = scalar();
    spec.impact = vec![vec![0.]];
    assert!(svarma(&spec).is_err());
    spec = scalar();
    spec.method = SvarmaMethod::TwoStageGmm {
        first_stage_lags: 0,
    };
    assert!(svarma(&spec).is_err());
    spec = scalar();
    spec.method = SvarmaMethod::MaximumLikelihood;
    spec.y = vec![vec![0.]; 12];
    assert!(svarma(&spec).is_err());
}

fn sample(method: SvarmaMethod) -> SvarmaSpec {
    let observations = [
        -3.5, -0.95, 0.2, 0.7, -0.1, -1.75, -0.75, -0.3, -0.65, -2.25, 0.2, 2.4, 0.9, 0., 0.2, 1.5,
        0.5, -0.4, 0.45, 0.7, -1.9, -1.55, -2.55, -2.35, -0.6, -2., -0.5, -0.45, -1.35, -1.8,
        -0.85, 1.6, 0.85, 0.6, -0.2, -0.25, 1.4, 3.4, 0.15, -0.7,
    ];
    SvarmaSpec {
        method,
        trim: 3,
        y: observations.into_iter().map(|x| vec![x]).collect(),
        ..scalar()
    }
}

#[test]
fn likelihood_regimes_match_independent_profile_fits() {
    for (method, b0, h0, ll0, b1, h1, ll1) in [
        (
            SvarmaMethod::MaximumLikelihood,
            0.6769406051584622,
            1.138377383491482,
            -50.7843149559215,
            1.62919038772506,
            0.757635552802102,
            -53.61604682142205,
        ),
        (
            SvarmaMethod::PseudoLikelihood,
            0.6731090627362486,
            1.098638809669266,
            -50.61316248198438,
            1.62846808531458,
            0.734845839742889,
            -53.50053572018311,
        ),
    ] {
        let fit = svarma(&sample(method)).unwrap();
        assert_eq!(fit.selected, 0);
        assert_eq!(fit.n_obs, 34);
        for (r, b, h, ll) in [
            (&fit.regimes[0], b0, h0, ll0),
            (&fit.regimes[1], b1, h1, ll1),
        ] {
            assert!(r.iterations > 0);
            close(r.ma[0][0][0], b, 1e-6);
            close(r.impact[0][0], h, 1e-6);
            close(r.log_likelihood, ll, 1e-6);
        }
    }
}

#[test]
fn higher_moment_fit_matches_reciprocal_parameterization() {
    let fit = svarma(&sample(SvarmaMethod::TwoStageGmm {
        first_stage_lags: 3,
    }))
    .unwrap();
    assert_eq!(fit.selected, 1);
    for (j, b, h, objective) in [
        (0, 0.638681456582617, 1.203907655932822, 0.141077657713562),
        (1, 1.896949116228052, 0.667527846548485, 0.07033038972551),
    ] {
        let r = &fit.regimes[j];
        assert!(r.iterations > 0);
        close(r.ma[0][0][0], b, 1e-6);
        close(r.impact[0][0], h, 1e-6);
        close(r.objective, objective, 1e-6);
    }
}

#[test]
fn gaussian_integral_and_information_tests_match_projected_r_kernels() {
    let mut spec = FundamentalnessSpec {
        innovations: vec![
            vec![1., -1.],
            vec![-1., 2.],
            vec![0., 1.],
            vec![2., 0.],
            vec![-2., -2.],
            vec![1., -1.],
            vec![-1., 2.],
            vec![2., -1.],
            vec![-2., 1.],
            vec![1., -2.],
            vec![0., 0.],
            vec![-1., 1.],
        ],
        bandwidth: 4,
        lags: 2,
        factors: Some(vec![
            vec![2.],
            vec![1.],
            vec![0.],
            vec![-2.],
            vec![-1.],
            vec![0.],
            vec![1.],
            vec![2.],
            vec![3.],
            vec![-2.],
            vec![0.],
            vec![1.],
        ]),
    };
    let fit = fundamentalness(&spec).unwrap();
    close(fit.distance, 4.00087097614001, 1e-9);
    close(fit.centering, 2.421462508188813, 1e-9);
    close(fit.variance, 2.029476264939755, 1e-9);
    close(fit.statistic, 1.108670454281085, 1e-9);
    close(fit.p_value, 0.133786186118182, 1e-9);
    assert_eq!(fit.information.len(), 2);
    for (j, stat, p) in [
        (0, 0.156441717791412, 0.858090040947299),
        (1, 0.0817889945541744, 0.922333883038497),
    ] {
        let test = &fit.information[j];
        assert_eq!((test.numerator_df, test.denominator_df), (2, 7));
        close(test.statistic, stat, 1e-9);
        close(test.p_value, p, 1e-9);
    }
    spec.factors = None;
    assert!(fundamentalness(&spec).is_err());
    spec.lags = 0;
    spec.innovations = vec![vec![0.]; 12];
    assert!(fundamentalness(&spec).is_err());
    spec.bandwidth = 1;
    assert!(fundamentalness(&spec).is_err());
}

#[test]
fn conditioning_on_ar_lags_and_nonunit_impact_recovers_structural_scale() {
    let model = SvarmaSpec {
        y: vec![
            vec![0.],
            vec![2.],
            vec![-0.5],
            vec![2.875],
            vec![-1.28125],
            vec![-0.3203125],
            vec![-1.080078125],
            vec![-1.27001953125],
        ],
        ar: vec![vec![vec![0.25]]],
        impact: vec![vec![2.]],
        trim: 0,
        ..scalar()
    };
    let result = svarma(&model).unwrap();
    assert_eq!(result.n_obs, 7);
    for (row, expected) in result.regimes[0]
        .shocks
        .iter()
        .zip([1., -1., 2., -2., 1., -1., 0.])
    {
        close(row[0], expected, 1e-9);
    }
    close(result.regimes[1].covariance[0][0], 1., 1e-9);
}

#[test]
fn real_root_and_coupled_rotating_block_survive_ordered_schur_swap() {
    let model = SvarmaSpec {
        y: vec![
            vec![0., 1., -1.],
            vec![-0.625, 0.5, 2.5],
            vec![-0.25, -1., 1.],
            vec![1.875, 0.5, -1.],
            vec![-2.625, -0.5, -0.5],
            vec![1.875, 0.5, -0.5],
        ],
        ma: vec![vec![
            vec![2., 0.25, -0.125],
            vec![0., 0., -0.5],
            vec![0., 0.5, 0.],
        ]],
        impact: vec![vec![1., 0., 0.], vec![0., 1., 0.], vec![0., 0., 1.]],
        ..paired()
    };
    let fit = svarma(&model).unwrap();
    assert_eq!(fit.regime_count, 4);
    assert_eq!(fit.regimes[0].unstable, 1);
    for (row, expected) in fit.regimes[0].shocks.iter().zip([
        [0., 1., -1.],
        [-1., 0., 2.],
        [2., 0., 1.],
        [-2., 1., -1.],
        [1., -1., -1.],
        [0., 0., 0.],
    ]) {
        for (&actual, b) in row.iter().zip(expected) {
            close(actual, b, 1e-9);
        }
    }
}
