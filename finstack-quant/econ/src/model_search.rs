//! Least-squares model choice, influence and path selection.
//! EBIC uses the model-space penalty of Chen and Chen (2008), with the
//! optional slopes forming the model space for the additional size penalty.
//!
//! Track the evaluated subsets through [`crate::model_search()`]. For continuous
//! shrinkage and fold-based tuning, use [`crate::penalty_path()`]. Both report the
//! selected index alongside the candidate history.

use crate::{
    LinearFit, LinearSpec, check_finite, check_names, check_work, check_workspace,
    ensure_finite_computation, linear, map_core_numeric,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log, powi},
        stats::{DesignOptions, PreparedDesign},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use crate::regularization::{AdaptivePenalty, PenaltyPathFit, PenaltyPathSpec, penalty_path};

/// Search on a common sample. Break tied moves in original column order.
///
/// Information-based methods minimize `SearchCriterion`. General-to-specific elimination
/// uses the optional slopes’ tests under the specified covariance policy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SearchMethod {
    /// Use all estimable terms without outcome-based selection.
    Fixed,
    /// Start at the forced model and add the best improving term.
    Forward,
    /// Start at the full model and drop the best improving term.
    Backward,
    /// Start at the forced model and allow both additions and deletions.
    Bidirectional,
    /// Compare every subset of optional terms, including the empty subset.
    BestSubset,
    /// Start at the full model and drop the least significant optional term.
    GeneralToSpecific {
        /// Stop when all removable terms have two-sided p-values at or below this cutoff in (0, 1).
        cutoff: f64,
    },
}

/// Gaussian information score using n log(RSS/n) plus a penalty for k fitted
/// coefficients including the intercept. Common likelihood terms are omitted.
///
/// Compare lower scores only on the same response and estimation sample. For subset
/// search the extra EBIC penalty counts choices among optional slopes.
///
/// # References
///
/// * Akaike (1974), [A New Look at the Statistical Model
///   Identification](https://doi.org/10.1109/TAC.1974.1100705).
/// * Schwarz (1978), [Estimating the Dimension of a
///   Model](https://doi.org/10.1214/aos/1176344136).
/// * Hannan and Quinn (1979), [The Determination of the Order of an
///   Autoregression](https://doi.org/10.1111/j.2517-6161.1979.tb01072.x). The penalty is
///   applied here to the fitted coefficient count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SearchCriterion {
    /// Akaike, penalty 2k.
    Aic,
    /// Schwarz, penalty k log(n).
    #[default]
    Bic,
    /// Hannan–Quinn, penalty 2k log(log(n)).
    Hqic,
    /// Extended BIC, adding twice gamma times the log model count at this size.
    Ebic {
        /// Weight between zero (ordinary BIC) and one, inclusive.
        gamma: f64,
    },
}

impl SearchCriterion {
    pub(crate) fn validate(self) -> Result<()> {
        if let Self::Ebic { gamma } = self
            && !(0.0..=1.0).contains(&gamma)
        {
            return Err(Error::Validation("EBIC gamma must be in [0,1]".into()));
        }
        Ok(())
    }

    pub(crate) fn score(
        self,
        rss: f64,
        n: usize,
        k: usize,
        available: usize,
        included: usize,
    ) -> Result<f64> {
        if rss <= 0. {
            return Err(Error::Validation(
                "Gaussian information scores require positive residual variation".into(),
            ));
        }
        let n = n as f64;
        let k = k as f64;
        let penalty = match self {
            Self::Aic => 2. * k,
            Self::Bic => log(n) * k,
            Self::Hqic => 2. * log(log(n)) * k,
            Self::Ebic { gamma } => {
                let r = included.min(available - included);
                let log_count =
                    neumaier_sum((1..=r).map(|i| log((available - r + i) as f64 / i as f64)))?;
                log(n) * k + 2. * gamma * log_count
            }
        };
        ensure_finite_computation(
            n * (log(rss) - log(n)) + penalty,
            "Nonfinite information score",
        )
    }
}

