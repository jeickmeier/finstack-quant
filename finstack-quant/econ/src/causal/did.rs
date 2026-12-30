//! Balanced-panel difference-in-differences with never-treated comparisons.
//!
//! Based on Callaway and Sant'Anna (2021), *Difference-in-Differences with
//! Multiple Time Periods*, doi:10.1016/j.jeconom.2020.12.001.

use crate::{normal_critical, panel::sorted_rows};
use finstack_quant_core::{
    Error, Result,
    math::{MAX_WORKSPACE_BYTES, stats::mean, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Observation keys and interval coverage for an unadjusted adoption study.
///
/// Both key vectors must have the same length as the observation vectors.
/// Use the same calendar scale across entities. For [`crate::did()`], gaps
/// preserve calendar distance and each cohort needs the date immediately
/// before onset. [`crate::adoption()`] and [`crate::bacon()`] require a
/// consecutive calendar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DidSpec {
    /// Entity codes in outcome row order. Each entity must have the same dates.
    pub entities: Vec<i32>,
    /// Integer calendar periods. A difference of one denotes one time step.
    pub periods: Vec<i32>,
    /// Two-sided pointwise confidence level, strictly between zero and one.
    pub level: f64,
}

/// An outcome contrast and its pointwise normal interval in outcome units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DidEstimate {
    /// Estimated contrast relative to the last period before adoption.
    pub estimate: f64,
    /// Standard error across independent entities, absent for unsupported contrasts.
    pub std_error: Option<f64>,
    /// Lower pointwise confidence limit, absent with the standard error.
    pub lower: Option<f64>,
    /// Upper pointwise confidence limit, absent with the standard error.
    pub upper: Option<f64>,
    /// Reason uncertainty is withheld, absent when available. The reference has known zero bounds.
    pub unavailable: Option<String>,
}

/// One cohort's change from its baseline minus the never-treated change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DidCell {
    /// First calendar period in which this cohort receives treatment.
    pub cohort: i32,
    /// Calendar period compared with the cohort's baseline.
    pub period: i32,
    /// Signed calendar difference `period - cohort`. The reference is −1.
    pub event_time: i32,
    /// True before adoption, including the normalized reference period.
    pub pre: bool,
    /// Number of entities in this adoption cohort.
    pub units: usize,
    /// Share of the supported cohort population at this event time.
    pub event_weight: f64,
    /// Share of all treated observations. Zero before adoption.
    pub simple_weight: f64,
    /// Pre-treatment contrast or post-treatment average effect on the treated.
    pub effect: DidEstimate,
}

/// Cohort-size-weighted contrast for a supported event time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DidEvent {
    /// Calendar periods since adoption, negative for pre-treatment contrasts.
    pub event_time: i32,
    /// Total number of entities in cohorts observed at this event time.
    pub units: usize,
    /// Count of adoption cohorts observed at this signed event time.
    pub cohorts: usize,
    /// Weighted contrast. The reference at −1 is identically zero.
    pub effect: DidEstimate,
}

/// Group-time and event-time results with joint entity-level uncertainty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DidFit {
    /// Cohort-date contrasts ordered by adoption date, then observation date.
    pub cells: Vec<DidCell>,
    /// Supported signed horizons in ascending order. An absent horizon has no
    /// support and cannot be estimated. Calendar gaps are preserved.
    pub events: Vec<DidEvent>,
    /// Average effect across all treated observations, weighted by cohort size.
    pub simple: DidEstimate,
    /// Raw influence covariance in squared outcome units, indexed by `names` on both axes.
    /// Retained for diagnostics even when singleton groups preclude inference.
    pub covariance: Vec<Vec<f64>>,
    /// Ordered axis names for all cells, followed by events and the simple effect.
    pub names: Vec<String>,
    /// Number of input rows. All observations are retained.
    pub observations: usize,
    /// Number of distinct entities, including controls.
    pub units: usize,
    /// Number of never-treated entities used for every comparison.
    pub controls: usize,
    /// Two-sided coverage of each pointwise normal interval.
    pub level: f64,
}

