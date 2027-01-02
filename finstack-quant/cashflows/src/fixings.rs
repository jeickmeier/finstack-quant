//! Exact hypothetical fixing materialization. Publication selection belongs to the roll owner.

use crate::builder::index_conventions::{index, rate_publication_date};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
pub use finstack_quant_core::market_data::fixings::ProjectedFixing;
use finstack_quant_core::market_data::fixings::{
    fixing_series_id, get_fixing_series, validate_fixing_index_id,
};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::{Error, InputError, Result};
use std::collections::{BTreeMap, BTreeSet};

fn admit(index_id: &str, date: Date) -> Result<()> {
    validate_fixing_index_id(index_id)?;
    if let Some(convention) = index(index_id)? {
        convention.validate_term_fixing_key(index_id, date)?;
    }
    Ok(())
}

fn qualify_currency(id: &str, series: &ScalarTimeSeries) -> Result<()> {
    if let Some(currency) = series.currency()
        && let Some(benchmark) = index(id)?
        && benchmark.currency != currency
    {
        return Err(Error::Validation(format!(
            "fixing currency mismatch for '{id}': expected {}, got {currency}",
            benchmark.currency
        )));
    }
    Ok(())
}

/// Realize selected hypothetical observations from a frozen pre-roll market.
///
/// The result stores the model rows separately from actual history on each
/// series. Both participate in exact lookup and survive market serialization.
///
/// # Arguments
///
/// * `market` - Frozen source with explicitly configured fixing series and sampling policies.
/// * `required` - Exact unprefixed observation index identifiers and contractual dates.
/// * `projections` - Successful raw model quotes from the same opening information set.
///   A qualified existing row satisfies a requirement even without a projection.
///
/// # Errors
///
/// Rejects missing series or observations, invalid keys, conflicts, mixed
/// opening dates and unrequested projections before publishing a new market.
pub fn materialize_fixings(
    market: &MarketContext,
    required: &[(String, Date)],
    projections: &[ProjectedFixing],
) -> Result<MarketContext> {
    let mut keys = BTreeSet::new();
    for (id, date) in required {
        admit(id, *date)?;
        keys.insert((id.as_str(), *date));
    }
    let mut candidates = BTreeMap::new();
    for fixing in projections {
        let key = (fixing.index_id(), fixing.date());
        admit(key.0, key.1)?;
        if !keys.contains(&key) {
            return Err(Error::Validation(format!(
                "unrequested projection for '{}' on {}",
                key.0, key.1
            )));
        }
        if fixing.as_of() != projections[0].as_of() {
            return Err(Error::Validation("mixed pre-roll projection dates".into()));
        }
        if let Some(previous) = candidates.insert(key, fixing)
            && previous != fixing
        {
            return Err(Error::Validation(format!(
                "conflicting pre-roll projections for '{}' on {}",
                key.0, key.1
            )));
        }
    }
    let mut additions: BTreeMap<&str, Vec<ProjectedFixing>> = BTreeMap::new();
    for (id, date) in keys {
        let series = get_fixing_series(market, id)?;
        qualify_currency(id, series)?;
        match series.get_value_exact(date) {
            Ok(value) => {
                if id.starts_with("FX-") && value <= 0.0 {
                    return Err(Error::Validation(format!(
                        "retained FX fixing for '{id}' on {date} must be positive"
                    )));
                }
                if let Some(retained) = series.model_fixing(date)
                    && let Some(candidate) = candidates.get(&(id, date))
                    && retained != *candidate
                {
                    return Err(Error::Validation(format!(
                        "conflicting hypothetical history for '{id}' on {date}"
                    )));
                }
            }
            Err(Error::Input(InputError::NotFound { .. })) => {
                let candidate = candidates.get(&(id, date)).ok_or_else(|| {
                    Error::Validation(format!("missing pre-roll projection for '{id}' on {date}"))
                })?;
                additions.entry(id).or_default().push((*candidate).clone());
            }
            Err(error) => return Err(error),
        }
    }
    let mut result = market.clone();
    for (id, rows) in additions {
        result.insert_series_mut(get_fixing_series(market, id)?.with_model_fixings(rows)?);
    }
    Ok(result)
}

