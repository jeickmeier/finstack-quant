//! Staggered treatment on a common calendar, with inference by independent unit.
//!
//! Sorting builds an index into the original panel. Comparison cells keep
//! original row numbers so callers can audit a changing risk set. The estimate
//! and the covariance have different support when very few units contribute.

use super::{inference, projections, regression};
pub(super) use crate::{
    DidSpec, ProjectionBand, check_finite, check_work, check_workspace, normal_critical,
};
pub(super) use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
pub(super) use schemars::JsonSchema;
pub(super) use serde::{Deserialize, Serialize};
pub(super) use std::collections::{BTreeMap, BTreeSet};

/// Construction of the treatment contrast.
///
/// Use `GroupTime` for explicit cohort comparisons and `SunAbraham` for
/// interactions relative to never-treated units. `DynamicTwfe` fits one
/// coefficient per event time across cohorts. `Imputation` instead learns
/// the untreated outcome model on unexposed rows. Only `Switching` and
/// `LpDid` can accommodate reversals, subject to the projection rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdoptionMethod {
    /// Cohort-date contrasts with never or not-yet treated controls.
    GroupTime,
    /// Fully saturated cohort by event-time interactions with never-treated controls.
    SunAbraham,
    /// Two-way fixed effects with event indicators and omitted reference −1.
    DynamicTwfe,
    /// Untreated-only unit and time effects imputed at exposed observations.
    Imputation,
    /// Direction-adjusted contrasts of switchers against stable same-origin peers.
    Switching,
    /// Horizon-specific clean-control local projections with date effects.
    LpDid,
}

/// Exposure history allowed in a clean-control local projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExposureRule {
    /// Once exposed, exposure continues through the end of the panel.
    Absorbing,
    /// Use clean onsets after the required untreated window, allowing future exits.
    Reversible,
    /// Only isolated single-period episodes are admissible.
    OneOff,
}

/// Clean-control projection choices, in calendar periods.
///
/// Keep each lag count, stabilization window and baseline shorter than
/// the panel calendar. To weight controls, supply either fixed entry
/// probabilities at the origin or predictors for a fitted logit. Omit
/// both for equal observation weights within each comparison group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CleanProjection {
    /// Restriction on the entire treatment history.
    pub rule: ExposureRule,
    /// Minimum consecutive untreated periods before the origin, at least one.
    pub stabilization: usize,
    /// Restrict treated observations to the first observed onset per unit.
    pub first_only: bool,
    /// Number of pre-origin outcomes to average for the reference, at least one.
    pub baseline: usize,
    /// Number of levels immediately before the origin to include as controls.
    pub outcome_lags: usize,
    /// Number of first differences ending before the origin to include as controls.
    pub difference_lags: usize,
    /// Freeze the origins and control rows at common support across all requested horizons.
    pub balanced: bool,
    /// Optional external entry probabilities strictly between zero and one,
    /// one per original row. The comparison uses the origin row per unit.
    /// Clean controls receive weight `p / (1 - p)`. Inference treats `p` as fixed.
    pub propensity: Option<Vec<f64>>,
    /// Optional rectangular predictors for a separate binary logit in each clean risk
    /// set. Uses the prior row per unit and adds first-stage score uncertainty.
    /// Mutually exclusive with supplied probabilities.
    pub entry_covariates: Option<Vec<Vec<f64>>>,
}

/// Sensitivity to departures from parallel trends in calendar time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrendBounds {
    /// Nonnegative multiple of the largest absolute pre-treatment change.
    pub relative: f64,
    /// Maximum absolute change in trend per period, in outcome units.
    pub smoothness: f64,
}

/// Staggered adoption panel and requested event-time contrasts.
///
/// All units start untreated, share at least two consecutive periods and
/// have exactly one row per period. At least one onset is required.
/// Only `GroupTime` accepts `not_yet` or `varying_base`. `SunAbraham` and
/// `Switching` reject covariates. Supply `projection` exactly for `LpDid`.
///
/// For a basic contrast against never-treated units with a treated-cell
/// average, see [`crate::did()`]. For the static coefficient's comparison
/// weights, see [`crate::bacon()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionSpec {
    /// Unit and period keys plus confidence level. Supply a common consecutive grid.
    pub panel: DidSpec,
    /// Finite outcomes, one per key, all in the same units.
    pub outcomes: Vec<f64>,
    /// Binary exposure in input row order.
    pub treated: Vec<bool>,
    /// Estimator determining eligible controls and whether exposure can reverse.
    pub method: AdoptionMethod,
    /// Nonempty, strictly increasing period offsets from the transition. Exclude −1.
    pub horizons: Vec<i32>,
    /// Group-time only. Compare with units untreated through both endpoints.
    #[serde(default)]
    pub not_yet: bool,
    /// Group-time only. Compare pre-treatment dates to their immediate predecessors.
    #[serde(default)]
    pub varying_base: bool,
    /// Optional rectangular predetermined covariates by input row. Group-time fits the
    /// change on controls at the earlier endpoint, LP adjusts for pre-entry predictors,
    /// and TWFE and imputation use current rows.
    pub covariates: Option<Vec<Vec<f64>>>,
    /// Clean-window and control settings. Required for LP-DiD and forbidden otherwise.
    pub projection: Option<CleanProjection>,
    /// Optional unsigned PCG seed for a simultaneous Rademacher multiplier
    /// band. Omit to skip the multiplier draws and retain pointwise inference.
    pub seed: Option<u32>,
    /// Common multiplier draws, allowed only with a seed (default 999 draws).
    /// Require at least two and `panel.level <= draws / (draws + 1)`.
    pub draws: Option<usize>,
    /// Optional trend bounds. Require cluster inference at every requested
    /// horizon, consecutive leads ending at −2 and consecutive lags starting
    /// at zero, with both sides present. Disable `varying_base` and use a
    /// one-period baseline for LP-DiD. Missing support fails the request.
    pub sensitivity: Option<TrendBounds>,
}