/// A fixed model or subset search over a complete, common estimation sample.
///
/// Every candidate uses the same response and observation rows. A forced slope must
/// survive rank screening and is retained in every evaluated model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSearchSpec {
    /// One complete finite row per outcome in `linear.names` order. Omit the intercept
    /// column, which `linear.intercept` controls.
    pub x: Vec<Vec<f64>>,
    /// Finite outcome for each row of `x`. All candidate subsets use these same
    /// responses.
    pub y: Vec<f64>,
    /// Common naming, weighting, intercept, inference and covariance policy.
    pub linear: LinearSpec,
    /// How to traverse subsets of the optional columns.
    pub method: SearchMethod,
    /// Distinct slope labels from `linear.names` retained in every model. Defaults to
    /// none. Through-origin searches require at least one forced slope.
    #[serde(default)]
    pub forced: Vec<String>,
    /// Objective for subset comparisons, default BIC. Unused for fixed and significance-based fits.
    #[serde(default)]
    pub criterion: SearchCriterion,
    /// Pivot on residual column norms after forcing required terms. Default false rejects rank deficiency.
    #[serde(default)]
    pub omit_aliases: bool,
}

/// One evaluated candidate on the common sample.
///
/// Use `columns` to recover labels from the original slope list. Multiple steps can be
/// accepted along a search path. The final index is `ModelSearchFit::selected`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchStep {
    /// Zero-based move number. Competing moves share this number.
    pub step: usize,
    /// Zero-based retained slope indices in input order.
    pub columns: Vec<usize>,
    /// Gaussian criterion to minimize. Absent for fixed models and general-to-specific
    /// elimination.
    pub score: Option<f64>,
    /// Largest optional-term two-sided p-value for significance-based elimination.
    /// Absent for other methods or when no term can be removed.
    pub largest_p: Option<f64>,
    /// Whether the search adopted this model.
    pub accepted: bool,
}

/// Selected ordinary or weighted linear fit with common-sample influence diagnostics.
///
/// `history` includes rejected moves. Use `selected` to locate the final model and
/// `omitted` for aliases removed before the search. Influence measures refer only to the
/// final fit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSearchFit {
    /// Final linear estimates with leverage and Cook's distances.
    pub fit: LinearFit,
    /// Required slope labels in the supplied order, excluding the implicit constant.
    /// Empty when all slopes were optional.
    pub forced: Vec<String>,
    /// Slope labels omitted during rank screening, in input order.
    pub omitted: Vec<String>,
    /// All evaluations in search order, with one selected index into this history.
    pub history: Vec<SearchStep>,
    /// Zero-based index of the retained model in history.
    pub selected: usize,
    /// Variance inflation by retained slope, centered when a constant is fitted.
    pub vif: Vec<f64>,
    /// Deleted prediction residuals in response units, null for unit leverage.
    pub deleted_residuals: Vec<Option<f64>>,
    /// Externally studentized whitened residuals, null for undefined deletion or scale.
    pub studentized: Vec<Option<f64>>,
    /// Signed standardized change in fitted response on deletion, in input order. Absent
    /// for rows without a defined deletion or scale.
    pub dffits: Vec<Option<f64>>,
}

pub(crate) const SELECTION_WARNING: &str =
    "Conventional tests and intervals are unadjusted for model search or penalty selection.";

struct Search<'a> {
    spec: &'a ModelSearchSpec,
    forced: Vec<usize>,
    available: Vec<usize>,
    history: Vec<SearchStep>,
    work: usize,
    space: usize,
}

