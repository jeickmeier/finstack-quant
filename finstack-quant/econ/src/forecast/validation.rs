//! Validate replay structure before selecting any decision's information set.

use crate::{
    ForecastRow, ForecastSchedule, QuarterlyForecastSpec, check_level, check_names,
    check_workspace,
    forecast::{nowcast, scenarios::validate_scenarios},
};
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

const MAX_HORIZON: u32 = 40;
const MAX_HISTORY: usize = 10_000;
const MAX_REPLAY_WORK: usize = 1_000_000_000;

fn invalid(reason: &str) -> Error {
    Error::Validation(reason.into())
}

/// Check the fiscal boundaries of a live, archived or reconstructed decision.
///
/// # Arguments
///
/// * `cutoff` - Last visible information day, measured since 1970-01-01.
/// * `decision` - Issue decision day, strictly after the information cutoff.
/// * `previous_end` - Latest known earlier fiscal close, if available, on the same day axis.
/// * `origin_end` - Last day of the stated fiscal origin.
/// * `forward` - True if the target is later than the origin. Only a current-period
///   estimate can be made after close. Callers separately verify first publication.
pub(crate) fn eligible_slot(
    cutoff: i32,
    decision: i32,
    previous_end: Option<i32>,
    origin_end: i32,
    forward: bool,
) -> bool {
    cutoff < decision
        && previous_end.is_none_or(|end| end < decision)
        && (!forward || decision <= origin_end)
}

fn internal_model(name: &str) -> bool {
    super::engine::supports_scenario(name) || matches!(name, "seasonal" | "arima" | "quantile")
}

fn models(spec: &QuarterlyForecastSpec) -> Result<()> {
    if spec.issuers.is_empty()
        || spec.targets.is_empty()
        || spec.models.is_empty()
        || spec.decisions.is_empty()
    {
        return Err(invalid(
            "Forecast requires issuers, targets, models and decisions",
        ));
    }
    check_names(&spec.issuers, false)?;
    if spec.issuers.iter().any(|s| s == "macro") {
        return Err(invalid(
            "The macro entity is reserved for common economic releases",
        ));
    }
    let mut names = BTreeSet::new();
    for name in &spec.models {
        if name.trim().is_empty() || name == "__proto__" || !names.insert(name.as_str()) {
            return Err(invalid(
                "Forecast models must have unique nonblank names other than __proto__",
            ));
        }
    }
    let mut blends = BTreeSet::new();
    for blend in &spec.combinations {
        blend.spec.validate()?;
        if blend.name.trim().is_empty()
            || blend.name == "__proto__"
            || names.contains(blend.name.as_str())
            || !blends.insert(&blend.name)
            || blend
                .spec
                .models
                .iter()
                .any(|m| !names.contains(m.as_str()))
        {
            return Err(invalid(
                "Forecast combinations need distinct output names and declared input models",
            ));
        }
        if blend.spec.distribution
            && (spec.simulation.is_none()
                || blend
                    .spec
                    .models
                    .iter()
                    .any(|m| !matches!(m.as_str(), "dynamic" | "pooled")))
        {
            return Err(invalid(
                "A distributional combination requires simulated dynamic and pooled components",
            ));
        }
    }
    if let Some(simulation) = &spec.simulation {
        simulation.validate()?;
    }
    if let Some(options) = &spec.bootstrap {
        check_level(options.level)?;
        if options.replications < 2
            || options.clusters.as_ref().is_some_and(|ids| {
                ids.len() != spec.calendar.len() || ids.windows(2).all(|w| w[0] == w[1])
            })
        {
            return Err(invalid(
                "Forecast bootstrap needs at least two replications and, when clustering, one code per calendar row and at least two clusters",
            ));
        }
    }
    Ok(())
}

fn series(spec: &QuarterlyForecastSpec) -> Result<u32> {
    let mut units = BTreeMap::new();
    for driver in &spec.drivers {
        if driver.name.trim().is_empty()
            || driver.unit.trim().is_empty()
            || units
                .insert(driver.name.as_str(), driver.unit.as_str())
                .is_some()
        {
            return Err(invalid(
                "Forecast drivers must have unique names and nonblank units",
            ));
        }
    }
    let mut targets = BTreeSet::new();
    for target in &spec.targets {
        if target.name.trim().is_empty()
            || target.unit.trim().is_empty()
            || !targets.insert(&target.name)
            || units
                .get(target.name.as_str())
                .is_some_and(|&unit| unit != target.unit)
        {
            return Err(invalid(
                "Forecast targets need unique names and consistent nonblank units",
            ));
        }
        if target
            .growth_of
            .as_ref()
            .is_some_and(|name| name.trim().is_empty() || name == &target.name)
        {
            return Err(invalid(
                "Forecast growth must refer to a distinct nonblank level series",
            ));
        }
        if let Some(dynamics) = &target.dynamics {
            dynamics.validate()?;
            if dynamics.orders.iter().any(|o| o.p.max(o.q) > MAX_HISTORY) {
                return Err(invalid("ARDL lags exceed the quarterly history limit"));
            }
        }
        check_names(&target.interactions, false)?;
        if target.interactions.iter().any(|name| {
            target
                .dynamics
                .as_ref()
                .is_none_or(|d| !d.names.contains(name))
        }) {
            return Err(invalid(
                "Forecast interactions must name predictors in the target equation",
            ));
        }
    }
    if let Some(bridge) = &spec.nowcast {
        nowcast::validate(bridge)?;
        if bridge
            .rules
            .iter()
            .any(|rule| !units.contains_key(rule.target.as_str()))
        {
            return Err(invalid(
                "Nowcast rules must target declared quarterly macro drivers",
            ));
        }
    }
    let names = spec
        .drivers
        .iter()
        .map(|d| d.name.clone())
        .collect::<Vec<_>>();
    if let Some(factor) = spec.nowcast.as_ref().and_then(|s| s.factor.as_ref()) {
        factor.validate(&names)?;
    }
    validate_scenarios(&spec.scenarios, &names)?;
    let mut longest = 0;
    for restriction in spec.scenarios.iter().flat_map(|s| &s.restrictions) {
        if restriction.horizon > MAX_HORIZON
            || units.get(restriction.driver.as_str()).copied() != Some(restriction.unit.as_str())
        {
            return Err(invalid(
                "Forecast restrictions must match driver units and use horizons from 0 to 40",
            ));
        }
        longest = longest.max(restriction.horizon);
    }
    Ok(longest)
}