/// Input support and estimate for one origin and horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionCell {
    /// Calendar period of the focal onset or exit.
    pub origin: i32,
    /// Target period minus `origin` in calendar steps.
    pub horizon: i32,
    /// True for exits in a switching comparison.
    pub exit: bool,
    /// Original row indices of eligible switchers at the origin.
    pub switch_rows: Vec<usize>,
    /// Original origin-row indices of clean controls.
    pub control_rows: Vec<usize>,
    /// Earliest clean calendar date required for a projection, if in bounds.
    pub clean_start: Option<i32>,
    /// Last clean calendar date required of controls, if in bounds.
    pub clean_end: Option<i32>,
    /// Entry probabilities in switch-row then control-row order, absent
    /// without a fixed or fitted propensity adjustment for this cell.
    pub propensity: Option<Vec<f64>>,
    /// Direction-adjusted cohort estimate when fitted separately.
    pub effect: Option<f64>,
    /// Reason an origin could not contribute, including missing clean controls.
    pub unavailable: Option<String>,
}

/// Event-time contrast with cluster uncertainty and support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionEvent {
    /// Signed calendar offset from the transition.
    pub horizon: i32,
    /// Number of retained transitions, zero without a fitted effect.
    pub switches: usize,
    /// Number of distinct contributing unit clusters.
    pub clusters: usize,
    /// Estimated effect in original outcome units, absent without support.
    pub effect: Option<f64>,
    /// Unit-clustered standard error, absent with inadequate independent support.
    /// For paths aggregated from comparison cells, each contributing cell
    /// needs at least two switchers and two controls.
    pub std_error: Option<f64>,
    /// Normal interval at `panel.level` in outcome units, absent without a standard error.
    pub pointwise: Option<ProjectionBand>,
    /// Multiplier band in outcome units, absent without a common critical
    /// value or a strictly positive standard error.
    pub simultaneous: Option<ProjectionBand>,
    /// Post-treatment bound for relative deviations, absent for leads or without sensitivity analysis.
    pub relative: Option<ProjectionBand>,
    /// Post-treatment bound for slope changes, absent for leads or without sensitivity analysis.
    pub smooth: Option<ProjectionBand>,
    /// Reason the contrast or its cluster standard error was withheld.
    /// Absent when both are available, even if no simultaneous band was requested.
    pub unavailable: Option<String>,
}

/// Event-time path and joint uncertainty under independent sampling across units.
///
/// Use `events` for the complete requested path and `supported` for the
/// covariance axes. A horizon can have an effect with no cluster standard
/// error. Such a post-entry effect still enters `pooled` and prevents
/// reporting its standard error. See [`crate::adoption()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionFit {
    /// Estimator defining the comparison population for this path.
    pub method: AdoptionMethod,
    /// Cohort or transition support by horizon. Empty for global TWFE and imputation.
    pub cells: Vec<AdoptionCell>,
    /// Requested event times in order, retaining unsupported horizons.
    pub events: Vec<AdoptionEvent>,
    /// Signed event times with cluster inference in covariance row and column order.
    pub supported: Vec<i32>,
    /// Entity-clustered covariance for `supported` only, in squared outcome units.
    pub covariance: Vec<Vec<f64>>,
    /// Equal-weight mean of all available effects at offsets ≥ 0, including
    /// effects without inference. Absent when no such point estimates exist.
    pub pooled: Option<f64>,
    /// Standard error accounting for cross-horizon dependence, absent when
    /// the mean is absent or any contributing effect lacks inference.
    pub pooled_std_error: Option<f64>,
    /// Wald chi-square statistic testing whether all supported lead effects
    /// are zero. Absent without supported leads or with singular lead covariance.
    pub pretrend: Option<f64>,
    /// Number of estimable leads in the joint pretrend test.
    pub pretrend_df: usize,
    /// Chi-square upper tail, absent for a singular or empty pretrend test.
    pub pretrend_p_value: Option<f64>,
    /// Common multiplier critical value, absent without supported simultaneous inference.
    pub critical_value: Option<f64>,
    /// Inference and support limitations affecting the path.
    pub warnings: Vec<String>,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}
