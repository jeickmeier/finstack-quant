//! Analytic IV examples with orthogonal contrasts and known structural errors.

use finstack_quant_core::ErrorKind;
use finstack_quant_econ::{Covariance, IvSpec, PanelIndex, TestLaw, anderson_rubin, iv};

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 * expected.abs().max(1.0),
        "{actual} != {expected}"
    );
}

fn spec(covariance: Covariance) -> IvSpec {
    IvSpec {
        controls: vec![],
        instruments: vec!["assignment".into()],
        treatment: "participation".into(),
        intercept: true,
        covariance,
        level: 0.95,
        panel: None,
    }
}

#[test]
fn overidentified_model_uses_structural_errors_and_excludes_only_instruments() {
    // Walsh contrasts have mean zero, pairwise inner products zero and squared
    // norm 8. Mixing the instrument columns forces a non-diagonal joint test.
    let controls = [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0];
    let mut instruments = Vec::new();
    let mut d = Vec::new();
    let mut y = Vec::new();
    let mut errors = Vec::new();
    for (i, &x) in controls.iter().enumerate() {
        let a = if i & 2 == 0 { 1.0 } else { -1.0 };
        let b = if i & 1 == 0 { 1.0 } else { -1.0 };
        let noise = x * a;
        let dose = 1.0 + 2.0 * x + a + b + noise;
        instruments.extend([a, a + b]);
        d.push(dose);
        y.push(6.0 - x + 3.0 * dose + 2.0 * noise);
        errors.push(2.0 * noise);
    }
    for covariance in [Covariance::Classical, Covariance::Hc1] {
        let mut design = spec(covariance);
        design.controls.push("baseline".into());
        design.instruments.push("encouragement".into());
        let result = iv(&controls, &y, &d, &instruments, &design).unwrap();
        assert!(result.panel.is_none());
        let fit = result.fit;
        assert_eq!(fit.names, ["intercept", "baseline", "participation"]);
        assert_eq!((fit.rank, fit.residual_df), (3, 5));
        for (&coefficient, expected) in fit.coefficients.iter().zip([6.0, -1.0, 3.0]) {
            close(coefficient, expected);
        }
        for (&error, &expected) in fit.residuals.iter().zip(&errors) {
            close(error, expected);
        }
        // RSS is 32. Second-stage fitted-value errors would give RSS = 200.
        close(fit.rss, 32.0);
        close(fit.covariance[0][0], 1.2);
        close(fit.covariance[0][2], -0.4);
        close(fit.covariance[1][2], -0.8);
        close(fit.covariance[2][2], 0.4);
        close(result.partial_r_squared, 2.0 / 3.0);
        let first = result.first_stage;
        assert_eq!((first.null, first.df, first.n_obs), (None, 2, 8));
        let ar = anderson_rubin(&controls, &y, &d, &instruments, &design, 2.0).unwrap();
        assert_eq!(ar.null, Some(2.0));
        assert_eq!(ar.df, 2);
        assert_eq!(ar.law, first.law);
        if covariance == Covariance::Classical {
            assert_eq!(first.law, TestLaw::F);
            assert_eq!(first.denominator_df, Some(4));
            close(first.statistic.unwrap(), 4.0);
            close(first.p_value.unwrap(), 1.0 / 9.0);
            close(ar.statistic.unwrap(), 4.0 / 9.0);
            close(ar.p_value.unwrap(), 81.0 / 121.0);
        } else {
            assert_eq!(first.law, TestLaw::ChiSquared);
            assert_eq!(first.denominator_df, None);
            close(first.statistic.unwrap(), 8.0);
            close(first.p_value.unwrap(), (-4.0_f64).exp());
            close(ar.statistic.unwrap(), 8.0 / 9.0);
            close(ar.p_value.unwrap(), (-4.0_f64 / 9.0).exp());
        }
    }
}

