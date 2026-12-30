//! Mixed-frequency VAR tests check that observed releases constrain every path and later
//! revisions leave earlier vintages unchanged.
//! Closed-form and independent quadrature controls in reference/mixed_frequency.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    FactorAggregation, FactorRelease, FactorSeries, MinnesotaPrior, MixedTarget,
    MixedVarParameters, MixedVarSpec, mixed_var,
};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-10, "{actual} vs {expected}");
}
fn series(name: &str, aggregation: FactorAggregation) -> FactorSeries {
    FactorSeries {
        name: name.into(),
        aggregation,
    }
}
fn release(id: &str, name: &str, month: i32, available: i32, value: f64) -> FactorRelease {
    FactorRelease {
        id: id.into(),
        name: name.into(),
        month,
        available,
        value,
    }
}
fn two_series() -> MixedVarSpec {
    MixedVarSpec {
        series: vec![
            series("x", FactorAggregation::Monthly),
            series("y", FactorAggregation::Sum),
        ],
        releases: vec![
            release("x1", "x", 1, 12, 0.),
            release("q0", "y", 2, 21, 18.),
        ],
        first_month: 0,
        last_month: 2,
        cutoff: 22,
        initial: vec![3., 4.],
        lags: 1,
        intercept: false,
        horizon: 1,
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![0.; 4],
            covariance: vec![1., 0.5, 0.5, 1.],
        },
        draws: 4,
        burn_in: 0,
        seed: 17,
        retain_draws: true,
        target: Some(MixedTarget {
            name: "x".into(),
            month: 2,
        }),
    }
}

#[test]
fn mixed_releases_condition_every_path_and_match_gaussian_quantiles() -> Result<()> {
    let fit = mixed_var(&MixedVarSpec {
        draws: 4096,
        ..two_series()
    })?;
    assert_eq!(fit.months, [0, 1, 2, 3]);
    for (actual, expected) in fit.monthly.iter().zip([3., 4., 0., 6., 4., 8., 0., 0.]) {
        close(*actual, expected);
    }
    let summary = fit.nowcast.unwrap();
    assert!(summary.observed_id.is_none());
    close(summary.value, 4.);
    close(summary.variance, 0.8571428571428571);
    for (actual, expected) in
        summary
            .quantiles
            .iter()
            .zip([2.477161450984545, 4., 5.522838549015455])
    {
        assert!((actual - expected).abs() < 0.17, "{actual} vs {expected}");
    }
    let draws = fit.retained.unwrap();
    assert_eq!(draws.len(), 4096);
    for draw in draws {
        close(draw.monthly[2], 0.);
        close(draw.mapped[5].unwrap(), 18.);
        assert!(draw.mapped[7].is_none());
    }
    close(fit.max_release_error, 0.);
    Ok(())
}

#[test]
fn appending_future_revisions_preserves_every_earlier_draw() -> Result<()> {
    let mut spec = two_series();
    let early = mixed_var(&spec)?;
    spec.releases.push(release("q0.2", "y", 2, 23, 25.));
    spec.releases.reverse();
    assert_eq!(mixed_var(&spec)?, early);
    spec.cutoff = 23;
    let later = mixed_var(&spec)?;
    assert_eq!(later.source_ids[5].as_deref(), Some("q0.2"));
    close(later.nowcast.unwrap().value, 6.);
    close(later.monthly[3], 9.);
    close(later.monthly[5], 12.);
    spec.target = Some(MixedTarget {
        name: "y".into(),
        month: 2,
    });
    let published = mixed_var(&spec)?.nowcast.unwrap();
    assert_eq!(published.observed_id.as_deref(), Some("q0.2"));
    close(published.value, 25.);
    close(published.variance, 0.);
    Ok(())
}

fn single(rule: FactorAggregation) -> MixedVarSpec {
    MixedVarSpec {
        series: vec![series("s", rule)],
        releases: vec![],
        initial: vec![3., 6., 9.],
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![0.5],
            covariance: vec![4.],
        },
        horizon: 2,
        target: None,
        ..two_series()
    }
}