/// Estimate two-period or staggered-adoption difference-in-differences.
///
/// Every cohort uses its own period just before adoption as the reference.
/// Treatment must be absorbing. A causal interpretation assumes no anticipation
/// and parallel untreated outcome trends between each adoption cohort and the
/// never-treated controls. Inference treats entities as independent and allows
/// arbitrary within-entity dependence. Each interval has pointwise coverage.
/// Except at the deterministic reference (event time −1), uncertainty requires
/// at least two controls and two entities in each contributing adoption cohort.
///
/// # Arguments
///
/// * `y` - Finite observed outcomes in consistent units. Supply one value per
///   entity-period pair, aligned with `treated` and the keys in `spec`. Input rows
///   may be in any common order.
/// * `treated` - Boolean exposure flag for each outcome. Each adopting entity needs
///   an untreated baseline immediately before first exposure and remains exposed
///   thereafter. Keep at least one never-treated entity for comparisons.
/// * `spec` - Use [`crate::DidSpec`] to identify units and integer calendar periods
///   on a common balanced panel, with each key appearing once. One period unit is one
///   event step. Set the two-sided pointwise coverage as a fraction strictly between
///   zero and one.
///
/// # Returns
///
/// Cohort-date and event-time contrasts, an average over treated rows,
/// and their joint influence covariance. Singleton groups can leave a
/// point estimate with no interval. For equal weighting across supported
/// post-entry point estimates see [`crate::adoption()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{did, DidSpec};
///
/// let design = DidSpec {
///     entities: vec![0, 0, 1, 1, 2, 2, 3, 3],
///     periods: vec![0, 1, 0, 1, 0, 1, 0, 1], level: 0.95,
/// };
/// let fit = did(
///     &[2., 6., 3., 5., 1., 1., 2., 4.],
///     &[false, true, false, true, false, false, false, false],
///     &design,
/// )?;
/// assert_eq!(fit.controls, 2);
/// assert_eq!(fit.events[0].event_time, -1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns a validation error for malformed data, missing comparisons or
/// unsupported timing, and a computation error for an excessive workspace,
/// excessive covariance work or unrepresentable arithmetic.
///
/// # References
///
/// Callaway and Sant’Anna (2021), [Difference-in-Differences with Multiple
/// Time Periods](https://doi.org/10.1016/j.jeconom.2020.12.001) develops
/// group-time effects and their aggregation. This implementation uses never-treated
/// controls and a last-untreated reference period.
pub fn did(y: &[f64], treated: &[bool], spec: &DidSpec) -> Result<DidFit> {
    let critical = normal_critical(spec.level)?;
    let panel = Panel::new(y, treated, spec)?;
    let count = panel.groups.len() * panel.periods.len();
    check_budget(y.len(), count + 1, panel.adoption.len())?;
    let cells = panel.contrasts()?;
    let mut by_event = BTreeMap::<i32, Vec<usize>>::new();
    let mut post = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        by_event.entry(cell.horizon).or_default().push(index);
        if cell.horizon >= 0 {
            post.push(index);
        }
    }
    let dim = count + by_event.len() + 1;
    check_budget(y.len(), dim, panel.adoption.len())?;
    let mut aggregates = by_event
        .values()
        .map(|members| Aggregate::new(members, &cells))
        .collect::<Result<Vec<_>>>()?;
    aggregates.push(Aggregate::new(&post, &cells)?);
    let covariance = panel.covariance(&cells, &aggregates)?;
    let interval = |i: usize, value: f64, members: &[usize]| -> Result<DidEstimate> {
        if let Some(reason) = support_gap(members, &cells, panel.controls.len()) {
            return Ok(DidEstimate {
                estimate: value,
                std_error: None,
                lower: None,
                upper: None,
                unavailable: Some(reason.into()),
            });
        }
        let std_error = covariance[i][i].sqrt();
        let lower = crate::ensure_finite_computation(value - critical * std_error, FINITE_ERROR)?;
        let upper = crate::ensure_finite_computation(value + critical * std_error, FINITE_ERROR)?;
        Ok(DidEstimate {
            estimate: value,
            std_error: Some(std_error),
            lower: Some(lower),
            upper: Some(upper),
            unavailable: None,
        })
    };
    let mut names = Vec::with_capacity(dim);
    let mut results = Vec::with_capacity(count);
    let simple_units = aggregates[by_event.len()].units;
    for (i, cell) in cells.iter().enumerate() {
        let cohort = panel.periods[cell.group];
        let period = panel.periods[cell.date];
        names.push(format!("cell({cohort},{period})"));
        results.push(DidCell {
            cohort,
            period,
            event_time: cell.horizon,
            pre: cell.horizon < 0,
            units: cell.units,
            event_weight: 0.0,
            simple_weight: if cell.horizon >= 0 {
                cell.units as f64 / simple_units as f64
            } else {
                0.0
            },
            effect: interval(i, cell.effect, &[i])?,
        });
    }
    let mut events = Vec::with_capacity(by_event.len());
    for (i, (&event_time, members)) in by_event.iter().enumerate() {
        let aggregate = &aggregates[i];
        for &j in members {
            results[j].event_weight = cells[j].units as f64 / aggregate.units as f64;
        }
        names.push(format!("event({event_time})"));
        events.push(DidEvent {
            event_time,
            units: aggregate.units,
            cohorts: members.len(),
            effect: interval(count + i, aggregate.effect, members)?,
        });
    }
    names.push("simple".into());
    Ok(DidFit {
        cells: results,
        events,
        simple: interval(dim - 1, aggregates[by_event.len()].effect, &post)?,
        covariance,
        names,
        observations: y.len(),
        units: panel.adoption.len(),
        controls: panel.controls.len(),
        level: spec.level,
    })
}