impl Search<'_> {
    fn charge(&mut self, width: usize) -> Result<()> {
        let width = width.saturating_add(1);
        self.work = self.work.saturating_add(
            self.spec
                .y
                .len()
                .saturating_mul(width)
                .saturating_mul(width),
        );
        check_work(self.work, "Model search")
    }

    fn matrix(&self, cols: &[usize]) -> Vec<f64> {
        self.spec
            .x
            .iter()
            .flat_map(|row| cols.iter().map(move |&j| row[j]))
            .collect()
    }

    fn design(&mut self, cols: &[usize]) -> Result<PreparedDesign> {
        self.charge(cols.len())?;
        PreparedDesign::new(
            &self.matrix(cols),
            self.spec.y.len(),
            cols.len(),
            self.spec.linear.weights.as_deref(),
            DesignOptions::core_ols(self.spec.linear.intercept),
        )
        .map_err(|e| map_core_numeric("Model search design", e))
    }

    // The ratio is invariant to each column's units. Reuse the production
    // weighted SVD rather than forming cross products of nearly aliased terms.
    fn residual_fraction(&mut self, design: &PreparedDesign, j: usize) -> Result<f64> {
        self.work = self.work.saturating_add(
            self.spec
                .y
                .len()
                .saturating_mul(self.spec.linear.names.len()),
        );
        check_work(self.work, "Model search projections")?;
        let x: Vec<_> = self.spec.x.iter().map(|row| row[j]).collect();
        let projection = design
            .project_residuals(&x)
            .map_err(|e| map_core_numeric("Model search projection", e))?;
        Ok(if projection.scaled_target_norm > 0. {
            projection.scaled_residual_norm / projection.scaled_target_norm
        } else {
            0.
        })
    }

    fn screen(&mut self) -> Result<Vec<String>> {
        let mut columns = self.forced.clone();
        let mut remaining = self.available.clone();
        if !self.spec.omit_aliases {
            columns.extend(&remaining);
            self.design(&columns)?;
            return Ok(vec![]);
        }
        let cutoff = 8. * f64::EPSILON * self.spec.y.len() as f64;
        while !remaining.is_empty() {
            let design = if self.spec.linear.intercept || !columns.is_empty() {
                Some(self.design(&columns)?)
            } else {
                None
            };
            let mut best = None;
            let mut norm = cutoff;
            for (i, &j) in remaining.iter().enumerate() {
                let value = match &design {
                    Some(d) => self.residual_fraction(d, j)?,
                    None => f64::from(self.spec.x.iter().any(|row| row[j] != 0.)),
                };
                if value > norm {
                    best = Some(i);
                    norm = value;
                }
            }
            let Some(i) = best else { break };
            columns.push(remaining.remove(i));
        }
        self.design(&columns)?;
        self.available.retain(|j| !remaining.contains(j));
        Ok(remaining
            .iter()
            .map(|&j| self.spec.linear.names[j].clone())
            .collect())
    }

    fn fit(&mut self, columns: &[usize]) -> Result<LinearFit> {
        self.charge(columns.len())?;
        let mut linear_spec = self.spec.linear.clone();
        linear_spec.names = columns
            .iter()
            .map(|&j| self.spec.linear.names[j].clone())
            .collect();
        let x = self.matrix(columns);
        linear(&x, &self.spec.y, &linear_spec)
    }

    fn evaluate(&mut self, mut columns: Vec<usize>, step: usize) -> Result<(usize, Option<usize>)> {
        columns.sort_unstable();
        self.space = self.space.saturating_add(columns.len().saturating_add(16));
        check_workspace(self.space)?;
        let mut largest_p = None;
        let mut remove = None;
        let score = match self.spec.method {
            SearchMethod::Fixed => None,
            SearchMethod::GeneralToSpecific { cutoff } => {
                let fit = self.fit(&columns)?;
                let offset = usize::from(self.spec.linear.intercept);
                for (i, &j) in columns.iter().enumerate() {
                    if self.forced.contains(&j) {
                        continue;
                    }
                    let p = fit.p_values[i + offset].ok_or_else(|| {
                        Error::Validation("Elimination requires defined optional-term tests".into())
                    })?;
                    if largest_p.is_none_or(|prior| p > prior) {
                        largest_p = Some(p);
                        remove = (p > cutoff).then_some(j);
                    }
                }
                None
            }
            _ => {
                let fit = self.fit(&columns)?;
                if fit.negligible_residuals {
                    return Err(Error::Validation(
                        "Gaussian model search requires resolved residual variation".into(),
                    ));
                }
                let rss = weighted_rss(&fit, &self.spec.linear)?;
                Some(self.spec.criterion.score(
                    rss,
                    fit.n_obs,
                    fit.rank,
                    self.available.len(),
                    columns.len() - self.forced.len(),
                )?)
            }
        };
        let idx = self.history.len();
        self.history.push(SearchStep {
            step,
            columns,
            score,
            largest_p,
            accepted: false,
        });
        Ok((idx, remove))
    }

    fn improves(&self, i: usize, prior: usize) -> bool {
        match (self.history[i].score, self.history[prior].score) {
            (Some(x), Some(y)) => x < y - 32. * f64::EPSILON * (1. + y.abs()),
            _ => false,
        }
    }

    fn select(&mut self) -> Result<usize> {
        use SearchMethod::*;
        let method = self.spec.method;
        if matches!(method, BestSubset) {
            let count = 1usize
                .checked_shl(self.available.len() as u32)
                .ok_or_else(|| {
                    Error::Validation("Too many optional columns for subset enumeration".into())
                })?;
            check_workspace(
                count.saturating_mul(16 + self.available.len() / 2 + self.forced.len()),
            )?;
            check_work(
                count.saturating_mul(self.spec.y.len()).saturating_mul(
                    (1 + self.forced.len() + self.available.len() / 2).saturating_pow(2),
                ),
                "Best-subset search",
            )?;
            let mut best = 0;
            for mask in 0..count {
                let mut cols = self.forced.clone();
                cols.extend(
                    self.available
                        .iter()
                        .enumerate()
                        .filter_map(|(bit, &j)| (mask & (1 << bit) != 0).then_some(j)),
                );
                let (i, _) = self.evaluate(cols, 0)?;
                if self.improves(i, best) {
                    best = i;
                }
            }
            self.history[best].accepted = true;
            return Ok(best);
        }
        let mut cols = self.forced.clone();
        if !matches!(method, Forward | Bidirectional) {
            cols.extend(&self.available);
        }
        let (mut current, mut remove) = self.evaluate(cols, 0)?;
        self.history[current].accepted = true;
        loop {
            let step = self.history[current].step + 1;
            let mut best = current;
            if matches!(method, GeneralToSpecific { .. } | Fixed) {
                if let Some(j) = remove {
                    let mut cols = self.history[current].columns.clone();
                    cols.retain(|&c| c != j);
                    (best, remove) = self.evaluate(cols, step)?;
                }
            } else {
                for i in 0..self.available.len() {
                    let j = self.available[i];
                    let mut cols = self.history[current].columns.clone();
                    match cols.binary_search(&j) {
                        Ok(pos) if !matches!(method, Forward) => {
                            cols.remove(pos);
                        }
                        Err(_) if !matches!(method, Backward) => cols.push(j),
                        _ => continue,
                    }
                    let (idx, _) = self.evaluate(cols, step)?;
                    if self.improves(idx, best) {
                        best = idx;
                    }
                }
            }
            if best == current {
                return Ok(current);
            }
            self.history[best].accepted = true;
            current = best;
        }
    }

    fn vif(&mut self, columns: &[usize]) -> Result<Vec<f64>> {
        columns
            .iter()
            .map(|&j| {
                if columns.len() == 1 {
                    return Ok(1.);
                }
                let others: Vec<_> = columns.iter().copied().filter(|&c| c != j).collect();
                let design = self.design(&others)?;
                let fraction = self.residual_fraction(&design, j)?;
                ensure_finite_computation(
                    1. / powi(fraction.min(1.), 2),
                    "Unresolved slope variance inflation",
                )
            })
            .collect()
    }
}

