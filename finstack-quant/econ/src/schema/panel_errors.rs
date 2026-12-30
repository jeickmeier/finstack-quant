//! Panel covariance and instrumental variables examples. The shared index preserves the gap
//! between periods two and four in each of three entities.

use crate::{
    HacKernel, PanelAr, PanelCovariance, PanelErrorsSpec, PanelIndex, PanelIvMethod, PanelIvSpec,
};

fn index() -> PanelIndex {
    PanelIndex {
        entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3],
        periods: vec![1, 2, 4, 1, 2, 4, 1, 2, 4],
        time_effects: false,
    }
}

pub(super) fn panel_errors() -> PanelErrorsSpec {
    PanelErrorsSpec {
        x: vec![1., 3., 4., 2., 3., 7., 4., 7., 8.],
        y: vec![1., 4., 3., 3., 6., 7., 8., 12., 14.],
        names: vec!["x".into()],
        panel: index(),
        intercept: true,
        within: false,
        ar: PanelAr::None,
        covariance: PanelCovariance::DriscollKraay {
            bandwidth: 1,
            kernel: HacKernel::Bartlett,
        },
    }
}

pub(super) fn panel_iv() -> PanelIvSpec {
    let data = panel_errors();
    PanelIvSpec {
        x: data.x,
        y: data.y,
        names: data.names,
        panel: data.panel,
        z: vec![1., 2., 3., 1., 3., 7., 2., 5., 9.],
        instruments: vec!["z".into()],
        endogenous: vec!["x".into()],
        invariant: vec![],
        intercept: false,
        method: PanelIvMethod::FirstDifference,
        variance_ratio: None,
    }
}
