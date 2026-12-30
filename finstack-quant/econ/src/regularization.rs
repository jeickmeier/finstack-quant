//! Ordered validation and standardized Gaussian elastic-net paths.
//! Coordinate updates follow Friedman, Hastie and Tibshirani (2010),
//! <https://doi.org/10.18637/jss.v033.i01>. We leave y in original units.
//!
//! Use [`crate::folds()`] to inspect what was observable at each decision.
//! [`crate::penalized()`] learns each candidate separately inside each training set
//! before scoring it. [`crate::penalty_path()`] also supports assigned folds, adaptive
//! penalties and information criteria.

use crate::{
    Covariance, LinearFit, LinearSpec, SearchCriterion, check_names, check_workspace,
    model_search::SELECTION_WARNING, scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::pow,
        stats::mean,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A decision with predictors frozen at issuance and a subsequently measured outcome.
///
/// Use a common period grid for all entities. A revised value belongs to the release
/// period of that revision. The caller supplies the vintage for each row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoldRow {
    /// Stable issuer or series label, unique in combination with period.
    pub entity: String,
    /// Decision period on a consecutive integer grid.
    pub period: i32,
    /// Last period covered by the outcome, at or after the decision.
    pub through: i32,
    /// First period the supplied vintage could be used, at or after through. Null if pending.
    pub available: Option<i32>,
}

/// Walk-forward schedule on one common integer period grid.
///
/// Only the training cutoff includes the embargo. Validation uses labels released
/// through `as_of` even if the outcome was unavailable when the forecast was issued.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoldsSpec {
    /// At least one decision row, in any order. Each entity and decision-period pair
    /// must be unique. All returned indices refer to this order.
    pub rows: Vec<FoldRow>,
    /// Strictly increasing validation periods up to and including `as_of`. An empty list
    /// skips validation.
    pub origins: Vec<i32>,
    /// Inclusive cutoff for scoring validation outcomes and fitting the final model.
    pub as_of: i32,
    /// Positive number of grid periods ending at each training cutoff. `None` includes
    /// the full available history.
    #[serde(default)]
    pub window: Option<u32>,
    /// Number of grid periods to embargo, default zero. Each training cutoff is `origin
    /// - 1 - gap`. The final refit uses `as_of` without this embargo.
    #[serde(default)]
    pub gap: u32,
    /// Distinct issuers in the data reserved for external testing. Excluded from estimation and tuning.
    #[serde(default)]
    pub holdouts: Vec<String>,
}

/// One fold of original zero-based row indices in source order.
///
/// Holdouts and rows older than the training window are omitted from these lists. Use
/// the same indices to slice predictors and responses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeFold {
    /// Decision period for all validation rows.
    pub origin: i32,
    /// Last allowed training release, equal to origin − 1 − gap.
    pub cutoff: i32,
    /// Eligible observations inside the training window.
    pub training: Vec<usize>,
    /// Prior rows excluded for embargo, overlapping outcome or late publication, within the window.
    pub purged: Vec<usize>,
    /// Rows at origin with labels released by as_of.
    pub validation: Vec<usize>,
    /// Rows at origin whose labels remain unavailable at as_of.
    pub pending: Vec<usize>,
}

/// Training and scoring partitions with issuer holdouts isolated throughout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoldsFit {
    /// One partition per requested origin in increasing date order. Empty for a
    /// refit-only schedule.
    pub folds: Vec<TimeFold>,
    /// Final estimation rows inside the window ending at as_of, without a validation embargo.
    pub refit: Vec<usize>,
    /// All reserved issuer rows, regardless of maturity.
    pub holdout: Vec<usize>,
}

fn in_window(period: i32, cutoff: i32, window: Option<u32>) -> bool {
    window.is_none_or(|width| i64::from(cutoff) - i64::from(period) < i64::from(width))
}

fn fold_space(spec: &FoldsSpec) -> usize {
    let n = spec.rows.len();
    // Four vectors per date hold disjoint subsets of the source indices.
    n.saturating_mul(16).saturating_add(
        spec.origins
            .len()
            .saturating_mul(n.saturating_mul(2).saturating_add(32)),
    )
}

