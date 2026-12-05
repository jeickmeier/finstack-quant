//! Observation conventions shared with the valuations rate-index registry.

use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor,
    calendar_by_id_strict,
};
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::{Error, FxHashMap, Result};
use serde::Deserialize;

/// Single embedded source for rate-index observation and swap-market conventions.
pub const RATE_INDEX_CONVENTIONS_JSON: &str =
    include_str!("../../data/rate_index_conventions.json");

#[derive(Deserialize)]
struct Registry {
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    ids: Vec<String>,
    record: Index,
}

#[derive(Clone, Deserialize)]
struct Index {
    tenor: Option<String>,
    day_count: DayCount,
    market_calendar_id: String,
    market_business_day_convention: BusinessDayConvention,
    index_settlement_days: Option<i32>,
    index_calendar_id: Option<String>,
    #[serde(default)]
    index_business_eom: bool,
    #[serde(default)]
    publication_lag_days: i32,
    publication_calendar_id: Option<String>,
}

fn index(id: &str) -> Result<Option<&'static Index>> {
    static DATA: EmbeddedJsonRegistry<FxHashMap<String, Index>, Registry> =
        EmbeddedJsonRegistry::new(RATE_INDEX_CONVENTIONS_JSON, "rate index");
    Ok(DATA
        .load(|registry| {
            let mut out = FxHashMap::default();
            for entry in registry.entries {
                for alias in entry.ids {
                    if out.insert(alias.clone(), entry.record.clone()).is_some() {
                        return Err(Error::Validation(format!("duplicate rate index {alias}")));
                    }
                }
            }
            Ok(out)
        })?
        .get(id))
}

/// Resolve the contractual observation date for an in-advance term benchmark.
/// A registered benchmark may only fix on a day when its administrator publishes.
///
/// # Arguments
///
/// * `index_id` - Exact benchmark identifier. A custom series has no additional
///   publication-calendar restriction.
/// * `accrual_start` - Unlagged date of the contractual reset component.
/// * `reset_lag_days` - Nonnegative number of fixing business days before the start.
/// * `business_day_convention` - Contractual adjustment after applying the lag.
///   If omitted, registered benchmarks use their convention and custom series remain unadjusted.
/// * `fixing_calendar_id` - Contractual fixing calendar, combined with the registered
///   publication calendar. Defaults to that publication calendar, or weekends only for a custom series.
///
/// # Errors
///
/// Returns an error for an invalid lag, unavailable calendar coverage, or an explicitly
/// unadjusted registered reset that falls outside the benchmark's publication calendar.
pub fn term_reset_date(
    index_id: &str,
    accrual_start: Date,
    reset_lag_days: i32,
    business_day_convention: Option<BusinessDayConvention>,
    fixing_calendar_id: Option<&str>,
) -> Result<Date> {
    let benchmark = index(index_id)?.filter(|entry| entry.tenor.is_some());
    let publication_id = benchmark.map(|entry| {
        entry
            .publication_calendar_id
            .as_deref()
            .unwrap_or(&entry.market_calendar_id)
    });
    let joint_id;
    let calendar_id = match (fixing_calendar_id, publication_id) {
        (Some(named), Some(published)) if named != published => {
            joint_id = format!("{named}+{published}");
            joint_id.as_str()
        }
        (Some(named), _) => named,
        (None, Some(published)) => published,
        (None, None) => finstack_quant_core::dates::WEEKENDS_ONLY_ID,
    };
    let calendar = calendar_by_id_strict(calendar_id)?;
    let convention = business_day_convention
        .or_else(|| benchmark.map(|entry| entry.market_business_day_convention))
        .unwrap_or(BusinessDayConvention::Unadjusted);
    let date = super::compute_reset_date(accrual_start, reset_lag_days, convention, calendar)?;
    if let Some(entry) = benchmark {
        check_publication_day(index_id, date, entry)?;
    }
    Ok(date)
}

/// Earliest publication date for a benchmark value date.
///
/// # Arguments
///
/// * `index_id` - Exact benchmark identifier in the rate-index convention registry.
///   Unregistered custom series are treated as value-date publications.
/// * `value_date` - Business date used to key the underlying fixing.
///
/// # Errors
///
/// Returns an error for missing required publication calendar coverage.
pub fn rate_publication_date(index_id: &str, value_date: Date) -> Result<Date> {
    let Some(convention) = index(index_id)? else {
        return Ok(value_date);
    };
    if convention.publication_lag_days == 0 {
        return Ok(value_date);
    }
    let calendar = calendar_by_id_strict(
        convention
            .publication_calendar_id
            .as_deref()
            .unwrap_or(&convention.market_calendar_id),
    )?;
    value_date.add_business_days(convention.publication_lag_days, calendar)
}

/// Validate the original key of a reconstructed term-index observation before
/// adding it to history. A supplied key cannot be rolled onto a different date.
pub(crate) fn validate_term_fixing_key(index_id: &str, date: Date) -> Result<()> {
    if let Some(entry) = index(index_id)?.filter(|entry| entry.tenor.is_some()) {
        check_publication_day(index_id, date, entry)?;
    }
    Ok(())
}

