//! Exact marginalization on finite parameter supports and optional posterior sampling.
//!
//! The restricted shock loadings are fitted separately at each support point.
//! Integrate the conditional weights within a candidate before combining model
//! evidence. Random replay samples do not determine the policy objective.
use super::{
    adapters::{slot, transform},
    kernel::*,
    types::*,
};
use crate::{check_finite, check_names, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::{elementary, random::Pcg64Rng},
};
use std::collections::BTreeSet;

fn normalized(log: &[f64]) -> Result<(f64, Vec<f64>)> {
    check_finite(log)?;
    let max = log.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut p = log
        .iter()
        .map(|v| elementary::exp(v - max))
        .collect::<Vec<_>>();
    let sum = p.iter().sum::<f64>();
    if sum <= 0. {
        return Err(invalid("empty probability support"));
    }
    for x in &mut p {
        *x /= sum;
    }
    Ok((max + elementary::log(sum), p))
}
fn prior(x: f64) -> Result<f64> {
    if !x.is_finite() || x <= 0. {
        return Err(invalid("support masses must be positive and finite"));
    }
    Ok(elementary::log(x))
}
fn point(s: &CounterfactualSpec, d: &PolicyDraw, group: usize) -> Result<Point> {
    let n = s.baseline.len();
    Ok(Point {
        weight: d.weight,
        group,
        base: vector(d.baseline.as_deref().unwrap_or(&s.baseline), n)?,
        r: transform(s, matrix(&d.responses, n, s.instruments.len())?)?,
    })
}

