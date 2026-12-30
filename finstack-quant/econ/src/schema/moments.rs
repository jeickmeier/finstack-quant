//! Nonlinear and simulated moment examples. The scalar location request names one parameter
//! and one mean condition, with a separate row for each observed value.

pub(super) fn nonlinear_gmm() -> crate::MomentSpec {
    crate::MomentSpec {
        parameters: vec!["location".into()],
        moments: vec!["mean".into()],
        initial: vec![2.0],
        bounds: None,
        observed: vec![vec![1.0], vec![2.0], vec![6.0]],
        weighting: crate::MomentWeighting::Identity,
        weight: None,
        center: false,
        bandwidth: 0,
    }
}

pub(super) fn nonlinear_gmm_fit() -> finstack_quant_core::Result<crate::MomentFit> {
    crate::nonlinear_gmm(&nonlinear_gmm(), |theta| Ok(vec![theta.to_vec(); 3]))
}

pub(super) fn smm() -> crate::SmmSpec {
    crate::SmmSpec {
        model: nonlinear_gmm(),
        simulation_length: 3,
        burn_in: 0,
        innovations: Some(vec![0.0, 0.0, 0.0]),
        seed: None,
    }
}

pub(super) fn autocovariances() -> crate::AutocovarianceSpec {
    crate::AutocovarianceSpec {
        values: vec![1.0, 2.0, 3.0],
        max_lag: 1,
        standardized: true,
    }
}
