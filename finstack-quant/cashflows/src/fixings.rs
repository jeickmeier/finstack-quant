//! Materialize crossed index observations from canonical coupon projections.

use crate::builder::{CashFlowSchedule, RATE_INDEX_CONVENTIONS_JSON};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, adjust, calendar_by_id_strict,
};
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::FIXING_PREFIX;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::{Error, Result};
use time::Month;

/// One raw index observation needed by a projected floating coupon.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectedFixing {
    /// Canonical market-series identifier, including the `FIXING:` prefix.
    pub series_id: String,
    /// Contractual index observation date, after fixing-calendar adjustments.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Raw observed quantity in the index convention: annualized decimal rate
    /// before spread/gearing/caps/floors for rates, or quote currency per base
    /// currency for an FX fixing series. The series identifier fixes orientation.
    /// A missing projection requires an existing fixing when a scenario roll
    /// crosses publication. Serialization
    /// rejects non-finite values so they cannot be mistaken for an unavailable fixing.
    #[serde(serialize_with = "serialize_projected_value")]
    pub value: Option<f64>,
}

fn serialize_projected_value<S>(
    value: &Option<f64>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    if value.is_some_and(|value| !value.is_finite()) {
        return Err(serde::ser::Error::custom(
            "projected fixing value must be finite when present",
        ));
    }
    serde::Serialize::serialize(value, serializer)
}

#[derive(serde::Deserialize)]
struct ConventionRegistry {
    entries: Vec<ConventionEntry>,
}

#[derive(serde::Deserialize)]
struct ConventionEntry {
    ids: Vec<String>,
    record: ConventionRecord,
}

#[derive(serde::Deserialize)]
struct ConventionRecord {
    tenor: Option<String>,
    market_calendar_id: String,
    #[serde(default)]
    publication_lag_days: i32,
    publication_calendar_id: Option<String>,
}

#[derive(Clone, Copy)]
struct FixingConvention {
    is_term: bool,
    publication_lag_days: i32,
    publication_calendar: &'static dyn HolidayCalendar,
    /// Inclusive value-date range where `d.add_business_days(lag, cal)` stays
    /// within the calendar's single contiguous supported period and cache range.
    safe_value_range: Option<(Date, Date)>,
}

#[derive(Clone, Copy)]
enum PublicationWindow {
    Empty,
    Range { val_min: Date, val_max: Date },
    ExactFallback,
}

#[derive(Clone, Copy)]
enum CrossedSlot {
    SkippedExisting,
    Pending(Option<f64>),
}

struct SeriesState<'a, 'm> {
    series_id: &'a str,
    raw_suffix: &'a str,
    convention: Option<&'static FixingConvention>,
    published_old: bool,
    published_new: bool,
    window: PublicationWindow,
    existing: Option<&'m ScalarTimeSeries>,
    existing_bounds: Option<(Date, Date)>,
    crossed: FxHashMap<Date, CrossedSlot>,
}

fn compute_safe_value_range(cal: &dyn HolidayCalendar, lag: i32) -> Option<(Date, Date)> {
    if lag <= 0 {
        return None;
    }
    let periods = cal.supported_periods();
    if periods.len() != 1 {
        return None;
    }
    let (from, through) = periods[0];
    let lo_cap = Date::from_calendar_date(1970, Month::January, 1).ok()?;
    let hi_cap = Date::from_calendar_date(2149, Month::December, 31).ok()?;
    let lo = from.map_or(lo_cap, |f| f.max(lo_cap));
    let margin = time::Duration::days(i64::from(lag).saturating_mul(30));
    let hi = through.map_or(hi_cap, |t| t.min(hi_cap)) - margin;
    (lo <= hi).then_some((lo, hi))
}

fn fixing_convention(id: &str) -> Result<Option<&'static FixingConvention>> {
    static DATA: EmbeddedJsonRegistry<FxHashMap<String, FixingConvention>, ConventionRegistry> =
        EmbeddedJsonRegistry::new(RATE_INDEX_CONVENTIONS_JSON, "rate index");
    Ok(DATA
        .load(|registry| {
            let mut out = FxHashMap::default();
            for entry in registry.entries {
                let record = entry.record;
                let pub_cal_id = record
                    .publication_calendar_id
                    .unwrap_or(record.market_calendar_id);
                let publication_calendar = calendar_by_id_strict(&pub_cal_id)?;
                let safe_value_range =
                    compute_safe_value_range(publication_calendar, record.publication_lag_days);
                let resolved = FixingConvention {
                    is_term: record.tenor.is_some(),
                    publication_lag_days: record.publication_lag_days,
                    publication_calendar,
                    safe_value_range,
                };
                for alias in entry.ids {
                    if out.insert(alias.clone(), resolved).is_some() {
                        return Err(Error::Validation(format!("duplicate rate index {alias}")));
                    }
                }
            }
            Ok(out)
        })?
        .get(id))
}

