//! Model diagnostic checks cover Gaussian restrictions, omitted nonlinear terms and
//! auxiliary residual regressions.
//! Independent reference data and tolerances are recorded in reference/diagnostics.md.

use finstack_quant_econ::{
    DiagnosticLaw, DiagnosticSpec, DiagnosticTest, GarchSpec, GoodnessDistribution, GoodnessSpec,
    GoodnessTest, NormalitySpec, goodness_of_fit, normality, regression_diagnostic,
};
use serde_json::json;

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} differs from {expected}"
    );
}

fn regression(test: DiagnosticTest) -> DiagnosticSpec {
    serde_json::from_value(json!({
        "test": test,
        "y":[2,-1,4,0.5,3,2.5,7,3.8,8,6,9,14],
        "x":[[1],[2],[3],[4],[5],[6],[7],[8],[9],[10],[11],[12]]
    }))
    .unwrap()
}

#[test]
fn nested_gaussian_restrictions_and_ramsey_match_statsmodels() {
    use DiagnosticTest::*;
    let spec = DiagnosticSpec {
        order: Some(3),
        ..regression(Reset)
    };
    let fit = regression_diagnostic(&spec).unwrap();
    assert_eq!(fit.law, DiagnosticLaw::F);
    assert_eq!((fit.df, fit.denominator_df), (Some(2), Some(8)));
    close(fit.statistic, 1.8030472876470567, 2e-11);
    close(fit.p_value.unwrap(), 0.22574364187527957, 2e-12);
    for (test, value, probability) in [
        (LikelihoodRatio, 1.8141722134256284, 0.17800854304985056),
        (Score, 1.6836952197647095, 0.19443416746520586),
    ] {
        let mut spec = regression(test);
        spec.additions = Some(
            serde_json::from_value(json!([
                [1],
                [1],
                [0],
                [1],
                [0],
                [1],
                [0],
                [1],
                [0],
                [1],
                [1],
                [1]
            ]))
            .unwrap(),
        );
        let result = regression_diagnostic(&spec).unwrap();
        assert_eq!(result.df, Some(1));
        close(result.statistic, value, 2e-12);
        close(result.p_value.unwrap(), probability, 2e-12);
        spec.additions = spec.x.clone();
        assert!(regression_diagnostic(&spec).is_err());
        spec.additions = Some(vec![vec![1.]]);
        assert!(regression_diagnostic(&spec).is_err());
    }
}

#[test]
fn residual_regressions_and_adjusted_lag_tests_match_statsmodels() {
    use DiagnosticTest::*;
    for (test, order, fit_df, n, df, value) in [
        (White, None, None, 12, 2, 3.3040557272612467),
        (BreuschPagan, None, None, 12, 1, 0.442219630444296),
        (Glejser, None, None, 12, 1, 0.001915905771260551),
        (Harvey, None, None, 12, 1, 0.3500021518617009),
        (BreuschGodfrey, Some(2), None, 12, 2, 3.5321094230938113),
        (Arch, Some(2), Some(1), 10, 2, 4.02159804578692),
        (BoxPierce, Some(3), Some(1), 12, 2, 3.7948889494796783),
        (LjungBox, Some(3), Some(1), 12, 2, 5.160586050998491),
    ] {
        let result = regression_diagnostic(&DiagnosticSpec {
            order,
            fit_df,
            ..regression(test)
        })
        .unwrap();
        assert_eq!(result.df, Some(df));
        assert_eq!(result.n_obs, n);
        assert_eq!(result.law, DiagnosticLaw::ChiSquared);
        close(result.statistic, value, 2e-12);
    }
    let dw = regression_diagnostic(&regression(DurbinWatson)).unwrap();
    close(dw.statistic, 2.451532163355635, 2e-12);
    assert_eq!(dw.p_value, None);
    let raw = regression_diagnostic(&DiagnosticSpec {
        y: vec![1., -1., 1., -1.],
        x: None,
        ..regression(DurbinWatson)
    })
    .unwrap();
    close(raw.statistic, 3., 0.);
}

#[test]
fn white_matches_published_lmtest_bptest_on_mtcars() {
    // R datasets::mtcars, mpg ~ wt. Auxiliary design ~ wt + I(wt^2).
    let spec: DiagnosticSpec = serde_json::from_value(json!({
        "test":"white",
        "x":[[2.62],[2.875],[2.32],[3.215],[3.44],[3.46],[3.57],[3.19],
             [3.15],[3.44],[3.44],[4.07],[3.73],[3.78],[5.25],[5.424],
             [5.345],[2.2],[1.615],[1.835],[2.465],[3.52],[3.435],[3.84],
             [3.845],[1.935],[2.14],[1.513],[3.17],[2.77],[3.57],[2.78]],
        "y":[21,21,22.8,21.4,18.7,18.1,14.3,24.4,22.8,19.2,17.8,16.4,17.3,15.2,10.4,10.4,
             14.7,32.4,30.4,33.9,21.5,15.5,15.2,13.3,19.2,27.3,26,30.4,15.8,19.7,15,21.4]
    }))
    .unwrap();
    let result = regression_diagnostic(&spec).unwrap();
    assert_eq!(result.df, Some(2));
    close(result.statistic, 1.3663, 5e-5);
    close(result.p_value.unwrap(), 0.505, 5e-4);
    close(result.statistic, 1.36629669494839, 2e-12);
    close(result.p_value.unwrap(), 0.505024494221461, 2e-12);
}