#[test]
fn stock_flow_and_average_close_on_quarter_ends() -> Result<()> {
    use FactorAggregation::{Average, Stock, Sum};
    for (rule, amount, irf) in [
        (Stock, 9., 0.5),
        (Sum, 18., 3.5),
        (Average, 6., 1.166666666666667),
    ] {
        let fit = mixed_var(&single(rule))?;
        close(fit.mapped[2].unwrap(), amount);
        assert_eq!(fit.response_months, [3, 4, 5]);
        assert!(fit.mapped_responses[0].is_none());
        close(fit.mapped_responses[2].unwrap(), irf);
        for path in fit.retained.unwrap() {
            close(path.mapped[2].unwrap(), amount);
        }
    }
    Ok(())
}

#[test]
fn forecast_variance_includes_cross_month_terms() -> Result<()> {
    let spec = MixedVarSpec {
        horizon: 3,
        target: Some(MixedTarget {
            name: "s".into(),
            month: 5,
        }),
        ..single(FactorAggregation::Sum)
    };
    let target = mixed_var(&spec)?.nowcast.unwrap();
    close(target.value, 7.875);
    close(target.variance, 25.25);
    Ok(())
}

#[test]
fn fixed_forecasts_and_responses_reproduce_stage_nine_scalar_var() -> Result<()> {
    // Fixed AR and ML innovation variance from the scalar control in reduced.rs.
    let spec = MixedVarSpec {
        initial: vec![1., 1., 0., 0., 1.],
        last_month: 4,
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![0.5],
            covariance: vec![0.375],
        },
        ..single(FactorAggregation::Monthly)
    };
    let fit = mixed_var(&spec)?;
    close(fit.monthly[5], 0.5);
    close(fit.monthly[6], 0.25);
    close(fit.responses[0], 0.6123724356957945);
    close(fit.responses[1], 0.3061862178478972);
    close(fit.responses[2], 0.1530931089239486);
    Ok(())
}

#[test]
fn ragged_edge_and_forecasts_share_stage_nine_order_two_level_coefficients() -> Result<()> {
    // Last two history rows, noncommuting lag matrices, corrected covariance
    // and forecasts from the reduced-form golden, generated by independent R.
    let spec = MixedVarSpec {
        series: vec![
            series("a", FactorAggregation::Monthly),
            series("b", FactorAggregation::Stock),
        ],
        releases: vec![],
        initial: vec![4., 0., 1., -1.],
        first_month: 1,
        last_month: 3,
        lags: 2,
        intercept: true,
        horizon: 2,
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![
                1.4817695747750188,
                0.13200286585535603,
                -0.1889865133210571,
                0.06500292892235551,
                -0.17380262188265805,
                0.6983879279536235,
                0.4893778696194903,
                -0.1662247241955122,
                -0.3152373279364649,
                0.019975591366752938,
            ],
            covariance: vec![
                3.4785330969974386,
                -0.11546556229343478,
                -0.11546556229343478,
                3.030635754250937,
            ],
        },
        target: Some(MixedTarget {
            name: "b".into(),
            month: 5,
        }),
        ..two_series()
    };
    let fit = mixed_var(&spec)?;
    assert_eq!(fit.months, [1, 2, 3, 4, 5]);
    close(fit.monthly[4], 2.062770669640854);
    close(fit.monthly[5], 0.09304121002276633);
    close(fit.monthly[6], 1.975283231697622);
    close(fit.monthly[7], 1.3571835749979648);
    close(fit.monthly[8], 1.6039385594363536);
    close(fit.nowcast.unwrap().value, 0.7910466014885796);
    Ok(())
}

