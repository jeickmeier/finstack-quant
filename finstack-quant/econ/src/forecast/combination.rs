//! Point combinations and finite empirical mixtures on a common decision history.

use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Rule frozen before the decision being forecast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CombinationMethod {
    /// Divide equally among all named models, even before any outcomes mature.
    Equal,
    /// Normalize inverse MSEs, splitting all weight between exact fits if any.
    InverseMse,
}

fn default_window() -> usize {
    8
}

/// Models combined on the same target, horizon, update slot and outcome convention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Combination {
    /// At least two distinct component names in the desired reporting order.
    pub models: Vec<String>,
    /// Rule for the point estimate and, when requested, the empirical mixture.
    pub method: CombinationMethod,
    /// Positive number of latest complete matched decisions. Defaults to eight.
    #[serde(default = "default_window")]
    pub window: usize,
    /// Combine full predictive samples by their probability masses. Defaults to false.
    #[serde(default)]
    pub distribution: bool,
}

/// Evidence available when the combination weights were frozen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CombinationFit {
    /// Component order shared by the weights and the historical losses.
    pub models: Vec<String>,
    /// Nonnegative weights summing to one, empty for an unavailable fit.
    pub weights: Vec<f64>,
    /// Mean squared errors in squared target units, empty without paired history.
    pub mse: Vec<f64>,
    /// Matched decision days since 1970-01-01 retained in ascending order.
    pub decisions: Vec<i32>,
    /// Incomplete, immature or older decision days excluded from the window.
    pub excluded: Vec<i32>,
    /// Explanation when the matched window is too short for the requested rule.
    pub reason: Option<String>,
}

// The runner selects the target, slot, horizon, scenario and release policy.
// Never retrieve an actual here from the final evaluation sample.
pub(crate) struct History {
    pub decision: i32,
    pub actual: Option<f64>,
    pub forecasts: Vec<Option<f64>>,
}

impl Combination {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.window == 0 || self.models.len() < 2 {
            return Err(Error::Validation(
                "Combination requires a positive window and at least two models".into(),
            ));
        }
        check_names(&self.models, false)
    }
}

fn mean_square(errors: &[f64]) -> Result<f64> {
    let scale = errors.iter().map(|e| e.abs()).fold(0.0, f64::max);
    if scale == 0.0 {
        return Ok(0.0);
    }
    let scaled = neumaier_sum(errors.iter().map(|e| (e / scale).powi(2)))?;
    let mse = (scaled / errors.len() as f64 * scale) * scale;
    if !mse.is_finite() || mse == 0.0 {
        return Err(Error::Internal(
            "Combination MSE cannot be represented".into(),
        ));
    }
    Ok(mse)
}

pub(crate) fn weights(spec: &Combination, history: &[History]) -> Result<CombinationFit> {
    spec.validate()?;
    let k = spec.models.len();
    check_workspace(
        history
            .len()
            .saturating_mul(k.saturating_mul(2).saturating_add(6))
            .saturating_add(k.saturating_mul(8)),
    )?;
    let mut ordered = history.iter().collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|r| r.decision);
    if ordered.windows(2).any(|w| w[0].decision == w[1].decision) {
        return Err(Error::Validation("Duplicate combination decision".into()));
    }
    let mut fit = CombinationFit {
        models: spec.models.clone(),
        weights: Vec::new(),
        mse: Vec::new(),
        decisions: Vec::new(),
        excluded: Vec::new(),
        reason: None,
    };
    let mut errors = vec![Vec::new(); k];
    for row in ordered.into_iter().rev() {
        if row.forecasts.len() != k
            || row.actual.is_some_and(|y| !y.is_finite())
            || row.forecasts.iter().flatten().any(|f| !f.is_finite())
        {
            return Err(Error::Validation("Invalid combination history".into()));
        }
        let Some(actual) = row.actual else {
            fit.excluded.push(row.decision);
            continue;
        };
        if row.forecasts.contains(&None) || fit.decisions.len() == spec.window {
            fit.excluded.push(row.decision);
            continue;
        }
        for (column, forecast) in errors.iter_mut().zip(row.forecasts.iter().flatten()) {
            let error = forecast - actual;
            if !error.is_finite() {
                return Err(Error::Internal("Combination residual overflow".into()));
            }
            column.push(error);
        }
        fit.decisions.push(row.decision);
    }
    fit.decisions.reverse();
    fit.excluded.reverse();
    if !fit.decisions.is_empty() {
        fit.mse = errors
            .iter()
            .map(|xs| mean_square(xs))
            .collect::<Result<_>>()?;
    }
    match spec.method {
        CombinationMethod::Equal => fit.weights = vec![1.0 / k as f64; k],
        CombinationMethod::InverseMse if fit.decisions.len() < spec.window => {
            fit.reason = Some(format!(
                "Inverse MSE needs {} matched decisions, found {}",
                spec.window,
                fit.decisions.len()
            ));
        }
        CombinationMethod::InverseMse => {
            // Scale by the smallest MSE to avoid overflowing a reciprocal.
            let minimum = fit.mse.iter().copied().fold(f64::INFINITY, f64::min);
            fit.weights = fit
                .mse
                .iter()
                .map(|&loss| if loss == 0.0 { 1.0 } else { minimum / loss })
                .collect();
            let sum = neumaier_sum(fit.weights.iter().copied())?;
            for w in &mut fit.weights {
                *w /= sum;
            }
        }
    }
    Ok(fit)
}

