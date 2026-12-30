//! Ordered grades conditional on surviving one quarter.
//!
//! Grade zero is best. Training uses the starting grade and named inputs in
//! their original economic units. Prediction preserves that order, composes
//! the survivor transitions with external default hazards, and appends an
//! absorbing default state. Calendar cutoffs and horizon steps are distinct.

use crate::{
    ExitCause, PredictSurvivalFit, RiskPopulation, check_names, check_workspace,
    checks::map_core_numeric,
    optimize::{MAX_PARAMETERS, minimize_checked},
    scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::{norm_cdf_unchecked, norm_pdf_unchecked, standard_normal_inv_cdf},
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A borrower and its outcome one quarter after the forecast origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrationRow {
    /// Nonblank borrower key, shared across facilities.
    pub issuer: String,
    /// Integer quarter ordinal at which the inputs were frozen.
    pub origin: i32,
    /// Performing grade index at the origin, starting with zero for the best grade.
    pub start: usize,
    /// Finite exposures in column order known at the origin.
    pub x: Vec<f64>,
    /// Next grade index, number of performing grades for default, null for incomplete follow-up.
    pub end: Option<usize>,
    /// Release quarter, at least `origin + 1`. Supply it exactly when the
    /// next grade or a default was observed. Late releases stay pending.
    pub available: Option<i32>,
}

/// An ordered-probit sample of quarterly obligor transitions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrationSpec {
    /// Two to 32 distinct performing grades, best to worst. Reserve `default` for the absorbing state.
    pub grades: Vec<String>,
    /// Additional predictor names in order. Starting grade enters automatically.
    pub names: Vec<String>,
    /// Inclusive information cutoff as an integer quarter ordinal.
    pub as_of: i32,
    /// Nonnegative coefficient on half the squared standardized slopes, on summed loss.
    #[serde(default)]
    pub ridge: f64,
    /// One row per borrower and origin, with no duplicated facilities.
    pub rows: Vec<MigrationRow>,
}

/// Ordered-probit estimate for survivors at the next quarterly close.
///
/// Use this equation for changes among surviving performing grades.
/// The likelihood excludes defaults. Supply a separate conditional
/// default path to [`crate::predict_migration()`] for unconditional grade
/// probabilities including default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrationFit {
    /// Performing grade names, from best to worst.
    pub grades: Vec<String>,
    /// Additional predictor names, in fitted order.
    pub names: Vec<String>,
    /// Last quarter whose released outcomes could enter the fit.
    pub as_of: i32,
    /// Starting-grade slope followed by the additional slopes in original units.
    pub coefficients: Vec<f64>,
    /// Increasing thresholds for a unit-variance latent score with no constant.
    pub cutpoints: Vec<f64>,
    /// Zero-based input rows of mature surviving borrowers used in estimation.
    pub training_rows: Vec<usize>,
    /// Number of observed defaults excluded from the survivor likelihood.
    pub defaults: usize,
    /// Rows with incomplete or unpublished follow-up at the cutoff.
    pub unavailable: usize,
    /// Ridge multiplier applied to half the squared standardized slope norm on summed loss.
    pub ridge: f64,
    /// Summed probit log likelihood excluding regularization.
    pub log_likelihood: f64,
    /// Number of accepted quasi-Newton updates before the fit converged.
    pub iterations: usize,
}

pub(super) fn check_scale(grades: &[String]) -> Result<()> {
    check_names(grades, false)?;
    if !(2..=32).contains(&grades.len())
        || grades
            .iter()
            .any(|g| g.trim().eq_ignore_ascii_case("default"))
    {
        return Err(Error::Validation(
            "specify 2 to 32 ordered performing grades excluding default".into(),
        ));
    }
    Ok(())
}

