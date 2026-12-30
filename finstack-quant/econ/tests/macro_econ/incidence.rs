//! Network incidence tests distinguish marginal responses to tiny shocks from changes in
//! finite scenarios.
//! Independent closed forms and tolerances in tests/reference/incidence.md.
use finstack_quant_econ::{
    IncidenceSpec, IoSpec, NetworkAdjustment, NetworkFactors, NetworkSpec, incidence,
};

fn close(v: f64, target: f64, tol: f64) {
    assert!(
        (v - target).abs() <= tol,
        "observed {v}, expected {target} within {tol}"
    );
}

fn economy() -> IncidenceSpec {
    IncidenceSpec {
        network: NetworkSpec {
            table: IoSpec {
                sectors: vec!["A".into(), "B".into()],
                transactions: vec![vec![0., 0.], vec![0., 0.]],
                final_demand: vec![50., 50.],
                ..Default::default()
            },
            tolerance: 1e-13,
            ..Default::default()
        },
        scales: vec![0., 0.5, 1.],
        full: false,
        step: 0.002,
    }
}

fn one_producer() -> IncidenceSpec {
    IncidenceSpec {
        network: NetworkSpec {
            table: IoSpec {
                sectors: vec!["A".into()],
                transactions: vec![vec![0.]],
                final_demand: vec![1.],
                ..Default::default()
            },
            productivity: Some(vec![1.]),
            tolerance: 1e-4,
            ..Default::default()
        },
        scales: vec![1.],
        full: false,
        step: 1e-5,
    }
}

#[test]
fn central_checks_resolve_shocks_smaller_than_scenario_tolerance() {
    // With one competitive producer and fixed labor, log output is exactly
    // log productivity. Allow roundoff amplified by h^-1 and h^-2.
    let fit = incidence(&one_producer()).unwrap();
    assert!(fit.adjustments.is_empty());
    close(fit.linear, 1., 1e-12);
    close(fit.central_linear, 1., 1e-10);
    close(fit.central_curvature, 0., 1e-5);
}

#[test]
fn reports_benchmark_adjustments_once_across_all_scenarios() {
    let mut s = economy();
    s.network.table.transactions = vec![vec![-3., 20.], vec![0., -4.]];
    s.network.table.final_demand = vec![-5., 40.];
    s.network.productivity = Some(vec![0.1, 0.]);
    assert!(incidence(&s).is_err());
    s.network.adjust_negative = true;
    let fit = incidence(&s).unwrap();
    assert_eq!(
        fit.adjustments,
        [
            NetworkAdjustment {
                supplier: "A".into(),
                purchaser: Some("A".into()),
                original: -3.
            },
            NetworkAdjustment {
                supplier: "A".into(),
                purchaser: None,
                original: -5.
            },
            NetworkAdjustment {
                supplier: "B".into(),
                purchaser: Some("B".into()),
                original: -4.
            },
        ]
    );
    close(fit.observed_output, 40., 1e-12);
    close(fit.cost_domar[0], 0.5, 1e-12);
    close(fit.linear, 0.05, 1e-12);
    close(fit.curves[1].exact, 0.025, 1e-10);
    close(fit.exact, 0.05, 1e-10);
}

#[test]
fn large_curve_is_rejected_before_solving_scenarios() {
    let mut s = one_producer();
    s.scales = vec![0.; 10_000_000];
    let error = incidence(&s).unwrap_err();
    assert!(error.to_string().contains("workspace"), "{error}");
}

#[test]
fn full_dense_response_accounts_for_repeated_factorizations() {
    let mut s = economy();
    s.network.table = IoSpec {
        sectors: (0..80).map(|i| format!("industry_{i}")).collect(),
        transactions: vec![vec![1.; 80]; 80],
        final_demand: vec![80.; 80],
        ..Default::default()
    };
    s.scales = vec![1.];
    s.full = true;
    let error = incidence(&s).unwrap_err();
    assert!(error.to_string().contains("work limit"), "{error}");
}

