//! Conditional probabilities, likelihood scores and damped Fisher updates.
//!
//! The working layout depends on the link. Ordered models share a linear
//! index across cuts and multinomial models have a separate index for each
//! nonreference category. Preserve the original code order in probabilities.

use super::ChoiceModel;
use crate::{LogitSpec, logit, regression::require_score_overlap};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::{
            logistic_tails, norm_cdf_unchecked, norm_pdf_unchecked, standard_normal_inv_cdf,
        },
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};

pub(super) struct Fit {
    pub(super) beta: DVector<f64>,
    pub(super) covariance: DMatrix<f64>,
    pub(super) probabilities: Vec<Vec<f64>>,
    pub(super) residuals: Vec<Vec<f64>>,
    pub(super) iterations: usize,
    pub(super) log_likelihood: f64,
}

pub(super) struct Distribution {
    pub(super) probabilities: Vec<f64>,
    pub(super) gradients: DMatrix<f64>,
    pub(super) location: Vec<f64>,
}

fn tails(model: ChoiceModel, z: f64) -> Result<(f64, f64, f64)> {
    if !z.is_finite() {
        return Err(Error::Computation("choice index overflow".into()));
    }
    if matches!(model, ChoiceModel::BinaryLogit | ChoiceModel::OrderedLogit) {
        let (lo, hi) = logistic_tails(z)?;
        Ok((lo, hi, lo * hi))
    } else {
        Ok((
            norm_cdf_unchecked(z),
            norm_cdf_unchecked(-z),
            norm_pdf_unchecked(z),
        ))
    }
}

pub(super) fn distribution(
    model: ChoiceModel,
    c: usize,
    row: &[f64],
    beta: &[f64],
) -> Result<Distribution> {
    let p = row.len();
    if c < 2 || beta.len() != model.dimension(p, c) {
        return Err(Error::Validation(
            "choice parameter count does not match design".into(),
        ));
    }
    let mut probabilities = vec![0.; c];
    let mut gradients = DMatrix::zeros(c, beta.len());
    let mut location = vec![0.; c];
    // Ordered models use thresholds instead of an intercept.
    let design = || {
        std::iter::once(1.)
            .chain(row.iter().copied())
            .collect::<Vec<_>>()
    };
    if model == ChoiceModel::MultinomialLogit {
        let design = design();
        for (a, block) in beta.chunks_exact(p + 1).enumerate() {
            probabilities[a + 1] = scaled_dot(&design, block)?;
        }
        let largest = probabilities.iter().copied().fold(0., f64::max);
        for v in &mut probabilities {
            *v = elementary::exp(*v - largest);
        }
        let sum = neumaier_sum(probabilities.iter().copied())?;
        for v in &mut probabilities {
            *v /= sum;
        }
        for (a, &pa) in probabilities.iter().enumerate() {
            for (b, &pb) in probabilities.iter().enumerate().skip(1) {
                let partial = pa * (f64::from(a == b) - pb);
                for (j, x) in design.iter().copied().enumerate() {
                    gradients[(a, (b - 1) * (p + 1) + j)] = x * partial;
                }
            }
        }
    } else if model.binary() {
        let design = design();
        let eta = scaled_dot(&design, beta)?;
        let (event, other, density) = tails(model, eta)?;
        probabilities.copy_from_slice(&[other, event]);
        location.copy_from_slice(&[-density, density]);
        for (j, x) in design.into_iter().enumerate() {
            gradients[(0, j)] = -density * x;
            gradients[(1, j)] = density * x;
        }
    } else {
        let (slopes, cuts) = beta.split_at(p);
        let eta = scaled_dot(row, slopes)?;
        if cuts.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(Error::Validation(
                "ordered cuts must increase strictly".into(),
            ));
        }
        let mut lower = (0., 1., 0.);
        for a in 0..c {
            let upper = if a + 1 < c {
                tails(model, cuts[a] - eta)?
            } else {
                (1., 0., 0.)
            };
            // Subtract on the small tail when both CDFs round to one.
            probabilities[a] = if lower.0 > 0.5 {
                lower.1 - upper.1
            } else {
                upper.0 - lower.0
            };
            location[a] = lower.2 - upper.2;
            for (j, x) in row.iter().enumerate() {
                gradients[(a, j)] = x * location[a];
            }
            if a > 0 {
                gradients[(a, p + a - 1)] = -lower.2;
            }
            if a + 1 < c {
                gradients[(a, p + a)] = upper.2;
            }
            lower = upper;
        }
    }
    if probabilities.iter().any(|&v| !(v > 0. && v <= 1.)) {
        return Err(Error::Computation(
            "choice probability underflow or separation".into(),
        ));
    }
    Ok(Distribution {
        probabilities,
        gradients,
        location,
    })
}

struct Evaluation {
    information: DMatrix<f64>,
    score: DVector<f64>,
    scores: Vec<f64>,
    probabilities: Vec<Vec<f64>>,
    residuals: Vec<Vec<f64>>,
    log_likelihood: f64,
}

