//! Conditional Gaussian profile likelihood for a common long-run vector.
//! Pesaran, Shin and Smith (1999), DOI 10.1080/01621459.1999.10474156.
//!
//! For each candidate long-run vector, refit the conditional equations by
//! unit. An accepted step cannot reduce the profile likelihood. Only a
//! converged step supplies inverse-information covariance.

use super::estimation::{
    Equation, Estimate, PanelArdlSpec, Sample, Slopes, likelihood, matrix, variance,
};
use crate::check_work;
use finstack_quant_core::math::summation::{neumaier_sum, scaled_dot};
use finstack_quant_core::{
    Error, Result,
    math::stats::{DesignOptions, LeastSquares, PreparedDesign},
};

struct Profile {
    equations: Vec<Equation>,
    log_likelihood: f64,
    derivative: Vec<f64>,
    response: Vec<f64>,
}

fn evaluate(spec: &PanelArdlSpec, samples: &[Sample], theta: &[f64]) -> Result<Profile> {
    let k = theta.len();
    let width = spec.width();
    let mut equations = Vec::new();
    let mut response = Vec::new();
    let mut derivative = Vec::new();
    let offset = usize::from(spec.intercept());
    for sample in samples {
        let n = sample.dy.len();
        let mut design = Vec::with_capacity(n * (width - k));
        for row in sample.design.chunks_exact(width) {
            let long = scaled_dot(&row[1..=k], theta)?;
            design.push(row[0] - long);
            design.extend_from_slice(&row[1 + k..]);
        }
        let prepared = PreparedDesign::new(
            &design,
            n,
            width - k,
            None,
            DesignOptions::core_ols(spec.intercept()),
        )?;
        let fit = prepared.solve(&sample.dy)?;
        let adjustment = fit.coefficients()[offset];
        let variance = variance(fit.residuals())?;
        let sigma = variance.sqrt();
        // Project level drivers off the local adjustment and all short-run
        // regressors before stacking, to remove nuisance parameters from
        // the scoring information. The residuals are already orthogonal.
        let start = derivative.len();
        derivative.resize(start + n * k, 0.);
        for j in 0..k {
            let x: Vec<_> = sample
                .design
                .chunks_exact(width)
                .map(|row| row[1 + j])
                .collect();
            let projection = prepared.project_residuals(&x)?;
            for (i, x) in projection.residuals.into_iter().enumerate() {
                derivative[start + i * k + j] = -adjustment * x / sigma;
            }
        }
        response.extend(fit.residuals().iter().map(|u| u / sigma));
        equations.push(Equation {
            intercept: spec.intercept().then(|| fit.coefficients()[0]),
            adjustment,
            long_run: Some(theta.to_vec()),
            short_run: fit.coefficients()[offset + 1..].to_vec(),
            residuals: fit.residuals().to_vec(),
            variance,
        });
    }
    Ok(Profile {
        log_likelihood: likelihood(&equations)?,
        equations,
        derivative,
        response,
    })
}

pub(super) fn pooled(spec: &PanelArdlSpec, samples: &[Sample], mg: &Estimate) -> Result<Estimate> {
    let k = spec.names.len();
    let work = spec
        .rows
        .len()
        .saturating_mul(spec.width())
        .saturating_mul(spec.width());
    let mut evaluations = 0usize;
    let mut profile = |theta: &[f64]| {
        evaluations += 1;
        check_work(
            work.saturating_mul(evaluations),
            "panel ARDL likelihood evaluations",
        )?;
        evaluate(spec, samples, theta)
    };
    // The conditional likelihood can have multiple modes. Select the best
    // starting likelihood among the arithmetic mean and up to eight unit fits.
    let mut theta = mg
        .slopes
        .as_ref()
        .map_or_else(|| vec![0.; k], |s| s.values.clone());
    let mut current = profile(&theta)?;
    for unit in mg.equations.iter().step_by(samples.len().div_ceil(8)) {
        if let Some(start) = &unit.long_run {
            let candidate = profile(start)?;
            if candidate.log_likelihood > current.log_likelihood {
                current = candidate;
                theta.clone_from(start);
            }
        }
    }

    let mut iterations = 0;
    let mut covariance = None;
    loop {
        let score = LeastSquares::fit(&current.derivative, k, &current.response, false, None)?;
        let step = score.coefficients();
        // Measure a small coefficient against a one-standardized-response
        // change. A fixed absolute floor would declare convergence at the
        // starting value merely by quoting a driver in smaller units.
        let converged = step.iter().zip(&theta).enumerate().all(|(j, (d, b))| {
            let sensitivity = current
                .derivative
                .chunks_exact(k)
                .map(|row| row[j].abs())
                .fold(0.0_f64, f64::max);
            d.abs() <= spec.tolerance * b.abs().max(sensitivity.recip())
        });
        if converged {
            // If A is the stacked projected derivative, the coefficient
            // sensitivity B=(A'A)^(-1)A' gives BB'=(A'A)^(-1).
            let weights = score.coefficient_weights()?;
            let n = current.response.len();
            covariance = Some(matrix(k, |i, j| {
                neumaier_sum((0..n).map(|r| weights[i * n + r] * weights[j * n + r]))
            })?);
            break;
        }
        if iterations >= spec.max_iter {
            break;
        }
        let mut scale = 1.;
        let mut accepted = false;
        for _ in 0..30 {
            let next: Vec<_> = theta.iter().zip(step).map(|(x, d)| x + scale * d).collect();
            let candidate = profile(&next)?;
            if candidate.log_likelihood >= current.log_likelihood {
                current = candidate;
                theta = next;
                iterations += 1;
                accepted = true;
                break;
            }
            scale *= 0.5;
        }
        if !accepted {
            break;
        }
    }
    if current
        .equations
        .iter()
        .all(|eq| super::estimation::weak(eq.adjustment))
    {
        return Err(Error::Validation(
            "PMG long-run slopes unidentified with uniformly weak adjustment".into(),
        ));
    }
    Ok(Estimate {
        equations: current.equations,
        iterations,
        converged: covariance.is_some(),
        slopes: Some(Slopes {
            values: theta,
            covariance,
        }),
    })
}
