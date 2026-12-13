//! Per-cohort outcomes and diagnostics of a fit.
//!
//! What the data of one cohort cannot support is an outcome recorded here,
//! not an error: one thin cohort does not fail a run.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Diagnostics of a fit: one summary per declared cohort, in declared order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostics {
    /// One summary per declared cohort, in the order the spec declares them.
    pub cohorts: Vec<CohortSummary>,
}

/// What a fit recorded about one cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CohortSummary {
    /// The cohort's label: a declared level, or the pooled label.
    pub cohort: String,
    /// How the cohort's fit ended.
    pub outcome: Outcome,
    /// Number of training rows in the cohort.
    pub observations: usize,
    /// Sum of the weight column over the cohort's rows, as given.
    pub weight_sum: f64,
    /// Kish effective sample size `(sum w)^2 / sum w^2` of the cohort's
    /// weights; zero for a cohort with no rows.
    pub effective_sample_size: f64,
    /// Number of reweighted solves run. Zero under squared loss, and for a
    /// cohort that was not solved.
    pub iterations: u32,
    /// Effective degrees of freedom `trace((H'WH + P)^-1 H'WH)`, with `W` the
    /// observation weights times the final robustness weights. Present only
    /// for a converged cohort.
    pub degrees_of_freedom: Option<f64>,
    /// Residual scale the Huber threshold was last set from, on the fitting
    /// scale: 1.4826 times the weighted median absolute deviation. Absent
    /// under squared loss and for a cohort whose first solve was rejected.
    pub scale: Option<f64>,
    /// Huber threshold `max(floor, multiple * scale)` on the fitting scale.
    /// Absent whenever `scale` is.
    pub threshold: Option<f64>,
    /// Smallest Cholesky pivot of the penalized matrix, scaled to a unit
    /// diagonal and eliminated with diagonal pivoting, over every solve of
    /// the cohort. For an unidentified cohort it is the pivot that failed,
    /// which is negative when the factorization met a negative diagonal.
    /// Absent for a cohort that was not solved.
    pub min_pivot: Option<f64>,
    /// Smallest value of the served base curve over the check grid, in the
    /// response's own units. The grid cuts every interval between two
    /// neighboring nodes of the tabulated curve into eight equal steps. A
    /// negative value flags a curve that goes below zero. Present only for
    /// a converged cohort.
    pub min_curve_value: Option<f64>,
    /// Largest absolute difference over the same check grid between the
    /// served base curve, interpolated through the published nodes, and the
    /// fitted one, in the response's own units. For the natural cubic basis
    /// the tabulation is exact, so this is rounding error. Present only for
    /// a converged cohort.
    pub tabulation_error: Option<f64>,
}

/// How a cohort's fit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    /// The stop test passed after the scale was frozen; under squared loss,
    /// the single solve succeeded. Only a converged cohort is predicted and
    /// published.
    Converged {},
    /// The iteration budget ran out before the stop test passed.
    NotConverged {},
    /// The data cannot identify the cohort's coefficients.
    Unidentified {
        /// The identifiability check that failed.
        check: IdentifiabilityCheck,
    },
    /// The cohort is declared but the table holds no row for it.
    NoData {},
}

/// An identifiability check a cohort can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdentifiabilityCheck {
    /// The cohort's rows hold fewer than two distinct values of the spline's
    /// `x`, so not even a straight line is determined.
    DistinctX,
    /// The penalized matrix was rejected by the factorization, or its
    /// smallest scaled pivot fell below `control.min_pivot`.
    Pivot,
}

impl Outcome {
    /// Label used in messages: the wire value of `status`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Converged {} => "converged",
            Self::NotConverged {} => "not_converged",
            Self::Unidentified { .. } => "unidentified",
            Self::NoData {} => "no_data",
        }
    }
}
