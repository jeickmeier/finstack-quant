//! Fit multinomial logit relative to staying exposed. One exit uses the
//! existing binary logit, including its separation and convergence checks.

use super::{
    CompetingRisksFit, CompetingRisksSpec, ExitCause, Exposure, PredictSurvivalFit,
    PredictSurvivalSpec, append, check_causes, invalid,
};
use crate::{LogitSpec, check_names, check_workspace, logit, optimize, scale::Standardized};
use finstack_quant_core::{
    Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};

fn labels(names: &[String], duration: bool, ridge: f64) -> Result<Vec<String>> {
    if !ridge.is_finite() || ridge < 0. {
        return Err(invalid("ridge must be finite and nonnegative"));
    }
    let mut labels = names.to_vec();
    if duration {
        labels.push("log_age".into());
    }
    check_names(&labels, true)?;
    Ok(labels)
}

// Baseline stay score is zero, then one logit per exit. Subtract the
// maximum before exponentiation so saturated scores remain representable.
fn probabilities(scores: &mut [f64], outcome: usize) -> f64 {
    let max = scores.iter().copied().fold(0., f64::max);
    let observed = scores[outcome] - max;
    let mut z = 0.;
    for score in &mut *scores {
        *score = libm::exp(*score - max);
        z += *score;
    }
    for p in scores {
        *p /= z;
    }
    observed - libm::log(z)
}

fn features(x: &[f64], age: u32, duration: bool) -> impl Iterator<Item = f64> + '_ {
    std::iter::once(1.)
        .chain(x.iter().copied())
        .chain(duration.then(|| libm::log(f64::from(age))))
}

struct Multinomial<'a> {
    rows: &'a [Exposure<'a>],
    design: Vec<f64>,
    scales: Vec<f64>,
    centers: Vec<f64>,
    causes: usize,
}

