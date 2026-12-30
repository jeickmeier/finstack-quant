//! Distributed lag checks compare deterministic specifications and the correspondence
//! between level and error correction predictions.
//! R references and hand checks in reference/distributed.md.

use finstack_quant_econ::{
    ArdlBoundsSpec, ArdlCase, ArdlCriterion, ArdlDecision, ArdlReference, DistributedOrder,
    MidasDriver, MidasPeriod, MidasRelease, MidasSpec, MidasWeight, ardl_bounds, midas,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "got {actual}, expected {expected} within {tolerance}"
    );
}

fn bounds() -> ArdlBoundsSpec {
    ArdlBoundsSpec {
        names: vec!["x".into()],
        y: vec![1., 2., 5., 2., 3., 6., 7., 7., 11., 10.],
        x: [1., 4., 2., 3., 7., 6., 5., 10., 9., 8.]
            .into_iter()
            .map(|x| vec![x])
            .collect(),
        orders: vec![DistributedOrder { p: 1, q: vec![1] }],
        case: ArdlCase::Constant,
        criterion: ArdlCriterion::Bic,
        horizon: 3,
        alpha: 0.05,
        known_i2: false,
        asymmetric: Vec::new(),
        reference: ArdlReference::Asymptotic,
    }
}

#[test]
fn all_deterministic_cases_match_nested_r_regressions() {
    for (case, f, t, r) in [
        (
            ArdlCase::None,
            28.28631986706812,
            Some(-6.052759455712584),
            2,
        ),
        (ArdlCase::RestrictedConstant, 15.78990997594769, None, 3),
        (
            ArdlCase::Constant,
            16.56451835955959,
            Some(-5.538284193424913),
            2,
        ),
        (ArdlCase::RestrictedTrend, 10.249445538205276, None, 3),
        (
            ArdlCase::Trend,
            15.33862798761374,
            Some(-1.557438673808545),
            2,
        ),
    ] {
        let fit = ardl_bounds(&ArdlBoundsSpec { case, ..bounds() }).unwrap();
        close(fit.f_test.statistic, f, 1e-10);
        assert_eq!(fit.f_test.restrictions, r);
        assert_eq!(fit.f_test.decision, ArdlDecision::Reject);
        if let Some(value) = t {
            close(fit.t_test.unwrap().statistic, value, 1e-10);
        } else {
            assert!(fit.t_test.is_none());
        }
    }
}

#[test]
fn fitted_levels_and_error_correction_predictions_match_r() {
    let mut s = bounds();
    s.reference = ArdlReference::Critical {
        f: [4.94, 5.73],
        t: Some([-2.86, -3.22]),
    };
    let fit = ardl_bounds(&s).unwrap();
    close(fit.long_run[0], 1.1209689517368582, 1e-10);
    assert_eq!(fit.n_obs, 9);
    assert_eq!(fit.t_test.unwrap().decision, ArdlDecision::Reject);
    for predictions in [fit.ecm_predictions, fit.level_predictions] {
        assert_eq!(predictions.len(), 9);
        close(predictions[0], 1.482089623453703, 1e-10);
        close(predictions[8], 10.26191034335396, 1e-10);
    }
}

#[test]
fn signed_partial_sums_match_independent_symmetry_restrictions() {
    let mut s = bounds();
    s.asymmetric = vec!["x".into()];
    let fit = ardl_bounds(&s).unwrap();
    assert_eq!(fit.names, ["x+", "x-"]);
    close(fit.long_run[0], 2.531816236267662, 1e-10);
    close(fit.long_run[1], 4.609894421458139, 1e-10);
    close(fit.multipliers[0][0], 0.5379948503379468, 1e-10);
    close(fit.multipliers[1][0], 0.4724171226263267, 1e-10);
    let test = &fit.symmetry[0];
    close(test.long_run.statistic, 0.9673869777320524, 1e-10);
    close(
        test.short_run.as_ref().unwrap().statistic,
        1.097089103623883,
        1e-10,
    );
    close(test.joint.statistic, 2.129591103700686, 1e-10);
}

fn mixed() -> MidasSpec {
    let periods = [
        (1, 2, 3., 3),
        (2, 4, 2., 5),
        (3, 6, 7., 7),
        (4, 8, 5., 9),
        (5, 10, 6., 11),
        (6, 12, 1., 13),
    ]
    .into_iter()
    .map(|(period, anchor, y, day)| MidasPeriod {
        period,
        anchor,
        y: Some(y),
        available: Some(day),
    })
    .chain([MidasPeriod {
        period: 7,
        anchor: 14,
        y: None,
        available: None,
    }])
    .collect();
    let releases = (1..)
        .zip([1., 3., 2., 4., 3., 8., 4., 5., 2., 7., 6., 3., 8., 4.])
        .map(|(period, value)| MidasRelease {
            period,
            available: period,
            value,
        })
        .collect();
    MidasSpec {
        periods,
        drivers: vec![MidasDriver {
            name: "x".into(),
            lags: 2,
            weight: MidasWeight::Unrestricted,
            degree: None,
            releases,
        }],
        ar: 0,
        lead: 1,
        level: 0.95,
        cutoff: 14,
    }
}