fn weight_scale(spec: &LinearSpec) -> f64 {
    spec.weights.as_deref().map_or(1., crate::max_abs)
}

fn weighted_rss(fit: &LinearFit, spec: &LinearSpec) -> Result<f64> {
    let Some(weights) = &spec.weights else {
        return Ok(fit.rss);
    };
    let scale = weight_scale(spec);
    neumaier_sum(
        fit.residuals
            .iter()
            .zip(weights)
            .map(|(r, w)| powi((w / scale).sqrt() * r, 2)),
    )
}

impl ModelSearchFit {
    fn influence(&mut self, spec: &LinearSpec) -> Result<()> {
        let fit = &self.fit;
        let leverage = fit
            .leverage
            .as_ref()
            .ok_or_else(|| Error::Computation("Missing linear leverage".into()))?;
        let rss = weighted_rss(fit, spec)?;
        let scale = weight_scale(spec);
        for (i, (&h, &r)) in leverage.iter().zip(&fit.residuals).enumerate() {
            let complement = 1. - h;
            let deleted = if complement > 16. * f64::EPSILON * fit.n_obs as f64 {
                Some(ensure_finite_computation(
                    r / complement,
                    "Unrepresentable deleted residual",
                )?)
            } else {
                None
            };
            let mut student = None;
            let mut dffits = None;
            if deleted.is_some() && fit.residual_df > 1 && !fit.negligible_residuals {
                let w = spec.weights.as_ref().map_or(1., |ws| ws[i] / scale);
                let adjusted = w.sqrt() * r / complement.sqrt();
                let reduced = rss - adjusted * adjusted;
                if reduced > 64. * f64::EPSILON * rss {
                    let t = adjusted / (reduced / (fit.residual_df - 1) as f64).sqrt();
                    student = Some(ensure_finite_computation(
                        t,
                        "Unrepresentable studentized residual",
                    )?);
                    dffits = Some(ensure_finite_computation(
                        t * (h / complement).sqrt(),
                        "Unrepresentable DFFITS",
                    )?);
                }
            }
            self.deleted_residuals.push(deleted);
            self.studentized.push(student);
            self.dffits.push(dffits);
        }
        Ok(())
    }
}

