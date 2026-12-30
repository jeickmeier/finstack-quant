//! Horizon-specific impulse responses following [Jordà (2005)](https://pubs.aeaweb.org/doi/10.1257/0002828053828518).
//! Inference uses a long time series of date-summed influence scores (Driscoll
//! and Kraay, 1998). The panel design permits arbitrary contemporaneous
//! dependence. Short time dimensions and lagged-outcome fixed-effect bias can
//! invalidate this approximation. No causal identification is inferred from a fit.

use crate::{
    ForecastBootstrap, PanelIndex,
    causal::iv,
    check_workspace, normal_critical, panel,
    regression::{
        covariance,
        linear::{negligible_residual, residual_tolerance},
    },
    series::{
        correlogram::{HacKernel, long_run_sum},
        metric,
    },
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        random::Pcg64Rng,
        special_functions::norm_cdf,
        stats::{LeastSquares, mean},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One dated observation. Use the same sampling frequency and measurement units throughout.
///
/// Periods need only be unique within an entity. Missing calendar periods
/// can remove different rows at different horizons. Each optional column
/// must be present on every row or absent throughout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionRow {
    /// Calendar period ordinal. A gap of two means one period is missing.
    pub period: i32,
    /// Finite response in original units. Supply increments for a cumulative response.
    pub outcome: f64,
    /// Finite shock at this date, e.g. 0.01 for a one percentage point rate surprise.
    pub shock: f64,
    /// Finite excluded instrument for the current shock. Set for every
    /// row or none. An IV interpretation assumes relevance and exclusion
    /// conditional on the controls.
    pub instrument: Option<f64>,
    /// Observable state at this date. Local and panel projections split
    /// the sample by the previous period's state when supplied throughout.
    /// Missing predecessor dates exclude those origins. Omit for [`crate::projections()`].
    pub state: Option<bool>,
    /// Predetermined finite controls known before this shock. Use the
    /// same width and order throughout. Exclude the constant and lags
    /// already requested in the specification. Use an empty vector for none.
    #[serde(default)]
    pub controls: Vec<f64>,
}

/// Horizon grid, conditioning and uncertainty for a local projection.
///
/// Supply at least one horizon. For a response at h the estimator pairs
/// the shock at t with the outcome at t + h. Cumulative responses also
/// need every intervening date within the same series or entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionSpec {
    /// Unique nonnegative horizons in calendar periods. Zero includes impact.
    pub horizons: Vec<u32>,
    /// Number of consecutive past periods of the outcome and shock to
    /// control for. Use zero for no automatic lags. Origins without all
    /// requested lags on the entity's calendar are excluded.
    pub lags: usize,
    /// Sum outcomes from the shock through each horizon inclusive. False uses only the endpoint.
    pub cumulative: bool,
    /// Central coverage of pointwise and optional simultaneous intervals, strictly in (0, 1).
    pub level: f64,
    /// Minimum Bartlett HAC lag, below the input row count. Each horizon h
    /// uses at least h to cover possible overlap.
    pub bandwidth: usize,
    /// Circular blocks of calendar dates for simultaneous bands. Use more than the largest
    /// horizon and at most half the date range as the block length. Request
    /// at least two replications B and a level no greater than B / (B + 1).
    /// Omit to request pointwise inference only.
    pub bootstrap: Option<ForecastBootstrap>,
    /// Optional nonblank explanation of external identification. It is
    /// recorded with the settings and does not change the fitted model.
    /// Omit when reporting conditional associations.
    pub identification: Option<String>,
}

/// Dated shock and outcome observations for [`crate::local_projection()`].
///
/// Supply row instruments for IV or leave them absent for ordinary least
/// squares. State splits use the previous calendar period, even at impact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalProjectionSpec {
    /// Distinct dates in any order, with consistent instrument, state and control columns.
    pub rows: Vec<ProjectionRow>,
    /// Which horizons, lag controls and confidence bands to estimate.
    pub spec: ProjectionSpec,
}

/// Dated shock and outcome observations for [`crate::panel_projection()`].
///
/// The entity vector follows input order. Leads and lags cannot cross
/// issuers. Fixed effects are estimated on each retained sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelProjectionSpec {
    /// Distinct entity-period observations in any order, with consistent columns.
    pub rows: Vec<ProjectionRow>,
    /// Integer entity codes aligned with the rows. Each entity gets its own intercept.
    pub entities: Vec<i32>,
    /// Which horizons, lag controls and confidence bands to estimate.
    pub spec: ProjectionSpec,
}

/// Two-sided interval in outcome units per unit of shock.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionBand {
    /// Lower confidence limit at the requested fractional coverage.
    pub lower: f64,
    /// Upper confidence limit at the same coverage as the lower limit.
    pub upper: f64,
}

/// One response conditional on a horizon and optional pre-shock state.
///
/// A reported effect may lack conventional inference. Inspect
/// `unavailable` before using its standard error. Weak identification may
/// leave the Anderson–Rubin test available even without pointwise bands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionResponse {
    /// Periods from shock date to end of the response.
    pub horizon: u32,
    /// State at the previous period, or absent if the model is pooled across states.
    pub state: Option<bool>,
    /// Zero-based shock-row indices retained after lag, lead and fixed-effect exclusions.
    pub rows: Vec<usize>,
    /// Number of distinct shock dates, counting a shared panel date once.
    pub dates: usize,
    /// Effective Bartlett lag, the larger of horizon and requested bandwidth.
    pub bandwidth: usize,
    /// Slope in outcome units per shock unit, if the design supports it.
    pub effect: Option<f64>,
    /// Date-summed HAC standard error, absent when deleting a date loses identification,
    /// influence is unresolved or the first stage is weak.
    pub std_error: Option<f64>,
    /// Pointwise normal interval, absent when the standard error is withheld.
    pub pointwise: Option<ProjectionBand>,
    /// Joint band over all requested states and horizons if all are supported.
    pub simultaneous: Option<ProjectionBand>,
    /// HAC Wald statistic for the zero instrument slope, absent outside IV or without support.
    pub first_stage_wald: Option<f64>,
    /// Two-sided HAC Anderson–Rubin p-value for a zero response, absent outside supported IV tests.
    pub ar_p_value: Option<f64>,
    /// Reason for a missing estimate or suppressed uncertainty.
    pub unavailable: Option<String>,
}

/// Local or issuer fixed-effects responses in requested horizon order, false state before true.
///
/// Each requested state and horizon keeps its place even if a fit fails.
/// The single critical value applies to the complete requested family.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionFit {
    /// Analysis settings, including any external identification assumption.
    pub spec: ProjectionSpec,
    /// True when estimating one endogenous shock with one excluded instrument.
    pub instrumented: bool,
    /// Responses with their own dated estimation samples.
    pub responses: Vec<ProjectionResponse>,
    /// Common maximum-statistic critical value, absent without supported joint inference.
    pub critical_value: Option<f64>,
    /// Reason requested simultaneous bands could not be estimated on common origins.
    /// Absent on success and when no bootstrap was requested.
    pub band_unavailable: Option<String>,
}

