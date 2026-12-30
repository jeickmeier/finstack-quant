//! Panel covariance tests preserve calendar gaps after absorption and restrict residual
//! moments to overlapping observations.
//! Dense matrix references prepared in base R 4.6.1. See reference/panel_errors.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    HacKernel, PanelAr, PanelCovariance, PanelErrorsSpec, PanelIndex, PanelIvMethod, PanelIvSpec,
    panel_errors, panel_iv,
};

const TOLERANCE: f64 = 2e-10;

fn short() -> PanelErrorsSpec {
    PanelErrorsSpec {
        x: vec![1., 3., 4., 2., 3., 7., 4., 7., 8.],
        y: vec![1., 4., 3., 3., 6., 7., 8., 12., 14.],
        names: vec!["x".into()],
        panel: PanelIndex {
            entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3],
            periods: vec![1, 2, 4, 1, 2, 4, 1, 2, 4],
            time_effects: false,
        },
        intercept: true,
        within: false,
        ar: PanelAr::None,
        covariance: PanelCovariance::DriscollKraay {
            bandwidth: 1,
            kernel: HacKernel::Bartlett,
        },
    }
}

fn gaps() -> PanelErrorsSpec {
    PanelErrorsSpec {
        x: vec![1., 3., 4., 3., 2., 3., 7., 5., 4., 7., 8., 6.],
        y: vec![1., 4., 3., 6., 3., 6., 7., 11., 8., 12., 14., 8.],
        names: vec!["x".into()],
        panel: PanelIndex {
            entities: vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3],
            periods: vec![1, 2, 3, 5, 1, 2, 3, 4, 1, 2, 4, 5],
            time_effects: false,
        },
        intercept: true,
        within: false,
        ar: PanelAr::None,
        covariance: PanelCovariance::Pairwise,
    }
}

#[test]
fn date_scores_preserve_calendar_gaps_after_absorption() -> Result<()> {
    let mut spec = short();
    let fit = panel_errors(&spec)?;
    assert_eq!(fit.lag_counts, [3, 1]);
    assert_eq!(fit.pair_counts, [1, 1, 1]);
    assert!((fit.coefficients[1] - 1.5555555555555558).abs() < TOLERANCE);
    assert!((fit.covariance[0][1] - 0.02180776240918541).abs() < TOLERANCE);
    assert!((fit.covariance[1][1] - 0.003092373494894022).abs() < TOLERANCE);
    spec.intercept = false;
    spec.within = true;
    let within = panel_errors(&spec)?;
    assert_eq!(within.lag_counts, [3, 1]);
    assert_eq!(within.absorption.map(|p| p.absorbed_rank), Some(3));
    assert!((within.coefficients[0] - 0.926829268292683).abs() < TOLERANCE);
    assert!((within.covariance[0][0] - 0.02550923450355494).abs() < TOLERANCE);
    Ok(())
}

#[test]
fn overlap_controls_residual_moments_and_keeps_the_estimation_sample() -> Result<()> {
    let mut spec = gaps();
    let pair = panel_errors(&spec)?;
    assert_eq!(pair.overlap, [[4, 3, 3], [3, 4, 3], [3, 3, 4]]);
    assert!((pair.covariance[1][1] - 0.1006278767818246).abs() < TOLERANCE);
    spec.covariance = PanelCovariance::Casewise;
    let complete = panel_errors(&spec)?;
    assert_eq!(complete.overlap, [[2, 2, 2], [2, 2, 2], [2, 2, 2]]);
    assert_eq!(complete.rows.len(), 12);
    assert!((complete.coefficients[1] - 1.519685039370079).abs() < TOLERANCE);
    assert!((complete.covariance[1][1] - 0.02502063503972004).abs() < TOLERANCE);
    spec.panel.periods = vec![1, 2, 3, 5, 1, 2, 3, 4, 1, 6, 7, 8];
    assert!(panel_errors(&spec).is_err());
    spec.covariance = PanelCovariance::Pairwise;
    assert!(panel_errors(&spec).is_err());
    Ok(())
}

#[test]
fn prais_winsten_scales_each_run_start_including_the_intercept() -> Result<()> {
    let mut spec = gaps();
    spec.ar = PanelAr::Common;
    let fit = panel_errors(&spec)?;
    assert_eq!(fit.pair_counts, [2, 3, 2]);
    assert!((fit.rho[0] + 0.6260113045929944).abs() < TOLERANCE);
    assert!((fit.coefficients[0] + 0.7007679209646718).abs() < TOLERANCE);
    assert!((fit.covariance[1][1] - 0.05804661778287061).abs() < TOLERANCE);
    spec.ar = PanelAr::Individual;
    assert!(panel_errors(&spec).is_err());
    spec.y = vec![4., 4., 5., 5., 1., 6., 11., 8., 4., 12., 18., 10.];
    let individual = panel_errors(&spec)?;
    assert!((individual.rho[0] + 0.0899221453287196).abs() < TOLERANCE);
    assert!((individual.rho[1] + 0.5545786299090516).abs() < TOLERANCE);
    assert!((individual.rho[2] + 0.03068006859517592).abs() < TOLERANCE);
    assert!((individual.coefficients[1] - 1.945362954498589).abs() < TOLERANCE);
    assert!((individual.covariance[1][1] - 0.05622988424255981).abs() < TOLERANCE);
    Ok(())
}

