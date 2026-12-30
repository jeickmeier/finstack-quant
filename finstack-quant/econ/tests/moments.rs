//! Moment estimation checks distinguish exactly identified fits from models with testable
//! excess restrictions.
//! External references, analytical checks and callback contracts. See reference/moments.md.

use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    AutocovarianceSpec, MomentSpec, MomentWeighting, ParameterBound, SmmSpec, autocovariances,
    nonlinear_gmm, smm,
};
use nalgebra::{Matrix3x2, Vector2};

fn location(weighting: MomentWeighting) -> MomentSpec {
    MomentSpec {
        parameters: vec!["location".into()],
        moments: vec!["mean".into()],
        observed: vec![vec![1.], vec![2.], vec![6.]],
        initial: vec![2.],
        weighting,
        weight: None,
        bounds: None,
        center: false,
        bandwidth: 0,
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-7,
        "{actual} differs from {expected}"
    );
}

#[test]
fn scalar_location_has_no_overidentification_test() -> Result<()> {
    for weighting in [
        MomentWeighting::Identity,
        MomentWeighting::Optimal,
        MomentWeighting::TwoStep,
        MomentWeighting::Iterated,
        MomentWeighting::Cue,
    ] {
        let fit = nonlinear_gmm(&location(weighting), |theta| Ok(vec![theta.to_vec(); 3]))?;
        close(fit.coefficients[0], 3.);
        close(fit.objective, 0.);
        close(fit.covariance[0][0], 1.5555555555555556);
        close(fit.jacobian[0][0], -1.);
        assert!(fit.test.is_none());
        assert!(!fit.updates.is_empty());
        for update in fit.updates {
            assert_eq!(update.rank, 1);
            close(update.condition, 1.);
        }
    }
    for weight in [0.001, 1., 90000.] {
        let mut spec = location(MomentWeighting::Supplied);
        spec.weight = Some(vec![vec![weight]]);
        spec.bandwidth = 1;
        let fit = nonlinear_gmm(&spec, |theta| Ok(vec![theta.to_vec(); 3]))?;
        close(fit.weight[0][0], weight);
        close(fit.coefficients[0], 3.);
        close(fit.moment_covariance[0][0], 4.333333333333333);
        assert!(fit.test.is_none());
    }
    Ok(())
}

#[test]
fn interval_transform_and_structural_derivative_are_distinct() -> Result<()> {
    let mut spec = location(MomentWeighting::Identity);
    spec.bounds = Some(vec![ParameterBound {
        lower: Some(0.),
        upper: Some(6.),
    }]);
    let fit = nonlinear_gmm(&spec, |theta| Ok(vec![theta.to_vec(); 3]))?;
    close(fit.coefficients[0], 3.);
    close(fit.unconstrained[0], 0.);
    close(fit.transform_jacobian[0], 1.5);
    close(fit.jacobian[0][0], -1.);
    close(fit.covariance[0][0], 1.5555555555555556);
    spec.initial = vec![0.];
    assert!(nonlinear_gmm(&spec, |theta| Ok(vec![theta.to_vec(); 3])).is_err());
    Ok(())
}

#[test]
fn overidentified_mds_pilot_matches_published_gmm_spec_test() -> Result<()> {
    // Original ordered R sample and preformed observation-level design columns.
    let mut observed = Vec::new();
    let mut design = Vec::new();
    for line in include_str!("data/moments.csv").lines().skip(1) {
        let row: Vec<_> = line.split(',').map(|s| s.parse::<f64>().unwrap()).collect();
        observed.push(vec![row[0], row[4], row[5]]);
        design.push(Matrix3x2::new(1., row[1], row[2], row[6], row[3], row[7]));
    }
    let spec = MomentSpec {
        observed,
        parameters: vec!["constant".into(), "slope".into()],
        moments: vec!["constant".into(), "z1".into(), "z2".into()],
        // Independent first-stage IV fit, as used by gmm's linear formula path.
        initial: vec![1.1490191694445444, 0.6325807095818895],
        weighting: MomentWeighting::Optimal,
        center: true,
        bandwidth: 0,
        bounds: None,
        weight: None,
    };
    let fit = nonlinear_gmm(&spec, |theta| {
        let beta = Vector2::from_column_slice(theta);
        Ok(design
            .iter()
            .map(|m| (m * beta).as_slice().to_vec())
            .collect())
    })?;
    assert_eq!(fit.nobs, 200);
    assert_eq!(fit.updates[0].rank, 3);
    close(fit.updates[0].condition, 1.609693072499653);
    close(fit.weight[0][1], 0.01961183030330176);
    close(fit.coefficients[0], 1.1475061072304333);
    close(fit.coefficients[1], 0.6358179540873119);
    close(fit.objective, 0.0002422590118704607);
    close(fit.covariance[0][0], 0.005903665138447346);
    close(fit.covariance[0][1], -0.0002187530199457482);
    close(fit.covariance[1][1], 0.006970459204981667);
    let test = fit.test.unwrap();
    assert_eq!(test.df, 1);
    close(test.hansen_j, 0.04845180237409213);
    close(test.p_value, 0.825779489324426);
    close(test.mmsc_aic, -1.951548197625908);
    close(test.mmsc_bic, -5.249865564173944);
    close(test.mmsc_hqic, -3.3030006748302405);
    Ok(())
}

