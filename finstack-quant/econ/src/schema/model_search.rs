//! Model search and regularization path examples. Both reuse an orthogonal two-column
//! design with replicated rows so the candidate predictors remain comparable.

use crate::{
    AdaptivePenalty, FoldRow, FoldsSpec, ModelSearchSpec, PenalizedSpec, PenaltyPathSpec,
    SearchMethod,
};

pub(super) fn model_search() -> ModelSearchSpec {
    ModelSearchSpec {
        x: vec![
            vec![-1., -1.],
            vec![-1., 1.],
            vec![1., -1.],
            vec![1., 1.],
            vec![-1., -1.],
            vec![-1., 1.],
            vec![1., -1.],
            vec![1., 1.],
        ],
        y: vec![6.5, 7.5, 10.5, 11.5, 8.5, 9.5, 12.5, 13.5],
        linear: crate::LinearSpec {
            names: vec!["x".into(), "z".into()],
            covariance: crate::Covariance::Classical,
            ..super::regression::linear_spec()
        },
        method: SearchMethod::BestSubset,
        forced: vec!["x".into()],
        criterion: Default::default(),
        omit_aliases: false,
    }
}

pub(super) fn penalty_path() -> PenaltyPathSpec {
    let sample = model_search();
    PenaltyPathSpec {
        data: PenalizedSpec {
            splits: FoldsSpec {
                rows: ('a'..='h')
                    .map(|entity| FoldRow {
                        entity: entity.to_string(),
                        period: 0,
                        through: 0,
                        available: Some(0),
                    })
                    .collect(),
                origins: vec![],
                as_of: 0,
                window: None,
                gap: 0,
                holdouts: vec![],
            },
            names: sample.linear.names,
            x: sample
                .x
                .into_iter()
                .map(|row| row.into_iter().map(Some).collect())
                .collect(),
            y: sample.y.into_iter().map(Some).collect(),
            alpha: 1.,
            lambdas: vec![1., 0.25],
            impute: false,
        },
        fold_ids: Some(vec![2, 2, 2, 2, 7, 7, 7, 7]),
        criterion: None,
        adaptive: Some(AdaptivePenalty {
            lambda: 1.,
            gamma: 1.,
            floor: 0.01,
        }),
        post_ols: true,
    }
}