// All members have positive weight. Cohort-share variation can contribute
// positive raw variance even when within-group variation cannot be estimated.
fn support_gap(members: &[usize], cells: &[Contrast], controls: usize) -> Option<&'static str> {
    if members.iter().all(|&j| cells[j].horizon == -1) {
        return None;
    }
    let singleton = members.iter().any(|&j| cells[j].units == 1);
    match (singleton, controls == 1) {
        (true, true) => Some("Only one never-treated control and a single-entity adoption cohort"),
        (true, false) => Some("A contributing adoption cohort contains only one entity"),
        (false, true) => Some("Only one never-treated control"),
        (false, false) => None,
    }
}

// Conservative bound on sorted row indices, group lists, temporary changes,
// labels, cell and event records with support reasons, one influence vector,
// and the dense output.
// Estimate in u128 so unsupported dimensions fail before allocation on wasm32.
fn check_budget(rows: usize, dim: usize, units: usize) -> Result<()> {
    let d = dim as u128;
    let bytes = 128 * rows as u128 + 640 * d + 8 * d * d;
    let products = units as u128 * d * (d + 1) / 2;
    if bytes > MAX_WORKSPACE_BYTES as u128 || products > crate::MAX_WORK as u128 {
        return Err(Error::Validation(format!(
            "DiD workspace or covariance work limit exceeded ({rows} rows, {dim} estimates, {units} units)"
        )));
    }
    Ok(())
}

const FINITE_ERROR: &str = "DiD contrast or uncertainty exceeded finite range";

struct Panel<'a> {
    y: &'a [f64],
    rows: Vec<usize>,
    periods: Vec<i32>,
    adoption: Vec<Option<usize>>,
    groups: BTreeMap<usize, Vec<usize>>,
    controls: Vec<usize>,
}

struct Contrast {
    group: usize,
    date: usize,
    horizon: i32,
    units: usize,
    treated_change: f64,
    control_change: f64,
    effect: f64,
}

struct Aggregate<'a> {
    members: &'a [usize],
    units: usize,
    effect: f64,
}

impl<'a> Aggregate<'a> {
    fn new(members: &'a [usize], cells: &[Contrast]) -> Result<Self> {
        let units = members.iter().map(|&j| cells[j].units).sum::<usize>();
        let effect = neumaier_sum(
            members
                .iter()
                .map(|&j| cells[j].effect * (cells[j].units as f64 / units as f64)),
        )?;
        Ok(Self {
            members,
            units,
            effect,
        })
    }
}

impl<'a> Panel<'a> {
    fn new(y: &'a [f64], treated: &[bool], spec: &DidSpec) -> Result<Self> {
        if treated.len() != y.len()
            || spec.entities.len() != y.len()
            || spec.periods.len() != y.len()
            || y.is_empty()
        {
            return Err(Error::Validation(
                "DiD requires nonempty matching outcome, exposure and key columns".into(),
            ));
        }
        check_budget(y.len(), 0, 0)?;
        if let Some(i) = y.iter().position(|v| !v.is_finite()) {
            return Err(Error::Validation(format!(
                "DiD outcome at row {i} is not finite"
            )));
        }
        let rows = sorted_rows(&spec.entities, &spec.periods)?;
        let periods = rows
            .iter()
            .take_while(|&&i| spec.entities[i] == spec.entities[rows[0]])
            .map(|&i| spec.periods[i])
            .collect::<Vec<_>>();
        let mut groups = BTreeMap::<usize, Vec<usize>>::new();
        let mut controls = Vec::new();
        let mut adoption = Vec::new();
        for (unit, block) in rows
            .chunk_by(|&i, &j| spec.entities[i] == spec.entities[j])
            .enumerate()
        {
            let entity = spec.entities[block[0]];
            if block
                .iter()
                .map(|&i| spec.periods[i])
                .ne(periods.iter().copied())
            {
                return Err(Error::Validation(format!(
                    "DiD requires a balanced panel, check entity {entity}"
                )));
            }
            let group = block.iter().position(|&i| treated[i]);
            if let Some(g) = group {
                if g == 0 || periods[g].checked_sub(1) != Some(periods[g - 1]) {
                    return Err(Error::Validation(format!(
                        "DiD lacks the period before adoption for entity {entity}"
                    )));
                }
                if block[g..].iter().any(|&i| !treated[i]) {
                    return Err(Error::Validation(format!(
                        "DiD treatment reverses for entity {entity}"
                    )));
                }
                groups.entry(g).or_default().push(unit);
            } else {
                controls.push(unit);
            }
            adoption.push(group);
        }
        if controls.is_empty() || groups.is_empty() {
            return Err(Error::Validation(
                "DiD requires treated and never-treated entities".into(),
            ));
        }
        Ok(Self {
            y,
            rows,
            periods,
            adoption,
            groups,
            controls,
        })
    }

