//! Horizon regressions, joint moment and spline estimation, and structural systems.
//!
//! Use [`crate::local_projection()`] for a single shock and
//! [`crate::structural_projection()`] for a system with shock paths.
//! In each case a horizon denotes a calendar distance. Sorting the rows
//! cannot turn a gap into a one-period lead.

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
