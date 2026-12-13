//! Additive terms: the natural cubic spline that carries a cohort's level,
//! and categorical effects coded to sum to zero over the cohort's mix.
//!
//! Each term is prepared once per cohort from the training rows, which
//! freezes the spline's supported range and a categorical's levels and
//! shares. Design rows are then built the same way for training rows and for
//! new rows.

mod categorical;
mod spline;

pub(crate) use categorical::CategoricalState;
pub(crate) use spline::{NaturalCubic, SplineState};
