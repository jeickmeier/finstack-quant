//! Stationary household examples. The savings problem has two Markov states with equal
//! income and the portfolio problem supplies separate liquid and illiquid asset grids.

pub(super) fn spec() -> crate::HouseholdSpec {
    crate::HouseholdSpec {
        grid: vec![0., 1., 2., 4.],
        income: vec![1., 1.],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 1.,
        rate: 0.,
        market: None,
        search: None,
        initial: None,
        refinements: 0,
        horizon: 0,
        inputs: vec![],
        shocks: vec![],
        step: None,
        curvature_step: None,
    }
}

pub(super) fn choices() -> crate::HouseholdChoiceSpec {
    crate::HouseholdChoiceSpec {
        grid: vec![0., 1., 2.],
        illiquid: vec![0., 1.],
        income: vec![1.],
        transition: vec![vec![1.]],
        beta: 0.5,
        risk_aversion: 1.,
        rate: 0.,
        illiquid_rate: 0.,
        adjustment_cost: 0.,
        participation: None,
        taste_scale: 0.,
        initial: None,
    }
}