/// Partition dated observations into purged validation folds and a final training sample.
///
/// # Arguments
///
/// * `spec` - Build a [`crate::FoldsSpec`] on a common integer grid with one row per entity
///   and decision period. Set `available` to the first usable release of the outcome vintage
///   or use `None` while pending. Supply strictly increasing validation origins through
///   `as_of`, or none for the final partition alone. The gap delays training eligibility.
///   Holdout issuers never enter training or validation.
///
/// # Returns
///
/// A [`crate::FoldsFit`] with one partition per origin and separate final estimation and
/// issuer holdout indices. Each list uses zero-based input positions, including when the
/// rows arrived out of order. Inspect empty training and validation lists before
/// fitting.
///
/// # Errors
///
/// Rejects ambiguous entity-period keys, inconsistent release dates, invalid
/// windows or cutoffs and excessive workspace. Empty partitions remain visible.
///
/// # References
///
/// * Hyndman and Athanasopoulos (2021), [Forecasting: Principles and Practice, 3rd
///   ed.](https://otexts.com/fpp3/). Econ adds explicit release cutoffs, an embargo and issuer
///   holdouts to rolling-origin validation.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{folds, FoldRow, FoldsSpec};
///
/// let partitions = folds(&FoldsSpec {
///     rows: vec![
///         FoldRow { entity: "A".into(), period: 1, through: 1, available: Some(1) },
///         FoldRow { entity: "A".into(), period: 2, through: 3, available: Some(4) },
///         FoldRow { entity: "A".into(), period: 3, through: 4, available: Some(4) },
///     ],
///     origins: vec![3], as_of: 4, window: None, gap: 0, holdouts: vec![],
/// })?;
/// let fold = &partitions.folds[0];
/// assert_eq!(fold.training, [0]);
/// assert_eq!(fold.purged, [1]);
/// assert_eq!(fold.validation, [2]);
/// assert_eq!(partitions.refit, [0, 1, 2]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn folds(spec: &FoldsSpec) -> Result<FoldsFit> {
    let n = spec.rows.len();
    check_workspace(fold_space(spec))?;
    if n == 0
        || spec.window == Some(0)
        || spec.holdouts.len() > n
        || spec.origins.windows(2).any(|w| w[0] >= w[1])
        || spec.origins.last().is_some_and(|&t| t > spec.as_of)
    {
        return Err(Error::Validation(
            "Require rows, positive window and increasing validation origins through as_of".into(),
        ));
    }
    check_names(&spec.holdouts, false)?;
    let reserved: BTreeSet<_> = spec.holdouts.iter().collect();
    let mut seen = BTreeSet::new();
    let mut holdout = Vec::new();
    let mut refit = Vec::new();
    let mut candidates = Vec::new();
    for (i, row) in spec.rows.iter().enumerate() {
        if row.entity.trim().is_empty()
            || !seen.insert((&row.entity, row.period))
            || row.through < row.period
            || row.available.is_some_and(|a| a < row.through)
        {
            return Err(Error::Validation(
                "Require unique nonempty entity-period keys and period <= through <= available"
                    .into(),
            ));
        }
        if reserved.contains(&row.entity) {
            holdout.push(i);
        } else {
            let mature = row.available.is_some_and(|a| a <= spec.as_of);
            if mature && in_window(row.period, spec.as_of, spec.window) {
                refit.push(i);
            }
            candidates.push((i, row, mature));
        }
    }
    for entity in reserved {
        if seen
            .range((entity, i32::MIN)..=(entity, i32::MAX))
            .next()
            .is_none()
        {
            return Err(Error::Validation(format!(
                "Holdout issuer {entity} missing from fold rows"
            )));
        }
    }
    let mut folds = Vec::with_capacity(spec.origins.len());
    for &origin in &spec.origins {
        let cutoff = i32::try_from(i64::from(origin) - 1 - i64::from(spec.gap))
            .map_err(|_| Error::Validation("Fold cutoff precedes the period grid".into()))?;
        let mut fold = TimeFold {
            origin,
            cutoff,
            training: vec![],
            purged: vec![],
            validation: vec![],
            pending: vec![],
        };
        for &(i, row, mature) in &candidates {
            if row.period == origin {
                if mature {
                    fold.validation.push(i);
                } else {
                    fold.pending.push(i);
                }
            } else if row.period < origin && in_window(row.period, cutoff, spec.window) {
                if row.available.is_some_and(|a| a <= cutoff) {
                    fold.training.push(i);
                } else {
                    fold.purged.push(i);
                }
            }
        }
        folds.push(fold);
    }
    Ok(FoldsFit {
        folds,
        refit,
        holdout,
    })
}

/// Gaussian penalized regression using a descending penalty path.
///
/// Rows in `x`, `y` and `splits.rows` must match, including holdouts and pending
/// outcomes. Include at least one slope. The estimator supplies the constant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenalizedSpec {
    /// Frozen decision dates and label availability in matrix row order.
    pub splits: FoldsSpec,
    /// Predictor labels in column order, excluding the fitted constant.
    pub names: Vec<String>,
    /// Predictors available at each decision, one row per split record in `names` order.
    /// Use finite original units and represent missing cells with `None`.
    pub x: Vec<Vec<Option<f64>>>,
    /// One response per split record in the original outcome units. Every row used for
    /// training, validation or final fitting needs a finite value. Other outcomes may be
    /// missing.
    pub y: Vec<Option<f64>>,
    /// Penalty mixture. Zero gives ridge, one gives lasso, intermediate values give elastic net.
    pub alpha: f64,
    /// Strictly decreasing positive penalties on standardized slopes, with unscaled responses.
    pub lambdas: Vec<f64>,
    /// Fill missing predictors from observed training-column means. Each training column
    /// needs at least one observed value. Defaults to false, requiring complete
    /// predictors on the rows used.
    #[serde(default)]
    pub impute: bool,
}

/// Original-unit coefficients and the optional training-only imputation rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenaltyModel {
    /// Distinct predictor labels in slope order.
    pub names: Vec<String>,
    /// Unpenalized constant in original response units.
    pub intercept: f64,
    /// Slopes per original unit of each named predictor.
    pub coefficients: Vec<f64>,
    /// Column means in training units, present only when imputation was requested.
    pub imputation: Option<Vec<f64>>,
}

/// One point of the penalty path fitted on the final training rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenaltyCandidate {
    /// Positive regularization strength.
    pub lambda: f64,
    /// Original-unit slopes on the final training window.
    pub coefficients: Vec<f64>,
    /// Original-unit fitted intercept.
    pub intercept: f64,
    /// Half training MSE plus the penalty on standardized slopes.
    pub objective: f64,
    /// Maximum absolute free intercept or standardized slope optimality violation.
    pub kkt_error: f64,
    /// Coordinate sweeps to convergence, warm-started along the path.
    pub iterations: usize,
    /// One validation MSE per origin or sorted explicit label, in squared response
    /// units. Empty for a path fitted without validation.
    pub fold_mse: Vec<f64>,
    /// Equal-fold average validation error. Absent without validation.
    pub validation_mse: Option<f64>,
}

/// Cross-validation scores, final coefficients and their exact data partitions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenalizedFit {
    /// Final training and tuning row evidence.
    pub splits: FoldsFit,
    /// Penalties and estimates in decreasing penalty order.
    pub path: Vec<PenaltyCandidate>,
    /// Zero-based path index minimizing validation MSE or the requested criterion, preferring stronger penalties on ties.
    pub selected: usize,
    /// Selected coefficients for prediction.
    pub model: PenaltyModel,
}

