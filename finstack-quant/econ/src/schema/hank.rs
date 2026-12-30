//! Monetary rule comparison under a rate shock followed by a loan write-down. The
//! counterfactual changes the inflation response and keeps the remaining rule coefficients
//! fixed.

use crate::{HankBank, HankRule, HankShock, HankSpec, HouseholdSpec};

pub(super) fn spec() -> HankSpec {
    let rule = HankRule {
        inflation: 1.5,
        output: 0.25,
        smoothing: 0.2,
        floor: None,
    };
    HankSpec {
        household: HouseholdSpec {
            grid: vec![0., 0.25, 0.5, 1., 2., 4., 8.],
            income: vec![0.4, 1.4],
            transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
            beta: 0.9,
            risk_aversion: 2.,
            rate: 0.02,
            initial: None,
            market: None,
            search: None,
            refinements: 0,
            horizon: 0,
            inputs: vec![],
            shocks: vec![],
            step: None,
            curvature_step: None,
        },
        slope: 0.1,
        bank: HankBank {
            leverage: 5.,
            spread: 0.01,
            sensitivity: 2.,
            duration: 2.,
            payout: 0.25,
        },
        rule,
        counterfactual: Some(HankRule {
            inflation: 2.,
            ..rule
        }),
        shocks: vec![
            HankShock {
                monetary: 0.005,
                ..Default::default()
            },
            HankShock {
                default: 0.001,
                ..Default::default()
            },
            HankShock::default(),
        ],
        tolerance: 1e-9,
        max_iterations: 40,
    }
}
