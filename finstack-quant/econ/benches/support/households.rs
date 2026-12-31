//! A household economy with two income states.

use finstack_quant_econ::{HouseholdShock, HouseholdSpec};

/// `intervals` steps of the asset grid, and `dates` equal transfers.
pub(crate) fn households(intervals: u32, dates: usize) -> HouseholdSpec {
    HouseholdSpec {
        grid: (0..=intervals)
            .map(|i| 4. * f64::from(i) / f64::from(intervals))
            .collect(),
        income: vec![1., 1.],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 1.,
        rate: 0.,
        initial: None,
        market: None,
        search: None,
        refinements: 0,
        horizon: 0,
        inputs: vec![],
        shocks: vec![
            HouseholdShock {
                transfer: 0.01,
                ..Default::default()
            };
            dates
        ],
        step: None,
        curvature_step: None,
    }
}
