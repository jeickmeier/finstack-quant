//! Structural matching and DSGE-VAR examples for the shared autoregression. The matching
//! request varies persistence against a single impulse response one step after the shock.

use crate::{DsgeVarPoint, DsgeVarSpec, MatchSpec, MatchTarget};

pub(super) fn spec() -> MatchSpec {
    let mut model = super::model::spec();
    model.parameters[0].value = 0.5;
    MatchSpec {
        model,
        parameters: vec!["rho".into()],
        targets: vec![MatchTarget::Impulse {
            variable: "x".into(),
            shock: "e".into(),
            horizon: 1,
            scale: 1.,
            value: 0.24,
        }],
        weight: vec![vec![1.]],
        draws: None,
        burn: 0,
    }
}
pub(super) fn dsge_var() -> DsgeVarSpec {
    DsgeVarSpec {
        model: super::model::spec(),
        variables: vec!["x".into()],
        data: vec![vec![0.], vec![0.3], vec![0.24], vec![0.192], vec![0.1536]],
        lags: 1,
        intercept: false,
        horizons: 2,
        prior: vec![
            DsgeVarPoint {
                strength: Some(1.),
                parameters: [("rho".into(), 0.8)].into(),
                mass: 1.,
            },
            DsgeVarPoint {
                strength: None,
                parameters: Default::default(),
                mass: 1.,
            },
        ],
    }
}
