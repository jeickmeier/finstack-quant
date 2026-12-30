//! Likelihoods that need the complete observation rule at estimation.
//!
//! Re-estimation keeps censoring and choice sets attached to the likelihood.
//! Only materialize sample arrays when they align with the response equations.

use super::{estimates::*, types::*};
use crate::{CensoredSpec, ChoiceSpec, CountSpec};
use finstack_quant_core::{
    Result,
    math::{elementary::log, summation::neumaier_sum},
};

fn coefficients(
    out: &mut ReportFit,
    response: &str,
    terms: Vec<String>,
    estimates: &[f64],
    covariance: &[Vec<f64>],
    observations: usize,
) -> Result<()> {
    out.equations = vec![response.into()];
    out.terms = terms;
    out.n_obs = observations;
    out.rows = (0..observations).collect();
    out.prediction_band = ReportBand::Unavailable;
    out.check_size(0)?;
    let critical = crate::normal_critical(out.coefficient_level()?)?;
    out.critical = Some(critical);
    for (j, term) in out.terms.iter().enumerate() {
        let variance = covariance[j][j];
        // A singular sandwich can arise even if the information is invertible.
        let se = if variance == 0. {
            out.warnings.push(format!(
                "Zero estimated variance for {term}. Inference suppressed."
            ));
            None
        } else {
            Some(variance.sqrt())
        };
        out.coefficients
            .push(normal_row(response, term, estimates[j], se, critical)?);
    }
    if out.coefficients.iter().all(|row| row.lower.is_none()) {
        out.coefficient_band = ReportBand::Unavailable;
        out.critical = None;
    }
    Ok(())
}

fn sample(out: &mut ReportFit, x: &[Vec<f64>], y: &[f64], fitted: Vec<f64>) -> Result<()> {
    let k = out.terms.len();
    out.rank = Some(k);
    out.residual_df = Some(out.n_obs - k);
    out.design = Some(
        x.iter()
            .flat_map(|row| std::iter::once(1.).chain(row.iter().copied()))
            .collect(),
    );
    out.response = Some(y.to_vec());
    out.residuals = Some(
        y.iter()
            .zip(&fitted)
            .map(|(a, b)| finite(a - b))
            .collect::<Result<_>>()?,
    );
    out.fitted = Some(fitted);
    Ok(())
}

pub(super) fn count(
    out: &mut ReportFit,
    spec: &CountSpec,
    response: &str,
    robust: bool,
) -> Result<String> {
    let fit = crate::count_regression(spec)?;
    let covariance = if robust {
        &fit.robust_covariance
    } else {
        &fit.covariance
    };
    coefficients(
        out,
        response,
        fit.names,
        &fit.coefficients,
        covariance,
        spec.y.len(),
    )?;
    sample(out, &spec.x, &spec.y, fit.fitted)?;
    out.log_likelihood = Some(fit.log_likelihood);
    out.criteria(out.terms.len() + usize::from(fit.alpha.is_some()))?;
    Ok(format!(
        "{:?} count, HC0 {}, dispersion {:?}, offsets {}, exposures {}, {} steps",
        fit.model,
        robust,
        fit.alpha,
        spec.offset.is_some(),
        spec.exposure.is_some(),
        fit.iterations
    ))
}

pub(super) fn censored(out: &mut ReportFit, spec: &CensoredSpec, response: &str) -> Result<String> {
    let fit = crate::censored(spec)?;
    coefficients(
        out,
        response,
        fit.names,
        &fit.coefficients,
        &fit.covariance,
        spec.y.len(),
    )?;
    sample(out, &spec.x, &spec.y, fit.fitted)?;
    out.log_likelihood = Some(fit.log_likelihood);
    out.criteria(out.terms.len() + 1)?;
    Ok(format!(
        "{:?}, scale {}, limits {:?} and {:?}, {} left and {} right censored, {} steps",
        fit.model,
        fit.scale,
        spec.lower,
        spec.upper,
        fit.left_censored,
        fit.right_censored,
        fit.iterations
    ))
}

pub(super) fn choice(out: &mut ReportFit, spec: &ChoiceSpec, response: &str) -> Result<String> {
    let fit = crate::choice(spec)?;
    coefficients(
        out,
        response,
        fit.terms,
        &fit.coefficients,
        &fit.covariance,
        spec.y.len(),
    )?;
    out.log_likelihood = Some(fit.log_likelihood);
    out.criteria(out.terms.len())?;
    // The unrestricted vector of empirical category shares is the no-slope
    // fit for both cumulative links and the baseline-category logit.
    let shares = fit
        .confusion
        .iter()
        .map(|row| row.iter().sum::<usize>() as f64);
    out.null_log_likelihood = Some(neumaier_sum(shares.map(|n| n * log(n / out.n_obs as f64)))?);
    let y = spec.y.iter().map(|&i| i as f64).collect::<Vec<_>>();
    if fit.categories.len() == 2 {
        sample(
            out,
            &spec.x,
            &y,
            fit.probabilities.iter().map(|row| row[1]).collect(),
        )?;
    } else {
        out.response = Some(y);
        out.warnings.push("For multiple categories see choice for the probability matrix and generalized residuals. Category codes have no scalar fitted mean.".into());
    }
    Ok(format!(
        "{:?}, categories {:?}, event threshold {:?}, {} scoring steps",
        fit.model, fit.categories, spec.threshold, fit.iterations
    ))
}
