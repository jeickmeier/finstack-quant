//! Materialize crossed index observations from canonical coupon projections.

use crate::builder::CashFlowSchedule;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::FIXING_PREFIX;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

/// One raw index observation needed by a projected floating coupon.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProjectedFixing {
    /// Canonical market-series identifier, including the `FIXING:` prefix.
    pub series_id: String,
    /// Contractual index observation date, after fixing-calendar adjustments.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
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
    let mut crossed: BTreeMap<(String, Date), Option<f64>> = BTreeMap::new();
    for fixing in observations {
        let Some(raw_suffix) = fixing.series_id.strip_prefix(FIXING_PREFIX) else {
            return Err(Error::Validation(format!(
                "invalid projected fixing series '{}'",
                fixing.series_id
            )));
        };
        if raw_suffix.trim().is_empty()
            || raw_suffix.trim() != raw_suffix
            || raw_suffix.starts_with(FIXING_PREFIX)
        {
            return Err(Error::Validation(format!(
                "invalid projected fixing series '{}'",
                fixing.series_id
            )));
        }
        let publication = crate::builder::rate_publication_date(raw_suffix, fixing.date)?;
        let already_published = publication < old_date
            || (publication == old_date && market.get_fixing_published(raw_suffix, old_date));
        let released = publication < new_date
            || (publication == new_date && projected.get_fixing_published(raw_suffix, new_date));
        if already_published || !released {
            continue;
        }
        crate::builder::validate_term_fixing_key(raw_suffix, fixing.date)?;
        if use_existing_observations
            && market
                .get_series(&fixing.series_id)
                .ok()
                .is_some_and(|series| series.get_value_exact(fixing.date).is_ok())
        {
            continue;
        }
        let entry = crossed
            .entry((fixing.series_id.clone(), fixing.date))
            .or_default();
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
    let mut by_series: BTreeMap<String, Vec<(Date, f64)>> = BTreeMap::new();
    for ((id, date), value) in crossed {
        let value = value.ok_or_else(|| Error::Validation(format!(
            "missing pre-roll projection for '{id}' on {date}; supply its projection curve or an exact-date fixing"
        )))?;
        by_series.entry(id).or_default().push((date, value));
    }
    let mut replacements = Vec::with_capacity(by_series.len());
    for (id, additions) in by_series {
        let existing = market.get_series(&id).ok();
        let mut observations: BTreeMap<Date, f64> = existing.map_or_else(BTreeMap::new, |series| {
            series.observations().into_iter().collect()
        });
        for (date, value) in additions {
            observations.insert(date, value);
        }
        let currency = existing.and_then(ScalarTimeSeries::currency);
        let interpolation =
            existing.map_or(SeriesInterpolation::Step, ScalarTimeSeries::interpolation);
        let extrapolation =
            existing.map_or(SeriesExtrapolation::Error, ScalarTimeSeries::extrapolation);
        replacements.push(ScalarTimeSeries::new(
            id,
            observations.into_iter().collect(),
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