fn check_publication_day(index_id: &str, date: Date, entry: &Index) -> Result<()> {
    let calendar_id = entry
        .publication_calendar_id
        .as_deref()
        .unwrap_or(&entry.market_calendar_id);
    if !calendar_by_id_strict(calendar_id)?.is_business_day(date)? {
        return Err(Error::Validation(format!(
            "{index_id} has no publication on {date} in calendar '{calendar_id}'; supply a fixing business-day convention or an adjusted reset start"
        )));
    }
    Ok(())
}

/// Check the projection curve's declared index tenor against the quoted benchmark.
///
/// # Arguments
///
/// * `index_id` - Benchmark identifier used to resolve its registered quoted tenor.
/// * `index_tenor` - Explicit contractual tenor for a custom index. If absent, use
///   the registered tenor. An unregistered index without a quoted tenor imposes no restriction.
/// * `curve` - Forward projection curve. Its optional index tenor describes the quote
///   underlying its projection factors. A curve without tenor metadata can project any tenor.
///
/// # Errors
///
/// Returns a validation error if the curve declares a different tenor from the quoted index.
pub fn validate_projection_tenor(
    index_id: &str,
    index_tenor: Option<Tenor>,
    curve: &finstack_quant_core::market_data::term_structures::ForwardCurve,
) -> Result<()> {
    let Some(curve_tenor) = curve.index_tenor() else {
        return Ok(());
    };
    let expected = index_tenor.or(index(index_id)?
        .and_then(|r| r.tenor.as_deref())
        .map(Tenor::parse)
        .transpose()?);
    if let Some(expected) = expected
        && expected != curve_tenor
    {
        return Err(Error::Validation(format!(
            "index tenor {expected} differs from tenor {curve_tenor} on projection curve '{}'",
            curve.id()
        )));
    }
    Ok(())
}

/// Resolve index dates and annualization independently from coupon accrual.
///
/// # Arguments
///
/// * `index_id` - Exact contractual benchmark identifier used to look up published terms.
/// * `index_tenor` - Optional explicit quoted deposit tenor. Must agree with registered
///   benchmark terms. An unregistered series with no tenor uses the full coupon component.
/// * `index_day_count` - Optional annualization convention for the underlying deposit.
///   Registered benchmarks use their published basis; explicitly supplied conventions must agree.
/// * `fixing` - Value date of the term-rate publication, used to determine spot settlement.
/// * `period` - Contractual component start, end and day-count fraction. A custom variable-term
///   index can explicitly use this component as its underlying loan.
/// * `calendar` - Contractual fixing calendar for custom benchmark maturity adjustments.
///
/// # Errors
///
/// Returns an error for an incompatible tenor, missing index convention or invalid dates.
pub fn term_index_interval(
    index_id: &str,
    index_tenor: Option<Tenor>,
    index_day_count: Option<DayCount>,
    fixing: Date,
    period: (Date, Date, f64),
    calendar: &dyn HolidayCalendar,
) -> Result<(Date, Date, f64)> {
    let registered = index(index_id)?;
    if let (Some(selected), Some(convention)) = (index_day_count, registered)
        && selected != convention.day_count
    {
        return Err(Error::Validation(format!(
            "index day count {selected:?} differs from the published convention {:?} for {index_id}",
            convention.day_count
        )));
    }
    let registered_tenor = registered
        .and_then(|r| r.tenor.as_deref())
        .map(Tenor::parse)
        .transpose()?;
    if let (Some(requested), Some(expected)) = (index_tenor, registered_tenor)
        && requested != expected
    {
        return Err(Error::Validation(format!(
            "index tenor {requested} conflicts with registered tenor {expected} for {index_id}"
        )));
    }
    let Some(tenor) = index_tenor.or(registered_tenor) else {
        let alpha = if let Some(basis) = index_day_count {
            basis.year_fraction(period.0, period.1, DayCountContext::default())?
        } else {
            period.2
        };
        return Ok((period.0, period.1, alpha));
    };
    let (start, end) = if let Some(reg) = registered {
        let calendar = calendar_by_id_strict(
            reg.index_calendar_id
                .as_deref()
                .unwrap_or(&reg.market_calendar_id),
        )?;
        let spot_lag = reg.index_settlement_days.ok_or_else(|| {
            Error::Validation(format!(
                "missing index settlement convention for {index_id}"
            ))
        })?;
        let start = fixing.add_business_days(spot_lag, calendar)?;
        let end = if reg.index_business_eom
            && start.add_business_days(1, calendar)?.month() != start.month()
        {
            let unadjusted = tenor.add_to_date(start, None, BusinessDayConvention::Unadjusted)?;
            finstack_quant_core::dates::adjust(
                unadjusted.end_of_month(),
                BusinessDayConvention::Preceding,
                calendar,
            )?
        } else {
            tenor.add_to_date(start, Some(calendar), reg.market_business_day_convention)?
        };
        (start, end)
    } else {
        (
            period.0,
            tenor.add_to_date(
                period.0,
                Some(calendar),
                BusinessDayConvention::ModifiedFollowing,
            )?,
        )
    };
    let basis = index_day_count.or_else(|| registered.map(|r| r.day_count));
    let alpha = match basis {
        Some(basis) => basis.year_fraction(
            start,
            end,
            DayCountContext {
                calendar: Some(calendar),
                ..Default::default()
            },
        )?,
        None if (start, end) == (period.0, period.1) => period.2,
        None => {
            return Err(Error::Validation(format!(
                "custom index {index_id} requires index_day_count for its tenor {tenor}"
            )));
        }
    };
    Ok((start, end, alpha))
}
