//! Dynamic panel tests check instrument blocks and preserve whole issuer histories in
//! bootstrap re-estimation.
//! Fixed independent dense-design and vertex controls in reference/panel_var.R.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    PanelCausalitySpec, PanelVarCriterion, PanelVarData, PanelVarModel, PanelVarSpec,
    PanelVarTransform, QuantileVarSpec, panel_causality, panel_var, quantile_var,
};

fn sample() -> PanelVarData {
    serde_json::from_str(include_str!("data/panel_var.json")).unwrap()
}

fn panel() -> PanelVarSpec {
    PanelVarSpec {
        panel: sample(),
        transform: PanelVarTransform::Fd,
        system: true,
        collapse: true,
        two_step: true,
        windmeijer: true,
        models: vec![PanelVarModel {
            lags: 1,
            min_lag: 2,
            max_lag: 3,
        }],
        selection: PanelVarCriterion::Bic,
        horizon: 3,
        bootstrap: vec![],
    }
}

fn close(actual: f64, target: f64) {
    assert!((actual - target).abs() < 2e-9, "{actual} vs {target}");
}

fn corrected(actual: Option<f64>, target: f64) {
    assert!(
        actual.is_some_and(|x| (x - target).abs() < 2e-7),
        "{actual:?} vs {target}"
    );
}

#[test]
fn instrument_blocks_and_joint_issuer_weighting() -> Result<()> {
    let fit = panel_var(&panel())?;
    assert_eq!(fit.n_obs, 64);
    assert_eq!(fit.instrument_matrix.len(), 128);
    assert_eq!(fit.instrument_matrix[0], [-5., 0., 0., 0., 0., 0.]);
    assert_eq!(fit.instrument_matrix[1], [-1., 5., -5., 0., 0., 0.]);
    assert_eq!(fit.instrument_matrix[8], [0., 0., 0., 0., 4., 5.]);
    let eq = &fit.equations[0];
    assert_eq!(eq.instrument_rows, [64, 64, 56, 56, 64, 64]);
    assert_eq!(eq.df, 4);
    close(eq.coefficients[0], -0.1344747075052758);
    close(eq.coefficients[1], 0.148472480856548);
    close(eq.hansen_j.unwrap(), 6.713887298831157);
    corrected(eq.std_errors[0], 0.1946499847461611);
    corrected(eq.std_errors[1], 0.3041689658369149);
    assert_eq!(eq.ar1.pairs, 56);
    assert_eq!(eq.ar2.pairs, 48);
    corrected(eq.ar1.statistic, -1.7837740482120454);
    corrected(eq.ar2.statistic, -0.6069920359923514);
    corrected(fit.granger[0].statistic, 0.2382660297708487);
    corrected(fit.granger[1].statistic, 3.288792081804905);
    Ok(())
}

#[test]
fn bootstrap_and_fevd_reestimate_complete_issuer_copies() -> Result<()> {
    let mut s = panel();
    s.bootstrap = vec![vec![1, 1, 3, 4, 5, 6, 7, 8]];
    let fit = panel_var(&s)?;
    assert!(fit.stable);
    close(fit.covariance[0][0], 12.315977336987542);
    close(fit.irf[2], -0.6681740564911256);
    close(fit.irf[4], -0.5711327030565085);
    close(fit.generalized[1], -0.7159786413335667);
    close(fit.fevd[5], 0.01760917645852924);
    close(fit.bootstrap_irf[0][4], -0.5626989700229953);
    close(fit.bootstrap_fevd[0][5], 0.03813589557277053);
    Ok(())
}

#[test]
fn first_differences_and_orthogonal_deviations_use_distinct_noise_weights() -> Result<()> {
    let mut s = panel();
    s.system = false;
    s.two_step = false;
    s.windmeijer = false;
    let diff = panel_var(&s)?;
    assert_eq!(diff.equations[0].hansen_j, None);
    assert_eq!(diff.scores[0].bic, None);
    close(diff.equations[0].coefficients[0], -0.1129124988992603);
    s.transform = PanelVarTransform::Fod;
    let fod = panel_var(&s)?;
    close(fod.equations[0].coefficients[0], -0.1467702574631387);
    close(fod.equations[1].coefficients[1], -0.09038647811352955);
    s.system = true;
    s.two_step = true;
    s.windmeijer = true;
    let system = panel_var(&s)?;
    close(system.equations[0].coefficients[0], -0.1311713493213636);
    corrected(system.equations[0].ar1.statistic, -1.8344648662106509);
    corrected(system.equations[0].ar2.statistic, -0.6241939424128027);
    Ok(())
}