#[test]
fn competitive_domar_weights_propagate_intermediates() {
    let mut s = economy();
    s.network.table.transactions = vec![vec![20., 5.], vec![20., 0.]];
    s.network.table.final_demand = vec![75., 30.];
    s.network.productivity = Some(vec![0.078, 0.]);
    let f = incidence(&s).unwrap();
    assert_eq!(f.sectors, ["A", "B"]);
    for weights in [&f.revenue_domar, &f.cost_domar] {
        close(weights[0], 0.9523809523809523, 1e-11);
        close(weights[1], 0.47619047619047616, 1e-11);
    }
    close(f.factor_weights[0], 1., 1e-11);
    close(f.goods_incidence[0], -0.1, 1e-11);
    close(f.goods_incidence[1], -0.01, 1e-11);
    close(f.hulten, 0.07428571428571429, 1e-11);
    close(f.linear, 0.07428571428571429, 1e-11);
    close(f.exact, 0.07428571428571429, 1e-10);
    close(f.curves[1].exact, 0.037142857142857144, 1e-10);
    close(f.output_gap, 0., 1e-12);
    close(f.harberger, 0., 1e-12);
    assert!(f.full_hessian.is_none());

    s.network.markups = Some(vec![1.25, 1.25]);
    let distorted = incidence(&s).unwrap();
    close(distorted.revenue_domar[0], 0.9523809523809523, 1e-11);
    close(distorted.revenue_domar[1], 0.47619047619047616, 1e-11);
    close(distorted.cost_domar[0], 1.0434782608695652, 1e-11);
    close(distorted.cost_domar[1], 0.546583850931677, 1e-11);
}

#[test]
fn household_substitution_matches_log_sum_exp() {
    let mut s = economy();
    s.network.household_elasticity = 2.;
    s.network.productivity = Some(vec![1., 0.]);
    s.full = true;
    let f = incidence(&s).unwrap();
    close(f.linear, 0.5, 1e-11);
    close(f.sales_incidence[0], 0.25, 1e-11);
    close(f.curvature, 0.25, 1e-11);
    close(f.quadratic, 0.625, 1e-11);
    close(f.central_curvature, 0.25, 2e-6);
    close(f.exact, 0.6201145069582775, 1e-10);
    let gradient = f.gradient.unwrap();
    close(gradient[0], 0.5, 1e-11);
    close(gradient[2], 1., 1e-11);
    for h in [f.full_hessian.unwrap(), f.central_hessian.unwrap()] {
        close(h[0][0], 0.25, 2e-6);
        close(h[1][0], -0.25, 2e-6);
        close(h[0][1], -0.25, 2e-6);
        close(h[1][1], 0.25, 2e-6);
    }
}

#[test]
fn markup_gap_and_local_curvature_are_distinct() {
    let mut s = economy();
    s.network.markups = Some(vec![2., 1.]);
    s.network.markup_shocks = Some(vec![1., 0.]);
    s.full = true;
    let f = incidence(&s).unwrap();
    close(f.output_gap, 0.0588915178281918, 1e-10);
    close(f.harberger, 0.06005662673977517, 1e-11);
    close(f.observed_wedge_curvature, -0.10676733642626697, 1e-11);
    close(f.removal_linear, 0.11552453009332421, 1e-11);
    close(f.markup_effects[0], -0.5, 1e-12);
    close(f.factor_effects[0], 0.3333333333333333, 1e-12);
    close(f.allocative, -0.16666666666666666, 1e-12);
    close(f.linear, -0.16666666666666666, 1e-12);
    close(f.central_linear, -0.16666666666666666, 2e-6);
    close(f.curvature, -0.2222222222222222, 1e-12);
    close(f.full_hessian.unwrap()[3][4], 0.2222222222222222, 1e-11);
    close(f.central_hessian.unwrap()[3][4], 0.2222222222222222, 2e-6);
    close(f.exact, -0.26338251539014146, 1e-10);
}