/// Estimate horizon-specific responses of a time series to a dated shock.
///
/// Separate regressions by the preceding state interact all slopes and the intercept.
/// A supplied instrument identifies a just-identified IV slope conditional on
/// validity and relevance. The reported AR test uses the reduced form at zero.
/// A first-stage Wald statistic below 10 screens out conventional IV bands.
/// Passing that heuristic does not establish strong identification. Inference
/// also requires identification after removing each date from the frozen design.
/// Joint bands require this on the common origins within each state.
///
/// # References
///
/// Jordà (2005), [Estimation and Inference of Impulse Responses by Local Projections](https://doi.org/10.1257/0002828053828518).
/// The common-support check and first-stage screen are implementation choices.
///
/// # Arguments
///
/// * `spec` - A [`crate::LocalProjectionSpec`] with one finite
///   [`crate::ProjectionRow`] per observed period, in any order. Use a single
///   frequency and shock unit throughout. Give each row the same control
///   columns, omitting the intercept. Set instruments on all rows for IV,
///   or none for OLS. Supplying states throughout splits by the previous
///   period's state. In [`crate::ProjectionSpec`], request distinct horizon
///   distances, lag controls and coverage in (0, 1). For cumulative responses
///   supply outcome increments. A causal reading requires an external
///   identification argument.
///
/// # Returns
///
/// One [`crate::ProjectionResponse`] per requested horizon, or two per
/// horizon with states. Each response reports the original shock rows and
/// any reason for withheld estimates or inference. A failed common-support
/// check leaves marginal estimates intact and sets `band_unavailable`.
///
/// # Errors
///
/// Rejects invalid keys, inconsistent columns, nonfinite numbers and invalid settings.
/// Missing support affects only the corresponding estimates and any joint band.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{LocalProjectionSpec, ProjectionRow, ProjectionSpec, local_projection};
///
/// let rows = [(0, 1., 2.), (1, -1., 1.), (2, 0., 3.), (4, 2., 0.), (5, -2., 4.)]
///     .into_iter().map(|(period, shock, outcome)| ProjectionRow {
///         period, shock, outcome, instrument: None, state: None, controls: vec![],
///     }).collect();
/// let fit = local_projection(&LocalProjectionSpec {
///     rows, spec: ProjectionSpec {
///         horizons: vec![0, 1], lags: 0, cumulative: false, level: 0.9,
///         bandwidth: 0, bootstrap: None, identification: None,
///     },
/// })?;
/// // The origin at period 2 has no observation one calendar period ahead.
/// assert_eq!(fit.responses[1].rows, [0, 1, 3]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn local_projection(spec: &LocalProjectionSpec) -> Result<ProjectionFit> {
    estimate(&spec.rows, None, &spec.spec)
}

/// Estimate issuer fixed-effects local projections with time-dependent errors.
///
/// Absorb issuer effects separately per horizon and preceding state. Sum scores
/// within dates before applying Bartlett HAC and resampling whole date blocks.
/// Use sufficiently long histories to limit dynamic fixed-effects bias. The
/// IV screening and identification assumptions match [`crate::local_projection()`].
///
/// # References
///
/// Driscoll and Kraay (1998), [Consistent Covariance Matrix Estimation with Spatially Dependent Panel Data](https://doi.org/10.1162/003465398557825).
/// Here the score aggregation applies separately to each supported response.
///
/// # Arguments
///
/// * `spec` - A [`crate::PanelProjectionSpec`] with one integer entity code
///   per [`crate::ProjectionRow`] in input order. Each entity-period key
///   must be unique. Keep units and control columns consistent across entities.
///   The same instrument and state choices as [`crate::local_projection()`]
///   apply to the entire panel. Choose horizons and lags in calendar periods
///   in [`crate::ProjectionSpec`]. Missing periods remove affected origins
///   for that entity. The bandwidth and optional bootstrap block length count
///   dates across the panel, irrespective of the number of entities.
///
/// # Returns
///
/// The same ordered horizon and state records as [`crate::local_projection()`].
/// Each record identifies retained input rows after absorption. Distinct
/// dates count shared periods once. Unsupported responses or joint bands
/// carry reasons without suppressing other estimates.
///
/// # Errors
///
/// Rejects malformed panel keys and all invalid inputs to [`crate::local_projection()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{PanelProjectionSpec, ProjectionRow, ProjectionSpec, panel_projection};
///
/// let rows = [
///     (0, 1., 2.), (1, -1., 1.), (2, 0., 3.), (3, 2., 0.), (4, -2., 4.),
///     (0, 2., 0.), (1, 0., 1.), (2, -1., 3.), (3, 1., 0.), (4, 0., 1.),
/// ].into_iter().map(|(period, shock, outcome)| ProjectionRow {
///     period, shock, outcome, instrument: None, state: None, controls: vec![],
/// }).collect();
/// let fit = panel_projection(&PanelProjectionSpec {
///     rows, entities: vec![1, 1, 1, 1, 1, 2, 2, 2, 2, 2],
///     spec: ProjectionSpec {
///         horizons: vec![1], lags: 0, cumulative: false, level: 0.9,
///         bandwidth: 1, bootstrap: None, identification: None,
///     },
/// })?;
/// // Each issuer supplies four origins. They share the same four dates.
/// assert_eq!(fit.responses[0].rows.len(), 8);
/// assert_eq!(fit.responses[0].dates, 4);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn panel_projection(spec: &PanelProjectionSpec) -> Result<ProjectionFit> {
    estimate(&spec.rows, Some(&spec.entities), &spec.spec)
}

pub(crate) type Calendar = BTreeMap<(i32, i32), usize>;
type Scores = BTreeMap<i32, f64>;

pub(crate) fn validate(
    rows: &[ProjectionRow],
    entities: Option<&[i32]>,
    opt: &ProjectionSpec,
) -> Result<Calendar> {
    crate::check_level(opt.level)?;
    let n = rows.len();
    let first = rows
        .first()
        .ok_or_else(|| Error::Validation("Empty projection".into()))?;
    let width = first
        .controls
        .len()
        .saturating_add(opt.lags.saturating_mul(2));
    let terms = opt.horizons.len().saturating_mul(2);
    check_workspace(
        n.saturating_mul(
            80usize
                .saturating_add(terms.saturating_mul(12))
                .saturating_add(width.saturating_mul(20)),
        ),
    )?;
    if opt.horizons.is_empty()
        || sorted_unique(&opt.horizons).len() != opt.horizons.len()
        || opt
            .identification
            .as_ref()
            .is_some_and(|s| s.trim().is_empty())
        || entities.is_some_and(|ids| ids.len() != n)
        || opt.bandwidth >= n
    {
        return Err(Error::Validation("Expected aligned rows, nonempty unique horizons, nonblank identification and bandwidth below sample size".into()));
    }
    if let Some(boot) = &opt.bootstrap
        && (boot.replications < 2
            || opt.level > boot.replications as f64 / (boot.replications as f64 + 1.)
            || opt
                .horizons
                .iter()
                .any(|&h| h as usize >= boot.block_length))
    {
        return Err(Error::Validation(
            "Joint bands require enough draws for the confidence level and blocks longer than all horizons".into(),
        ));
    }
    if opt.cumulative {
        let steps = opt.horizons.iter().fold(0usize, |total, &h| {
            total.saturating_add(n.min((h as usize).saturating_add(1)))
        });
        crate::checks::check_work(n.saturating_mul(steps), "Cumulative projection")?;
    }
    let mut calendar = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let id = entities.map_or(0, |v| v[i]);
        if r.instrument.is_some() != first.instrument.is_some()
            || r.state.is_some() != first.state.is_some()
            || r.controls.len() != first.controls.len()
            || !r.shock.is_finite()
            || !r.outcome.is_finite()
            || r.instrument.is_some_and(|z| !z.is_finite())
            || r.controls.iter().any(|c| !c.is_finite())
            || calendar.insert((id, r.period), i).is_some()
        {
            return Err(Error::Validation(
                "Projection rows need distinct keys and consistent finite data".into(),
            ));
        }
    }
    Ok(calendar)
}

