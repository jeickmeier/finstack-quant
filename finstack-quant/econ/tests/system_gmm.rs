//! Dynamic panel tests distinguish zero instruments from unavailable lags and check joint
//! weighting by issuer.
//! Fixed reference estimates and conventions in reference/system_gmm.R and reference/system_gmm.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{DynamicPanelSpec, SystemGmmSpec, system_gmm};

fn sample() -> SystemGmmSpec {
    SystemGmmSpec {
        panel: DynamicPanelSpec {
            entities: vec![
                1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 6, 6, 6,
                6, 6, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 11, 11, 11,
                11, 11, 12, 12, 12, 12, 12,
            ],
            periods: vec![
                1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3,
                4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1,
                2, 3, 4, 5,
            ],
            y: vec![
                2.0, 3.0, 7.0, 5.0, 8.0, 4.0, 7.0, 9.0, 6.0, 1.0, 9.0, 4.0, 1.0, 8.0, 5.0, 3.0,
                3.0, 0.0, 1.0, 4.0, 1.0, 5.0, 2.0, 3.0, 2.0, 7.0, 1.0, 4.0, 9.0, 8.0, 2.0, 5.0,
                2.0, 3.0, 8.0, 1.0, 9.0, 7.0, 8.0, 2.0, 5.0, 7.0, 3.0, 8.0, 0.0, 3.0, 4.0, 2.0,
                6.0, 8.0, 0.0, 2.0, 3.0, 5.0, 1.0, 9.0, 3.0, 5.0, 0.0, 7.0,
            ],
            names: vec![],
            x: vec![],
            min_lag: 2,
            max_lag: 4,
            two_step: true,
        },
        system: true,
        collapse: false,
        components: None,
        windmeijer: true,
    }
}

fn close(value: f64, expected: f64) {
    assert!((value - expected).abs() < 1e-10, "{value} vs {expected}");
}

fn corrected(value: Option<f64>, expected: f64) {
    // The external derivative used for these targets is a central difference.
    assert!(
        value.is_some_and(|x| (x - expected).abs() < 1e-8),
        "{value:?} vs {expected}"
    );
}

#[test]
fn five_period_difference_design_counts_genuine_zeros() -> Result<()> {
    let mut s = sample();
    s.system = false;
    let fit = system_gmm(&s)?;
    let labels: Vec<_> = fit
        .raw_instruments
        .iter()
        .map(|i| (i.period, i.lag))
        .collect();
    assert_eq!(
        labels,
        [
            (Some(3), Some(2)),
            (Some(4), Some(2)),
            (Some(4), Some(3)),
            (Some(5), Some(2)),
            (Some(5), Some(3)),
            (Some(5), Some(4))
        ]
    );
    assert_eq!(fit.estimate.instrument_rows, [12; 6]);
    assert!(fit.level_residuals.is_empty());
    close(fit.estimate.coefficients[0], -0.04725196370365916);
    corrected(fit.estimate.std_errors[0], 0.37856639423755434);
    s.collapse = true;
    let fit = system_gmm(&s)?;
    assert_eq!(fit.estimate.instrument_rows, [36, 24, 12]);
    assert_eq!(
        fit.estimate.instruments,
        ["level_y_2", "level_y_3", "level_y_4"]
    );
    close(fit.estimate.coefficients[0], -0.008790104888134493);
    corrected(fit.estimate.std_errors[0], 0.20246323341833705);
    Ok(())
}

#[test]
fn system_weights_and_joint_issuer_correction() -> Result<()> {
    let mut s = sample();
    let fit = system_gmm(&s)?;
    assert!(fit.windmeijer);
    assert_eq!(fit.raw_instruments.len(), 9);
    assert!(fit.raw_instruments[6].level);
    assert_eq!(fit.raw_instruments[6].period, Some(3));
    assert_eq!(fit.raw_instruments[6].lag, Some(1));
    assert_eq!(fit.estimate.instrument_rows, [12; 9]);
    assert_eq!(fit.estimate.df, 8);
    assert_eq!(fit.estimate.residuals.len(), 36);
    assert_eq!(fit.level_residuals.len(), 36);
    assert_eq!(fit.estimate.ar1.pairs, 24);
    assert_eq!(fit.estimate.ar2.pairs, 12);
    close(fit.estimate.coefficients[0], 0.2765367918608591);
    close(fit.estimate.hansen_j.unwrap(), 5.753748678287686);
    close(fit.estimate.p_value.unwrap(), 0.6747934811728681);
    close(fit.estimate.residuals[0], 3.723463208139141);
    close(fit.level_residuals[0], 6.170389624417423);
    corrected(fit.estimate.std_errors[0], 0.24594636224419006);
    corrected(fit.estimate.ar1.statistic, -1.7253798715811788);
    corrected(fit.estimate.ar2.statistic, 1.194079646007269);
    s.windmeijer = false;
    let efficient = system_gmm(&s)?;
    close(efficient.estimate.coefficients[0], 0.2765367918608591);
    close(
        efficient.estimate.std_errors[0].unwrap(),
        0.07131439197553678,
    );
    s.panel.two_step = false;
    let first = system_gmm(&s)?;
    close(first.estimate.coefficients[0], 0.3003615047068948);
    close(first.estimate.std_errors[0].unwrap(), 0.25700448017263805);
    assert_eq!(first.estimate.hansen_j, None);
    Ok(())
}