type FirstRelease<'a> = BTreeMap<(&'a str, &'a str, i32), i32>;

fn add_end(ends: &mut BTreeMap<i32, i32>, period: i32, end: i32) -> Result<()> {
    if ends.insert(period, end).is_some_and(|prior| prior != end) {
        return Err(invalid(
            "Conflicting fiscal ends for the same forecast quarter",
        ));
    }
    Ok(())
}

fn sources<'a>(
    spec: &'a QuarterlyForecastSpec,
    ends: &mut BTreeMap<i32, i32>,
) -> Result<FirstRelease<'a>> {
    let mut ids = BTreeSet::new();
    let mut first = FirstRelease::new();
    let mut releases = BTreeSet::new();
    for row in &spec.releases {
        let key = (row.entity.as_str(), row.name.as_str(), row.period);
        if row.id.trim().is_empty()
            || !ids.insert(&row.id)
            || row.entity.trim().is_empty()
            || row.name.trim().is_empty()
            || !row.value.is_finite()
            || row.available < row.period_end
            || !releases.insert((key, row.available))
        {
            return Err(invalid(
                "Invalid quarterly release, duplicate source ID or ambiguous revision day",
            ));
        }
        add_end(ends, row.period, row.period_end)?;
        first
            .entry(key)
            .and_modify(|day| *day = (*day).min(row.available))
            .or_insert(row.available);
    }
    let mut issues = BTreeSet::new();
    for row in &spec.guidance {
        let key = (row.entity.as_str(), row.name.as_str(), row.period);
        if row.id.trim().is_empty()
            || !ids.insert(&row.id)
            || row.entity.trim().is_empty()
            || row.name.trim().is_empty()
            || row.model.trim().is_empty()
            || internal_model(&row.model)
            || !row.value.is_finite()
            || !issues.insert((key, &row.model, row.available))
        {
            return Err(invalid(
                "Invalid external guidance, duplicate source ID or ambiguous issue day",
            ));
        }
        if first.get(&key).is_some_and(|day| row.available >= *day) {
            return Err(invalid(
                "Guidance must precede first publication of its outcome",
            ));
        }
    }
    let mut dated = BTreeSet::new();
    for row in &spec.membership {
        if row.id.trim().is_empty()
            || !ids.insert(&row.id)
            || row.entity.trim().is_empty()
            || row.entity == "macro"
            || row.sector.trim().is_empty()
            || row.comparable.trim().is_empty()
            || !dated.insert((&row.entity, row.available))
        {
            return Err(invalid(
                "Membership needs a unique source ID, issuer and day with named sector and comparable group",
            ));
        }
    }
    if let Some(bridge) = &spec.nowcast
        && bridge.monthly.iter().any(|row| !ids.insert(&row.id))
    {
        return Err(invalid(
            "Monthly and quarterly sources must have distinct IDs",
        ));
    }
    Ok(first)
}

/// A candidate direct-fit date in fiscal order, indexed into the input calendar.
#[derive(Debug)]
pub(super) struct TrainingDate {
    pub index: usize,
    pub previous_end: Option<i32>,
}