pub(super) fn finite(x: f64) -> Result<f64> {
    crate::ensure_finite_computation(x, "adoption contrast exceeds finite range")
}

pub(super) struct Panel<'a> {
    pub(super) y: &'a [f64],
    pub(super) d: &'a [bool],
    pub(super) rows: Vec<usize>,
    pub(super) dates: Vec<i32>,
    pub(super) first: Vec<Option<usize>>,
}
impl<'a> Panel<'a> {
    pub(super) fn new(
        keys: &DidSpec,
        y: &'a [f64],
        d: &'a [bool],
        rule: ExposureRule,
    ) -> Result<Self> {
        let n = y.len();
        if n == 0
            || [keys.entities.len(), keys.periods.len(), d.len()]
                .iter()
                .any(|&k| k != n)
        {
            return Err(invalid(
                "expected matching nonempty outcome, exposure and panel columns",
            ));
        }
        crate::check_level(keys.level)?;
        check_workspace(n.saturating_mul(24))?;
        check_finite(y)?;
        let rows = crate::panel::sorted_rows(&keys.entities, &keys.periods)?;
        let dates: Vec<_> = rows
            .iter()
            .take_while(|&&i| keys.entities[i] == keys.entities[rows[0]])
            .map(|&i| keys.periods[i])
            .collect();
        if dates.len() < 2 || dates.windows(2).any(|p| p[0].checked_add(1) != Some(p[1])) {
            return Err(invalid("adoption requires consecutive periods"));
        }
        let mut first = vec![];
        for unit in rows.chunk_by(|&i, &j| keys.entities[i] == keys.entities[j]) {
            if unit
                .iter()
                .map(|&i| keys.periods[i])
                .ne(dates.iter().copied())
            {
                return Err(invalid("adoption needs a balanced calendar"));
            }
            if d[unit[0]] {
                return Err(invalid("the initial period must precede exposure"));
            }
            if rule == ExposureRule::Absorbing && unit.windows(2).any(|w| d[w[0]] && !d[w[1]]) {
                return Err(invalid("exposure reverses under the absorbing rule"));
            }
            if rule == ExposureRule::OneOff && unit.windows(2).any(|w| d[w[0]] && d[w[1]]) {
                return Err(invalid("one-off exposures must be isolated"));
            }
            first.push(unit.iter().position(|&i| d[i]));
        }
        if first.iter().all(Option::is_none) {
            return Err(invalid("no treatment onset"));
        }
        Ok(Self {
            y,
            d,
            rows,
            dates,
            first,
        })
    }
    pub(super) fn row(&self, u: usize, t: usize) -> usize {
        self.rows[u * self.dates.len() + t]
    }
    pub(super) fn outcome(&self, u: usize, t: usize) -> f64 {
        self.y[self.row(u, t)]
    }
    pub(super) fn exposed(&self, u: usize, t: usize) -> bool {
        self.d[self.row(u, t)]
    }
    pub(super) fn units(&self) -> usize {
        self.first.len()
    }
    pub(super) fn budget(&self, terms: usize, fits: usize) -> Result<()> {
        let n = self.y.len();
        check_workspace(n.saturating_mul(terms.saturating_add(1)).saturating_mul(18))?;
        check_work(
            n.saturating_mul(terms.max(1).saturating_pow(2))
                .saturating_mul(fits),
            "adoption regressions",
        )
    }
}
pub(super) struct Estimate {
    pub(super) value: f64,
    pub(super) score: Vec<f64>,
    pub(super) switches: usize,
    pub(super) clusters: usize,
    pub(super) inference: bool,
}
pub(super) fn fit(
    x: &[f64],
    y: &[f64],
    k: usize,
    intercept: bool,
    w: Option<&[f64]>,
) -> Result<LeastSquares> {
    LeastSquares::fit(x, k, y, intercept, w)
        .map_err(|e| crate::map_core_numeric("adoption regression failed", e))
}

pub(super) fn width(rows: &Option<Vec<Vec<f64>>>, n: usize) -> Result<usize> {
    let Some(rows) = rows else {
        return Ok(0);
    };
    if rows.len() != n || rows[0].is_empty() || rows.iter().any(|r| r.len() != rows[0].len()) {
        return Err(invalid("expected rectangular covariates for every row"));
    }
    check_finite(rows.iter().flatten())?;
    Ok(rows[0].len())
}