#[test]
fn compare_candidate_lags_on_common_dates() -> Result<()> {
    let mut s = panel();
    s.models.push(PanelVarModel {
        lags: 2,
        min_lag: 2,
        max_lag: 3,
    });
    let fit = panel_var(&s)?;
    assert_eq!(fit.n_obs, 56);
    assert_eq!(fit.selected, 0);
    assert_eq!(fit.scores[0].df, 8);
    assert_eq!(fit.scores[1].df, 4);
    close(fit.scores[0].bic.unwrap(), -5.236425294285162);
    close(fit.scores[1].bic.unwrap(), -4.005019982503789);
    close(fit.equations[0].coefficients[0], -0.2371493848010611);
    Ok(())
}

#[test]
fn calendar_gaps_restart_lags_and_helmert_means() -> Result<()> {
    let mut s = panel();
    s.transform = PanelVarTransform::Fod;
    s.panel.periods[5..10].copy_from_slice(&[7, 8, 9, 10, 11]);
    let fit = panel_var(&s)?;
    assert_eq!(fit.n_obs, 62);
    assert_eq!(&fit.equations[0].rows[..6], &[2, 3, 4, 7, 8, 9]);
    assert_eq!(fit.equations[0].ar1.pairs, 53);
    assert_eq!(fit.equations[0].ar2.pairs, 44);
    Ok(())
}

#[test]
fn unsupported_instruments_and_resamples_fail_closed() {
    let mut s = panel();
    s.collapse = false;
    assert!(panel_var(&s).is_err());
    s.collapse = true;
    s.models[0].max_lag = 10;
    assert!(panel_var(&s).is_err());
    s.models[0].max_lag = 3;
    s.bootstrap = vec![vec![1, 2, 3, 4, 5, 6, 7, 9]];
    assert!(panel_var(&s).is_err());
    s.bootstrap = vec![vec![1; 8]];
    assert!(panel_var(&s).is_err());
    s.bootstrap = vec![];
    s.horizon = usize::MAX;
    assert!(panel_var(&s).is_err());
}

#[test]
fn heterogeneous_granger_uses_finite_time_moments() -> Result<()> {
    let mut s = PanelCausalitySpec {
        panel: sample(),
        lags: 1,
        cause: "a".into(),
        response: "b".into(),
    };
    let fit = panel_causality(&s)?;
    close(fit.wald[0], 1.1049921787038524);
    close(fit.w_bar, 3.286344034453574);
    close(fit.z_bar.unwrap(), 4.572688068907148);
    close(fit.z_tilde, 1.506377555607358);
    s.panel.entities.pop();
    s.panel.periods.pop();
    s.panel.values.pop();
    assert_eq!(panel_causality(&s)?.z_bar, None);
    s.panel.periods[9] = 11;
    assert!(panel_causality(&s).is_err());
    Ok(())
}

fn qr_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-6, "{actual} vs {expected}");
}

#[test]
fn recursive_quantile_paths_preserve_crossings_and_order_dependence() -> Result<()> {
    let data = sample();
    let mut s = QuantileVarSpec {
        names: data.names,
        values: data.values[..10].to_vec(),
        lags: 1,
        quantiles: vec![0.25, 0.5, 0.75],
        horizon: 3,
    };
    let fit = quantile_var(&s)?;
    assert_eq!(fit.n_obs, 9);
    assert_eq!(fit.crossings, 3);
    qr_close(fit.paths[0].irf[2], 0.9419795221843005);
    qr_close(fit.paths[1].irf[2], 0.8054054054054054);
    qr_close(fit.paths[1].irf[4], 0.89009009009009);
    qr_close(fit.paths[1].forecasts[0][1], 1.667181467181467);
    qr_close(fit.paths[2].irf[2], 0.36);
    s.names.reverse();
    for row in &mut s.values {
        row.reverse();
    }
    s.quantiles = vec![0.5];
    let reverse = quantile_var(&s)?;
    qr_close(reverse.paths[0].irf[2], 1.088235294117647);
    qr_close(reverse.paths[0].irf[4], -0.7313195548489668);
    s.quantiles = vec![0.75, 0.25];
    assert!(quantile_var(&s).is_err());
    Ok(())
}

#[test]
fn uncollapsed_two_date_layout_matches_explicit_blocks() -> Result<()> {
    let mut s = panel();
    s.collapse = false;
    s.system = false;
    s.two_step = false;
    s.windmeijer = false;
    let mut index = 0;
    s.panel.entities.retain(|_| {
        let keep = index % 10 < 4;
        index += 1;
        keep
    });
    s.panel.periods.retain(|p| *p <= 4);
    let mut index = 0;
    s.panel.values.retain(|_| {
        let keep = index % 10 < 4;
        index += 1;
        keep
    });
    let fit = panel_var(&s)?;
    assert_eq!(fit.instrument_matrix[0], [-5., 0., 0., 0., 0., 0.]);
    assert_eq!(fit.instrument_matrix[1], [0., 0., -1., 5., -5., 0.]);
    assert_eq!(fit.equations[0].instrument_rows, [8; 6]);
    close(fit.equations[0].coefficients[0], -0.3351837109247991);
    close(fit.equations[1].coefficients[1], -0.5688919918254493);
    Ok(())
}