#[test]
fn centered_two_step_iterated_and_cue_match_known_diagonal_covariance() -> Result<()> {
    for weighting in [
        MomentWeighting::TwoStep,
        MomentWeighting::Iterated,
        MomentWeighting::Cue,
    ] {
        let mut spec = location(weighting);
        spec.observed = vec![vec![0., 1.], vec![0., 5.], vec![2., 1.], vec![2., 5.]];
        spec.moments.push("second".into());
        spec.initial = vec![0.5];
        spec.center = true;
        let fit = nonlinear_gmm(&spec, |theta| Ok(vec![vec![theta[0], theta[0]]; 4]))?;
        close(fit.coefficients[0], 1.4);
        close(fit.objective, 0.8);
        close(fit.covariance[0][0], 0.2);
        close(fit.test.unwrap().hansen_j, 3.2);
        close(fit.updates.last().unwrap().condition, 4.);
        assert!(fit.updates.len() >= 2);
    }
    Ok(())
}

#[test]
fn simulated_location_discards_burn_in_and_scales_variance_by_retained_length() -> Result<()> {
    for (draws, length, ratio, multiplier, variance) in [
        (vec![99., 1.], 1, 0.3333333333333333, 4., 6.222222222222222),
        (vec![99., 0., 1., 2.], 3, 1., 2., 3.111111111111111),
        (
            vec![99., 0., 1., 2., 0., 1., 2.],
            6,
            2.,
            1.5,
            2.3333333333333335,
        ),
    ] {
        for weighting in [MomentWeighting::Identity, MomentWeighting::TwoStep] {
            let mut model = location(weighting);
            model.initial = vec![1.];
            let spec = SmmSpec {
                model,
                simulation_length: length,
                burn_in: 1,
                seed: None,
                innovations: Some(draws.clone()),
            };
            let fit = smm(&spec, |theta, path| {
                assert_eq!(path, draws);
                Ok(path.iter().map(|z| vec![theta[0] + z]).collect())
            })?;
            close(fit.coefficients[0], 2.);
            close(fit.simulation_ratio.unwrap(), ratio);
            close(fit.simulation_multiplier, multiplier);
            close(fit.covariance[0][0], variance);
        }
    }
    Ok(())
}

#[test]
fn seeded_path_is_fixed_and_reproducible() -> Result<()> {
    let mut spec = SmmSpec {
        model: location(MomentWeighting::Identity),
        simulation_length: 3,
        burn_in: 1,
        seed: Some(101),
        innovations: None,
    };
    let mut saved = None;
    let mut calls = 0;
    for _ in 0..2 {
        smm(&spec, |theta, path| {
            assert_eq!(path.len(), 4);
            assert_eq!(saved.get_or_insert_with(|| path.to_vec()), path);
            calls += 1;
            Ok(path.iter().map(|z| vec![theta[0] + z]).collect())
        })?;
    }
    assert!(calls > 2);
    spec.innovations = Some(vec![0.; 4]);
    assert!(smm(&spec, |_, _| Ok(Vec::new())).is_err());
    spec.seed = None;
    spec.simulation_length = usize::MAX;
    assert!(smm(&spec, |_, _| Ok(Vec::new())).is_err());
    Ok(())
}

