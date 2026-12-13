//! Additive terms: the natural cubic spline that carries a cohort's level,
//! and categorical effects coded to sum to zero over the mix of the rows
//! they are fitted on.
//!
//! Each term is prepared once from its training rows, which freezes the
//! spline's knots and supported range and a categorical's levels and
//! shares. The range is always one cohort's, and so are knots chosen by
//! support; the levels and shares are one cohort's, or those of every fitted
//! cohort for a term shared in a joint fit. Design rows are then built the
//! same way for training rows and for new rows.

mod categorical;
mod knots;
mod spline;

pub(crate) use categorical::CategoricalState;
pub(crate) use knots::KnotPolicy;
pub(crate) use spline::{NaturalCubic, SplineState};