#[test]
fn unrestricted_forecast_respects_publication_dates_and_revisions() {
    let mut s = mixed();
    s.drivers[0].releases.push(MidasRelease {
        period: 14,
        available: 15,
        value: 81.,
    });
    s.periods[6].y = Some(99.);
    s.periods[6].available = Some(16);
    let fit = midas(&s).unwrap();
    close(fit.intercept, -0.5510204081632677, 1e-10);
    close(fit.drivers[0].coefficients[0], 1.0204081632653064, 1e-10);
    close(fit.drivers[0].coefficients[1], -0.1836734693877548, 1e-10);
    assert_eq!(fit.forecast_periods, [7]);
    close(fit.forecasts[0], 2.06122448979592, 1e-10);
    assert_eq!(fit.drivers[0].publication_days[6], [14, 13]);
    s.drivers[0].releases[14].value = -295.;
    assert_eq!(midas(&s).unwrap(), fit);
}

#[test]
fn invalid_integration_calendar_and_dimension_failures() {
    let mut s = bounds();
    s.known_i2 = true;
    assert!(ardl_bounds(&s).is_err());
    s.known_i2 = false;
    s.orders[0].q[0] = usize::MAX;
    assert!(ardl_bounds(&s).is_err());
    let mut m = mixed();
    m.cutoff = 0;
    assert!(midas(&m).is_err());
    m.cutoff = 14;
    m.drivers[0].releases.remove(1);
    assert!(midas(&m).is_err());
    let mut m = mixed();
    m.drivers[0].weight = MidasWeight::Beta3;
    assert!(midas(&m).is_err());
    m.drivers[0].lags = usize::MAX;
    assert!(midas(&m).is_err());
}