#[test]
fn overlapping_growth_windows_and_nonzero_intercept_match_dense_projection() -> Result<()> {
    let spec = MixedVarSpec {
        releases: vec![
            release("growth1", "s", 5, 10, 0.05),
            release("growth2", "s", 8, 19, -0.01),
        ],
        initial: vec![0.02],
        last_month: 8,
        horizon: 5,
        intercept: true,
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![0.01, 0.4],
            covariance: vec![0.0009],
        },
        ..single(FactorAggregation::Growth)
    };
    let fit = mixed_var(&spec)?;
    assert!(fit.mapped[2].is_none());
    close(fit.monthly[1], 0.021372304607704153);
    close(fit.monthly[5], -0.001451781184012655);
    close(fit.monthly[8], 0.002901264020261755);
    close(fit.monthly[9], 0.0111605056081047);
    close(fit.mapped_responses[2].unwrap(), 0.0396);
    close(fit.mapped_responses[5].unwrap(), 0.0097344);
    for draw in fit.retained.unwrap() {
        close(draw.mapped[5].unwrap(), 0.05);
        close(draw.mapped[8].unwrap(), -0.01);
    }
    Ok(())
}

#[test]
fn conjugate_target_variance_includes_slope_uncertainty() -> Result<()> {
    let spec = MixedVarSpec {
        initial: vec![0., 1., -1., 1.],
        last_month: 3,
        horizon: 1,
        draws: 8192,
        retain_draws: false,
        target: Some(MixedTarget {
            name: "s".into(),
            month: 4,
        }),
        parameters: MixedVarParameters::Minnesota(MinnesotaPrior {
            own_lag: vec![0.5],
            tightness: 0.5,
            decay: 1.,
            scales: vec![1.],
            sum_of_coefficients: None,
            co_persistence: None,
            cross: None,
        }),
        ..single(FactorAggregation::Monthly)
    };
    let target = mixed_var(&spec)?.nowcast.unwrap();
    assert!(target.value.abs() < 0.04, "{}", target.value);
    assert!(
        (target.variance - 1.458333333333333).abs() < 0.12,
        "{}",
        target.variance
    );
    Ok(())
}

#[test]
fn both_litterman_priors_reproduce_exact_integrated_posteriors() -> Result<()> {
    for (cross, slope, variance, latent, forecast) in [
        (
            None,
            0.1304147175655726,
            1.3355932490174436,
            0.8708028297005534,
            -0.02583246136297507,
        ),
        (
            Some(0.4),
            0.1710333676109267,
            1.325059527562909,
            0.9387290187649803,
            0.0951912695979506,
        ),
    ] {
        let spec = MixedVarSpec {
            releases: vec![release("sum", "s", 5, 12, 3.)],
            initial: vec![0., 1., -1., 1.],
            last_month: 5,
            draws: 16384,
            burn_in: 512,
            retain_draws: false,
            parameters: MixedVarParameters::Minnesota(MinnesotaPrior {
                own_lag: vec![0.5],
                tightness: 0.5,
                decay: 1.,
                scales: vec![1.],
                sum_of_coefficients: None,
                co_persistence: None,
                cross,
            }),
            ..single(FactorAggregation::Sum)
        };
        let fit = mixed_var(&spec)?;
        assert!(
            (fit.coefficients[0] - slope).abs() < 0.04,
            "{:?}",
            fit.coefficients
        );
        assert!(
            (fit.covariance[0] - variance).abs() < 0.09,
            "{:?}",
            fit.covariance
        );
        assert!((fit.monthly[4] - latent).abs() < 0.05, "{:?}", fit.monthly);
        assert!(
            (fit.monthly[6] - forecast).abs() < 0.06,
            "{:?}",
            fit.monthly
        );
        assert!(fit.retained.is_none());
        close(fit.mapped[5].unwrap(), 3.);
    }
    Ok(())
}

