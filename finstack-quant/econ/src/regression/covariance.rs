//! Assemble independent, serial and clustered covariances from coefficient influence rows.
//!
//! Each contiguous block contains one coefficient's influence across all observations.
//! Group and lag operations must use identical row order for every block. Resolution
//! bounds diagnose inference without changing the covariance entries.
use crate::{Covariance, LinearSpec};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::validate_covariance_matrix,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use std::collections::BTreeMap;

pub(super) fn calculation_error() -> Error {
    Error::Computation("linear inference cannot be represented in finite precision".into())
}

pub(crate) struct Estimate {
    pub(crate) matrix: Vec<Vec<f64>>,
    pub(super) variance_bound: Vec<f64>,
    pub(super) cluster_count: Option<usize>,
    pub(super) other_cluster_count: Option<usize>,
    pub(super) intersection_count: Option<usize>,
}

// Include roundoff in the derivative itself, even for a mathematically
// zero weight. Return a bound per row so grouped scores can aggregate it.
pub(crate) fn score_bounds(
    scores: &mut [f64],
    multipliers: &[(f64, f64)],
    classical: bool,
) -> Vec<f64> {
    let n = multipliers.len();
    let relative = 8.0 * f64::EPSILON * n as f64;
    let mut bounds = Vec::with_capacity(scores.len());
    for column in scores.chunks_exact_mut(n) {
        // Even a theoretically zero derivative may contain solve noise.
        // Keep this scale specific to the coefficient and its original units.
        let db = if classical {
            0.0
        } else {
            relative * column.iter().map(|b| b.abs()).fold(0.0, f64::max)
        };
        for (b, &(m, dm)) in column.iter_mut().zip(multipliers) {
            bounds.push(b.abs() * dm + db * (m.abs() + dm));
            *b *= m;
        }
    }

    bounds
}

// The symmetric kernel's absolute row sums are at most 2L + 1.
pub(crate) fn hac_bound(scores: &[f64], bounds: &[f64], bandwidth: usize) -> f64 {
    let norm = |v: &[f64]| v.iter().fold(0.0_f64, |a, x| elementary::hypot(a, *x));
    let delta = norm(bounds);
    (2.0 * bandwidth as f64 + 1.0) * delta * (2.0 * norm(scores) + delta)
}

pub(crate) enum Scaling {
    Classical { sigma: f64, root_weights: Vec<f64> },
    RowMultipliers(Vec<(f64, f64)>),
}

