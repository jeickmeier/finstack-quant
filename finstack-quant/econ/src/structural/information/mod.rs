//! Gaussian information design, forecast revisions and incomplete-information equilibria.
//! See the independent controls and conventions in `tests/reference/information.md`.

mod allocation;
mod averages;
mod solve;
mod types;

use crate::{KalmanSpec, check_finite, check_work, check_workspace};
pub use solve::information;
use solve::{
    LIMIT, Mat, TOL, covariance, discrepancy, failed, flat, invalid, matrix, rows, stable,
    symmetric,
};
use types::Rows;
pub use types::{
    InformationAllocation, InformationBudget, InformationCohort, InformationFit,
    InformationHousehold, InformationMovingAverage, InformationRegime, InformationSpec,
};
