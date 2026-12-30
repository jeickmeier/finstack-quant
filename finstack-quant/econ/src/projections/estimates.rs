//! Single-horizon fits and row-level influence functions.
//!
//! Fit each response on its own usable origins. Return contributions on
//! the common observation grid so overlapping samples enter cross-horizon
//! covariance without imposing a balanced panel.

use super::{
    common::{align, covariance, finite, invalid},
    study::{Frame, ProjectionEstimate, ProjectionMethod, ProjectionStudySpec},
};
use crate::{LogitSpec, logit, projection::Sample};
use finstack_quant_core::{
    Result,
    math::{
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};

fn design(frame: &Frame, last: &[f64]) -> Vec<f64> {
    let mut result = Vec::with_capacity(last.len() * (frame.width + 1));
    for (i, &v) in last.iter().enumerate() {
        result.extend_from_slice(&frame.sample.controls[i * frame.width..(i + 1) * frame.width]);
        result.push(v);
    }
    result
}

pub(super) fn marginal(
    spec: &ProjectionStudySpec,
    frame: &Frame,
    est: &mut ProjectionEstimate,
) -> Result<Vec<Vec<f64>>> {
    let sample = &frame.sample;
    let influence = match &spec.method {
        ProjectionMethod::Iv { grid } => iv(spec, frame, est, grid)?,
        ProjectionMethod::Propensity {
            probabilities,
            augmented,
        } => propensity(frame, est, probabilities.as_deref(), *augmented)?,
        _ => {
            let x = design(frame, &sample.shock);
            let fit = LeastSquares::fit(&x, frame.width + 1, &sample.y, frame.intercept, None)?;
            let index = fit.coefficients().len() - 1;
            let weights = fit.coefficient_weight_column(index)?;
            let slope = fit.coefficients()[index];
            est.effects.push(slope);
            let mut scores: Vec<Vec<f64>> = vec![
                weights
                    .iter()
                    .zip(fit.residuals())
                    .map(|(a, e)| a * e)
                    .collect(),
            ];
            if matches!(spec.method, ProjectionMethod::Logistic { .. }) {
                // Last two columns are probability × shock and the unmodified
                // shock. Evaluate the response at weights zero and one.
                est.effects
                    .push(finite(slope + fit.coefficients()[index - 1])?);
                let diff = fit.coefficient_weight_column(index - 1)?;
                scores.push(
                    weights
                        .iter()
                        .zip(diff)
                        .zip(fit.residuals())
                        .map(|((a, b), e)| (a + b) * e)
                        .collect(),
                );
            }
            scores
        }
    };
    Ok(influence
        .iter()
        .map(|column| align(&est.rows, column, spec.rows.len()))
        .collect())
}

fn iv(
    spec: &ProjectionStudySpec,
    frame: &Frame,
    est: &mut ProjectionEstimate,
    grid: &[f64],
) -> Result<Vec<Vec<f64>>> {
    let data = &frame.sample;
    let x = design(frame, &data.instrument);
    let reduced = LeastSquares::fit(&x, frame.width + 1, &data.y, frame.intercept, None)?;
    let first = LeastSquares::fit(&x, frame.width + 1, &data.shock, frame.intercept, None)?;
    let last = first.coefficients().len() - 1;
    let weights = first.coefficient_weight_column(last)?;
    let a = reduced.coefficients()[last];
    let b = first.coefficients()[last];
    let scores: Vec<Vec<f64>> = [&reduced, &first]
        .iter()
        .map(|model| {
            let values: Vec<_> = weights
                .iter()
                .zip(model.residuals())
                .map(|(w, r)| w * r)
                .collect();
            align(&est.rows, &values, spec.rows.len())
        })
        .collect();
    let v = covariance(spec, &scores)?;
    let critical = crate::normal_critical(spec.level)?;
    // At a proposed coefficient theta the reduced-form effect and score
    // are the outcome quantities minus theta times their first-stage peers.
    let mut mask = Vec::with_capacity(grid.len());
    for &theta in grid {
        let variance = finite(theta.mul_add(theta.mul_add(v[1][1], -2. * v[0][1]), v[0][0]))?;
        let bound = 64.
            * f64::EPSILON
            * (v[0][0] + theta.abs() * (2. * v[0][1].abs() + theta.abs() * v[1][1]));
        if variance <= bound {
            return Err(invalid(
                "Anderson-Rubin grid includes unresolved reduced-form uncertainty",
            ));
        }
        mask.push(finite((-theta).mul_add(b, a))?.abs() <= critical * variance.sqrt());
    }
    est.ar_set = crate::instruments::runs(grid, &mask);
    est.ar_accepted = mask;
    let scale = neumaier_sum(weights.iter().zip(&data.shock).map(|(w, d)| (w * d).abs()))?;
    if b.abs() <= 64. * f64::EPSILON * scale {
        est.weak_instrument = true;
        return Err(invalid(
            "zero first-stage relevance, use the Anderson-Rubin set",
        ));
    }
    let beta = finite(a / b)?;
    est.effects.push(beta);
    if v[1][1] > 0. {
        let ratio = b / v[1][1].sqrt();
        est.first_stage_wald = Some(finite(ratio * ratio)?);
    }
    if est.first_stage_wald.is_none_or(|wald| wald < 10.)
        && !crate::regression::linear::negligible_residual(
            first.residuals(),
            &data.shock,
            frame.intercept,
        )
    {
        est.weak_instrument = true;
        est.unavailable = Some("weak first stage, conventional IV uncertainty withheld".into());
        return Ok(vec![]);
    }
    Ok(vec![
        weights
            .iter()
            .zip(reduced.residuals())
            .zip(first.residuals())
            .map(|((w, e), f)| finite(w * (-beta).mul_add(*f, *e) / b))
            .collect::<Result<Vec<_>>>()?,
    ])
}

// A nuisance fit contributes gradient' × coefficient influence to the
// functional. All mean divisors are applied together after these additions.
fn adjustment(
    sample: &Sample,
    width: usize,
    gradient: &[f64],
    fit: &LeastSquares,
    rows: &[usize],
    errors: &[f64],
) -> Result<Vec<f64>> {
    let mut correction = vec![0.; sample.y.len()];
    let map = fit.coefficient_weights()?;
    for (j, weights) in map.chunks_exact(rows.len()).enumerate() {
        let partial = neumaier_sum(gradient.iter().enumerate().map(|(i, g)| {
            if j == 0 {
                *g
            } else {
                *g * sample.controls[i * width + j - 1]
            }
        }))?;
        for ((&row, &error), &w) in rows.iter().zip(errors).zip(weights) {
            correction[row] += partial * w * error;
        }
    }
    crate::check_finite(&correction)?;
    Ok(correction)
}

fn propensity(
    frame: &Frame,
    est: &mut ProjectionEstimate,
    known: Option<&[f64]>,
    augmented: bool,
) -> Result<Vec<Vec<f64>>> {
    let s = &frame.sample;
    let n = s.y.len();
    let k = frame.width;
    let p = if let Some(p) = known {
        est.rows.iter().map(|&i| p[i]).collect()
    } else {
        logit(
            &s.controls,
            &s.shock,
            &LogitSpec {
                names: (0..k).map(|j| format!("control_{j}")).collect(),
                intercept: true,
                ridge: 0.,
            },
        )?
        .probabilities
    };
    if p.iter().any(|&v| !(v > 0. && v < 1.)) || !s.shock.contains(&0.) || !s.shock.contains(&1.) {
        return Err(invalid(
            "propensity projection lacks overlap or observations in one arm",
        ));
    }
    let mut values = vec![0.; n];
    let mut correction = vec![0.; n];
    let mut logit_gradient = vec![0.; n];
    for treated in [false, true] {
        let sign = if treated { 1. } else { -1. };
        let rows: Vec<_> = (0..n).filter(|&i| (s.shock[i] > 0.) == treated).collect();
        let mut prediction = vec![0.; n];
        let gradient: Vec<_> = (0..n)
            .map(|i| {
                let weight = if treated {
                    s.shock[i] / p[i]
                } else {
                    (1. - s.shock[i]) / (1. - p[i])
                };
                sign * (1. - weight)
            })
            .collect();
        if augmented {
            let y: Vec<_> = rows.iter().map(|&i| s.y[i]).collect();
            let x: Vec<_> = rows
                .iter()
                .flat_map(|&i| s.controls[i * k..(i + 1) * k].iter().copied())
                .collect();
            let fit = LeastSquares::fit(&x, k, &y, true, None)?;
            for (i, value) in prediction.iter_mut().enumerate() {
                *value = finite(
                    fit.coefficients()[0]
                        + scaled_dot(&fit.coefficients()[1..], &s.controls[i * k..(i + 1) * k])?,
                )?;
            }
            let add = adjustment(s, k, &gradient, &fit, &rows, fit.residuals())?;
            for (total, delta) in correction.iter_mut().zip(add) {
                *total += delta;
            }
        }
        for i in 0..n {
            let weight = sign - gradient[i];
            let error = s.y[i] - prediction[i];
            values[i] += sign * prediction[i] + weight * error;
            let derivative = if treated { 1. - p[i] } else { -p[i] };
            logit_gradient[i] -= weight * derivative * error;
        }
    }
    if known.is_none() {
        let weights: Vec<_> = p.iter().map(|&v| v * (1. - v)).collect();
        let fitted = LeastSquares::fit(&s.controls, k, &s.shock, true, Some(&weights))?;
        let errors: Vec<_> = (0..n).map(|i| (s.shock[i] - p[i]) / weights[i]).collect();
        let rows: Vec<_> = (0..n).collect();
        let add = adjustment(s, k, &logit_gradient, &fitted, &rows, &errors)?;
        for (total, delta) in correction.iter_mut().zip(add) {
            *total += delta;
        }
    }
    let effect = finite(neumaier_sum(values.iter().copied())? / n as f64)?;
    let scores = (0..n)
        .map(|i| finite((values[i] - effect + correction[i]) / n as f64))
        .collect::<Result<Vec<_>>>()?;
    est.probabilities = p;
    est.effects.push(effect);
    Ok(vec![scores])
}