/// Apply a fitted penalized model to new observation-major rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictPenalizedSpec {
    /// Selected model from `PenalizedFit.model`, including its fitted intercept and any
    /// training means.
    pub model: PenaltyModel,
    /// New predictor labels in exactly the training order.
    pub names: Vec<String>,
    /// New rows in original predictor units. Nulls require fitted imputation means.
    pub x: Vec<Vec<Option<f64>>>,
}

/// Penalized conditional means without post-selection standard errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictPenalizedFit {
    /// Predicted responses in original units and input row order.
    pub mean: Vec<f64>,
}

fn predict_row(
    row: &[Option<f64>],
    intercept: f64,
    coefficients: &[f64],
    means: Option<&[f64]>,
) -> Result<f64> {
    if row.len() != coefficients.len() {
        return Err(Error::Validation(
            "Prediction row must match the fitted column count".into(),
        ));
    }
    let mut value = NeumaierAccumulator::new();
    value.add(intercept)?;
    for (j, x) in row.iter().enumerate() {
        let v = x.or_else(|| means.map(|m| m[j])).ok_or_else(|| {
            Error::Validation("Missing predictor without fitted imputation".into())
        })?;
        value.add(v * coefficients[j])?;
    }
    value.get_total()
}

/// Predict conditional means in the original units from a selected penalized fit.
///
/// The example in [`crate::penalized()`] uses one fitted model to predict
/// both a complete row and a row with a missing predictor.
///
/// # Arguments
///
/// * `spec` - Use [`crate::PredictPenalizedSpec`] with the selected model from
///   [`crate::penalized()`] or [`crate::penalty_path()`]. Supply one or more rows in
///   original predictor units, with labels in the exact fitted order. Exclude the fitted
///   intercept. Missing entries require the training means stored by an imputation-enabled
///   fit.
///
/// # Returns
///
/// One conditional mean in response units per input row, in supplied order. Missing
/// cells use the saved training means when present. Prediction leaves those means
/// unchanged.
///
/// # Errors
///
/// Rejects malformed model dimensions, incompatible predictor rows and nonfinite arithmetic.
pub fn predict_penalized(spec: &PredictPenalizedSpec) -> Result<PredictPenalizedFit> {
    let m = &spec.model;
    check_names(&m.names, true)?;
    check_workspace(spec.x.len())?;
    if spec.names != m.names
        || m.names.is_empty()
        || spec.x.is_empty()
        || m.coefficients.len() != m.names.len()
        || !m.intercept.is_finite()
        || m.coefficients.iter().any(|b| !b.is_finite())
        || m.imputation
            .as_ref()
            .is_some_and(|v| v.len() != m.names.len() || v.iter().any(|x| !x.is_finite()))
    {
        return Err(Error::Validation(
            "Invalid fitted coefficients, prediction names or imputation means".into(),
        ));
    }
    let mean = spec
        .x
        .iter()
        .map(|row| predict_row(row, m.intercept, &m.coefficients, m.imputation.as_deref()))
        .collect::<Result<_>>()?;
    Ok(PredictPenalizedFit { mean })
}

fn label(spec: &PenalizedSpec, i: usize) -> Result<f64> {
    spec.y[i].ok_or_else(|| Error::Validation(format!("Missing outcome for eligible row {i}")))
}

struct Column {
    values: Vec<f64>,
    center: f64,
    scale: f64,
    norm: f64,
    l1_factor: f64,
}

fn product_mean(a: &[f64], b: &[f64]) -> Result<f64> {
    scaled_dot(a, b).map(|sum| sum / a.len() as f64)
}

impl Column {
    fn from_rows(spec: &PenalizedSpec, rows: &[usize], j: usize) -> Result<Self> {
        let mut values: Vec<_> = rows.iter().filter_map(|&i| spec.x[i][j]).collect();
        let center = mean(&values)?.ok_or_else(|| {
            Error::Validation(format!(
                "Training column {} is completely missing",
                spec.names[j]
            ))
        })?;
        if values.len() < rows.len() {
            if !spec.impute {
                return Err(Error::Validation(
                    "Missing training predictor without imputation".into(),
                ));
            }
            values = rows
                .iter()
                .map(|&i| spec.x[i][j].unwrap_or(center))
                .collect();
        }
        // If the extrema overlap at source precision, standardizing would
        // promote rounding noise (e.g. 0.1 + 0.2 vs 0.3) to a unit signal.
        let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if hi - lo <= f64::EPSILON * hi.abs() + f64::EPSILON * lo.abs() + f64::from_bits(2) {
            values.fill(0.0);
            return Ok(Self {
                values,
                center,
                scale: 1.0,
                norm: 0.0,
                l1_factor: 1.,
            });
        }
        // This shared kernel subtracts a training anchor before centering.
        // Retain the original observed-row mean for imputing future rows.
        let Standardized { values, scale, .. } = Standardized::new(&values)?;
        let norm = product_mean(&values, &values)?;
        Ok(Self {
            values,
            center,
            scale,
            norm,
            l1_factor: 1.,
        })
    }
}

fn convergence_error() -> Error {
    Error::Computation("Elastic-net path failed to reach a finite optimum".into())
}

fn export_error() -> Error {
    Error::Computation(
        "Elastic-net coefficients cannot reproduce the fitted model in original units".into(),
    )
}

// Include the free intercept score alongside the standardized slope KKT
// conditions. Also evaluate these on errors from the exported raw model.
fn optimality(columns: &[Column], b: &[f64], residual: &[f64], l1: f64, l2: f64) -> Result<f64> {
    let mut kkt = mean(residual)?.ok_or_else(convergence_error)?.abs();
    for (column, &slope) in columns.iter().zip(b.iter()) {
        let l1 = l1 * column.l1_factor;
        let score = product_mean(&column.values, residual)? - l2 * slope;
        let violation = if slope == 0. {
            (score.abs() - l1).max(0.)
        } else {
            (score - l1 * slope.signum()).abs()
        };
        kkt = kkt.max(violation);
    }
    Ok(kkt)
}

const MAX_SWEEPS: usize = 10_000;

