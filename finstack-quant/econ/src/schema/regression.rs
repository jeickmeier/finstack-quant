//! Small examples of fitted estimators for the schema registry.

use crate::{PcaFit, PcaSpec, QuantileFit, QuantileSpec, RobustFit, RobustSpec};
use finstack_quant_core::Result;

pub(super) fn quantile_spec() -> QuantileSpec {
    QuantileSpec {
        names: vec![],
        intercept: true,
        quantiles: vec![0.25, 0.5, 0.75],
        bootstrap: None,
    }
}

pub(super) fn quantile_fit() -> Result<QuantileFit> {
    crate::quantile(&[], &[0., 1., 3., 5., 100.], &quantile_spec())
}

pub(super) fn robust_spec() -> RobustSpec {
    RobustSpec {
        names: vec!["x".into()],
        intercept: true,
        tuning: 1.345,
        tolerance: 1e-8,
        max_iterations: 100,
        bootstrap: None,
    }
}

pub(super) fn robust_fit() -> Result<RobustFit> {
    crate::robust(
        &[-2., -1., 0., 1., 2.],
        &[-3., -2., 2., 4., 9.],
        &robust_spec(),
    )
}

pub(super) fn pca_spec() -> PcaSpec {
    PcaSpec {
        names: vec!["first".into(), "second".into()],
        standardize: false,
        components: Some(1),
        threshold: None,
    }
}

pub(super) fn pca_fit() -> Result<PcaFit> {
    // Unequal variances on orthogonal axes give an exactly representable
    // loading vector even after the schema publisher rounds the example.
    crate::pca(&[-2., 0., 2., 0., 0., -1., 0., 1.], &pca_spec())
}
