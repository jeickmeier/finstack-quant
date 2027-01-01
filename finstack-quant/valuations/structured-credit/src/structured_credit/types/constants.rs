//! Constants for structured credit instruments.
//!
//! This module contains the solver tolerances shared across structured credit
//! modeling.

// These tolerances are calibrated to market conventions for structured credit.
// Reference: Bloomberg BVAL, Intex, and industry-standard pricing systems.

/// Solver tolerance for Z-spread calculations (decimal spread).
///
/// The price objective is relative to the dirty settlement target. A tight
/// decimal-spread tolerance preserves clean/dirty round trips across notionals.
pub const Z_SPREAD_SOLVER_TOLERANCE: f64 = 1e-12;

/// Solver tolerance for YTM calculations (decimal yield).
///
/// Tight coordinate tolerance matching [`Z_SPREAD_SOLVER_TOLERANCE`] so the
/// post-solve native-currency residual gate is cleared across all notionals.
pub const YTM_SOLVER_TOLERANCE: f64 = 1e-12;
