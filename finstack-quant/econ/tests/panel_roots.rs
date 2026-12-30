//! Panel unit root tests compare pooled and mean-group statistics while retaining the
//! stationary null for Hadri.
//! Independent controls and predeclared Monte Carlo size bands in reference/panel_roots.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    AdfRegression, PanelRootMethod, PanelRootNull, PanelRootReference, PanelRootSpec,
    PanelRootTail, panel_roots,
};

fn example(method: PanelRootMethod) -> PanelRootSpec {
    PanelRootSpec {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        periods: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        levels: vec![
            vec![1., 3., 2., 4., 7., 8., 6., 5., 9., 7., 8., 12.],
            vec![5., 6., 2., 4., 3., 1., 8., 7., 5., 9., 10., 7.],
            vec![9., 8., 6., 2., 1., 3., 5., 7., 6., 4., 6., 1.],
            vec![2., 3., 1., 4., 7., 9., 6., 8., 4., 3., 7., 8.],
        ],
        method,
        regression: AdfRegression::Constant,
        lags: 0,
        factors: 0,
        replications: 39,
        seed: 123,
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-10, "{actual} vs {expected}");
}

#[test]
fn pooled_and_mean_group_tests_match_external_regressions() -> Result<()> {
    for (method, expected) in [
        (PanelRootMethod::Llc, -3.610627092695954),
        (PanelRootMethod::Ips, -1.67634374112425),
        (PanelRootMethod::Breitung, -0.2627541876895734),
        (PanelRootMethod::Fisher, 7.1939820422456595),
        (PanelRootMethod::Cips, -1.788920573451452),
    ] {
        let spec = example(method);
        let fit = panel_roots(&spec)?;
        assert_eq!(fit.names, spec.names);
        assert_eq!(fit.periods, [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(fit.n_obs, 11);
        assert_eq!(fit.null, PanelRootNull::UnitRoots);
        assert_eq!(
            fit.tail,
            if method == PanelRootMethod::Fisher {
                PanelRootTail::Upper
            } else {
                PanelRootTail::Lower
            }
        );
        close(fit.statistic, expected);
        close(fit.calibration.resolution, 0.025);
        assert!((0.025..=1.0).contains(&fit.p_value));
        assert_eq!(fit.calibration.replications, 39);
        if method == PanelRootMethod::Ips {
            assert_eq!(fit.calibration.exceedances, 11);
            close(fit.p_value, 0.3);
            close(fit.calibration.null_mean, -1.4081043080863818);
            close(fit.calibration.null_std, 0.5184732001037908);
            close(fit.calibration.critical_5pct, -2.366553530747254);
        }
        if method == PanelRootMethod::Cips {
            assert_eq!(
                fit.calibration.reference,
                PanelRootReference::CorrelatedWalks
            );
            close(fit.unit_statistics[1], -2.762690658829633);
        }
    }
    Ok(())
}

#[test]
fn hadri_uses_the_stationary_null_and_all_dates() -> Result<()> {
    let spec = example(PanelRootMethod::Hadri);
    let fit = panel_roots(&spec)?;
    assert_eq!(fit.null, PanelRootNull::Stationarity);
    assert_eq!(fit.tail, PanelRootTail::Upper);
    assert_eq!(fit.periods, spec.periods);
    assert_eq!(
        fit.calibration.reference,
        PanelRootReference::IndependentLevels
    );
    close(fit.statistic, 0.5241484112947763);
    close(fit.unit_statistics[0], 0.8825757575757576);
    Ok(())
}

#[test]
fn common_factor_and_idiosyncratic_tests_match_independent_svd() -> Result<()> {
    let mut spec = example(PanelRootMethod::Panic);
    spec.factors = 1;
    let panic_fit = panel_roots(&spec)?;
    assert_eq!(panic_fit.null, PanelRootNull::IdiosyncraticUnitRoots);
    assert_eq!(panic_fit.tail, PanelRootTail::Upper);
    assert_eq!(panic_fit.n_obs, 10);
    assert_eq!(panic_fit.loadings.len(), 4);
    assert_eq!(
        panic_fit.calibration.reference,
        PanelRootReference::CorrelatedWalks
    );
    close(panic_fit.statistic, -0.7765531445318357);
    close(panic_fit.unit_statistics[0], 0.6099579565488378);
    close(panic_fit.factor_tests[0].statistic, -2.354103715724983);
    spec.method = PanelRootMethod::MoonPerron;
    let mp = panel_roots(&spec)?;
    assert_eq!(mp.n_obs, 11);
    assert_eq!(mp.tail, PanelRootTail::Lower);
    close(mp.statistic, -0.4739960829347341);
    close(mp.moon_perron_ta.unwrap(), -0.5459819609026139);
    spec.lags = 1;
    close(panel_roots(&spec)?.statistic, -0.4832868782549003);
    Ok(())
}

#[test]
fn prewhitening_and_forward_transforms_retain_the_right_dates() -> Result<()> {
    let mut spec = example(PanelRootMethod::Cips);
    spec.lags = 1;
    spec.regression = AdfRegression::Trend;
    let cips = panel_roots(&spec)?;
    close(cips.statistic, -3.181476606987861);
    assert_eq!(cips.periods, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    spec.method = PanelRootMethod::Breitung;
    let breitung = panel_roots(&spec)?;
    close(breitung.statistic, -0.8327023713360915);
    assert_eq!(breitung.periods, [3, 4, 5, 6, 7, 8, 9, 10, 11]);
    Ok(())
}

#[test]
fn rejects_incomplete_samples_and_unidentified_transformations() {
    let mut spec = example(PanelRootMethod::Ips);
    spec.levels[2].pop();
    assert!(panel_roots(&spec).is_err());
    let mut spec = example(PanelRootMethod::Hadri);
    spec.periods[11] = 13;
    assert!(panel_roots(&spec).is_err());
    spec.periods[11] = 12;
    spec.regression = AdfRegression::None;
    assert!(panel_roots(&spec).is_err());
    let mut spec = example(PanelRootMethod::MoonPerron);
    assert!(panel_roots(&spec).is_err());
    spec.factors = 4;
    assert!(panel_roots(&spec).is_err());
    spec.factors = 1;
    spec.levels = vec![spec.levels[0].clone(); 4];
    assert!(panel_roots(&spec).is_err());
    let mut spec = example(PanelRootMethod::Cips);
    spec.lags = usize::MAX;
    assert!(panel_roots(&spec).is_err());
    spec.lags = 0;
    spec.replications = usize::MAX;
    assert!(panel_roots(&spec).is_err());
    spec.replications = 18;
    assert!(panel_roots(&spec).is_err());
}

#[test]
fn independent_null_panels_fall_inside_predeclared_binomial_bands() -> Result<()> {
    let inputs = include_str!("data/panel_roots.csv");
    assert_eq!(inputs.lines().count(), 256);
    let mut ips = 0;
    let mut hadri = 0;
    for (row, seed) in inputs.lines().zip(9000..9256) {
        let data = row
            .split(',')
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(data.len(), 48);
        let mut spec = PanelRootSpec {
            names: vec!["a".into(), "b".into(), "c".into()],
            periods: vec![1, 2, 3, 4, 5, 6, 7, 8],
            levels: data[..24]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|unit| unit.to_vec())
                .collect(),
            method: PanelRootMethod::Ips,
            regression: AdfRegression::Constant,
            lags: 0,
            factors: 0,
            replications: 39,
            seed,
        };
        if panel_roots(&spec)?.p_value <= 0.05 {
            ips += 1;
        }
        spec.method = PanelRootMethod::Hadri;
        spec.levels = data[24..]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|unit| unit.to_vec())
            .collect();
        if panel_roots(&spec)?.p_value <= 0.05 {
            hadri += 1;
        }
    }
    // R qbinom(c(0.0005, 0.9995), 256, 0.05).
    assert!((3..=26).contains(&ips), "IPS rejections {ips}");
    assert!((3..=26).contains(&hadri), "Hadri rejections {hadri}");
    // Independent NumPy and statsmodels replay of the same controls.
    assert_eq!((ips, hadri), (13, 11));
    Ok(())
}
