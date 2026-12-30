//! Static panel checks distinguish the observations supporting between estimates from those
//! forming consecutive differences.
//! Independent GLS, dummy regression and specification tests in reference/static_panel.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    Covariance, PanelDiagnostic, PanelTestSpec, StaticPanelData, StaticPanelMethod,
    StaticPanelSpec, TestLaw, panel_test, static_panel,
};

fn data() -> StaticPanelData {
    StaticPanelData {
        names: vec!["x".into()],
        x: vec![
            vec![1.],
            vec![3.],
            vec![2.],
            vec![6.],
            vec![2.],
            vec![3.],
            vec![8.],
            vec![5.],
            vec![2.],
            vec![6.],
            vec![4.],
            vec![7.],
            vec![3.],
            vec![0.],
            vec![3.],
            vec![1.],
            vec![7.],
            vec![2.],
            vec![4.],
            vec![8.],
            vec![3.],
            vec![9.],
        ],
        y: vec![
            5., 6., 9., 11., 9., 12., 16., 14., 8., 5., 3., 6., 1., 7., 12., 9., 16., 10., 18.,
            21., 15., 24.,
        ],
        entities: vec![
            1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5,
        ],
        periods: vec![
            1, 2, 4, 5, 1, 2, 3, 4, 5, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4,
        ],
    }
}

fn spec(method: StaticPanelMethod) -> StaticPanelSpec {
    StaticPanelSpec {
        data: data(),
        method,
        level: 0.95,
        covariance: None,
        effects: vec![],
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-10, "{actual} vs {expected}");
}

