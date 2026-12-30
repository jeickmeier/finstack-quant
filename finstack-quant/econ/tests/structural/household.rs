//! Independent savings, distribution, market and matching controls in reference/household.md.
use finstack_quant_econ::{
    HouseholdChoiceSpec, HouseholdFirm, HouseholdInput, HouseholdMarket, HouseholdMatching,
    HouseholdSearch, HouseholdShock, HouseholdSpec, Participation, household, household_choices,
};

fn example() -> HouseholdSpec {
    HouseholdSpec {
        grid: vec![0., 0.25, 0.5, 1., 2., 4., 8.],
        income: vec![0.4, 1.4],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 2.,
        rate: 0.02,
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

fn near(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "{actual} vs {expected}, tolerance {tol}"
    );
}

#[test]
fn equilibrium_matches_direct_joint_transition_and_euler_bisection() {
    let fit = household(&example()).unwrap();
    near(fit.assets, 0.4369306699115098, 1e-10);
    near(fit.consumption, 1.30873861339823, 1e-10);
    near(fit.state_mass[0], 0.1, 1e-11);
    near(fit.state_mass[1], 0.9, 1e-11);
    near(fit.consumption_policy[0][3], 0.725808438275537, 1e-10);
    near(fit.savings[1][0], 0.125823487540726, 1e-10);
    near(fit.savings[0][0], 0., 1e-12);
    near(fit.distribution[0][0], 0.05386156356710015, 1e-10);
    near(fit.distribution[1][2], 0.8043996449647061, 1e-10);
    assert!(fit.distribution.iter().flatten().all(|&p| p >= 0.));
    assert!(fit.mass_error < 1e-12);
    assert!(fit.distribution_error < 1e-12);
    assert!(fit.refinement[0].euler_error < 1e-9);
    assert!(fit.refinement[0].resource_error < 1e-10);
}

#[test]
fn refinement_tracks_an_initial_rise_in_midpoint_errors_at_the_constraint() {
    let spec = HouseholdSpec {
        refinements: 5,
        ..example()
    };
    let fit = household(&spec).unwrap();
    assert_eq!(fit.refinement.len(), 6);
    assert_eq!(fit.grid.len(), 25);
    near(fit.refinement[0].midpoint_error, 0.10198823224507358, 1e-10);
    near(fit.refinement[2].midpoint_error, 0.11915632221226191, 1e-10);
    near(
        fit.refinement[5].midpoint_error,
        0.006916615053051856,
        1e-10,
    );
    near(fit.assets, 0.342887408457705, 1e-10);
    for record in &fit.refinement {
        assert!(record.resource_error <= 1e-10);
        assert!(record.euler_error <= 1e-9);
        near(record.upper_mass, 0., 1e-10);
    }
}

#[test]
fn fake_news_matches_explicitly_resolved_news_at_each_date() {
    let spec = HouseholdSpec {
        horizon: 3,
        inputs: vec![
            HouseholdInput::Rate,
            HouseholdInput::Finding,
            HouseholdInput::Transfer,
        ],
        shocks: vec![
            HouseholdShock {
                transfer: 0.02,
                ..Default::default()
            },
            HouseholdShock {
                rate: 0.01,
                ..Default::default()
            },
            HouseholdShock {
                finding: 0.03,
                ..Default::default()
            },
        ],
        curvature_step: Some(0.01),
        ..example()
    };
    let fit = household(&spec).unwrap();
    let expected = [
        [
            [0.111433757943313, -0.375966733412447, -0.273328544653229],
            [0.082507730891912, 0.2065156367137, -0.307156793510899],
            [0.063792886295655, 0.155911869015313, 0.259824767512296],
        ],
        [
            [0.009162577851995, 0.03950187538182, 0.047723543394884],
            [0.082347413032924, -0.001188985898626, 0.027430743665402],
            [0.071084172026392, 0.074440585706714, -0.010536210326428],
        ],
        [
            [0.296488137241369, 0.219253762867577, 0.192721508518456],
            [0.180504257785152, 0.238214481707022, 0.169472030298046],
            [0.138323343590319, 0.136911951487129, 0.200055727850312],
        ],
    ];
    assert_eq!(fit.jacobians.len(), 3);
    for (j, target) in fit.jacobians.iter().zip(expected) {
        for (actual, row) in j.consumption.iter().zip(target) {
            for (&value, x) in actual.iter().zip(row) {
                near(value, x, 2e-8);
            }
        }
    }
    near(fit.jacobians[0].assets[2][1], 0.470267254248924, 2e-8);
    near(fit.jacobians[1].assets[0][2], -0.047723543378231, 2e-8);
    near(fit.jacobians[2].assets[1][1], 0.538146680170715, 2e-8);
    near(fit.path[0].assets, 0.455275516597358, 1e-10);
    near(fit.path[1].consumption, 1.314320777215496, 1e-10);
    near(fit.path[2].assets, 0.451365758520733, 1e-10);
    let expansion = fit.expansion.unwrap();
    near(expansion.assets_quadratic[0], -0.0001149770167963, 1e-9);
    near(expansion.consumption_quadratic[1], 0.0000278822354094, 1e-9);
}

#[test]
fn temporary_transfer_clears_bonds_with_anticipated_future_returns() {
    let mut s = example();
    s.rate = 0.01;
    s.market = Some(HouseholdMarket {
        bonds: 0.4369306699115098,
        lower_rate: -0.01,
        upper_rate: 0.04,
        firm: None,
    });
    s.shocks = vec![
        HouseholdShock {
            transfer: 0.005,
            ..Default::default()
        },
        HouseholdShock::default(),
    ];
    let fit = household(&s).unwrap();
    near(fit.rate, 0.02, 1e-9);
    near(fit.path[1].rate, -0.00429702366462, 1e-8);
    near(fit.path[1].next_rate, 0.039991719197246, 1e-8);
    for t in &fit.path {
        near(t.clearing_error.unwrap(), 0., 1e-9);
    }
    s.curvature_step = Some(0.1);
    let expansion = household(&s).unwrap().expansion.unwrap();
    near(
        expansion.consumption_quadratic[1],
        0.00064191776690814,
        1e-9,
    );
    near(expansion.assets_quadratic[1], 0., 1e-9);
    s.market.as_mut().unwrap().bonds = 20.;
    assert!(household(&s).is_err());
}

#[test]
fn competitive_returns_and_wages_clear_a_unit_of_capital() {
    let s = HouseholdSpec {
        income: vec![1.],
        transition: vec![vec![1.]],
        grid: vec![1., 2., 3.],
        beta: 0.8,
        risk_aversion: 1.,
        market: Some(HouseholdMarket {
            bonds: 0.,
            lower_rate: 0.,
            upper_rate: 0.1,
            firm: Some(HouseholdFirm {
                productivity: 1.,
                share: 0.25,
                depreciation: 0.21,
            }),
        }),
        ..example()
    };
    let fit = household(&s).unwrap();
    near(fit.rate, 0.04, 1e-10);
    near(fit.wage, 0.75, 1e-10);
    near(fit.capital, 1., 1e-10);
    near(fit.consumption, 0.79, 1e-10);
}

#[test]
fn match_creation_and_wage_norms_respond_to_the_same_productivity_news() {
    for (rigidity, vacancies, wage, news) in [
        (
            0.,
            0.10355168496884085,
            1.174030087672973,
            0.108133642695574,
        ),
        (1., 0.108493056, 1.116346153846154, 0.001513463254721),
        (
            0.8,
            0.10735370555110275,
            1.1295280456711503,
            0.029195473505439,
        ),
    ] {
        let s = HouseholdSpec {
            search: Some(HouseholdSearch {
                bargaining: 0.5,
                rigidity,
                matching: HouseholdMatching::CobbDouglas {
                    efficiency: 0.18,
                    elasticity: 0.5,
                },
                separation_elasticity: 0.,
            }),
            shocks: vec![
                HouseholdShock {
                    productivity: 0.1,
                    ..Default::default()
                },
                HouseholdShock::default(),
            ],
            horizon: 2,
            inputs: vec![HouseholdInput::Productivity],
            ..example()
        };
        let fit = household(&s).unwrap();
        let jobs = fit.jobs.unwrap();
        near(jobs.unemployment, 0.1, 1e-11);
        near(jobs.vacancies, 0.1, 1e-11);
        near(jobs.cost, 0.4326923076923077, 1e-11);
        near(jobs.hires, 0.018, 1e-11);
        near(jobs.separations, 0.018, 1e-11);
        let impact = fit.path[0].jobs.as_ref().unwrap();
        near(impact.wage, wage, 1e-10);
        near(impact.vacancies, vacancies, 1e-10);
        near(fit.jacobians[0].consumption[0][1], news, 2e-8);
        assert!(impact.entry_error < 1e-12);
    }
}

#[test]
fn cyclical_separations_feed_back_into_search_and_household_policies() {
    let s = HouseholdSpec {
        search: Some(HouseholdSearch {
            bargaining: 0.5,
            rigidity: 0.8,
            matching: HouseholdMatching::CobbDouglas {
                efficiency: 0.18,
                elasticity: 0.5,
            },
            separation_elasticity: 1.5,
        }),
        shocks: vec![
            HouseholdShock {
                productivity: 0.1,
                ..Default::default()
            },
            HouseholdShock::default(),
        ],
        horizon: 2,
        inputs: vec![HouseholdInput::Productivity],
        ..example()
    };
    let fit = household(&s).unwrap();
    near(fit.path[0].consumption, 1.055628224804852, 1e-10);
    near(fit.path[1].assets, 0.171814958991585, 1e-10);
    near(fit.jacobians[0].consumption[0][0], 0.078564437877571, 2e-8);
    near(fit.jacobians[0].consumption[1][0], 0.033246864750147, 2e-8);
    near(fit.jacobians[0].assets[1][0], 0.033534707025162, 2e-8);
}

#[test]
fn initial_mass_selects_among_closed_classes_and_periodic_chains_are_admitted() {
    let mut s = HouseholdSpec {
        income: vec![1., 1.],
        grid: vec![0., 1.],
        transition: vec![vec![1., 0.], vec![0., 1.]],
        ..example()
    };
    assert!(household(&s).is_err());
    s.initial = Some(vec![vec![0.25, 0.], vec![0.75, 0.]]);
    let fit = household(&s).unwrap();
    near(fit.state_mass[0], 0.25, 1e-12);
    s.initial = None;
    s.transition = vec![vec![0., 1.], vec![1., 0.]];
    near(household(&s).unwrap().state_mass[0], 0.5, 1e-12);
}

#[test]
fn rejects_invalid_resources_laws_brackets_and_unbounded_work() {
    for s in [
        HouseholdSpec {
            grid: vec![-10., 0., 2.],
            rate: 0.1,
            ..example()
        },
        HouseholdSpec {
            transition: vec![vec![1., 0.], vec![0., 0.5]],
            ..example()
        },
        HouseholdSpec {
            initial: Some(vec![vec![1.]]),
            ..example()
        },
        HouseholdSpec {
            inputs: vec![HouseholdInput::Wage],
            horizon: usize::MAX,
            ..example()
        },
        HouseholdSpec {
            search: Some(HouseholdSearch {
                matching: HouseholdMatching::CobbDouglas {
                    efficiency: 1.,
                    elasticity: 0.5,
                },
                bargaining: 0.5,
                rigidity: 0.,
                separation_elasticity: 0.,
            }),
            ..example()
        },
    ] {
        assert!(household(&s).is_err());
    }
}

fn portfolio() -> HouseholdChoiceSpec {
    HouseholdChoiceSpec {
        grid: vec![0., 1.],
        illiquid: vec![0., 0.25],
        income: vec![1.],
        transition: vec![vec![1.]],
        beta: 0.9,
        risk_aversion: 1.,
        rate: 0.,
        illiquid_rate: 0.5,
        adjustment_cost: 0.01,
        participation: None,
        taste_scale: 0.,
        initial: None,
    }
}

#[test]
fn illiquid_investment_pays_the_adjustment_cost_only_at_entry() {
    let fit = household_choices(&portfolio()).unwrap();
    assert_eq!(fit.shape, [1, 2, 2]);
    near(fit.choices[0][1].probability, 1., 1e-12);
    near(fit.choices[0][1].consumption, 0.74, 1e-12);
    near(fit.value[0], 0.7589422281235294, 2e-10);
    near(fit.value[2], 1.1778303565638344, 2e-10);
    near(fit.illiquid_assets, 0.25, 1e-12);
    near(fit.consumption, 1.125, 1e-12);
    near(fit.adjustment, 0., 1e-12);
    near(fit.resource_error, 0., 1e-12);
    assert!(fit.bellman_error <= 1e-11);
}

#[test]
fn participation_tastes_at_equal_utilities_split_work_evenly() {
    let s = HouseholdChoiceSpec {
        illiquid: vec![0.],
        income: vec![1.5],
        beta: 0.5,
        participation: Some(Participation {
            outside_income: 0.5,
            work_cost: 1.0986122886681098,
        }),
        taste_scale: 0.1,
        ..portfolio()
    };
    let fit = household_choices(&s).unwrap();
    near(fit.value[0], -1.2476649250079015, 1e-10);
    near(fit.employment, 0.5, 1e-12);
    near(fit.assets, 0., 1e-12);
    near(fit.consumption, 1., 1e-12);
}

#[test]
fn portfolio_requires_a_selected_mixture_if_stock_is_locked() {
    let mut s = HouseholdChoiceSpec {
        adjustment_cost: 10.,
        illiquid_rate: 0.,
        beta: 0.5,
        ..portfolio()
    };
    assert!(household_choices(&s).is_err());
    s.initial = Some(vec![0.4, 0., 0.6, 0.]);
    let fit = household_choices(&s).unwrap();
    near(fit.illiquid_assets, 0.15, 1e-12);
    s.adjustment_cost = -1.;
    assert!(household_choices(&s).is_err());
}

#[test]
fn bounded_matching_stops_posting_when_entry_loses_money() {
    let s = HouseholdSpec {
        beta: 0.5,
        search: Some(HouseholdSearch {
            matching: HouseholdMatching::Drw { curvature: 1. },
            bargaining: 0.5,
            rigidity: 1.,
            separation_elasticity: 0.,
        }),
        shocks: vec![
            HouseholdShock {
                productivity: -1.3,
                ..Default::default()
            },
            HouseholdShock::default(),
        ],
        ..example()
    };
    let fit = household(&s).unwrap();
    near(fit.jobs.unwrap().filling, 0.82, 1e-11);
    let impact = fit.path[0].jobs.as_ref().unwrap();
    near(impact.vacancies, 0., 1e-12);
    near(impact.hires, 0., 1e-12);
    near(fit.path[1].state_mass[0], 0.118, 1e-11);
}

#[test]
fn persistent_income_populations_retain_their_supplied_shares() {
    let s = HouseholdSpec {
        grid: vec![0., 1.],
        income: vec![1., 2.],
        transition: vec![vec![1., 0.], vec![0., 1.]],
        initial: Some(vec![vec![0.25, 0.], vec![0.75, 0.]]),
        shocks: vec![HouseholdShock {
            transfer: 0.01,
            ..Default::default()
        }],
        beta: 0.5,
        ..example()
    };
    let fit = household(&s).unwrap();
    near(fit.consumption, 1.75, 1e-12);
    near(fit.path[0].consumption, 1.76, 1e-12);
    near(fit.path[0].state_mass[0], 0.25, 1e-12);
}

#[test]
fn rare_switching_uses_exit_flows_and_preserves_label_invariance() {
    for income in [vec![1., 2.], vec![2., 1.]] {
        let s = HouseholdSpec {
            grid: vec![0., 1.],
            income,
            transition: vec![vec![0.99999999999999, 1e-14], vec![1e-14, 0.99999999999999]],
            rate: 0.,
            risk_aversion: 1.,
            ..example()
        };
        let fit = household(&s).unwrap();
        near(fit.state_mass[0], 0.5, 1e-12);
        near(fit.state_mass[1], 0.5, 1e-12);
        near(fit.consumption, 1.5, 1e-12);
    }
    let p = HouseholdChoiceSpec {
        illiquid: vec![0.],
        income: vec![1., 2.],
        transition: vec![vec![0.99999999999998, 2e-14], vec![1e-14, 0.99999999999999]],
        beta: 0.5,
        initial: Some(vec![1., 0., 0., 0.]),
        ..portfolio()
    };
    let fit = household_choices(&p).unwrap();
    near(fit.distribution[0], 0.3333333333333333, 1e-12);
    near(fit.distribution[2], 0.6666666666666666, 1e-12);
    near(fit.consumption, 1.6666666666666667, 1e-12);
}

#[test]
fn unresolved_slow_absorption_into_multiple_classes_is_rejected() {
    let s = HouseholdSpec {
        grid: vec![0., 1.],
        income: vec![1., 2., 3.],
        transition: vec![
            vec![0.99999999999999, 1e-14, 0.],
            vec![0., 1., 0.],
            vec![0., 0., 1.],
        ],
        initial: Some(vec![vec![1., 0.], vec![0., 0.], vec![0., 0.]]),
        rate: 0.,
        risk_aversion: 1.,
        ..example()
    };
    let error = household(&s).unwrap_err();
    assert!(error.to_string().contains("unresolved slow mixing"));
}