#[test]
fn stochastic_parameter_paths_respect_constraints_and_summary_modes() -> Result<()> {
    for cross in [None, Some(0.5)] {
        let mut spec = MixedVarSpec {
            initial: vec![0.2, 0.1],
            releases: vec![
                release("x1", "x", 1, 12, 0.),
                release("q0", "y", 2, 21, 0.4),
            ],
            draws: 24,
            burn_in: 12,
            parameters: MixedVarParameters::Minnesota(MinnesotaPrior {
                own_lag: vec![0.25, 0.25],
                tightness: 0.2,
                decay: 1.,
                scales: vec![0.3, 0.4],
                sum_of_coefficients: None,
                co_persistence: None,
                cross,
            }),
            ..two_series()
        };
        let fit = mixed_var(&spec)?;
        for draw in fit.retained.unwrap() {
            close(draw.mapped[2].unwrap(), 0.);
            close(draw.mapped[5].unwrap(), 0.4);
        }
        spec.retain_draws = false;
        let summary = mixed_var(&spec)?;
        assert_eq!(fit.monthly, summary.monthly);
        assert_eq!(fit.nowcast, summary.nowcast);
        assert_eq!(fit.responses, summary.responses);
        assert_eq!(fit.coefficients, summary.coefficients);
    }
    Ok(())
}

#[test]
fn invalid_restrictions_dynamics_and_budgets_are_rejected() {
    let mut spec = single(FactorAggregation::Sum);
    spec.releases = vec![release("bad", "s", 2, 20, 17.)];
    assert!(mixed_var(&spec).is_err());
    spec.releases = vec![release("wrong-month", "s", 1, 11, 16.)];
    assert!(mixed_var(&spec).is_err());
    let mut spec = two_series();
    spec.draws = 0;
    assert!(mixed_var(&spec).is_err());
    spec.draws = usize::MAX;
    assert!(mixed_var(&spec).is_err());
    spec.draws = 1;
    spec.horizon = usize::MAX;
    assert!(mixed_var(&spec).is_err());
    spec.horizon = 1;
    spec.parameters = MixedVarParameters::Fixed {
        coefficients: vec![0.; 4],
        covariance: vec![1.; 4],
    };
    assert!(mixed_var(&spec).is_err());
    spec.parameters = MixedVarParameters::Fixed {
        coefficients: vec![0.; 4],
        covariance: vec![1., 0., 1., 1.],
    };
    assert!(mixed_var(&spec).is_err());
}

// Offline scalar posterior integration in reference/mixed_frequency.R. Each
// quarterly row gives the mean, variance, and 5th, 50th and 95th percentiles.
struct VintageForecasts {
    cutoff: i32,
    source: Option<&'static str>,
    cross: Option<f64>,
    monthly: [f64; 12],
    quarterly: [[f64; 5]; 4],
}

fn check_vintage(reference: VintageForecasts) -> Result<()> {
    let mut spec = MixedVarSpec {
        series: vec![series("s", FactorAggregation::Sum)],
        releases: vec![
            release("first", "s", 41, 100, 2.1),
            release("revised", "s", 41, 120, -0.2),
        ],
        first_month: 0,
        last_month: 41,
        cutoff: reference.cutoff,
        initial: vec![
            -0.5, -0.4, 0.0, 0.5, 0.8, 0.3, -0.2, -0.7, -0.6, -0.1, 0.35, 0.8, 0.85, 0.4, 0.1,
            -0.35, -0.85, -0.65, -0.1, 0.15, 0.65, 0.7, 0.4, -0.1, -0.6, -0.35, 0.1, 0.55, 0.7,
            0.3, 0.25, -0.35, -0.45, -0.7, -0.1, 0.05, 0.4, 0.9, 0.35, 0.6,
        ],
        lags: 1,
        intercept: false,
        horizon: 12,
        parameters: MixedVarParameters::Minnesota(MinnesotaPrior {
            own_lag: vec![0.45],
            scales: vec![0.5],
            tightness: 0.15,
            decay: 1.,
            sum_of_coefficients: None,
            co_persistence: None,
            cross: reference.cross,
        }),
        draws: 2048,
        burn_in: 128,
        seed: 74,
        retain_draws: false,
        target: None,
    };
    for (month, [mean, variance, p05, p50, p95]) in
        [44, 47, 50, 53].into_iter().zip(reference.quarterly)
    {
        spec.target = Some(MixedTarget {
            name: "s".into(),
            month,
        });
        let fit = mixed_var(&spec)?;
        assert_eq!(fit.source_ids[41].as_deref(), reference.source);
        assert_eq!(
            fit.months[42..],
            [42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53]
        );
        for (&actual, expected) in fit.monthly[42..].iter().zip(reference.monthly) {
            assert!(
                (actual - expected).abs() < 0.018,
                "monthly {actual} versus {expected}"
            );
        }
        let target = fit.nowcast.unwrap();
        assert_eq!(target.target.month, month);
        assert!(target.observed_id.is_none());
        assert!((fit.mapped[month as usize].unwrap() - mean).abs() < 0.04);
        assert!(
            (target.value - mean).abs() < 0.04,
            "at {month}: {} versus {mean}",
            target.value
        );
        assert!(
            (target.variance - variance).abs() < 0.14,
            "at {month}: {} versus {variance}",
            target.variance
        );
        for (actual, (expected, tolerance)) in
            target
                .quantiles
                .into_iter()
                .zip([(p05, 0.33), (p50, 0.18), (p95, 0.33)])
        {
            assert!(
                (actual - expected).abs() < tolerance,
                "at {month}: percentile {actual} versus {expected}"
            );
        }
        close(fit.max_release_error, 0.);
    }
    Ok(())
}

