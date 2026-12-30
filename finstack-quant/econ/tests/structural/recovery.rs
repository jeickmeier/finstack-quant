//! Inversion and one-sided projections. See tests/reference/dynamics.md.
use super::structural_dynamics::ar;
use finstack_quant_econ::{PolicySpec, RecoverySpec, recoverability};
fn spec() -> RecoverySpec {
    RecoverySpec {
        policy: ar(),
        observables: vec!["x".into()],
        differences: false,
        measurement_variance: None,
        subset_size: None,
        horizon: 3,
        lags: 1,
    }
}
fn close(actual: &[f64], target: &[f64]) {
    assert_eq!(actual.len(), target.len());
    for (&x, &y) in actual.iter().zip(target) {
        assert!((x - y).abs() <= 1e-10, "{x} vs {y}");
    }
}

#[test]
fn exact_information_and_omitted_information_are_distinct() {
    let mut s = spec();
    let fit = recoverability(&s).unwrap();
    assert!(fit.recoverable);
    assert_eq!(fit.impact_rank, 1);
    close(&fit.innovations, &[0.09]);
    close(&fit.explained.concat(), &[1., 1., 1.]);
    let projection = fit.projection.unwrap();
    close(&projection.coefficients, &[0.8]);
    close(&projection.truncation, &[0., 0., 0.]);
    s.observables.clear();
    let hidden = recoverability(&s).unwrap();
    assert!(!hidden.recoverable);
    assert_eq!(hidden.impact_rank, 0);
    assert!(hidden.projection.is_none());
    close(&hidden.explained.concat(), &[0., 0., 0.]);
}

#[test]
fn difference_filter_has_a_unit_circle_zero() {
    let mut s = spec();
    s.differences = true;
    let fit = recoverability(&s).unwrap();
    assert!(!fit.recoverable);
    close(&fit.zero_moduli.unwrap(), &[1.]);
    close(&fit.responses, &[0.3, -0.06, -0.048]);
}

#[test]
fn nonfundamental_moving_average_can_be_recovered_with_an_additional_measurement() {
    let mut s = spec();
    s.policy=PolicySpec::new(serde_json::from_str(r#"{
        "variables":[{"name":"x","initial":0},{"name":"news","initial":0}],
        "shocks":["e"],
        "equations":[
          {"label":"measured","residual":[{"current":"x"},{"shock":"e"},"sub",{"constant":2},{"lag":"news"},"mul","sub"]},
          {"label":"unobserved","residual":[{"current":"news"},{"shock":"e"},"sub"]}]
    }"#).unwrap());
    let ma = recoverability(&s).unwrap();
    assert!(!ma.recoverable);
    assert_eq!(ma.order, 1);
    close(&ma.zero_moduli.unwrap(), &[2.]);
    close(&ma.explained.concat(), &[0.25, 0.8125, 0.953125]);
    close(&ma.innovations, &[4.]);
    close(&ma.projection.unwrap().coefficients, &[0.4]);
    s.observables.push("news".into());
    s.subset_size = Some(1);
    let observed = recoverability(&s).unwrap();
    assert!(observed.recoverable);
    assert_eq!(observed.ranking[0].observables, ["news"]);
    assert!(observed.projection.is_none());

    // Direct observation of news still reveals the shock exactly when x
    // is measured with independent noise. Reversing the noise restores
    // the MA zero outside the unit circle in the noiseless subsystem.
    s.measurement_variance = Some(vec![1., 0.]);
    let with_noise = recoverability(&s).unwrap();
    assert!(with_noise.recoverable);
    close(&with_noise.explained.concat(), &[1., 1., 1.]);
    s.measurement_variance = Some(vec![0., 1.]);
    assert!(!recoverability(&s).unwrap().recoverable);
}

#[test]
fn pure_noise_does_not_restore_invertibility() {
    let mut s = spec();
    s.measurement_variance = Some(vec![0.09]);
    let fit = recoverability(&s).unwrap();
    assert!(!fit.recoverable);
    assert!(fit.explained[0][0] < 0.5);
    s.measurement_variance = Some(vec![-0.1]);
    assert!(recoverability(&s).is_err());
    s.measurement_variance = None;
    s.lags = usize::MAX;
    assert!(recoverability(&s).is_err());
}
