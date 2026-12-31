//! Regression cases for finite pairwise drift under extreme factor cancellation.

use finstack_quant_models::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector;
use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
use finstack_quant_models::monte_carlo::traits::{Discretization, StochasticProcess};

fn parameters(displacements: [f64; 2], loadings: [[f64; 3]; 2]) -> LmmParams {
    LmmParams {
        num_forwards: 2,
        num_factors: 2,
        tenors: vec![1.0, 2.0, 4.0],
        accrual_factors: vec![1.0, 2.0],
        displacements: displacements.to_vec(),
        vol_times: vec![],
        vol_values: vec![loadings.to_vec()],
        initial_forwards: vec![0.0, 0.0],
    }
}

#[test]
fn lmm_extreme_cancellation_drift_stays_finite() {
    let large = f64::from_bits(0x7fe0_0000_0000_0000);
    let small = f64::MIN_POSITIVE;
    let params = parameters([1.0, 1.0], [[small, small, 0.0], [large, -large, 0.0]]);
    // The original stress violates support: tau=2, d=1.
    assert!(LmmProcess::new(params).is_err());
    let admissible = parameters([1., 0.5], [[small, small, 0.], [large, -large, 0.]]);
    let process = LmmProcess::new(admissible).unwrap();
    let mut actual = [0.; 2];
    process
        .drift(0., &[0.; 2], &mut actual)
        .expect("valid drift");
    assert_eq!(actual, [0.; 2]);
}

#[test]
fn lmm_extreme_zero_shock_step_rejects_unqualified_support() {
    let params = parameters([1., 1e160], [[1e-160, 1e-160, 0.], [1e150, -1e150, 0.]]);
    assert!(LmmProcess::new(params).is_err());
    // Even valid support must reject a predictor rounded onto its boundary.
    let process = LmmProcess::new(parameters(
        [1., 0.5],
        [[1e-160, 1e-160, 0.], [1e150, -1e150, 0.]],
    ))
    .unwrap();
    let mut state = [0.; 2];
    assert!(
        LmmPredictorCorrector::new()
            .step(&process, 0., 0.5, &mut state, &[0.; 2], &mut [0.; 6])
            .is_err()
    );
    assert_eq!(state, [0.; 2]);
}
