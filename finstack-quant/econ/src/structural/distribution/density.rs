//! Convex dual of continuous moment matching on a bounded asset interval.
//!
//! Standardize powers with the target variance before matching moments.
//! Each node’s reported mass includes its integration weight. A conditional
//! density requires a positive-mass income state with feasible variance.
use super::{
    WealthDensity,
    study::{failed, invalid},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log, powi},
        integration::gauss_legendre_grid,
        summation::scaled_dot,
    },
};
use nalgebra::{DMatrix, DVector};

fn evaluate(
    features: &DMatrix<f64>,
    weights: &DVector<f64>,
    lambda: &DVector<f64>,
) -> Result<(f64, DVector<f64>)> {
    let mut scores = features * lambda + weights;
    let peak = scores.max();
    scores.apply(|v| *v = exp(*v - peak));
    let sum = scores.sum();
    if !(sum > 0. && sum.is_finite() && peak.is_finite()) {
        return Err(failed("density normalization failed"));
    }
    Ok((peak + log(sum), scores / sum))
}

pub(super) fn fit(bounds: [f64; 2], moments: &[f64], segments: usize) -> Result<WealthDensity> {
    let n = moments.len();
    check_finite(bounds.iter().chain(moments))?;
    let [lo, hi] = bounds;
    if !(2..=6).contains(&n)
        || !(lo < moments[0] && moments[0] < hi)
        || moments[1] <= 0.
        || moments[1] >= (hi - moments[0]) * (moments[0] - lo)
        || segments == 0
    {
        return Err(invalid(
            "density requires interior mean, feasible positive variance, 2–6 moments and positive panels",
        ));
    }
    check_workspace(segments.saturating_mul(256))?;
    check_work(
        segments.saturating_mul(8 * 100 * 64 * n * n),
        "wealth density",
    )?;
    let grid = gauss_legendre_grid(lo, hi, 8, segments)?;
    let nodes: Vec<_> = grid.iter().map(|v| v.0).collect();
    let weights = DVector::from_iterator(nodes.len(), grid.iter().map(|v| log(v.1)));
    let sigma = moments[1].sqrt();
    let features = DMatrix::from_fn(nodes.len(), n, |i, j| {
        let power = j as i32 + 1;
        let target = if j == 0 {
            0.
        } else {
            moments[j] / powi(sigma, power)
        };
        powi((nodes[i] - moments[0]) / sigma, power) - target
    });
    check_finite(features.iter())?;
    let mut lambda = DVector::zeros(n);
    for iterations in 0..=100 {
        let (value, p) = evaluate(&features, &weights, &lambda)?;
        let gradient = features.transpose() * &p;
        let residual = gradient.amax();
        if residual <= 1e-10 {
            let mean = scaled_dot(&nodes, p.as_slice())?;
            let mut recovered = vec![mean];
            for k in 2..=n {
                recovered.push(
                    nodes
                        .iter()
                        .zip(&p)
                        .map(|(a, w)| w * powi(a - mean, k as i32))
                        .sum(),
                );
            }
            check_finite(&recovered)?;
            return Ok(WealthDensity {
                coefficients: lambda.as_slice().to_vec(),
                log_normalizer: value,
                recovered,
                residual,
                iterations,
                nodes,
                probabilities: p.as_slice().to_vec(),
            });
        }
        if iterations == 100 {
            break;
        }
        let centered = DMatrix::from_fn(nodes.len(), n, |i, j| {
            (features[(i, j)] - gradient[j]) * p[i].sqrt()
        });
        let hessian = centered.transpose() * centered;
        let direction = hessian
            .cholesky()
            .ok_or_else(|| failed("singular conditional moment covariance"))?
            .solve(&gradient);
        let descent = gradient.dot(&direction);
        let mut step = 1.;
        loop {
            let next = &lambda - step * &direction;
            if let Ok((candidate, _)) = evaluate(&features, &weights, &next)
                && candidate
                    <= value - 1e-4 * step * descent + 8. * f64::EPSILON * value.abs().max(1.)
            {
                lambda = next;
                break;
            }
            step *= 0.5;
            if step < 1e-12 {
                return Err(failed("density Newton line search failed"));
            }
        }
    }
    Err(failed("density moment residual did not converge"))
}

pub(super) fn conditional(grid: &[f64], mass: &[f64], n: usize) -> Result<Vec<WealthDensity>> {
    if !(2..=6).contains(&n) {
        return Err(invalid("conditional moments must be between two and six"));
    }
    let mut result = vec![];
    for row in mass.chunks_exact(grid.len()) {
        let total = row.iter().sum::<f64>();
        if total <= 0. {
            return Err(invalid("zero-mass income state has no conditional density"));
        }
        let mean = scaled_dot(grid, row)? / total;
        let mut moments = vec![mean];
        for k in 2..=n {
            moments.push(
                grid.iter()
                    .zip(row)
                    .map(|(a, m)| m * powi(a - mean, k as i32))
                    .sum::<f64>()
                    / total,
            );
        }
        result.push(fit([grid[0], grid[grid.len() - 1]], &moments, 64)?);
    }
    Ok(result)
}

/// Jacobian of the conditional multipliers in the fixed steady-state
/// standardized basis. The log-partition Hessian is the feature covariance.
pub(super) fn sensitivity(
    grid: &[f64],
    mass: &[f64],
    density: &WealthDensity,
) -> Result<DMatrix<f64>> {
    let n = density.recovered.len();
    let mean = density.recovered[0];
    let sigma = density.recovered[1].sqrt();
    let feature = |k: usize, value: f64| powi((value - mean) / sigma, k as i32 + 1);
    let mut scores = DMatrix::from_fn(n, density.nodes.len(), |k, j| feature(k, density.nodes[j]));
    let means = &scores * DVector::from_column_slice(&density.probabilities);
    for (mut col, p) in scores.column_iter_mut().zip(&density.probabilities) {
        col -= &means;
        col *= p.sqrt();
    }
    let cov = &scores * scores.transpose();
    let total = mass.iter().sum::<f64>();
    let target = DMatrix::from_fn(n, grid.len(), |k, j| {
        (feature(k, grid[j]) - means[k]) / total
    });
    let jac = cov
        .cholesky()
        .ok_or_else(|| failed("singular density sensitivity"))?
        .solve(&target);
    check_finite(jac.iter())?;
    Ok(jac)
}