    fn change(&self, unit: usize, date: usize, group: usize) -> Result<f64> {
        let start = unit * self.periods.len();
        let current = self.y[self.rows[start + date]];
        let baseline = self.y[self.rows[start + group - 1]];
        crate::ensure_finite_computation(current - baseline, FINITE_ERROR)
    }

    fn contrasts(&self) -> Result<Vec<Contrast>> {
        let mut cells = Vec::with_capacity(self.groups.len() * self.periods.len());
        let mut changes = Vec::new();
        for (&group, members) in &self.groups {
            for (date, &period) in self.periods.iter().enumerate() {
                let horizon = period.checked_sub(self.periods[group]).ok_or_else(|| {
                    Error::Validation(
                        "DiD calendar difference exceeds the signed 32-bit range".into(),
                    )
                })?;
                let mut average = |units: &[usize]| {
                    changes.clear();
                    for &unit in units {
                        changes.push(self.change(unit, date, group)?);
                    }
                    mean(&changes)?.ok_or_else(|| Error::Internal("DiD empty comparison".into()))
                };
                let treated_change = average(members)?;
                let control_change = average(&self.controls)?;
                cells.push(Contrast {
                    group,
                    date,
                    horizon,
                    units: members.len(),
                    treated_change,
                    control_change,
                    effect: crate::ensure_finite_computation(
                        treated_change - control_change,
                        FINITE_ERROR,
                    )?,
                });
            }
        }
        Ok(cells)
    }

    fn covariance(
        &self,
        cells: &[Contrast],
        aggregates: &[Aggregate<'_>],
    ) -> Result<Vec<Vec<f64>>> {
        let dim = cells.len() + aggregates.len();
        let mut cov = vec![vec![0.0; dim]; dim];
        let mut score = vec![0.0; dim];
        // Each entry is the entity influence divided by the panel's entity
        // count. Summing outer products gives the covariance of the estimates.
        let mut saw_nonzero = vec![false; dim];
        for (unit, &adoption) in self.adoption.iter().enumerate() {
            for (j, cell) in cells.iter().enumerate() {
                score[j] = match adoption {
                    None => {
                        (cell.control_change - self.change(unit, cell.date, cell.group)?)
                            / self.controls.len() as f64
                    }
                    Some(g) if g == cell.group => {
                        (self.change(unit, cell.date, cell.group)? - cell.treated_change)
                            / cell.units as f64
                    }
                    Some(_) => 0.0,
                };
            }
            for (k, agg) in aggregates.iter().enumerate() {
                // The second term differentiates the empirical cohort weights.
                // A treated entity contributes once per eligible cell.
                score[cells.len() + k] = neumaier_sum(agg.members.iter().map(|&j| {
                    let cell = &cells[j];
                    let share = cell.units as f64 / agg.units as f64;
                    let shift = if adoption == Some(cell.group) {
                        (cell.effect - agg.effect) / agg.units as f64
                    } else {
                        0.0
                    };
                    share * score[j] + shift
                }))
                .map_err(|_| {
                    Error::Computation("DiD aggregate influence exceeded finite range".into())
                })?;
            }
            for (i, &a) in score.iter().enumerate() {
                if a == 0.0 {
                    continue;
                }
                saw_nonzero[i] = true;
                for (entry, &b) in cov[i][..=i].iter_mut().zip(&score) {
                    *entry = a.mul_add(b, *entry);
                }
            }
        }
        for i in 0..dim {
            let (previous, rest) = cov.split_at_mut(i);
            let row = &rest[0];
            if row[i] == 0.0 && saw_nonzero[i] {
                return Err(Error::Computation(
                    "DiD variance contribution underflowed".into(),
                ));
            }
            crate::ensure_finite_computation(row[i], FINITE_ERROR)?;
            for (earlier, &value) in previous.iter_mut().zip(row) {
                earlier[i] = crate::ensure_finite_computation(value, FINITE_ERROR)?;
            }
        }
        Ok(cov)
    }
}