#[test]
fn instrument_changes_match_exact_consecutive_outcomes() -> Result<()> {
    let data = short();
    let mut spec = PanelIvSpec {
        x: data.x,
        y: data.y,
        names: data.names,
        panel: data.panel,
        z: vec![1., 2., 3., 1., 3., 7., 2., 5., 9.],
        instruments: vec!["z".into()],
        endogenous: vec!["x".into()],
        invariant: vec![],
        intercept: false,
        method: PanelIvMethod::FirstDifference,
        variance_ratio: None,
    };
    let fit = panel_iv(&spec)?;
    assert_eq!(fit.rows, [1, 4, 7]);
    assert_eq!(fit.pair_counts, [1, 1, 1]);
    assert!((fit.coefficients[0] - 1.6153846153846154).abs() < TOLERANCE);
    assert!((fit.covariance[0][0] - 0.125730891775498).abs() < TOLERANCE);
    spec.intercept = true;
    assert!(panel_iv(&spec).is_err());
    spec.intercept = false;
    spec.panel.periods = vec![1, 3, 5, 1, 3, 5, 1, 3, 5];
    assert!(panel_iv(&spec).is_err());
    Ok(())
}

fn levels() -> PanelIvSpec {
    PanelIvSpec {
        x: vec![
            1., 0., 0., 1., 3., 2., 0., 1., 4., 5., 0., 1., 2., 2., 2., 1., 3., 1., 2., 1., 7., 5.,
            2., 1., 4., 4., 3., 0., 7., 3., 3., 0., 8., 8., 4., 1., 6., 3., 4., 1., 7., 1., 4., 1.,
            2., 0., 1., 0., 5., 1., 1., 0., 6., 2., 1., 0., 1., 3., 2., 1., 0., 3., 2., 1., 3., 4.,
            2., 1.,
        ],
        y: vec![
            1., 4., 3., 3., 6., 7., 8., 12., 14., 8., 12., 6., 9., 11., -1., 2., 5.,
        ],
        names: vec!["d".into(), "x".into(), "h".into(), "v".into()],
        z: vec![],
        instruments: vec![],
        endogenous: vec!["d".into(), "h".into()],
        invariant: vec!["h".into(), "v".into()],
        panel: PanelIndex {
            entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6],
            periods: vec![1, 2, 3, 1, 2, 3, 1, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3],
            time_effects: false,
        },
        intercept: true,
        method: PanelIvMethod::HausmanTaylor,
        variance_ratio: Some(0.75),
    }
}

#[test]
fn hausman_taylor_uses_varying_exogenous_means_to_identify_fixed_endogeneity() -> Result<()> {
    let mut spec = levels();
    let fit = panel_iv(&spec)?;
    assert_eq!(fit.names, ["intercept", "d", "x", "h", "v"]);
    assert_eq!(fit.instruments, ["within::d", "within::x"]);
    assert_eq!(fit.instrument_rank, 5);
    assert_eq!(fit.first_stage_rank, 2);
    assert_eq!(fit.first_stage[0].treatment, "d");
    assert_eq!(fit.first_stage[1].treatment, "h");
    assert!((fit.coefficients[0] - 2.8223674322682726).abs() < TOLERANCE);
    assert!((fit.coefficients[1] - 1.0980944712828777).abs() < TOLERANCE);
    assert!((fit.coefficients[3] - 0.6296000602687586).abs() < TOLERANCE);
    assert!((fit.covariance[3][1] + 0.0409705468411074).abs() < TOLERANCE);
    assert!((fit.covariance[3][3] - 0.1154484872929322).abs() < TOLERANCE);
    spec.endogenous.push("v".into());
    assert!(panel_iv(&spec).is_err());
    spec.endogenous = vec!["d".into(), "h".into()];
    spec.invariant = vec!["h".into()];
    assert!(panel_iv(&spec).is_err());
    Ok(())
}

