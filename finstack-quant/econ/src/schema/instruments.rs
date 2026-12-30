//! Instrumental variable examples with one endogenous treatment and one instrument. The
//! same observations support a k-class fit at kappa one and a 95% Anderson–Rubin confidence
//! grid.

use crate::{AndersonRubinSetSpec, Covariance, IvSpec, KClassMethod, KClassSpec};
pub(super) fn k_class() -> KClassSpec {
    KClassSpec {
        y: vec![-4., -2., 0., 2., 4., 6., 8., 10.],
        controls: vec![],
        treatments: vec![-3., -3., -1., -1., 1., 1., 3., 3.],
        instruments: vec![-1., -1., -1., -1., 1., 1., 1., 1.],
        control_names: vec![],
        treatment_names: vec!["d".into()],
        instrument_names: vec!["z".into()],
        intercept: true,
        method: KClassMethod::Fixed { kappa: 1. },
        covariance: Covariance::Classical,
        clusters: None,
    }
}
pub(super) fn anderson_rubin_set() -> AndersonRubinSetSpec {
    let sample = k_class();
    AndersonRubinSetSpec {
        y: sample.y,
        controls: sample.controls,
        treatment: sample.treatments,
        instruments: sample.instruments,
        model: IvSpec {
            controls: sample.control_names,
            instruments: sample.instrument_names,
            treatment: "d".into(),
            intercept: true,
            covariance: Covariance::Classical,
            level: 0.95,
            panel: None,
        },
        grid: Some(vec![0., 2., 4.]),
    }
}