#[test]
fn separate_factor_supplies_clear_at_endogenous_wages() {
    let mut s = economy();
    s.network.household_elasticity = 2.;
    s.network.endowments = Some(vec![1., 0.]);
    s.network.factors = Some(NetworkFactors::Payments {
        names: vec!["Land".into(), "Labor".into()],
        values: vec![vec![50., 0.], vec![0., 50.]],
    });
    let f = incidence(&s).unwrap();
    close(f.supply[0], 0.5, 1e-12);
    close(f.factor_incidence[0], -0.75, 1e-12);
    close(f.factor_incidence[1], -0.25, 1e-12);
    close(f.linear, 0.5, 1e-12);
    close(f.curvature, 0.125, 1e-12);
    close(f.exact, 0.5618596072403228, 1e-10);
}

#[test]
fn rejects_empty_curve_invalid_step_and_incompatible_shocks() {
    let mut s = economy();
    s.step = 0.;
    assert!(incidence(&s).is_err());
    s.step = 0.001;
    s.network.endowments = Some(vec![0., 0.]);
    assert!(incidence(&s).is_err());
    s.network.endowments = None;
    s.scales.clear();
    assert!(incidence(&s).is_err());
}

#[test]
fn nested_ces_curvature_includes_both_substitution_margins() {
    let mut s = economy();
    s.network.table = IoSpec {
        sectors: vec!["A".into(), "B".into(), "Composite".into()],
        transactions: vec![vec![0., 0., 25.], vec![0., 0., 25.], vec![0., 0., 0.]],
        final_demand: vec![0., 0., 100.],
        ..Default::default()
    };
    s.network.productivity = Some(vec![1., 0., 0.]);
    s.network.elasticity = Some(vec![1., 1., 0.5]);
    s.network.intermediate_elasticity = Some(vec![1., 1., 2.]);
    let f = incidence(&s).unwrap();
    close(f.linear, 0.25, 1e-11);
    close(f.curvature, 0.09375, 1e-11);
    close(f.central_curvature, 0.09375, 2e-6);
    close(f.exact, 0.2861190370241012, 1e-10);
}

