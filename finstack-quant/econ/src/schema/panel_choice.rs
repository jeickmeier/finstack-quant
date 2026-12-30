//! Conditional logit and attention examples. The panel aligns each binary response with a
//! predictor row, entity and period, including a pair with no outcome change.

use crate::{
    AttentionEnvironment, AttentionLogitSpec, AttentionSpec, PanelChoiceModel, PanelChoiceSpec,
    PanelLink,
};

pub(super) fn panel_choice() -> PanelChoiceSpec {
    PanelChoiceSpec {
        names: vec!["x".into()],
        x: vec![
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
        ],
        y: vec![0, 1, 0, 1, 0, 1, 1, 0, 0, 0],
        entities: vec![1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
        periods: vec![0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
        model: PanelChoiceModel::Conditional,
        link: PanelLink::Logit,
        quadrature: None,
    }
}

pub(super) fn attention() -> AttentionSpec {
    AttentionSpec {
        choices: vec!["a".into(), "b".into()],
        prior: vec![0.5, 0.5],
        values: vec![vec![1.0986122886681098, 0.], vec![0., 1.0986122886681098]],
        price: Some(1.),
        capacity: None,
        omit: None,
    }
}

pub(super) fn attention_logit() -> AttentionLogitSpec {
    AttentionLogitSpec {
        names: vec!["match".into()],
        initial: vec![1.],
        price: 1.,
        environments: vec![
            AttentionEnvironment {
                choices: vec!["a".into(), "b".into()],
                prior: vec![0.5, 0.5],
                x: vec![vec![vec![1.], vec![0.]], vec![vec![0.], vec![1.]]],
                counts: vec![vec![3, 1], vec![1, 3]],
            },
            AttentionEnvironment {
                choices: vec!["b".into(), "a".into()],
                prior: vec![0.5, 0.5],
                x: vec![vec![vec![0.], vec![1.]], vec![vec![1.], vec![0.]]],
                counts: vec![vec![1, 3], vec![3, 1]],
            },
        ],
    }
}
