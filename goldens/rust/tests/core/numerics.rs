//! Core numerics against Python `decimal` and NumPy.
//!
//! `generate_numerics.py`, beside the data, writes the six fixtures.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::scalars::InflationSeries;
use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::integration::{GaussHermiteQuadrature, gauss_legendre_grid};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, cholesky_psd, nearest_correlation,
};
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use serde::Deserialize;
use serde::de::DeserializeOwned;

fn load<T: DeserializeOwned>(name: &str, cases: usize) -> GoldenSuite<T> {
    let suite: GoldenSuite<T> =
        load_suite_from_path(data_path(&format!("core/{name}.json"))).expect("golden suite");
    assert_eq!(suite.meta.suite_id, name);
    assert_eq!(suite.cases.len(), cases);
    suite
}

fn tolerance<T>(suite: &GoldenSuite<T>, key: &str) -> f64 {
    suite.meta.extra["tolerance"][key]
        .as_f64()
        .expect("recorded tolerance")
}

fn assert_within(actual: f64, expected: f64, bound: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= bound,
        "{label}: got {actual}, expected {expected} within {bound}"
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binomial {
    id: String,
    trials: usize,
    probability: f64,
    mass: Vec<f64>,
}

#[test]
fn binomial_pmf_matches_decimal_in_every_cell() {
    let suite = load::<Binomial>("binomial_pmf", 5);
    let (relative, floor) = (
        tolerance(&suite, "relative"),
        tolerance(&suite, "relative_floor"),
    );
    for case in &suite.cases {
        let mut pmf = Vec::new();
        binomial_pmf_all_into(&mut pmf, case.trials, case.probability).expect("binomial PMF");
        assert_eq!(pmf.len(), case.mass.len(), "{}", case.id);
        for (k, (&actual, &expected)) in pmf.iter().zip(&case.mass).enumerate() {
            let bound = relative * expected.max(floor);
            assert_within(actual, expected, bound, &format!("{} cell {k}", case.id));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grid {
    id: String,
    a: f64,
    b: f64,
    order: usize,
    panels: usize,
    grid: Vec<(f64, f64)>,
}

#[test]
fn gauss_legendre_grid_matches_numpy() {
    let suite = load::<Grid>("gauss_legendre_grid", 4);
    for case in &suite.cases {
        let grid = gauss_legendre_grid(case.a, case.b, case.order, case.panels).expect("grid");
        assert_eq!(grid.len(), case.grid.len(), "{}", case.id);
        for (i, (&(point, weight), &(x, w))) in grid.iter().zip(&case.grid).enumerate() {
            let label = format!("{} node {i}", case.id);
            assert_within(point, x, tolerance(&suite, "point"), &label);
            assert_within(weight, w, tolerance(&suite, "weight"), &label);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hermite {
    id: String,
    order: usize,
    points: Vec<f64>,
    weights: Vec<f64>,
}

#[test]
fn gauss_hermite_rules_match_numpy() {
    let suite = load::<Hermite>("gauss_hermite", 5);
    for case in &suite.cases {
        let rule = GaussHermiteQuadrature::new(case.order).expect("supported order");
        for (key, actual, expected) in [
            ("point", rule.get_points(), &case.points),
            ("weight", rule.get_weights(), &case.weights),
        ] {
            assert_eq!(actual.len(), expected.len(), "{} {key}", case.id);
            for (i, (&value, &reference)) in actual.iter().zip(expected).enumerate() {
                let label = format!("{} {key} {i}", case.id);
                assert_within(value, reference, tolerance(&suite, key), &label);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Factor {
    id: String,
    n: usize,
    rank: usize,
    pivot_tolerance: f64,
    matrix: Vec<f64>,
    factor: Vec<f64>,
}

#[test]
fn rank_deficient_correlation_factor_matches_numpy() {
    let suite = load::<Factor>("correlation_factor", 1);
    for case in &suite.cases {
        let factor = cholesky_psd(&case.matrix, case.n, case.pivot_tolerance).expect("factor");
        let actual = factor.get_factor();
        assert_eq!(actual.len(), case.factor.len(), "{}", case.id);
        let columns = (0..case.n)
            .filter(|&column| {
                actual
                    .iter()
                    .skip(column)
                    .step_by(case.n)
                    .any(|&v| v != 0.0)
            })
            .count();
        assert_eq!(columns, case.rank, "{}", case.id);
        for (i, (&value, &expected)) in actual.iter().zip(&case.factor).enumerate() {
            let label = format!("{} entry {i}", case.id);
            assert_within(value, expected, tolerance(&suite, "absolute"), &label);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nearest {
    id: String,
    n: usize,
    options: NearestOptions,
    matrix: Vec<f64>,
    nearest: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NearestOptions {
    tolerance: f64,
    max_iterations: usize,
    eigen_epsilon: f64,
    eigen_max_iterations: usize,
    pivot_tolerance: f64,
    max_distance: f64,
}

#[test]
fn nearest_correlation_matches_numpy_projections() {
    let suite = load::<Nearest>("nearest_correlation", 2);
    for case in &suite.cases {
        let options = NearestCorrelationOpts::new(
            case.options.tolerance,
            case.options.max_iterations,
            case.options.eigen_epsilon,
            case.options.eigen_max_iterations,
            case.options.pivot_tolerance,
            case.options.max_distance,
        )
        .expect("controls");
        let actual =
            nearest_correlation(&case.matrix, case.n, options).expect("nearest correlation");
        assert_eq!(actual.len(), case.nearest.len(), "{}", case.id);
        for (i, (&value, &expected)) in actual.iter().zip(&case.nearest).enumerate() {
            let label = format!("{} row {} column {}", case.id, i / case.n, i % case.n);
            assert_within(value, expected, tolerance(&suite, "absolute"), &label);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Curve {
    id: String,
    curve: String,
    knots: Vec<(f64, f64)>,
    queries: Vec<(f64, f64)>,
}

#[test]
fn cpi_between_knots_and_linear_left_extension_match_their_closed_forms() {
    let suite = load::<Curve>("interpolation", 2);
    let relative = tolerance(&suite, "relative");
    for case in &suite.cases {
        let query: Box<dyn Fn(f64) -> finstack_quant_core::Result<f64>> = match case.curve.as_str()
        {
            "cpi" => {
                let curve = InflationCurve::builder("US-CPI")
                    .base_date(time::macros::date!(2025 - 01 - 01))
                    .series(InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        Currency::USD,
                        "first",
                    ))
                    .day_count(DayCount::Act365F)
                    .knots(case.knots.clone())
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("CPI curve");
                Box::new(move |t| curve.cpi(t))
            }
            "linear" => {
                let (times, values): (Vec<f64>, Vec<f64>) = case.knots.iter().copied().unzip();
                let curve = Interpolator::new(
                    InterpStyle::Linear,
                    times.into(),
                    values.into(),
                    ExtrapolationPolicy::Extend,
                )
                .expect("linear curve");
                Box::new(move |t| curve.interp(t))
            }
            other => panic!("unknown curve {other}"),
        };
        for &(time, expected) in &case.queries {
            let actual = query(time).expect("curve query");
            let label = format!("{} at {time}", case.id);
            assert_within(actual, expected, relative * expected.abs(), &label);
        }
    }
}