#[test]
fn reciprocal_ces_network_matches_independent_relative_price_solution() {
    let mut s = economy();
    s.network.table.transactions = vec![vec![0., 20.], vec![10., 0.]];
    s.network.table.final_demand = vec![80., 40.];
    s.network.factors = Some(NetworkFactors::Payments {
        names: vec!["Land".into(), "Labor".into()],
        values: vec![vec![70., 0.], vec![0., 20.]],
    });
    s.network.markups = Some(vec![1.25, 1.25]);
    s.network.elasticity = Some(vec![0.5, 2.]);
    s.network.household_elasticity = 2.;
    s.network.productivity = Some(vec![0.2, -0.1]);
    s.network.endowments = Some(vec![0.05, -0.025]);
    s.network.markup_shocks = Some(vec![-0.04, 0.03]);
    let direction = incidence(&s).unwrap();
    assert!(direction.full_hessian.is_none());
    s.full = true;
    let full = incidence(&s).unwrap();
    for fit in [&direction, &full] {
        close(fit.goods_incidence[0], -0.2224389927310488, 1e-11);
        close(fit.factor_incidence[1], -0.13415238836967808, 1e-11);
        close(fit.linear, 0.164391225337487, 1e-11);
        close(fit.central_linear, 0.164391225337487, 2e-6);
        close(fit.curvature, 0.011185478198599112, 1e-11);
        close(fit.central_curvature, 0.011185478198599112, 2e-6);
        close(fit.quadratic, 0.16998396443678657, 1e-11);
        close(fit.exact, 0.169822870670126, 1e-10);
        close(fit.output_gap, 0.010620651935529536, 1e-10);
        close(fit.harberger, 0.011712304939537394, 1e-11);
    }
    // 90-digit decimal bisection on the relative price, independent of
    // the sparse production solver. See tests/reference/incidence.md.
    let reference = [
        [
            0.06709183743139557,
            -0.08316519234704012,
            0.09622532599838295,
            -0.09622532599838295,
            0.004965068850241316,
            -0.0018901805643849257,
        ],
        [
            -0.08316519234704012,
            0.1503255578592288,
            -0.03346955266362381,
            0.03346955266362381,
            0.008559584902653404,
            -0.023189283010604928,
        ],
        [
            0.09622532599838295,
            -0.03346955266362381,
            0.07443925210969919,
            -0.07443925210969919,
            -0.005734587064079172,
            -0.011526553066421462,
        ],
        [
            -0.09622532599838295,
            0.03346955266362381,
            -0.07443925210969919,
            0.07443925210969919,
            0.005734587064079172,
            0.011526553066421462,
        ],
        [
            0.004965068850241316,
            0.008559584902653404,
            -0.005734587064079172,
            0.005734587064079172,
            -0.05039821832205174,
            -0.02811876857978369,
        ],
        [
            -0.0018901805643849257,
            -0.023189283010604928,
            -0.011526553066421462,
            0.011526553066421462,
            -0.02811876857978369,
            -0.23384163547073475,
        ],
    ];
    for (matrix, tolerance) in [
        (full.full_hessian.unwrap(), 1e-11),
        (full.central_hessian.unwrap(), 2e-6),
    ] {
        assert_eq!(matrix.len(), 6);
        for (row, targets) in matrix.iter().zip(reference) {
            assert_eq!(row.len(), 6);
            for (&value, target) in row.iter().zip(targets) {
                close(value, target, tolerance);
            }
        }
    }
}

#[test]
fn wide_supply_chains_have_nonzero_directional_curvature() {
    let mut s = economy();
    let mut transactions = vec![vec![0.; 512]; 512];
    for (row, purchaser) in transactions.iter_mut().zip(256..512) {
        row[purchaser] = 1.;
    }
    s.network.table = IoSpec {
        sectors: (0..512).map(|i| format!("industry_{i}")).collect(),
        transactions,
        final_demand: [vec![0.; 256], vec![2.; 256]].concat(),
        ..Default::default()
    };
    s.network.productivity = Some([vec![0.1; 256], vec![0.; 256]].concat());
    s.network.elasticity = Some(vec![2.; 512]);
    let fit = incidence(&s).unwrap();
    assert!(fit.full_hessian.is_none());
    assert!(fit.central_hessian.is_none());
    close(fit.cost_domar[0], 0.001953125, 1e-12);
    close(fit.cost_domar[511], 0.00390625, 1e-12);
    close(fit.linear, 0.05, 1e-11);
    close(fit.curvature, 0.0025, 1e-11);
    close(fit.central_curvature, 0.0025, 2e-6);
    close(fit.quadratic, 0.05125, 1e-11);
    close(fit.exact, 0.05124947951362559, 1e-10);
}

#[test]
fn directional_only_on_a_wide_economy() {
    let mut s = economy();
    s.network.table = IoSpec {
        sectors: (0..512).map(|i| format!("industry_{i}")).collect(),
        transactions: vec![vec![0.; 512]; 512],
        final_demand: vec![1.; 512],
        ..Default::default()
    };
    s.network.productivity = Some(vec![0.1; 512]);
    let f = incidence(&s).unwrap();
    close(f.cost_domar[511], 0.001953125, 1e-12);
    close(f.linear, 0.1, 1e-11);
    close(f.exact, 0.1, 1e-10);
    close(f.curvature, 0., 1e-12);
    assert!(f.price_jacobian.is_none());
    assert!(f.central_hessian.is_none());
    s.full = true;
    assert!(incidence(&s).is_err());
}