fn schedule(spec: &QuarterlyForecastSpec, max_restriction: u32) -> Result<Vec<TrainingDate>> {
    let mut ends = BTreeMap::new();
    for quarter in &spec.calendar {
        if ends.insert(quarter.period, quarter.period_end).is_some() {
            return Err(invalid("Duplicate quarter in forecast calendar"));
        }
    }
    let mut ids = BTreeSet::new();
    let mut slots = BTreeSet::new();
    for d in &spec.decisions {
        if d.id.trim().is_empty()
            || !ids.insert(&d.id)
            || d.slot.trim().is_empty()
            || !slots.insert((d.origin, &d.slot, d.cutoff))
            || d.previous_cutoff.is_some_and(|prior| prior >= d.cutoff)
            || d.horizons.is_empty()
            || d.origin.checked_add_unsigned(max_restriction).is_none()
        {
            return Err(invalid(
                "Invalid decision ID, slot, horizon or cutoff ordering",
            ));
        }
        let mut seen = BTreeSet::new();
        for &h in &d.horizons {
            let period = d
                .origin
                .checked_add_unsigned(h)
                .ok_or_else(|| invalid("Forecast period overflow"))?;
            if h > MAX_HORIZON || !seen.insert(h) {
                return Err(invalid(
                    "Forecast horizons must be distinct and between 0 and 40 quarters",
                ));
            }
            if h > 0 && !ends.contains_key(&period) {
                return Err(invalid("Forward horizons require a calendar end"));
            }
        }
    }
    for d in &spec.decisions {
        add_end(&mut ends, d.origin, d.period_end)?;
    }
    for entry in &spec.archive {
        let s = &entry.schedule;
        if s.period > s.origin && (!ends.contains_key(&s.period) || !ends.contains_key(&s.origin)) {
            return Err(invalid(
                "Archived forward forecasts require both fiscal ends",
            ));
        }
    }
    for entry in &spec.archive {
        let s = &entry.schedule;
        add_end(&mut ends, s.origin, s.origin_end)?;
        add_end(&mut ends, s.period, s.period_end)?;
    }
    let first = sources(spec, &mut ends)?;
    let restricted: BTreeSet<_> = spec
        .scenarios
        .iter()
        .flat_map(|s| &s.restrictions)
        .filter(|r| r.horizon == 0)
        .map(|r| r.driver.as_str())
        .collect();
    for d in &spec.decisions {
        if restricted.iter().any(|&name| {
            first
                .get(&("macro", name, d.origin))
                .is_some_and(|day| *day <= d.cutoff)
        }) {
            return Err(invalid(
                "Scenario restriction would change a macro observation already released by the cutoff",
            ));
        }
        // Only horizon zero could already have a published actual. Future
        // periods close strictly after this decision by the calendar checks.
        if d.horizons.contains(&0) && d.decision >= d.period_end {
            for issuer in &spec.issuers {
                for target in &spec.targets {
                    if first
                        .get(&(issuer.as_str(), target.name.as_str(), d.origin))
                        .is_some_and(|day| *day <= d.decision)
                    {
                        return Err(invalid(
                            "Forecast decision must precede first publication of the target",
                        ));
                    }
                }
            }
        }
    }
    if ends
        .values()
        .zip(ends.values().skip(1))
        .any(|(a, b)| a >= b)
    {
        return Err(invalid("Fiscal ends must increase strictly by quarter"));
    }
    let live = spec.decisions.iter().map(|d| {
        (
            d.origin,
            d.period_end,
            d.cutoff,
            d.decision,
            d.horizons.iter().any(|&h| h > 0),
        )
    });
    let archived = spec.archive.iter().map(|entry| {
        let s = &entry.schedule;
        (
            s.origin,
            s.origin_end,
            s.cutoff,
            s.decision,
            s.period > s.origin,
        )
    });
    let prior = |origin| ends.range(..origin).next_back().map(|(_, end)| *end);
    for (origin, end, cutoff, decision, forward) in live.chain(archived) {
        if !eligible_slot(cutoff, decision, prior(origin), end, forward) {
            return Err(invalid(
                "Forecast decision must follow the cutoff and prior fiscal close, and forward decisions cannot follow the origin close",
            ));
        }
    }
    // Calendar gaps can conceal a close known from a release or an archived
    // decision. Resolve it once against the same dates used for live slots.
    if !spec.models.iter().any(|m| m == "quantile") {
        return Ok(Vec::new());
    }
    let mut dates: Vec<_> = spec
        .calendar
        .iter()
        .enumerate()
        .map(|(index, quarter)| TrainingDate {
            index,
            previous_end: prior(quarter.period),
        })
        .collect();
    dates.sort_unstable_by_key(|date| spec.calendar[date.index].period);
    Ok(dates)
}

// Bound retained replay evidence separately from repeated work. The numerical
// kernels also guard their own design, covariance and simulation allocations.
fn product(factors: &[usize]) -> usize {
    factors.iter().copied().fold(1, usize::saturating_mul)
}

// A comparison can retain every peer as either a member or an exclusion.
// Use the more expensive map entry and allow for an error naming the issuer
// or sector. Multiple dated records for one peer still yield a single entry.
fn peer_storage(spec: &QuarterlyForecastSpec, cases: usize) -> usize {
    let models = spec
        .models
        .iter()
        .filter(|m| matches!(m.as_str(), "pooled" | "within" | "mixed"))
        .count();
    if models == 0 {
        return 0;
    }
    let mut peers = BTreeMap::new();
    for member in &spec.membership {
        let sector = peers.entry(&member.entity).or_insert(0usize);
        *sector = (*sector).max(member.sector.len());
    }
    let elements = peers
        .into_iter()
        .map(|(entity, sector)| {
            let labels = entity.len().saturating_add(entity.len().max(sector));
            24usize.saturating_add(labels.div_ceil(8))
        })
        .fold(0usize, usize::saturating_add);
    product(&[cases, models, elements, 2])
}

// Dynamic projections are saved for every path, ARIMA projections for the
// base case only. Each retains outcome lags and driver rows back through the
// last reported quarter, which can predate the current quarter.
fn projection_storage(
    spec: &QuarterlyForecastSpec,
    horizons: usize,
    history: usize,
    horizon: usize,
) -> usize {
    let paths = spec
        .models
        .iter()
        .map(|model| match model.as_str() {
            "dynamic" => spec.scenarios.len().saturating_add(1),
            "nardl" => spec.scenarios.len().saturating_add(1).saturating_mul(2),
            "arima" => 1,
            _ => 0,
        })
        .fold(0usize, usize::saturating_add);
    if paths == 0 {
        return 0;
    }
    let mut projections = 0usize;
    let mut fits = 0usize;
    for equation in spec.targets.iter().filter_map(|t| t.dynamics.as_ref()) {
        let p = equation
            .orders
            .iter()
            .map(|o| o.p)
            .max()
            .unwrap_or(0)
            .max(1);
        let q = equation.orders.iter().map(|o| o.q).max().unwrap_or(0);
        let rows = history.saturating_add(horizon).saturating_add(q);
        let drivers = product(&[rows, equation.names.len().saturating_add(3)]);
        projections = projections.saturating_add(p).saturating_add(drivers);
        // Coefficients and term labels in the sole ARDL
        // record, plus innovations, excluded dates and order diagnostics.
        let terms = equation
            .names
            .iter()
            .map(|name| 7usize.saturating_add(name.len().div_ceil(8)))
            .fold(0usize, usize::saturating_add);
        fits = fits
            .saturating_add(product(&[terms, q.saturating_add(1)]))
            .saturating_add(product(&[14, p]))
            .saturating_add(product(&[3, history]))
            .saturating_add(product(&[12, equation.orders.len()]));
    }
    product(&[2, spec.issuers.len(), horizons, paths, projections]).saturating_add(product(&[
        2,
        spec.decisions.len(),
        spec.issuers.len(),
        1 + 2 * usize::from(spec.models.iter().any(|m| m == "nardl")),
        fits,
    ]))
}

