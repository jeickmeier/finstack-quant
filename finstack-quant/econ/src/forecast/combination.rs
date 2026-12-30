//! Point combinations and finite empirical mixtures on a common decision history.
//!
//! An adaptive rule requires the full matched window. Mixture quantiles use
//! the weighted empirical distributions, preserving dispersion across models.

use crate::{check_finite, check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum, scaled_dot_pairs},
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
    /// Fit nonnegative, sum-to-one Granger–Ramanathan least-squares weights without intercept.
    GrangerRamanathan,
}

fn default_window() -> usize {
    8
}

/// Models combined on the same target, horizon, update slot and outcome convention.
///
/// The caller aligns the decisions and limits outcomes to releases visible
/// when choosing weights. [`crate::combine_forecasts()`] selects the most
/// recent complete rows and reports the excluded decision days.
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

/// One historical forecast decision paired with its realized outcome and candidate forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CombinationHistory {
    /// Decision day in whole days since 1970-01-01.
    pub decision: i32,
    /// Realized outcome in target units, absent when immature or unreported.
    pub actual: Option<f64>,
    /// Candidate component forecasts in `combination.models` order, null where unavailable.
    pub forecasts: Vec<Option<f64>>,
}

/// Specification for fitting combination weights and evaluating optional point or mixture forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CombinationSpec {
    /// Component model names, weighting rule and matched window length.
    pub combination: Combination,
    /// Unsorted historical decisions with realized outcomes and model predictions.
    #[serde(default)]
    pub history: Vec<CombinationHistory>,
    /// Optional current forecasts in target units, in `combination.models`
    /// order. A point combination requires a finite value from every model.
    #[serde(default)]
    pub current: Option<Vec<Option<f64>>>,
    /// Optional nonempty finite samples in target units, one per model in
    /// `combination.models` order. Each model divides its weight equally among
    /// its own draws, so sample lengths may differ.
    #[serde(default)]
    pub draws: Option<Vec<Vec<f64>>>,
    /// Nonempty increasing probabilities strictly inside `(0, 1)` with no ties.
    /// Omit without `draws`. With draws the default is `[0.1, 0.5, 0.9]`.
    #[serde(default)]
    pub probabilities: Option<Vec<f64>>,
}

/// Fitted combination weights together with optional point and mixture forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CombinationResult {
    /// Weight estimation evidence, MSEs and matched history window.
    pub fit: CombinationFit,
    /// Combined point forecast in target units when `current` and fitted weights exist.
    pub point: Option<f64>,
    /// Evaluated probability levels in `(0, 1)`, empty without a mixture calculation.
    pub probabilities: Vec<f64>,
    /// Empirical mixture quantiles aligned with `probabilities`, when `draws` and weights exist.
    pub quantiles: Option<Vec<f64>>,
    /// Weighted mixture probability strictly below zero when `draws` and weights exist.
    pub negative_frequency: Option<f64>,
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
    finstack_quant_core::math::summation::scaled_mean_square(errors).map_err(|err| {
        crate::checks::map_core_numeric("Combination MSE cannot be represented", err)
    })
}

