//! Equation system tests compare unrestricted and restricted seemingly unrelated
//! regressions with dense solutions.
//! Independent dense GLS references in reference/systems.R and reference/systems.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{SystemEquation, SystemMethod, SystemRestriction, SystemSpec, systems};

fn sample() -> SystemSpec {
    SystemSpec {
        rows: (0..8).map(|i| i.to_string()).collect(),
        equations: vec![
            SystemEquation {
                name: "demand".into(),
                names: vec!["constant".into(), "x".into()],
                x: vec![
                    vec![1., -3.],
                    vec![1., -2.],
                    vec![1., -1.],
                    vec![1., 0.],
                    vec![1., 1.],
                    vec![1., 2.],
                    vec![1., 3.],
                    vec![1., 4.],
                ],
                y: vec![1., 3., 5., 4., 7., 4., 8., 9.],
            },
            SystemEquation {
                name: "supply".into(),
                names: vec!["constant".into(), "w".into()],
                x: vec![
                    vec![1., 1.],
                    vec![1., -1.],
                    vec![1., 2.],
                    vec![1., 4.],
                    vec![1., 3.],
                    vec![1., 0.],
                    vec![1., 2.],
                    vec![1., 5.],
                ],
                y: vec![3., 1., 4., 6., 5., 1., 8., 8.],
            },
        ],
        method: SystemMethod::Sur,
        restrictions: vec![],
        instruments: vec![],
        tolerance: 1e-12,
        max_iterations: 100,
    }
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert!((a - b).abs() < 2e-10, "{a} vs {b}");
    }
}

#[test]
fn sur_and_restricted_sur_match_dense_bordered_systems() -> Result<()> {
    let mut spec = sample();
    let fit = systems(&spec)?;
    assert_eq!(fit.rows, spec.rows);
    assert_eq!(fit.equations, ["demand", "supply"]);
    assert_eq!(fit.terms[0], ["constant", "x"]);
    assert_eq!(fit.terms[1], ["constant", "w"]);
    assert_eq!(fit.iterations, 1);
    close(
        &fit.std_errors,
        &[
            0.4393116862824115,
            0.18204325063813273,
            0.7001098911054524,
            0.2520440202032332,
        ],
    );
    close(
        &fit.coefficients,
        &[
            4.673413687429754,
            0.9031726251404899,
            2.317942284674457,
            1.091028857662771,
        ],
    );
    close(
        &fit.covariance[1],
        &[
            -0.016569872551449007,
            0.033139745102898015,
            -0.013488626135814858,
            0.006744313067907427,
        ],
    );
    close(
        &fit.weight_covariance[0],
        &[1.4776785714285716, 0.46779336734693855],
    );
    close(
        &fit.error_covariance[0],
        &[1.4972863221691504, 0.6196377270633083],
    );
    close(
        &[fit.mcelroy_r_squared.unwrap(), fit.log_likelihood.unwrap()],
        &[0.6897814872671884, -26.34197465465079],
    );
    spec.restrictions.push(SystemRestriction {
        weights: vec![0., 1., 0., -1.],
        target: 0.,
    });
    let constrained = systems(&spec)?;
    assert_eq!(constrained.restrictions, spec.restrictions);
    close(
        &constrained.coefficients,
        &[
            4.643606600668172,
            0.9627867986636538,
            2.5744264026726915,
            0.9627867986636538,
        ],
    );
    close(
        &constrained.covariance[1],
        &[
            -0.012381718013200784,
            0.02476343602640157,
            -0.04952687205280314,
            0.024763436026401575,
        ],
    );
    spec.restrictions.push(SystemRestriction {
        weights: vec![0., 1., 0., -1.],
        target: 1.,
    });
    assert!(systems(&spec).is_err());
    Ok(())
}

#[test]
fn identical_designs_reproduce_ols_and_iteration_enforces_budget() -> Result<()> {
    let mut spec = sample();
    spec.equations[1].x = spec.equations[0].x.clone();
    close(
        &systems(&spec)?.coefficients,
        &[
            4.642857142857145,
            0.9642857142857142,
            4.142857142857145,
            0.7142857142857141,
        ],
    );
    let mut iterated = sample();
    iterated.method = SystemMethod::IteratedSur;
    let fit = systems(&iterated)?;
    close(
        &fit.coefficients,
        &[
            4.6934094300868985,
            0.8631811398262005,
            2.4316359375634895,
            1.0341820312182548,
        ],
    );
    assert!(fit.iterations > 1);
    assert!(fit.relative_change <= 1e-12);
    iterated.max_iterations = 1;
    assert!(systems(&iterated).is_err());
    Ok(())
}

