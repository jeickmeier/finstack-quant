//! Factor selection tests check when a rolling pilot can use observations and how the
//! numerical rank constrains selection.
//! Independent R controls and tabulation in reference/factor_selection.md.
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
        bandwidth: 0,
        standardize: true,
        integrated: false,
        local_window: None,
        auto_window: Some(vec![6, 8, 5, 7]),
        history: None,
        cointegration: None,
        block_lags: None,
        band: None,
        rank_test: Some(DynamicRankSpec {
            null_rank: 0,
            max_rank: 2,
            bin: 1,
            critical_value: None,
            size: Some(0.05),
        }),
        horizon: 2,
    }
}

fn close(x: f64, expected: f64) {
    assert!((x - expected).abs() < 2e-10, "{x} vs {expected}");
}

#[test]
fn rolling_pilot_selects_an_interior_length_before_the_first_output() -> Result<()> {
    let mut spec = panel();
    let fit = generalized_factors(&spec)?;
    assert_eq!(fit.bandwidth, 2);
    assert_eq!(fit.selected_window, Some(7));
    assert_eq!(fit.periods, [11, 12]);
    close(fit.nowcasts[0][1], 8.197870309832261);
    close(fit.nowcasts[1][1], 4.850364594659831);
    let test = fit.rank_test.expect("requested spectral test");
    close(test.statistic, 1.914114869650896);
    close(test.critical_value, 5.73);
    assert!(!test.reject);

    // A later revision cannot choose the window or affect the first fit.
    spec.values[11][2] = Some(-100.);
    let revised = generalized_factors(&spec)?;
    assert_eq!(revised.selected_window, Some(7));
    close(revised.nowcasts[0][1], 8.197870309832261);
    Ok(())
}

#[test]
fn upper_tail_size_and_number_of_tested_spacings_set_the_edge_cutoff() -> Result<()> {
    let mut spec = panel();
    spec.auto_window = None;
    spec.local_window = Some(8);
    for (width, size, cutoff, reject) in [
        (1, 0.1, 3.33, true),
        (1, 0.05, 4.52, false),
        (2, 0.1, 4.31, true),
        (2, 0.01, 10.52, false),
    ] {
        spec.rank_test = Some(DynamicRankSpec {
            null_rank: 0,
            max_rank: width,
            bin: 1,
            critical_value: None,
            size: Some(size),
        });
        let test = generalized_factors(&spec)?
            .rank_test
            .expect("requested spectral test");
        close(test.statistic, 4.3429388260926425);
        close(test.critical_value, cutoff);
        assert_eq!(test.reject, reject);
    }
    Ok(())
}

#[test]
fn malformed_selection_contracts_fail_before_projection() {
    for windows in [
        vec![],
        vec![3],
        vec![4, 4],
        vec![4, 10],
        vec![1, 6],
        vec![6, usize::MAX],
    ] {
        assert!(
            generalized_factors(&GeneralizedFactorsSpec {
                auto_window: Some(windows),
                ..panel()
            })
            .is_err()
        );
    }
    assert!(
        generalized_factors(&GeneralizedFactorsSpec {
            local_window: Some(7),
            ..panel()
        })
        .is_err()
    );
    for (size, critical_value) in [
        (Some(0.025), None),
        (Some(0.05), Some(4.52)),
        (None, None),
        (None, Some(-1.)),
    ] {
        let mut spec = panel();
        spec.rank_test = Some(DynamicRankSpec {
            null_rank: 0,
            max_rank: 1,
            bin: 1,
            critical_value,
            size,
        });
        assert!(generalized_factors(&spec).is_err());
    }
}

#[test]
fn differenced_pilot_restores_levels_from_the_anchor_after_selection() -> Result<()> {
    let fit = generalized_factors(&GeneralizedFactorsSpec {
        integrated: true,
        auto_window: Some(vec![6, 7]),
        rank_test: None,
        ..panel()
    })?;
    assert_eq!(fit.periods, [11, 12]);
    assert_eq!(fit.selected_window, Some(7));
    close(fit.nowcasts[0][0], 7.436500174689909);
    close(fit.nowcasts[1][1], 4.306968132368501);
    Ok(())
}

#[test]
fn absent_pilot_target_changes_the_best_forecasting_span() -> Result<()> {
    let mut spec = panel();
    spec.auto_window = Some(vec![6, 7, 8]);
    spec.values[8][3] = None;
    spec.rank_test = None;
    let fit = generalized_factors(&spec)?;
    assert_eq!(fit.periods, [11, 12]);
    assert_eq!(fit.selected_window, Some(6));
    close(fit.nowcasts[0][0], 6.635224539328533);
    close(fit.nowcasts[1][1], 6.784434022952569);
    Ok(())
}