#[test]
fn between_and_consecutive_differences_use_distinct_support() -> Result<()> {
    let between = static_panel(&spec(StaticPanelMethod::Between))?;
    assert_eq!(between.fit.n_obs, 5);
    assert_eq!(between.source_rows[0], [0, 1, 2, 3]);
    close(between.fit.coefficients[0], 3.695943204868157);
    close(between.fit.coefficients[1], 1.704868154158214);
    let mut diff = spec(StaticPanelMethod::FirstDifference);
    let fd = static_panel(&diff)?;
    assert_eq!(fd.fit.n_obs, 16);
    assert_eq!(fd.source_rows[0], [0, 1]);
    assert_eq!(fd.source_rows[1], [2, 3]);
    close(fd.fit.coefficients[0], 1.14344262295082);

    diff.data = StaticPanelData {
        names: vec!["x".into()],
        x: vec![
            vec![3.],
            vec![2.],
            vec![1.],
            vec![1.],
            vec![2.],
            vec![3.],
            vec![1.],
            vec![2.],
            vec![3.],
        ],
        y: vec![4., 3., 1., 2., 5., 6., 0., 1., 4.],
        entities: vec![
            i32::MIN,
            i32::MIN,
            i32::MIN,
            2,
            2,
            2,
            i32::MAX,
            i32::MAX,
            i32::MAX,
        ],
        periods: vec![4, 2, 1, 1, 2, 4, 1, 2, 4],
    };
    let gaps = static_panel(&diff)?;
    assert_eq!(gaps.source_rows, [vec![2, 1], vec![3, 4], vec![6, 7]]);
    close(gaps.fit.coefficients[0], 2.0);
    assert!(
        panel_test(&PanelTestSpec {
            data: diff.data,
            method: PanelDiagnostic::WooldridgeAr
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn unbalanced_random_and_mundlak_match_dense_block_gls() -> Result<()> {
    let random = static_panel(&spec(StaticPanelMethod::Random))?;
    let components = random.components.unwrap();
    close(components.within_variance, 1.208151140684411);
    close(components.entity_variance, 34.37224288710561);
    assert!(!components.truncated);
    close(components.theta[0], 0.9066687874160226);
    close(components.theta[1], 0.9164492152611114);
    close(random.fit.coefficients[0], 5.718562783517354);
    close(random.fit.coefficients[1], 1.214207856504122);
    close(random.fit.covariance[0][1], -0.04554925602723271);
    let mundlak = static_panel(&spec(StaticPanelMethod::Mundlak))?;
    assert_eq!(mundlak.fit.names, ["intercept", "x", "mean(x)"]);
    close(mundlak.fit.coefficients[0], 3.7011602650972306);
    close(mundlak.fit.coefficients[1], 1.2129277566539927);
    close(mundlak.fit.coefficients[2], 0.4910088992437793);
    Ok(())
}

#[test]
fn grunfeld_random_matches_published_plm_summary() -> Result<()> {
    let mut model = spec(StaticPanelMethod::Random);
    model.data = serde_json::from_str(include_str!("data/static_panel_grunfeld.json")).unwrap();
    let fit = static_panel(&model)?;
    assert_eq!(fit.fit.n_obs, 200);
    // Half a final decimal place in the printed plm results.
    for (actual, expected) in fit
        .fit
        .coefficients
        .iter()
        .zip([-57.8344149, 0.1097812, 0.3081130])
    {
        assert!((actual - expected).abs() < 5e-8);
    }
    for (actual, expected) in fit
        .fit
        .std_errors
        .iter()
        .zip([28.898935, 0.010493, 0.017180])
    {
        assert!((actual - expected).abs() < 5e-7);
    }
    let components = fit.components.unwrap();
    assert!((components.within_variance - 2784.46).abs() < 0.005);
    assert!((components.entity_variance - 7089.80).abs() < 0.005);
    assert!((components.theta[0] - 0.8612).abs() < 5e-5);
    Ok(())
}

#[test]
fn categorical_projection_matches_three_explicit_dummy_blocks() -> Result<()> {
    let mut model = spec(StaticPanelMethod::Absorb);
    model.effects = vec![
        model.data.entities.clone(),
        model.data.periods.clone(),
        vec![
            0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1, 0,
        ],
    ];
    let joint = static_panel(&model)?;
    let report = joint.absorption.unwrap();
    assert_eq!(report.dummy_columns, 12);
    assert_eq!(report.rank, 10);
    assert!(!report.accelerated);
    assert!(report.max_relative_mean < 1e-12);
    assert!(report.singleton_rows.is_empty());
    assert_eq!(joint.fit.residual_df, 11);
    close(joint.fit.coefficients[0], 1.082910778355422);
    close(joint.fit.std_errors[0], 0.1731477582765699);

    // Effect 6 is unique to row 22. Its removal makes date 6 a singleton.
    model.data.entities.extend([6, 5]);
    model.data.periods.extend([6, 6]);
    model.data.x.extend([vec![2.], vec![1.]]);
    model.data.y.extend([1., 3.]);
    model.effects[0].extend([6, 5]);
    model.effects[1].extend([6, 6]);
    model.effects[2].extend([0, 1]);
    let pruned = static_panel(&model)?;
    assert_eq!(pruned.absorption.unwrap().singleton_rows, [22, 23]);
    close(pruned.fit.coefficients[0], 1.082910778355422);
    model.covariance = Some(Covariance::Cr1);
    assert_eq!(static_panel(&model)?.fit.cluster_count, Some(5));
    model.covariance = Some(Covariance::Cr1TwoWay);
    let clustered = static_panel(&model)?;
    assert_eq!(clustered.fit.other_cluster_count, Some(5));
    assert_eq!(clustered.fit.reference_df, 4);
    close(clustered.fit.covariance[0][0], 0.07776776841185912);
    Ok(())
}

#[test]
fn panel_diagnostics_match_independent_regressions() -> Result<()> {
    for (method, statistic, df, denominator_df, p_value) in [
        (
            PanelDiagnostic::FixedF,
            95.636_423_483_234_9,
            4,
            Some(16),
            5.855934210706767e-11,
        ),
        (
            PanelDiagnostic::RandomLm,
            26.45464460433558,
            1,
            None,
            2.697989803117003e-7,
        ),
        (
            PanelDiagnostic::Hausman,
            0.05473028148724123,
            1,
            None,
            0.8150276468062229,
        ),
        (
            PanelDiagnostic::WooldridgeAr,
            0.7212200956776803,
            1,
            Some(3),
            0.4581398997483567,
        ),
        (
            PanelDiagnostic::ModifiedWald,
            322.7122377121372,
            5,
            None,
            1.30617364587792e-67,
        ),
    ] {
        let test = panel_test(&PanelTestSpec {
            data: data(),
            method,
        })?;
        assert_eq!(test.df, df);
        assert_eq!(test.denominator_df, denominator_df);
        assert_eq!(
            test.law,
            if denominator_df.is_some() {
                TestLaw::F
            } else {
                TestLaw::ChiSquared
            }
        );
        close(test.statistic, statistic);
        assert!((test.p_value - p_value).abs() < 2e-9 * p_value);
        if method == PanelDiagnostic::WooldridgeAr {
            assert_eq!(test.source_rows.len(), 10);
            assert_eq!(test.source_rows[0], [4, 5, 6]);
        }
    }
    Ok(())
}

#[test]
fn rejects_bad_support_aliased_slopes_and_duplicate_keys() {
    let mut model = spec(StaticPanelMethod::Absorb);
    assert!(static_panel(&model).is_err());
    model.effects = vec![vec![0; 3]];
    assert!(static_panel(&model).is_err());
    model.effects = vec![model.data.entities.clone()];
    model.data.x = vec![vec![2.]; 22];
    assert!(static_panel(&model).is_err());
    assert!(
        panel_test(&PanelTestSpec {
            data: model.data,
            method: PanelDiagnostic::FixedF
        })
        .is_err()
    );
    let mut model = spec(StaticPanelMethod::Random);
    model.data.periods[0] = 2;
    assert!(static_panel(&model).is_err());
    let mut model = spec(StaticPanelMethod::Between);
    model.covariance = Some(Covariance::Cr1TwoWay);
    assert!(static_panel(&model).is_err());
}

#[test]
fn invariant_terms_enter_gls_once_and_negative_variance_is_reported() -> Result<()> {
    let mut model = spec(StaticPanelMethod::Random);
    model.data = StaticPanelData {
        names: vec!["x".into(), "z".into()],
        x: vec![
            vec![1., 0.],
            vec![0., 0.],
            vec![2., 0.],
            vec![2., 1.],
            vec![1., 1.],
            vec![3., 1.],
            vec![2., 1.],
            vec![4., 1.],
            vec![3., 1.],
            vec![6., 0.],
            vec![3., 0.],
            vec![3., 0.],
        ],
        y: vec![0., 1., 2., 4., 0., 2., 3., 2., 4., 5., 2., 5.],
        entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4],
        periods: vec![1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3],
    };
    let fit = static_panel(&model)?;
    let components = fit.components.unwrap();
    assert!(components.truncated);
    assert_eq!(components.theta, [0.; 4]);
    close(fit.fit.coefficients[1], 0.7407407407407407);
    model.method = StaticPanelMethod::Mundlak;
    let correlated = static_panel(&model)?;
    assert_eq!(correlated.fit.names, ["intercept", "x", "z", "mean(x)"]);
    close(correlated.fit.coefficients[1], 0.416666666666667);
    close(correlated.fit.coefficients[3], 0.5833333333333329);
    model.method = StaticPanelMethod::FirstDifference;
    assert!(static_panel(&model).is_err());
    Ok(())
}

#[test]
fn modified_wald_rejects_undefined_fourth_moments() {
    let mut panel = data();
    panel.entities[0] = 6;
    panel.entities[1] = 6;
    assert!(
        panel_test(&PanelTestSpec {
            data: panel,
            method: PanelDiagnostic::ModifiedWald
        })
        .is_err()
    );
}
