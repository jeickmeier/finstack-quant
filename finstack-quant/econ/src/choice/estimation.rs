use super::{diagnostics, likelihood};
use crate::{check_finite, check_names, check_work, check_workspace, scale::Standardized};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, linalg::rows_of},
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditional response distribution and index convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceModel {
    /// Logistic probability of code one, including an intercept.
    BinaryLogit,
    /// Standard normal probability of code one, including an intercept.
    BinaryProbit,
    /// Logistic latent error and a common slope vector across cutpoints.
    OrderedLogit,
    /// Standard normal latent error and a common slope vector across cutpoints.
    OrderedProbit,
    /// Alternative-specific intercepts and slopes relative to code zero.
    MultinomialLogit,
}

/// Location for evaluating derivatives of category probabilities.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ChoiceEffects {
    /// Average observation-specific derivatives with equal row weights.
    #[default]
    Average,
    /// Evaluate at the vector of arithmetic predictor means.
    Means,
    /// Evaluate at one finite row in original predictor units.
    Profile(Vec<f64>),
}

/// Fully observed independent choices with a common predictor design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChoiceSpec {
    /// Binary, ordered or unordered categorical model.
    pub model: ChoiceModel,
    /// Unique labels of continuous predictors, excluding a constant.
    pub names: Vec<String>,
    /// One finite row per choice in name order. Use empty rows with no slopes.
    pub x: Vec<Vec<f64>>,
    /// Zero-based category codes. Each category must occur.
    pub y: Vec<usize>,
    /// Distinct labels in category order, two for binary and at least three otherwise.
    pub categories: Vec<String>,
    /// Derivative evaluation point, defaulting to the sample average of effects.
    #[serde(default)]
    pub effects: ChoiceEffects,
    /// Optional binary event probability cutoff in (0,1), default 0.5 with ties positive.
    pub threshold: Option<f64>,
    /// Request the joint Brant test of proportional slopes for ordered logit only.
    #[serde(default)]
    pub brant: bool,
    /// Zero-based alternative to drop for the multinomial Hausman–McFadden IIA test.
    pub omit: Option<usize>,
}

/// Joint chi-square test of the requested specification restriction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChoiceDiagnostic {
    /// Either brant or hausman_mcfadden.
    pub test: String,
    /// Number of slope contrasts or shared coefficients.
    pub df: usize,
    /// Wald statistic when the covariance of the differences is positive definite.
    pub statistic: Option<f64>,
    /// Upper chi-square probability if the statistic is supported.
    pub p_value: Option<f64>,
    /// Reason for suppressed inference, absent on success.
    pub unavailable: Option<String>,
}

/// Pooled categorical maximum likelihood estimates and fitted probabilities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChoiceFit {
    /// Fitted link and parameter convention.
    pub model: ChoiceModel,
    /// Predictor order for the effect columns.
    pub names: Vec<String>,
    /// Probability and classification axis in original code order.
    pub categories: Vec<String>,
    /// Parameter labels on both covariance axes.
    pub terms: Vec<String>,
    /// Binary intercept and slopes, ordered slopes then cuts, or nonbase intercept and slopes by alternative.
    pub coefficients: Vec<f64>,
    /// Inverse summed expected Fisher information in original parameter units.
    pub covariance: Vec<Vec<f64>>,
    /// Model-based standard errors in coefficient order.
    pub std_errors: Vec<f64>,
    /// One-unit slope odds ratios for binary and ordered logit, absent otherwise.
    pub odds_ratios: Option<Vec<f64>>,
    /// Training row by category probabilities.
    pub probabilities: Vec<Vec<f64>>,
    /// Score with respect to each linear index, one row per observation.
    pub generalized_residuals: Vec<Vec<f64>>,
    /// Predicted code by row. Multiclass ties take the first maximum.
    pub classification: Vec<usize>,
    /// Counts indexed by observed code then predicted code.
    pub confusion: Vec<Vec<usize>>,
    /// Evaluation convention for continuous partial derivatives.
    pub effects: ChoiceEffects,
    /// Probability change per predictor unit, category by predictor.
    pub marginal_effects: Vec<Vec<f64>>,
    /// Delta-method standard errors conditional on the evaluation rows.
    pub effect_std_errors: Vec<Vec<f64>>,
    /// Summed conditional log likelihood.
    pub log_likelihood: f64,
    /// Number of scoring updates at convergence.
    pub iterations: usize,
    /// Requested proportionality or substitution diagnostic.
    pub diagnostic: Option<ChoiceDiagnostic>,
}