/// Estimate staggered cohort contrasts or clean-control event projections.
///
/// # Arguments
///
/// * `spec` - Use [`crate::AdoptionSpec`] to pair each unit and calendar period with
///   a finite outcome in common units and a binary exposure. Every unit needs the
///   same consecutive dates and an untreated first period. Select the comparison
///   method before specifying covariates or exposure reversals. Give strictly
///   increasing signed offsets from the transition, excluding −1. Set the panel
///   coverage as a fraction in (0, 1) and supply a seed only for simultaneous
///   multiplier bands.
///
/// # Returns
///
/// One event per requested offset, in order. Inspect `unavailable` before
/// using its effect or interval. [`crate::AdoptionFit`] distinguishes
/// horizons contributing to the pooled estimate from those with inference.
/// Sensitivity bounds require complete support on both sides of the baseline.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{adoption, AdoptionMethod, AdoptionSpec, DidSpec};
///
/// let fit = adoption(&AdoptionSpec {
///     panel: DidSpec {
///         entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4],
///         periods: vec![1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3],
///         level: 0.95,
///     },
///     outcomes: vec![1., 5., 6., 1., 4., 8., 1., 2., 3., 1., 3., 5.],
///     treated: vec![false, true, true, false, true, true,
///                   false, false, false, false, false, false],
///     method: AdoptionMethod::GroupTime,
///     horizons: vec![0, 1, 2],
///     not_yet: false, varying_base: false, covariates: None, projection: None,
///     seed: None, draws: None, sensitivity: None,
/// })?;
/// assert_eq!(fit.supported, [0, 1]);
/// assert!(fit.events[2].effect.is_none());
/// assert!(fit.pooled.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects unsupported treatment paths, malformed keys, rank failures, missing
/// propensity overlap and incompatible settings. Lost comparison support stays visible.
///
/// # References
///
/// Callaway and Sant’Anna (2021), [Difference-in-Differences with Multiple
/// Time Periods](https://doi.org/10.1016/j.jeconom.2020.12.001) develops
/// group-time effects and their aggregation.
///
/// For interaction and imputation approaches, see Sun and Abraham (2021),
/// [Estimating dynamic treatment effects in event studies with heterogeneous
/// treatment effects](https://doi.org/10.1016/j.jeconom.2020.09.006), and
/// Borusyak, Jaravel and Spiess (2024), [Revisiting Event-Study Designs:
/// Robust and Efficient Estimation](https://doi.org/10.1093/restud/rdae007).
///
/// For changing exposure and clean-control designs, see de Chaisemartin
/// and D’Haultfœuille (2022), [Difference-in-Differences Estimators of
/// Intertemporal Treatment Effects](https://www.nber.org/papers/w29873),
/// and Dube, Girardi, Jordà and Taylor (2023), [A Local Projections Approach
/// to Difference-in-Differences](https://www.nber.org/papers/w31184).
/// The requested exposure rule, baseline and support restrictions determine
/// which comparisons enter this implementation.
pub fn adoption(spec: &AdoptionSpec) -> Result<AdoptionFit> {
    use AdoptionMethod::*;
    let h = spec.horizons.len();
    if h == 0 || spec.horizons.windows(2).any(|w| w[0] >= w[1]) || spec.horizons.contains(&-1) {
        return Err(invalid(
            "supply increasing event times excluding the baseline -1",
        ));
    }
    if (spec.not_yet || spec.varying_base) && spec.method != GroupTime
        || (spec.method == LpDid) != spec.projection.is_some()
        || spec.covariates.is_some() && matches!(spec.method, SunAbraham | Switching)
        || spec.draws.is_some() && spec.seed.is_none()
        || spec.sensitivity.is_some()
            && (spec.varying_base || spec.projection.as_ref().is_some_and(|l| l.baseline != 1))
    {
        return Err(invalid("incompatible adoption method and options"));
    }
    let rule = spec.projection.as_ref().map_or(
        if spec.method == Switching {
            ExposureRule::Reversible
        } else {
            ExposureRule::Absorbing
        },
        |lp| lp.rule,
    );
    let p = Panel::new(&spec.panel, &spec.outcomes, &spec.treated, rule)?;
    let n = p.y.len();
    let k = width(&spec.covariates, n)?;
    check_workspace(h.saturating_mul(n.saturating_mul(24).saturating_add(h.saturating_mul(6))))?;
    check_work(
        h.saturating_mul(h).saturating_mul(n),
        "adoption path covariance",
    )?;
    let mut cells = vec![];
    let path = match spec.method {
        DynamicTwfe => regression::dynamic(&p, spec, k)?,
        Imputation => regression::impute(&p, spec, k)?,
        _ => projections::contrasts(&p, spec, k, &mut cells)?,
    };
    inference::summarize(spec, cells, path, p.units())
}