// The coefficient-major Jacobian B = d(beta)/dy already contains the full
// analytic weights. Each multiplier and its resolution share the same
// leverage correction. Reuse the scores and bounds across partitions.
pub(crate) fn estimate(
    mut scores: Vec<f64>,
    scaling: &Scaling,
    spec: &LinearSpec,
    residual_df: usize,
) -> Result<Estimate> {
    let n = match scaling {
        Scaling::Classical { root_weights, .. } => root_weights.len(),
        Scaling::RowMultipliers(rows) => rows.len(),
    };
    let k = scores.len() / n;
    if let Some(dates) = &spec.periods
        && (!matches!(spec.covariance, Covariance::Hac { .. })
            || dates.len() != n
            || dates.windows(2).any(|p| p[0] >= p[1]))
    {
        return Err(Error::Validation(
            "periods require HAC and one strictly increasing ordinal per row".into(),
        ));
    }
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
    let relative = 8.0 * f64::EPSILON * n as f64;
    let bounds = match scaling {
        Scaling::Classical {
            sigma,
            root_weights,
        } => {
            for column in scores.chunks_exact_mut(n) {
                for (b, &rw) in column.iter_mut().zip(root_weights) {
                    // Divide tiny normalized influence rows by rw (<= 1.0) before
                    // scaling by sigma so extreme sigma and tiny weights do not overflow.
                    let divided = *b / rw;
                    let scaled = if divided.is_finite() {
                        divided * *sigma
                    } else {
                        (*b * *sigma) / rw
                    };
                    if !scaled.is_finite() {
                        return Err(calculation_error());
                    }
                    *b = scaled;
                }
            }
            vec![0.0; scores.len()]
        }
        Scaling::RowMultipliers(multipliers) => score_bounds(
            &mut scores,
            multipliers,
            spec.covariance == Covariance::Classical,
        ),
    };

    if let Covariance::Hac { bandwidth, kernel } = spec.covariance
        && bandwidth != 0
    {
        if bandwidth >= n {
            return Err(Error::Validation(
                "HAC bandwidth must be smaller than the sample".into(),
            ));
        }
        let dates = (0..n)
            .map(|i| spec.periods.as_ref().map_or(i as i64, |p| i64::from(p[i])))
            .collect::<Vec<_>>();
        let columns = scores.chunks_exact(n).collect::<Vec<_>>();
        // The Jacobian in the influence scores already includes the design
        // normalization. Evaluate the unscaled sum directly to avoid dividing and multiplying by N.
        let matrix =
            crate::series::correlogram::long_run_sum(&dates, &columns, bandwidth, kernel, false)?;
        let flat = matrix.iter().flatten().copied().collect::<Vec<_>>();
        validate_covariance_matrix(&flat, k).map_err(|error| match error {
            Error::Validation(message) => {
                Error::Validation(format!("invalid HAC covariance: {message}"))
            }
            other => crate::map_core_numeric("invalid HAC covariance", other),
        })?;
        let variance_bound = columns
            .iter()
            .zip(bounds.chunks_exact(n))
            .map(|(s, d)| hac_bound(s, d, kernel.support(bandwidth, n)))
            .collect();
        return Ok(Estimate {
            matrix,
            variance_bound,
            cluster_count: None,
            other_cluster_count: None,
            intersection_count: None,
        });
    }

    let Some(first) = &spec.clusters else {
        let correction = if spec.covariance == Covariance::Hc1 {
            n as f64 / residual_df as f64
        } else {
            1.0
        };
        return Ok(Estimate {
            matrix: cross_product(&scores, n, correction)?,
            variance_bound: variance_bounds(&scores, &bounds, n, correction),
            cluster_count: None,
            other_cluster_count: None,
            intersection_count: None,
        });
    };
    let adjust = matches!(spec.covariance, Covariance::Cr1 | Covariance::Cr1TwoWay)
        .then_some((n - 1) as f64 / residual_df as f64);
    let a = component(&scores, &bounds, first.iter(), adjust)?;
    let mut estimate = Estimate {
        matrix: a.matrix,
        variance_bound: a.variance_bound,
        cluster_count: Some(a.count),
        other_cluster_count: None,
        intersection_count: None,
    };
    let Some(second) = &spec.other_clusters else {
        return Ok(estimate);
    };
    let b = component(&scores, &bounds, second.iter(), adjust)?;
    let joint = component(&scores, &bounds, first.iter().zip(second), adjust)?;
    estimate.other_cluster_count = Some(b.count);
    estimate.intersection_count = Some(joint.count);

    // If a partition refines the other, its entire contribution cancels
    // against the joint cells. Preserve even a tiny variance on the coarser axis.
    if joint.count == a.count {
        estimate.matrix = b.matrix;
        estimate.variance_bound = b.variance_bound;
        return Ok(estimate);
    }
    if joint.count == b.count {
        return Ok(estimate);
    }
    for (i, row) in estimate.matrix.iter_mut().enumerate() {
        for (j, value) in row.iter_mut().enumerate() {
            let components = [*value, b.matrix[i][j], -joint.matrix[i][j]];
            *value = neumaier_sum(components).map_err(|err| {
                crate::map_core_numeric("two-way cluster covariance sum overflowed", err)
            })?;
            if i == j {
                let scale = components.into_iter().map(f64::abs).fold(0.0, f64::max);
                estimate.variance_bound[i] +=
                    b.variance_bound[i] + joint.variance_bound[i] + relative * scale;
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
        other => crate::map_core_numeric("invalid two-way cluster covariance", other),
    })?;
    Ok(estimate)
}

pub(crate) struct Component {
    pub(crate) count: usize,
    pub(crate) matrix: Vec<Vec<f64>>,
    variance_bound: Vec<f64>,
}

pub(crate) fn component<K: Ord>(
    scores: &[f64],
    bounds: &[f64],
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
    let mut grouped_bounds = vec![0.0; k * count];
    let relative = 8.0 * f64::EPSILON * n as f64;
    for ((column, errors), group_errors) in scores
        .chunks_exact(n)
        .zip(bounds.chunks_exact(n))
        .zip(grouped_bounds.chunks_exact_mut(count))
    {
        let mut sums = vec![NeumaierAccumulator::new(); count];
        for ((&score, &error), &group) in column.iter().zip(errors).zip(&index) {
            sums[group].add(score).map_err(|_| calculation_error())?;
            // Add absolute errors before cancellation inside a cluster.
            group_errors[group] += error + relative * score.abs();
        }
        for sum in sums {
            grouped.push(
                sum.get_total()
                    .map_err(|err| crate::map_core_numeric("cluster score sum overflowed", err))?,
            );
        }
    }
    let correction = adjust.map_or(1.0, |df_factor| {
        count as f64 / (count - 1) as f64 * df_factor
    });
    Ok(Component {
        count,
        matrix: cross_product(&grouped, count, correction)?,
        variance_bound: variance_bounds(&grouped, &grouped_bounds, count, correction),
    })
}

// If a score differs by at most d, its square changes by at most
// d (2 |score| + d). Compare this diagnostic to the raw variance without
// adjusting the reported covariance matrix itself.
fn variance_bounds(scores: &[f64], bounds: &[f64], width: usize, correction: f64) -> Vec<f64> {
    scores
        .chunks_exact(width)
        .zip(bounds.chunks_exact(width))
        .map(|(scores, bounds)| {
            correction
                * scores
                    .iter()
                    .zip(bounds)
                    .map(|(s, d)| d * (2.0 * s.abs() + d))
                    .sum::<f64>()
        })
        .collect()
}

fn cross_product(scores: &[f64], width: usize, correction: f64) -> Result<Vec<Vec<f64>>> {
    let k = scores.len() / width;
    let mut matrix = vec![vec![0.0; k]; k];
    for i in 0..k {
        let left = &scores[i * width..(i + 1) * width];
        for j in 0..=i {
            let right = &scores[j * width..(j + 1) * width];
            let raw = scaled_dot(left, right).map_err(|_| calculation_error())?;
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