#[test]
fn heteroskedastic_structural_residuals_change_hc1_inference() {
    let z = [-2.0, -1.0, 0.0, 1.0, 2.0];
    let noise = [1.0, -2.0, 2.0, -2.0, 1.0];
    let d: Vec<_> = z.iter().zip(noise).map(|(x, u)| x + u).collect();
    let y: Vec<_> = d
        .iter()
        .zip(noise)
        .map(|(d, u)| 7.0 + 2.0 * d + 3.0 * u)
        .collect();
    let ordinary = iv(&[], &y, &d, &z, &spec(Covariance::Classical)).unwrap();
    let robust = iv(&[], &y, &d, &z, &spec(Covariance::Hc1)).unwrap();
    // Sum of squared noise is 14, sum of squared instrument times squared
    // noise is 16. The structural noise is three times the first-stage noise.
    close(ordinary.fit.covariance[1][1], 4.2);
    close(robust.fit.covariance[1][1], 2.4);
    close(ordinary.first_stage.statistic.unwrap(), 15.0 / 7.0);
    close(robust.first_stage.statistic.unwrap(), 3.75);
    let ar = anderson_rubin(&[], &y, &d, &z, &spec(Covariance::Hc1), 1.0).unwrap();
    close(ar.statistic.unwrap(), 3.75 / 16.0);
}

#[test]
fn panel_iv_absorbs_the_same_effects_in_both_stages_and_clusters_retained_rows() {
    let mut entities = vec![-42];
    let mut periods = vec![0];
    let mut z = vec![15.0];
    let mut d = vec![84.0];
    let mut y = vec![-23.0];
    for i in 0..4 {
        for t in -1..=1 {
            let instrument = if i < 2 { t } else { -t } as f64;
            let noise = if i % 2 == 0 { t } else { -t } as f64;
            let dose = instrument + noise + f64::from(2 * i - 5 * t);
            entities.push(i);
            periods.push(t);
            z.push(instrument + f64::from(i + t));
            d.push(dose);
            y.push(3.0 * dose + 2.0 * noise + f64::from(8 * i + 3 * t));
        }
    }
    let mut design = spec(Covariance::Cr0);
    design.intercept = false;
    design.panel = Some(PanelIndex {
        entities,
        periods,
        time_effects: true,
    });
    let result = iv(&[], &y, &d, &z, &design).unwrap();
    let sample = result.panel.unwrap();
    assert_eq!(sample.singleton_rows, [0]);
    assert_eq!(sample.rows, (1..=12).collect::<Vec<_>>());
    assert_eq!(sample.absorbed_rank, 6);
    assert_eq!(result.fit.rows, sample.rows);
    assert_eq!((result.fit.rank, result.fit.residual_df), (7, 5));
    close(result.fit.coefficients[0], 3.0);
    close(result.fit.covariance[0][0], 1.0);
    close(result.partial_r_squared, 0.5);
    assert_eq!(result.first_stage.law, TestLaw::ChiSquared);
    close(result.first_stage.statistic.unwrap(), 4.0);
    let ar = anderson_rubin(&[], &y, &d, &z, &design, 2.0).unwrap();
    assert_eq!(ar.n_obs, 12);
    close(ar.statistic.unwrap(), 4.0 / 9.0);

    design.covariance = Covariance::Cr1;
    let corrected = iv(&[], &y, &d, &z, &design).unwrap();
    close(corrected.fit.covariance[0][0], (4.0 / 3.0) * (11.0 / 5.0));
    let absorbed: Vec<_> = design
        .panel
        .as_ref()
        .unwrap()
        .entities
        .iter()
        .map(|&id| f64::from(id))
        .collect();
    assert!(iv(&[], &y, &d, &absorbed, &design).is_err());
    design.intercept = true;
    assert!(iv(&[], &y, &d, &z, &design).is_err());
}

#[test]
fn ar_survives_loss_of_projected_treatment_rank_and_weak_identification() {
    let design = spec(Covariance::Classical);
    let z = [-1.0, -1.0, 1.0, 1.0];
    let noise = [-1.0, 1.0, -1.0, 1.0];
    let y = [-3.0, 1.0, -1.0, 3.0];
    let err = iv(&[], &y, &noise, &z, &design).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    // Under the null, y - d = z + noise. Ordinary least squares gives
    // slope one, residual sum of squares four, variance 1/2.
    let ar = anderson_rubin(&[], &y, &noise, &z, &design, 1.0).unwrap();
    assert_eq!((ar.df, ar.denominator_df), (1, Some(2)));
    close(ar.statistic.unwrap(), 2.0);
    close(ar.p_value.unwrap(), 1.0 - 1.0 / 2.0_f64.sqrt());

    let weak: Vec<_> = noise.iter().zip(z).map(|(u, z)| u + 1e-5 * z).collect();
    let result = iv(&[], &y, &weak, &z, &design).unwrap();
    close(result.fit.coefficients[1], 1e5);
    close(result.partial_r_squared * 1e10, 1.0 / (1.0 + 1e-10));
    assert!(result.first_stage.p_value.unwrap() > 0.99);
    let ar = anderson_rubin(&[], &y, &weak, &z, &design, 1.0).unwrap();
    close(ar.statistic.unwrap(), 2.0 * (1.0 - 1e-5_f64).powi(2));
}

