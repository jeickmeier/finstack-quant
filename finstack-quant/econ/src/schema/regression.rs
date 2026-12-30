//! Regression and dimension reduction examples. Penalized prediction takes explicit
//! coefficients while mixed prediction uses a fit from the accompanying sample.

use std::sync::OnceLock;

use crate::{
    Covariance, FoldRow, FoldsSpec, LinearFit, LinearSpec, LogitSpec, MixedEffectsFit,
    MixedEffectsSpec, MixedObservation, PcaFit, PcaSpec, PenalizedSpec, PenaltyModel,
    PredictMixedSpec, PredictPenalizedSpec, QuantileFit, QuantileSpec, RobustFit, RobustSpec,
};
use finstack_quant_core::Result;

pub(super) fn logit_spec() -> LogitSpec {
    LogitSpec {
        names: vec!["signal".into()],
        intercept: true,
        ridge: 0.0,
    }
}

pub(super) fn linear_spec() -> LinearSpec {
    LinearSpec {
        names: vec!["x".into()],
        intercept: true,
        covariance: Covariance::Hc0,
        level: 0.95,
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}

pub(super) fn linear_fit() -> Result<LinearFit> {
    static FIT: OnceLock<Result<LinearFit>> = OnceLock::new();
    FIT.get_or_init(|| {
        crate::linear(
            &[-2., -1., 0., 1., 2.],
            &[0., 0., 2., 3., 5.],
            &linear_spec(),
        )
    })
    .clone()
}

pub(super) fn quantile_spec() -> QuantileSpec {
    QuantileSpec {
        names: vec![],
        intercept: true,
        quantiles: vec![0.25, 0.5, 0.75],
        bootstrap: None,
    }
}

pub(super) fn quantile_fit() -> Result<QuantileFit> {
    static FIT: OnceLock<Result<QuantileFit>> = OnceLock::new();
    FIT.get_or_init(|| crate::quantile(&[], &[0., 1., 3., 5., 100.], &quantile_spec()))
        .clone()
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
    // loading vector in the published example.
    crate::pca(&[-2., 0., 2., 0., 0., -1., 0., 1.], &pca_spec())
}

pub(crate) fn folds_example() -> FoldsSpec {
    FoldsSpec {
        rows: (0..8)
            .map(|period| FoldRow {
                entity: "A".into(),
                period,
                through: period + 1,
                available: Some(period + 1),
            })
            .collect(),
        origins: vec![5, 7],
        as_of: 8,
        window: None,
        gap: 0,
        holdouts: vec![],
    }
}

pub(crate) fn penalized_example() -> PenalizedSpec {
    let signal = [-1., 1., -1., 1., -1., 1., -1., 1.];
    PenalizedSpec {
        splits: folds_example(),
        names: vec!["signal".into()],
        x: signal.iter().map(|&v| vec![Some(v)]).collect(),
        y: signal.iter().map(|&v| Some(2. + 3. * v)).collect(),
        alpha: 0.5,
        lambdas: vec![0.8, 0.2],
        impute: false,
    }
}

pub(crate) fn predict_penalized_example() -> PredictPenalizedSpec {
    let names = vec!["signal".to_string()];
    PredictPenalizedSpec {
        model: PenaltyModel {
            names: names.clone(),
            intercept: 2.,
            coefficients: vec![29. / 11.],
            imputation: None,
        },
        names,
        x: vec![vec![Some(1.)]],
    }
}

pub(crate) fn mixed_effects_example() -> MixedEffectsSpec {
    MixedEffectsSpec {
        names: vec![],
        interactions: vec![],
        rows: [("A", 1.), ("A", 3.), ("B", 5.), ("B", 7.)]
            .into_iter()
            .map(|(issuer, y)| MixedObservation {
                issuer: issuer.into(),
                sector: "Food".into(),
                x: vec![],
                y,
            })
            .collect(),
    }
}

/// Exact balanced one-way REML example for the four observations above.
/// The issuer means are 2 and 6. Between- and within-issuer mean squares
/// are 16 and 2, giving variance components 7 and 2 for groups of size 2.
/// The resulting shrinkage is 7/8 on deviations of -2 and +2.
pub(super) fn mixed_fit_example() -> Result<MixedEffectsFit> {
    serde_json::from_str(include_str!("published/mixed_effects_fit.json")).map_err(|e| {
        finstack_quant_core::Error::Internal(format!("mixed_effects_fit example: {e}"))
    })
}

pub(crate) fn predict_mixed_example() -> Result<PredictMixedSpec> {
    Ok(PredictMixedSpec {
        fit: mixed_fit_example()?,
        names: vec![],
        issuer: "A".into(),
        sector: "Food".into(),
        x: vec![],
    })
}

pub(super) fn wild_spec() -> crate::WildClusterSpec {
    crate::WildClusterSpec {
        names: vec!["x".into()],
        intercept: true,
        clusters: vec![4, -1, 4, 3, 0, -1, 3, 0],
        term: "x".into(),
        nulls: vec![0., 1., 1.5, 1.7, 2.],
        level: 0.75,
        restricted: true,
        weights: crate::WildWeights::Exact,
        seed: None,
        replications: None,
        draws: vec![],
    }
}
