//! Generalized factor tests compare spectral reconstruction with time-domain recovery and
//! check missing release blocks.
//! R/LAPACK controls and exact subspace examples in reference/generalized_factors.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{DynamicRankSpec, GeneralizedFactorsSpec, generalized_factors};

fn panel() -> GeneralizedFactorsSpec {
    GeneralizedFactorsSpec {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        values: [
            [1., 5., 9., 2.],
            [3., 6., 8., 3.],
            [2., 2., 6., 1.],
            [4., 4., 2., 4.],
            [7., 3., 1., 7.],
            [8., 1., 3., 9.],
            [6., 8., 5., 6.],
            [5., 7., 7., 8.],
            [9., 5., 6., 4.],
            [7., 9., 4., 3.],
            [8., 10., 6., 7.],
            [12., 7., 1., 8.],
        ]
        .into_iter()
        .map(|row| row.map(Some).to_vec())
        .collect(),
        periods: Some(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
        rank: 2,
        static_rank: Some(2),
        bandwidth: 2,
        standardize: true,
        integrated: false,
        local_window: None,
        history: None,
        auto_window: None,
        cointegration: None,
        block_lags: None,
        band: Some([0.15, 0.25]),
        rank_test: Some(DynamicRankSpec {
            null_rank: 0,
            max_rank: 2,
            bin: 1,
            critical_value: Some(5.571169796130583),
            size: None,
        }),
        horizon: 2,
    }
}

fn close(x: f64, reference: f64) {
    assert!((x - reference).abs() < 2e-10, "{x} vs {reference}");
}

#[test]
fn spectra_rank_cycle_and_recovery_match_full_complex_dft() -> Result<()> {
    let fit = generalized_factors(&panel())?;
    assert_eq!(fit.n_obs, 12);
    assert_eq!(fit.min_overlap, 10);
    close(fit.common_share, 0.8812541984993394);
    close(fit.scales[2], 2.544056253745624);
    close(fit.spectrum[1].frequency, 0.2);
    close(fit.spectrum[1].eigenvalues[0], 2.697498619762459);
    close(fit.spectrum[1].projector_real[0][2], -0.245529629646799);
    close(fit.spectrum[1].projector_imag[0][2], 0.06812024621761212);
    close(fit.common_covariance[2][1], 0.2335602872174773);
    close(fit.common[3][1], 3.1214803725269133);
    close(fit.nowcasts[11][0], 11.10932842935679);
    close(fit.cycles[7][2], 1.6098602321163094);
    close(fit.coincident[11], 0.5905458522734506);
    close(fit.forecasts[0][0], 7.949542221127061);
    close(fit.forecasts[0][3], 6.983632477414213);
    close(fit.forecasts[1][1], 6.429724864608985);
    let test = fit.rank_test.expect("requested test");
    close(test.ratios[1], 1.700707656364278);
    close(test.statistic, 2.129038490853929);
    assert!(!test.reject);
    Ok(())
}

#[test]
fn ragged_release_and_missing_block_use_the_observed_subspace() -> Result<()> {
    let mut spec = panel();
    spec.values[2][1] = None;
    spec.values[3][1] = None;
    spec.values[4][1] = None;
    spec.values[10][0] = None;
    spec.values[11][0] = None;
    spec.values[11][3] = None;
    let fit = generalized_factors(&spec)?;
    close(fit.common_share, 0.8437047536613045);
    close(fit.completed[2][1], 7.04254160377236);
    close(fit.completed[11][0], 7.413857813027576);
    close(fit.completed[11][1], 7.);
    close(fit.completed[11][3], 6.669724732730916);
    close(fit.nowcasts[11][1], 7.026239787014774);
    close(fit.common[11][0], 7.938388419671373);
    // R and NumPy use the same five observed entries across the last two rows.
    close(fit.forecasts[0][0], 6.491706487079165);
    close(fit.forecasts[0][1], 5.81194240492931);
    close(fit.forecasts[0][2], 4.23277569612825);
    close(fit.forecasts[0][3], 7.107537940206452);
    close(fit.forecasts[1][0], 6.0574300532192);
    close(fit.forecasts[1][3], 5.496592194141585);
    spec.history = Some(1);
    spec.horizon = 1;
    spec.static_rank = None;
    let lagged = generalized_factors(&spec)?;
    close(lagged.completed[11][0], 7.617303859765409);
    close(lagged.completed[11][3], 6.853709399885084);
    close(lagged.forecasts[0][1], 6.619581720854741);
    close(lagged.band_nowcasts[11][2], -1.116388851162052);
    spec.history = Some(usize::MAX);
    assert!(generalized_factors(&spec).is_err());
    Ok(())
}

#[test]
fn pairwise_indefiniteness_is_measured_before_projection() -> Result<()> {
    let mut spec = panel();
    for i in [0, 4, 7, 8, 11] {
        spec.values[i][2] = None;
    }
    let fit = generalized_factors(&spec)?;
    close(fit.spectrum[0].clipped_mass, 0.2085282239098076);
    close(fit.common_share, 0.8650295182180132);
    spec.values[3][2] = None;
    assert!(generalized_factors(&spec).is_err());
    Ok(())
}

#[test]
fn integrated_levels_and_trailing_fits_have_distinct_anchors() -> Result<()> {
    let mut spec = panel();
    spec.integrated = true;
    let fit = generalized_factors(&spec)?;
    assert_eq!(fit.periods, [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    close(fit.nowcasts[8][1], 10.362361213920247);
    close(fit.common[10][0], 13.181488149941828);
    spec.values[0][1] = None;
    assert!(generalized_factors(&spec).is_err());

    let mut local = panel();
    local.local_window = Some(7);
    let fit = generalized_factors(&local)?;
    assert_eq!(fit.periods, [7, 8, 9, 10, 11, 12]);
    close(fit.nowcasts[0][1], 7.983899731872276);
    close(fit.nowcasts[5][1], 4.850364594659831);
    local.values[11][2] = Some(-100.);
    let revisited = generalized_factors(&local)?;
    close(revisited.nowcasts[0][1], 7.983899731872276);
    Ok(())
}

fn exact(y: [[f64; 2]; 7]) -> GeneralizedFactorsSpec {
    GeneralizedFactorsSpec {
        names: vec!["a".into(), "b".into()],
        values: y.into_iter().map(|r| r.map(Some).to_vec()).collect(),
        periods: None,
        rank: 1,
        bandwidth: 1,
        standardize: false,
        integrated: false,
        local_window: None,
        history: None,
        auto_window: None,
        cointegration: None,
        block_lags: None,
        band: None,
        static_rank: None,
        rank_test: None,
        horizon: 1,
    }
}

#[test]
fn rank_one_subspaces_rotate_and_singular_nowcasts_are_identified() -> Result<()> {
    let a = exact([
        [-1., -2.],
        [0., 0.],
        [1., 2.],
        [0., 0.],
        [-1., -2.],
        [0., 0.],
        [1., 2.],
    ]);
    let b = exact([
        [2., -1.],
        [0., 0.],
        [-2., 1.],
        [0., 0.],
        [2., -1.],
        [0., 0.],
        [-2., 1.],
    ]);
    let left = generalized_factors(&a)?;
    let right = generalized_factors(&b)?;
    close(left.common_share, 1.);
    close(left.common[2][0], 1.);
    close(left.spectrum[1].projector_real[0][0], 0.2);
    close(left.spectrum[1].projector_real[0][1], 0.4);
    close(right.spectrum[1].projector_real[0][0], 0.8);
    close(right.spectrum[1].projector_real[0][1], -0.4);
    close(right.common[2][0], -2.);
    close(right.nowcasts[6][1], 1.);
    close(right.forecasts[0][0], 0.);
    let mut deficient = a;
    deficient.static_rank = Some(2);
    assert!(generalized_factors(&deficient).is_err());
    Ok(())
}

#[test]
fn unidentified_boundaries_and_malformed_requests_fail() {
    let tie = exact([
        [1., 0.],
        [0., 0.],
        [-1., 0.],
        [0., 0.],
        [0., 1.],
        [0., 0.],
        [0., -1.],
    ]);
    assert!(generalized_factors(&tie).is_err());
    let mut spec = panel();
    spec.bandwidth = usize::MAX;
    assert!(generalized_factors(&spec).is_err());
    spec = panel();
    spec.periods = Some(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12]);
    assert!(generalized_factors(&spec).is_err());
    spec = panel();
    spec.band = Some([0.01, 0.05]);
    assert!(generalized_factors(&spec).is_err());
    spec = panel();
    spec.rank_test.as_mut().expect("test").bin = 0;
    assert!(generalized_factors(&spec).is_err());
    spec = panel();
    spec.values[11] = vec![None; 4];
    assert!(generalized_factors(&spec).is_err());
    spec = panel();
    spec.values[0][1] = Some(f64::NAN);
    assert!(generalized_factors(&spec).is_err());
}

#[test]
fn common_level_directions_and_structural_responses_match_r() -> Result<()> {
    use finstack_quant_econ::{AdfRegression, JohansenSpec};
    let mut spec = panel();
    spec.integrated = true;
    spec.bandwidth = 0;
    spec.rank_test = Some(DynamicRankSpec {
        null_rank: 0,
        max_rank: 2,
        bin: 1,
        critical_value: None,
        size: Some(0.05),
    });
    spec.cointegration = Some(JohansenSpec {
        names: vec!["d".into(), "b".into(), "a".into()],
        lags: 1,
        regression: AdfRegression::Constant,
    });
    spec.block_lags = Some(1);
    let fit = generalized_factors(&spec)?;
    assert_eq!(fit.bandwidth, 2);
    close(fit.rank_test.expect("rank").critical_value, 5.73);
    let system = fit.cointegration.expect("requested Johansen system");
    assert_eq!(system.n_obs, 10);
    assert_eq!(system.spec.names, ["d", "b", "a"]);
    close(system.eigenvalues[0], 0.7047425635150736);
    close(system.eigenvalues[2], 0.043782418350558);
    close(system.vectors[0][0], -0.5444818306638995);
    close(system.vectors[0][1], -0.6111460492876559);
    close(system.vectors[0][2], 1.);
    close(system.vectors[1][2], -0.3422785322886077);
    let model = fit.block_var.expect("requested structural fit");
    assert_eq!(model.blocks, [vec![0, 1, 2], vec![3, 0, 1]]);
    close(model.coefficients[3][0], 0.3216739423331474);
    close(model.spectral_radius, 0.5890446740681721);
    close(model.retained_share, 0.7875831140810152);
    close(model.shocks[0][0], -0.8046060083324794);
    close(model.responses[0][2][0], 2.695739825026241);
    close(model.responses[2][3][1], 0.00732842299786197);
    spec.integrated = false;
    assert!(generalized_factors(&spec).is_err());
    spec.integrated = true;
    spec.cointegration.as_mut().expect("system").names[0] = "missing".into();
    assert!(generalized_factors(&spec).is_err());
    Ok(())
}

#[test]
fn block_lags_and_singular_shocks_use_ordered_spectral_covariances() -> Result<()> {
    let mut spec = panel();
    spec.block_lags = Some(1);
    let model = generalized_factors(&spec)?
        .block_var
        .expect("requested VAR");
    close(model.coefficients[0][1], 0.4611232165091786);
    close(model.coefficients[3][2], 0.);
    close(model.shocks[0][1], -1.074438930019267);
    close(model.responses[1][0][1], 0.8867447104295335);
    close(model.responses[2][3][0], 0.0560025546264733);
    spec.block_lags = Some(2);
    let model = generalized_factors(&spec)?.block_var.expect("two lags");
    assert_eq!(model.shocks.len(), 10);
    close(model.spectral_radius, 0.96922009741807);
    close(model.coefficients[3][7], -0.9393875972390925);
    close(model.responses[0][2][1], -0.6534760635969636);
    close(model.responses[2][3][1], 1.7732483965505665);
    spec.block_lags = Some(3);
    assert!(generalized_factors(&spec).is_err());
    spec.block_lags = Some(0);
    assert!(generalized_factors(&spec).is_err());
    let mut singular = exact([
        [-1., -2.],
        [0., 0.],
        [1., 2.],
        [0., 0.],
        [-1., -2.],
        [0., 0.],
        [1., 2.],
    ]);
    singular.bandwidth = 0;
    assert_eq!(generalized_factors(&singular)?.bandwidth, 2);
    singular.block_lags = Some(1);
    assert!(generalized_factors(&singular).is_err());
    Ok(())
}