#[test]
fn projected_rank_is_invariant_to_controls_in_the_excluded_instrument() {
    // These contrasts are mutually orthogonal, also within the two panels.
    let y = [1., 1., -1., -1., 1., 1., -1., -1.];
    let d = [1., -1., 1., -1., 1., -1., 1., -1.];
    for panel in [false, true] {
        let mut design = spec(Covariance::Hc1);
        design.controls.push("x".into());
        let estimator = iv;
        let x = if panel {
            design.panel = Some(PanelIndex {
                entities: vec![0, 0, 0, 0, 1, 1, 1, 1],
                periods: vec![0, 1, 2, 3, 0, 1, 2, 3],
                time_effects: false,
            });
            design.intercept = false;
            design.covariance = Covariance::Cr1;
            [1., -1., -1., 1., 1., -1., -1., 1.]
        } else {
            [1., 1., 1., 1., -1., -1., -1., -1.]
        };
        for shift in [0., 1000.] {
            let z: Vec<_> = y.iter().zip(x).map(|(y, x)| y + shift * x).collect();
            for included in [0., 1e6] {
                let dose = std::array::from_fn::<_, 8, _>(|i| d[i] + included * x[i]);
                let err = estimator(&x, &y, &dose, &z, &design).unwrap_err();
                assert_eq!(err.kind(), ErrorKind::Validation);
                assert!(err.to_string().contains("projected treatment"));
            }
            assert!(anderson_rubin(&x, &y, &d, &z, &design, 1.).is_ok());

            // A genuine projection onto the same instrument still survives
            // rescaling and a simultaneous row permutation.
            let relevant = std::array::from_fn::<_, 8, _>(|i| y[i] + d[i]);
            let z: Vec<_> = z.iter().map(|v| v * 1e-6).collect();
            let fit = estimator(&x, &y, &relevant, &z, &design).unwrap();
            close(*fit.fit.coefficients.last().unwrap(), 1.);
            close(fit.partial_r_squared, 0.5);
            let reverse = |values: &[f64]| values.iter().copied().rev().collect::<Vec<_>>();
            let fit = estimator(
                &reverse(&x),
                &reverse(&y),
                &reverse(&relevant),
                &reverse(&z),
                &design,
            )
            .unwrap();
            close(*fit.fit.coefficients.last().unwrap(), 1.);
            close(fit.partial_r_squared, 0.5);
        }
    }
}

#[test]
fn singular_joint_covariance_and_exact_first_stage_are_explicitly_unavailable() {
    let d = [1.0, -1.0, 1.0, 1.0];
    let y = [1.0, 2.0, 3.0, 4.0];
    let mut design = spec(Covariance::Hc1);
    design.intercept = false;
    let exact = iv(&[], &y, &d, &d, &design).unwrap();
    close(exact.partial_r_squared, 1.0);
    assert!(exact.first_stage.unavailable.is_some());
    assert_eq!(exact.first_stage.statistic, None);
    assert_eq!(exact.first_stage.p_value, None);

    design.instruments.push("second".into());
    let z = [1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0];
    // Only the first pair has nonzero residuals. Its score vectors are collinear.
    let result = iv(&[], &y, &d, &z, &design).unwrap();
    assert!(result.first_stage.unavailable.unwrap().contains("singular"));
    assert_eq!(result.first_stage.statistic, None);
}

