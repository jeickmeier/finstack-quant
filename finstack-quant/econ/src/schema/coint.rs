//! Cointegration examples with a constant. Dynamic OLS and the residual test share one
//! level regression. The panel example adds a second unit with distinct outcomes for
//! mean-group estimation.

use crate::{
    AdfRegression, CointData, CointDiagnostic, CointEstimator, CointegratingSpec, HacKernel,
    PanelCointMethod, PanelCointSpec, ResidualCointSpec,
};

fn sample_levels() -> CointData {
    CointData {
        y: vec![
            3., 8., 8., 10., 10., 19., 18., 12., 21., 28., 19., 22., 30., 30., 33., 35.,
        ],
        x: [
            2., 4., 3., 5., 6., 9., 8., 7., 10., 13., 11., 12., 15., 14., 16., 18.,
        ]
        .map(|x| vec![x])
        .to_vec(),
    }
}

pub(super) fn cointegrating_regression() -> CointegratingSpec {
    CointegratingSpec {
        data: sample_levels(),
        method: CointEstimator::Dols,
        regression: AdfRegression::Constant,
        lags: 0,
        leads: 0,
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
    }
}

pub(super) fn residual_cointegration() -> ResidualCointSpec {
    ResidualCointSpec {
        data: sample_levels(),
        test: CointDiagnostic::EngleGranger,
        regression: AdfRegression::Constant,
        lags: 0,
        bandwidth: 0,
        kernel: HacKernel::Bartlett,
        bootstrap: None,
    }
}

pub(super) fn panel_cointegration() -> PanelCointSpec {
    let other = CointData {
        y: vec![
            5., 12., 11., 15., 16., 28., 26., 19., 31., 41., 30., 34., 45., 44., 49., 53.,
        ],
        ..sample_levels()
    };
    PanelCointSpec {
        units: vec![sample_levels(), other],
        method: PanelCointMethod::MeanGroup(CointEstimator::Dols),
        regression: AdfRegression::Constant,
        lags: 0,
        leads: 0,
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
        bootstrap: None,
    }
}