fn evaluate(
    model: ChoiceModel,
    c: usize,
    x: &[Vec<f64>],
    y: &[usize],
    beta: &[f64],
) -> Result<Evaluation> {
    let d = beta.len();
    let mut information = DMatrix::zeros(d, d);
    let mut score = DVector::zeros(d);
    let mut scores = Vec::with_capacity(x.len() * d);
    let mut probabilities = vec![Vec::with_capacity(x.len()); c];
    let mut residuals = Vec::with_capacity(x.len());
    let mut log_terms = Vec::with_capacity(x.len());
    for (row, &observed) in x.iter().zip(y) {
        let dist = distribution(model, c, row, beta)?;
        let likelihood = dist.probabilities[observed];
        log_terms.push(elementary::log(likelihood));
        residuals.push(if model == ChoiceModel::MultinomialLogit {
            (1..c)
                .map(|a| f64::from(a == observed) - dist.probabilities[a])
                .collect()
        } else {
            vec![dist.location[observed] / likelihood]
        });
        for j in 0..d {
            let value = dist.gradients[(observed, j)] / likelihood;
            score[j] += value;
            scores.push(value);
        }
        for (a, &prob) in dist.probabilities.iter().enumerate() {
            probabilities[a].push(prob);
            // E[ss'] sums over possible responses, including unobserved categories.
            let gradient = dist.gradients.row(a).transpose() / prob.sqrt();
            information.ger(1., &gradient, &gradient, 1.);
        }
    }
    let log_likelihood = neumaier_sum(log_terms)?;
    Ok(Evaluation {
        information,
        score,
        scores,
        probabilities,
        residuals,
        log_likelihood,
    })
}

fn starting_values(
    model: ChoiceModel,
    c: usize,
    x: &[Vec<f64>],
    y: &[usize],
) -> Result<(DVector<f64>, usize)> {
    let p = x[0].len();
    if model == ChoiceModel::BinaryLogit {
        let fit = logit(
            &x.iter().flatten().copied().collect::<Vec<_>>(),
            &y.iter().map(|&a| a as f64).collect::<Vec<_>>(),
            &LogitSpec {
                names: (0..p).map(|j| format!("x{j}")).collect(),
                intercept: true,
                ridge: 0.,
            },
        )?;
        return Ok((DVector::from_vec(fit.coefficients), fit.iterations));
    }
    let mut beta = DVector::zeros(model.dimension(p, c));
    if model.ordered() {
        for j in 0..c - 1 {
            let fraction = y.iter().filter(|&&v| v <= j).count() as f64 / y.len() as f64;
            beta[p + j] = if model == ChoiceModel::OrderedLogit {
                elementary::log(fraction / (1. - fraction))
            } else {
                standard_normal_inv_cdf(fraction)?
            };
        }
    }
    Ok((beta, 0))
}

pub(super) fn estimate(model: ChoiceModel, c: usize, x: &[Vec<f64>], y: &[usize]) -> Result<Fit> {
    if x.is_empty() || x.len() <= model.dimension(x[0].len(), c) {
        return Err(Error::Validation(
            "choice model has insufficient observations".into(),
        ));
    }
    let (mut beta, start) = starting_values(model, c, x, y)?;
    let mut current = evaluate(model, c, x, y, beta.as_slice())?;
    for iterations in start..=100 {
        let factor = current
            .information
            .cholesky()
            .ok_or_else(|| Error::Validation("singular choice information".into()))?;
        let step = factor.solve(&current.score);
        if step.iter().any(|x| !x.is_finite()) {
            return Err(Error::Computation("unresolved choice score".into()));
        }
        if model == ChoiceModel::BinaryLogit || step.amax() < 1e-9 {
            require_score_overlap(
                &current.scores,
                beta.len(),
                "choice separation or deficient score rank",
            )?;
            return Ok(Fit {
                beta,
                covariance: factor.inverse(),
                probabilities: current.probabilities,
                residuals: current.residuals,
                iterations,
                log_likelihood: current.log_likelihood,
            });
        }
        let mut scale = 1.;
        let slack = 16. * f64::EPSILON * current.log_likelihood.abs().max(1.);
        loop {
            let trial = &beta + &step * scale;
            if let Ok(next) = evaluate(model, c, x, y, trial.as_slice())
                && next.log_likelihood + slack >= current.log_likelihood
            {
                current = next;
                beta = trial;
                break;
            }
            scale *= 0.5;
            if scale < 1e-12 {
                return Err(Error::Computation("choice line search failed".into()));
            }
        }
    }
    Err(Error::Validation(
        "choice scoring did not converge, check separation".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_cancellation_preserves_binary_and_ordered_indices() -> Result<()> {
        // Equal and opposite unrepresentable products leave a zero predictor.
        // For logit, the median cut gives exactly half the probability mass.
        let row = [f64::MAX, -f64::MAX];
        let binary = distribution(ChoiceModel::BinaryLogit, 2, &row, &[0., 2., 2.])?;
        assert_eq!(binary.probabilities, [0.5, 0.5]);
        let ordered = distribution(ChoiceModel::OrderedLogit, 3, &row, &[2., 2., 0., 1.])?;
        assert_eq!(ordered.probabilities[0], 0.5);
        assert!(distribution(ChoiceModel::OrderedLogit, 3, &row, &[2., 2., 0.]).is_err());
        Ok(())
    }

    #[test]
    fn ordered_probability_evaluation_rejects_collapsed_or_reversed_cuts() {
        for model in [ChoiceModel::OrderedLogit, ChoiceModel::OrderedProbit] {
            assert!(distribution(model, 3, &[], &[1., 1.]).is_err());
            assert!(distribution(model, 3, &[], &[1., -1.]).is_err());
        }
    }
}