fn charge_sweep(work: &mut usize, elements: usize) -> Result<()> {
    *work = work.saturating_add(elements);
    crate::check_work(*work, "Elastic-net path")
}

// Minimize ||y - Zb||²/(2n) + l1 ||Wb||₁ + l2 ||b||²/2. Rebuild residuals
// from the current coefficients for the stopping test to avoid incremental drift.
fn coordinate_descent(
    columns: &[Column],
    y: &[f64],
    b: &mut [f64],
    l1: f64,
    l2: f64,
    work: &mut usize,
) -> Result<(usize, f64, f64)> {
    let tolerance = 1e-10 * crate::checks::max_abs(y);
    let sweep_cost = columns.len().saturating_mul(y.len());
    let mut residual = vec![0.; y.len()];
    for iteration in 0..=MAX_SWEEPS {
        charge_sweep(work, sweep_cost)?;
        residual.copy_from_slice(y);
        let mut penalty = 0.;
        for (column, &slope) in columns.iter().zip(b.iter()) {
            for (r, &x) in residual.iter_mut().zip(&column.values) {
                *r -= slope * x;
            }
            penalty += l1 * column.l1_factor * slope.abs() + 0.5 * l2 * slope * slope;
        }
        let kkt = optimality(columns, b, &residual, l1, l2)?;
        if kkt <= tolerance {
            let objective = 0.5 * product_mean(&residual, &residual)? + penalty;
            if !objective.is_finite() {
                return Err(convergence_error());
            }
            return Ok((iteration, objective, kkt));
        }
        for (column, slope) in columns.iter().zip(b.iter_mut()) {
            if column.norm == 0. {
                continue;
            }
            let partial = product_mean(&column.values, &residual)? + column.norm * *slope;
            let next = partial.signum() * (partial.abs() - l1 * column.l1_factor).max(0.)
                / (column.norm + l2);
            if !next.is_finite() {
                return Err(convergence_error());
            }
            let change = next - *slope;
            *slope = next;
            for (r, &x) in residual.iter_mut().zip(&column.values) {
                *r -= change * x;
            }
        }
    }
    Err(convergence_error())
}

struct TrainingPath {
    path: Vec<PenaltyCandidate>,
    imputation: Option<Vec<f64>>,
    adaptive_weights: Option<Vec<f64>>,
}

fn path_on_rows(
    spec: &PenalizedSpec,
    rows: &[usize],
    work: &mut usize,
    adaptive: Option<AdaptivePenalty>,
) -> Result<TrainingPath> {
    if rows.len() < 2 {
        return Err(Error::Validation(
            "Each training sample needs at least two outcomes".into(),
        ));
    }
    let mut columns = (0..spec.names.len())
        .map(|j| Column::from_rows(spec, rows, j))
        .collect::<Result<Vec<_>>>()?;
    let mut y = rows
        .iter()
        .map(|&i| label(spec, i))
        .collect::<Result<Vec<_>>>()?;
    let anchor = y[0];
    for v in &mut y {
        *v -= anchor;
    }
    let offset = mean(&y)?.ok_or_else(convergence_error)?;
    for v in &mut y {
        *v -= offset;
    }
    let center = anchor + offset;
    let tolerance = 1e-10 * crate::checks::max_abs(&y);
    let imputation = spec
        .impute
        .then(|| columns.iter().map(|c| c.center).collect::<Vec<_>>());
    let mut slopes = vec![0.0; columns.len()];
    let adaptive_weights = if let Some(pilot) = adaptive {
        coordinate_descent(&columns, &y, &mut slopes, 0., pilot.lambda, work)?;
        for (column, slope) in columns.iter_mut().zip(&slopes) {
            let weight = pow(slope.abs().max(pilot.floor), -pilot.gamma);
            if !weight.is_finite()
                || weight <= 0.
                || !(spec.lambdas[0] * spec.alpha * weight).is_finite()
            {
                return Err(Error::Computation(
                    "Unrepresentable adaptive L1 penalty".into(),
                ));
            }
            column.l1_factor = weight;
        }
        slopes.fill(0.);
        Some(columns.iter().map(|column| column.l1_factor).collect())
    } else {
        None
    };
    let mut path = Vec::with_capacity(spec.lambdas.len());
    for &lambda in &spec.lambdas {
        let l1 = lambda * spec.alpha;
        let l2 = lambda * (1. - spec.alpha);
        let (iterations, objective, kkt_error) =
            coordinate_descent(&columns, &y, &mut slopes, l1, l2, work)?;
        let coefficients: Vec<_> = slopes
            .iter()
            .zip(&columns)
            .map(|(b, c)| b / c.scale)
            .collect();
        let intercept = neumaier_sum(
            std::iter::once(center).chain(
                coefficients
                    .iter()
                    .zip(&columns)
                    .map(|(b, c)| -b * c.center),
            ),
        )?;
        // A converged standardized model can lose its signal to cancellation
        // in original units. Verify the very prediction path callers receive.
        let mut residuals = Vec::with_capacity(rows.len());
        for (r, &i) in rows.iter().enumerate() {
            let raw = predict_row(&spec.x[i], intercept, &coefficients, imputation.as_deref())?;
            let fitted = neumaier_sum(columns.iter().zip(&slopes).map(|(c, b)| c.values[r] * b))?;
            let residual = label(spec, i)? - raw;
            if (residual - (y[r] - fitted)).abs() > tolerance {
                return Err(export_error());
            }
            residuals.push(residual);
        }
        let kkt_error = kkt_error.max(optimality(&columns, &slopes, &residuals, l1, l2)?);
        if kkt_error > tolerance {
            return Err(export_error());
        }
        path.push(PenaltyCandidate {
            lambda,
            coefficients,
            intercept,
            objective,
            kkt_error,
            iterations,
            fold_mse: vec![],
            validation_mse: None,
        });
    }
    Ok(TrainingPath {
        path,
        imputation,
        adaptive_weights,
    })
}