fn compute_publication_window(
    convention: Option<&'static FixingConvention>,
    old_date: Date,
    new_date: Date,
    published_old: bool,
    published_new: bool,
) -> PublicationWindow {
    let Some(pub_min) = (if published_old {
        old_date.next_day()
    } else {
        Some(old_date)
    }) else {
        return PublicationWindow::Empty;
    };
    let Some(pub_max) = (if published_new {
        Some(new_date)
    } else {
        new_date.previous_day()
    }) else {
        return PublicationWindow::Empty;
    };
    if pub_min > pub_max {
        return PublicationWindow::Empty;
    }
    let Some(conv) = convention else {
        return PublicationWindow::Range {
            val_min: pub_min,
            val_max: pub_max,
        };
    };
    if conv.publication_lag_days == 0 {
        return PublicationWindow::Range {
            val_min: pub_min,
            val_max: pub_max,
        };
    }
    if conv.publication_lag_days < 0 {
        return PublicationWindow::ExactFallback;
    }
    let lag = conv.publication_lag_days;
    let cal = conv.publication_calendar;
    let Ok(b_first) = adjust(pub_min, BusinessDayConvention::Following, cal) else {
        return PublicationWindow::ExactFallback;
    };
    let Ok(b_last) = adjust(pub_max, BusinessDayConvention::Preceding, cal) else {
        return PublicationWindow::ExactFallback;
    };
    if b_first > b_last {
        return PublicationWindow::Empty;
    }
    let Ok(val_min) = b_first.add_business_days(-lag, cal) else {
        return PublicationWindow::ExactFallback;
    };
    let Ok(upper_bday) = b_last.add_business_days(-(lag - 1), cal) else {
        return PublicationWindow::ExactFallback;
    };
    let Some(val_max) = upper_bday.previous_day() else {
        return PublicationWindow::ExactFallback;
    };
    PublicationWindow::Range { val_min, val_max }
}

fn is_crossed_exact(
    state: &SeriesState<'_, '_>,
    date: Date,
    old_date: Date,
    new_date: Date,
) -> Result<bool> {
    let publication = match state.convention {
        Some(conv) if conv.publication_lag_days != 0 => {
            date.add_business_days(conv.publication_lag_days, conv.publication_calendar)?
        }
        _ => date,
    };
    let already_published =
        publication < old_date || (publication == old_date && state.published_old);
    let released = publication < new_date || (publication == new_date && state.published_new);
    Ok(!already_published && released)
}

fn merge_sorted_observations(
    mut existing: Vec<(Date, f64)>,
    additions: Vec<(Date, f64)>,
) -> Vec<(Date, f64)> {
    if existing.is_empty() {
        return additions;
    }
    if additions.is_empty() {
        return existing;
    }
    if existing[existing.len() - 1].0 < additions[0].0 {
        existing.extend_from_slice(&additions);
        return existing;
    }
    let mut merged = Vec::with_capacity(existing.len() + additions.len());
    let mut i = 0;
    let mut j = 0;
    while i < existing.len() && j < additions.len() {
        match existing[i].0.cmp(&additions[j].0) {
            std::cmp::Ordering::Less => {
                merged.push(existing[i]);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                merged.push(additions[j]);
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                merged.push(additions[j]);
                i += 1;
                j += 1;
            }
        }
    }
    merged.extend_from_slice(&existing[i..]);
    merged.extend_from_slice(&additions[j..]);
    merged
}

/// Materialize reset observations crossed by a realized-forward market roll.
///
/// # Arguments
///
/// * `market` - Immutable pre-roll market; existing exact-date observations
///   take precedence over every projection and are retained unchanged.
/// * `schedules` - Canonical schedules projected on `market` at `old_date`.
///   Their metadata carries the raw observations used by the coupon engines.
/// * `old_date` - Opening valuation date. Each benchmark's publication
///   calendar, lag and same-day release marker define the opening information set.
/// * `new_date` - Closing valuation date on or after `old_date`. The roll carries
///   the opening benchmark release phases to this date. An equal date returns a clone.
///
/// # Errors
///
/// Returns a validation error for a backward window, malformed fixing-series
/// identifiers, unavailable or non-finite crossed projections, or inconsistent
/// projections of the same index/date. The input market is never mutated.
pub fn materialize_fixings<'a>(
    market: &MarketContext,
    schedules: impl IntoIterator<Item = &'a CashFlowSchedule>,
    old_date: Date,
    new_date: Date,
) -> Result<MarketContext> {
    let observations = schedules
        .into_iter()
        .flat_map(|schedule| &schedule.get_meta().projected_fixings);
    fill_crossed_fixings(market, observations, old_date, new_date, true)
}