#[test]
fn three_stage_uses_structural_residuals_and_distinct_projections() -> Result<()> {
    let mut spec = sample();
    spec.method = SystemMethod::ThreeStage;
    assert!(systems(&spec).is_err());
    spec.instruments.push(vec![
        vec![1., -4., 0.],
        vec![1., -1., 1.],
        vec![1., -2., 2.],
        vec![1., 1., 3.],
        vec![1., 3., 5.],
        vec![1., 1., 1.],
        vec![1., 3., 0.],
        vec![1., 5., 4.],
    ]);
    let fit = systems(&spec)?;
    close(
        &fit.coefficients,
        &[
            4.677877862900075,
            0.8942442741998521,
            2.823790181255424,
            0.8381049093722878,
        ],
    );
    close(
        &fit.weight_covariance[0],
        &[1.488648790788965, 0.5539005958850574],
    );
    close(
        &fit.error_covariance[0],
        &[1.5034340389074043, 0.8810779054998386],
    );
    assert_eq!(fit.log_likelihood, None);
    spec.instruments.push(vec![
        vec![1., 0., 2.],
        vec![1., 1., -1.],
        vec![1., 2., 0.],
        vec![1., 3., 4.],
        vec![1., 5., 2.],
        vec![1., 1., 0.],
        vec![1., 0., 1.],
        vec![1., 4., 6.],
    ]);
    let fit = systems(&spec)?;
    close(
        &fit.coefficients,
        &[
            4.677532158607211,
            0.8949356827855798,
            2.6209690253054005,
            0.9395154873472998,
        ],
    );
    close(
        &fit.covariance[1],
        &[
            -0.01805427767861229,
            0.03610855535722458,
            -0.015102583110922416,
            0.007551291555461208,
        ],
    );
    close(
        &fit.fitted[1],
        &[
            3.5604845126527005,
            1.6814535379581006,
            4.5,
            6.3790309746946,
            5.4395154873473,
            2.6209690253054005,
            4.5,
            7.318546462041899,
        ],
    );
    close(
        &fit.residuals[1],
        &[
            -0.5604845126527005,
            -0.6814535379581006,
            -0.5,
            -0.3790309746945999,
            -0.4395154873473004,
            -1.6209690253054005,
            3.5,
            0.6814535379581006,
        ],
    );
    spec.instruments[1] = vec![vec![1.]; 8];
    assert!(systems(&spec).is_err());
    Ok(())
}

#[test]
fn systems_reject_invalid_rows_rank_and_residual_dependence() {
    let mut spec = sample();
    spec.rows[0] = "1".into();
    assert!(systems(&spec).is_err());
    let mut spec = sample();
    spec.equations[1].x.pop();
    assert!(systems(&spec).is_err());
    let mut spec = sample();
    spec.equations[1].x = vec![vec![1., 1.]; 8];
    assert!(systems(&spec).is_err());
    let mut spec = sample();
    spec.equations[1].x = spec.equations[0].x.clone();
    spec.equations[1].y = spec.equations[0].y.clone();
    assert!(systems(&spec).is_err());
}

#[test]
fn iterated_restrictions_use_original_coefficient_units() -> Result<()> {
    let mut spec = sample();
    spec.method = SystemMethod::IteratedSur;
    spec.restrictions = vec![
        SystemRestriction {
            weights: vec![0., 1., 0., -1.],
            target: 0.5,
        },
        SystemRestriction {
            weights: vec![1., 0., 1., 0.],
            target: 7.,
        },
    ];
    assert!(systems(&spec).is_err());
    spec.max_iterations = 1000;
    let fit = systems(&spec)?;
    assert!(fit.relative_change <= 1e-12);
    close(
        &fit.coefficients,
        &[
            4.262544236043915,
            1.1747521319093117,
            2.7374557639560844,
            0.6747521319093118,
        ],
    );
    close(
        &fit.covariance[0],
        &[
            0.11379632358347261,
            0.012585392200687896,
            -0.11379632358347266,
            0.012585392200687906,
        ],
    );
    Ok(())
}

#[test]
fn projection_must_identify_each_equation() {
    let mut spec = sample();
    // The second instrument is orthogonal to both columns of the first design.
    spec.instruments = vec![vec![
        vec![1., 1.],
        vec![1., -2.],
        vec![1., 1.],
        vec![1., 0.],
        vec![1., 0.],
        vec![1., 0.],
        vec![1., 0.],
        vec![1., 0.],
    ]];
    assert!(systems(&spec).is_err());
    spec.method = SystemMethod::ThreeStage;
    assert!(systems(&spec).is_err());
    spec.instruments[0] = vec![vec![1., 1.]; 8];
    assert!(systems(&spec).is_err());
}

#[test]
fn reject_partial_missing_data_exact_fits_and_excess_work() {
    let mut spec = sample();
    spec.equations[1].y[2] = f64::NAN;
    assert!(systems(&spec).is_err());
    let mut spec = sample();
    spec.equations[1].y = vec![1.; 8];
    assert!(systems(&spec).is_err());
    let mut spec = sample();
    spec.method = SystemMethod::IteratedSur;
    spec.max_iterations = usize::MAX;
    assert!(systems(&spec).is_err());
}

#[test]
fn through_origin_equations_with_constant_outcomes_have_no_centered_r_squared() -> Result<()> {
    let mut spec = sample();
    spec.rows = (0..6).map(|i| i.to_string()).collect();
    spec.equations[0] = SystemEquation {
        name: "a".into(),
        names: vec!["first".into()],
        x: vec![vec![1.], vec![0.], vec![0.], vec![0.], vec![0.], vec![0.]],
        y: vec![0.1; 6],
    };
    spec.equations[1] = SystemEquation {
        name: "b".into(),
        names: vec!["second".into()],
        x: vec![vec![0.], vec![1.], vec![0.], vec![0.], vec![0.], vec![0.]],
        y: vec![0.2; 6],
    };
    let fit = systems(&spec)?;
    close(&fit.coefficients, &[0.02, 0.04]);
    assert_eq!(fit.mcelroy_r_squared, None);
    Ok(())
}