// Each decision schedules every issuer × target × scenario exactly once per
// horizon. Only prior decisions with the same slot, horizon and close status
// can reach the same series. Charge for every attempt, including those that
// will later be unavailable or displaced by a more complete prediction.
fn history_budget(spec: &QuarterlyForecastSpec, horizons: usize) -> Result<(usize, usize)> {
    if spec.combinations.is_empty() {
        return Ok((0, 0));
    }
    check_workspace(product(&[horizons, 16]))?;
    let mut counts = BTreeMap::new();
    let mut pairs = 0usize;
    for d in &spec.decisions {
        for &h in &d.horizons {
            let key = (&d.slot, h, h == 0 && d.decision > d.period_end);
            let count = counts.entry(key).or_insert(0usize);
            pairs = pairs.saturating_add(*count);
            *count += 1;
        }
    }
    pairs = product(&[
        pairs,
        spec.issuers.len(),
        spec.targets.len(),
        spec.scenarios.len().saturating_add(1),
    ]);
    let mut probes = product(&[
        pairs,
        spec.models.len().saturating_add(spec.combinations.len()),
    ]);
    for a in &spec.archive {
        let s = &a.schedule;
        let key = (
            &s.slot,
            s.period.abs_diff(s.origin),
            s.decision > s.period_end,
        );
        // One archived series matches at most one new case on each date.
        let dates = counts.get(&key).copied().unwrap_or_default();
        pairs = pairs.saturating_add(dates);
        probes = probes.saturating_add(product(&[dates, a.forecasts.len().max(1)]));
    }
    let components = spec
        .combinations
        .iter()
        .map(|b| b.spec.models.len())
        .fold(0usize, usize::saturating_add);
    // Each retained match contributes at most one day to the selected or
    // excluded dates. Allow for excess vector capacity in both lists.
    Ok((
        product(&[probes, components]),
        product(&[pairs, spec.combinations.len(), 2]),
    ))
}

// Only the base path fits direct quantiles. Each fit keeps one exclusion
// code per input date, but only retained dates own feature and label indices.
fn direct_storage(
    spec: &QuarterlyForecastSpec,
    horizons: usize,
    quarters: usize,
    max_id: usize,
) -> usize {
    if !spec.models.iter().any(|m| m == "quantile") {
        return 0;
    }
    let dates = spec.calendar.len();
    let retained = dates.min(quarters);
    let per_target = spec
        .targets
        .iter()
        .map(|target| {
            let drivers = target
                .dynamics
                .as_ref()
                .map_or(spec.drivers.len(), |eq| eq.names.len());
            // Each date has at most one ID per driver plus target, filing and label.
            let cells = product(&[retained.saturating_add(1), drivers.saturating_add(3)]);
            let ids = cells.min(spec.releases.len());
            product(&[ids, 3usize.saturating_add(max_id.div_ceil(8))])
                .saturating_add(cells)
                .saturating_add(product(&[retained, 8]))
                .saturating_add(dates)
                .saturating_add(size_of::<crate::DirectEvidence>().div_ceil(8))
        })
        .fold(0usize, usize::saturating_add);
    product(&[2, horizons, spec.issuers.len(), per_target])
}