/// Fit a Gaussian ridge, lasso or elastic-net path with walk-forward penalty selection.
///
/// Center y and standardize predictors by their training population deviation
/// after optional mean imputation. Each fit minimizes half the mean squared
/// error plus lambda times alpha times the L1 norm and lambda times (1−alpha)
/// times half the squared L2 norm of standardized slopes. The constant is free.
/// Predictors constant at source precision get zero slope. Serial and post-selection uncertainty
/// are outside this fit.
///
/// # Arguments
///
/// * `spec` - In [`crate::PenalizedSpec`], align each predictor row and response with the
///   corresponding decision and release record. Set `alpha` in `[0, 1]` and supply strictly
///   decreasing positive penalties. A single fixed penalty needs no validation origins. For
///   tuning, each training set needs at least two outcomes and every validation date needs a
///   released outcome. Selection gives equal weight to each date’s MSE.
///
/// # Returns
///
/// A [`crate::PenalizedFit`] with validation errors and final-window estimates in
/// decreasing penalty order. `selected` indexes the winning candidate. Pass `model` to
/// [`crate::predict_penalized()`] for new rows.
///
/// # Errors
///
/// Rejects invalid dimensions, labels, missing inputs, empty partitions,
/// nonpositive penalties, nonconvergence and nonfinite calculations.
///
/// # References
///
/// * Friedman, Hastie and Tibshirani (2010), [Regularization Paths for Generalized Linear
///   Models via Coordinate Descent](https://doi.org/10.18637/jss.v033.i01). The Gaussian path
///   standardizes predictors within each training sample and keeps the response in its original
///   units.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     FoldRow, FoldsSpec, PenalizedSpec, PredictPenalizedSpec, penalized, predict_penalized,
/// };
///
/// let splits = FoldsSpec {
///     rows: vec![
///         FoldRow { entity: "A".into(), period: 1, through: 1, available: Some(1) },
///         FoldRow { entity: "A".into(), period: 2, through: 2, available: Some(2) },
///         FoldRow { entity: "A".into(), period: 3, through: 3, available: Some(3) },
///     ],
///     origins: vec![], as_of: 3, window: None, gap: 0, holdouts: vec![],
/// };
/// let fit = penalized(&PenalizedSpec {
///     splits, names: vec!["orders".into()],
///     x: vec![vec![Some(1.)], vec![Some(2.)], vec![Some(3.)]],
///     y: vec![Some(3.), Some(4.), Some(6.)],
///     alpha: 0., lambdas: vec![0.1], impute: true,
/// })?;
/// assert_eq!(fit.path[0].validation_mse, None);
/// let prediction = predict_penalized(&PredictPenalizedSpec {
///     model: fit.model, names: vec!["orders".into()], x: vec![vec![Some(4.)], vec![None]],
/// })?;
/// assert_eq!(prediction.mean.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn penalized(spec: &PenalizedSpec) -> Result<PenalizedFit> {
    Ok(run_path(spec, None)?.fit)
}

/// Adaptive L1 weights from a separately estimated within-training-sample ridge model.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdaptivePenalty {
    /// Positive ridge strength under the same half-mean-squared-error convention.
    pub lambda: f64,
    /// Positive exponent on inverse absolute pilot slopes.
    pub gamma: f64,
    /// Positive lower bound on absolute pilot slopes in response units per predictor deviation.
    pub floor: f64,
}

/// Selection and refit options for a standardized Gaussian penalty path.
///
/// Use `fold_ids` only for exchangeable samples. Supplying a criterion gives it
/// precedence over validation MSE even when fold errors are reported.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenaltyPathSpec {
    /// Frozen decision rows, aligned responses, optional imputation, penalty mixture and decreasing grid.
    pub data: PenalizedSpec,
    /// One integer label per input row, with at least two distinct labels among refit
    /// rows. Each label is held out in turn. Requires empty origins and zero gap. `None`
    /// uses the dated partitions.
    #[serde(default)]
    pub fold_ids: Option<Vec<i32>>,
    /// Optional training information score. If absent, use equal-fold MSE or a single
    /// fixed penalty when no validation folds exist.
    #[serde(default)]
    pub criterion: Option<SearchCriterion>,
    /// Optional adaptive weighting of the L1 component. Requires positive alpha.
    #[serde(default)]
    pub adaptive: Option<AdaptivePenalty>,
    /// Also refit classical OLS with the selected nonzero slopes and a constant on the
    /// final training rows. Requires full rank and positive residual degrees of freedom.
    /// Defaults to false.
    #[serde(default)]
    pub post_ols: bool,
}

/// Path results and optional post-selection inference.
///
/// Use `fit.model` for penalized prediction. A requested OLS refit is a separate model
/// on the active predictors and can have different coefficients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PenaltyPathFit {
    /// Path, chosen model, dated partitions and retained row numbers.
    pub fit: PenalizedFit,
    /// Validation origins or sorted explicit labels, in fold_mse order.
    pub fold_labels: Vec<i32>,
    /// Explicit labels in final estimation row order. Absent for ordered schedules.
    pub refit_fold_ids: Option<Vec<i32>>,
    /// Final training L1 multipliers in predictor order when adaptive weighting is enabled.
    pub adaptive_weights: Option<Vec<f64>>,
    /// Information score by penalty, absent if no criterion was requested.
    pub scores: Option<Vec<f64>>,
    /// Classical 95% OLS inference after selection, with original row indices and no selection correction.
    pub post_ols: Option<LinearFit>,
}