#[test]
fn callback_failures_are_terminal_and_weights_must_be_resolved() {
    let mut spec = location(MomentWeighting::Identity);
    let mut calls = 0;
    let error = nonlinear_gmm(&spec, |theta| {
        calls += 1;
        if calls == 2 {
            return Err(Error::Validation("failed probe".into()));
        }
        Ok(vec![theta.to_vec(); 3])
    })
    .unwrap_err();
    assert_eq!(calls, 2);
    assert!(error.to_string().contains("failed probe"));
    let mut first = true;
    assert!(
        nonlinear_gmm(&spec, |theta| {
            let count = if first { 3 } else { 2 };
            first = false;
            Ok(vec![theta.to_vec(); count])
        })
        .is_err()
    );
    assert!(nonlinear_gmm(&spec, |_| Ok(vec![vec![f64::NAN]; 3])).is_err());
    assert!(nonlinear_gmm(&spec, |_| Ok(vec![vec![0.]; 3])).is_err());
    spec.weighting = MomentWeighting::Supplied;
    spec.weight = Some(vec![vec![-1.]]);
    assert!(nonlinear_gmm(&spec, |theta| Ok(vec![theta.to_vec(); 3])).is_err());
    spec.weight = None;
    spec.weighting = MomentWeighting::TwoStep;
    spec.moments.push("duplicate".into());
    spec.observed = vec![vec![1., 1.], vec![2., 2.], vec![6., 6.]];
    let error = nonlinear_gmm(&spec, |theta| Ok(vec![vec![theta[0], theta[0]]; 3])).unwrap_err();
    assert!(error.to_string().contains("rank"));
}

#[test]
fn raw_and_standardized_lags_have_centered_influence_rows() -> Result<()> {
    let mut spec = AutocovarianceSpec {
        values: vec![1., 2., 6.],
        max_lag: 2,
        standardized: false,
    };
    let raw = autocovariances(&spec)?;
    close(raw.mean, 3.);
    close(raw.values[0], 4.666666666666667);
    close(raw.values[1], -0.3333333333333333);
    close(raw.values[2], -2.);
    close(raw.influence[1][1], 2.);
    close(raw.influence[2][2], -5.);
    spec.standardized = true;
    let scaled = autocovariances(&spec)?;
    close(scaled.values[0], 1.);
    close(scaled.values[1], -0.07142857142857142);
    close(scaled.values[2], -0.42857142857142855);
    close(scaled.influence[0][0], 0.);
    close(scaled.influence[0][1], -0.08163265306122448);
    close(scaled.influence[2][2], -0.673469387755102);
    spec.values = vec![4.; 3];
    assert!(autocovariances(&spec).is_err());
    Ok(())
}

#[test]
fn smooth_nonlinear_mean_matches_log_location_and_delta_variance() -> Result<()> {
    let mut spec = location(MomentWeighting::Identity);
    spec.initial = vec![0.5];
    let fit = nonlinear_gmm(&spec, |theta| Ok(vec![vec![theta[0].exp()]; 3]))?;
    close(fit.coefficients[0], 1.0986122886681098);
    close(fit.jacobian[0][0], -3.);
    close(fit.covariance[0][0], 0.1728395061728395);
    Ok(())
}

#[test]
fn uncentered_covariance_separates_two_step_from_converged_weights() -> Result<()> {
    for (weighting, estimate, variance) in [
        (
            MomentWeighting::TwoStep,
            1.6666666666666667,
            0.2222222222222222,
        ),
        (MomentWeighting::Iterated, 1.4, 0.2),
        (MomentWeighting::Cue, 1.4, 0.2),
    ] {
        let mut spec = location(weighting);
        spec.observed = vec![vec![0., 1.], vec![0., 5.], vec![2., 1.], vec![2., 5.]];
        spec.moments.push("second".into());
        spec.initial = vec![0.5];
        let fit = nonlinear_gmm(&spec, |theta| Ok(vec![vec![theta[0], theta[0]]; 4]))?;
        close(fit.coefficients[0], estimate);
        close(fit.covariance[0][0], variance);
        close(fit.objective, 0.4444444444444444);
    }
    Ok(())
}