/// Estimate forecast combination weights and optionally aggregate point or draw predictions.
///
/// # Arguments
///
/// * `spec` - [`crate::CombinationSpec`] names at least two models for one target and
///   forecast horizon. Align every historical row, current vector and draw list to that
///   order and use a common target unit. Only complete decisions with known outcomes
///   enter the weighting window. For a point forecast supply all current levels. For a
///   mixture supply a nonempty finite sample per model and optionally increasing
///   probabilities in `(0, 1)`, defaulting to `[0.1, 0.5, 0.9]`.
///
/// # Returns
///
/// Weights and historical losses in model order plus the requested point or
/// mixture summaries. Equal weights need no history. Other rules return an
/// empty weight vector and a reason if fewer than `window` complete decisions
/// are available. In that case point and mixture results remain absent.
///
/// # Errors
///
/// Rejects invalid model settings, duplicate or nonfinite history entries, probabilities
/// passed without draws, incomplete current forecasts or draw vectors, or arithmetic overflow.
///
/// # References
///
/// Granger and Ramanathan (1984), [Improved methods of combining forecasts](https://doi.org/10.1002/for.3980030207),
/// motivate regression combinations. This variant omits the intercept and
/// constrains the weights to be nonnegative and sum to one.
///
/// # Examples
///
/// Keep the configured window when the only outcome is still pending.
///
/// ```
/// use finstack_quant_econ::{combine_forecasts, Combination, CombinationHistory,
///     CombinationMethod, CombinationSpec};
///
/// let result = combine_forecasts(&CombinationSpec {
///     combination: Combination {
///         models: vec!["bridge".into(), "factor".into()],
///         method: CombinationMethod::InverseMse, window: 2,
///     },
///     history: vec![CombinationHistory {
///         decision: 20291, actual: None, forecasts: vec![Some(0.01), Some(0.02)],
///     }],
///     current: Some(vec![Some(0.02), Some(0.03)]), draws: None, probabilities: None,
/// })?;
/// assert_eq!(result.fit.excluded, [20291]);
/// assert!(result.fit.reason.is_some());
/// assert!(result.point.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn combine_forecasts(spec: &CombinationSpec) -> Result<CombinationResult> {
    if spec.probabilities.is_some() && spec.draws.is_none() {
        return Err(Error::Validation(
            "Combination probabilities require predictive draw samples".into(),
        ));
    }
    let fit = weights(&spec.combination, &spec.history)?;
    if fit.weights.is_empty() {
        return Ok(CombinationResult {
            fit,
            point: None,
            probabilities: Vec::new(),
            quantiles: None,
            negative_frequency: None,
        });
    }
    let point_value = spec
        .current
        .as_deref()
        .map(|forecasts| point(&fit, forecasts))
        .transpose()?;
    let (probabilities, quantiles, negative_frequency) = if let Some(draws) = &spec.draws {
        let probs = spec
            .probabilities
            .clone()
            .unwrap_or_else(|| vec![0.1, 0.5, 0.9]);
        check_finite(&probs)?;
        let refs: Vec<&[f64]> = draws.iter().map(Vec::as_slice).collect();
        let (q, neg) = mixture(&fit, &refs, &probs)?;
        (probs, Some(q), Some(neg))
    } else {
        (Vec::new(), None, None)
    };
    Ok(CombinationResult {
        fit,
        point: point_value,
        probabilities,
        quantiles,
        negative_frequency,
    })
}