fn covariance(s: &CounterfactualSpec, b: &ModelBank) -> Result<Mat> {
    let m = b.rows.len();
    for (indices, limit) in [
        (&b.rows, s.baseline.len()),
        (&b.loading_columns, s.instruments.len()),
    ] {
        if indices.is_empty()
            || indices.len() > limit
            || indices.iter().any(|i| *i >= limit)
            || indices.iter().collect::<BTreeSet<_>>().len() != indices.len()
        {
            return Err(invalid(
                "target rows and loading columns must be distinct valid indices",
            ));
        }
    }
    if b.bandwidth == 0 || !b.ridge.is_finite() || b.ridge < 0. {
        return Err(invalid("invalid covariance regularization"));
    }
    let mut v = if let Some(draws) = &b.target_draws {
        if draws.len() < 2 || !b.covariance.is_empty() {
            return Err(invalid("supply a covariance or two or more target draws"));
        }
        check_work(draws.len().saturating_mul(m * m), "stacked IRF covariance")?;
        let mut avg = Vector::zeros(m);
        let mut cross = Mat::zeros(m, m);
        for (i, row) in draws.iter().enumerate() {
            let delta = vector(row, m)? - &avg;
            avg += &delta / (i + 1) as f64;
            cross += (&delta * delta.transpose()) * (i as f64 / (i + 1) as f64);
        }
        cross / (draws.len() - 1) as f64
    } else {
        matrix(&b.covariance, m, m)?
    };
    root(&v)?;
    let o = s.outcomes.len();
    for i in 0..m {
        let t = slot(s, b.rows[i] / o);
        for j in 0..m {
            let d = t.abs_diff(slot(s, b.rows[j] / o));
            v[(i, j)] *= (1. - d as f64 / b.bandwidth as f64).max(0.);
        }
        v[(i, i)] += b.ridge;
    }
    check_finite(v.iter())?;
    Ok(v)
}
pub(super) fn support(
    s: &CounterfactualSpec,
    reference: &Mat,
) -> Result<(Vec<Point>, Option<BankFit>)> {
    let Some(b) = &s.bank else {
        if s.draws.is_empty() {
            let p = Point {
                weight: 1.,
                base: Vector::from_column_slice(&s.baseline),
                r: reference.clone(),
                group: 0,
            };
            return Ok((vec![p], None));
        }
        let log = s
            .draws
            .iter()
            .map(|d| prior(d.weight))
            .collect::<Result<Vec<_>>>()?;
        let (_, probs) = normalized(&log)?;
        let mut points = Vec::with_capacity(probs.len());
        for (d, p) in s.draws.iter().zip(probs) {
            let mut x = point(s, d, 0)?;
            x.weight = p;
            points.push(x);
        }
        return Ok((points, None));
    };
    if b.models.is_empty() || b.models.iter().any(|m| m.draws.is_empty()) {
        return Err(invalid("empty model bank or support"));
    }
    check_workspace(b.samples.saturating_mul(8))?;
    let count = b.models.iter().map(|m| m.draws.len()).sum::<usize>();
    check_work(b.samples.saturating_mul(count), "posterior sampling")?;
    check_names(
        &b.models.iter().map(|m| m.name.clone()).collect::<Vec<_>>(),
        false,
    )?;
    let cov = covariance(s, b)?;
    let chol = cov
        .clone()
        .cholesky()
        .ok_or_else(|| invalid("singular target covariance: declare a positive ridge"))?;
    let l = chol.l();
    let m = b.rows.len();
    let y = vector(&b.target, m)?;
    let y = l.solve_lower_triangular(&y).ok_or_else(failed)?;
    let log_det = 2.
        * l.diagonal()
            .iter()
            .map(|x| elementary::log(*x))
            .sum::<f64>();
    let constant = -0.5 * (m as f64 * elementary::log(std::f64::consts::TAU) + log_det);
    let mut points = Vec::with_capacity(count);
    let mut models = Vec::new();
    let mut odds = Vec::new();
    for (group, model) in b.models.iter().enumerate() {
        if model.dates != s.dates
            || model.outcomes != s.outcomes
            || model.units != s.units
            || model.instruments != s.instruments
        {
            return Err(invalid("model bank dates, labels or units differ"));
        }
        let mut loadings = vec![];
        let mut log_scores = vec![];
        let log_mass = model
            .draws
            .iter()
            .map(|d| prior(d.weight))
            .collect::<Result<Vec<_>>>()?;
        let (mass, _) = normalized(&log_mass)?;
        for (d, log_prior) in model.draws.iter().zip(log_mass) {
            let p = point(s, d, group)?;
            let z = Mat::from_fn(m, b.loading_columns.len(), |i, j| {
                p.r[(b.rows[i], b.loading_columns[j])]
            });
            let z = l.solve_lower_triangular(&z).ok_or_else(failed)?;
            let (beta, rank) = projection(&z, &Mat::from_column_slice(m, 1, y.as_slice()))?;
            if rank < z.ncols() {
                return Err(invalid("unidentified restricted GLS loadings"));
            }
            let sq = (&y - z * beta.column(0)).norm_squared();
            log_scores.push(log_prior - mass + constant - 0.5 * sq);
            loadings.push(beta.as_slice().to_vec());
            points.push(p);
        }
        let (log_like, probabilities) = normalized(&log_scores)?;
        let log_evidence = log_like + model.log_evidence.unwrap_or(0.);
        odds.push(prior(model.prior)? + log_evidence);
        models.push(BankWeight {
            name: model.name.clone(),
            log_evidence,
            probability: 0.,
            probabilities,
            loadings,
        });
    }
    let (_, weights) = normalized(&odds)?;
    let mut index = 0;
    let mut pairs = Vec::new();
    for (group, (m, w)) in models.iter_mut().zip(weights).enumerate() {
        m.probability = w;
        for (j, p) in m.probabilities.iter().enumerate() {
            points[index].weight = w * p;
            pairs.push([group, j]);
            index += 1;
        }
    }
    let mut rng = Pcg64Rng::new(u64::from(b.seed), 0);
    let mut samples = Vec::with_capacity(b.samples);
    for _ in 0..b.samples {
        let mut u = rng.uniform();
        let mut chosen = 0;
        for (j, p) in points.iter().enumerate() {
            if p.weight == 0. {
                continue;
            }
            chosen = j;
            u -= p.weight;
            if u < 0. {
                break;
            }
        }
        samples.push(pairs[chosen]);
    }
    Ok((
        points,
        Some(BankFit {
            models,
            covariance: rows(&cov),
            ridge: b.ridge,
            samples,
        }),
    ))
}