#[test]
fn error_components_scale_between_instruments_by_unit_length() -> Result<()> {
    let mut spec = levels();
    spec.method = PanelIvMethod::ErrorComponents;
    spec.endogenous = vec!["d".into()];
    spec.z = vec![
        2., 1., 4., 3., 2., 8., 5., 6., 6., 4., 5., 1., 3., 4., 2., 0., 4.,
    ];
    spec.instruments = vec!["z".into()];
    let fit = panel_iv(&spec)?;
    assert_eq!(fit.instruments, ["within::x", "within::z", "between::z"]);
    assert_eq!(fit.instrument_rank, 7);
    assert_eq!(fit.first_stage_rank, 1);
    assert!((fit.coefficients[1] - 0.8905184953072808).abs() < TOLERANCE);
    assert!((fit.coefficients[3] - 0.9836213782536568).abs() < TOLERANCE);
    assert!((fit.covariance[3][1] + 0.07991735808215335).abs() < TOLERANCE);
    spec.variance_ratio = None;
    spec.y = vec![
        3., 6., 5., -2., 1., 2., 10., 14., 12., 6., 10., 10., 13., 15., 2., 5., 8.,
    ];
    let feasible = panel_iv(&spec)?;
    assert!(
        feasible
            .variance_ratio
            .is_some_and(|v| (v - 0.6477574953254972).abs() < TOLERANCE)
    );
    assert!((feasible.coefficients[1] - 0.2700707589142139).abs() < TOLERANCE);
    assert!((feasible.covariance[3][3] - 0.5561462412085459).abs() < TOLERANCE);
    Ok(())
}

#[test]
fn unsupported_panel_requests_fail_before_allocating_lag_windows() {
    let mut spec = short();
    spec.covariance = PanelCovariance::DriscollKraay {
        bandwidth: usize::MAX,
        kernel: HacKernel::Parzen,
    };
    assert!(panel_errors(&spec).is_err());
    spec.covariance = PanelCovariance::Pairwise;
    spec.panel.periods = vec![1, 1, 4, 1, 2, 4, 1, 2, 4];
    assert!(panel_errors(&spec).is_err());

    let mut iv = levels();
    iv.variance_ratio = Some(-1.);
    assert!(panel_iv(&iv).is_err());
    iv.variance_ratio = Some(f64::MAX);
    assert!(panel_iv(&iv).is_err());
    iv.variance_ratio = Some(1.);
    iv.endogenous.push("d".into());
    assert!(panel_iv(&iv).is_err());
}

#[test]
fn complete_pcse_and_ragged_calendar_windows_match_dense_weights() -> Result<()> {
    let mut balanced = short();
    balanced.covariance = PanelCovariance::Casewise;
    let complete = panel_errors(&balanced)?;
    assert!((complete.covariance[1][1] - 0.1014136564548088).abs() < TOLERANCE);
    let mut uneven = gaps();
    uneven.covariance = PanelCovariance::DriscollKraay {
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
    };
    let bartlett = panel_errors(&uneven)?;
    assert_eq!(bartlett.lag_counts, [5, 4]);
    assert!((bartlett.covariance[1][1] - 0.01728965202861895).abs() < TOLERANCE);
    uneven.covariance = PanelCovariance::DriscollKraay {
        bandwidth: 2,
        kernel: HacKernel::Parzen,
    };
    let parzen = panel_errors(&uneven)?;
    assert_eq!(parzen.lag_counts, [5, 4, 3]);
    assert!((parzen.covariance[1][1] - 0.01453842800218719).abs() < TOLERANCE);
    Ok(())
}

#[test]
fn grunfeld_within_matches_published_plm_driscoll_kraay()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let data: finstack_quant_econ::StaticPanelData =
        serde_json::from_str(include_str!("data/static_panel_grunfeld.json"))?;
    let spec = PanelErrorsSpec {
        x: data.x.into_iter().flatten().collect(),
        y: data.y,
        names: data.names,
        panel: PanelIndex {
            entities: data.entities,
            periods: data.periods,
            time_effects: false,
        },
        intercept: false,
        within: true,
        ar: PanelAr::None,
        covariance: PanelCovariance::DriscollKraay {
            bandwidth: 2,
            kernel: HacKernel::Bartlett,
        },
    };
    let fit = panel_errors(&spec)?;
    assert_eq!(fit.names, ["value", "capital"]);
    assert_eq!(fit.rows.len(), 200);
    assert_eq!(fit.lag_counts, [20, 19, 18]);
    // Half a unit of the final printed decimal in the external plm table.
    assert!((fit.coefficients[0] - 0.110124).abs() < 5e-7);
    assert!((fit.coefficients[1] - 0.310065).abs() < 5e-7);
    assert!((fit.std_errors[0] - 0.017686).abs() < 5e-7);
    assert!((fit.std_errors[1] - 0.034820).abs() < 5e-7);
    Ok(())
}