fn budget(spec: &QuarterlyForecastSpec, quarters: usize) -> Result<()> {
    let n = spec.decisions.len();
    let scenarios = spec.scenarios.len().saturating_add(1);
    let k = spec.models.len().saturating_add(spec.combinations.len());
    let horizons = spec
        .decisions
        .iter()
        .map(|d| d.horizons.len())
        .fold(0usize, usize::saturating_add);
    let cases = product(&[horizons, spec.issuers.len(), spec.targets.len(), scenarios]);
    let monthly = spec.nowcast.as_ref().map_or(0, |nc| nc.monthly.len());
    let sources = spec
        .releases
        .len()
        .saturating_add(spec.guidance.len())
        .saturating_add(monthly)
        .saturating_add(spec.membership.len());
    let archived = spec
        .archive
        .iter()
        .map(|a| a.forecasts.len().saturating_add(1))
        .fold(0usize, usize::saturating_add);
    let horizon = spec
        .decisions
        .iter()
        .flat_map(|d| &d.horizons)
        .copied()
        .max()
        .unwrap_or(0) as usize;
    let steps = horizon.saturating_add(2); // Up to two unfinished macro quarters.
    let width = if spec.needs_var() {
        spec.drivers.len()
    } else {
        0
    };
    let dim = product(&[steps, width]);
    // Only one scenario's conditioning solve needs the extra guidance dates.
    // Draws, returned paths and projections retain the requested dates only.
    let solve_steps = spec
        .scenarios
        .iter()
        .flat_map(|s| &s.restrictions)
        .map(|r| (r.horizon as usize).saturating_add(2))
        .fold(steps, usize::max);
    let solve_dim = product(&[solve_steps, width]);
    let draws = spec.simulation.as_ref().map_or(0, |s| s.replications);
    let simulated = spec
        .models
        .iter()
        .filter(|m| matches!(m.as_str(), "dynamic" | "pooled"))
        .count();
    let boot = spec.bootstrap.as_ref().map_or(0, |b| b.replications);
    let history = spec.calendar.len().max(1);
    let (searches, retained_dates) = history_budget(spec, horizons)?;
    let work = product(&[n, sources])
        .saturating_add(archived)
        .saturating_add(searches)
        .saturating_add(product(&[cases, k, n]))
        .saturating_add(product(&[cases, simulated, draws, steps]))
        .saturating_add(product(&[cases, history, boot]));
    if work > MAX_REPLAY_WORK {
        return Err(invalid("Forecast exceeds the replay work limit"));
    }
    let max_id = spec
        .releases
        .iter()
        .map(|r| r.id.len())
        .chain(spec.guidance.iter().map(|r| r.id.len()))
        .chain(spec.membership.iter().map(|r| r.id.len()))
        .chain(
            spec.nowcast
                .iter()
                .flat_map(|nc| nc.monthly.iter().map(|m| m.id.len())),
        )
        .max()
        .unwrap_or(0);
    let label = spec
        .issuers
        .iter()
        .chain(&spec.models)
        .map(String::len)
        .chain(
            spec.targets
                .iter()
                .map(|t| t.name.len().saturating_add(t.unit.len())),
        )
        .chain(
            spec.decisions
                .iter()
                .map(|d| d.id.len().saturating_add(d.slot.len())),
        )
        .chain(spec.scenarios.iter().map(|s| s.name.len()))
        .chain(spec.combinations.iter().map(|b| b.name.len()))
        .chain(
            spec.membership
                .iter()
                .map(|m| m.sector.len().saturating_add(m.comparable.len())),
        )
        .max()
        .unwrap_or(0);
    let per_model = size_of::<ForecastRow>()
        .div_ceil(8)
        .saturating_add(label)
        .saturating_add(max_id.div_ceil(8));
    let output = product(&[
        cases,
        2,
        k.saturating_mul(per_model)
            .saturating_add(size_of::<ForecastSchedule>().div_ceil(8))
            .saturating_add(label),
    ]);
    let history_index = if spec.combinations.is_empty() {
        0
    } else {
        // Series keys, per-period attempt lists and archived key strings.
        let keys = spec
            .archive
            .iter()
            .map(|a| {
                let s = &a.schedule;
                [&s.issuer, &s.target, &s.unit, &s.scenario, &s.slot]
                    .into_iter()
                    .map(|v| v.len().div_ceil(8))
                    .sum::<usize>()
            })
            .fold(0usize, usize::saturating_add);
        // A fit retains its own model names, weights and losses. Only one
        // blend at a time needs the wider history and temporary error vectors.
        let mut widest = 0;
        let mut fit = 0usize;
        for blend in &spec.combinations {
            widest = widest.max(blend.spec.models.len());
            for model in &blend.spec.models {
                fit = fit.saturating_add(5usize.saturating_add(model.len().div_ceil(8)));
            }
        }
        let temporary = product(&[
            n.saturating_add(spec.archive.len()),
            widest.saturating_mul(4).saturating_add(8),
        ]);
        product(&[
            cases.saturating_add(spec.archive.len()),
            64usize.saturating_add(label),
        ])
        .saturating_add(keys)
        .saturating_add(retained_dates)
        .saturating_add(product(&[cases, fit]))
        .saturating_add(temporary)
    };
    let evidence = product(&[n, sources, 8usize.saturating_add(max_id.div_ceil(8))])
        .saturating_add(history_index)
        .saturating_add(product(&[archived, 32usize.saturating_add(label)]));
    // Each path owns the full joint covariance, coefficients, innovation
    // covariance and a copy of the VAR innovations through the last release.
    let innovations = product(&[quarters, width]).min(spec.releases.len());
    let labels = spec
        .drivers
        .iter()
        .map(|d| 3usize.saturating_add(d.name.len().div_ceil(8)))
        .fold(0usize, usize::saturating_add);
    let path = product(&[dim, dim])
        .saturating_add(dim)
        .saturating_add(product(&[width, width, spec.max_lags.saturating_add(2)]))
        .saturating_add(innovations)
        .saturating_add(labels);
    // Restriction records survive even when their quarters are outside the
    // returned path. Count their owned labels separately from the path axes.
    let diagnostics = spec
        .scenarios
        .iter()
        .flat_map(|s| &s.restrictions)
        .map(|r| {
            size_of::<crate::RestrictionResult>()
                .div_ceil(8)
                .saturating_add(r.driver.len().div_ceil(8))
                .saturating_add(r.unit.len().div_ceil(8))
        })
        .fold(0usize, usize::saturating_add);
    let per_decision = product(&[scenarios, path]).saturating_add(diagnostics);
    let paths = product(&[2, n, per_decision]);
    let projections = projection_storage(spec, horizons, quarters, horizon);
    let retained = if spec.simulation.as_ref().is_some_and(|s| s.retain_draws) {
        product(&[cases, simulated, draws, 2])
    } else {
        0
    };
    let equations = product(&[spec.issuers.len(), spec.targets.len(), simulated]);
    let scratch = product(&[
        draws,
        steps,
        width.saturating_add(equations).saturating_add(8),
    ])
    .saturating_add(product(&[solve_dim, solve_dim, 40]))
    // The archive validator also indexes named release evidence by ID.
    .saturating_add(product(&[spec.releases.len(), 8]))
    .saturating_add(product(&[sources.saturating_add(spec.calendar.len()), 48]));
    let base = output
        .saturating_add(evidence)
        .saturating_add(direct_storage(spec, horizons, quarters, max_id))
        .saturating_add(paths)
        .saturating_add(projections)
        .saturating_add(retained)
        .saturating_add(scratch);
    check_workspace(base)?;
    check_workspace(base.saturating_add(peer_storage(spec, cases)))
}

