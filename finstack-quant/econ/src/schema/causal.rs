//! Causal estimation examples built with public estimators. Each fit pairs with its
//! corresponding design, from fixed effects and instrumental variables to dated
//! projections.

use std::sync::OnceLock;

use crate::{
    Covariance, DidFit, DidSpec, DynamicPanelSpec, FeFit, FeSpec, ForecastBootstrap, GmmFit,
    GmmSpec, GmmWeighting, InstrumentTest, IvFit, IvSpec, LocalProjectionSpec, PanelIndex,
    PanelProjectionSpec, ProjectionRow, ProjectionSpec, RdFit, RdSpec, SampleRow, SampleSpec,
    anderson_rubin, did, fixed_effects, gmm, iv, rd,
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

pub(crate) fn dynamic_panel_example() -> DynamicPanelSpec {
    let mut spec = DynamicPanelSpec {
        entities: vec![],
        periods: vec![],
        x: vec![],
        y: vec![],
        names: vec!["growth".into()],
        min_lag: 2,
        max_lag: 4,
        two_step: true,
    };
    for f in 1..=12 {
        let mut y = 0.;
        for t in 1..=6 {
            let x = f64::from((t * t + 7 * f * t + 5 * f) % 17 - 8);
            y = y / 2. + x / 4. + f64::from(f + (t * t * f + 3 * f * f * t + 9 * t) % 13 - 6);
            spec.entities.push(f);
            spec.periods.push(t);
            spec.x.push(x);
            spec.y.push(y);
        }
    }
    spec
}

pub(crate) fn sample_example() -> SampleSpec {
    SampleSpec {
        names: vec!["sales".into()],
        units: vec!["USD".into()],
        peers: vec!["A".into()],
        data_cutoff: 30,
        as_of: 32,
        lag: 1,
        lead: 1,
        rows: vec![
            SampleRow {
                id: "r2".into(),
                entity: "A".into(),
                period: 2,
                period_end: 30,
                available: 32,
                revision: 1,
                values: vec![Some(12.)],
            },
            SampleRow {
                id: "r1".into(),
                entity: "A".into(),
                period: 1,
                period_end: 15,
                available: 16,
                revision: 1,
                values: vec![Some(10.)],
            },
        ],
    }
}

pub(crate) fn local_projection_example() -> LocalProjectionSpec {
    LocalProjectionSpec {
        rows: [1., 3., 4., 5., 2., 6., 1., 8., 4., 2., 7., 3.]
            .into_iter()
            .enumerate()
            .map(|(i, outcome)| ProjectionRow {
                period: i as i32,
                outcome,
                shock: ((i * 5) % 7) as f64 - 3.,
                controls: vec![],
                instrument: None,
                state: None,
            })
            .collect(),
        spec: ProjectionSpec {
            horizons: vec![0, 1],
            lags: 1,
            cumulative: false,
            level: 0.95,
            bandwidth: 1,
            bootstrap: Some(ForecastBootstrap {
                seed: 42,
                replications: 99,
                block_length: 2,
            }),
            identification: None,
        },
    }
}

pub(crate) fn panel_projection_example() -> PanelProjectionSpec {
    let spec = local_projection_example();
    let mut rows = spec.rows.clone();
    rows.extend(spec.rows.into_iter().map(|mut row| {
        row.outcome += 20. + f64::from(row.period % 3);
        row
    }));
    let entities = rows
        .iter()
        .map(|row| i32::from(row.outcome > 10.))
        .collect();
    PanelProjectionSpec {
        rows,
        entities,
        spec: spec.spec,
    }
}
