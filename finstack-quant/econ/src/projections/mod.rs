//! Horizon regressions, joint moment and spline estimation, and structural systems.
mod common;
mod estimates;
mod joint;
mod structural;
mod study;

pub use structural::{
    ProjectionImpulse, StructuralProjectionFit, StructuralProjectionSpec, structural_projection,
};
pub use study::{
    ProjectionEstimate, ProjectionInference, ProjectionMethod, ProjectionStudyFit,
    ProjectionStudySpec, projections,
};
