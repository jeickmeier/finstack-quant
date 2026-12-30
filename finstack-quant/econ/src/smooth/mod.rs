//! Nonparametric regression, density estimation and cutoff designs.
//!
//! For a marginal distribution use [`crate::density()`]. For conditional
//! means choose binned summaries, local regression or a spline basis. The
//! cutoff routines compare one-sided estimates using a shared score scale.

mod bins;
mod common;
mod cutoff;
mod density;
mod local;
mod spline;

pub use bins::{BinscatterFit, BinscatterSpec, binscatter};
pub use cutoff::{
    CutoffKernel, DensityJumpFit, DensityJumpSpec, DiscontinuityFit, DiscontinuitySpec,
    density_jump, discontinuity,
};
pub use density::{DensityBandwidth, DensityFit, DensityKernel, DensitySpec, density};
pub use local::{LocalMethod, LocalSmoothFit, LocalSmoothSpec, local_smooth};
pub use spline::{SplineFit, SplinePenalty, SplineSpec, spline};

pub(crate) use spline::basis_at;