/// Estimate a regularization path with ordered or assigned validation folds.
///
/// Each training sample estimates its own imputation, population scales and
/// optional ridge pilot. Adaptive L1 multipliers equal max(|pilot|, floor)
/// raised to minus gamma on standardized predictors. Information criteria
/// count nonzero slopes plus the intercept, a support-size convention that
/// ignores shrinkage of ridge and mixed slopes. EBIC uses
/// all supplied slopes as its model space. Ties favor larger penalties.
///
/// # Arguments
///
/// * `spec` - Start [`crate::PenaltyPathSpec`] with the aligned sample and descending
///   positive grid in [`crate::PenalizedSpec`]. Use dated origins or assign at least two
///   explicit fold labels among refit rows. Explicit folds require no embargo or origins. A
///   requested information criterion takes priority over validation MSE. Without either
///   selection method supply one penalty. Adaptive weighting requires positive `alpha`.
///   Request `post_ols` for a separate refit on nonzero slopes.
///
/// # Returns
///
/// A [`crate::PenaltyPathFit`] containing the selected penalized model and its full
/// path. Match each candidate’s `fold_mse` to `fold_labels`. Scores, pilot weights and
/// classical post-selection inference appear only when requested.
///
/// # Errors
///
/// Rejects malformed grids, invalid or undersized training partitions, empty
/// validation sets, failed convergence, undefined scores or singular OLS refits.
///
/// # References
///
/// * Zou (2006), [The Adaptive Lasso and Its Oracle
///   Properties](https://doi.org/10.1198/016214506000000735). The adaptive option estimates a
///   ridge pilot within each training partition and floors the absolute slopes before
///   inversion.
pub fn penalty_path(spec: &PenaltyPathSpec) -> Result<PenaltyPathFit> {
    run_path(&spec.data, Some(spec))
}

fn post_selection(spec: &PenalizedSpec, rows: &[usize], model: &PenaltyModel) -> Result<LinearFit> {
    let active: Vec<_> = model
        .coefficients
        .iter()
        .enumerate()
        .filter_map(|(j, &b)| (b != 0.).then_some(j))
        .collect();
    let mut x = Vec::with_capacity(rows.len().saturating_mul(active.len()));
    let mut y = Vec::with_capacity(rows.len());
    for &i in rows {
        for &j in &active {
            x.push(
                spec.x[i][j]
                    .or_else(|| model.imputation.as_ref().map(|m| m[j]))
                    .ok_or_else(|| Error::Validation("Missing predictor for OLS refit".into()))?,
            );
        }
        y.push(label(spec, i)?);
    }
    let mut fit = crate::linear(
        &x,
        &y,
        &LinearSpec {
            names: active.iter().map(|&j| model.names[j].clone()).collect(),
            intercept: true,
            covariance: Covariance::Classical,
            level: 0.95,
            weights: None,
            periods: None,
            clusters: None,
            other_clusters: None,
        },
    )?;
    fit.rows = rows.to_vec();
    fit.warnings.push(SELECTION_WARNING.into());
    Ok(fit)
}

fn squared_errors(
    spec: &PenalizedSpec,
    rows: &[usize],
    step: &PenaltyCandidate,
    means: Option<&[f64]>,
) -> Result<Vec<f64>> {
    rows.iter()
        .map(|&i| {
            let estimate = predict_row(&spec.x[i], step.intercept, &step.coefficients, means)?;
            let residual = label(spec, i)? - estimate;
            crate::ensure_finite_computation(
                residual * residual,
                "Elastic-net validation squared residual exceeded finite range",
            )
        })
        .collect()
}