#[test]
fn collapsed_levels_and_component_loadings_match_dense_svd() -> Result<()> {
    let mut s = sample();
    s.collapse = true;
    let fit = system_gmm(&s)?;
    assert_eq!(fit.estimate.instrument_rows, [36, 24, 12, 36]);
    close(fit.estimate.coefficients[0], 0.1267776099043551);
    corrected(fit.estimate.std_errors[0], 0.3239033044615476);
    s.components = Some(2);
    let reduced = system_gmm(&s)?;
    assert_eq!(reduced.raw_instruments.len(), 4);
    assert_eq!(reduced.estimate.instrument_rows, [36, 36]);
    assert_eq!(reduced.estimate.df, 1);
    let loadings = reduced.loadings.unwrap();
    close(loadings[0][0], 0.02037484768507534);
    close(loadings[3][1], 0.04662524041201569);
    close(reduced.estimate.coefficients[0], 0.27757038644928456);
    close(reduced.estimate.hansen_j.unwrap(), 0.03528709237793511);
    corrected(reduced.estimate.std_errors[0], 0.28140960513151686);
    Ok(())
}

#[test]
fn gaps_reset_both_equations_and_calendar_support() -> Result<()> {
    let mut s = sample();
    s.panel.periods[..5].copy_from_slice(&[1, 2, 3, 5, 6]);
    let fit = system_gmm(&s)?;
    assert_eq!(
        fit.estimate.instrument_rows,
        [12, 11, 11, 11, 11, 11, 12, 11, 11]
    );
    assert_eq!(fit.estimate.ar1.pairs, 22);
    assert_eq!(fit.estimate.ar2.pairs, 11);
    assert_eq!(fit.level_residuals.len(), 34);
    assert_eq!(&fit.estimate.rows[..3], &[2, 7, 8]);
    Ok(())
}

#[test]
fn rejects_unsupported_lags_weighting_and_reduction() {
    let mut s = sample();
    s.panel.min_lag = 1;
    assert!(system_gmm(&s).is_err());
    s.panel.min_lag = 2;
    s.panel.max_lag = 5;
    assert!(system_gmm(&s).is_err());
    s.panel.max_lag = 4;
    s.panel.two_step = false;
    assert!(system_gmm(&s).is_err());
    s.windmeijer = false;
    // The date-3 singleton and three disjoint level columns have tied unit singular values.
    for n in [0, 4, 10] {
        s.components = Some(n);
        assert!(system_gmm(&s).is_err());
    }
}

#[test]
fn collapsed_difference_controls_match_archived_plm_pgmm() -> Result<()> {
    // Six-period public input for the archived plm 2.6-7 run in reference/dynamic_panel.R.
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../schemas/econ/1/dynamic_panel_spec.schema.json"
    ))
    .unwrap();
    let spec = SystemGmmSpec {
        panel: serde_json::from_value(schema["examples"][0].clone()).unwrap(),
        system: false,
        collapse: true,
        components: None,
        windmeijer: true,
    };
    let fit = system_gmm(&spec)?;
    assert_eq!(fit.estimate.instrument_rows, [48, 36, 24, 48]);
    close(fit.estimate.coefficients[0], 0.4188120801712403);
    close(fit.estimate.coefficients[1], 0.2637220407707732);
    close(fit.estimate.std_errors[0].unwrap(), 0.7695904150116253);
    close(fit.estimate.std_errors[1].unwrap(), 0.140196005844359);
    Ok(())
}

#[test]
fn separate_control_moments_in_levels_and_differences() -> Result<()> {
    let mut s = sample();
    s.collapse = true;
    s.windmeijer = false;
    s.panel.two_step = false;
    s.panel.names = vec!["growth".into()];
    s.panel.x = [0., 2., 1., 2., 3.].repeat(12);
    let fit = system_gmm(&s)?;
    assert_eq!(fit.estimate.instrument_rows, [36, 24, 12, 36, 36, 36]);
    assert!(!fit.raw_instruments[4].level);
    assert!(fit.raw_instruments[5].level);
    assert!(fit.raw_instruments[5].lag.is_none());
    close(fit.estimate.coefficients[0], 0.2742832685622259);
    close(fit.estimate.coefficients[1], 1.293060348880447);
    Ok(())
}

#[test]
fn sole_informative_issuer_withholds_the_lag_error() -> Result<()> {
    let spec = SystemGmmSpec {
        panel: DynamicPanelSpec {
            entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3],
            periods: vec![1, 2, 3, 1, 2, 3, 1, 2, 3],
            y: vec![1., 3., 4., 0., 1., 0., 0., 2., 3.],
            names: vec![],
            x: vec![],
            min_lag: 2,
            max_lag: 2,
            two_step: false,
        },
        system: false,
        collapse: false,
        components: None,
        windmeijer: false,
    };
    let fit = system_gmm(&spec)?;
    // Only issuer 1 has a nonzero instrument. Its differenced equation is 1 = 2b.
    close(fit.estimate.coefficients[0], 0.5);
    assert_eq!(fit.estimate.std_errors, [None]);
    assert!(fit.estimate.uncertainty_unavailable.is_some());
    Ok(())
}