#[test]
fn common_sample_selection_and_permanent_unit_steps() {
    let mut s = bounds();
    s.orders.push(DistributedOrder { p: 2, q: vec![1] });
    let fit = ardl_bounds(&s).unwrap();
    assert_eq!(fit.n_obs, 8);
    assert_eq!(fit.ecm.rows, [2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(fit.order.p, 1);
    close(fit.scores[0].score, 27.4176729389546, 1e-10);
    close(fit.scores[1].score, 29.32654206073452, 1e-10);
    let mut hand = bounds();
    hand.x = [1., 4., 2., 3., 7., 6., 5., 10., 9., 8., 6., 1., 3., 8., 0.]
        .into_iter()
        .map(|v| vec![v])
        .collect();
    hand.y = vec![
        3.,
        -2.9423000877622325,
        0.33083773119346627,
        7.231941591235285,
        -0.21396644885134064,
        15.370852824000412,
        18.40249471199498,
        14.286390636448695,
        17.530326688148172,
        -2.21390839768727,
        -7.937621035466938,
        -7.431357693222854,
        -4.783951401888924,
        4.241922324813374,
        4.464169278522583,
    ];
    let fit = ardl_bounds(&hand).unwrap();
    close(fit.autoregressive[0], 0.5, 1e-10);
    close(fit.distributed[0][0], 0.3, 1e-10);
    close(fit.distributed[0][1], 0.1, 1e-10);
    close(fit.long_run[0], 0.8, 1e-10);
    assert_eq!(fit.multipliers[0].len(), 4);
    for (actual, expected) in fit.multipliers[0].iter().zip([0.3, 0.55, 0.675, 0.7375]) {
        close(*actual, expected, 1e-10);
    }
}

#[test]
fn finite_sample_null_replay_and_undefined_ratio() {
    let mut s = bounds();
    s.reference = ArdlReference::Simulation {
        draws: 4999,
        seed: 819,
        periods: Some(40),
    };
    let fit = ardl_bounds(&s).unwrap();
    assert!(fit.f_test.p_values.is_some());
    close(fit.f_test.critical[0], 5.247021257340587, 0.85);
    close(fit.f_test.critical[1], 6.143710876488961, 0.85);
    let t_test = fit.t_test.unwrap();
    assert!(t_test.p_values.is_some());
    close(t_test.critical[0], -2.914818008832031, 0.25);
    close(t_test.critical[1], -3.296611545430752, 0.25);
    s.reference = ArdlReference::Simulation {
        draws: 1,
        seed: 819,
        periods: None,
    };
    assert!(ardl_bounds(&s).is_err());
    s.reference = ArdlReference::Asymptotic;
    s.case = ArdlCase::None;
    s.y = vec![0., 2., 4., 3., 3., 3.];
    s.x = [1., 1., 1., 4., 2., 3.]
        .into_iter()
        .map(|v| vec![v])
        .collect();
    s.orders[0].q = vec![0];
    assert!(
        ardl_bounds(&s)
            .unwrap_err()
            .to_string()
            .contains("near-zero adjustment")
    );
}

#[test]
fn intermediate_region_preserves_inconclusive_decisions() {
    let mut s = bounds();
    s.y = vec![2., 6., 7., 4., 6., 0., 5., 5., 6., 0.];
    let fit = ardl_bounds(&s).unwrap();
    close(fit.f_test.statistic, 5.157159490051394, 1e-10);
    assert_eq!(fit.f_test.critical, [4.980, 5.745]);
    assert_eq!(fit.f_test.decision, ArdlDecision::Inconclusive);
    let t = fit.t_test.unwrap();
    close(t.statistic, -3.004268768707265, 1e-10);
    assert_eq!(t.critical, [-2.875, -3.228]);
    assert_eq!(t.decision, ArdlDecision::Inconclusive);
}

fn adl(weight: MidasWeight) -> MidasSpec {
    let x = [
        -1., 4., 2., 7., -8., -5., 0., -4., -9., 4., -2., 4., -9., -1., -5., 5., 4., 6., 4., -3.,
        7., 3., 7., -3., 5., -5., -1., 2., 0., 1., -7., 6., -3., 0., 6., -4., 4., -1., -3., -7.,
        9., 2., 3., 4., 3., -9., 5., -5., -7., -3., -3., -5., 4., 5., -6., 6., 7., 4., -7., 9., 9.,
        -5., -3., 8., -5., 6., 2., 9.,
    ];
    let y = [
        1.3663, -0.5705, -2.5664, -0.1699, -0.4289, -0.4768, 3.6735, 7.1024, 9.104, 9.7032, 8.4205,
        5.5837, 4.6009, 3.8193, 2.8, 3.6025, 4.4366, 1.8189, 3.4284, 6.6913, 6.6666, 4.1264,
        -0.508, -3.163, -0.1481, 3.0412, 7.614, 8.5048, 9.3508, 8.1597,
    ];
    let periods = (1..)
        .zip((6..).step_by(2))
        .zip(y)
        .map(|((period, anchor), y)| MidasPeriod {
            period,
            anchor,
            available: Some(anchor),
            y: Some(y),
        })
        .chain([
            MidasPeriod {
                period: 31,
                anchor: 66,
                y: None,
                available: None,
            },
            MidasPeriod {
                period: 32,
                anchor: 68,
                y: None,
                available: None,
            },
        ])
        .collect();
    let releases = (1..)
        .zip(x)
        .map(|(period, value)| MidasRelease {
            period,
            available: period,
            value,
        })
        .collect();
    MidasSpec {
        periods,
        drivers: vec![MidasDriver {
            name: "x".into(),
            lags: 6,
            weight,
            degree: None,
            releases,
        }],
        ar: 1,
        lead: 1,
        level: 0.95,
        cutoff: 68,
    }
}

#[test]
fn restricted_midas_recursion_matches_independent_r_profiles() {
    for (family, rss, impact, forecast, second, tolerance) in [
        (
            MidasWeight::Almon,
            1.273862203834339,
            0.2430896359839497,
            6.734306973323543,
            9.13062710013442,
            1e-10,
        ),
        (
            MidasWeight::ExponentialAlmon,
            0.3034309942036171,
            0.23401501308452258,
            6.957752030781805,
            9.194773963488263,
            2e-6,
        ),
        (
            MidasWeight::Beta,
            0.5681088892128625,
            0.22957700675646608,
            6.76762720916261,
            9.121226952617464,
            2e-6,
        ),
        (
            MidasWeight::Beta3,
            0.2459723141955234,
            0.23036967252343934,
            6.944474116033794,
            9.175684439915724,
            2e-6,
        ),
    ] {
        let fit = midas(&adl(family)).unwrap();
        assert_eq!(fit.forecast_periods, [31, 32]);
        close(fit.rss, rss, 1e-9);
        close(fit.drivers[0].coefficients[0], impact, tolerance);
        close(fit.forecasts[0], forecast, tolerance);
        close(fit.forecasts[1], second, tolerance);
    }
}

#[test]
fn direct_and_recursive_prediction_uncertainty_matches_r() {
    let mut s = adl(MidasWeight::Almon);
    let recursive = midas(&s).unwrap();
    close(recursive.forecast_std_errors[1], 0.2874616539686435, 1e-10);
    close(recursive.lower[0], 6.221744228088106, 1e-10);
    close(recursive.upper[1], 9.694041588849277, 1e-10);
    s.lead = 2;
    s.level = 0.9;
    let direct = midas(&s).unwrap();
    assert_eq!(direct.n_obs, 28);
    close(direct.forecasts[0], 6.47273782413561, 1e-10);
    close(direct.forecasts[1], 9.604_540_372_983_46, 1e-10);
    close(direct.forecast_std_errors[0], 0.3630639547677409, 1e-10);
    close(direct.lower[0], 5.875550761320547, 1e-10);
    close(direct.upper[1], 10.2168173928197, 1e-10);
    s.lead = 0;
    assert!(midas(&s).is_err());
    s.lead = 1;
    s.level = 1.;
    assert!(midas(&s).is_err());
}