/// Whether a live benchmark key needs an exact observation by a projected roll.
///
/// Includes published history and newly required model quotes. The release
/// calendar and benchmark phase determine eligibility independently of prices.
///
/// # Arguments
///
/// * `market` - Opening snapshot with the selected fixing cutoff and publication phases.
/// * `index_id` - Exact contractual index identifier, without the fixing-series prefix.
/// * `date` - Contractual observation date, which may precede the opening valuation.
/// * `as_of` - Opening valuation date of the projection.
/// * `horizon` - Closing valuation date, on or after `as_of`.
pub fn required_by(
    market: &MarketContext,
    index_id: &str,
    date: Date,
    as_of: Date,
    horizon: Date,
) -> Result<bool> {
    if horizon < as_of {
        return Err(Error::Validation(
            "fixing discovery requires a forward date window".into(),
        ));
    }
    let release = rate_publication_date(index_id, date)?;
    let closing = market
        .get_fixings_known_through()
        .map_or(horizon, |known| known.max(horizon));
    let required = release < closing
        || (release == closing
            && market
                .roll_fixing_publications(market.get_information_date(as_of), horizon)
                .get_fixing_published(index_id, closing));
    if required {
        admit(index_id, date)?;
        // A contract can own a published observation directly (for example
        // an explicit FRA reset). Its owner checks that authority when no
        // series exists. Every supplied series still has to match the index.
        match market.get_series(fixing_series_id(index_id)) {
            Ok(series) => qualify_currency(index_id, series)?,
            Err(Error::Input(InputError::NotFound { .. })) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(required)
}

/// Roll an explicitly selected scenario dataset without revising exact history.
///
/// Any unpublished actual observation at a required crossing key is an error.
/// The valuation path can instead select a private snapshot with [`roll_valuation_fixings`].
///
/// # Arguments
///
/// * `market` - Opening market with its selected exact datasets and same-day publication phases.
/// * `observations` - Raw projections prepared by the contracts on that same market.
/// * `old_date` - Opening valuation date for the pre-roll projections.
/// * `new_date` - Closing valuation date, carrying the opening publication phases.
///
/// # Errors
///
/// Rejects backward rolls, stale sources, unpublished observations, contradictory model history and incomplete batches.
pub fn roll_fixings<'a>(
    market: &MarketContext,
    observations: impl IntoIterator<Item = &'a ProjectedFixing>,
    old_date: Date,
    new_date: Date,
) -> Result<MarketContext> {
    roll(market, observations, old_date, new_date, false)
}

/// Select newly released model quotes for a frozen-forward valuation roll.
///
/// A later actual release can already be loaded in the input market. Its value
/// is outside the opening information set. Exclude it from the private roll
/// snapshot only for a selected crossing key. Published and earlier hypothetical
/// history retain their roles, and the caller's actual dataset stays intact.
///
/// # Arguments
///
/// * `market` - Opening market with its selected exact datasets and same-day publication phases.
/// * `observations` - Raw projections prepared by the contracts on that same market.
/// * `old_date` - Opening valuation date for the pre-roll projections.
/// * `new_date` - Closing valuation date, carrying the opening publication phases.
///
/// # Errors
///
/// Rejects backward rolls, stale sources, contradictory model history and incomplete batches.
pub fn roll_valuation_fixings<'a>(
    market: &MarketContext,
    observations: impl IntoIterator<Item = &'a ProjectedFixing>,
    old_date: Date,
    new_date: Date,
) -> Result<MarketContext> {
    roll(market, observations, old_date, new_date, true)
}

fn roll<'a>(
    market: &MarketContext,
    observations: impl IntoIterator<Item = &'a ProjectedFixing>,
    old_date: Date,
    new_date: Date,
    select_opening_snapshot: bool,
) -> Result<MarketContext> {
    if new_date < old_date {
        return Err(Error::Validation(
            "fixing realization requires a forward date window".into(),
        ));
    }
    // A prior preserve roll can leave an older publication cutoff. Crossings
    // follow the selected information dates, while model provenance must
    // always match the fresh opening valuation date checked below.
    let opening_cutoff = market.get_information_date(old_date);
    let mut closing = market.roll_fixing_publications(opening_cutoff, new_date);
    let closing_cutoff = closing.get_information_date(new_date);
    let mut hidden = BTreeMap::<&str, BTreeSet<Date>>::new();
    let mut required = Vec::new();
    let mut selected = Vec::new();
    for fixing in observations {
        let id = fixing.index_id();
        let date = fixing.date();
        if fixing.as_of() != old_date {
            return Err(Error::Validation(format!(
                "stale projection for '{id}' on {date}"
            )));
        }
        let release = rate_publication_date(id, date)?;
        let known = release < opening_cutoff
            || (release == opening_cutoff && market.get_fixing_published(id, opening_cutoff));
        let released = release < closing_cutoff
            || (release == closing_cutoff && closing.get_fixing_published(id, closing_cutoff));
        if !known && released {
            let series = get_fixing_series(market, id)?;
            match series.get_value_exact(date) {
                Ok(_) if series.model_fixing(date).is_none() => {
                    if !select_opening_snapshot {
                        return Err(Error::Validation(format!(
                            "unpublished exact observation for '{id}' on {date} in opening market"
                        )));
                    }
                    hidden.entry(id).or_default().insert(date);
                }
                Ok(_) | Err(Error::Input(InputError::NotFound { .. })) => {}
                Err(error) => return Err(error),
            }
            required.push((id.to_owned(), date));
            selected.push(fixing.clone());
        }
    }
    for (id, dates) in hidden {
        let series = get_fixing_series(market, id)?;
        let keep = series
            .observations()
            .into_iter()
            .map(|(date, _)| date)
            .filter(|date| !dates.contains(date))
            .collect();
        closing.insert_series_mut(series.select_exact(&keep)?);
    }
    materialize_fixings(&closing, &required, &selected)
}

/// Order projected observations and collapse only identical publications.
/// Conflicting projections remain visible to schedule validation.
///
/// # Arguments
///
/// * `fixings` - Projection metadata to normalize in place by index, fixing date,
///   information date, source and decimal rate. Repeated factor blocks in the
///   underlying coupon schedules are unaffected.
pub fn normalize_projected_fixings(fixings: &mut Vec<ProjectedFixing>) {
    fixings.sort_by(|left, right| {
        (left.index_id(), left.date(), left.as_of(), left.source())
            .cmp(&(
                right.index_id(),
                right.date(),
                right.as_of(),
                right.source(),
            ))
            .then_with(|| left.value().total_cmp(&right.value()))
    });
    fixings.dedup();
}