pub(crate) fn point(fit: &CombinationFit, forecasts: &[Option<f64>]) -> Result<f64> {
    if fit.weights.len() != forecasts.len()
        || fit.weights.is_empty()
        || forecasts.iter().any(|f| f.is_none_or(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "Combination requires fitted weights and a current prediction from every model".into(),
        ));
    }
    neumaier_sum(
        fit.weights
            .iter()
            .zip(forecasts.iter().flatten())
            .map(|(w, f)| w * f),
    )
}

// Each draw has mass w_model / n_model. Use the left inverse of the finite
// mixture CDF, so a percentile cannot fall inside an empty gap between models.
pub(crate) fn mixture(
    fit: &CombinationFit,
    draws: &[&[f64]],
    probabilities: &[f64],
) -> Result<(Vec<f64>, f64)> {
    if draws.len() != fit.weights.len()
        || draws.is_empty()
        || draws
            .iter()
            .any(|s| s.is_empty() || s.iter().any(|v| !v.is_finite()))
        || probabilities.is_empty()
        || probabilities.iter().any(|p| !(0.0 < *p && *p < 1.0))
        || probabilities.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(Error::Validation(
            "Mixture requires every model's finite draws and increasing probabilities in (0,1)"
                .into(),
        ));
    }
    let n = draws.iter().fold(0usize, |n, d| n.saturating_add(d.len()));
    check_workspace(n.saturating_mul(4).saturating_add(probabilities.len()))?;
    let mut atoms = Vec::with_capacity(n);
    let mut negative = NeumaierAccumulator::new();
    for (sample, &weight) in draws.iter().zip(&fit.weights) {
        if weight > 0.0 {
            let mass = weight / sample.len() as f64;
            for &value in *sample {
                atoms.push((value, mass));
                if value < 0.0 {
                    negative.add(mass)?;
                }
            }
        }
    }
    atoms.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let total = neumaier_sum(atoms.iter().map(|a| a.1))?;
    let mut cdf = NeumaierAccumulator::new();
    let mut quantiles = Vec::with_capacity(probabilities.len());
    for (value, mass) in atoms {
        cdf.add(mass)?;
        let p = cdf.get_total()? / total;
        while probabilities.get(quantiles.len()).is_some_and(|q| *q <= p) {
            quantiles.push(value);
        }
    }
    if quantiles.len() != probabilities.len() {
        return Err(Error::Internal(
            "Mixture CDF failed to reach the requested probability".into(),
        ));
    }
    Ok((quantiles, negative.get_total()? / total))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(method: CombinationMethod) -> Combination {
        Combination {
            models: vec!["management".into(), "challenger".into()],
            method,
            window: 8,
            distribution: false,
        }
    }

    fn row(decision: i32) -> History {
        History {
            decision,
            actual: Some(3.0),
            forecasts: vec![Some(4.0), Some(5.0)],
        }
    }

    #[test]
    fn latest_eight_common_matured_decisions() -> Result<()> {
        let mut rows = (1..=11).map(row).collect::<Vec<_>>();
        rows[0].actual = Some(0.0);
        rows[6].forecasts[0] = None;
        rows[9].actual = None;
        rows.reverse();
        let fit = weights(&spec(CombinationMethod::InverseMse), &rows)?;
        assert_eq!(fit.decisions, vec![2, 3, 4, 5, 6, 8, 9, 11]);
        assert_eq!(fit.excluded, vec![1, 7, 10]);
        assert_eq!(fit.mse, [1.0, 4.0]);
        assert_eq!(fit.weights, [0.8, 0.2]);
        assert!((point(&fit, &[Some(10.0), Some(6.0)])? - 9.2).abs() < 1e-12);
        assert!(point(&fit, &[None, Some(6.0)]).is_err());
        rows.push(row(11));
        assert!(weights(&spec(CombinationMethod::InverseMse), &rows).is_err());
        Ok(())
    }

    #[test]
    fn perfect_members_split_weight_and_short_history_is_visible() -> Result<()> {
        let mut model = spec(CombinationMethod::InverseMse);
        let mut rows = vec![row(1)];
        let short = weights(&model, &rows)?;
        assert!(short.reason.is_some() && short.weights.is_empty());
        model.window = 1;
        rows[0].forecasts[0] = rows[0].actual;
        assert_eq!(weights(&model, &rows)?.weights, [1.0, 0.0]);
        model.models.push("third".into());
        rows[0].forecasts.push(Some(3.0));
        assert_eq!(weights(&model, &rows)?.weights, [0.5, 0.0, 0.5]);
        assert!(mean_square(&[1e-250]).is_err());
        Ok(())
    }

    #[test]
    fn mixture_uses_draw_mass_not_component_endpoints_or_sample_sizes() -> Result<()> {
        let fit = weights(&spec(CombinationMethod::Equal), &[])?;
        assert_eq!(fit.weights, [0.5, 0.5]);
        let samples: &[&[f64]] = &[&[-2.0, -1.0], &[10.0, 11.0, 12.0, 13.0]];
        let (q, p) = mixture(&fit, samples, &[0.1, 0.5, 0.9])?;
        assert_eq!(q, [-2.0, -1.0, 13.0]);
        assert_eq!(p, 0.5);
        assert!(mixture(&fit, &[&[1.0], &[]], &[0.1]).is_err());
        assert!(mixture(&fit, samples, &[0.5, 0.1]).is_err());
        Ok(())
    }
}