// A borrower has one state per economic quarter, regardless of input order.
// An endpoint enters this chronology only once its grade has been published.
pub(super) fn check_history<'a>(
    rows: impl Iterator<Item = (&'a str, i32, usize, Option<usize>, Option<i32>)>,
    grades: usize,
    horizon: u32,
    as_of: i32,
) -> Result<()> {
    let mut states = BTreeMap::new();
    for (issuer, origin, start, end, available) in rows {
        let endpoint = origin
            .checked_add_unsigned(horizon)
            .ok_or_else(|| Error::Validation("migration endpoint quarter overflows".into()))?;
        if issuer.trim().is_empty()
            || start >= grades
            || end.is_some() != available.is_some()
            || available.is_some_and(|q| q < endpoint)
        {
            return Err(Error::Validation(
                "invalid borrower, grade or outcome release quarter".into(),
            ));
        }
        if let Some((decision, prior)) = states.insert((issuer, origin), (true, start))
            && (decision || prior != start)
        {
            return Err(Error::Validation(
                "duplicate decision or inconsistent borrower grade at origin".into(),
            ));
        }
        if let (Some(grade), Some(release)) = (end, available)
            && release <= as_of
            && (grade > grades
                || states.entry((issuer, endpoint)).or_insert((false, grade)).1 != grade)
        {
            return Err(Error::Validation(
                "invalid or inconsistent borrower grade at endpoint".into(),
            ));
        }
    }
    let mut defaulted = None;
    for ((issuer, quarter), (_, grade)) in states {
        if quarter <= as_of {
            if grade == grades {
                defaulted = Some(issuer);
            } else if defaulted == Some(issuer) {
                return Err(Error::Validation(
                    "performing borrower history continues after default".into(),
                ));
            }
        }
    }
    Ok(())
}

// Reflect right-tail endpoints before differencing to avoid subtracting
// two CDF values both rounded to one.
fn interval(cuts: &[f64], grade: usize, eta: f64) -> (f64, f64, f64) {
    let lo = if grade == 0 {
        f64::NEG_INFINITY
    } else {
        cuts[grade - 1] - eta
    };
    let hi = if grade == cuts.len() {
        f64::INFINITY
    } else {
        cuts[grade] - eta
    };
    let probability = if lo > 0.0 {
        norm_cdf_unchecked(-lo) - norm_cdf_unchecked(-hi)
    } else {
        norm_cdf_unchecked(hi) - norm_cdf_unchecked(lo)
    };
    (lo, hi, probability)
}

fn cutpoints(params: &[f64]) -> Vec<f64> {
    let mut cuts = Vec::with_capacity(params.len());
    let mut previous = params[0];
    cuts.push(previous);
    for delta in &params[1..] {
        previous += elementary::exp(*delta);
        cuts.push(previous);
    }
    cuts
}

fn index(row: &[f64], slopes: &[f64]) -> Result<f64> {
    scaled_dot(row, slopes)
        .map_err(|err| map_core_numeric("Migration linear index sum overflowed", err))
}

// Stack the two signed boundary scores for each interior category. A
// strictly positive vector annihilating all score columns rules out an
// improving separating direction. The fitted score balance supplies a
// candidate, projected as in the binary logit overlap check.
fn require_overlap(x: &[f64], y: &[usize], beta: &[f64], cuts: &[f64]) -> Result<()> {
    let width = beta.len() + cuts.len();
    let mut scores = Vec::with_capacity(y.len() * width * 2);
    for (row, &grade) in x.chunks_exact(beta.len()).zip(y) {
        let (lo, hi, p) = interval(cuts, grade, index(row, beta)?);
        for (boundary, weight) in [
            (grade.checked_sub(1), -norm_pdf_unchecked(lo) / p),
            (
                (grade < cuts.len()).then_some(grade),
                norm_pdf_unchecked(hi) / p,
            ),
        ] {
            if let Some(j) = boundary {
                scores.extend(row.iter().map(|v| -weight * v));
                let offset = scores.len();
                scores.resize(offset + cuts.len(), 0.0);
                scores[offset + j] = weight;
            }
        }
    }
    crate::regression::require_score_overlap(
        &scores,
        width,
        "grade separation or unresolved outcome overlap, consider explicit ridge",
    )
}

