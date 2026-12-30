//! Binary panel likelihoods, grouped by entity while preserving row provenance.
//!
//! Pooling uses a common intercept. Quadrature integrates an entity intercept
//! for random and correlated designs. Conditioning removes that intercept
//! and drops entities with constant outcomes, leaving no identified level
//! for population probabilities or marginal effects.

use crate::{
    LogitSpec, check_finite, check_names, check_work, check_workspace, logit, optimize,
    panel::sorted_rows, with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::log,
        integration::GaussHermiteQuadrature,
        special_functions::{log_norm_cdf, logistic_tails, norm_cdf, norm_pdf, softplus},
        summation::{log_add_exp, neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2};

/// Distribution function for binary response probabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelLink {
    /// Standard logistic latent error, required for conditional fixed effects.
    Logit,
    /// Standard normal latent error for pooled and Gaussian random-intercept fits.
    Probit,
}

/// Treatment of persistent heterogeneity in binary panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelChoiceModel {
    /// Independent Bernoulli likelihood with one common intercept.
    Pooled,
    /// Integrate a centered Gaussian intercept per entity.
    Random,
    /// Mundlak specification with all entity means and a residual Gaussian intercept.
    Correlated,
    /// Condition on the number of successes per entity, for logit only.
    Conditional,
}

/// Binary panel indexed by entity and period, possibly unbalanced.
///
/// Use at most 32 parameters including the intercept where applicable,
/// any entity means and the random scale. Random and correlated designs
/// require multiple entities and at least one with both outcomes. Only
/// these designs accept `quadrature`. Conditional logit needs within-entity
/// variation and drops entities that always or never succeed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelChoiceSpec {
    /// Distinct nonblank predictor labels excluding the common intercept.
    pub names: Vec<String>,
    /// Finite rows of predictors in label order, one per outcome.
    pub x: Vec<Vec<f64>>,
    /// Binary outcome per row, with one denoting success.
    pub y: Vec<u8>,
    /// Integer key grouping repeated decisions from the same entity.
    pub entities: Vec<i32>,
    /// Integer date identifier, unique within entity.
    pub periods: Vec<i32>,
    /// Latent error distribution, restricted to logit for conditional fits.
    pub link: PanelLink,
    /// Specify pooling, random intercepts, Mundlak means or conditioning.
    pub model: PanelChoiceModel,
    /// Gaussian quadrature nodes for random and correlated fits (5, 7, 10, 15 or 20, default 20).
    pub quadrature: Option<usize>,
}

/// Maximum likelihood estimates and panel-specific sample accounting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelChoiceFit {
    /// Intercept if present, input columns and any additional mean columns.
    pub names: Vec<String>,
    /// Index coefficients per original predictor unit, in label order.
    pub coefficients: Vec<f64>,
    /// Model-based slope and intercept standard errors in coefficient order.
    pub std_errors: Vec<f64>,
    /// Gaussian random-intercept standard deviation in latent index units, when fitted.
    pub sigma: Option<f64>,
    /// Summed log likelihood, conditional on entity totals for fixed effects.
    pub log_likelihood: f64,
    /// Population success probabilities in input order, absent under conditioning.
    pub probabilities: Option<Vec<f64>>,
    /// Mean probability derivative per original predictor unit, in input label order.
    /// Entity means are held fixed. Absent under conditioning.
    pub marginal_effects: Option<Vec<f64>>,
    /// Delta-method errors in marginal effect order, incorporating random
    /// scale uncertainty when fitted. Absent under conditioning.
    pub effect_std_errors: Option<Vec<f64>>,
    /// Retained zero-based input indices in ascending order.
    pub rows: Vec<usize>,
    /// Sorted IDs of entities with no within-entity outcome variation excluded by conditioning.
    pub dropped_entities: Vec<i32>,
    /// Number of likelihood optimization updates before convergence.
    pub iterations: usize,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}

pub(super) fn failure(message: &str) -> Error {
    Error::Computation(message.into())
}

