//! Analytic checks for demand, cost pass-through and sectoral linkages.
use finstack_quant_econ::{
    BalanceMethod, BalanceSpec, DecompositionSpec, Extraction, ExtractionMode, IoFit, IoMetadata,
    IoMultipliers, IoSpec, Linkage, balance, decompose, leontief,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use std::collections::BTreeMap;

fn table() -> IoSpec {
    IoSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![20., 5.], vec![20., 0.]],
        final_demand: vec![75., 30.],
        demand_shock: Some(vec![7.8, 0.]),
        cost_shock: Some(vec![0.078, 0.]),
        ..IoSpec::default()
    }
}

fn single() -> IoSpec {
    IoSpec {
        sectors: vec!["A".into()],
        transactions: vec![vec![20.]],
        final_demand: vec![80.],
        ..IoSpec::default()
    }
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (x, y) in actual.iter().zip(expected) {
        assert!(
            (x - y).abs() <= 1e-12 * y.abs().max(1.0),
            "{x} differs from {y}"
        );
    }
}

// One synthetic economy, three independent numerical checks in golden/io.R.
// R's equivalent solves use direct price systems,
// an explicit household sector and a joint log-multiplier Newton system.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    io: IndustryReference,
    balancing: Vec<BalanceReference>,
    sda: PolarReference,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IndustryReference {
    spec: IoSpec,
    output: Vec<f64>,
    value_added: Vec<f64>,
    leontief_inverse: Vec<Vec<f64>>,
    ghosh_inverse: Vec<Vec<f64>>,
    output_change: Vec<f64>,
    leontief_price_change: Vec<f64>,
    ghosh_value_change: Vec<f64>,
    open: IoMultipliers,
    closed: IoMultipliers,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BalanceReference {
    spec: BalanceSpec,
    transactions: Vec<Vec<f64>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PolarReference {
    spec: DecompositionSpec,
    change: Vec<f64>,
    technology: Vec<f64>,
    level: Vec<f64>,
    mix: Vec<f64>,
    destination: Vec<f64>,
}

fn reference() -> Reference {
    let suite = load_suite_from_str::<Reference>(include_str!("../golden/io.json"))
        .expect("base R input-output reference");
    assert_eq!(suite.cases.len(), 1);
    suite.cases.into_iter().next().unwrap()
}

fn close_rows(actual: &[Vec<f64>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (row, target) in actual.iter().zip(expected) {
        close(row, target);
    }
}

#[test]
fn matches_r_direct_demand_price_and_household_solves() {
    let expected = reference().io;
    let fit = leontief(&expected.spec).unwrap();
    assert_eq!(fit.sectors, expected.spec.sectors);
    close(&fit.output, &expected.output);
    close(&fit.value_added, &expected.value_added);
    close_rows(&fit.leontief_inverse, &expected.leontief_inverse);
    close_rows(&fit.ghosh_inverse, &expected.ghosh_inverse);
    close(&fit.output_change, &expected.output_change);
    close(&fit.leontief_price_change, &expected.leontief_price_change);
    close(&fit.ghosh_value_change, &expected.ghosh_value_change);
    // Direct R solve of (I - B) dp = cost + tax, documented in national.md.
    close(
        &fit.ghosh_price_change,
        &[
            0.06280886627906976,
            0.000_333_696_705_426_355_9,
            0.03655220445736434,
        ],
    );
    for (actual, target) in [
        (fit.open, expected.open),
        (fit.closed.unwrap(), expected.closed),
    ] {
        close(&actual.output, &target.output);
        close(&actual.income.unwrap(), &target.income.unwrap());
        close(&actual.employment.unwrap(), &target.employment.unwrap());
    }
}

#[test]
fn matches_r_joint_newton_balancing_with_and_without_negative_flows() {
    let cases = reference().balancing;
    assert_eq!(cases.len(), 2);
    for (case, method) in cases
        .into_iter()
        .zip([BalanceMethod::Ras, BalanceMethod::Gras])
    {
        let fit = balance(&case.spec).unwrap();
        assert_eq!(fit.method, method);
        assert!(fit.max_error <= case.spec.tolerance.unwrap());
        close_rows(&fit.transactions, &case.transactions);
    }
}

#[test]
fn matches_r_direct_four_factor_polar_identities() {
    let expected = reference().sda;
    let fit = decompose(&expected.spec).unwrap();
    assert_eq!(fit.sectors, expected.spec.base.sectors);
    assert_eq!(fit.factors, expected.spec.factors.unwrap());
    close(&fit.change, &expected.change);
    close(&fit.technology, &expected.technology);
    close(&fit.level.unwrap(), &expected.level);
    close(&fit.mix.unwrap(), &expected.mix);
    close(&fit.destination.unwrap(), &expected.destination);
    close(&fit.residual, &[0.; 3]);
}

#[test]
fn asymmetric_network_shocks_and_linkages() {
    let result = leontief(&table()).unwrap();
    close(&result.output, &[100., 50.]);
    close(&result.value_added, &[60., 45.]);
    close(&result.technical[0], &[0.2, 0.1]);
    close(&result.allocation[0], &[0.2, 0.05]);
    close(&result.output_change, &[10., 2.]);
    close(&result.value_added_change, &[6., 1.8]);
    close(&result.leontief_price_change, &[0.10, 0.01]);
    close(&result.ghosh_price_change, &[0.10, 0.04]);
    close(&result.ghosh_value_change, &[10.0, 0.5]);
    close(
        &result.leontief_inverse[1],
        &[0.25641025641025644, 1.0256410256410258],
    );
    close(
        &result.ghosh_inverse[1],
        &[0.5128205128205129, 1.0256410256410258],
    );
    close(
        &result.open.output,
        &[1.5384615384615383, 1.1538461538461537],
    );
    close(
        &result.network.upstreamness,
        &[1.3461538461538463, 1.5384615384615383],
    );
    close(
        &result.network.backward,
        &[1.1428571428571428, 0.8571428571428571],
    );
    close(
        &result.network.domar_weights,
        &[0.9523809523809523, 0.47619047619047616],
    );
    close(&[result.network.domar_concentration], &[1.1337868480725624]);
    close(
        &result.network.downstreamness,
        &[1.5384615384615385, 1.153846153846154],
    );
    close(&[result.network.concentration], &[0.5555555555555556]);
    assert_eq!(
        result.network.classification,
        [Linkage::Backward, Linkage::Forward]
    );
    assert_eq!(
        result.network.leontief_classification,
        [Linkage::Key, Linkage::Independent]
    );
    assert!(result.closed.is_none());
    assert_eq!(
        serde_json::from_str::<IoFit>(&serde_json::to_string(&result).unwrap()).unwrap(),
        result
    );
}

#[test]
fn cross_block_demand_and_price_run_in_opposite_directions() {
    // Only the first sector supplies the last. All 33 gross outputs are 100.
    let mut spec = IoSpec {
        sectors: (0..33).map(|i| format!("industry_{i}")).collect(),
        transactions: vec![vec![0.; 33]; 33],
        final_demand: vec![100.; 33],
        named_demand_shock: Some(BTreeMap::from([("industry_32".into(), 10.)])),
        ..IoSpec::default()
    };
    spec.transactions[0][32] = 20.;
    spec.final_demand[0] = 80.;
    let mut costs = vec![0.; 33];
    costs[0] = 0.1;
    spec.cost_shock = Some(costs);
    let fit = leontief(&spec).unwrap();
    close(
        &[fit.leontief_inverse[0][32], fit.leontief_inverse[32][0]],
        &[0.2, 0.],
    );
    close(
        &[fit.ghosh_inverse[0][32], fit.ghosh_inverse[32][32]],
        &[0.2, 1.],
    );
    close(&[fit.output_change[0], fit.output_change[32]], &[2., 10.]);
    close(
        &[fit.leontief_price_change[0], fit.leontief_price_change[32]],
        &[0.1, 0.02],
    );
    close(
        &[fit.ghosh_price_change[0], fit.ghosh_price_change[32]],
        &[0.1, 0.],
    );
    close(
        &[fit.ghosh_value_change[0], fit.ghosh_value_change[32]],
        &[10., 2.],
    );
}

#[test]
fn supplied_metadata_requires_provenance_and_units() {
    let mut spec = table();
    spec.metadata = Some(IoMetadata {
        region: "CA".into(),
        unit: "million CAD".into(),
        year: 2020,
        valuation: "basic".into(),
        source: "national accounts".into(),
        final_demand_label: "sales".into(),
        primary_input_label: "inputs".into(),
    });
    let fit = leontief(&spec).unwrap();
    assert_eq!(fit.metadata.unwrap().source, "national accounts");
    spec.metadata.as_mut().unwrap().source = "  ".into();
    assert!(leontief(&spec).is_err());
    spec.metadata.as_mut().unwrap().source = "national accounts".into();
    spec.metadata.as_mut().unwrap().unit = String::new();
    assert!(leontief(&spec).is_err());
}

#[test]
fn reordered_labels_and_split_tax_agree() {
    let spec = IoSpec {
        sectors: vec!["B".into(), "A".into()],
        transactions: vec![vec![0., 20.], vec![5., 20.]],
        final_demand: vec![30., 75.],
        output: Some(vec![50., 100.]),
        value_added: Some(vec![45., 60.]),
        named_demand_shock: Some(BTreeMap::from([("A".into(), 7.8)])),
        cost_shock: Some(vec![0., 0.05]),
        tax_shock: Some(vec![0., 0.028]),
        ..IoSpec::default()
    };
    let result = leontief(&spec).unwrap();
    close(&result.output_change, &[2., 10.]);
    close(&result.leontief_price_change, &[0.01, 0.1]);
    close(&result.ghosh_price_change, &[0.04, 0.10]);
    close(&result.ghosh_value_change, &[0.5, 10.0]);
    close(
        &result.network.domar_weights,
        &[0.47619047619047616, 0.9523809523809523],
    );
    close(
        &result.network.downstreamness,
        &[1.153846153846154, 1.5384615384615385],
    );
}

#[test]
fn mixed_fixed_output_recovers_implied_demand() {
    let mut spec = table();
    spec.fixed_output_change = Some(BTreeMap::from([("B".into(), 0.)]));
    spec.demand_shock = Some(vec![8., 0.]);
    let result = leontief(&spec).unwrap();
    close(&result.output_change, &[10., 0.]);
    close(&result.demand_change, &[8., -2.]);
    spec.demand_shock = Some(vec![8., 2.]);
    assert!(leontief(&spec).is_err());
}

#[test]
fn household_closure_and_income_weights() {
    let mut spec = single();
    spec.income = Some(vec![40.]);
    spec.employment = Some(vec![5.]);
    spec.household_consumption = Some(vec![20.]);
    let result = leontief(&spec).unwrap();
    close(&result.open.output, &[1.25]);
    close(&result.open.income.unwrap(), &[0.5]);
    close(&result.open.employment.unwrap(), &[0.0625]);
    close(
        &[result.network.propagation_lengths[0][0].unwrap()],
        &[1.25],
    );
    let closed = result.closed.unwrap();
    close(&closed.output, &[1.6666666666666667]);
    close(&closed.income.unwrap(), &[0.6666666666666666]);
    close(&closed.employment.unwrap(), &[0.08333333333333333]);
    spec.income = Some(vec![80.]);
    spec.household_consumption = Some(vec![80.]);
    assert!(leontief(&spec).is_err());
}

#[test]
fn closure_needs_exogenous_leakage() {
    let mut spec = table();
    spec.income = Some(vec![60., 45.]);
    spec.household_consumption = Some(vec![0., 0.]);
    let fit = leontief(&spec).unwrap();
    close(
        &fit.closed.unwrap().output,
        &[1.5384615384615385, 1.153846153846154],
    );
    spec.household_consumption = Some(vec![75., 30.]);
    assert!(leontief(&spec).is_err());
}

#[test]
fn extraction_scales_self_input_once() {
    let mut spec = single();
    for (mode, share, expected, ratio, fraction) in [
        (ExtractionMode::Complete, 1., 100., 1.25, 1.),
        (ExtractionMode::Backward, 1., 20., 0.25, 0.2),
        (ExtractionMode::Forward, 1., 100., 1.25, 1.),
        (
            ExtractionMode::Partial,
            0.5,
            55.55555555555556,
            0.6944444444444444,
            0.5555555555555556,
        ),
    ] {
        spec.extraction = Some(Extraction {
            sectors: vec!["A".into()],
            mode,
            share,
        });
        let loss = leontief(&spec).unwrap().extraction.unwrap();
        close(&loss.sector_loss, &[expected]);
        close(
            &[
                loss.total_loss,
                loss.output_to_value_added,
                loss.output_share,
            ],
            &[expected, ratio, fraction],
        );
    }
}

#[test]
fn inconsistent_ill_conditioned_baseline_is_rejected_before_extraction() {
    let spec = IoSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![1. - 1e-10, 0.], vec![0., 0.]],
        final_demand: vec![1e-10, 0.001],
        output: Some(vec![1. - 8e-11, 0.001]),
        extraction: Some(Extraction {
            sectors: vec!["B".into()],
            mode: ExtractionMode::Complete,
            share: 1.,
        }),
        ..IoSpec::default()
    };
    // Reported margins pass at 1e-10, but A's implied output is about 5.
    let error = leontief(&spec).unwrap_err();
    assert!(error.to_string().contains("baseline output"), "{error}");
}

#[test]
fn extraction_preserves_small_losses_and_disconnected_industries() {
    // A has nearly unit own demand but its output is exactly representable.
    // The attenuation of B is smaller than one unit in its last place.
    let leakage = 2.0_f64.powi(-36);
    let mut spec = IoSpec {
        sectors: vec!["A".into(), "B".into(), "inactive".into()],
        transactions: vec![vec![1. - leakage, 0., 0.], vec![0.; 3], vec![0.; 3]],
        final_demand: vec![leakage, 0.001, 0.],
        extraction: Some(Extraction {
            sectors: vec!["B".into()],
            mode: ExtractionMode::Partial,
            share: 1e-20,
        }),
        ..IoSpec::default()
    };
    let loss = leontief(&spec).unwrap().extraction.unwrap();
    assert_eq!(loss.sector_loss, [0., 1e-23, 0.]);
    spec.extraction.as_mut().unwrap().share = 1.;
    let loss = leontief(&spec).unwrap().extraction.unwrap();
    assert_eq!(loss.sector_loss, [0., 0.001, 0.]);
}

#[test]
fn inactive_sector_is_excluded_from_averages() {
    let mut spec = IoSpec {
        sectors: vec!["active".into(), "dormant".into()],
        transactions: vec![vec![20., 0.], vec![0., 0.]],
        final_demand: vec![80., 0.],
        ..IoSpec::default()
    };
    let fit = leontief(&spec).unwrap();
    close(&fit.open.output, &[1.25, 0.]);
    close(&fit.network.backward, &[1., 0.]);
    close(&fit.network.domar_weights, &[1.25, 0.]);
    close(&fit.network.downstreamness, &[1.25, 0.]);
    close(&fit.ghosh_price_change, &[0., 0.]);
    assert_eq!(fit.network.classification[1], Linkage::Inactive);
    assert_eq!(fit.network.propagation_lengths[0][1], None);
    spec.demand_shock = Some(vec![0., 1.]);
    assert!(leontief(&spec).is_err());
    spec.demand_shock = None;
    spec.transactions[0][1] = 1.;
    assert!(leontief(&spec).is_err());
}

#[test]
fn independent_industries_with_extreme_unit_scales_keep_identity() {
    let spec = IoSpec {
        sectors: vec!["large".into(), "small".into()],
        transactions: vec![vec![0., 0.], vec![0., 0.]],
        final_demand: vec![1e200, 1e-200],
        cost_shock: Some(vec![0.5, -0.3]),
        ..IoSpec::default()
    };
    let fit = leontief(&spec).unwrap();
    close(&fit.open.output, &[1., 1.]);
    close(&fit.ghosh_value_change, &[0.5e200, -0.3e-200]);
    close(&fit.leontief_price_change, &[0.5, -0.3]);
}

#[test]
fn malformed_margins_and_unproductive_tables_fail() {
    for bad in [
        IoSpec::default(),
        IoSpec {
            transactions: vec![vec![1.]],
            ..table()
        },
        IoSpec {
            output: Some(vec![99., 50.]),
            ..table()
        },
        IoSpec {
            value_added: Some(vec![60., 44.]),
            ..table()
        },
        IoSpec {
            sectors: vec!["a".into(), "a".into()],
            ..table()
        },
        IoSpec {
            tax_shock: Some(vec![f64::NAN, 0.]),
            ..table()
        },
        IoSpec {
            employment: Some(vec![1.]),
            ..table()
        },
        IoSpec {
            final_demand: vec![0.],
            ..single()
        },
        IoSpec {
            transactions: vec![vec![-1.]],
            ..single()
        },
        IoSpec {
            household_consumption: Some(vec![10.]),
            ..single()
        },
        IoSpec {
            cost_shock: Some(vec![f64::MAX]),
            ..single()
        },
        IoSpec {
            named_demand_shock: Some(BTreeMap::from([("missing".into(), 1.)])),
            ..single()
        },
    ] {
        assert!(leontief(&bad).is_err(), "Bad table accepted: {bad:?}");
    }
    let mut wire = serde_json::json!({"sectors":["A"],"transactions":[[20.]],"final_demand":[80.]});
    assert_eq!(
        serde_json::from_value::<IoSpec>(wire.clone()).unwrap(),
        single()
    );
    wire["unexpected"] = serde_json::json!(1);
    assert!(serde_json::from_value::<IoSpec>(wire).is_err());
}