#[test]
fn independence_and_joint_sign_tests_use_the_aligned_windows() {
    let spec = DiagnosticSpec {
        order: Some(3),
        epsilon: Some(4.),
        x: None,
        ..regression(DiagnosticTest::Bds)
    };
    let result = regression_diagnostic(&spec).unwrap();
    assert_eq!(result.n_obs, 10);
    close(result.statistic, 3.3863164622203272, 2e-12);
    close(result.p_value.unwrap(), 0.0007083764318537468, 2e-14);
    let signs = DiagnosticSpec {
        y: vec![-2., 1., 4., -0.5, 3., 2.5, -7., 3.8, 8., -6., 9., -14.],
        x: None,
        ..regression(DiagnosticTest::SignBias)
    };
    let result = regression_diagnostic(&signs).unwrap();
    assert_eq!(result.n_obs, 11);
    assert_eq!(result.df, Some(3));
    close(result.statistic, 5.196658832370501, 2e-12);
}

#[test]
fn garch_sign_test_uses_standardized_innovations() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("golden/volatility.json")).unwrap();
    let case = &fixture["cases"][0];
    let settings: GarchSpec = serde_json::from_value(case["fits"][0]["spec"].clone()).unwrap();
    let spec = DiagnosticSpec {
        y: serde_json::from_value(case["y"].clone()).unwrap(),
        x: None,
        volatility: Some(settings),
        ..regression(DiagnosticTest::SignBias)
    };
    let result = regression_diagnostic(&spec).unwrap();
    assert_eq!(result.n_obs, 399);
    close(result.statistic, 2.8045644216130525, 1e-3);
}

#[test]
fn reject_unresolved_variance_and_incompatible_lag_and_distance_options() {
    use DiagnosticTest::*;
    let zero: DiagnosticSpec = serde_json::from_value(
        json!({"test":"harvey","y":[1,0,0,0,-1],"x":[[-2],[-1],[0],[1],[2]]}),
    )
    .unwrap();
    assert!(regression_diagnostic(&zero).is_err());
    for spec in [
        DiagnosticSpec {
            order: Some(2),
            fit_df: Some(2),
            ..regression(LjungBox)
        },
        DiagnosticSpec {
            order: Some(2),
            epsilon: Some(100.),
            x: None,
            ..regression(Bds)
        },
        DiagnosticSpec {
            order: Some(usize::MAX),
            ..regression(Reset)
        },
        DiagnosticSpec {
            volatility: Some(GarchSpec::default()),
            ..regression(White)
        },
        DiagnosticSpec {
            x: None,
            ..regression(Harvey)
        },
        DiagnosticSpec {
            order: Some(1),
            ..regression(DurbinWatson)
        },
    ] {
        assert!(regression_diagnostic(&spec).is_err());
    }
}

#[test]
fn joint_normality_matches_independent_r_moments_and_mahalanobis_distances() {
    let spec:NormalitySpec=serde_json::from_value(json!({"rows":[[1,2],[2,-1],[3,4],[4,0.5],[5,3],[6,2.5],[7,7],[8,3.8],[9,8],[10,6],[11,9],[12,14]]})).unwrap();
    let fit = normality(&spec).unwrap();
    assert_eq!(fit.components.len(), 2);
    close(fit.components[0].statistic, 0.7402806983226562, 2e-12);
    close(fit.components[1].statistic, 0.9834127775181275, 2e-12);
    assert_eq!(fit.joint.df, Some(4));
    close(fit.joint.statistic, 1.701397528506264, 2e-12);
    close(fit.doornik_hansen.statistic, 2.8449668703119184, 2e-12);
    close(fit.mardia_skewness.statistic, 1.7581593404036902, 2e-12);
    close(fit.mardia_kurtosis.statistic, -0.7539087090271064, 2e-12);
    close(fit.henze_zirkler.statistic, 0.27547190451695025, 2e-12);
    close(fit.henze_zirkler.p_value, 0.6660118991219731, 2e-12);
    let univariate: NormalitySpec =
        serde_json::from_value(json!({"rows":[[-5],[-4],[-3],[-2],[-1],[0],[1],[2],[3],[4],[5]]}))
            .unwrap();
    close(
        normality(&univariate).unwrap().joint.statistic,
        0.6821833333333333,
        2e-12,
    );
    let singular: NormalitySpec = serde_json::from_value(
        json!({"rows":[[0,0],[1,2],[2,4],[3,6],[4,8],[5,10],[6,12],[7,14]]}),
    )
    .unwrap();
    assert!(normality(&singular).is_err());
}

