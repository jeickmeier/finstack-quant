//! Small empirical examples using the public estimators.

use std::sync::OnceLock;

use crate::{
    Covariance, DidFit, DidSpec, FeFit, FeSpec, GmmFit, GmmSpec, GmmWeighting, InstrumentTest,
    IvFit, IvSpec, PanelIndex, RdFit, RdSpec, anderson_rubin, did, fixed_effects, gmm, iv, rd,
};
use finstack_quant_core::Result;

const OUTCOME: [f64; 8] = [5., 9., 17., 19., -6., 6., 11., 7.];
const DOSE: [f64; 8] = [2., 3., 5., 7., -2., 1., 4., 3.];
const OFFER: [f64; 8] = [1., 1., 3., 5., -3., 0., 4., 2.];

pub(super) fn fe_spec() -> FeSpec {
    FeSpec {
        names: vec!["dose".into()],
        panel: PanelIndex {
            entities: vec![0, 0, 1, 1, 2, 2, 3, 3],
            periods: vec![0, 1, 0, 1, 0, 1, 0, 1],
            time_effects: false,
        },
        covariance: Covariance::Classical,
        level: 0.95,
    }
}

pub(super) fn fe_fit() -> Result<FeFit> {
    static FIT: OnceLock<Result<FeFit>> = OnceLock::new();
    FIT.get_or_init(|| fixed_effects(&DOSE, &OUTCOME, &fe_spec()))
        .clone()
}

pub(super) fn iv_spec() -> IvSpec {
    IvSpec {
        controls: vec![],
        instruments: vec!["offer".into()],
        treatment: "dose".into(),
        intercept: true,
        covariance: Covariance::Hc1,
        level: 0.95,
        panel: None,
    }
}

pub(super) fn iv_fit() -> Result<IvFit> {
    iv(&[], &OUTCOME, &DOSE, &OFFER, &iv_spec())
}

pub(super) fn instrument_test() -> Result<InstrumentTest> {
    anderson_rubin(&[], &OUTCOME, &DOSE, &OFFER, &iv_spec(), 3.)
}

pub(super) fn gmm_spec() -> GmmSpec {
    GmmSpec {
        names: vec!["dose".into()],
        instruments: vec!["offer".into(), "distance".into()],
        intercept: true,
        weighting: GmmWeighting::TwoStep,
    }
}

pub(super) fn gmm_fit() -> Result<GmmFit> {
    // `example` publishes twelve significant digits. These distances keep every
    // published value clear of a rounding midpoint there, where last-place
    // differences between targets would change the checked-in digits.
    let z = [
        1., 4., 1., 0., 3., -2., 5., 3., -3., 2., 0., 2., 4., 3., 2., 2.,
    ];
    gmm(&DOSE, &OUTCOME, &z, &gmm_spec())
}

pub(super) fn did_spec() -> DidSpec {
    let panel = fe_spec().panel;
    DidSpec {
        entities: panel.entities,
        periods: panel.periods,
        level: 0.95,
    }
}

pub(super) fn did_fit() -> Result<DidFit> {
    let treated = [false, true, false, true, false, false, false, false];
    did(&[2., 6., 3., 5., 1., 1., 2., 4.], &treated, &did_spec())
}

pub(super) fn rd_spec() -> RdSpec {
    RdSpec {
        cutoff: 0.,
        bandwidth: 6.,
        bias_bandwidth: 6.,
        level: 0.95,
    }
}

pub(super) fn rd_fit() -> Result<RdFit> {
    rd(
        &[-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
        &[-3., -2., -2., -0.5, 1., 4., 5., 5.5, 7., 7.5],
        None,
        &rd_spec(),
    )
}
