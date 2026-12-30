//! Discrete sovereign default and collocation examples. The first uses one income state and
//! two debt choices. The second projects saving on a one-dimensional capital grid.

use crate::{CollocationSpec, DefaultMethod, DefaultSpec, ProjectionGrid, ProjectionTerm};

pub(super) fn spec() -> DefaultSpec {
    DefaultSpec {
        income: vec![1.],
        transition: vec![vec![1.]],
        default_output: vec![0.5],
        debt: vec![0., 0.1],
        discount: 0.8,
        risk_aversion: 1.,
        rate: 0.04,
        maturity: 1.,
        coupon: 0.,
        recovery: 0.,
        reentry: 0.25,
        lender_risk: 0.,
        method: DefaultMethod::Discrete,
        damping: 1.,
        tolerance: 1e-10,
        max_iterations: 300,
        simulation: None,
    }
}
pub(super) fn collocation() -> CollocationSpec {
    let term = |coefficient, powers| ProjectionTerm {
        coefficient,
        powers,
    };
    CollocationSpec {
        states: vec!["capital".into()],
        control: "saving".into(),
        shocks: vec!["innovation".into()],
        bounds: vec![[-2., 2.]],
        control_bounds: [-2., 2.],
        reward: vec![
            term(0.75, vec![2, 0, 0]),
            term(1., vec![1, 1, 0]),
            term(-1., vec![0, 2, 0]),
        ],
        transition: vec![vec![term(0.5, vec![1, 0, 0]), term(0.25, vec![0, 0, 1])]],
        discount: 0.5,
        grid: ProjectionGrid::Tensor,
        orders: vec![2],
        quadrature: 5,
        tolerance: 1e-9,
        max_iterations: 20,
        probes: vec![vec![0.5]],
        adaptive_refinements: 0,
        impulse: None,
    }
}