/// Freeze opening projections for repricing the same contract on a later date.
///
/// Exact observations already published at the opening cutoff remain authoritative.
/// Any stored observation that was unpublished at that cutoff is replaced by the
/// contract's opening projection when its publication is crossed.
///
/// # Arguments
///
/// * `market` - Opening market providing the release phase and historical fixings.
/// * `schedule` - Contractual schedule built on the opening market and cutoff,
///   carrying raw index projections before coupon spread and gearing.
/// * `old_date` - Opening valuation date that determines the available information.
/// * `new_date` - Later pricing or settlement date at the same benchmark release phase.
///
/// # Errors
///
/// Returns a validation error for a backward window or a crossed reset that
/// has an invalid identifier, unavailable projection, or conflicting projected values.
pub fn project_fixings(
    market: &MarketContext,
    schedule: &CashFlowSchedule,
    old_date: Date,
    new_date: Date,
) -> Result<MarketContext> {
    project_fixing_observations(
        market,
        &schedule.get_meta().projected_fixings,
        old_date,
        new_date,
    )
}

/// Freeze raw option or coupon observations as their publications cross a pricing horizon.
///
/// # Arguments
///
/// * `market` - Opening market whose dated benchmark release markers define which
///   observations are already known. Existing series retain their metadata.
/// * `observations` - Opening projections keyed by fixing series and value date,
///   expressed as raw index quotes before any spread, gearing or strike.
/// * `old_date` - Opening valuation date at the market's publication phase.
/// * `new_date` - Rolled valuation date, at the same benchmark publication phase.
///
/// # Errors
///
/// Returns an error for a backward roll, invalid fixing key, or conflicting,
/// non-finite or missing projections for a crossed release.
pub fn project_fixing_observations(
    market: &MarketContext,
    observations: &[ProjectedFixing],
    old_date: Date,
    new_date: Date,
) -> Result<MarketContext> {
    fill_crossed_fixings(market, observations, old_date, new_date, false)
}

