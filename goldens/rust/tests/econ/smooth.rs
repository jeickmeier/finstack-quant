//! Fixed independent R, Python and analytic references for nonparametric fits.

use finstack_quant_econ::{
    BinscatterSpec, DensityJumpSpec, DensitySpec, DiscontinuitySpec, LocalSmoothSpec, SplineSpec,
    binscatter, density, density_jump, discontinuity, local_smooth, spline,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Case {
    Binscatter {
        spec: BinscatterSpec,
        membership: Vec<usize>,
        x: Vec<f64>,
        y: Vec<f64>,
    },
    Density {
        spec: DensitySpec,
        bandwidth: f64,
        density: Vec<f64>,
        cdf: Vec<f64>,
    },
    LocalSmooth {
        spec: LocalSmoothSpec,
        fitted: Vec<f64>,
        bandwidth: Option<f64>,
        cv_scores: Vec<f64>,
    },
    Spline {
        spec: SplineSpec,
        basis: Vec<Vec<f64>>,
        coefficients: Vec<f64>,
        fitted: Vec<f64>,
    },
    Discontinuity {
        spec: DiscontinuitySpec,
        estimate: f64,
        std_error: f64,
        bias_corrected: f64,
        robust_std_error: f64,
        rows: Vec<usize>,
        pilot_rows: Vec<usize>,
        automatic: bool,
        bandwidth: f64,
        bias_bandwidth: f64,
    },
    DensityJump {
        spec: DensityJumpSpec,
        left: f64,
        right: f64,
        jump: f64,
        std_error: f64,
        p_value: f64,
    },
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 2e-11, "{actual} vs {expected}");
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

#[test]
fn independent_r_and_rdrobust_references() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/smooth.json"))?;
    assert_eq!(suite.cases.len(), 14);
    for case in suite.cases {
        match case {
            Case::Binscatter {
                spec,
                membership,
                x,
                y,
            } => {
                let fit = binscatter(&spec)?;
                compare(&fit.x, &x);
                compare(&fit.y, &y);
                assert_eq!(fit.membership, membership);
                assert_eq!(fit.counts, [2, 2, 2, 2]);
            }
            Case::Density {
                spec,
                bandwidth,
                density: pdf,
                cdf,
            } => {
                let fit = density(&spec)?;
                assert_eq!(fit.grid, spec.grid);
                close(fit.bandwidth, bandwidth);
                compare(&fit.density, &pdf);
                compare(&fit.cdf, &cdf);
            }
            Case::LocalSmooth {
                spec,
                fitted,
                bandwidth,
                cv_scores,
            } => {
                let fit = local_smooth(&spec)?;
                assert_eq!(fit.grid, spec.grid);
                assert_eq!(fit.bandwidth, bandwidth);
                compare(&fit.fitted, &fitted);
                compare(&fit.cv_scores, &cv_scores);
            }
            Case::Spline {
                spec,
                basis,
                coefficients,
                fitted,
            } => {
                let fit = spline(&spec)?;
                compare(&fit.fitted, &fitted);
                compare(&fit.coefficients, &coefficients);
                assert_eq!(fit.basis.len(), basis.len());
                for (row, reference) in fit.basis.iter().zip(basis) {
                    compare(row, &reference);
                }
            }
            Case::Discontinuity {
                spec,
                estimate,
                std_error,
                bias_corrected,
                robust_std_error,
                rows,
                pilot_rows,
                automatic,
                bandwidth,
                bias_bandwidth,
            } => {
                let result = discontinuity(&spec)?;
                assert_eq!(result.automatic_bandwidth, automatic);
                assert_eq!(result.automatic_bias_bandwidth, automatic);
                close(result.fit.bandwidth, bandwidth);
                close(result.fit.bias_bandwidth, bias_bandwidth);
                let fit = result.fit;
                assert_eq!(fit.rows, rows);
                assert_eq!(fit.pilot_rows, pilot_rows);
                close(fit.estimate, estimate);
                close(fit.std_error, std_error);
                close(fit.bias_corrected, bias_corrected);
                close(fit.robust_std_error, robust_std_error);
            }
            Case::DensityJump {
                spec,
                left,
                right,
                jump,
                std_error,
                p_value,
            } => {
                let fit = density_jump(&spec)?;
                close(fit.left, left);
                close(fit.right, right);
                close(fit.jump, jump);
                close(fit.std_error, std_error);
                close(fit.p_value.unwrap(), p_value);
            }
        }
    }
    Ok(())
}
