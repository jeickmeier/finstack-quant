//! Structural shock tests cover impact normalization, horizon-specific variance shares and
//! dated historical contributions.
//! Fixed controls from reference/shocks.R and the Stage 9.6 two-variable example.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    IdentificationMethod, ShockHistory, ShockInference, ShockResampling, ShockRestriction,
    ShockScale, ShockSource, ShockSpec, VarSpec, shocks,
};
use std::f64::consts::{FRAC_PI_2, PI};

fn compare(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&value, &reference)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (value - reference).abs() < tolerance,
            "entry {i}: {value} vs {reference}"
        );
    }
}

fn fixed() -> ShockSpec {
    ShockSpec {
        spec: VarSpec {
            names: vec!["output".into(), "prices".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        source: ShockSource::Fixed {
            coefficients: vec![0.4, 0.2, 0., 0.5],
            covariance: vec![4., 2., 2., 2.],
            history: Some(ShockHistory {
                initial: vec![1., 2.],
                periods: vec![10, 11],
                innovations: vec![2., 1., 0., 1.],
                deterministic: None,
            }),
        },
        method: IdentificationMethod::Cholesky,
        scales: vec![],
        cumulative: false,
        bands: vec![],
        events: vec![],
        inference: None,
    }
}

#[test]
fn one_step_impacts_two_step_shares_and_dated_history() -> Result<()> {
    let mut spec = fixed();
    spec.events = vec![11, 10];
    let fit = shocks(&spec)?;
    assert_eq!(fit.spec.names, ["output", "prices"]);
    compare(
        &fit.responses,
        &[2., 0., 1., 1., 1., 0.2, 0.5, 0.5, 0.5, 0.18, 0.25, 0.25],
        1e-11,
    );
    compare(
        &fit.fevd,
        &[
            1.,
            0.,
            0.5,
            0.5,
            0.9920634920634921,
            0.007936507936507936,
            0.5,
            0.5,
        ],
        1e-11,
    );
    let history = fit.history.unwrap();
    assert_eq!(history.periods, [10, 11]);
    compare(&history.initial, &[0.8, 1., 0.52, 0.5], 1e-11);
    compare(&history.deterministic, &[0.; 4], 1e-11);
    compare(&history.shocks, &[1., 0., 0., 1.], 1e-11);
    compare(&history.observations, &[2.8, 2., 1.52, 2.], 1e-11);
    compare(&history.reconstructed, &[2.8, 2., 1.52, 2.], 1e-11);
    compare(
        &history.contributions,
        &[2., 0., 1., 0., 1., 0., 0.5, 1.],
        1e-11,
    );
    assert_eq!(history.events[0].period, 11);
    compare(
        &history.events[0].contributions,
        &[0., 0., 0., 0., 0., 0., 0., 1.],
        1e-11,
    );
    compare(
        &history.events[1].contributions,
        &[2., 0., 1., 0., 1., 0., 0.5, 0.],
        1e-11,
    );
    Ok(())
}

#[test]
fn normalization_and_accumulation_leave_variance_and_history_in_original_units() -> Result<()> {
    let mut spec = fixed();
    spec.cumulative = true;
    spec.scales = vec![ShockScale {
        shock: 0,
        response: 0,
        target: -1.,
    }];
    let fit = shocks(&spec)?;
    compare(&fit.multipliers, &[-0.5, 1.], 1e-11);
    compare(
        &fit.responses,
        &[
            -1., 0., -0.5, 1., -1.5, 0.2, -0.75, 1.5, -1.75, 0.38, -0.875, 1.75,
        ],
        1e-11,
    );
    compare(
        &fit.fevd,
        &[
            1.,
            0.,
            0.5,
            0.5,
            0.9920634920634921,
            0.007936507936507936,
            0.5,
            0.5,
        ],
        1e-11,
    );
    compare(&fit.history.unwrap().shocks, &[1., 0., 0., 1.], 1e-11);
    Ok(())
}

#[test]
fn generalized_conditional_innovations_and_exact_band_energy_match_r_quadrature() -> Result<()> {
    let mut spec = fixed();
    spec.bands = vec![[0., FRAC_PI_2], [0., PI]];
    let fit = shocks(&spec)?;
    compare(
        &fit.generalized_responses,
        &[
            2.,
            std::f64::consts::SQRT_2,
            1.,
            std::f64::consts::SQRT_2,
            1.,
            0.848528137423857,
            0.5,
            std::f64::consts::FRAC_1_SQRT_2,
            0.5,
            0.480832611206852,
            0.25,
            0.353553390593274,
        ],
        1e-11,
    );
    compare(
        &fit.generalized,
        &[
            1.,
            0.5,
            0.5,
            1.,
            0.992063492063492,
            0.539682539682540,
            0.5,
            1.,
        ],
        1e-11,
    );
    compare(
        &fit.normalized,
        &[
            0.666666666666667,
            0.333333333333333,
            0.333333333333333,
            0.666666666666667,
            0.647668393782384,
            0.352331606217617,
            0.333333333333333,
            0.666666666666667,
        ],
        1e-11,
    );
    let low = &fit.frequency[0];
    compare(
        &low.structural,
        &[
            0.748658639828405,
            0.003968253968254,
            0.377323954473516,
            0.377323954473516,
        ],
        1e-11,
    );
    compare(
        &low.within,
        &[0.994727461905811, 0.005272538094189, 0.5, 0.5],
        1e-11,
    );
    compare(
        &low.generalized,
        &[
            0.748658639828405,
            0.421417406119265,
            0.377323954473516,
            0.754647908947033,
        ],
        1e-11,
    );
    compare(
        &low.normalized,
        &[
            0.488761599058959,
            0.275122244409469,
            0.251549302982344,
            0.503098605964688,
        ],
        1e-11,
    );
    compare(
        &low.within_generalized,
        &[
            0.639837592113126,
            0.360162407886874,
            0.333333333333333,
            0.666666666666667,
        ],
        1e-11,
    );
    compare(
        &fit.frequency[1].structural,
        &[0.992063492063492, 0.007936507936508, 0.5, 0.5],
        1e-11,
    );
    Ok(())
}

#[test]
fn noncommuting_var_two_matches_companion_powers_with_rotated_shocks() -> Result<()> {
    let mut spec = fixed();
    spec.spec.lags = 2;
    spec.spec.horizon = 4;
    spec.spec.intercept = true;
    spec.source = ShockSource::Fixed {
        coefficients: vec![0.1, 0.3, 0.2, 0., 0.1, -0.2, -0.1, 0.4, 0.2, -0.2],
        covariance: vec![1.25, 0., 0., 1.25],
        history: Some(ShockHistory {
            initial: vec![1., 2., 3., 4.],
            periods: vec![20, 21, 22, 23],
            innovations: vec![0.5, -1.5, 1., 2., -1.5, 2., 1., -0.5],
            deterministic: Some(vec![0., 0.5, 0.25, -0.25, 0., 0., -0.5, 0.]),
        }),
    };
    spec.method = IdentificationMethod::Supplied {
        impact: vec![1., 0.5, -0.5, 1.],
    };
    let fit = shocks(&spec)?;
    compare(
        &fit.responses,
        &[
            1., 0.5, -0.5, 1., 0.2, 0.35, -0.3, 0.35, -0.05, 0.275, 0.16, 0.005, -0.013, 0.1185,
            0.169, -0.0255, 0.0459, 0.03095, 0.0269, 0.03195,
        ],
        1e-11,
    );
    let hist = fit.history.unwrap();
    compare(&hist.shocks, &[1., -1., 0., 2., -2., 1., 1., 0.], 1e-11);
    compare(
        &hist.initial,
        &[1.9, 1.1, 1.19, 0.05, 0.477, 0.061, 0.1603, 0.2047],
        1e-11,
    );
    compare(
        &hist.deterministic,
        &[0.1, 0.3, 0.44, -0.34, 0.194, -0.42, -0.4598, -0.2314],
        1e-11,
    );
    compare(
        &hist.reconstructed,
        &[2.5, -0.1, 2.48, 1.06, -0.454, 2.496, 1.069, 0.6278],
        1e-11,
    );
    Ok(())
}

fn estimated() -> ShockSpec {
    let mut spec = fixed();
    spec.spec.intercept = true;
    spec.cumulative = true;
    spec.source = ShockSource::Estimated {
        values: vec![
            1., 3., 2., 1., 3., 2., 0., -2., 1., -1., -2., 3., -1., 0., 2., 4., 0., 1., -1., -2.,
            4., 2., -2., 1., 0., -1., 1., 3., 3., -1., -3., 2.,
        ],
        periods: Some((1980..1996).collect()),
    };
    spec
}

#[test]
fn estimated_history_and_cumulative_gaussian_bands_match_r_delta_reference() -> Result<()> {
    let mut spec = estimated();
    spec.inference = Some(ShockInference::Theoretical { level: 0.95 });
    let fit = shocks(&spec)?;
    let hist = fit.history.unwrap();
    assert_eq!(hist.periods, (1981..1996).collect::<Vec<_>>());
    compare(
        &hist.reconstructed,
        &[
            2., 1., 3., 2., 0., -2., 1., -1., -2., 3., -1., 0., 2., 4., 0., 1., -1., -2., 4., 2.,
            -2., 1., 0., -1., 1., 3., 3., -1., -3., 2.,
        ],
        1e-11,
    );
    let ci = fit.intervals.unwrap();
    compare(
        &ci.response_lower,
        &[
            1.21184076495,
            0.,
            -0.63694532648,
            1.0788584286,
            0.0814379177,
            -0.8096491233,
            -0.76400332622,
            0.18132540767,
            0.86494577287,
            -0.20227404948,
            -0.50002816784,
            0.78302844698,
        ],
        1e-7,
    );
    compare(
        &ci.response_upper,
        &[
            2.56241659964,
            0.,
            1.07052528628,
            2.28122772076,
            2.30107178042,
            0.92432941609,
            1.36806186274,
            1.90762023323,
            2.04204253032,
            0.23083240566,
            0.9162459968,
            1.79696105517,
        ],
        1e-7,
    );
    compare(
        &ci.fevd_lower,
        &[
            1.,
            0.,
            -0.11102887089,
            0.85621476236,
            0.97467156875,
            -0.02370429262,
            -0.08978009865,
            0.87713996487,
        ],
        1e-7,
    );
    compare(
        &ci.fevd_upper,
        &[
            1.,
            0.,
            0.14378523765,
            1.11102887088,
            1.02370429262,
            0.02532843125,
            0.12286003513,
            1.08978009866,
        ],
        1e-7,
    );
    Ok(())
}

fn bootstrap(resampling: ShockResampling, draws: usize, kilian: Option<usize>) -> ShockInference {
    ShockInference::Bootstrap {
        level: 0.85,
        draws,
        seed: 75312,
        resampling,
        kilian,
    }
}

#[test]
fn resampled_cumulative_percentiles_match_exhaustive_finite_sample_laws() -> Result<()> {
    // Absolute thresholds are fixed by exhaustive enumeration in reference/shocks.R.
    // All reported quantiles are interior to jumps of the corresponding discrete CDF.
    let mut spec = fixed();
    spec.spec.names = vec!["balance".into()];
    spec.source = ShockSource::Estimated {
        values: vec![1., 1., -1., -1., 1., 1., -1., -1., 1.],
        periods: None,
    };
    spec.cumulative = true;
    spec.scales = vec![ShockScale {
        shock: 0,
        response: 0,
        target: 1.,
    }];
    for (resampling, draws) in [
        (ShockResampling::Iid, 4096),
        (ShockResampling::Wild, 4096),
        (ShockResampling::Block { length: 2 }, 16384),
    ] {
        spec.inference = Some(bootstrap(resampling, draws, None));
        let intervals = shocks(&spec)?.intervals.unwrap();
        assert_eq!(intervals.attempts, draws);
        assert!(intervals.rejected_fits > 0);
        assert_eq!(intervals.paths, intervals.refits);
        compare(&intervals.response_lower, &[1., 0.5, 0.75], 1e-11);
        compare(&intervals.response_upper, &[1., 1.5, 1.75], 1e-11);
        compare(&intervals.fevd_lower, &[1., 1.], 1e-11);
        compare(&intervals.fevd_upper, &[1., 1.], 1e-11);
    }
    Ok(())
}

#[test]
fn aligned_proxy_resampling_keeps_target_impacts_fully_explained() -> Result<()> {
    // R's first-equation residuals are a perfect proxy. After every paired
    // resample, projecting the first innovation on the new regressors changes
    // the proxy only by a vector orthogonal to every refitted residual.
    let mut spec = estimated();
    spec.method = IdentificationMethod::Proxy {
        instrument: vec![
            1.559900511261572,
            3.000829072820229,
            0.339367141080558,
            0.357883100732347,
            -2.303578831007323,
            -2.558104186817742,
            0.916954539173691,
            -0.101561420478099,
            -1.744507392565981,
            2.985214868039243,
            -1.287964626226337,
            -1.489_843_857_952_19,
            0.323752936299572,
            2.559900511261573,
            -2.558242365621113,
        ],
        target: 0,
        level: 0.95,
    };
    for resampling in [
        ShockResampling::Iid,
        ShockResampling::Block { length: 3 },
        ShockResampling::Wild,
    ] {
        spec.inference = Some(bootstrap(resampling, 32, None));
        let fit = shocks(&spec)?;
        assert!(fit.proxy.is_some());
        compare(&fit.fevd[..2], &[1., 0.], 1e-11);
        let intervals = fit.intervals.unwrap();
        compare(&intervals.fevd_lower[..2], &[1., 0.], 1e-11);
        compare(&intervals.fevd_upper[..2], &[1., 0.], 1e-11);
    }
    Ok(())
}

#[test]
fn kilian_adjustment_and_nested_reidentification_keep_complete_rotations() -> Result<()> {
    let mut spec = estimated();
    spec.method = IdentificationMethod::Rotations {
        restrictions: vec![
            ShockRestriction::Zero {
                response: 0,
                shock: 1,
                horizon: 0,
            },
            ShockRestriction::Sign {
                response: 0,
                shock: 0,
                horizon: 0,
                positive: true,
            },
        ],
        draws: 3,
        budget: 100,
        seed: 789,
        uhlig: false,
    };
    spec.scales = vec![ShockScale {
        shock: 0,
        response: 0,
        target: 2.,
    }];
    spec.inference = Some(bootstrap(ShockResampling::Iid, 16, Some(32)));
    let fit = shocks(&spec)?;
    let intervals = fit.intervals.unwrap();
    assert_eq!(intervals.refits, 16);
    assert_eq!(intervals.paths, 48);
    compare(&intervals.response_lower[..2], &[2., 0.], 1e-11);
    compare(&intervals.response_upper[..2], &[2., 0.], 1e-11);
    compare(&intervals.fevd_lower[..2], &[1., 0.], 1e-11);
    assert_eq!(shocks(&spec)?.intervals.unwrap(), intervals);
    Ok(())
}

#[test]
fn rejects_invalid_scaling_frequency_events_and_inference() {
    let mut spec = fixed();
    spec.scales = vec![ShockScale {
        shock: 1,
        response: 0,
        target: 1.,
    }];
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec.scales.clear();
    spec.bands = vec![[PI, 0.]];
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec.bands.clear();
    spec.events = vec![12];
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec.events.clear();
    spec.inference = Some(ShockInference::Theoretical { level: 0.95 });
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec = estimated();
    for config in [
        ShockInference::Theoretical { level: 1. },
        bootstrap(ShockResampling::Iid, 1, None),
        bootstrap(ShockResampling::Block { length: 1 }, 12, None),
        bootstrap(ShockResampling::Iid, 4, Some(1)),
        bootstrap(ShockResampling::Iid, usize::MAX, None),
    ] {
        spec.inference = Some(config);
        assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    }
    spec = estimated();
    if let ShockSource::Estimated {
        periods: Some(t), ..
    } = &mut spec.source
    {
        t[1] = 1999;
    }
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec = fixed();
    spec.spec.horizon = usize::MAX;
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
}

#[test]
fn narrative_uses_the_history_period_and_rejects_an_unmatched_index() -> Result<()> {
    let mut spec = fixed();
    let rotation = |date| IdentificationMethod::Rotations {
        restrictions: vec![
            ShockRestriction::Zero {
                response: 0,
                shock: 1,
                horizon: 0,
            },
            ShockRestriction::Narrative {
                date,
                shock: 0,
                positive: true,
            },
        ],
        draws: 2,
        budget: 100,
        seed: 789,
        uhlig: false,
    };
    spec.method = rotation(10);
    let history = shocks(&spec)?.history.unwrap();
    compare(&history.shocks[..2], &[1., 0.], 1e-11);
    compare(&history.reconstructed, &[2.8, 2., 1.52, 2.], 1e-11);
    spec.method = rotation(0);
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    Ok(())
}

#[test]
fn gaussian_bands_include_uncertainty_in_the_impact_normalizer() -> Result<()> {
    let mut spec = estimated();
    spec.cumulative = false;
    spec.scales = vec![ShockScale {
        shock: 0,
        response: 1,
        target: -0.25,
    }];
    spec.inference = Some(ShockInference::Theoretical { level: 0.95 });
    let fit = shocks(&spec)?;
    let ci = fit.intervals.unwrap();
    let first_shock = |path: &[f64]| path.iter().step_by(2).copied().collect::<Vec<_>>();
    compare(
        &first_shock(&fit.responses),
        &[
            -2.1762176037468204,
            -0.25,
            0.8024746272357572,
            -0.09829708042603423,
            -0.30241169663121015,
            0.10830799678035245,
        ],
        1e-11,
    );
    compare(
        &first_shock(&ci.response_lower),
        &[
            -10.710873037283688,
            -0.25,
            -2.590367665792181,
            -1.4007393715063232,
            -1.8038132005695204,
            -0.8723626080436171,
        ],
        1e-7,
    );
    compare(
        &first_shock(&ci.response_upper),
        &[
            6.358437829790047,
            -0.25,
            4.1953169202636955,
            1.204145210654255,
            1.1989898073071,
            1.088978601604322,
        ],
        1e-7,
    );
    Ok(())
}

#[test]
fn historical_rows_are_complete_finite_and_unique_by_period() {
    let mut spec = fixed();
    spec.events = vec![10, 10];
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec.events.clear();
    if let ShockSource::Fixed {
        history: Some(history),
        ..
    } = &mut spec.source
    {
        history.initial.pop();
    }
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec = fixed();
    if let ShockSource::Fixed {
        history: Some(history),
        ..
    } = &mut spec.source
    {
        history.deterministic = Some(vec![0., 0.]);
    }
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    if let ShockSource::Fixed {
        history: Some(history),
        ..
    } = &mut spec.source
    {
        history.deterministic = Some(vec![0., f64::NAN, 0., 0.]);
    }
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
    spec = fixed();
    if let ShockSource::Fixed { history, .. } = &mut spec.source {
        *history = None;
    }
    spec.events = vec![10];
    assert!(matches!(shocks(&spec), Err(Error::Validation(_))));
}