// Central differences of total negative log likelihood on the optimizer scale.
// Refuse a nonregular optimum instead of returning a pseudoinverse.
pub(super) fn covariance(
    point: &[f64],
    objective: impl Fn(&[f64]) -> Result<f64>,
) -> Result<DMatrix<f64>> {
    let mut h = DMatrix::zeros(point.len(), point.len());
    let base = objective(point)?;
    let mut probe = point.to_vec();
    for (i, &x) in point.iter().enumerate() {
        let a = 0.0002 * x.abs().max(1.);
        for (j, &y) in point[..=i].iter().enumerate() {
            let b = 0.0002 * y.abs().max(1.);
            let value = if i == j {
                probe[i] = x + a;
                let upper = objective(&probe)?;
                probe[i] = x - a;
                (upper - base + (objective(&probe)? - base)) / (a * a)
            } else {
                let mut difference = 0.;
                for sign in [-1., 1.] {
                    probe[i] = x + sign * a;
                    probe[j] = y + b;
                    let upper = objective(&probe)?;
                    probe[j] = y - b;
                    difference += sign * (upper - objective(&probe)?);
                }
                difference / (4. * a * b)
            };
            probe[i] = x;
            probe[j] = y;
            if !value.is_finite() {
                return Err(failure("non-finite choice information"));
            }
            h[(i, j)] = value;
            h[(j, i)] = value;
        }
    }
    let scale = h.amax();
    let covariance = h
        .cholesky()
        .ok_or_else(|| failure("choice information is not positive definite"))?
        .inverse();
    if !covariance.iter().all(|v| v.is_finite()) || covariance.amax() * scale > 1e8 {
        return Err(failure("ill-conditioned choice information"));
    }
    Ok(covariance)
}

#[derive(Default)]
struct Population {
    probabilities: Vec<f64>,
    effects: Vec<f64>,
    errors: Vec<f64>,
}

fn population(
    spec: &PanelChoiceSpec,
    x: &[Vec<f64>],
    nodes: &[(f64, f64)],
    point: &[f64],
    scales: &[f64],
    covariance: &DMatrix<f64>,
) -> Result<Population> {
    if spec.model == PanelChoiceModel::Conditional {
        return Ok(Population::default());
    }
    let k = scales.len();
    let sigma = point.get(k).copied().unwrap_or(0.);
    let mut out = Population::default();
    let mut mean_density = 0.;
    let mut gradient = DVector::<f64>::zeros(point.len());
    for row in x {
        let mut probability = 0.;
        let eta = scaled_dot(row, &point[..k])?;
        for &(z, weight) in nodes {
            let value = eta + sigma * z;
            let (p, density, derivative) = match spec.link {
                PanelLink::Logit => {
                    let (p, q) = logistic_tails(value)?;
                    (p, p * q, p * q * (q - p))
                }
                PanelLink::Probit => {
                    let density = norm_pdf(value)?;
                    (norm_cdf(value)?, density, -value * density)
                }
            };
            probability += weight * p;
            let mass = weight / x.len() as f64;
            mean_density += mass * density;
            for (j, &v) in row.iter().enumerate() {
                gradient[j] += mass * derivative * v;
            }
            if point.len() > k {
                gradient[k] += mass * derivative * z;
            }
        }
        out.probabilities.push(probability.clamp(0., 1.));
    }
    // Differentiate beta_j times the integrated mean link density with
    // respect to the entire optimizer vector, including the random scale.
    for j in 1..=spec.names.len() {
        let slope = point[j] / scales[j];
        out.effects.push(slope * mean_density);
        let mut g = &gradient * slope;
        g[j] += mean_density / scales[j];
        out.errors
            .push(scaled_dot(g.as_slice(), (covariance * &g).as_slice())?.sqrt());
    }
    check_finite(
        out.effects
            .iter()
            .chain(&out.errors)
            .chain(&out.probabilities),
    )?;
    Ok(out)
}

fn log_probability(link: PanelLink, z: f64) -> Result<f64> {
    match link {
        PanelLink::Logit => Ok(-softplus(-z)?),
        PanelLink::Probit => log_norm_cdf(z),
    }
}

