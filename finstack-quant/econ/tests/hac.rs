//! Numerical checks using R 4.6.1 lm, anova, pf and pchisq.
//! For HAC, B = solve(crossprod(X), t(X)) %*% diag(resid(fit)).
//! The reference covariance B %*% W %*% t(B) uses the full dense matrix
//! W[i,j] = kernel(abs(period[i] - period[j]) / 3).

use finstack_quant_core::Result;
use finstack_quant_econ::{
    Covariance, HacKernel, LinearSpec, RollingSpec, TestLaw, WaldSpec, chow_test, cusum_test,
    linear, rolling_linear, wald_test,
};

const X: [f64; 8] = [1., 2., 3., 4., 5., 6., 7., 8.];
const Y: [f64; 8] = [1., 4., 3., 8., 9., 8., 10., 13.];

fn spec(covariance: Covariance) -> LinearSpec {
    LinearSpec {
        names: vec!["market".into()],
        intercept: true,
        covariance,
        level: 0.95,
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}

fn null() -> WaldSpec {
    WaldSpec {
        restrictions: vec![vec![1., 0.], vec![0., 1.]],
        targets: vec![0., 1.],
    }
}

#[test]
fn dense_calendar_windows_match_the_gapped_ols_sandwich() -> Result<()> {
    // Fixed slope variances from reference/hac_windows.R, including the HC0 limit.
    for (kernel, expected) in [
        (HacKernel::TukeyHanning, 0.00860349749782756),
        (HacKernel::QuadraticSpectral, 0.007111914623317875),
    ] {
        let mut model = spec(Covariance::Hac {
            bandwidth: 2,
            kernel,
        });
        model.periods = Some(vec![-2, -1, 1, 4, 5, 6, 7, 8]);
        let fit = linear(&X, &Y, &model)?;
        assert!((fit.covariance[1][1] - expected).abs() < 2e-12);
        model.covariance = Covariance::Hac {
            bandwidth: 0,
            kernel,
        };
        let zero = linear(&X, &Y, &model)?;
        assert!((zero.covariance[1][1] - 0.01655801209372641).abs() < 2e-12);
    }
    Ok(())
}

#[test]
fn newey_west_uses_exact_lags_and_preserves_covariance_units() -> Result<()> {
    let mut model = spec(Covariance::Hac {
        bandwidth: 0,
        kernel: HacKernel::Bartlett,
    });
    assert_eq!(
        linear(&X, &Y, &model)?.covariance,
        linear(&X, &Y, &spec(Covariance::Hc0))?.covariance
    );
    model.covariance = Covariance::Hac {
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
    };
    let fit = linear(&X, &Y, &model)?;
    assert!((fit.covariance[0][0] - 0.201058562597375).abs() < 1e-13);
    assert!((fit.covariance[0][1] + 0.03315940888827194).abs() < 1e-13);
    let wald = wald_test(&fit, &null())?;
    assert_eq!(wald.law, TestLaw::ChiSquared);
    assert_eq!(wald.denominator_df, None);
    assert!((wald.statistic - 129.14761631743042).abs() < 1e-10);
    assert!((wald.p_value / 9.035484416089331e-29 - 1.).abs() < 1e-10);
    model.periods = Some(vec![-2, -1, 1, 4, 5, 6, 7, 8]);
    let dated = linear(&X, &Y, &model)?;
    assert!((dated.covariance[1][1] - 0.00834204776644849).abs() < 1e-13);
    assert!((dated.covariance[0][1] + 0.045614493671618364).abs() < 1e-13);
    model.covariance = Covariance::Hac {
        bandwidth: 2,
        kernel: HacKernel::Parzen,
    };
    let parzen = linear(&X, &Y, &model)?;
    assert!((parzen.covariance[0][0] - 0.46826719790965066).abs() < 1e-13);
    assert!((parzen.covariance[1][0] + 0.058925576009567424).abs() < 1e-13);
    model.periods = Some(vec![1, 1, 2, 3, 4, 5, 6, 7]);
    assert!(linear(&X, &Y, &model).is_err());
    model.periods = None;
    model.covariance = Covariance::Hac {
        bandwidth: 8,
        kernel: HacKernel::Bartlett,
    };
    assert!(linear(&X, &Y, &model).is_err());
    Ok(())
}

#[test]
fn wald_respects_linear_changes_of_basis_and_rejects_dependent_rows() -> Result<()> {
    let mut fit = linear(&X, &Y, &spec(Covariance::Classical))?;
    let joint = wald_test(&fit, &null())?;
    assert_eq!(joint.law, TestLaw::F);
    assert_eq!(joint.denominator_df, Some(6));
    assert!((joint.statistic - 16.465553235908136).abs() < 1e-11);
    assert!((joint.p_value - 0.003660694694901478).abs() < 1e-13);
    let mut rotated = WaldSpec {
        restrictions: vec![vec![1e120, 1e120], vec![1e-120, -1e-120]],
        targets: vec![1e120, -1e-120],
    };
    assert!((wald_test(&fit, &rotated)?.statistic - joint.statistic).abs() < 1e-10);
    rotated.restrictions[1][1] = 1e-120;
    assert!(wald_test(&fit, &rotated).is_err());
    fit.covariance[0].clear();
    assert!(wald_test(&fit, &null()).is_err());
    Ok(())
}

#[test]
fn breaks_agree_with_nested_model_and_bridge_references() -> Result<()> {
    let model = spec(Covariance::Classical);
    let chow = chow_test(&X, &Y, 4, &model)?;
    assert!((chow.statistic - 0.2362278244631187).abs() < 1e-13);
    assert!((chow.p_value - 0.799885635087016).abs() < 1e-13);
    assert!(chow_test(&X, &Y, 2, &model).is_err());
    assert!(chow_test(&X, &Y, usize::MAX, &model).is_err());
    let fit = linear(&X, &Y, &model)?;
    let cusum = cusum_test(&fit)?;
    assert!((cusum.statistic - 0.412137376874797).abs() < 1e-13);
    assert!((cusum.p_value - 0.9957371839499212).abs() < 1e-13);
    let exact = linear(&X, &X, &model)?;
    assert!(cusum_test(&exact).is_err());
    assert!(wald_test(&exact, &null()).is_err());
    let x: Vec<_> = (0..100).map(|i| (i % 10) as f64).collect();
    let y: Vec<_> = x
        .iter()
        .enumerate()
        .map(|(i, x)| x + if i >= 50 { 10. } else { 0. } + (i % 3) as f64 / 10.)
        .collect();
    assert!(chow_test(&x, &y, 50, &model)?.p_value < 1e-12);
    assert!(cusum_test(&linear(&x, &y, &model)?)?.p_value < 1e-12);
    Ok(())
}

#[test]
fn cusum_requires_a_centered_bridge_in_original_row_order() -> Result<()> {
    let mut model = spec(Covariance::Classical);
    model.names.clear();
    let mut fit = linear(&[], &[-1., 1.].repeat(50), &model)?;
    let actual = cusum_test(&fit)?;
    fit.residuals[0] += 2e-12;
    assert!((cusum_test(&fit)?.statistic - actual.statistic).abs() < 1e-11);
    fit.rows.swap(0, 1);
    assert!(cusum_test(&fit).is_err());
    fit.rows.swap(0, 1);
    fit.residuals.fill(1.);
    fit.rss = 100.;
    assert!(cusum_test(&fit).is_err());
    fit.residuals[0] = -1.;
    assert!(cusum_test(&fit).is_err());
    Ok(())
}

#[test]
fn rolling_uses_trailing_observations_without_compressing_dates() -> Result<()> {
    let periods = vec![-2, -1, 1, 4, 5, 6, 7, 8];
    let spec_rolling = RollingSpec {
        names: vec!["market".into()],
        intercept: true,
        level: 0.95,
        window: 4,
        periods: Some(periods.clone()),
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
    };
    let path = rolling_linear(&X, &Y, &spec_rolling)?;
    assert_eq!(path.end_periods, periods[3..]);
    assert!((path.coefficients[0][1] - 2.).abs() < 1e-13);
    assert!((path.coefficients[4][1] - 1.4).abs() < 1e-13);
    let mut model = spec(Covariance::Hac {
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
    });
    for i in 0..5 {
        model.periods = Some(periods[i..i + 4].to_vec());
        let local = linear(&X[i..i + 4], &Y[i..i + 4], &model)?;
        assert_eq!(path.std_errors[i], local.std_errors);
        assert_eq!(path.lower[i], local.lower);
    }
    let mut changed = Y;
    changed[7] = 200.;
    let revised = rolling_linear(&X, &changed, &spec_rolling)?;
    assert_eq!(path.coefficients[..4], revised.coefficients[..4]);
    Ok(())
}

#[test]
fn hac_serde_matches_nested_host_contract() -> Result<()> {
    let request = serde_json::json!({
        "names":["market"],"intercept":true,"level":0.95,
        "covariance":{"hac":{"bandwidth":2,"kernel":"bartlett"}}
    });
    let model: LinearSpec = serde_json::from_value(request.clone()).unwrap();
    let fit = linear(&X, &Y, &model)?;
    assert_eq!(
        serde_json::to_value(fit.method).unwrap(),
        request["covariance"]
    );
    Ok(())
}
