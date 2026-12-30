//! Calendar-summed influence scores and shared linear algebra.
use super::study::{ProjectionInference, ProjectionStudySpec};
use crate::{HacKernel, ProjectionBand, series::correlogram::long_run_sum};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use std::collections::BTreeMap;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.to_owned())
}

pub(super) fn finite(value: f64) -> Result<f64> {
    crate::ensure_finite_computation(value, "projection arithmetic exceeded the finite range")
}

pub(super) fn interval(estimate: f64, se: f64, critical: f64) -> Result<ProjectionBand> {
    Ok(ProjectionBand {
        lower: finite((-critical).mul_add(se, estimate))?,
        upper: finite(critical.mul_add(se, estimate))?,
    })
}

pub(super) fn dot(a: &[f64], b: &[f64]) -> Result<f64> {
    neumaier_sum(a.iter().zip(b).map(|(x, y)| x * y))
}

pub(super) fn align(rows: &[usize], values: &[f64], n: usize) -> Vec<f64> {
    let mut aligned = vec![0.; n];
    for (&row, &value) in rows.iter().zip(values) {
        aligned[row] = value;
    }
    aligned
}

// Each column comprises contributions in original observation order. Off-sample
// origins are exact zeros. White treats each row as independent. A single
// time series has one row per date and DK aggregates all issuers on each date.
pub(super) fn covariance(spec: &ProjectionStudySpec, scores: &[Vec<f64>]) -> Result<Vec<Vec<f64>>> {
    if scores.is_empty() {
        return Ok(vec![]);
    }
    let mut blocks = BTreeMap::<i64, Vec<usize>>::new();
    for (i, row) in spec.rows.iter().enumerate() {
        let date = if matches!(spec.inference, ProjectionInference::White) {
            i as i64
        } else {
            i64::from(row.period)
        };
        blocks.entry(date).or_default().push(i);
    }
    let dates: Vec<_> = blocks.keys().copied().collect();
    let mut sums = Vec::with_capacity(scores.len());
    for column in scores {
        sums.push(
            blocks
                .values()
                .map(|rows| neumaier_sum(rows.iter().map(|&i| column[i])))
                .collect::<Result<Vec<_>>>()?,
        );
    }
    let columns: Vec<_> = sums.iter().map(Vec::as_slice).collect();
    long_run_sum(
        &dates,
        &columns,
        spec.inference.bandwidth(),
        HacKernel::Bartlett,
        false,
    )
}