/// Estimate a quarterly ordered probit for surviving borrower grades.
///
/// A positive slope moves probability toward worse grades. The starting
/// grade enters as an equally spaced zero-based ordinal. Slopes use training
/// population standard deviations for optimization and ridge shrinkage.
///
/// # Arguments
///
/// * `spec` - Order two to 32 performing grades from best to worst in
///   [`crate::MigrationSpec`]. For each borrower and origin give a zero-based
///   starting grade and finite exposures known then, in predictor order without a
///   constant or starting-grade column. Encode next-quarter default as the number of
///   performing grades. Only surviving outcomes released by the inclusive `as_of`
///   cutoff enter estimation. Set nonnegative ridge shrinkage on standardized slopes,
///   zero for an unpenalized fit.
///
/// # Returns
///
/// The survivor equation in original predictor units, increasing latent
/// cutpoints, input row indices used for estimation and separate counts
/// of defaults and unavailable outcomes. The estimated starting-grade
/// effect uses the order supplied in `spec.grades`.
///
/// # Errors
///
/// Rejects invalid dates, duplicate decisions, conflicting borrower states, missing
/// surviving categories, unidentifiable ordinary estimates, constant inputs,
/// more than 32 parameters or an unresolved numerical fit.
///
/// # References
///
/// Nickell, Perraudin and Varotto (2001), [Stability of ratings
/// transitions](https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf)
/// provides background on ordered rating transitions. Here the ordered
/// equation is conditional on survival and default enters separately.
pub fn migration(spec: &MigrationSpec) -> Result<MigrationFit> {
    check_scale(&spec.grades)?;
    check_names(&spec.names, true)?;
    let k = spec.grades.len();
    let p = spec.names.len() + 1;
    if p + k - 1 > MAX_PARAMETERS || !spec.ridge.is_finite() || spec.ridge < 0.0 {
        return Err(Error::Validation(format!(
            "migration needs at most {MAX_PARAMETERS} parameters and finite nonnegative ridge"
        )));
    }
    check_workspace(spec.rows.len().saturating_mul(16 * (k + p)))?;
    check_history(
        spec.rows
            .iter()
            .map(|r| (r.issuer.as_str(), r.origin, r.start, r.end, r.available)),
        k,
        1,
        spec.as_of,
    )?;
    let mut training_rows = Vec::new();
    let mut defaults = 0;
    let mut counts = vec![0usize; k];
    let mut y = Vec::new();
    for (i, row) in spec.rows.iter().enumerate() {
        if row.x.len() != p - 1 || row.x.iter().any(|x| !x.is_finite()) {
            return Err(Error::Validation(
                "expected complete migration predictor rows".into(),
            ));
        }
        if let (Some(grade), Some(quarter)) = (row.end, row.available)
            && quarter <= spec.as_of
        {
            if grade == k {
                defaults += 1;
            } else {
                counts[grade] += 1;
                training_rows.push(i);
                y.push(grade);
            }
        }
    }
    let n = y.len();
    if counts.contains(&0) || (spec.ridge == 0.0 && n < p + k) {
        return Err(Error::Validation(
            "insufficient surviving borrowers or unrepresented end grade".into(),
        ));
    }
    let mut x = vec![0.; n * p];
    let mut scales = Vec::with_capacity(p);
    for j in 0..p {
        let raw: Vec<_> = training_rows
            .iter()
            .map(|&i| {
                let row = &spec.rows[i];
                if j == 0 {
                    row.start as f64
                } else {
                    row.x[j - 1]
                }
            })
            .collect();
        let col = Standardized::new(&raw)?;
        scales.push((col.location, col.scale));
        for (r, v) in col.values.into_iter().enumerate() {
            x[r * p + j] = v;
        }
    }
    let mut start = vec![0.; p];
    let mut total = 0;
    let mut previous = None;
    for count in &counts[..k - 1] {
        total += count;
        let z = standard_normal_inv_cdf(total as f64 / n as f64)?;
        start.push(if let Some(last) = previous {
            elementary::log(z - last)
        } else {
            z
        });
        previous = Some(z);
    }
    let log_likelihood = |slopes: &[f64], cuts: &[f64]| -> Result<f64> {
        let map_sum = |err| map_core_numeric("Migration log-likelihood sum overflowed", err);
        let mut sum = NeumaierAccumulator::new();
        for (row, &grade) in x.chunks_exact(p).zip(&y) {
            let eta = index(row, slopes)?;
            let probability = interval(cuts, grade, eta).2;
            if probability <= 0. || !probability.is_finite() {
                // Reject trial cutpoints that collapse a grade's probability.
                return Ok(f64::NEG_INFINITY);
            }
            sum.add(elementary::log(probability)).map_err(map_sum)?;
        }
        sum.get_total().map_err(map_sum)
    };
    let optimum = minimize_checked(&start, |params| {
        let (slopes, gaps) = params.split_at(p);
        let penalty = if spec.ridge == 0.0 {
            0.0
        } else {
            0.5 * spec.ridge * scaled_dot(slopes, slopes)?
        };
        Ok(penalty - log_likelihood(slopes, &cutpoints(gaps))?)
    })?;
    let (beta, gaps) = optimum.point.split_at(p);
    let cuts = cutpoints(gaps);
    if spec.ridge == 0.0 {
        require_overlap(&x, &y, beta, &cuts)?;
    }
    let likelihood = log_likelihood(beta, &cuts)?;
    let coefficients: Vec<_> = beta
        .iter()
        .zip(&scales)
        .map(|(b, (_, sd))| b / sd)
        .collect();
    let means: Vec<_> = scales.iter().map(|&(mean, _)| mean).collect();
    let offset = scaled_dot(&coefficients, &means)?;
    let fit = MigrationFit {
        grades: spec.grades.clone(),
        names: spec.names.clone(),
        as_of: spec.as_of,
        coefficients,
        cutpoints: cuts.iter().map(|c| c + offset).collect(),
        unavailable: spec.rows.len() - n - defaults,
        training_rows,
        defaults,
        ridge: spec.ridge,
        log_likelihood: likelihood,
        iterations: optimum.iterations,
    };
    fit.validate()?;
    // Converting to original units can erase a small gap between the
    // predictor and a threshold even when both numbers stay finite.
    for ((&i, &grade), row) in fit.training_rows.iter().zip(&y).zip(x.chunks_exact(p)) {
        let source = &spec.rows[i];
        let eta = fit.score(source.start, &source.x)?;
        let scaled = interval(&cuts, grade, index(row, beta)?).2;
        let reported = interval(&fit.cutpoints, grade, eta).2;
        if (scaled - reported).abs() > f64::EPSILON.sqrt() * scaled {
            return Err(Error::Validation(
                "original-unit migration scores lose precision, center the predictors".into(),
            ));
        }
    }
    Ok(fit)
}