impl ChoiceModel {
    pub(super) fn ordered(self) -> bool {
        matches!(self, Self::OrderedLogit | Self::OrderedProbit)
    }
    pub(super) fn binary(self) -> bool {
        matches!(self, Self::BinaryLogit | Self::BinaryProbit)
    }
    pub(super) fn dimension(self, p: usize, c: usize) -> usize {
        if self == Self::MultinomialLogit {
            (p + 1).saturating_mul(c - 1)
        } else {
            p.saturating_add(c - 1)
        }
    }
}

fn validate(spec: &ChoiceSpec) -> Result<()> {
    let (p, c, n) = (spec.names.len(), spec.categories.len(), spec.y.len());
    if c < 2
        || spec.model.binary() != (c == 2)
        || spec.x.len() != n
        || spec.x.iter().any(|row| row.len() != p)
        || spec
            .threshold
            .is_some_and(|v| !spec.model.binary() || !(v > 0. && v < 1.))
        || spec.brant && (spec.model != ChoiceModel::OrderedLogit || p == 0)
        || spec
            .omit
            .is_some_and(|v| spec.model != ChoiceModel::MultinomialLogit || v >= c)
    {
        return Err(Error::Validation(
            "incompatible choice dimensions, threshold or diagnostic".into(),
        ));
    }
    let d = spec.model.dimension(p, c);
    if n <= d {
        return Err(Error::Validation(
            "choice requires more observations than parameters".into(),
        ));
    }
    let cost = n.saturating_mul(c).saturating_mul(d.saturating_pow(2));
    check_work(cost, "choice Fisher information")?;
    check_workspace(n.saturating_mul(d).saturating_mul(24))?;
    if spec.brant {
        // The unrestricted split logits stack one full coefficient vector for
        // every cut. Their joint covariance can dwarf the ordered model.
        let stacked = (p + 1).saturating_mul(c - 1);
        let square = stacked.saturating_pow(2);
        check_work(square.saturating_mul(n.max(stacked)), "Brant contrasts")?;
        check_workspace(square.saturating_mul(8))?;
    }
    check_names(&spec.names, true)?;
    check_names(&spec.categories, false)?;
    check_finite(spec.x.iter().flatten())?;
    let mut seen = vec![false; c];
    for &y in &spec.y {
        *seen
            .get_mut(y)
            .ok_or_else(|| Error::Validation("invalid choice code".into()))? = true;
    }
    if seen.contains(&false) {
        return Err(Error::Validation("all choice categories must occur".into()));
    }
    if let ChoiceEffects::Profile(row) = &spec.effects {
        if row.len() != p {
            return Err(Error::Validation(
                "choice profile width must match names".into(),
            ));
        }
        check_finite(row)?;
    }
    Ok(())
}

// The constant absorbs centering in binary and nominal models. Ordered
// thresholds absorb the same shift with the opposite sign.
fn transform(model: ChoiceModel, scales: &[Standardized], c: usize) -> DMatrix<f64> {
    let p = scales.len();
    let d = model.dimension(p, c);
    let mut map = DMatrix::identity(d, d);
    for (j, col) in scales.iter().enumerate() {
        if model.ordered() {
            map[(j, j)] = 1. / col.scale;
            for cut in p..d {
                map[(cut, j)] = col.location / col.scale;
            }
        } else {
            for base in (0..d).step_by(p + 1) {
                let i = base + j + 1;
                map[(i, i)] = 1. / col.scale;
                map[(base, i)] = -col.location / col.scale;
            }
        }
    }
    map
}