struct Group {
    rows: Vec<usize>,
    successes: usize,
}

impl Group {
    // The denominator is the coefficient of degree m in the product
    // of (1 + t exp(x'beta)) across dates. Work in log space throughout.
    fn conditional(&self, y: &[u8], eta: &[f64]) -> f64 {
        let mut coeff = vec![f64::NEG_INFINITY; self.successes + 1];
        coeff[0] = 0.;
        let mut numerator = 0.;
        for (position, &i) in self.rows.iter().enumerate() {
            if y[i] == 1 {
                numerator += eta[i];
            }
            for k in (1..=(position + 1).min(self.successes)).rev() {
                coeff[k] = log_add_exp(coeff[k], eta[i] + coeff[k - 1]);
            }
        }
        numerator - coeff[self.successes]
    }

    fn marginal(
        &self,
        spec: &PanelChoiceSpec,
        eta: &[f64],
        nodes: &[(f64, f64)],
        sigma: f64,
    ) -> Result<f64> {
        let mut total = f64::NEG_INFINITY;
        for &(z, weight) in nodes {
            let mut term = log(weight);
            for &i in &self.rows {
                let sign = if spec.y[i] == 1 { 1. } else { -1. };
                term += log_probability(spec.link, sign * (eta[i] + sigma * z))?;
            }
            total = log_add_exp(total, term);
        }
        Ok(total)
    }
}

fn nodes(spec: &PanelChoiceSpec) -> Result<Vec<(f64, f64)>> {
    if matches!(
        spec.model,
        PanelChoiceModel::Random | PanelChoiceModel::Correlated
    ) {
        let quad = GaussHermiteQuadrature::new(spec.quadrature.unwrap_or(20))?;
        Ok(quad
            .get_points()
            .iter()
            .zip(quad.get_weights())
            .map(|(z, w)| (z * SQRT_2, w / PI.sqrt()))
            .collect())
    } else if spec.quadrature.is_some() {
        Err(invalid("quadrature is only defined for random intercepts"))
    } else {
        Ok(vec![(0., 1.)])
    }
}

fn groups(spec: &PanelChoiceSpec) -> Result<(Vec<Group>, Vec<i32>)> {
    let n = spec.y.len();
    if n == 0
        || spec.x.len() != n
        || spec.entities.len() != n
        || spec.periods.len() != n
        || spec.y.iter().any(|&y| y > 1)
        || spec.x.iter().any(|x| x.len() != spec.names.len())
    {
        return Err(invalid(
            "binary panel requires aligned keys, outcomes and rectangular predictors",
        ));
    }
    check_workspace(n.saturating_mul(24 + spec.names.len() * 4))?;
    check_finite(spec.x.iter().flatten())?;
    let sorted = sorted_rows(&spec.entities, &spec.periods)?;
    let mut dropped = Vec::new();
    let mut kept = Vec::new();
    for rows in sorted.chunk_by(|&a, &b| spec.entities[a] == spec.entities[b]) {
        let successes = rows.iter().filter(|&&i| spec.y[i] == 1).count();
        if spec.model == PanelChoiceModel::Conditional
            && (successes == 0 || successes == rows.len())
        {
            dropped.push(spec.entities[rows[0]]);
        } else {
            kept.push(Group {
                rows: rows.to_vec(),
                successes,
            });
        }
    }
    Ok((kept, dropped))
}

