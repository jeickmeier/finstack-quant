//! Structural shock example for a triangular system with two dated innovations. Output
//! precedes prices in both the model names and innovation columns.

pub(super) fn shocks() -> crate::ShockSpec {
    crate::ShockSpec {
        spec: crate::VarSpec {
            names: vec!["output".into(), "prices".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        source: crate::ShockSource::Fixed {
            coefficients: vec![0.4, 0.2, 0., 0.5],
            covariance: vec![4., 2., 2., 2.],
            history: Some(crate::ShockHistory {
                initial: vec![1., 2.],
                periods: vec![10, 11],
                innovations: vec![2., 1., 0., 1.],
                deterministic: None,
            }),
        },
        method: crate::IdentificationMethod::Cholesky,
        scales: vec![],
        events: vec![],
        cumulative: false,
        bands: vec![],
        inference: None,
    }
}
