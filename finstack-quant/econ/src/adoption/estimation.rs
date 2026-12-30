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
    /// Fixed externally supplied probabilities of entry, one per panel row in (0,1).
    /// The odds weight clean controls. Uncertainty conditions on these probabilities.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionSpec {
    /// Unit and period keys plus confidence level. Supply a common consecutive grid.
    pub panel: DidSpec,
    /// Finite outcomes, one per key, all in the same units.
    pub outcomes: Vec<f64>,
    /// Binary exposure in input row order.
    pub treated: Vec<bool>,
    /// Estimator and comparison population.
    pub method: AdoptionMethod,
    /// Increasing signed offsets from entry. Omit −1, the reference.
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
    /// Required only for LP-DiD.
    pub projection: Option<CleanProjection>,
    /// Request a Rademacher multiplier band using this unsigned PCG seed.
    pub seed: Option<u32>,
    /// Number of common draws. Defaults to 999 when a seed is supplied.
    pub draws: Option<usize>,
    /// Optional conservative post-treatment sensitivity intervals on a complete event grid.
    pub sensitivity: Option<TrendBounds>,
}

/// Input support and estimate for one origin and horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionCell {
    /// Calendar period of the transition.
    pub origin: i32,
    /// Signed target offset.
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
    /// Fixed or fitted entry probabilities in switch-row then control-row order.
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
    /// Retained transitions at this horizon.
    pub switches: usize,
    /// Number of distinct contributing unit clusters.
    pub clusters: usize,
    /// Estimated effect in original outcome units, absent without support.
    pub effect: Option<f64>,
    /// Unit-clustered standard error, absent with inadequate independent support.
    pub std_error: Option<f64>,
    /// Normal pointwise interval in outcome units.
    pub pointwise: Option<ProjectionBand>,
    /// Common multiplier maximum-statistic band in outcome units.
    pub simultaneous: Option<ProjectionBand>,
    /// Conservative interval allowing the requested relative trend deviations.
    pub relative: Option<ProjectionBand>,
    /// Conservative interval allowing the requested changes of slope.
    pub smooth: Option<ProjectionBand>,
    /// Reason the estimate or its uncertainty was withheld.
    pub unavailable: Option<String>,
}

/// Event-time path and joint uncertainty under independent sampling across units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdoptionFit {
    /// Estimator used for this path.
    pub method: AdoptionMethod,
    /// Cohort or transition support by horizon. Empty for global TWFE and imputation.
    pub cells: Vec<AdoptionCell>,
    /// Requested event times in order, retaining unsupported horizons.
    pub events: Vec<AdoptionEvent>,
    /// Signed event times indexing both axes of the joint covariance.
    pub supported: Vec<i32>,
    /// Entity-clustered influence covariance for estimable events, in squared units.
    pub covariance: Vec<Vec<f64>>,
    /// Equal-horizon average over estimable post-entry events.
    pub pooled: Option<f64>,
    /// Standard error of the equal-horizon average, accounting for dependence.
    pub pooled_std_error: Option<f64>,
    /// Wald chi-square statistic for zero supported pre-treatment effects.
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
/// * `spec` - Balanced panel beginning before any exposure, consecutive dates,
///   estimator, signed event offsets and optional adjustment and inference controls.
///
/// # Errors
///
/// Rejects unsupported treatment paths, malformed keys, rank failures, missing
/// propensity overlap and incompatible settings. Lost comparison support stays visible.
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
