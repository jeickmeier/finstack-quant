//! Fixed independent R, Python and analytic references for nonparametric fits.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    BinscatterSpec, CutoffKernel, DensityBandwidth, DensityJumpSpec, DensityKernel, DensitySpec,
    DiscontinuitySpec, LocalMethod, LocalSmoothSpec, SplinePenalty, SplineSpec, binscatter,
    density, density_jump, discontinuity, local_smooth, spline,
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
    let suite = load_suite_from_str::<Case>(include_str!("golden/smooth.json"))?;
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

#[test]
fn unit_mass_and_unit_variance_kernel_heights() -> Result<()> {
    for (kernel, height) in [
        (DensityKernel::Gaussian, 0.3989422804014327),
        (DensityKernel::Triangular, 0.408248290463863),
        (DensityKernel::Uniform, 0.2886751345948129),
        (DensityKernel::Epanechnikov, 0.33541019662496846),
    ] {
        let fit = density(&DensitySpec {
            x: vec![0., 0.],
            grid: vec![-12., 0., 12.],
            kernel,
            bandwidth: DensityBandwidth::Fixed(1.),
        })?;
        compare(&fit.density, &[0., height, 0.]);
        compare(&fit.cdf, &[0., 0.5, 1.]);
    }
    Ok(())
}

#[test]
fn clamped_endpoints_and_partition_reproduce_an_affine_response() -> Result<()> {
    let spec = SplineSpec {
        x: vec![0., 1., 2., 3., 4., 5.],
        y: vec![1., 3., 5., 7., 9., 11.],
        grid: vec![0., 2.5, 5.],
        degree: 2,
        knots: vec![2.5],
        penalty: SplinePenalty::None,
        controls: None,
        grid_controls: None,
    };
    let fit = spline(&spec)?;
    compare(&fit.fitted, &[1., 6., 11.]);
    compare(&fit.basis[0], &[1., 0., 0., 0.]);
    compare(&fit.basis[1], &[0., 0.5, 0.5, 0.]);
    compare(&fit.basis[2], &[0., 0., 0., 1.]);
    assert!(
        spline(&SplineSpec {
            grid: vec![6.],
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        spline(&SplineSpec {
            knots: vec![1., 1.],
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        spline(&SplineSpec {
            penalty: SplinePenalty::Ridge(0.25),
            controls: Some(vec![vec![1.]; 6]),
            grid_controls: Some(vec![vec![1.]; 3]),
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        spline(&SplineSpec {
            penalty: SplinePenalty::Roughness(-1.),
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        spline(&SplineSpec {
            controls: Some(vec![vec![1.]; 6]),
            ..spec
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn bins_keep_ties_and_reject_absorbed_columns() -> Result<()> {
    let spec = BinscatterSpec {
        x: vec![0., 2., 1., 1.],
        y: vec![1., 8., 2., 3.],
        bins: 2,
        controls: None,
        groups: None,
    };
    let fit = binscatter(&spec)?;
    assert_eq!(fit.counts, [3, 1]);
    assert_eq!(fit.membership, [0, 1, 0, 0]);
    compare(&fit.y, &[2., 8.]);
    assert!(
        binscatter(&BinscatterSpec {
            controls: Some(vec![vec![1.], vec![1.], vec![2.], vec![2.]]),
            groups: Some(vec![7, 7, 9, 9]),
            ..spec
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn local_support_and_bandwidth_failures() -> Result<()> {
    let spec = LocalSmoothSpec {
        x: vec![0., 1., 2., 3.],
        y: vec![1., 3., 5., 7.],
        grid: vec![0., 3.],
        method: LocalMethod::Polynomial {
            degree: 0,
            kernel: DensityKernel::Uniform,
            bandwidths: vec![1.],
        },
    };
    let fit = local_smooth(&spec)?;
    compare(&fit.fitted, &[2., 6.]);
    assert_eq!(fit.support, [2, 2]);
    assert!(
        local_smooth(&LocalSmoothSpec {
            method: LocalMethod::Polynomial {
                degree: 1,
                kernel: DensityKernel::Triangular,
                bandwidths: vec![0.5, 5.]
            },
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        local_smooth(&LocalSmoothSpec {
            method: LocalMethod::Lowess {
                span: 0.,
                iterations: 1
            },
            ..spec
        })
        .is_err()
    );
    for bandwidth in [
        DensityBandwidth::Silverman,
        DensityBandwidth::SheatherJones,
        DensityBandwidth::Fixed(-1.),
    ] {
        assert!(
            density(&DensitySpec {
                x: vec![1., 1.],
                grid: vec![1.],
                kernel: DensityKernel::Gaussian,
                bandwidth
            })
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn inadequate_distinct_scores_on_either_side_or_pilot_fail() {
    let spec = DiscontinuitySpec {
        score: vec![-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
        y: vec![-9., -7., -5., -3., -1., 6., 8., 10., 12., 14.],
        treatment: None,
        degree: 2,
        kernel: CutoffKernel::Uniform,
        cutoff: 0.,
        level: 0.95,
        bandwidth: Some(5.),
        bias_bandwidth: Some(5.),
    };
    assert!(
        discontinuity(&DiscontinuitySpec {
            score: vec![-2., -2., -2., -1., -1., 0., 1., 2., 3., 4.],
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        discontinuity(&DiscontinuitySpec {
            score: vec![-5., -4., -3., -2., -1., 0., 1., 2., 2., 2.],
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        discontinuity(&DiscontinuitySpec {
            bias_bandwidth: Some(3.),
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        discontinuity(&DiscontinuitySpec {
            bias_bandwidth: None,
            ..spec.clone()
        })
        .is_err()
    );
    assert!(
        density_jump(&DensityJumpSpec {
            score: spec.score,
            cutoff: 0.,
            degree: 2,
            kernel: CutoffKernel::Uniform,
            bandwidth: 4.
        })
        .is_err()
    );
}

#[test]
fn oversized_work_is_rejected_before_fit_or_jackknife() {
    let lowess = LocalSmoothSpec {
        x: vec![0., 1., 2., 3., 4.],
        y: vec![1., 3., 5., 7., 9.],
        grid: vec![2.],
        method: LocalMethod::Lowess {
            span: 1.,
            iterations: usize::MAX,
        },
    };
    assert!(
        matches!(local_smooth(&lowess), Err(finstack_quant_core::Error::Validation(message)) if message.contains("work limit"))
    );
    let screen = DensityJumpSpec {
        score: vec![1.; 11_000],
        cutoff: 0.,
        degree: 1,
        kernel: CutoffKernel::Uniform,
        bandwidth: 1.,
    };
    assert!(
        matches!(density_jump(&screen), Err(finstack_quant_core::Error::Validation(message)) if message.contains("work limit"))
    );
}

#[test]
fn wide_uniform_window_preserves_empirical_density_slopes() -> Result<()> {
    let fit = density_jump(&DensityJumpSpec {
        score: vec![-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
        cutoff: 0.,
        degree: 2,
        kernel: CutoffKernel::Uniform,
        bandwidth: 1e200,
    })?;
    close(fit.left, 0.1);
    close(fit.right, 0.1);
    close(fit.jump, 0.);
    Ok(())
}