fn terms(spec: &ChoiceSpec) -> Vec<String> {
    let mut terms = Vec::new();
    if spec.model.ordered() {
        terms.extend(spec.names.iter().cloned());
        terms.extend((1..spec.categories.len()).map(|i| format!("cut[{i}]")));
    } else {
        for j in 1..spec.categories.len() {
            let prefix = if spec.model.binary() {
                String::new()
            } else {
                format!("alternative[{j}].")
            };
            terms.push(format!("{prefix}intercept"));
            terms.extend(spec.names.iter().map(|name| format!("{prefix}{name}")));
        }
    }
    terms
}

type EffectMatrix = Vec<Vec<f64>>;

fn effects(
    model: ChoiceModel,
    fit: &likelihood::Fit,
    scales: &[Standardized],
    points: &[Vec<f64>],
) -> Result<(EffectMatrix, EffectMatrix)> {
    let c = fit.probabilities.len();
    let p = scales.len();
    if p == 0 {
        return Ok((vec![vec![]; c], vec![vec![]; c]));
    }
    let mean_effect = |beta: &[f64]| -> Result<DVector<f64>> {
        let mut value = DVector::zeros(c * p);
        for row in points {
            let dist = likelihood::distribution(model, c, row, beta)?;
            for a in 0..c {
                for j in 0..p {
                    let slope = if model.ordered() {
                        dist.location[a] * beta[j]
                    } else {
                        (1..c)
                            .map(|b| {
                                let offset = (b - 1) * (p + 1);
                                dist.gradients[(a, offset)] * beta[offset + j + 1]
                            })
                            .sum()
                    };
                    value[a * p + j] += slope / points.len() as f64 / scales[j].scale;
                }
            }
        }
        check_finite(value.iter())?;
        Ok(value)
    };
    let mut beta = fit.beta.as_slice().to_vec();
    let values = mean_effect(&beta)?;
    // Differentiate the entire averaged functional before propagation,
    // so common slope and cutpoint uncertainty is retained across rows.
    let mut jacobian = DMatrix::zeros(c * p, beta.len());
    for j in 0..beta.len() {
        let b = beta[j];
        let mut h = elementary::cbrt(f64::EPSILON) * b.abs().max(1.);
        if model.ordered() && j >= p {
            if j > p {
                h = h.min((b - beta[j - 1]) * 0.25);
            }
            if j + 1 < beta.len() {
                h = h.min((beta[j + 1] - b) * 0.25);
            }
        }
        if b + h <= b || b - h >= b {
            return Err(Error::Computation(
                "unresolved ordered cutpoint spacing".into(),
            ));
        }
        beta[j] = b + h;
        let plus = mean_effect(&beta)?;
        beta[j] = b - h;
        let minus = mean_effect(&beta)?;
        beta[j] = b;
        jacobian.set_column(j, &((plus - minus) / (2. * h)));
    }
    let projected = &jacobian * &fit.covariance;
    let mut result = vec![vec![0.; p]; c];
    let mut errors = result.clone();
    for a in 0..c {
        for j in 0..p {
            let i = a * p + j;
            result[a][j] = values[i];
            let se = projected.row(i).dot(&jacobian.row(i)).sqrt();
            if !se.is_finite() {
                return Err(Error::Computation(
                    "unresolved choice effect variance".into(),
                ));
            }
            errors[a][j] = se;
        }
    }
    Ok((result, errors))
}