pub(crate) fn weights(
    spec: &Combination,
    history: &[CombinationHistory],
) -> Result<CombinationFit> {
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
                return Err(Error::Computation("Combination residual overflow".into()));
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
        CombinationMethod::InverseMse | CombinationMethod::GrangerRamanathan
            if fit.decisions.len() < spec.window =>
        {
            fit.reason = Some(format!(
                "{} needs {} matched decisions, found {}",
                if spec.method == CombinationMethod::InverseMse {
                    "Inverse MSE"
                } else {
                    "Granger–Ramanathan"
                },
                spec.window,
                fit.decisions.len()
            ));
        }
        CombinationMethod::GrangerRamanathan => fit.weights = simplex_weights(&errors)?,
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

// Since sum(w)=1, the constrained residual is the weighted sum of
// component errors. Solve the convex quadratic on the closed simplex.
fn simplex_weights(errors: &[Vec<f64>]) -> Result<Vec<f64>> {
    use clarabel::{
        algebra::CscMatrix,
        solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT},
    };
    let k = errors.len();
    let n = errors[0].len();
    let cells = k.saturating_mul(k);
    crate::check_work(
        cells.saturating_mul(n.saturating_add(k)),
        "Forecast weight fit",
    )?;
    check_workspace(cells.saturating_mul(18).saturating_add(n.saturating_mul(k)))?;
    let scale = errors.iter().flatten().fold(0f64, |m, x| m.max(x.abs()));
    if scale == 0. {
        return Ok(vec![1. / k as f64; k]);
    }
    let mut gram = Vec::with_capacity(cells);
    let mut indices = Vec::with_capacity(cells);
    let mut ptr = vec![0];
    let mut rows = Vec::with_capacity(2 * k);
    for (j, x) in errors.iter().enumerate() {
        for (i, y) in errors[..=j].iter().enumerate() {
            gram.push(
                scaled_dot_pairs(x.iter().zip(y).map(|(a, b)| (a / scale, b / scale)))? / n as f64,
            );
            indices.push(i);
        }
        ptr.push(gram.len());
        rows.extend([0, j + 1]);
    }
    let p = CscMatrix::new(k, k, ptr, indices, gram);
    let a = CscMatrix::new(
        k + 1,
        k,
        (0..=2 * k).step_by(2).collect(),
        rows,
        [1., -1.].repeat(k),
    );
    let mut rhs = vec![0.; k + 1];
    rhs[0] = 1.;
    let cones = [
        SupportedConeT::ZeroConeT(1),
        SupportedConeT::NonnegativeConeT(k),
    ];
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .tol_gap_abs(1e-11)
        .tol_gap_rel(1e-11)
        .tol_feas(1e-11)
        .build()
        .map_err(|e| Error::Internal(format!("Forecast weight settings: {e}")))?;
    let mut solver = DefaultSolver::new(&p, &vec![0.; k], &a, &rhs, &cones, settings)
        .map_err(|e| Error::Computation(format!("Forecast weight QP: {e}")))?;
    solver.solve();
    let sol = &solver.solution;
    if sol.status != SolverStatus::Solved
        || sol.x.iter().any(|v| !v.is_finite() || *v < -1e-10)
        || (neumaier_sum(sol.x.iter().copied())? - 1.).abs() > 1e-10
    {
        return Err(Error::Computation(
            "Forecast weight constraints unresolved".into(),
        ));
    }
    // Remove only feasibility roundoff before using weights as probabilities.
    let mut weights: Vec<_> = sol.x.iter().map(|v| v.max(0.)).collect();
    let total = neumaier_sum(weights.iter().copied())?;
    for v in &mut weights {
        *v /= total;
    }
    Ok(weights)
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
    scaled_dot_pairs(
        fit.weights
            .iter()
            .copied()
            .zip(forecasts.iter().flatten().copied()),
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
        return Err(Error::Computation(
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
        }
    }

    fn row(decision: i32) -> CombinationHistory {
        CombinationHistory {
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

    #[test]
    fn combine_forecasts_evaluates_point_and_default_mixture() -> Result<()> {
        let rows: Vec<_> = (1..=8).map(row).collect();
        let combined = combine_forecasts(&CombinationSpec {
            combination: spec(CombinationMethod::InverseMse),
            history: rows,
            current: Some(vec![Some(10.0), Some(6.0)]),
            draws: Some(vec![vec![-1.0, 2.0], vec![4.0, 6.0]]),
            probabilities: None,
        })?;
        assert_eq!(combined.fit.weights, [0.8, 0.2]);
        assert!((combined.point.unwrap() - 9.2).abs() < 1e-12);
        assert_eq!(combined.probabilities, [0.1, 0.5, 0.9]);
        assert_eq!(combined.quantiles, Some(vec![-1.0, 2.0, 4.0]));
        assert!((combined.negative_frequency.unwrap() - 0.4).abs() < 1e-12);

        let no_draws = combine_forecasts(&CombinationSpec {
            combination: spec(CombinationMethod::InverseMse),
            history: vec![row(1)],
            current: Some(vec![Some(1.0), Some(2.0)]),
            draws: None,
            probabilities: None,
        })?;
        assert!(no_draws.point.is_none());
        assert!(no_draws.fit.reason.is_some());

        assert!(
            combine_forecasts(&CombinationSpec {
                combination: spec(CombinationMethod::Equal),
                history: vec![],
                current: None,
                draws: None,
                probabilities: Some(vec![0.5]),
            })
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn combination_rejects_removed_distribution_field() {
        for flag in [false, true] {
            let payload = format!(
                r#"{{"combination":{{"models":["m1","m2"],"method":"equal","window":2,"distribution":{flag}}},"history":[]}}"#
            );
            let err = serde_json::from_str::<CombinationSpec>(&payload)
                .expect_err("removed distribution field must be rejected");
            assert!(
                err.to_string().contains("unknown field `distribution`"),
                "unexpected error: {err}"
            );
        }
    }
}