fn estimate(
    rows: &[ProjectionRow],
    entities: Option<&[i32]>,
    opt: &ProjectionSpec,
) -> Result<ProjectionFit> {
    let calendar = validate(rows, entities, opt)?;
    let states: &[Option<bool>] = if rows[0].state.is_some() {
        &[Some(false), Some(true)]
    } else {
        &[None]
    };
    let mut fit = ProjectionFit {
        spec: opt.clone(),
        instrumented: rows[0].instrument.is_some(),
        responses: Vec::new(),
        critical_value: None,
        band_unavailable: None,
    };
    let mut scores = Vec::new();
    for &horizon in &opt.horizons {
        for &state in states {
            let mut response = ProjectionResponse {
                horizon,
                state,
                rows: Vec::new(),
                dates: 0,
                bandwidth: opt.bandwidth.max(horizon as usize),
                effect: None,
                std_error: None,
                pointwise: None,
                simultaneous: None,
                first_stage_wald: None,
                ar_p_value: None,
                unavailable: None,
            };
            let mut sample = Sample::collect(
                rows,
                opt,
                &calendar,
                horizon,
                state,
                &mut response.rows,
                None,
            )?;
            match sample.estimate_response(&mut response, entities.is_some(), opt.level) {
                Ok(column) => scores.push(column),
                Err(err) => response.unavailable = Some(err.to_string()),
            }
            fit.responses.push(response);
        }
    }
    if let Some(boot) = &opt.bootstrap {
        if scores.len() == fit.responses.len() {
            // State samples are disjoint by construction. Within each state
            // require support on the issuer-date intersection across horizons.
            if let Err(error) = common_support(
                rows,
                entities.is_some(),
                opt,
                &calendar,
                &fit.responses,
                states,
            ) {
                fit.band_unavailable = Some(error.to_string());
            } else {
                simultaneous(&mut fit, &scores, boot)?;
            }
        } else {
            fit.band_unavailable =
                Some("At least one requested response lacks supported inference".into());
        }
    }
    Ok(fit)
}

