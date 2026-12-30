//! Shared name resolution and stationary policy checks for structural estimation.
//! Population covariance calculations require stable dynamics at the candidate
//! parameter values.

use crate::{ModelSpec, PolicySpec, structural::dynamics::Linear};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

pub(super) type Mat = DMatrix<f64>;
pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(format!("Structural estimation: {msg}"))
}
pub(super) fn index(axis: &[String], label: &str) -> Result<usize> {
    axis.iter()
        .position(|x| x == label)
        .ok_or_else(|| invalid(&format!("unknown axis label {label}")))
}

pub(super) fn stationary(model: ModelSpec) -> Result<Linear> {
    let law = Linear::solve(&PolicySpec::new(model))?;
    if !law.fit.stationary {
        return Err(invalid("requires a stationary policy"));
    }
    Ok(law)
}
pub(super) fn covariance(law: &Linear) -> Result<Mat> {
    let n = law.a.nrows();
    Ok(Mat::from_row_slice(n, n, &law.covariance()?))
}