#[test]
fn conjugate_unreleased_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 90,
        source: None,
        cross: None,
        monthly: [
            0.1132035805251411,
            0.06757141493894231,
            0.04107642159982255,
            0.02541035990110495,
            0.01598562952998006,
            0.01022121492536917,
            0.006639211079446867,
            0.004379130717850956,
            0.00293195990134082,
            0.001992001934890594,
            0.001372983172985152,
            0.0009598065016565306,
        ],
        quarterly: [
            [
                0.2218514170639059,
                1.262609267936741,
                -1.596825591746258,
                0.209880451812595,
                2.080521195388828,
            ],
            [
                0.05161720435645418,
                1.293315197483744,
                -1.798057134242083,
                0.04602216705430295,
                1.919242840724074,
            ],
            [
                0.01395030169863864,
                1.295314035505404,
                -1.842228740545421,
                0.01171194022002197,
                1.876942880617286,
            ],
            [
                0.004324791609532275,
                1.295632813834897,
                -1.854025301836895,
                0.003401838447768726,
                1.865298214187812,
            ],
        ],
    })
}

#[test]
fn conjugate_first_release_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 100,
        source: Some("first"),
        cross: None,
        monthly: [
            0.4210202724548242,
            0.2498575086451552,
            0.1510692313508852,
            0.09296974068617848,
            0.0581892076937563,
            0.03701548723020202,
            0.02391726757532358,
            0.01568946645287938,
            0.01044440797859334,
            0.007052999206261371,
            0.004829864600308057,
            0.003353070918573469,
        ],
        quarterly: [
            [
                0.8219470124508647,
                1.156433979141581,
                -0.9169133862111225,
                0.8077708387944303,
                2.608802992368955,
            ],
            [
                0.1881744356101368,
                1.39035398447287,
                -1.716895636649306,
                0.1744539947527776,
                2.138522647091785,
            ],
            [
                0.05005114200679629,
                1.399206099333613,
                -1.872465704982085,
                0.04379256786529873,
                1.992312222766536,
            ],
            [
                0.0152359347251429,
                1.399466935379961,
                -1.913016973524836,
                0.01254984737228922,
                1.95149277434352,
            ],
        ],
    })
}

#[test]
fn conjugate_revision_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 120,
        source: Some("revised"),
        cross: None,
        monthly: [
            -0.2913329545815919,
            -0.1636171611519047,
            -0.09393622473274138,
            -0.05505986152438148,
            -0.03291294244597003,
            -0.02004636128281524,
            -0.01243108807990581,
            -0.00784338152942503,
            -0.005032385326161799,
            -0.003281784047339005,
            -0.002174349922176623,
            -0.001463102142742586,
        ],
        quarterly: [
            [
                -0.5488863404662379,
                1.117066274760155,
                -2.300271008661309,
                -0.537792887463009,
                1.164947213623387,
            ],
            [
                -0.1080191652531668,
                1.309187485376816,
                -1.993338186341537,
                -0.09949137946289467,
                1.749248184204163,
            ],
            [
                -0.02530685493549267,
                1.317214748695236,
                -1.906542010857815,
                -0.02194757196239336,
                1.845377873184813,
            ],
            [
                -0.006919236112258241,
                1.317884336206353,
                -1.885025175544731,
                -0.005633643703265536,
                1.867380814848954,
            ],
        ],
    })
}