fn common_support(
    rows: &[ProjectionRow],
    panel: bool,
    opt: &ProjectionSpec,
    calendar: &Calendar,
    responses: &[ProjectionResponse],
    states: &[Option<bool>],
) -> Result<()> {
    for &state in states {
        let mut family = responses.iter().filter(|r| r.state == state);
        let Some(first) = family.next() else { continue };
        let mut common = sorted_unique(&first.rows);
        let mut scratch = Vec::new();
        for r in family {
            scratch.clear();
            scratch.extend_from_slice(&r.rows);
            scratch.sort_unstable();
            scratch.dedup();
            let (mut i, mut j, mut write) = (0, 0, 0);
            while i < common.len() && j < scratch.len() {
                match common[i].cmp(&scratch[j]) {
                    std::cmp::Ordering::Less => i += 1,
                    std::cmp::Ordering::Greater => j += 1,
                    std::cmp::Ordering::Equal => {
                        common[write] = common[i];
                        write += 1;
                        i += 1;
                        j += 1;
                    }
                }
            }
            common.truncate(write);
        }
        // All horizons have the same controls and instruments at each origin.
        // Exact intersections with a fitted member were already checked.
        if responses
            .iter()
            .any(|r| r.state == state && r.rows.len() == common.len())
        {
            continue;
        }
        if common.is_empty() {
            return Err(Error::Validation(
                "No common shock dates for joint bands".into(),
            ));
        }
        let mut joint = first.clone();
        joint.rows.clear();
        let mut sample = Sample::collect(
            rows,
            opt,
            calendar,
            joint.horizon,
            state,
            &mut joint.rows,
            Some(&common),
        )?;
        let width = sample.controls.len() / sample.y.len();
        if panel {
            sample.absorb(width, &mut joint.rows)?;
        }
        sample.check_support(width, panel, true)?;
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Sample {
    pub(crate) controls: Vec<f64>,
    pub(crate) dates: Vec<i32>,
    pub(crate) issuers: Vec<i32>,
    pub(crate) y: Vec<f64>,
    pub(crate) shock: Vec<f64>,
    pub(crate) instrument: Vec<f64>,
}

impl Sample {
    pub(crate) fn collect(
        rows: &[ProjectionRow],
        opt: &ProjectionSpec,
        calendar: &Calendar,
        horizon: u32,
        state: Option<bool>,
        origin_rows: &mut Vec<usize>,
        retained: Option<&[usize]>,
    ) -> Result<Self> {
        let mut sample = Self::default();
        let horizon = i64::from(horizon);
        'origins: for (&(issuer, date), &index) in calendar {
            if retained.is_some_and(|set| set.binary_search(&index).is_err()) {
                continue;
            }
            let at = |delta: i64| {
                let key = (issuer, i32::try_from(i64::from(date) + delta).ok()?);
                calendar.get(&key).map(|&i| &rows[i])
            };
            let Some(lead) = at(horizon) else { continue };
            if state.is_some() && at(-1).and_then(|r| r.state) != state {
                continue;
            }
            let y = if opt.cumulative {
                // Sum increments only over complete paths. Never fill gaps with zero.
                let mut total = NeumaierAccumulator::new();
                for h in 0..=horizon {
                    let Some(row) = at(h) else { continue 'origins };
                    total.add(row.outcome)?;
                }
                total.get_total()?
            } else {
                lead.outcome
            };
            let start = sample.controls.len();
            sample.controls.extend_from_slice(&rows[index].controls);
            for lag in 1..=opt.lags {
                let Some(past) = at(-(lag as i64)) else { break };
                sample.controls.extend([past.outcome, past.shock]);
            }
            if sample.controls.len() != start + rows[index].controls.len() + 2 * opt.lags {
                sample.controls.truncate(start);
                continue;
            }
            origin_rows.push(index);
            sample.y.push(y);
            sample.dates.push(date);
            sample.issuers.push(issuer);
            sample.shock.push(rows[index].shock);
            if let Some(z) = rows[index].instrument {
                sample.instrument.push(z);
            }
        }
        Ok(sample)
    }

    pub(crate) fn absorb(&mut self, width: usize, origin_rows: &mut Vec<usize>) -> Result<usize> {
        let index = PanelIndex {
            entities: std::mem::take(&mut self.issuers),
            periods: std::mem::take(&mut self.dates),
            time_effects: false,
        };
        let mut columns = vec![std::mem::take(&mut self.y), std::mem::take(&mut self.shock)];
        let instrumented = !self.instrument.is_empty();
        if instrumented {
            columns.push(std::mem::take(&mut self.instrument));
        }
        columns.extend(panel::columns_of(&self.controls, width));
        let summary = panel::absorb(&mut columns, &index)?;
        *origin_rows = summary.rows.iter().map(|&i| origin_rows[i]).collect();
        self.issuers = summary.rows.iter().map(|&i| index.entities[i]).collect();
        self.dates = summary.rows.iter().map(|&i| index.periods[i]).collect();
        if summary.entities < 2 {
            return Err(Error::Validation("Fewer than two retained issuers".into()));
        }
        self.y = std::mem::take(&mut columns[0]);
        self.shock = std::mem::take(&mut columns[1]);
        if instrumented {
            self.instrument = std::mem::take(&mut columns[2]);
        }
        self.controls = panel::row_major(&columns[2 + usize::from(instrumented)..]);
        Ok(summary.absorbed_rank)
    }

    // With one row per date and only an intercept, conditional rank and
    // IV relevance reduce to a nonzero centered cross product. Update it
    // exactly for deletion of i by subtracting n/(n-1) times its contribution.
    fn scalar_support(&self) -> Result<()> {
        let centered = |v: &[f64]| -> Result<Vec<f64>> {
            let low = v.iter().copied().fold(f64::INFINITY, f64::min);
            let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let shift = low.midpoint(high);
            let scale = (high - shift).max(shift - low);
            if scale == 0. {
                return Err(Error::Validation(
                    "No variation on common shock dates".into(),
                ));
            }
            let mut column: Vec<_> = v.iter().map(|x| (x - shift) / scale).collect();
            let avg = mean(&column)?.ok_or_else(|| Error::Validation("No shock dates".into()))?;
            for x in &mut column {
                *x -= avg;
            }
            Ok(column)
        };
        let shock = centered(&self.shock)?;
        let instrument = if self.instrument.is_empty() {
            None
        } else {
            Some(centered(&self.instrument)?)
        };
        let products = shock
            .iter()
            .zip(instrument.as_ref().unwrap_or(&shock))
            .map(|(x, z)| x * z);
        let total = neumaier_sum(products.clone())?;
        let n = shock.len() as f64;
        let tol = 32. * f64::EPSILON * n * neumaier_sum(products.clone().map(f64::abs))?;
        let factor = n / (n - 1.);
        if total.abs() <= tol {
            return Err(Error::Validation(
                "No resolved shock relevance on common dates".into(),
            ));
        }
        for (&date, term) in self.dates.iter().zip(products) {
            if (-factor).mul_add(term, total).abs() <= tol {
                return Err(Error::Validation(format!(
                    "Shock identification depends on date {date}"
                )));
            }
        }
        Ok(())
    }

    // Freeze lags and horizon eligibility before deleting whole dates.
    // Re-centering within columns on the reduced sample is equivalent to
    // removing the original fixed effects again, including singleton pruning.
    fn check_support(&self, width: usize, panel: bool, common: bool) -> Result<()> {
        if !panel && width == 0 {
            return self.scalar_support();
        }
        let dates = sorted_unique(&self.dates);
        let work = dates
            .len()
            .saturating_mul(self.y.len())
            .saturating_mul((width + 2).saturating_pow(2));
        crate::checks::check_work(work, "Date deletion")?;
        let instrumented = !self.instrument.is_empty();
        let mut x = Vec::with_capacity(self.y.len() * (width + 1));
        let mut shock = Vec::with_capacity(self.y.len());
        // The full marginal fit already checked rank. Only a new joint
        // intersection needs a full-sample test before the deletions.
        for omit in common
            .then_some(None)
            .into_iter()
            .chain(dates.into_iter().map(Some))
        {
            x.clear();
            shock.clear();
            let mut index = PanelIndex {
                entities: Vec::new(),
                periods: Vec::new(),
                time_effects: false,
            };
            for (i, &date) in self.dates.iter().enumerate() {
                if Some(date) == omit {
                    continue;
                }
                if panel {
                    index.entities.push(self.issuers[i]);
                    index.periods.push(date);
                }
                x.extend_from_slice(&self.controls[i * width..(i + 1) * width]);
                x.push(if instrumented {
                    self.instrument[i]
                } else {
                    self.shock[i]
                });
                shock.push(self.shock[i]);
            }
            let mut check = || -> Result<()> {
                if panel {
                    let mut columns: Vec<_> = panel::columns_of(&x, width + 1).collect();
                    columns.push(std::mem::take(&mut shock));
                    let summary = panel::absorb(&mut columns, &index)?;
                    if summary.entities < 2 || summary.rows.len() <= summary.absorbed_rank + width {
                        return Err(Error::Validation("Insufficient within variation".into()));
                    }
                    shock = std::mem::take(&mut columns[width + 1]);
                    columns.truncate(width + 1);
                    x = panel::row_major(&columns);
                }
                if instrumented {
                    iv::first_stage(&x, width + 1, width, &shock, !panel)?;
                } else {
                    LeastSquares::fit(&x, width + 1, &shock, !panel, None)?;
                }
                Ok(())
            };
            check().map_err(|e| {
                let reason = match omit {
                    Some(date) => format!("Shock identification depends on date {date}"),
                    None => "Unidentified shock on the common sample".into(),
                };
                Error::Validation(format!("{reason}: {e}"))
            })?;
        }
        Ok(())
    }

    fn estimate_response(
        &mut self,
        response: &mut ProjectionResponse,
        panel: bool,
        level: f64,
    ) -> Result<Scores> {
        if self.y.is_empty() {
            return Err(Error::Validation(
                "No complete shock and outcome rows".into(),
            ));
        }
        let width = self.controls.len() / self.y.len();
        let absorbed = if panel {
            self.absorb(width, &mut response.rows)?
        } else {
            1
        };
        response.dates = sorted_unique(&self.dates).len();
        let n = self.y.len();
        if n <= width + absorbed + 1 {
            return Err(Error::Validation("No residual degrees of freedom".into()));
        }
        let iv_design = !self.instrument.is_empty();
        let last = if iv_design {
            &self.instrument
        } else {
            &self.shock
        };
        let mut x = Vec::with_capacity(n * (width + 1));
        for (i, &value) in last.iter().enumerate() {
            x.extend_from_slice(&self.controls[i * width..(i + 1) * width]);
            x.push(value);
        }
        let reduced = LeastSquares::fit(&x, width + 1, &self.y, !panel, None)?;
        let last_term = reduced.coefficients().len() - 1;
        let derivative = reduced.coefficient_weight_column(last_term)?;
        let slope = reduced.coefficients()[last_term];
        let stages = if iv_design {
            let (first, _) = iv::first_stage(&x, width + 1, width, &self.shock, !panel)?;
            let (second, structural) =
                iv::structural_fit(&x, width + 1, width, &self.shock, &self.y, !panel, &first)?;
            response.effect = Some(second.coefficients()[last_term]);
            Some((first, structural))
        } else {
            response.effect = Some(slope);
            None
        };
        if response.dates <= response.bandwidth {
            return Err(Error::Validation(
                "Too few shock dates for HAC bandwidth".into(),
            ));
        }
        self.check_support(width, panel, false)?;
        let (scale, residual) = if let Some((first, structural)) = &stages {
            let scale = first.coefficients()[last_term];
            let hac = |y: &[f64], errors: &[f64]| {
                date_scores(
                    &self.dates,
                    &derivative,
                    errors,
                    y,
                    response.bandwidth,
                    !panel,
                )
                .ok()
                .map(|(_, se)| se)
            };
            response.first_stage_wald = hac(&self.shock, first.residuals())
                .map(|se| elementary::powi(scale / se, 2))
                .filter(|v| v.is_finite());
            response.ar_p_value = hac(&self.y, reduced.residuals())
                .map(|se| norm_cdf(-(slope / se).abs()).map(|tail| 2. * tail))
                .transpose()?;
            if response.first_stage_wald.is_none_or(|w| w < 10.)
                && !negligible_residual(first.residuals(), &self.shock, !panel)
            {
                let reason = if response.ar_p_value.is_some() {
                    "Weak or unresolved first stage. Use the Anderson–Rubin test of zero"
                } else {
                    "Weak or unresolved first stage and unresolved Anderson–Rubin uncertainty"
                };
                return Err(Error::Validation(reason.into()));
            }
            if response.first_stage_wald.is_none() || response.ar_p_value.is_none() {
                response.unavailable =
                    Some("Missing IV tests have zero or unresolved date-level uncertainty".into());
            }
            (scale, structural.as_slice())
        } else {
            (1., reduced.residuals())
        };
        let effects: Vec<_> = derivative.iter().map(|d| d / scale).collect();
        let (mut scores, se) = date_scores(
            &self.dates,
            &effects,
            residual,
            &self.y,
            response.bandwidth,
            !panel,
        )?;
        if let Some(effect) = response.effect {
            response.pointwise = Some(bounds(effect, se, normal_critical(level)?)?);
        }
        response.std_error = Some(se);
        for value in scores.values_mut() {
            *value /= se;
        }
        Ok(scores)
    }
}

fn date_scores(
    dates: &[i32],
    weights: &[f64],
    residuals: &[f64],
    outcome: &[f64],
    bandwidth: usize,
    intercept: bool,
) -> Result<(Scores, f64)> {
    let tolerance = residual_tolerance(outcome, intercept);
    let mut terms = weights.to_vec();
    let multipliers: Vec<_> = residuals.iter().map(|&e| (e, tolerance)).collect();
    let errors = covariance::score_bounds(&mut terms, &multipliers, false);
    let mut order: Vec<usize> = (0..dates.len()).collect();
    order.sort_unstable_by_key(|&i| dates[i]);
    let mut times = Vec::new();
    let mut bounds = Vec::new();
    let mut scores = Scores::new();
    let mut idx = 0;
    let scale_err = 8. * f64::EPSILON * dates.len() as f64;
    while idx < order.len() {
        let date = dates[order[idx]];
        let mut sum = NeumaierAccumulator::new();
        let mut bound = 0.0_f64;
        while idx < order.len() && dates[order[idx]] == date {
            let k = order[idx];
            let score = terms[k];
            sum.add(score)?;
            bound += errors[k] + scale_err * score.abs();
            idx += 1;
        }
        times.push(i64::from(date));
        bounds.push(bound);
        scores.insert(date, sum.get_total()?);
    }
    let values: Vec<_> = scores.values().copied().collect();
    let covariance = long_run_sum(&times, &[&values], bandwidth, HacKernel::Bartlett, false)?;
    let variance = covariance[0][0];
    let se = variance.sqrt();
    if negligible_residual(residuals, outcome, intercept)
        || !se.is_finite()
        || variance <= covariance::hac_bound(&values, &bounds, bandwidth)
    {
        return Err(Error::Validation(
            "Zero or unresolved date-level uncertainty".into(),
        ));
    }
    Ok((scores, se))
}

fn bounds(point: f64, se: f64, critical: f64) -> Result<ProjectionBand> {
    let width = se * critical;
    let lower = point - width;
    let upper = point + width;
    if !lower.is_finite() || !upper.is_finite() {
        return Err(Error::Computation("Projection interval overflow".into()));
    }
    Ok(ProjectionBand { lower, upper })
}

// Addition-only disjoint-chunk suffix/prefix decomposition computes every
// circular block sum of length `len` in O(n * width) work and O(width) scratch.
// This avoids sliding-window prefix-sum subtraction (`P[j] - P[i]`), though
// signed standardized influence scores within a block are accumulated with
// plain `+=` rather than compensated summation.
fn circular_block_sums(data: &[f64], n: usize, width: usize, len: usize) -> Vec<f64> {
    let mut out = vec![0.0_f64; n * width];
    let mut acc = vec![0.0_f64; width];
    let num_chunks = n.div_ceil(len);
    for c in 0..num_chunks {
        let c_start = c * len;
        let c_end = (c + 1) * len;
        acc.fill(0.0);
        for pos in (c_start..c_end).rev() {
            let src_row = pos % n;
            let src = &data[src_row * width..(src_row + 1) * width];
            for (total, &val) in acc.iter_mut().zip(src) {
                *total += val;
            }
            if pos < n {
                out[pos * width..(pos + 1) * width].copy_from_slice(&acc);
            }
        }
        acc.fill(0.0);
        for offset in 1..len {
            let start = c_start + offset;
            if start >= n {
                break;
            }
            let add_row = (c_end + offset - 1) % n;
            let src = &data[add_row * width..(add_row + 1) * width];
            let dst = &mut out[start * width..(start + 1) * width];
            for (total, (&val, out_slot)) in acc.iter_mut().zip(src.iter().zip(dst.iter_mut())) {
                *total += val;
                *out_slot += *total;
            }
        }
    }
    out
}

fn sorted_unique<T: Ord + Copy>(values: &[T]) -> Vec<T> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

struct BlockLayout {
    n: usize,
    width: usize,
    block_len: usize,
    full_blocks: usize,
    tail_len: usize,
}

enum BlockSource<'a> {
    Direct(&'a [f64]),
    Precomputed { full: &'a [f64], tail: &'a [f64] },
}

fn add_row(sums: &mut [f64], table: &[f64], row: usize, width: usize) {
    let src = &table[row * width..(row + 1) * width];
    for (total, &score) in sums.iter_mut().zip(src) {
        *total += score;
    }
}

impl BlockSource<'_> {
    fn add_block(&self, sums: &mut [f64], start: usize, is_tail: bool, layout: &BlockLayout) {
        match self {
            Self::Precomputed { full, tail } => {
                let table = if is_tail { tail } else { full };
                add_row(sums, table, start, layout.width);
            }
            Self::Direct(data) => {
                let len = if is_tail {
                    layout.tail_len
                } else {
                    layout.block_len
                };
                for offset in 0..len {
                    add_row(sums, data, (start + offset) % layout.n, layout.width);
                }
            }
        }
    }
}

fn fill_score_grid(scores: &[Scores], first: i32, cells: usize, width: usize) -> Vec<f64> {
    let mut data = vec![0.; cells];
    for (j, column) in scores.iter().enumerate() {
        for (&date, &weight) in column {
            data[(i64::from(date) - i64::from(first)) as usize * width + j] = weight;
        }
    }
    data
}

fn should_use_block_sums(
    layout: &BlockLayout,
    cells: usize,
    replications: usize,
    baseline_work: usize,
) -> bool {
    let has_tail = layout.tail_len > 0;
    let extra_buffers = 1 + usize::from(has_tail);
    let total_workspace = cells
        .saturating_mul(1 + extra_buffers)
        .saturating_add(replications)
        .saturating_add(layout.width);
    let precompute_work = cells.saturating_mul(4 * extra_buffers);
    let resample_work = replications
        .saturating_mul(layout.full_blocks.saturating_add(usize::from(has_tail)))
        .saturating_mul(layout.width);
    let block_sum_work = precompute_work.saturating_add(resample_work);
    layout.block_len > 1
        && replications > 4
        && check_workspace(total_workspace).is_ok()
        && block_sum_work <= baseline_work
        && block_sum_work <= crate::checks::MAX_WORK
}

fn sample_maxima(
    source: &BlockSource<'_>,
    layout: &BlockLayout,
    boot: &ForecastBootstrap,
) -> Vec<f64> {
    let sampler = Pcg64Rng::index_sampler(layout.n);
    let mut rng = Pcg64Rng::new(boot.seed.into(), 0);
    let mut sums = vec![0_f64; layout.width];
    let mut maxima = Vec::with_capacity(boot.replications);
    for _ in 0..boot.replications {
        sums.fill(0.);
        for _ in 0..layout.full_blocks {
            source.add_block(&mut sums, sampler.sample(&mut rng), false, layout);
        }
        if layout.tail_len > 0 {
            source.add_block(&mut sums, sampler.sample(&mut rng), true, layout);
        }
        maxima.push(sums.iter().fold(0_f64, |s, x| s.max(x.abs())));
    }
    maxima
}

// Each series already contains the standardized influence of the original
// dates. Resample the same calendar blocks across the entire family, including
// zero influence where a date was missing. No pseudo lags cross a block join.
fn simultaneous(
    fit: &mut ProjectionFit,
    scores: &[Scores],
    boot: &ForecastBootstrap,
) -> Result<()> {
    let keys = scores.iter().flat_map(|s| s.keys().copied());
    let first = keys.clone().min().unwrap_or_default();
    let last = keys.max().unwrap_or_default();
    let n = usize::try_from(i64::from(last) - i64::from(first) + 1)
        .map_err(|_| Error::Validation("Projection calendar too wide".into()))?;
    let width = scores.len();
    let cells = n.saturating_mul(width);
    check_workspace(cells.saturating_add(boot.replications))?;
    metric::check_blocks(n, boot.block_length, boot.replications, fit.spec.level)?;
    let baseline_work = cells.saturating_mul(boot.replications);
    crate::checks::check_work(baseline_work, "Joint projection bootstrap")?;
    let data = fill_score_grid(scores, first, cells, width);
    let block_len = boot.block_length.min(n);
    let layout = BlockLayout {
        n,
        width,
        block_len,
        full_blocks: n / block_len,
        tail_len: n % block_len,
    };
    let mut maxima = if should_use_block_sums(&layout, cells, boot.replications, baseline_work) {
        let full_sums = circular_block_sums(&data, n, width, block_len);
        let tail_sums = if layout.tail_len > 0 {
            circular_block_sums(&data, n, width, layout.tail_len)
        } else {
            Vec::new()
        };
        let source = BlockSource::Precomputed {
            full: &full_sums,
            tail: &tail_sums,
        };
        sample_maxima(&source, &layout, boot)
    } else {
        sample_maxima(&BlockSource::Direct(&data), &layout, boot)
    };
    let critical = metric::critical_value(&mut maxima, fit.spec.level);
    if critical <= 0. || !critical.is_finite() {
        fit.band_unavailable = Some("Unresolved joint critical value".into());
        return Ok(());
    }
    for response in &mut fit.responses {
        if let (Some(point), Some(se)) = (response.effect, response.std_error) {
            response.simultaneous = Some(bounds(point, se, critical)?);
        }
    }
    fit.critical_value = Some(critical);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::causal::{local_projection_example, panel_projection_example};
    use finstack_quant_core::math::random::path_stream;

    // R 4.6.1, see tests/reference/projection.R. Independent QR with explicit
    // issuer dummies and a dense date-pair kernel, including IV residuals.
    fn check(value: Option<f64>, expected: f64) {
        let actual = value.expect("supported statistic");
        assert!(
            (actual - expected).abs() <= 1e-10 * expected.abs().max(1.),
            "{actual} vs {expected}"
        );
    }

    #[test]
    fn projection_registry_orders_local_then_panel_examples() -> Result<()> {
        use finstack_quant_core::schema::{ValidatorCache, find_schema_artifact};
        let artifact =
            find_schema_artifact(crate::schema::ARTIFACTS, "projection_fit.schema.json").unwrap();
        let document = artifact.generate()?;
        let examples = document["examples"].as_array().unwrap();
        assert_eq!(examples.len(), 2);
        let validator = ValidatorCache::new(crate::schema::ARTIFACTS);
        let local = local_projection(&local_projection_example())?;
        let panel = panel_projection(&panel_projection_example())?;
        assert_ne!(local.responses[0].rows, panel.responses[0].rows);
        for (example, expected) in examples.iter().zip([local, panel]) {
            assert!(!validator.validate_artifact(artifact, example)?.has_errors());
            let fit: ProjectionFit = serde_json::from_value(example.clone()).unwrap();
            assert_eq!(fit.responses[0].rows, expected.responses[0].rows);
            check(
                fit.responses[0].effect,
                expected.responses[0].effect.unwrap(),
            );
            check(fit.critical_value, expected.critical_value.unwrap());
        }
        Ok(())
    }

    fn impact(periods: i32) -> LocalProjectionSpec {
        let mut spec = local_projection_example();
        spec.spec.horizons = vec![0];
        spec.spec.lags = 0;
        spec.spec.bandwidth = 0;
        spec.rows = (0..periods)
            .map(|t| ProjectionRow {
                period: t,
                outcome: if t % 2 == 0 { 1. } else { -1. },
                shock: f64::from(t == 0),
                controls: vec![],
                instrument: None,
                state: None,
            })
            .collect();
        spec
    }

    fn unsupported(fit: &ProjectionFit) {
        let r = &fit.responses[0];
        assert!(r.effect.is_some());
        assert!(r.std_error.is_none() && r.pointwise.is_none() && r.simultaneous.is_none());
        assert!(r.unavailable.is_some() && fit.band_unavailable.is_some());
        assert!(r.first_stage_wald.is_none() && r.ar_p_value.is_none());
    }

    #[test]
    fn singleton_date_cannot_identify_shock_inference() -> Result<()> {
        let mut spec = impact(101);
        for instrumented in [false, true] {
            if instrumented {
                for r in &mut spec.rows {
                    r.instrument = Some(r.shock);
                    r.shock = if r.period / 2 % 2 == 0 { 1. } else { -1. };
                }
            }
            let local = local_projection(&spec)?;
            check(local.responses[0].effect, 1.);
            unsupported(&local);
            let panel = panel_projection(&PanelProjectionSpec {
                spec: spec.spec.clone(),
                rows: [spec.rows.clone(), spec.rows.clone()].concat(),
                entities: (0..202).map(|i| i / 101).collect(),
            })?;
            check(panel.responses[0].effect, 1.);
            unsupported(&panel);
        }
        Ok(())
    }

    #[test]
    fn delete_after_controls_and_prune_new_singletons() -> Result<()> {
        let mut spec = impact(101);
        for row in &mut spec.rows {
            let control = (row.period % 5) as f64;
            row.controls.push(control);
            row.shock += control;
        }
        unsupported(&local_projection(&spec)?);
        // One short issuer provides the sole conditional movement.
        let mut panel = panel_projection_example();
        panel.spec = spec.spec;
        panel.rows.truncate(14);
        panel.entities.truncate(14);
        for r in &mut panel.rows[..12] {
            r.shock = 1.;
        }
        unsupported(&panel_projection(&panel)?);
        Ok(())
    }

    #[test]
    fn numerical_noise_is_not_score_support() -> Result<()> {
        for n in [4, 100] {
            let mut spec = impact(n);
            for (i, row) in spec.rows.iter_mut().enumerate() {
                row.shock = [-1., 0., 1., 0.][i % 4];
                row.outcome = [-3., 1., 3., -1.][i % 4];
            }
            let fit = local_projection(&spec)?;
            check(fit.responses[0].effect, 3.);
            unsupported(&fit);
        }
        Ok(())
    }

    #[test]
    fn joint_date_intersection_can_lose_support_despite_valid_horizons() -> Result<()> {
        let mut spec = impact(18);
        spec.rows.retain(|r| !matches!(r.period, 8 | 11 | 15));
        for r in &mut spec.rows {
            r.shock = f64::from(matches!(r.period, 0 | 6 | 7 | 9 | 10));
            r.outcome = (r.period * r.period % 13) as f64;
        }
        spec.spec.horizons = vec![1, 2];
        spec.spec.bootstrap.as_mut().unwrap().block_length = 3;
        let fit = local_projection(&spec)?;
        assert!(
            fit.responses
                .iter()
                .all(|r| r.pointwise.is_some() && r.simultaneous.is_none())
        );
        assert!(fit.band_unavailable.unwrap().contains("date 0"));
        Ok(())
    }

    #[test]
    fn matches_horizon_regressions_and_calendar_hac() -> Result<()> {
        let mut spec = local_projection_example();
        let fit = local_projection(&spec)?;
        let a = &fit.responses[0];
        let b = &fit.responses[1];
        check(a.effect, -0.4860118676384116);
        check(a.std_error, 0.2883989189620417);
        check(b.effect, -0.003567464721737576);
        check(b.std_error, 0.41955583820311526);
        assert_eq!(a.rows, (1..12).collect::<Vec<_>>());
        assert_eq!(b.rows, (1..11).collect::<Vec<_>>());
        assert_eq!(fit, local_projection(&spec)?);
        for r in &fit.responses {
            let band = r.simultaneous.expect("joint band");
            check(
                Some((band.upper - band.lower) / (2. * r.std_error.unwrap())),
                fit.critical_value.unwrap(),
            );
        }
        spec.spec.cumulative = true;
        let cumulative = local_projection(&spec)?;
        check(cumulative.responses[1].effect, -0.54748691929602);
        check(cumulative.responses[1].std_error, 0.2919482803812107);
        Ok(())
    }

    #[test]
    fn matches_panel_dummy_fit_and_whole_date_scores() -> Result<()> {
        let mut spec = panel_projection_example();
        let fit = panel_projection(&spec)?;
        check(fit.responses[0].effect, -0.3683322537672783);
        check(fit.responses[0].std_error, 0.2934897894190672);
        check(fit.responses[1].effect, -0.04435630973847929);
        check(fit.responses[1].std_error, 0.43994296249112713);
        assert_eq!(fit.responses[0].dates, 11);
        assert_eq!(fit.responses[0].rows.len(), 22);
        spec.entities.reverse();
        spec.rows.reverse();
        let reversed = panel_projection(&spec)?;
        assert_eq!(fit.critical_value, reversed.critical_value);
        assert_eq!(fit.responses[1].effect, reversed.responses[1].effect);
        Ok(())
    }

    #[test]
    fn first_stage_relevance_and_weak_robust_zero_test() -> Result<()> {
        let mut spec = local_projection_example();
        for r in &mut spec.rows {
            r.instrument = Some(r.shock);
        }
        let exact = local_projection(&spec)?;
        check(exact.responses[0].effect, -0.4860118676384116);
        assert!(exact.responses[0].first_stage_wald.is_none());
        assert!(
            exact.responses[0].unavailable.is_some() && exact.responses[0].simultaneous.is_some()
        );
        for r in &mut spec.rows {
            r.instrument = Some(r.shock + f64::from(r.period % 3) * 0.4);
        }
        let strong = local_projection(&spec)?;
        let iv = &strong.responses[0];
        check(iv.effect, -0.3755326050458526);
        check(iv.std_error, 0.2862629406814035);
        check(iv.first_stage_wald, 1055.325474188292);
        check(iv.ar_p_value, 0.2023414415801928);
        for r in &mut spec.rows {
            r.instrument = Some(f64::from(r.period % 2));
        }
        let weak = local_projection(&spec)?;
        let iv = &weak.responses[0];
        check(iv.effect, 0.07235621521335585);
        check(iv.first_stage_wald, 0.16819466188421062);
        check(iv.ar_p_value, 0.9774816281850486);
        assert!(iv.std_error.is_none() && iv.pointwise.is_none());
        assert!(iv.unavailable.is_some() && weak.band_unavailable.is_some());
        Ok(())
    }

    #[test]
    fn states_use_only_the_previous_observation_and_allow_sparse_support() -> Result<()> {
        let mut spec = local_projection_example();
        spec.spec.horizons = vec![0];
        spec.spec.lags = 0;
        for (i, r) in spec.rows.iter_mut().enumerate() {
            r.state = Some(i % 2 == 1);
            r.outcome = 1. + r.shock * if i % 2 == 1 { 3. } else { -2. };
        }
        let prior = local_projection(&spec)?;
        check(prior.responses[0].effect, 3.);
        check(prior.responses[1].effect, -2.);
        assert!(prior.responses.iter().all(|r| r.std_error.is_none()));
        spec.rows[11].state = Some(false);
        assert_eq!(prior, local_projection(&spec)?);
        for r in &mut spec.rows {
            r.state = Some(r.period == 1);
        }
        let sparse = local_projection(&spec)?;
        assert!(sparse.responses[0].effect.is_some());
        assert!(sparse.responses[1].effect.is_none());
        assert_eq!(sparse.responses[1].rows, vec![2]);
        Ok(())
    }

    #[test]
    fn time_gaps_and_unsupported_horizons_are_visible() -> Result<()> {
        let mut spec = local_projection_example();
        spec.spec.bootstrap = None;
        spec.spec.horizons = vec![2, 1000];
        spec.rows.remove(4);
        let levels = local_projection(&spec)?;
        assert!(levels.responses[0].rows.contains(&3));
        assert!(!levels.responses[0].rows.contains(&4)); // missing lag at t=5
        assert!(levels.responses[1].unavailable.is_some());
        spec.spec.cumulative = true;
        let cumulative = local_projection(&spec)?;
        assert!(!cumulative.responses[0].rows.contains(&3));
        assert_eq!(cumulative.responses[0].bandwidth, 2);
        Ok(())
    }

    #[test]
    fn moving_average_impulses_and_null_have_plausible_coverage() -> Result<()> {
        // iid shocks, y[t] = 1.25 x[t] - 0.5 x[t-1] + u[t]. The response
        // dies after one lag. Four Monte Carlo standard errors at p=95%.
        const SAMPLES: usize = 128;
        let target = [1.25, -0.5, 0.];
        let mut covered = [0; 4];
        let mut effects = [Vec::new(), Vec::new(), Vec::new()];
        for stream in 0..SAMPLES {
            let mut rng = Pcg64Rng::new(20261215, path_stream(stream as u64));
            let mut spec = local_projection_example();
            spec.rows.clear();
            spec.spec.horizons = vec![0, 1, 2];
            spec.spec.lags = 0;
            spec.spec.bootstrap = Some(ForecastBootstrap {
                seed: 61100 + stream as u32,
                block_length: 4,
                replications: 199,
            });
            let mut last = rng.normal(0., 1.)?;
            for period in 0..240 {
                let shock = rng.normal(0., 1.)?;
                spec.rows.push(ProjectionRow {
                    period,
                    shock,
                    outcome: 1.25 * shock - 0.5 * last + rng.normal(0., 1.)?,
                    controls: vec![],
                    instrument: None,
                    state: None,
                });
                last = shock;
            }
            let fit = local_projection(&spec)?;
            assert_eq!(fit.responses.len(), 3);
            let mut all = true;
            for (i, r) in fit.responses.iter().enumerate() {
                let covers = |b: ProjectionBand| b.lower <= target[i] && target[i] <= b.upper;
                covered[i] += usize::from(covers(r.pointwise.unwrap()));
                all &= covers(r.simultaneous.unwrap());
                effects[i].push(r.effect.unwrap());
            }
            covered[3] += usize::from(all);
        }
        // Four binomial standard errors around 95% of 128 trials.
        for hits in covered {
            assert!((112..=128).contains(&hits), "{hits}");
        }
        for (series, expected) in effects.iter().zip(target) {
            assert_eq!(series.len(), SAMPLES);
            assert!((mean(series)?.unwrap() - expected).abs() < 0.05);
        }
        Ok(())
    }

    // Prespecified simultaneous 99% exact-binomial ranges. See reference/projection.R.
    #[test]
    #[ignore = "2,000 histories per OLS/IV design with 399 shared bootstrap draws"]
    fn projection_qualification() -> Result<()> {
        for design in 0..2 {
            let mut coverage = [0; 4];
            let mut available = 0;
            for stream in 0..2000 {
                let mut rng = Pcg64Rng::new(904040 + design, path_stream(stream));
                let mut spec = local_projection_example();
                spec.rows.clear();
                spec.spec.horizons = vec![0, 1, 2];
                spec.spec.lags = 0;
                spec.spec.bootstrap = Some(ForecastBootstrap {
                    seed: 61100 + stream as u32,
                    block_length: 4,
                    replications: 399,
                });
                let mut last = rng.normal(0., 1.)?;
                for period in 0..1200 {
                    let z = rng.normal(0., 1.)?;
                    let shock = if design == 0 {
                        z
                    } else {
                        0.8 * z + 0.6 * rng.normal(0., 1.)?
                    };
                    spec.rows.push(ProjectionRow {
                        period,
                        shock,
                        outcome: 1.25 * shock - 0.5 * last + rng.normal(0., 1.)?,
                        controls: vec![],
                        instrument: (design == 1).then_some(z),
                        state: None,
                    });
                    last = shock;
                }
                let fit = local_projection(&spec)?;
                if fit.critical_value.is_none() {
                    continue;
                }
                available += 1;
                let mut joint = true;
                for (i, (r, target)) in fit.responses.iter().zip([1.25, -0.5, 0.]).enumerate() {
                    let covers = |b: ProjectionBand| b.lower <= target && target <= b.upper;
                    coverage[i] += usize::from(covers(r.pointwise.unwrap()));
                    joint &= covers(r.simultaneous.unwrap());
                }
                coverage[3] += usize::from(joint);
            }
            eprintln!("design {design}, available {available}, coverage {coverage:?}");
            assert_eq!(available, 2000);
            assert!(coverage.iter().all(|v| (1867..=1930).contains(v)));
        }
        Ok(())
    }

    #[test]
    fn invalid_columns_keys_and_bootstrap_are_rejected() {
        let mut spec = local_projection_example();
        spec.rows[0].instrument = Some(2.);
        assert!(local_projection(&spec).is_err());
        spec.rows[0].instrument = None;
        spec.spec.bootstrap.as_mut().unwrap().block_length = 1;
        assert!(local_projection(&spec).is_err());
        let mut spec = panel_projection_example();
        spec.entities[0] = spec.entities[12];
        assert!(panel_projection(&spec).is_err());
        spec.entities.pop();
        assert!(panel_projection(&spec).is_err());
    }

    #[test]
    fn circular_block_sums_matches_fixed_references() {
        const WIDTH: usize = 2;
        let cases: &[(usize, usize, &[f64], &[f64])] = &[
            (
                5,
                3,
                &[-11.0, 6.0, -6.0, 11.0, -1.0, -13.0, 4.0, -8.0, 9.0, -3.0],
                &[-18.0, 4.0, -3.0, -10.0, 12.0, -24.0, 2.0, -5.0, -8.0, 14.0],
            ),
            (
                7,
                1,
                &[
                    -11.0, 6.0, -6.0, 11.0, -1.0, -13.0, 4.0, -8.0, 9.0, -3.0, 14.0, 2.0, -10.0,
                    7.0,
                ],
                &[
                    -11.0, 6.0, -6.0, 11.0, -1.0, -13.0, 4.0, -8.0, 9.0, -3.0, 14.0, 2.0, -10.0,
                    7.0,
                ],
            ),
            (
                7,
                7,
                &[
                    -11.0, 6.0, -6.0, 11.0, -1.0, -13.0, 4.0, -8.0, 9.0, -3.0, 14.0, 2.0, -10.0,
                    7.0,
                ],
                &[
                    -1.0, 2.0, -1.0, 2.0, -1.0, 2.0, -1.0, 2.0, -1.0, 2.0, -1.0, 2.0, -1.0, 2.0,
                ],
            ),
            (
                11,
                4,
                &[
                    -11.0, 6.0, -6.0, 11.0, -1.0, -13.0, 4.0, -8.0, 9.0, -3.0, 14.0, 2.0, -10.0,
                    7.0, -5.0, 12.0, 0.0, -12.0, 5.0, -7.0, 10.0, -2.0,
                ],
                &[
                    -14.0, -4.0, 6.0, -13.0, 26.0, -22.0, 17.0, -2.0, 8.0, 18.0, -1.0, 9.0, -10.0,
                    0.0, 10.0, -9.0, 4.0, -15.0, -2.0, 8.0, -8.0, 2.0,
                ],
            ),
        ];
        for &(n, len, data, expected) in cases {
            let got = circular_block_sums(data, n, WIDTH, len);
            assert_eq!(got.as_slice(), expected, "mismatch for n={n}, len={len}");
        }
    }

    #[test]
    fn unknown_options_field_is_rejected_by_serde() -> Result<()> {
        let with_options = |mut value: serde_json::Value| {
            let inner = value.as_object().unwrap()["spec"].clone();
            value
                .as_object_mut()
                .unwrap()
                .insert("options".into(), inner);
            value
        };

        let local = with_options(serde_json::to_value(local_projection_example()).unwrap());
        let err = serde_json::from_value::<LocalProjectionSpec>(local)
            .expect_err("removed options field must be rejected on LocalProjectionSpec");
        assert!(
            err.to_string().contains("unknown field `options`"),
            "unexpected error: {err}"
        );

        let panel = with_options(serde_json::to_value(panel_projection_example()).unwrap());
        let err = serde_json::from_value::<PanelProjectionSpec>(panel)
            .expect_err("removed options field must be rejected on PanelProjectionSpec");
        assert!(
            err.to_string().contains("unknown field `options`"),
            "unexpected error: {err}"
        );

        let fit = with_options(
            serde_json::to_value(local_projection(&local_projection_example())?).unwrap(),
        );
        let err = serde_json::from_value::<ProjectionFit>(fit)
            .expect_err("removed options field must be rejected on ProjectionFit");
        assert!(
            err.to_string().contains("unknown field `options`"),
            "unexpected error: {err}"
        );
        Ok(())
    }
}