fn fill_crossed_fixings<'a>(
    market: &MarketContext,
    observations: impl IntoIterator<Item = &'a ProjectedFixing>,
    old_date: Date,
    new_date: Date,
    use_existing_observations: bool,
) -> Result<MarketContext> {
    if new_date < old_date {
        return Err(Error::Validation(
            "fixing materialization requires a forward date window".into(),
        ));
    }
    if new_date == old_date {
        return Ok(market.clone());
    }
    let mut projected = market.roll_fixing_publications(old_date, new_date);
    let mut states: Vec<SeriesState<'a, '_>> = Vec::new();
    let mut index_by_id: FxHashMap<&'a str, usize> = FxHashMap::default();
    let mut last: Option<(&'a str, usize)> = None;

    for fixing in observations {
        let sid = fixing.series_id.as_str();
        let state_idx = if let Some((last_id, idx)) = last
            && last_id == sid
        {
            idx
        } else if let Some(&idx) = index_by_id.get(sid) {
            last = Some((sid, idx));
            idx
        } else {
            let Some(raw_suffix) = sid.strip_prefix(FIXING_PREFIX) else {
                return Err(Error::Validation(format!(
                    "invalid projected fixing series '{sid}'"
                )));
            };
            if raw_suffix.trim().is_empty()
                || raw_suffix.trim() != raw_suffix
                || raw_suffix.starts_with(FIXING_PREFIX)
            {
                return Err(Error::Validation(format!(
                    "invalid projected fixing series '{sid}'"
                )));
            }
            let convention = fixing_convention(raw_suffix)?;
            let published_old = market.get_fixing_published(raw_suffix, old_date);
            let published_new = projected.get_fixing_published(raw_suffix, new_date);
            let window = compute_publication_window(
                convention,
                old_date,
                new_date,
                published_old,
                published_new,
            );
            let existing = market.get_series(sid).ok();
            let existing_bounds =
                existing.and_then(|series| Some((series.first_date()?, series.last_date()?)));
            let idx = states.len();
            states.push(SeriesState {
                series_id: sid,
                raw_suffix,
                convention,
                published_old,
                published_new,
                window,
                existing,
                existing_bounds,
                crossed: FxHashMap::default(),
            });
            index_by_id.insert(sid, idx);
            last = Some((sid, idx));
            idx
        };

        let state = &mut states[state_idx];
        let in_fast_range = match state.convention {
            None => true,
            Some(conv) if conv.publication_lag_days == 0 => true,
            Some(conv) => conv
                .safe_value_range
                .is_some_and(|(lo, hi)| fixing.date >= lo && fixing.date <= hi),
        };
        let crossed_window = if in_fast_range {
            match state.window {
                PublicationWindow::Empty => false,
                PublicationWindow::Range { val_min, val_max } => {
                    fixing.date >= val_min && fixing.date <= val_max
                }
                PublicationWindow::ExactFallback => {
                    is_crossed_exact(state, fixing.date, old_date, new_date)?
                }
            }
        } else {
            is_crossed_exact(state, fixing.date, old_date, new_date)?
        };
        if !crossed_window {
            continue;
        }

        let entry = if let Some(slot) = state.crossed.get_mut(&fixing.date) {
            match slot {
                CrossedSlot::SkippedExisting => continue,
                CrossedSlot::Pending(existing_val) => existing_val,
            }
        } else {
            if state.convention.is_some_and(|c| c.is_term) {
                crate::builder::validate_term_fixing_key(state.raw_suffix, fixing.date)?;
            }
            if use_existing_observations
                && let Some(series) = state.existing
                && state
                    .existing_bounds
                    .is_some_and(|(lo, hi)| fixing.date >= lo && fixing.date <= hi)
                && series.get_value_exact(fixing.date).is_ok()
            {
                state
                    .crossed
                    .insert(fixing.date, CrossedSlot::SkippedExisting);
                continue;
            }
            match state
                .crossed
                .entry(fixing.date)
                .or_insert(CrossedSlot::Pending(None))
            {
                CrossedSlot::Pending(val) => val,
                CrossedSlot::SkippedExisting => continue,
            }
        };

        if let Some(value) = fixing.value {
            if !value.is_finite() {
                return Err(Error::Validation(format!(
                    "non-finite pre-roll projection for '{}' on {}",
                    fixing.series_id, fixing.date
                )));
            }
            if let Some(previous) = *entry
                && !previous.total_cmp(&value).is_eq()
            {
                return Err(Error::Validation(format!(
                    "conflicting pre-roll projections for '{}' on {}: {} and {}",
                    fixing.series_id, fixing.date, previous, value
                )));
            }
            *entry = Some(value);
        }
    }

    if states.len() > 1 {
        states.sort_unstable_by(|a, b| a.series_id.cmp(b.series_id));
    }
    let mut replacements = Vec::with_capacity(states.len());
    for state in states {
        if state.crossed.is_empty() {
            continue;
        }
        let mut pending: Vec<(Date, Option<f64>)> = state
            .crossed
            .into_iter()
            .filter_map(|(date, slot)| match slot {
                CrossedSlot::Pending(val) => Some((date, val)),
                CrossedSlot::SkippedExisting => None,
            })
            .collect();
        if pending.is_empty() {
            continue;
        }
        pending.sort_unstable_by_key(|(date, _)| *date);
        let mut additions = Vec::with_capacity(pending.len());
        for (date, value) in pending {
            let value = value.ok_or_else(|| {
                Error::Validation(format!(
                    "missing pre-roll projection for '{}' on {date}; supply its projection curve or an exact-date fixing",
                    state.series_id
                ))
            })?;
            additions.push((date, value));
        }
        let merged = match state.existing {
            None => additions,
            Some(_) if state.existing_bounds.is_none() => additions,
            Some(series) => merge_sorted_observations(series.observations(), additions),
        };
        let currency = state.existing.and_then(ScalarTimeSeries::currency);
        let interpolation = state
            .existing
            .map_or(SeriesInterpolation::Step, ScalarTimeSeries::interpolation);
        let extrapolation = state
            .existing
            .map_or(SeriesExtrapolation::Error, ScalarTimeSeries::extrapolation);
        replacements.push(ScalarTimeSeries::new(
            state.series_id,
            merged,
            currency,
            interpolation,
            extrapolation,
        )?);
    }
    for series in replacements {
        projected.insert_series_mut(series);
    }
    Ok(projected)
}

pub(crate) fn normalize_projected_fixings(fixings: &mut Vec<ProjectedFixing>) {
    if fixings.len() <= 1
        || fixings
            .windows(2)
            .all(|w| (&w[0].series_id, w[0].date) < (&w[1].series_id, w[1].date))
    {
        return;
    }
    fixings.sort_by(|left, right| {
        (&left.series_id, left.date)
            .cmp(&(&right.series_id, right.date))
            .then_with(|| match (left.value, right.value) {
                (Some(left), Some(right)) => left.total_cmp(&right),
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
    });
    fixings.dedup_by(|later, earlier| {
        if later.series_id != earlier.series_id || later.date != earlier.date {
            return false;
        }
        match (earlier.value, later.value) {
            (None, Some(_)) => {
                earlier.value = later.value;
                true
            }
            (_, None) => true,
            (Some(left), Some(right)) => left.total_cmp(&right).is_eq(),
        }
    });
}
