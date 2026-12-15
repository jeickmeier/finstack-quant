//! Assemble independent and clustered covariances from coefficient influence rows.
use crate::{Covariance, LinearSpec};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::validate_covariance_matrix,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use std::collections::BTreeMap;

pub(super) fn calculation_error() -> Error {
    Error::Internal("linear inference cannot be represented in finite precision".into())
}

pub(super) struct Estimate {
    pub(super) matrix: Vec<Vec<f64>>,
    pub(super) unresolved: Vec<bool>,
    pub(super) cluster_count: Option<usize>,
    pub(super) other_cluster_count: Option<usize>,
    pub(super) intersection_count: Option<usize>,
}

// The coefficient-major Jacobian B = d(beta)/dy already contains the full
// analytic weights. Use the same B diag(residual) for every cluster partition.
pub(super) fn estimate(
    mut scores: Vec<f64>,
    multipliers: &[f64],
    spec: &LinearSpec,
    residual_df: usize,
) -> Result<Estimate> {
    let n = multipliers.len();
    let k = scores.len() / n;
    if spec.covariance.clustered() != spec.clusters.is_some()
        || spec.covariance.two_way() != spec.other_clusters.is_some()
    {
        return Err(Error::Validation(
            "cluster code arrays must match the requested covariance dimensions".into(),
        ));
    }
    if spec
        .clusters
        .iter()
        .chain(&spec.other_clusters)
        .any(|ids| ids.len() != n)
    {
        return Err(Error::Validation(
            "expected one cluster code per observation in each dimension".into(),
        ));
    }
    for column in scores.chunks_exact_mut(n) {
        for (b, m) in column.iter_mut().zip(multipliers) {
            *b *= m;
        }
    }

    let Some(first) = &spec.clusters else {
        let correction = if spec.covariance == Covariance::Hc1 {
            n as f64 / residual_df as f64
        } else {
            1.0
        };
        return Ok(Estimate {
            matrix: cross_product(&scores, n, correction)?,
            unresolved: vec![false; k],
            cluster_count: None,
            other_cluster_count: None,
            intersection_count: None,
        });
    };
    let adjust = matches!(spec.covariance, Covariance::Cr1 | Covariance::Cr1TwoWay)
        .then_some((n - 1) as f64 / residual_df as f64);
    let a = component(&scores, first.iter(), adjust)?;
    let mut estimate = Estimate {
        matrix: a.matrix,
        unresolved: a.unresolved,
        cluster_count: Some(a.count),
        other_cluster_count: None,
        intersection_count: None,
    };
    let Some(second) = &spec.other_clusters else {
        return Ok(estimate);
    };
    let b = component(&scores, second.iter(), adjust)?;
    let joint = component(&scores, first.iter().zip(second), adjust)?;
    estimate.other_cluster_count = Some(b.count);
    estimate.intersection_count = Some(joint.count);

    // If a partition refines the other, its entire contribution cancels
    // against the joint cells. Preserve even a tiny variance on the coarser axis.
    if joint.count == a.count {
        estimate.matrix = b.matrix;
        estimate.unresolved = b.unresolved;
        return Ok(estimate);
    }
    if joint.count == b.count {
        return Ok(estimate);
    }
    for (i, row) in estimate.matrix.iter_mut().enumerate() {
        for (j, value) in row.iter_mut().enumerate() {
            let components = [*value, b.matrix[i][j], -joint.matrix[i][j]];
            *value = neumaier_sum(components)?;
            if i == j {
                let scale = components.into_iter().map(f64::abs).fold(0.0, f64::max);
                let tol = 8.0 * f64::EPSILON * n as f64 * scale;
                estimate.unresolved[i] =
                    value.abs() <= tol || (estimate.unresolved[i] && b.unresolved[i]);
            }
        }
    }
    // Inclusion-exclusion can produce an indefinite estimate even when every
    // component alone is valid. Never replace it with a clipped approximation.
    let flat = estimate
        .matrix
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    validate_covariance_matrix(&flat, k).map_err(|error| match error {
        Error::Validation(message) => {
            Error::Validation(format!("invalid two-way cluster covariance: {message}"))
        }
        other => other,
    })?;
    Ok(estimate)
}

struct Component {
    count: usize,
    matrix: Vec<Vec<f64>>,
    unresolved: Vec<bool>,
}

fn component<K: Ord>(
    scores: &[f64],
    labels: impl ExactSizeIterator<Item = K>,
    adjust: Option<f64>,
) -> Result<Component> {
    let n = labels.len();
    let k = scores.len() / n;
    let mut map = BTreeMap::new();
    let index: Vec<_> = labels
        .map(|id| {
            let next = map.len();
            *map.entry(id).or_insert(next)
        })
        .collect();
    let count = map.len();
    drop(map);
    if count < 2 {
        return Err(Error::Validation(
            "cluster covariance requires at least two clusters in each dimension".into(),
        ));
    }

    let mut grouped = Vec::with_capacity(k * count);
    let mut unresolved = Vec::with_capacity(k);
    for column in scores.chunks_exact(n) {
        let mut sums = vec![NeumaierAccumulator::new(); count];
        let mut magnitude = vec![0.0; count];
        for (&score, &group) in column.iter().zip(&index) {
            sums[group].add(score).map_err(|_| calculation_error())?;
            magnitude[group] += score.abs();
        }
        let start = grouped.len();
        for sum in sums {
            grouped.push(sum.get_total()?);
        }
        // Exact cancellation within groups can leave only solve noise.
        let bound = magnitude.into_iter().fold(0.0, f64::max);
        let tol = 8.0 * f64::EPSILON * n as f64 * bound;
        unresolved.push(grouped[start..].iter().all(|s| s.abs() <= tol));
    }
    let correction = adjust.map_or(1.0, |df_factor| {
        count as f64 / (count - 1) as f64 * df_factor
    });
    Ok(Component {
        count,
        matrix: cross_product(&grouped, count, correction)?,
        unresolved,
    })
}

fn cross_product(scores: &[f64], width: usize, correction: f64) -> Result<Vec<Vec<f64>>> {
    let k = scores.len() / width;
    let mut matrix = vec![vec![0.0; k]; k];
    for i in 0..k {
        let left = &scores[i * width..(i + 1) * width];
        for j in 0..=i {
            let right = &scores[j * width..(j + 1) * width];
            let raw = neumaier_sum(left.iter().zip(right).map(|(a, b)| a * b))
                .map_err(|_| calculation_error())?;
            let value = raw * correction;
            if !value.is_finite() || (i == j && value == 0.0 && left.iter().any(|x| *x != 0.0)) {
                return Err(calculation_error());
            }
            matrix[i][j] = value;
            matrix[j][i] = value;
        }
    }
    Ok(matrix)
}