impl Multinomial<'_> {
    // Fit in centered coordinates. The original units of a penalized slope
    // are essential because the likelihood is summed and ridge is not standardized.
    fn standardize(&mut self) -> Result<()> {
        let width = self.scales.len();
        for j in 1..width {
            let raw = self.design[j..]
                .iter()
                .step_by(width)
                .copied()
                .collect::<Vec<_>>();
            if raw.iter().all(|v| *v == raw[0]) {
                self.centers[j] = raw[0];
                for x in self.design[j..].iter_mut().step_by(width) {
                    *x = 0.;
                }
            } else {
                let column = Standardized::new(&raw)?;
                self.centers[j] = column.location;
                self.scales[j] = column.scale;
                for (x, v) in self.design[j..]
                    .iter_mut()
                    .step_by(width)
                    .zip(column.values)
                {
                    *x = v;
                }
            }
        }
        Ok(())
    }

    // Binary logit already scales its QR columns (including penalty rows).
    // Pass centered raw predictors to preserve its single raw ridge parameter.
    fn binary(&self, names: Vec<String>, ridge: f64) -> Result<(Vec<f64>, usize)> {
        let x = self
            .design
            .chunks_exact(self.scales.len())
            .flat_map(|row| row[1..].iter().zip(&self.scales[1..]).map(|(z, s)| z * s))
            .collect::<Vec<_>>();
        let y = self
            .rows
            .iter()
            .map(|r| r.outcome as f64)
            .collect::<Vec<_>>();
        let fit = logit(
            &x,
            &y,
            &LogitSpec {
                names,
                intercept: true,
                ridge,
            },
        )?;
        let scaled = fit
            .coefficients
            .iter()
            .zip(&self.scales)
            .map(|(b, s)| b * s)
            .collect();
        Ok((scaled, fit.iterations))
    }

    // Verify the public model on raw rows. Center each raw score against
    // the intercept score so that a large shift cannot hide a bad slope.
    fn original_units(
        &self,
        beta: &[f64],
        duration: bool,
        ridge: f64,
    ) -> Result<(Vec<Vec<f64>>, f64)> {
        let k = self.scales.len();
        let mut coefficients = Vec::with_capacity(self.causes);
        for b in beta.chunks_exact(k) {
            let mut raw = b
                .iter()
                .zip(&self.scales)
                .map(|(b, s)| b / s)
                .collect::<Vec<_>>();
            raw[0] = neumaier_sum(
                std::iter::once(raw[0]).chain(raw.iter().zip(&self.centers).map(|(b, c)| -b * c)),
            )?;
            coefficients.push(raw);
        }
        let mut score = vec![0.; beta.len()];
        let mut likelihood = 0.;
        let mut expected = [0.; 5];
        let mut reported = [0.; 5];
        for (row, z) in self.rows.iter().zip(self.design.chunks_exact(k)) {
            expected[0] = 0.;
            reported[0] = 0.;
            for (j, (b, raw)) in beta.chunks_exact(k).zip(&coefficients).enumerate() {
                expected[j + 1] = z.iter().zip(b).map(|(z, b)| z * b).sum();
                reported[j + 1] = neumaier_sum(
                    features(row.x, row.age, duration)
                        .zip(raw)
                        .map(|(x, b)| x * b),
                )?;
            }
            probabilities(&mut expected[..=self.causes], row.outcome);
            likelihood += probabilities(&mut reported[..=self.causes], row.outcome);
            if expected[..=self.causes]
                .iter()
                .zip(&reported)
                .any(|(a, b)| (a - b).abs() > 1e-8)
            {
                return Err(invalid(
                    "hazard probabilities lose precision in original units, center the predictors",
                ));
            }
            for (j, grad) in score.chunks_exact_mut(k).enumerate() {
                let error = reported[j + 1] - f64::from(row.outcome == j + 1);
                for (g, (x, c)) in grad
                    .iter_mut()
                    .zip(features(row.x, row.age, duration).zip(&self.centers))
                {
                    *g += error * (x - c);
                }
            }
        }
        for (gradient, raw) in score.chunks_exact(k).zip(&coefficients) {
            for (j, &g) in gradient.iter().enumerate() {
                let residual = g + if j == 0 { 0. } else { ridge * raw[j] };
                // The optimizer allows a normalized gradient of 5e-7 and
                // initial per-row loss up to log(5) for this model.
                let relative = residual / self.scales[j] / self.rows.len() as f64;
                if !relative.is_finite() || relative.abs() > 1e-6 {
                    return Err(invalid(
                        "raw hazard score does not identify a stationary fit",
                    ));
                }
            }
        }
        if !likelihood.is_finite() {
            return Err(invalid("unrepresentable hazard likelihood"));
        }
        Ok((coefficients, likelihood))
    }

    fn likelihood(&self, beta: &[f64], ridge: f64, mut margins: Option<&mut [f64]>) -> f64 {
        let mut scores = [0.; 5];
        let scores = &mut scores[..=self.causes];
        let mut value = 0.;
        let width = self.scales.len();
        for (i, (row, x)) in self
            .rows
            .iter()
            .zip(self.design.chunks_exact(width))
            .enumerate()
        {
            scores[0] = 0.;
            for (s, b) in scores[1..].iter_mut().zip(beta.chunks_exact(width)) {
                *s = x.iter().zip(b).map(|(x, b)| x * b).sum();
            }
            value -= probabilities(scores, row.outcome);
            if let Some(matrix) = margins.as_deref_mut() {
                let mut pos = i * self.causes * beta.len();
                for (j, p) in scores.iter().enumerate() {
                    if j == row.outcome {
                        continue;
                    }
                    for (class, sign) in [(row.outcome, 1.), (j, -1.)] {
                        if class != 0 {
                            let begin = pos + (class - 1) * width;
                            for (dest, v) in matrix[begin..begin + width].iter_mut().zip(x) {
                                *dest = sign * p * v;
                            }
                        }
                    }
                    pos += beta.len();
                }
            }
        }
        if ridge > 0. {
            for b in beta.chunks_exact(width) {
                for (slope, scale) in b[1..].iter().zip(&self.scales[1..]) {
                    value += 0.5 * (ridge.sqrt() * (slope / scale)).powi(2);
                }
            }
        }
        value
    }

    // Each row is a positive-weighted contrast between the observed and
    // another class. As in binary logit, strictly positive residuals in the
    // score nullspace rule out nontrivial nonnegative margin directions.
    fn check_overlap(&self, beta: &[f64]) -> Result<()> {
        let n = self.rows.len() * self.causes;
        let mut margins = vec![0.; n * beta.len()];
        self.likelihood(beta, 0., Some(&mut margins));
        let projected = LeastSquares::fit(&margins, beta.len(), &vec![1.; n], false, None)?;
        if projected.residuals().iter().any(|r| *r <= 0.5) {
            return Err(invalid(
                "multinomial outcome overlap unresolved, check for separation",
            ));
        }
        Ok(())
    }
}

// Scheduled payoff belongs to the baseline category of no intervening
// exits in the terminal quarter. The baseline survives in earlier quarters.
fn maturity(causes: &[ExitCause], age: Option<u32>) -> Result<Option<usize>> {
    let Some(age) = age else { return Ok(None) };
    let index = causes.iter().position(|c| *c == ExitCause::Maturity);
    if index.is_none() || age == 0 || causes.len() == 1 {
        return Err(invalid(
            "fixed terms require positive age, maturity and another exit cause",
        ));
    }
    Ok(index)
}