/// Select a linear model and diagnose the retained design.
///
/// Pivoting successively maximizes the fractional weighted norm that remains
/// after projecting out retained columns, starting with the forced design.
/// The final design must pass the same strict SVD rank check as linear.
/// Weighted Gaussian scores use inverse-variance weights divided by their maximum.
/// Conventional intervals do not account for selection.
///
/// # Arguments
///
/// * `spec` - In [`crate::ModelSearchSpec`], supply one finite predictor row per response,
///   with columns in `linear.names` order and no constant column. Keep units, weights and
///   the estimation sample fixed across candidates. Name any slopes to retain throughout.
///   Searches through the origin require at least one forced slope. Choose the fixed policy
///   for an exact fit, or select a subset method and its criterion or elimination cutoff.
///
/// # Returns
///
/// A [`crate::ModelSearchFit`] containing the selected linear fit, evaluated subsets,
/// alias exclusions and retained-design diagnostics. Variance inflation follows retained
/// slopes. Deletion metrics follow input rows and may be absent for individual
/// observations.
///
/// # Errors
///
/// Rejects malformed data, unknown or aliased required terms, undefined
/// selection statistics, unavailable covariance estimates and excessive work.
///
/// # References
///
/// * Chen and Chen (2008), [Extended Bayesian Information Criteria for Model Selection with
///   Large Model Spaces](https://doi.org/10.1093/biomet/asn034). Only the optional slopes enter
///   the additional model-count penalty.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     Covariance, LinearSpec, ModelSearchSpec, SearchCriterion, SearchMethod, model_search,
/// };
///
/// let linear = LinearSpec {
///     names: vec!["orders".into()], intercept: true,
///     covariance: Covariance::Classical, level: 0.95, periods: None,
///     weights: None, clusters: None, other_clusters: None,
/// };
/// let result = model_search(&ModelSearchSpec {
///     x: vec![vec![-2.], vec![-1.], vec![0.], vec![1.], vec![2.]],
///     y: vec![0., 0., 2., 3., 5.], linear, method: SearchMethod::BestSubset,
///     criterion: SearchCriterion::Bic, forced: vec![], omit_aliases: false,
/// })?;
/// assert_eq!(result.history.len(), 2);
/// assert!(result.history[result.selected].accepted);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn model_search(spec: &ModelSearchSpec) -> Result<ModelSearchFit> {
    let n = spec.y.len();
    let p = spec.linear.names.len();
    check_names(&spec.linear.names, spec.linear.intercept)?;
    check_names(&spec.forced, spec.linear.intercept)?;
    check_finite(spec.x.iter().flatten().chain(&spec.y))?;
    spec.criterion.validate()?;
    if spec.x.len() != n
        || n == 0
        || spec.x.iter().any(|row| row.len() != p)
        || (!spec.linear.intercept
            && spec.forced.is_empty()
            && !matches!(spec.method, SearchMethod::Fixed))
        || matches!(spec.method,SearchMethod::GeneralToSpecific{cutoff} if !(cutoff > 0. && cutoff < 1.))
    {
        return Err(Error::Validation("Require aligned design, valid test cutoff and a nonempty base for through-origin searches".into()));
    }
    let space = n.saturating_mul(p.saturating_add(1)).saturating_mul(16);
    check_workspace(space)?;
    check_work(n.saturating_mul(p).saturating_mul(p), "Model search design")?;
    let forced = spec
        .forced
        .iter()
        .map(|name| {
            spec.linear
                .names
                .iter()
                .position(|s| s == name)
                .ok_or_else(|| Error::Validation(format!("Unknown forced slope {name}")))
        })
        .collect::<Result<Vec<_>>>()?;
    let available = (0..p).filter(|j| !forced.contains(j)).collect();
    let mut search = Search {
        spec,
        forced,
        available,
        history: vec![],
        work: 0,
        space,
    };
    let omitted = search.screen()?;
    let selected = search.select()?;
    let columns = search.history[selected].columns.clone();
    let mut fit = search.fit(&columns)?;
    if !matches!(spec.method, SearchMethod::Fixed) {
        fit.warnings.push(SELECTION_WARNING.into());
    }
    let vif = search.vif(&columns)?;
    let mut result = ModelSearchFit {
        fit,
        forced: spec.forced.clone(),
        omitted,
        history: search.history,
        selected,
        vif,
        deleted_residuals: vec![],
        studentized: vec![],
        dffits: vec![],
    };
    result.influence(&spec.linear)?;
    Ok(result)
}