impl MigrationFit {
    fn score(&self, grade: usize, row: &[f64]) -> Result<f64> {
        let features: Vec<_> = std::iter::once(grade as f64)
            .chain(row.iter().copied())
            .collect();
        index(&features, &self.coefficients)
    }

    fn validate(&self) -> Result<()> {
        check_scale(&self.grades)?;
        check_names(&self.names, true)?;
        if self.coefficients.len() != self.names.len() + 1
            || self.cutpoints.len() + 1 != self.grades.len()
            || !self.log_likelihood.is_finite()
            || !self.ridge.is_finite()
            || self.ridge < 0.
            || self
                .coefficients
                .iter()
                .chain(&self.cutpoints)
                .any(|v| !v.is_finite())
            || self.cutpoints.windows(2).any(|w| w[1] <= w[0])
        {
            return Err(Error::Validation(
                "invalid ordered-probit coefficients or thresholds".into(),
            ));
        }
        Ok(())
    }
}

/// Quarterly exposure and default paths for the same borrower population.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictMigrationSpec {
    /// Fitted survivor equation at the projection origin.
    pub fit: MigrationFit,
    /// Predictor names matching the training columns in order.
    pub names: Vec<String>,
    /// Nonblank scenario name shared with the default curve.
    pub scenario: String,
    /// Future exposures in training units, one row per consecutive quarter from step one.
    pub x: Vec<Vec<f64>>,
    /// Borrower-only conditional hazards with matching origin, scenario and horizon.
    pub default_risk: PredictSurvivalFit,
}

/// Transition probabilities from each starting grade over the requested path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictMigrationFit {
    /// Ordered grades including the absorbing default state last.
    pub grades: Vec<String>,
    /// Projection origin in calendar quarters, matching the training and hazard cutoffs.
    pub as_of: i32,
    /// Scenario used for all quarterly inputs.
    pub scenario: String,
    /// Cumulative matrices by increasing horizon, starting at one quarter.
    /// In each matrix rows index original grade and columns index current grade.
    pub transitions: Vec<Vec<Vec<f64>>>,
}

pub(super) fn probability_mass(p: &[f64]) -> bool {
    p.iter().all(|v| (0.0..=1.0).contains(v))
        && neumaier_sum(p.iter().copied()).is_ok_and(|sum| (sum - 1.0).abs() < 1e-10)
}