// A conditional separating direction orders every success above every
// failure within entity. Ordinary logit verifies overlap on those contrasts.
// Alternate their orientation to represent both outcome codes.
fn contrast_start(
    groups: &[Group],
    spec: &PanelChoiceSpec,
    x: &[Vec<f64>],
    labels: Vec<String>,
) -> Result<Vec<f64>> {
    let pairs = groups.iter().fold(0usize, |n, g| {
        n.saturating_add(g.successes.saturating_mul(g.rows.len() - g.successes))
    });
    check_workspace(pairs.saturating_mul(labels.len() + 1))?;
    let work = groups.iter().fold(0usize, |n, g| {
        n.saturating_add(g.rows.len().saturating_mul(g.successes))
    });
    check_work(
        work.saturating_mul(2 * labels.len() * labels.len() + 1),
        "conditional panel likelihood",
    )?;
    let mut contrasts = Vec::with_capacity(pairs * labels.len());
    let mut y = Vec::with_capacity(pairs);
    for group in groups {
        for &i in group.rows.iter().filter(|&&i| spec.y[i] == 1) {
            for &j in group.rows.iter().filter(|&&j| spec.y[j] == 0) {
                let sign = if y.len().is_multiple_of(2) { 1. } else { -1. };
                contrasts.extend(x[i].iter().zip(&x[j]).map(|(a, b)| sign * (a - b)));
                y.push(if sign > 0. { 1. } else { 0. });
            }
        }
    }
    Ok(logit(
        &contrasts,
        &y,
        &LogitSpec {
            names: labels,
            intercept: false,
            ridge: 0.,
        },
    )?
    .coefficients)
}