/// Keep the final path for prediction. For each validation fold, recompute the
/// preprocessing and the full path on its training rows, then transfer only the
/// held-out error to the matching penalty on the final path.
fn run_path(spec: &PenalizedSpec, options: Option<&PenaltyPathSpec>) -> Result<PenaltyPathFit> {
    let criterion = options.and_then(|o| o.criterion);
    let adaptive = options.and_then(|o| o.adaptive);
    let ids = options.and_then(|o| o.fold_ids.as_deref());
    if let Some(c) = criterion {
        c.validate()?;
    }
    if let Some(pilot) = adaptive
        && (spec.alpha == 0.
            || [pilot.lambda, pilot.gamma, pilot.floor]
                .iter()
                .any(|&v| v <= 0. || !v.is_finite()))
    {
        return Err(Error::Validation(
            "Adaptive L1 requires positive alpha, ridge strength, exponent and slope floor".into(),
        ));
    }
    let n = spec.splits.rows.len();
    let p = spec.names.len();
    let k = spec.lambdas.len();
    check_names(&spec.names, true)?;
    if p == 0
        || spec.x.len() != n
        || spec.y.len() != n
        || spec
            .x
            .iter()
            .any(|row| row.len() != p || row.iter().flatten().any(|v| !v.is_finite()))
        || spec.y.iter().flatten().any(|v| !v.is_finite())
        || !(0.0..=1.0).contains(&spec.alpha)
        || k == 0
        || spec.lambdas.iter().any(|&l| !l.is_finite() || l <= 0.)
        || spec.lambdas.windows(2).any(|w| w[0] <= w[1])
        || (k > 1 && spec.splits.origins.is_empty() && ids.is_none() && criterion.is_none())
        || ids.is_some_and(|v| {
            v.len() != n || !spec.splits.origins.is_empty() || spec.splits.gap != 0
        })
    {
        return Err(Error::Validation("Require aligned finite data, alpha in [0,1] and decreasing positive lambdas with aligned folds or a selection criterion for multiple penalties".into()));
    }
    let splits = folds(&spec.splits)?;
    let refit_fold_ids: Option<Vec<i32>> =
        ids.map(|labels| splits.refit.iter().map(|&i| labels[i]).collect());
    let fold_labels: Vec<_> = if let Some(labels) = &refit_fold_ids {
        let unique: BTreeSet<_> = labels.iter().copied().collect();
        if unique.len() < 2 {
            return Err(Error::Validation(
                "At least two distinct explicit validation folds required on refit rows".into(),
            ));
        }
        unique.into_iter().collect()
    } else {
        spec.splits.origins.clone()
    };
    let count = fold_labels.len();
    crate::check_work(
        count
            .saturating_add(1)
            .saturating_mul(k)
            .saturating_mul(n)
            .saturating_mul(p),
        "Elastic-net path",
    )?;
    check_workspace(
        fold_space(&spec.splits)
            .saturating_add(n.saturating_mul(p))
            .saturating_add(p.saturating_mul(12))
            .saturating_add(
                k.saturating_mul(p.saturating_add(count).saturating_mul(2).saturating_add(24)),
            ),
    )?;
    let mut work = 0usize;
    let TrainingPath {
        mut path,
        imputation,
        adaptive_weights,
    } = path_on_rows(spec, &splits.refit, &mut work, adaptive)?;
    for (idx, &origin) in fold_labels.iter().enumerate() {
        let assigned: (Vec<usize>, Vec<usize>);
        let (training, validation) = if let Some(labels) = ids {
            assigned = splits
                .refit
                .iter()
                .copied()
                .partition(|&i| labels[i] != origin);
            (&assigned.0, &assigned.1)
        } else {
            let fold = &splits.folds[idx];
            (&fold.training, &fold.validation)
        };
        if validation.is_empty() {
            return Err(Error::Validation(format!(
                "No matured validation observations at {origin}"
            )));
        }
        let fold = path_on_rows(spec, training, &mut work, adaptive)?;
        for (step, score) in fold.path.iter().zip(&mut path) {
            let errors = squared_errors(spec, validation, step, fold.imputation.as_deref())?;
            score.fold_mse.push(
                mean(&errors)
                    .map_err(|error| {
                        Error::Computation(format!("Elastic-net validation MSE failed: {error}"))
                    })?
                    .ok_or_else(convergence_error)?,
            );
        }
    }
    let mut selected = 0;
    let mut best = f64::INFINITY;
    let mut scores = criterion.map(|_| Vec::with_capacity(k));
    for (i, step) in path.iter_mut().enumerate() {
        step.validation_mse = mean(&step.fold_mse).map_err(|error| {
            Error::Computation(format!("Elastic-net validation MSE failed: {error}"))
        })?;
        let value = if let (Some(c), Some(scores)) = (criterion, &mut scores) {
            let rss = neumaier_sum(squared_errors(
                spec,
                &splits.refit,
                step,
                imputation.as_deref(),
            )?)?;
            let active = step.coefficients.iter().filter(|&&b| b != 0.).count();
            let score = c.score(rss, splits.refit.len(), active + 1, p, active)?;
            scores.push(score);
            score
        } else {
            step.validation_mse.unwrap_or_default()
        };
        if value < best {
            selected = i;
            best = value;
        }
    }
    let model = PenaltyModel {
        names: spec.names.clone(),
        intercept: path[selected].intercept,
        coefficients: path[selected].coefficients.clone(),
        imputation,
    };
    let post_ols = options
        .is_some_and(|o| o.post_ols)
        .then(|| post_selection(spec, &splits.refit, &model))
        .transpose()?;
    Ok(PenaltyPathFit {
        fit: PenalizedFit {
            splits,
            path,
            selected,
            model,
        },
        fold_labels,
        refit_fold_ids,
        adaptive_weights,
        scores,
        post_ols,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::regression::{folds_example, penalized_example, predict_penalized_example};

    #[test]
    fn roundoff_in_a_constant_does_not_become_a_predictor() -> Result<()> {
        let mut s = penalized_example();
        s.splits.origins.clear();
        s.lambdas = vec![0.01];
        s.x = (0..8)
            .map(|i| vec![Some(if i < 4 { 0.1 + 0.2 } else { 0.3 })])
            .collect();
        s.y = (0..8).map(|i| Some(f64::from(i >= 4))).collect();
        for alpha in [0., 0.5, 1.] {
            s.alpha = alpha;
            let fit = penalized(&s)?;
            assert_eq!(fit.model.coefficients, [0.]);
            assert_eq!(fit.model.intercept, 0.5);
            let output = predict_penalized(&PredictPenalizedSpec {
                model: fit.model,
                names: s.names.clone(),
                x: s.x.clone(),
            })?;
            assert_eq!(output.mean, [0.5; 8]);
        }
        Ok(())
    }

    #[test]
    fn tiny_resolved_inputs_and_unrepresentable_export() -> Result<()> {
        let mut s = penalized_example();
        s.splits.origins.clear();
        s.lambdas = vec![0.01];
        s.impute = true;
        s.x = [-1., -1., -1., 0., 0., 1., 1., 1.]
            .into_iter()
            .map(|x| vec![(x != 0.).then_some(x * 1e-20)])
            .collect();
        s.y = [0., 0., 0., 0., 1., 1., 1., 1.]
            .into_iter()
            .map(Some)
            .collect();
        let fit = penalized(&s)?;
        let output = predict_penalized(&PredictPenalizedSpec {
            model: fit.model,
            names: s.names.clone(),
            x: s.x.clone(),
        })?;
        assert!((output.mean[7] - 0.9917676590130386).abs() < 1e-13);
        assert_eq!(output.mean[3], 0.5);
        assert!((mean(&output.mean)?.unwrap() - 0.5).abs() < 1e-14);

        // Resolved in shifted coordinates but the exported raw intercept
        // and slope lose the entire sub-unit fit on recomposition.
        for (i, row) in s.x.iter_mut().enumerate() {
            row[0] = Some(1e16 + 2. * i as f64);
        }
        assert!(
            penalized(&s)
                .unwrap_err()
                .to_string()
                .contains("original units")
        );
        Ok(())
    }

    #[test]
    fn folds_purge_release_delays_and_holdouts_on_calendar_grid() {
        let mut s = folds_example();
        s.origins = vec![7];
        s.gap = 1;
        s.window = Some(4);
        s.rows[3].available = Some(8);
        s.rows[7].available = None;
        s.rows[4].entity = "held".to_string();
        s.holdouts = vec!["held".to_string()];
        let sample = folds(&s).unwrap();
        let fold = &sample.folds[0];
        assert_eq!(fold.cutoff, 5);
        assert_eq!(fold.training, [2]);
        assert_eq!(fold.purged, [3, 5, 6]);
        assert_eq!(fold.pending, [7]);
        assert!(fold.validation.is_empty());
        assert_eq!(sample.refit, [5, 6]);
        assert_eq!(sample.holdout, [4]);
        s.rows.push(s.rows[0].clone());
        assert!(folds(&s).is_err());
    }

    #[test]
    fn matches_independent_active_set_solutions() {
        // Base R direct solves in tests/reference/regularization.R.
        let mut s = penalized_example();
        s.splits.origins.clear();
        s.lambdas = vec![0.4];
        s.names.push("control".into());
        s.x = [0., 1., 2., 2., 5., 4., 2., 7.]
            .into_iter()
            .zip([2., 1., 1., 0., 2., 3., 1., 0.])
            .map(|(x, z)| vec![Some(x), Some(z)])
            .collect();
        s.y = [0., 3., 4., 5., 6., 7., 6., 8.]
            .into_iter()
            .map(Some)
            .collect();
        for (alpha, target) in [
            (0., [3.1351461038961, 0.6704545454545, -0.1501623376623]),
            (0.35, [2.9298595221839, 0.6970758643965, -0.0471621058591]),
            (1., [2.6915769123502, 0.7594515087477, 0.]),
        ] {
            s.alpha = alpha;
            let fit = penalized(&s).unwrap();
            let m = fit.model;
            let estimates = [m.intercept, m.coefficients[0], m.coefficients[1]];
            for (actual, expected) in estimates.into_iter().zip(target) {
                assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
            }
            assert!(fit.path[0].kkt_error < 1e-9);
            assert_eq!(fit.path[0].validation_mse, None);
        }
    }

    #[test]
    fn selects_on_matured_labels_only_and_predicts_in_input_units() {
        let mut s = penalized_example();
        let fit = penalized(&s).unwrap();
        assert_eq!(fit.selected, 1);
        assert_eq!(fit.splits.folds[0].training, [0, 1, 2, 3]);
        assert!((fit.path[1].validation_mse.unwrap() - 0.1322314049586777).abs() < 1e-12);
        let mut p = predict_penalized_example();
        p.model = fit.model;
        assert!((predict_penalized(&p).unwrap().mean[0] - 4.636363636363637).abs() < 1e-12);
        p.names[0] = "nonmatching".into();
        assert!(predict_penalized(&p).is_err());

        s.splits.origins = vec![5];
        s.splits.as_of = 6;
        s.splits.rows[0].entity = "B".into();
        s.splits.holdouts.push("B".into());
        let frozen = penalized(&s).unwrap();
        for i in [0, 6, 7] {
            s.y[i] = None;
            s.x[i][0] = Some(1e30);
        }
        assert_eq!(penalized(&s).unwrap(), frozen);
    }

    #[test]
    fn imputation_is_fold_local_and_constants_do_not_identify_slopes() {
        let mut s = penalized_example();
        s.x[5][0] = None;
        assert!(penalized(&s).is_err());
        s.impute = true;
        s.names.push("constant".into());
        for row in &mut s.x {
            row.push(Some(8.));
        }
        let first = penalized(&s).unwrap();
        assert_eq!(first.model.coefficients[1], 0.);
        // Validation at 5 uses the mean of rows 0..=3, which is zero.
        assert_eq!(first.path[0].fold_mse[0], 9.);
        s.x[7][0] = Some(500.);
        assert_eq!(penalized(&s).unwrap().path[0].fold_mse[0], 9.);
        let mut p = PredictPenalizedSpec {
            model: first.model,
            names: s.names,
            x: vec![vec![None, None]],
        };
        let actual = predict_penalized(&p).unwrap().mean[0];
        assert!((actual - 2.).abs() < 1e-12);
        p.model.imputation = Some(vec![]);
        assert!(predict_penalized(&p).is_err());
    }

    #[test]
    fn rejects_excessive_cv_work_budget() {
        let n = 100;
        let p = 100;
        let k = 10_000;
        let spec = PenalizedSpec {
            splits: FoldsSpec {
                rows: (0..n)
                    .map(|period| FoldRow {
                        entity: "A".into(),
                        period,
                        through: period,
                        available: Some(period),
                    })
                    .collect(),
                origins: (90..100).collect(),
                as_of: 100,
                window: None,
                gap: 0,
                holdouts: vec![],
            },
            names: (0..p).map(|j| format!("x{j}")).collect(),
            x: vec![vec![Some(1.0); p]; n as usize],
            y: vec![Some(1.0); n as usize],
            alpha: 0.5,
            lambdas: (0..k).map(|i| (k - i) as f64 * 1e-3).collect(),
            impute: false,
        };
        let err = penalized(&spec).unwrap_err();
        assert!(
            matches!(err, Error::Validation(ref msg) if msg.contains("work limit")),
            "unexpected error: {err:?}"
        );
        let mut work = crate::checks::MAX_WORK - 10;
        assert!(charge_sweep(&mut work, 10).is_ok());
        assert!(matches!(
            charge_sweep(&mut work, 1),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn maps_validation_squared_residual_overflow_to_computation_error() {
        let mut s = penalized_example();
        s.splits.rows.push(FoldRow {
            entity: "A".into(),
            period: 8,
            through: 9,
            available: Some(9),
        });
        s.x.push(vec![Some(-1.0)]);
        s.y.push(Some(-1.0));
        s.splits.origins = vec![4];
        s.splits.as_of = 8;
        s.splits.window = Some(4);
        s.lambdas = vec![0.2];
        // Row 4 sits in validation (origin = 4, available = 5 <= 8) and outside
        // the final refit window (8 - 4 is not < 4), so training fits cleanly
        // while validation residual squares overflow f64::MAX.
        s.x[4][0] = Some(1e200);
        s.y[4] = Some(0.0);
        let err = penalized(&s).unwrap_err();
        assert!(
            matches!(err, Error::Computation(_)),
            "expected Computation error, got {err:?}"
        );
    }
}