#[test]
fn independent_unreleased_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 90,
        source: None,
        cross: Some(0.4),
        monthly: [
            0.1370557424425373,
            0.08757795967665936,
            0.05707524503286442,
            0.03789301995178503,
            0.02560349408265851,
            0.01759105259930981,
            0.01228018875467835,
            0.008704493536521073,
            0.006260983756385429,
            0.004567343844876075,
            0.00337746404194141,
            0.002530619414354156,
        ],
        quarterly: [
            [
                0.2817089471520611,
                1.364217791067109,
                -1.601877353477103,
                0.2651483927602588,
                2.221118742732807,
            ],
            [
                0.08108756663375334,
                1.416532617132266,
                -1.847160249333199,
                0.07134386057450622,
                2.040865926905968,
            ],
            [
                0.02724566604758485,
                1.421913900809708,
                -1.911850388343513,
                0.02245772566126375,
                1.980978340255819,
            ],
            [
                0.01047542730117164,
                1.423103627235813,
                -1.932821446729984,
                0.008071535205986264,
                1.960614285827411,
            ],
        ],
    })
}

#[test]
fn independent_first_release_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 100,
        source: Some("first"),
        cross: Some(0.4),
        monthly: [
            0.4519882022670606,
            0.2868746952804135,
            0.1858063863788755,
            0.1226474645468182,
            0.08241349361759802,
            0.05631957130754608,
            0.03910882565740863,
            0.02757538030764436,
            0.01972934124013743,
            0.01431499907333587,
            0.01052753562249857,
            0.00784349664240552,
        ],
        quarterly: [
            [
                0.9246692839263495,
                1.210135555632407,
                -0.8530319927464597,
                0.9091727458488919,
                2.755148765139341,
            ],
            [
                0.2613805294719623,
                1.522737817498077,
                -1.721150156892338,
                0.2406864223307185,
                2.312876303721407,
            ],
            [
                0.08641354720519041,
                1.542486626312841,
                -1.921719547365662,
                0.07459559623817368,
                2.132089157103373,
            ],
            [
                0.03268603133823997,
                1.544002701810408,
                -1.98485638428114,
                0.02645817972915938,
                2.068817906590175,
            ],
        ],
    })
}

#[test]
fn independent_revision_forecast_path_and_uncertainty() -> Result<()> {
    check_vintage(VintageForecasts {
        cutoff: 120,
        source: Some("revised"),
        cross: Some(0.4),
        monthly: [
            -0.3083828421247346,
            -0.1823029779502996,
            -0.1104522402428951,
            -0.06845983279833316,
            -0.04334258443993347,
            -0.02799301383904513,
            -0.0184228698451306,
            -0.01234289988770875,
            -0.00841123534965886,
            -0.005825822862973117,
            -0.004098424443317665,
            -0.002926682313667679,
        ],
        quarterly: [
            [
                -0.6011380603179293,
                1.164379175028058,
                -2.391996686091413,
                -0.5885694140431715,
                1.146914525966753,
            ],
            [
                -0.1397954310773118,
                1.402776762367628,
                -2.096794278936728,
                -0.1276754921051969,
                1.776961642762777,
            ],
            [
                -0.03917700508249822,
                1.416930583191179,
                -1.992909781258838,
                -0.03351319787208704,
                1.896624441710009,
            ],
            [
                -0.01285092961995846,
                1.418586517068811,
                -1.962021296624872,
                -0.01029896031968766,
                1.928709759399876,
            ],
        ],
    })
}