pub(super) fn fit(
    spec: &CompetingRisksSpec,
    mut rows: Vec<Exposure<'_>>,
) -> Result<CompetingRisksFit> {
    let names = labels(&spec.names, spec.duration, spec.ridge)?;
    let k = names.len() + 1;
    let scheduled = maturity(&spec.sample.causes, spec.maturity_age)?;
    let m = spec.sample.causes.len() - usize::from(scheduled.is_some());
    let mut paid = 0;
    check_workspace(rows.len().saturating_mul(k).saturating_mul(12 * m * m + 12))?;
    let mut counts = vec![0usize; m + 1];
    let mut design = Vec::with_capacity(rows.len() * k);
    for row in &mut rows {
        if row.x.len() != spec.names.len() {
            return Err(invalid("one predictor per name and quarter required"));
        }
        if let (Some(index), Some(term)) = (scheduled, spec.maturity_age) {
            let payoff = row.outcome == index + 1;
            if row.age > term
                || (row.age == term && row.outcome == 0)
                || (payoff && row.age != term)
            {
                return Err(invalid("history conflicts with contractual maturity age"));
            }
            if payoff {
                paid += 1;
                row.outcome = 0;
            } else if row.outcome > index + 1 {
                row.outcome -= 1;
            }
        }
        counts[row.outcome] += 1;
        design.extend(features(row.x, row.age, spec.duration));
    }
    if counts.contains(&0) {
        return Err(invalid(
            "training requires continued exposure and each declared exit",
        ));
    }
    if m > 1 && (m * k > 32 || (spec.ridge == 0. && rows.len() <= k)) {
        return Err(invalid(
            "multinomial model needs at most 32 coefficients and sufficient training intervals",
        ));
    }
    let mut model = Multinomial {
        rows: &rows,
        design,
        scales: vec![1.; k],
        centers: vec![0.; k],
        causes: m,
    };
    model.standardize()?;
    let (beta, iterations) = if m == 1 {
        model.binary(names, spec.ridge)?
    } else {
        let mut start = vec![0.; m * k];
        for (b, count) in start.chunks_exact_mut(k).zip(&counts[1..]) {
            b[0] = libm::log(*count as f64 / counts[0] as f64);
        }
        let opt = optimize::minimize(&start, |b| model.likelihood(b, spec.ridge, None))?;
        if spec.ridge == 0. {
            model.check_overlap(&opt.point)?;
        }
        (opt.point, opt.iterations)
    };
    let (coefficients, log_likelihood) = model.original_units(&beta, spec.duration, spec.ridge)?;
    if let Some(index) = scheduled {
        counts[0] -= paid;
        counts.insert(index + 1, paid);
    }
    Ok(CompetingRisksFit {
        maturity_age: spec.maturity_age,
        population: spec.sample.population,
        causes: spec.sample.causes.clone(),
        as_of: spec.sample.as_of,
        names: spec.names.clone(),
        duration: spec.duration,
        ridge: spec.ridge,
        coefficients,
        counts,
        log_likelihood,
        iterations,
    })
}

pub(super) fn project(spec: &PredictSurvivalSpec) -> Result<PredictSurvivalFit> {
    let fit = &spec.fit;
    check_causes(fit.population, &fit.causes)?;
    let k = labels(&fit.names, fit.duration, fit.ridge)?.len() + 1;
    let scheduled = maturity(&fit.causes, fit.maturity_age)?;
    let m = fit.causes.len() - usize::from(scheduled.is_some());
    let mut counts = fit.counts.clone();
    if counts.len() != fit.causes.len() + 1 {
        return Err(invalid("inconsistent outcome counts"));
    }
    if let Some(index) = scheduled {
        let paid = counts.remove(index + 1);
        counts[0] = counts[0].saturating_add(paid);
    }
    if spec.scenario.trim().is_empty()
        || spec.entry == 0
        || fit.maturity_age.is_some_and(|term| spec.entry > term)
        || spec.x.is_empty()
        || spec.x.len() > (u32::MAX - spec.entry) as usize + 1
        || spec.names != fit.names
        || fit.coefficients.len() != m
        || fit
            .coefficients
            .iter()
            .any(|b| b.len() != k || b.iter().any(|v| !v.is_finite()))
        || counts.contains(&0)
        || !fit.log_likelihood.is_finite()
        || fit.log_likelihood > 0.
    {
        return Err(invalid(
            "inconsistent fitted model, scenario, horizon or predictor order",
        ));
    }
    check_workspace(spec.x.len().saturating_mul(24))?;
    let mut curve = Vec::with_capacity(spec.x.len());
    for (i, x) in spec.x.iter().enumerate() {
        if x.len() != fit.names.len() || x.iter().any(|v| !v.is_finite()) {
            return Err(invalid(
                "one finite value per named predictor per quarter required",
            ));
        }
        let age = spec.entry + i as u32;
        if fit.maturity_age.is_some_and(|term| age > term) {
            append(&mut curve, i as u32 + 1, vec![0.; fit.causes.len()], 0.);
            continue;
        }
        let mut scores = vec![0.; m + 1];
        for (score, b) in scores[1..].iter_mut().zip(&fit.coefficients) {
            *score = neumaier_sum(features(x, age, fit.duration).zip(b).map(|(v, b)| v * b))?;
        }
        probabilities(&mut scores, 0);
        if let Some(index) = scheduled {
            let payoff = if Some(age) == fit.maturity_age {
                std::mem::take(&mut scores[0])
            } else {
                0.
            };
            scores.insert(index + 1, payoff);
        }
        append(&mut curve, i as u32 + 1, scores[1..].to_vec(), scores[0]);
    }
    Ok(PredictSurvivalFit {
        population: fit.population,
        causes: fit.causes.clone(),
        as_of: fit.as_of,
        scenario: spec.scenario.clone(),
        curve,
    })
}
