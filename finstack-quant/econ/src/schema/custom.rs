//! One slope-free fit with an externally supplied variance.
pub(super) fn custom_covariance() -> crate::CustomCovarianceSpec {
    crate::CustomCovarianceSpec {
        names: vec![],
        intercept: true,
        x: vec![vec![], vec![]],
        y: vec![0., 2.],
        groups: vec![vec!["9007199254740993".into(), "9007199254740994".into()]],
        weights: None,
    }
}

pub(super) fn custom_covariance_fit() -> finstack_quant_core::Result<crate::CustomCovarianceFit> {
    crate::custom_covariance(&custom_covariance(), |context| {
        Ok(crate::CovarianceOutput {
            names: context.names.clone(),
            matrix: vec![vec![0.5]],
        })
    })
}