/// Project grade probabilities under a common path of borrower default hazards.
///
/// Each step conditions rating transitions on survival. The supplied hazard
/// applies to every performing grade, holding that borrower scenario fixed
/// even when counterfactual starting grades differ. Default is absorbing.
///
/// # Arguments
///
/// * `spec` - Use [`crate::PredictMigrationSpec`] to pair the fitted survivor
///   equation with a borrower-only default forecast at the same cutoff and under the
///   same named scenario. Supply one finite exposure row per consecutive future
///   quarter starting at step one, in fitted predictor order and units. Match the
///   length of the default path and supply conditional quarterly default
///   probabilities as fractions.
///
/// # Returns
///
/// Cumulative transition matrices at horizons one through the supplied
/// path length. Each row conditions on the grade at the original forecast
/// date. Columns give the current grade with default last. For a realized
/// endpoint, pass the corresponding row to [`crate::evaluate_migration()`].
///
/// # Errors
///
/// Rejects a facility curve, incompatible cutoff, scenario, horizon or
/// exposures, inconsistent hazard and survival probabilities or invalid fit.
///
/// # References
///
/// Nickell, Perraudin and Varotto (2001), [Stability of ratings
/// transitions](https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf)
/// provides background on ordered rating transitions. Here the ordered
/// equation is conditional on survival and default enters separately.
pub fn predict_migration(spec: &PredictMigrationSpec) -> Result<PredictMigrationFit> {
    let fit = &spec.fit;
    fit.validate()?;
    let risk = &spec.default_risk;
    if risk.population != RiskPopulation::Borrower
        || risk.causes != [ExitCause::Default]
        || risk.as_of != fit.as_of
        || spec.scenario.trim().is_empty()
        || risk.scenario != spec.scenario
        || risk.curve.len() != spec.x.len()
        || spec.x.is_empty()
        || spec.names != fit.names
    {
        return Err(Error::Validation(
            "borrower curve, origin, scenario, horizon and column order must agree".into(),
        ));
    }
    let k = fit.grades.len();
    let size = k + 1;
    check_workspace(spec.x.len().saturating_mul(size * (size + 4)))?;
    let mut transitions = Vec::with_capacity(spec.x.len());
    let mut matrix = nalgebra::DMatrix::<f64>::identity(size, size);
    let mut survival = 1.0;
    for (i, (point, row)) in risk.curve.iter().zip(&spec.x).enumerate() {
        if point.quarter as usize != i + 1
            || point.hazards.len() != 1
            || !(0.0..=1.0).contains(&point.hazards[0])
            || point.incidence.len() != 1
            || !probability_mass(&[point.survival, point.incidence[0]])
            || row.len() != fit.names.len()
            || row.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Validation(
                "invalid quarterly default curve or exposures".into(),
            ));
        }
        let hazard = point.hazards[0];
        survival *= 1. - hazard;
        if (survival - point.survival).abs() > 1e-10 {
            return Err(Error::Validation(
                "default hazard and survival disagree".into(),
            ));
        }
        let mut step = nalgebra::DMatrix::<f64>::zeros(size, size);
        for start in 0..k {
            let eta = fit.score(start, row)?;
            for end in 0..k {
                step[(start, end)] = (1. - hazard) * interval(&fit.cutpoints, end, eta).2;
            }
            step[(start, k)] = hazard;
        }
        step[(k, k)] = 1.;
        matrix = &matrix * step;
        let mut result = Vec::with_capacity(size);
        for r in matrix.row_iter() {
            let mut probabilities: Vec<_> = r.iter().copied().collect();
            // Matrix products can exceed one by a few rounding units.
            for v in &mut probabilities {
                if *v > 1. && *v < 1. + 1e-12 {
                    *v = 1.;
                }
            }
            if !probability_mass(&probabilities) {
                return Err(Error::Computation(
                    "migration probability mass was lost".into(),
                ));
            }
            result.push(probabilities);
        }
        transitions.push(result);
    }
    let mut grades = fit.grades.clone();
    grades.push("default".into());
    Ok(PredictMigrationFit {
        grades,
        as_of: fit.as_of,
        scenario: spec.scenario.clone(),
        transitions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_compensates_catastrophic_cancellation() -> Result<()> {
        let value = index(&[1.0e16, 1.0, -1.0e16], &[1.0, 1.0, 1.0])?;
        assert_eq!(value, 1.0);
        // Opposite products larger than binary64 cancel to leave the middle term.
        assert_eq!(index(&[f64::MAX, 1., f64::MAX], &[2., 3., -2.])?, 3.);
        assert!(matches!(
            index(&[1., 2.], &[1.]),
            Err(Error::Input(
                finstack_quant_core::InputError::DimensionMismatch
            ))
        ));
        Ok(())
    }
}