/// Fit a binary panel likelihood by pooling, conditioning, or Gaussian quadrature.
///
/// # Arguments
///
/// * `spec` - Build [`crate::PanelChoiceSpec`] with one zero-or-one outcome and one
///   finite predictor row for each unique entity-period pair. Keep predictors in
///   label order without a constant. Unbalanced panels are allowed. Choose pooled
///   estimation, conditional logit for within-entity contrasts, or a Gaussian random
///   intercept with optional entity means. Only Gaussian random-intercept
///   designs use quadrature, defaulting to 20 nodes.
///
/// # Returns
///
/// Coefficients and model-based errors in fitted label order, retained
/// input indices and dropped entity identifiers. Conditional logit returns
/// slopes without an intercept, population probabilities or marginal effects.
/// For independent categorical outcomes see [`crate::choice()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{panel_choice, PanelChoiceSpec, PanelChoiceModel, PanelLink};
///
/// let fit = panel_choice(&PanelChoiceSpec {
///     names: vec![], x: vec![vec![]; 4], y: vec![0, 1, 1, 1],
///     entities: vec![1, 1, 2, 2], periods: vec![1, 2, 1, 2],
///     link: PanelLink::Logit, model: PanelChoiceModel::Pooled, quadrature: None,
/// })?;
/// assert_eq!(fit.names, ["intercept"]);
/// assert!(fit.sigma.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects malformed data, unsupported models, separation, rank deficiency,
/// unidentified effects and nonconvergent likelihoods.
///
/// # References
///
/// Mundlak (1978), [On the Pooling of Time Series and Cross Section
/// Data](https://doi.org/10.2307/1913646) motivates representing dependence
/// between covariates and entity effects with group means. Here `Correlated`
/// includes those means in a binary random-intercept likelihood.
pub fn panel_choice(spec: &PanelChoiceSpec) -> Result<PanelChoiceFit> {
    let conditional = spec.model == PanelChoiceModel::Conditional;
    let correlated = spec.model == PanelChoiceModel::Correlated;
    let nodes = nodes(spec)?;
    let random = nodes.len() > 1;
    let k = spec.names.len() * (1 + usize::from(correlated)) + usize::from(!conditional);
    if k == 0
        || k + usize::from(random) > optimize::MAX_PARAMETERS
        || (conditional && spec.link != PanelLink::Logit)
    {
        return Err(invalid(
            "panel choice requires 1 to 32 parameters and conditional effects require logit",
        ));
    }
    check_names(&spec.names, true)?;
    let (groups, dropped_entities) = groups(spec)?;
    if random
        && (groups.len() < 2
            || !groups
                .iter()
                .any(|g| g.successes > 0 && g.successes < g.rows.len()))
    {
        return Err(invalid(
            "random intercepts need multiple entities and within-entity outcome variation",
        ));
    }
    let mut names = with_intercept_name(&spec.names, !conditional);
    let mut x = spec.x.clone();
    if conditional {
        // Entity-specific offsets cancel under conditioning. Remove them
        // before scaling so a large common level or dropped group cannot
        // obscure within-entity contrasts.
        x.iter_mut().for_each(|row| row.fill(0.));
        for group in &groups {
            let reference = &spec.x[group.rows[0]];
            for &i in &group.rows {
                for ((v, &raw), &offset) in x[i].iter_mut().zip(&spec.x[i]).zip(reference) {
                    *v = raw - offset;
                }
            }
        }
        check_finite(x.iter().flatten())?;
    } else if correlated {
        names.extend(spec.names.iter().map(|label| format!("mean_{label}")));
        check_names(&names, false)?;
        for g in &groups {
            for (j, _) in spec.names.iter().enumerate() {
                let mean =
                    neumaier_sum(g.rows.iter().map(|&i| spec.x[i][j] / g.rows.len() as f64))?;
                for &i in &g.rows {
                    x[i].push(mean);
                }
            }
        }
    }
    let mut scales = vec![0_f64; k];
    for row in &mut x {
        if !conditional {
            row.insert(0, 1.);
        }
        for (s, &v) in scales.iter_mut().zip(row.iter()) {
            *s = s.max(v.abs());
        }
    }
    if scales.contains(&0.) {
        return Err(invalid("panel design has an all-zero column"));
    }
    for row in &mut x {
        for (v, s) in row.iter_mut().zip(&scales) {
            *v /= s;
        }
    }
    let mut start = if conditional {
        contrast_start(&groups, spec, &x, names.clone())?
    } else {
        let rows: Vec<_> = x.iter().flatten().copied().collect();
        let y: Vec<_> = spec.y.iter().copied().map(f64::from).collect();
        let fit = logit(
            &rows,
            &y,
            &LogitSpec {
                names: names.clone(),
                intercept: false,
                ridge: 0.,
            },
        )?;
        fit.coefficients
    };
    if spec.link == PanelLink::Probit {
        for b in &mut start {
            *b /= 1.6;
        }
    }
    if random {
        start.push(1.);
    }
    check_work(
        spec.y
            .len()
            .saturating_mul((nodes.len() + k) * (2 * start.len() * start.len() + 1)),
        "panel information",
    )?;
    let loss = |b: &[f64]| -> Result<f64> {
        // The random-intercept scale, when present, follows the slopes.
        let eta = x
            .iter()
            .map(|row| scaled_dot(row, &b[..k]))
            .collect::<Result<Vec<_>>>()?;
        let mut total = 0.;
        for group in &groups {
            if conditional {
                total -= group.conditional(&spec.y, &eta);
            } else {
                let sigma = if random { b[k] } else { 0. };
                total -= group.marginal(spec, &eta, &nodes, sigma)?;
            }
        }
        Ok(total)
    };
    let optimum = optimize::minimize_checked(&start, loss)?;
    let sigma = random.then(|| optimum.point[k].abs());
    let covariance = covariance(&optimum.point, loss)?;
    let mut std_errors: Vec<_> = covariance
        .diagonal()
        .iter()
        .take(k)
        .map(|v| v.sqrt())
        .collect();
    for (se, s) in std_errors.iter_mut().zip(&scales) {
        *se /= s;
    }
    let coefficients: Vec<_> = optimum
        .point
        .iter()
        .zip(&scales)
        .map(|(b, s)| b / s)
        .collect();
    check_finite(coefficients.iter().chain(&std_errors))?;
    let population = population(spec, &x, &nodes, &optimum.point, &scales, &covariance)?;
    let mut rows: Vec<_> = groups.iter().flat_map(|g| g.rows.iter().copied()).collect();
    rows.sort_unstable();
    Ok(PanelChoiceFit {
        names,
        coefficients,
        std_errors,
        sigma,
        log_likelihood: -optimum.value,
        probabilities: (!conditional).then_some(population.probabilities),
        marginal_effects: (!conditional).then_some(population.effects),
        effect_std_errors: (!conditional).then_some(population.errors),
        rows,
        dropped_entities,
        iterations: optimum.iterations,
    })
}