#[test]
fn iv_rejects_invalid_inputs_before_projection() {
    let mut design = spec(Covariance::Hc1);
    let z = [-1.0, 0.0, 1.0, 2.0];
    let d = [1.0, 2.0, 4.0, 7.0];
    let y = [8.0, 6.0, 0.0, -2.0];
    assert!(iv(&[], &y, &d[1..], &z, &design).is_err());
    assert!(iv(&[], &y, &d, &z[1..], &design).is_err());
    assert!(iv(&[1.0], &y, &d, &z, &design).is_err());
    assert!(iv(&[], &y, &d, &[0.0, 1.0, f64::NAN, 3.0], &design).is_err());
    assert!(anderson_rubin(&[], &y, &d, &z, &design, f64::INFINITY).is_err());
    design.controls.push("assignment".into());
    assert!(iv(&d, &y, &d, &z, &design).is_err());
    design.controls[0] = "x".into();
    assert!(iv(&z, &y, &d, &z, &design).is_err());
    design.controls.clear();
    design.covariance = Covariance::Hc3;
    assert!(iv(&[], &y, &d, &z, &design).is_err());
    design.instruments.clear();
    assert!(iv(&[], &y, &d, &[], &design).is_err());
}

#[test]
fn external_iv_and_explicit_dummy_panel_match_linearmodels() {
    #[derive(serde::Deserialize)]
    struct Case {
        spec: IvSpec,
        controls: Vec<f64>,
        instruments: Vec<f64>,
        treatment: Vec<f64>,
        y: Vec<f64>,
        null: f64,
        beta: Vec<f64>,
        residuals: Vec<f64>,
        covariance: Vec<Vec<f64>>,
        partial: f64,
        first: [f64; 2],
        ar: [f64; 2],
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "../golden/iv.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 4);
    let abs = suite.meta.extra["abs_tolerance"].as_f64().unwrap();
    let rel = suite.meta.extra["rel_tolerance"].as_f64().unwrap();
    let check = |a: f64, b: f64| assert!((a - b).abs() <= abs + rel * b.abs(), "{a} != {b}");
    for c in suite.cases {
        let result = iv(&c.controls, &c.y, &c.treatment, &c.instruments, &c.spec).unwrap();
        let ar = anderson_rubin(
            &c.controls,
            &c.y,
            &c.treatment,
            &c.instruments,
            &c.spec,
            c.null,
        )
        .unwrap();
        assert_eq!(result.fit.coefficients.len(), c.beta.len());
        assert_eq!(result.fit.rows, (0..c.y.len()).collect::<Vec<_>>());
        for (i, &b) in c.beta.iter().enumerate() {
            check(result.fit.coefficients[i], b);
            for (j, &v) in c.covariance[i].iter().enumerate() {
                check(result.fit.covariance[i][j], v);
            }
        }
        for (i, &v) in c.residuals.iter().enumerate() {
            check(result.fit.residuals[i], v);
        }
        check(result.partial_r_squared, c.partial);
        for (test, [statistic, p]) in [(result.first_stage, c.first), (ar, c.ar)] {
            assert_eq!(test.df, 2);
            check(test.statistic.unwrap(), statistic);
            let actual = test.p_value.unwrap();
            if p == 0.0 {
                assert_eq!(actual, 0.0);
            } else {
                // Log tails retain relative precision below the absolute tolerance.
                check(actual.ln(), p.ln());
            }
        }
    }
}

#[test]
fn anderson_rubin_cancellation_floor_rejects_zero_signal_at_large_offset() {
    let instruments = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
    let d = [1.1, 2.3, 3.7, 4.1, 5.9, 6.2, 7.8, 8.4];
    let shift = 1e14;
    let null = 2.5;
    let cancelled: Vec<_> = d.iter().map(|&v| shift + null * v).collect();
    let design = spec(Covariance::Classical);
    let cancelled_ar = anderson_rubin(&[], &cancelled, &d, &instruments, &design, null).unwrap();
    assert!(cancelled_ar.statistic.is_none());
    assert!(cancelled_ar.p_value.is_none());
    assert!(cancelled_ar.unavailable.is_some());

    let signal = [0.5, -0.5, 0.25, -0.25, 0.5, -0.5, -0.25, 0.25];
    let shifted: Vec<_> = d
        .iter()
        .zip(signal)
        .map(|(&v, s)| shift + null * v + s)
        .collect();
    let base: Vec<_> = d.iter().zip(signal).map(|(&v, s)| null * v + s).collect();
    let ar_shifted = anderson_rubin(&[], &shifted, &d, &instruments, &design, null).unwrap();
    let ar_base = anderson_rubin(&[], &base, &d, &instruments, &design, null).unwrap();
    close(ar_shifted.statistic.unwrap(), ar_base.statistic.unwrap());
}
