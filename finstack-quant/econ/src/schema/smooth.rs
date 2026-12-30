//! Nonparametric smoothing and discontinuity examples. The density request illustrates
//! repeated observations and an explicit evaluation grid.

use crate::{
    BinscatterSpec, CutoffKernel, DensityBandwidth, DensityJumpSpec, DensityKernel, DensitySpec,
    DiscontinuitySpec, LocalMethod, LocalSmoothSpec, SplinePenalty, SplineSpec,
};
pub(super) fn density() -> DensitySpec {
    DensitySpec {
        x: vec![0., 0.],
        grid: vec![0.],
        kernel: DensityKernel::Gaussian,
        bandwidth: DensityBandwidth::Fixed(1.),
    }
}
pub(super) fn local_smooth() -> LocalSmoothSpec {
    LocalSmoothSpec {
        x: vec![0., 1., 2., 3.],
        y: vec![1., 3., 5., 7.],
        grid: vec![0., 3.],
        method: LocalMethod::Polynomial {
            degree: 1,
            kernel: DensityKernel::Uniform,
            bandwidths: vec![3.],
        },
    }
}
pub(super) fn spline() -> SplineSpec {
    SplineSpec {
        x: vec![0., 1., 2., 3., 4., 5.],
        y: vec![1., 3., 5., 7., 9., 11.],
        grid: vec![0., 2.5, 5.],
        degree: 2,
        knots: vec![2.5],
        penalty: SplinePenalty::None,
        controls: None,
        grid_controls: None,
    }
}
pub(super) fn binscatter() -> BinscatterSpec {
    BinscatterSpec {
        x: vec![0., 1., 2., 3.],
        y: vec![1., 3., 5., 7.],
        bins: 2,
        controls: None,
        groups: None,
    }
}
pub(super) fn discontinuity() -> DiscontinuitySpec {
    DiscontinuitySpec {
        score: vec![-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
        y: vec![-9., -7., -5., -3., -1., 6., 8., 10., 12., 14.],
        cutoff: 0.,
        degree: 2,
        kernel: CutoffKernel::Uniform,
        bandwidth: Some(5.),
        bias_bandwidth: Some(5.),
        level: 0.95,
        treatment: None,
    }
}
pub(super) fn density_jump() -> DensityJumpSpec {
    DensityJumpSpec {
        score: vec![-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
        cutoff: 0.,
        degree: 1,
        kernel: CutoffKernel::Uniform,
        bandwidth: 5.,
    }
}