fn goodness(test: GoodnessTest, distribution: GoodnessDistribution) -> GoodnessSpec {
    GoodnessSpec {
        sample: vec![0.1, 0.5, 1., 2., 3.],
        test,
        distribution,
        parameters: None,
        simulations: 19,
        seed: 5,
    }
}

#[test]
fn specified_cramer_von_mises_matches_scipy_for_all_families() {
    use GoodnessDistribution::*;
    for (family, p, value) in [
        (Normal, vec![0.2, 1.2], 0.36420152285654683),
        (Exponential, vec![1.], 0.07251823436870733),
        (Logistic, vec![0.5, 1.], 0.1768586655576778),
        (Gumbel, vec![0.3, 2.], 0.09983707053833207),
        (Gamma, vec![1.3, 0.7], 0.09587560964921046),
        (Weibull, vec![2.1, 1.], 0.14299072092264142),
        (ChiSquared, vec![3.5], 0.4945943954636948),
    ] {
        let spec = GoodnessSpec {
            parameters: Some(p),
            ..goodness(GoodnessTest::CramerVonMises, family)
        };
        let fit = goodness_of_fit(&spec).unwrap();
        assert!(!fit.fitted);
        close(fit.statistic, value, 2e-12);
    }
}

#[test]
fn refitted_anderson_darling_and_watson_match_r() {
    use GoodnessDistribution::*;
    for (family, ad, watson, ad_p, watson_p) in [
        (
            Normal,
            0.2699305970880159,
            0.040097899546188365,
            0.73850,
            0.71625,
        ),
        (
            Exponential,
            0.1797533216738234,
            0.023182176809242887,
            0.98695,
            0.98465,
        ),
        (
            Logistic,
            0.3247448864181912,
            0.04908299568061754,
            0.67410,
            0.61755,
        ),
        (
            Gumbel,
            0.23539395876439606,
            0.03491094955315819,
            0.91030,
            0.85735,
        ),
        (
            Gamma,
            0.364_240_284_855_974_9,
            0.03776250209743581,
            0.57985,
            0.79105,
        ),
        (
            Weibull,
            0.28830671557344445,
            0.03327958951895285,
            0.69975,
            0.83655,
        ),
        (
            ChiSquared,
            0.26329939095134947,
            0.026290544567555252,
            0.92735,
            0.97440,
        ),
    ] {
        let mut spec = GoodnessSpec {
            simulations: 1999,
            ..goodness(GoodnessTest::AndersonDarling, family)
        };
        let fit = goodness_of_fit(&spec).unwrap();
        assert!(fit.fitted);
        close(fit.statistic, ad, 2e-11);
        close(fit.p_value, ad_p, 0.071);
        spec.test = GoodnessTest::Watson;
        let centered = goodness_of_fit(&spec).unwrap();
        close(centered.statistic, watson, 2e-12);
        close(centered.p_value, watson_p, 0.071);
    }
}

#[test]
fn calibrated_probabilities_match_exact_ks_and_independent_lilliefors_simulation() {
    use GoodnessDistribution::*;
    use GoodnessTest::*;
    let fixed = GoodnessSpec {
        parameters: Some(vec![1.]),
        simulations: 9999,
        ..goodness(KolmogorovSmirnov, Exponential)
    };
    let result = goodness_of_fit(&fixed).unwrap();
    close(result.statistic, 0.2646647167633873, 2e-12);
    close(result.p_value, 0.7964724095540473, 0.025);
    for (family, value, probability) in [
        (Normal, 0.2070789676428626, 0.71405),
        (Exponential, 0.18022511689974652, 0.96659),
    ] {
        let result = goodness_of_fit(&GoodnessSpec {
            simulations: 9999,
            ..goodness(Lilliefors, family)
        })
        .unwrap();
        close(result.statistic, value, 2e-12);
        close(result.p_value, probability, 0.03);
    }
}

#[test]
fn reject_incompatible_lilliefors_nulls_and_unsupported_parameters() {
    use GoodnessDistribution::*;
    use GoodnessTest::*;
    for spec in [
        goodness(Lilliefors, Gamma),
        GoodnessSpec {
            parameters: Some(vec![0., 1.]),
            ..goodness(Lilliefors, Normal)
        },
        GoodnessSpec {
            parameters: Some(vec![-1.]),
            ..goodness(Watson, Exponential)
        },
        GoodnessSpec {
            parameters: Some(vec![1.]),
            ..goodness(AndersonDarling, Weibull)
        },
        GoodnessSpec {
            sample: vec![0., 1., 2.],
            ..goodness(KolmogorovSmirnov, ChiSquared)
        },
        GoodnessSpec {
            simulations: 0,
            ..goodness(Watson, Normal)
        },
    ] {
        assert!(goodness_of_fit(&spec).is_err());
    }
}