/// Fit binary, ordered or multinomial choices and evaluate continuous partial effects.
///
/// # Arguments
///
/// * `spec` - Independent complete observations, ordered category labels, link,
///   predictor rows without a constant and optional evaluation and diagnostic choices.
///   The first code is the multinomial reference and binary code one is the event.
///
/// # Errors
///
/// Rejects incomplete support, incompatible diagnostics, unresolved score overlap,
/// singular information, excessive work, numerical overflow and nonconvergence.
pub fn choice(spec: &ChoiceSpec) -> Result<ChoiceFit> {
    validate(spec)?;
    let p = spec.names.len();
    let c = spec.categories.len();
    let scales = (0..p)
        .map(|j| Standardized::new(&spec.x.iter().map(|row| row[j]).collect::<Vec<_>>()))
        .collect::<Result<Vec<_>>>()?;
    let x: Vec<Vec<f64>> = (0..spec.y.len())
        .map(|i| scales.iter().map(|col| col.values[i]).collect())
        .collect();
    let fit = likelihood::estimate(spec.model, c, &x, &spec.y)?;
    let map = transform(spec.model, &scales, c);
    let coefficients = (&map * &fit.beta).as_slice().to_vec();
    let covariance = &map * &fit.covariance * map.transpose();
    check_finite(coefficients.iter().chain(covariance.iter()))?;
    if spec.model.ordered() && coefficients[p..].windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Computation(
            "choice cuts collapse in original units".into(),
        ));
    }
    let std_errors: Vec<_> = covariance.diagonal().iter().map(|v| v.sqrt()).collect();
    if std_errors.iter().any(|v| !v.is_finite() || *v <= 0.) {
        return Err(Error::Computation("unresolved choice uncertainty".into()));
    }
    let odds_ratios = match spec.model {
        ChoiceModel::BinaryLogit => Some(&coefficients[1..]),
        ChoiceModel::OrderedLogit => Some(&coefficients[..p]),
        _ => None,
    }
    .map(|slopes| {
        slopes
            .iter()
            .map(|&b| elementary::exp(b))
            .collect::<Vec<_>>()
    });
    if odds_ratios
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err(Error::Computation(
            "odds ratio outside finite positive range".into(),
        ));
    }
    let points = match &spec.effects {
        ChoiceEffects::Average => None,
        ChoiceEffects::Means => Some(vec![vec![0.; p]]),
        ChoiceEffects::Profile(row) => Some(vec![
            scales
                .iter()
                .zip(row)
                .map(|(col, &v)| col.apply(v))
                .collect::<Result<_>>()?,
        ]),
    };
    let (marginal_effects, effect_std_errors) =
        effects(spec.model, &fit, &scales, points.as_deref().unwrap_or(&x))?;
    let mut confusion = vec![vec![0; c]; c];
    let mut classification = Vec::with_capacity(x.len());
    for (i, &observed) in spec.y.iter().enumerate() {
        let predicted = if spec.model.binary() {
            usize::from(fit.probabilities[1][i] >= spec.threshold.unwrap_or(0.5))
        } else {
            (1..c).fold(0, |best, j| {
                if fit.probabilities[j][i] > fit.probabilities[best][i] {
                    j
                } else {
                    best
                }
            })
        };
        confusion[observed][predicted] += 1;
        classification.push(predicted);
    }
    let diagnostic = if spec.brant {
        Some(diagnostics::brant(c, &x, &spec.y)?)
    } else if let Some(omit) = spec.omit {
        Some(diagnostics::hausman(&fit, omit, &x, &spec.y)?)
    } else {
        None
    };
    let probabilities = (0..x.len())
        .map(|i| {
            fit.probabilities
                .iter()
                .map(|category| category[i])
                .collect()
        })
        .collect();
    let terms = terms(spec);
    check_names(&terms, false)?;
    Ok(ChoiceFit {
        model: spec.model,
        names: spec.names.clone(),
        categories: spec.categories.clone(),
        terms,
        coefficients,
        covariance: rows_of(&covariance),
        std_errors,
        odds_ratios,
        probabilities,
        generalized_residuals: fit.residuals,
        classification,
        confusion,
        effects: spec.effects.clone(),
        marginal_effects,
        effect_std_errors,
        log_likelihood: fit.log_likelihood,
        iterations: fit.iterations,
        diagnostic,
    })
}