/// Validate decision timing, model definitions and replay resource bounds.
/// Return the ordered fiscal dates shared by direct quantile fits.
///
/// # Arguments
///
/// * `spec` - Requested quarterly forecasts and their full dated source archives.
pub(super) fn validate(spec: &QuarterlyForecastSpec) -> Result<Vec<TrainingDate>> {
    if spec.max_lags == 0
        || spec.max_lags > MAX_HISTORY
        || spec.window.is_some_and(|n| n == 0 || n > MAX_HISTORY)
    {
        return Err(invalid(
            "Forecast windows and maximum lags must be between 1 and 10000 quarters",
        ));
    }
    let mut periods = spec
        .decisions
        .iter()
        .map(|d| d.origin)
        .chain(spec.releases.iter().map(|r| r.period))
        .chain(spec.calendar.iter().map(|p| p.period))
        .chain(
            spec.nowcast
                .iter()
                .flat_map(|nc| nc.monthly.iter().map(|m| m.period)),
        );
    let start = periods
        .next()
        .ok_or_else(|| invalid("Forecast requires decisions"))?;
    let (lo, hi) = periods.fold((start, start), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let span = hi.abs_diff(lo) as usize;
    if span > MAX_HISTORY {
        return Err(invalid("Forecast history spans more than 10000 quarters"));
    }
    budget(spec, span.min(spec.window.unwrap_or(MAX_HISTORY)) + 1)?;
    models(spec)?;
    let restriction = series(spec)?;
    schedule(spec, restriction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FiscalPeriod, Guidance, Membership, Release};
    use serde_json::json;

    fn minimal() -> QuarterlyForecastSpec {
        serde_json::from_value(json!({
            "issuers":["A"],
            "targets":[{"name":"fcf","unit":"USD","higher_better":true}],
            "decisions":[{"id":"q1","origin":4,"period_end":50,"decision":49,
                          "cutoff":48,"slot":"close","horizons":[0]}],
            "models":["seasonal","management","custom"],
            "releases":[{"id":"first","entity":"A","name":"fcf","period":0,
                         "period_end":1,"available":2,"value":12.0}]
        }))
        .unwrap()
    }

    fn check_invalid(spec: &QuarterlyForecastSpec) {
        assert!(matches!(validate(spec), Err(Error::Validation(_))));
    }

    #[test]
    fn blend_budget_counts_only_comparable_candidates() {
        let full: QuarterlyForecastSpec =
            serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
        let horizons = full.decisions.iter().map(|d| d.horizons.len()).sum();
        // Thirty-two ordinary dates × four horizons × six targets × two paths.
        // The three single-date slots have no history of their own.
        let pairs = (32 * 31 / 2) * 4 * 6 * 2;
        let (probes, dates) = history_budget(&full, horizons).unwrap();
        assert_eq!(probes, pairs * 11 * (3 + 3 + 2));
        assert_eq!(dates, pairs * 3 * 2);
        assert_eq!(pairs * 3, 71_424);

        let mut spec = minimal();
        spec.releases.clear();
        spec.models = vec!["a".into(), "b".into()];
        spec.combinations.push(
            serde_json::from_value(json!({
                "name":"blend","spec":{"models":["a","b"],"method":"equal"}
            }))
            .unwrap(),
        );
        spec.issuers = (0..160).map(|i| format!("A{i}")).collect();
        spec.targets = (0..6)
            .map(|i| crate::Target {
                name: format!("t{i}"),
                ..spec.targets[0].clone()
            })
            .collect();
        let date = &spec.decisions[0];
        let dates = |count| {
            (0..count)
                .map(|i| crate::Decision {
                    id: format!("d{i}"),
                    origin: i,
                    period_end: i * 90,
                    decision: i * 90,
                    cutoff: i * 90 - 1,
                    ..date.clone()
                })
                .collect()
        };
        let dense = dates(3_300);
        spec.decisions = dates(50);
        // The old all-schedules bound alone exceeded the billion-work guard.
        let cases = spec.issuers.len() * spec.decisions.len() * spec.targets.len();
        assert!(cases * cases.div_ceil(2) > MAX_REPLAY_WORK);
        validate(&spec).unwrap();
        assert_eq!(
            history_budget(&spec, 50).unwrap().0,
            160 * 6 * (50 * 49 / 2) * 3 * 2
        );

        // A small number of long uninterrupted series still trigger the limit.
        spec.targets.truncate(1);
        spec.issuers.truncate(20);
        spec.decisions = dense;
        assert!(
            matches!(validate(&spec), Err(Error::Validation(reason)) if reason.contains("work limit"))
        );
    }

    #[test]
    fn validates_full_case_and_incomplete_subsets() {
        let full: QuarterlyForecastSpec =
            serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
        validate(&full).unwrap();
        let mut spec = minimal();
        validate(&spec).unwrap();
        spec.targets[0].name = "unreported".into();
        spec.models = vec!["dynamic".into(), "other forecast".into()];
        validate(&spec).unwrap();
        spec.releases.clear();
        validate(&spec).unwrap();
        spec.targets[0].unit.clear();
        check_invalid(&spec);
    }

    #[test]
    fn validates_increasing_calendar_and_distinct_scheduled_offsets() {
        let mut spec = minimal();
        spec.decisions[0].horizons.push(1);
        check_invalid(&spec);
        spec.calendar.push(FiscalPeriod {
            period: 5,
            period_end: 120,
        });
        validate(&spec).unwrap();
        spec.decisions[0].decision = 51;
        check_invalid(&spec);
        spec.decisions[0].horizons = vec![0];
        validate(&spec).unwrap();
        spec.calendar[0].period_end = 50;
        check_invalid(&spec);
        spec.calendar[0].period_end = 120;
        for invalid in [vec![], vec![0, 0], vec![41], vec![u32::MAX]] {
            spec.decisions[0].decision = 49;
            spec.decisions[0].horizons = invalid;
            check_invalid(&spec);
        }
        spec.decisions[0].horizons = vec![1];
        spec.releases.clear();
        spec.calendar.clear();
        spec.decisions[0].origin = i32::MAX;
        check_invalid(&spec);
    }

    #[test]
    fn cutoffs_distinguish_revised_slots_and_membership_records() {
        let mut spec = minimal();
        let mut earlier = spec.decisions[0].clone();
        earlier.id = "early".into();
        spec.decisions.push(earlier);
        check_invalid(&spec);
        spec.decisions[1].cutoff = 47;
        validate(&spec).unwrap();
        spec.decisions[1].previous_cutoff = Some(47);
        check_invalid(&spec);
        spec.decisions[1].previous_cutoff = Some(46);
        spec.decisions[0].cutoff = 49;
        check_invalid(&spec);
        spec.decisions[0].cutoff = 48;
        let peer = Membership {
            id: "p".into(),
            entity: "other".into(),
            sector: "s".into(),
            comparable: "middle".into(),
            available: 1,
            active: true,
            holdout: false,
        };
        spec.membership.push(peer.clone());
        spec.membership.push(Membership {
            id: "q".into(),
            active: false,
            ..peer
        });
        check_invalid(&spec);
        spec.membership[1].available = 48;
        validate(&spec).unwrap();
    }

    #[test]
    fn earliest_publication_closes_both_external_and_scheduled_forecasts() {
        let mut spec = minimal();
        let mut current = Release {
            id: "revision".into(),
            period: 4,
            period_end: 50,
            available: 65,
            ..spec.releases[0].clone()
        };
        spec.releases.push(current.clone());
        current.id = "original".into();
        spec.releases.push(current);
        check_invalid(&spec);
        spec.releases[2].available = 49;
        check_invalid(&spec);
        spec.releases[2].available = 60;
        spec.decisions[0].decision = 59;
        spec.guidance.push(Guidance {
            id: "budget".into(),
            entity: "A".into(),
            name: "fcf".into(),
            model: "management".into(),
            period: 4,
            available: 59,
            value: 0.,
        });
        validate(&spec).unwrap();
        spec.guidance[0].available = 60;
        check_invalid(&spec);
        spec.guidance[0].available = 59;
        spec.decisions[0].decision = 60;
        check_invalid(&spec);
        spec.decisions[0].decision = 59;
        spec.guidance[0].id = "first".into();
        check_invalid(&spec);
        spec.guidance[0].id = "budget".into();
        spec.releases[2].value = f64::NAN;
        check_invalid(&spec);
    }

    #[test]
    fn rejects_malformed_submodels_before_replay() {
        let mut spec = minimal();
        spec.combinations.push(
            serde_json::from_value(json!({
                "name":"blend","spec":{"models":["seasonal","management"],"method":"equal"}
            }))
            .unwrap(),
        );
        validate(&spec).unwrap();
        spec.combinations[0].spec.models[1] = "absent".into();
        check_invalid(&spec);
        spec.combinations[0].spec.models[1] = "management".into();
        spec.combinations[0].spec.distribution = true;
        check_invalid(&spec);
        spec.combinations.clear();
        spec.simulation = Some(serde_json::from_value(json!({"seed":3,"replications":1})).unwrap());
        check_invalid(&spec);
        spec.simulation = None;
        spec.bootstrap = Some(serde_json::from_value(json!({"seed":3,"clusters":[0,1]})).unwrap());
        check_invalid(&spec);
        spec.bootstrap = None;
        spec.targets[0].interactions.push("output".into());
        check_invalid(&spec);
        spec.targets[0].interactions.clear();
        spec.models.push("custom".into());
        check_invalid(&spec);
    }

    #[test]
    fn scenario_horizons_can_exceed_requests_but_must_fit_the_calendar_domain() {
        let mut spec = macro_case();
        spec.scenarios[0].restrictions[0].horizon = 2;
        validate(&spec).unwrap();
        spec.scenarios[0].restrictions[0].unit = "bps".into();
        check_invalid(&spec);
        spec.scenarios[0].restrictions[0].unit = "decimal".into();
        spec.releases.clear();
        spec.decisions[0].origin = i32::MAX - 1;
        check_invalid(&spec);
    }

    #[test]
    fn distant_guidance_charges_one_extended_solve_but_only_requested_output_axes() {
        let mut spec = macro_case();
        spec.scenarios[0].restrictions[0].horizon = MAX_HORIZON;
        spec.drivers.extend((0..16).map(|i| crate::Driver {
            name: format!("series-{i}"),
            unit: "decimal".into(),
        }));
        spec.scenarios = (0..128)
            .map(|i| crate::Scenario {
                name: format!("stress-{i}"),
                ..spec.scenarios[0].clone()
            })
            .collect();
        validate(&spec).unwrap();
        spec.scenarios.truncate(1);
        spec.drivers.extend((16..32).map(|i| crate::Driver {
            name: format!("series-{i}"),
            unit: "decimal".into(),
        }));
        oversized(&spec);
        spec.scenarios[0].restrictions[0].horizon = 1;
        validate(&spec).unwrap();
    }

    fn macro_case() -> QuarterlyForecastSpec {
        let mut spec = minimal();
        spec.drivers.push(crate::Driver {
            name: "rate".into(),
            unit: "decimal".into(),
        });
        spec.scenarios.push(
            serde_json::from_value(json!({
                "name":"stress","restrictions":[{
                    "driver":"rate","unit":"decimal","horizon":0,
                    "relative":true,"value":0.02,"variance":0.0
                }]
            }))
            .unwrap(),
        );
        spec
    }

    #[test]
    fn current_restrictions_must_precede_first_release_at_every_cutoff() {
        let mut spec = macro_case();
        spec.releases.push(Release {
            id: "revision".into(),
            entity: "macro".into(),
            name: "rate".into(),
            period: 4,
            period_end: 50,
            available: 60,
            value: 0.03,
        });
        spec.releases.push(Release {
            id: "initial".into(),
            available: 51,
            ..spec.releases[1].clone()
        });
        let mut later = spec.decisions[0].clone();
        later.id = "later".into();
        later.decision = 52;
        later.cutoff = 50;
        spec.decisions.push(later);
        validate(&spec).unwrap();
        spec.decisions[1].cutoff = 51;
        check_invalid(&spec);
        spec.scenarios[0].restrictions[0].horizon = 1;
        validate(&spec).unwrap();
    }

    fn oversized(spec: &QuarterlyForecastSpec) {
        assert!(
            matches!(validate(spec), Err(Error::Validation(reason)) if reason.contains("workspace"))
        );
    }

    #[test]
    fn direct_evidence_is_budgeted_per_fitted_horizon() {
        let mut spec = minimal();
        spec.issuers = (0..1000).map(|i| format!("issuer-{i}")).collect();
        for period in -20..0 {
            spec.calendar.push(FiscalPeriod {
                period,
                period_end: period,
            });
            spec.releases.push(Release {
                id: format!("{period}-{}", "x".repeat(20000)),
                period,
                period_end: period,
                available: period + 1,
                ..spec.releases[0].clone()
            });
        }
        validate(&spec).unwrap();
        assert_eq!(direct_storage(&spec, 1, 20, 20005), 0);
        spec.models = vec!["quantile".into()];
        oversized(&spec);
        assert_eq!(direct_storage(&spec, usize::MAX, 20, 20005), usize::MAX);
    }

    #[test]
    fn peer_output_counts_distinct_issuers_and_exclusion_labels() {
        let mut spec = minimal();
        spec.models = vec!["pooled".into(), "within".into()];
        spec.issuers = (0..1_000).map(|i| format!("issuer-{i}")).collect();
        spec.membership = (0..100)
            .map(|i| Membership {
                id: format!("membership-{i}"),
                entity: format!("peer-{i}"),
                sector: "industrial".into(),
                comparable: "middle".into(),
                available: i,
                active: true,
                holdout: false,
            })
            .collect();
        validate(&spec).unwrap();
        for member in &mut spec.membership {
            member.entity.push_str(&"x".repeat(1_600));
        }
        oversized(&spec);
        // The same peer appearing on many dates adds only one entry per comparison.
        for member in &mut spec.membership {
            member.entity = "x".repeat(1_600);
        }
        validate(&spec).unwrap();
    }

    #[test]
    fn path_budget_includes_innovations_for_every_scenario_and_decision() {
        let mut spec = macro_case();
        spec.releases = (-2400..0)
            .map(|period| Release {
                id: format!("rate-{period}"),
                entity: "macro".into(),
                name: "rate".into(),
                period,
                period_end: period,
                available: period,
                value: 0.01,
            })
            .collect();
        spec.decisions = (0..128)
            .map(|i| crate::Decision {
                id: format!("date-{i}"),
                slot: format!("slot-{i}"),
                ..spec.decisions[0].clone()
            })
            .collect();
        validate(&spec).unwrap();
        spec.scenarios = (0..128)
            .map(|i| crate::Scenario {
                name: format!("stress-{i}"),
                ..spec.scenarios[0].clone()
            })
            .collect();
        oversized(&spec);
        spec.window = Some(12);
        validate(&spec).unwrap();
    }

    #[test]
    fn frozen_projections_cover_unreported_quarters_and_all_driver_columns() {
        let mut spec = minimal();
        spec.models = vec!["dynamic".into()];
        spec.releases[0].period = -1_000;
        spec.issuers = (0..256).map(|i| format!("issuer-{i}")).collect();
        spec.targets[0].dynamics = Some(crate::ArdlSpec {
            names: (0..256).map(|i| format!("driver-{i}")).collect(),
            orders: vec![crate::ArdlOrder { p: 1, q: 1 }],
            seasonal: false,
        });
        oversized(&spec);
        spec.window = Some(32);
        validate(&spec).unwrap();
    }

    #[test]
    fn rejects_extreme_history_and_saturated_resource_requests() {
        let mut spec = minimal();
        spec.releases[0].period = i32::MIN;
        check_invalid(&spec);
        spec.releases[0].period = 0;
        spec.window = Some(usize::MAX);
        check_invalid(&spec);
        spec.window = None;
        spec.bootstrap =
            Some(serde_json::from_value(json!({"seed":1,"replications":usize::MAX})).unwrap());
        check_invalid(&spec);
        spec.bootstrap = None;
        spec.issuers = (0..2000).map(|i| format!("A{i}")).collect();
        spec.models = (0..2000).map(|i| format!("M{i}")).collect();
        check_invalid(&spec);
    }
}
