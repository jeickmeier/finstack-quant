//! Observation conventions shared with the valuations rate-index registry.

use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor,
    WEEKENDS_ONLY_ID, calendar_by_id_strict,
};
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::{Error, FxHashMap, Result};
use serde::Deserialize;
use time::Month;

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

#[derive(Deserialize)]
struct Index {
    tenor: Option<String>,
    day_count: DayCount,
    market_calendar_id: String,
    fixing_calendar_id: String,
    market_business_day_convention: BusinessDayConvention,
    index_settlement_days: Option<i32>,
    index_calendar_id: Option<String>,
    #[serde(default)]
    index_business_eom: bool,
    #[serde(default)]
    publication_lag_days: i32,
    publication_calendar_id: Option<String>,
}

#[derive(Clone)]
pub(crate) struct ResolvedIndex {
    tenor: Option<Tenor>,
    day_count: DayCount,
    market_business_day_convention: BusinessDayConvention,
    index_settlement_days: Option<i32>,
    index_calendar: &'static dyn HolidayCalendar,
    index_business_eom: bool,
    pub(crate) publication_lag_days: i32,
    fixing_calendar_id: String,
    publication_calendar_id: String,
    pub(crate) publication_calendar: &'static dyn HolidayCalendar,
    /// Value dates whose publication lag stays inside the calendar's supported cache range.
    pub(crate) safe_value_range: Option<(Date, Date)>,
}

impl ResolvedIndex {
    /// A reconstructed term fixing must already fall on a publication day.
    pub(crate) fn validate_term_fixing_key(&self, index_id: &str, date: Date) -> Result<()> {
        if self.tenor.is_some() && !self.publication_calendar.is_business_day(date)? {
            return Err(Error::Validation(format!(
                "{index_id} has no publication on {date} in calendar '{}'; supply a fixing business-day convention or an adjusted reset start",
                self.publication_calendar_id
            )));
        }
        Ok(())
    }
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

pub(crate) fn index(id: &str) -> Result<Option<&'static ResolvedIndex>> {
    static DATA: EmbeddedJsonRegistry<FxHashMap<String, ResolvedIndex>, Registry> =
        EmbeddedJsonRegistry::new(RATE_INDEX_CONVENTIONS_JSON, "rate index");
    Ok(DATA
        .load(|registry| {
            let mut out = FxHashMap::default();
            for entry in registry.entries {
                let record = entry.record;
                let tenor = record.tenor.as_deref().map(Tenor::parse).transpose()?;
                let publication_calendar_id = record
                    .publication_calendar_id
                    .unwrap_or_else(|| record.market_calendar_id.clone());
                let publication_calendar = calendar_by_id_strict(&publication_calendar_id)?;
                let index_calendar_id = record
                    .index_calendar_id
                    .as_deref()
                    .unwrap_or(&record.market_calendar_id);
                let index_calendar = if index_calendar_id == publication_calendar_id {
                    publication_calendar
                } else {
                    calendar_by_id_strict(index_calendar_id)?
                };
                let resolved = ResolvedIndex {
                    tenor,
                    day_count: record.day_count,
                    market_business_day_convention: record.market_business_day_convention,
                    index_settlement_days: record.index_settlement_days,
                    index_calendar,
                    index_business_eom: record.index_business_eom,
                    publication_lag_days: record.publication_lag_days,
                    fixing_calendar_id: record.fixing_calendar_id,
                    publication_calendar_id,
                    publication_calendar,
                    safe_value_range: compute_safe_value_range(
                        publication_calendar,
                        record.publication_lag_days,
                    ),
                };
                for alias in entry.ids {
                    if out.insert(alias.clone(), resolved.clone()).is_some() {
                        return Err(Error::Validation(format!("duplicate rate index {alias}")));
                    }
                }
            }
            Ok(out)
        })?
        .get(id))
}

/// Whether `id` is a registered overnight index, which fixes daily and has no
/// tenor. A custom index is not registered and returns `false`.
pub(crate) fn is_overnight_index(id: &str) -> Result<bool> {
    Ok(index(id)?.is_some_and(|record| record.tenor.is_none()))
}

/// Calendar on which an index's reset lag is counted and its overnight rate is
/// observed.
///
/// Every reader of a floating coupon resolves an omitted calendar here, so the
/// built schedule, a period-by-period rate and a replayed coupon use one grid.
///
/// # Arguments
///
/// * `index_id` - Exact benchmark identifier. A registered index supplies its
///   own fixing calendar; any other index fixes on weekdays.
/// * `named` - Contractual calendar identifier. It always wins over the default
///   and is returned unchecked; the caller resolves it strictly.
///
/// # Errors
///
/// Returns an error if the index convention registry fails to load.
pub(crate) fn index_fixing_calendar_id<'a>(
    index_id: &str,
    named: Option<&'a str>,
) -> Result<&'a str> {
    Ok(match named {
        Some(named) => named,
        None => index(index_id)?.map_or(WEEKENDS_ONLY_ID, |entry| &entry.fixing_calendar_id),
    })
}

/// Day count on which an overnight index is quoted and compounded.
///
/// # Arguments
///
/// * `index_id` - Exact benchmark identifier. A registered overnight index
///   supplies its own day count.
/// * `overnight_basis` - Explicit `Act360` or `Act365F` basis. Required for an
///   index that is not registered. For a registered index it must agree with
///   the registered day count.
///
/// # Returns
///
/// `Act360` or `Act365F`. The coupon's accrual day count never supplies it.
///
/// # Errors
///
/// Returns a validation error for an unregistered index without an explicit
/// basis, a basis that contradicts the registered index, or a day count other
/// than `Act360` or `Act365F`.
pub fn overnight_index_day_count(
    index_id: &str,
    overnight_basis: Option<DayCount>,
) -> Result<DayCount> {
    let registered = index(index_id)?
        .filter(|record| record.tenor.is_none())
        .map(|record| record.day_count);
    let day_count = match (overnight_basis, registered) {
        (Some(explicit), Some(registered)) if explicit != registered => {
            return Err(Error::Validation(format!(
                "overnight_basis {explicit:?} disagrees with {index_id}, which is quoted on {registered:?}"
            )));
        }
        (Some(day_count), _) | (None, Some(day_count)) => day_count,
        (None, None) => {
            return Err(Error::Validation(format!(
                "'{index_id}' is not a registered overnight index; set overnight_basis to Act360 or Act365F"
            )));
        }
    };
    super::overnight::overnight_day_count_basis(day_count)?;
    Ok(day_count)
}

/// Days per year of [`overnight_index_day_count`]: `360.0` or `365.0`.
///
/// # Arguments
///
/// * `index_id` - Exact benchmark identifier.
/// * `overnight_basis` - Explicit basis, on the same terms as
///   [`overnight_index_day_count`].
///
/// # Errors
///
/// Same as [`overnight_index_day_count`].
pub fn overnight_index_basis(index_id: &str, overnight_basis: Option<DayCount>) -> Result<f64> {
    super::overnight::overnight_day_count_basis(overnight_index_day_count(
        index_id,
        overnight_basis,
    )?)
}

fn resolve_joint_calendar(named: &str, published: &str) -> Result<&'static dyn HolidayCalendar> {
    let total = named.len() + 1 + published.len();
    if total <= 128 {
        let mut buf = [0u8; 128];
        buf[..named.len()].copy_from_slice(named.as_bytes());
        buf[named.len()] = b'+';
        buf[named.len() + 1..total].copy_from_slice(published.as_bytes());
        if let Ok(joint) = std::str::from_utf8(&buf[..total]) {
            return calendar_by_id_strict(joint);
        }
    }
    let joint = format!("{named}+{published}");
    calendar_by_id_strict(&joint)
}

fn term_reset_date_with(
    index_id: &str,
    benchmark: Option<&'static ResolvedIndex>,
    calendar: &'static dyn HolidayCalendar,
    accrual_start: Date,
    reset_lag_days: i32,
    business_day_convention: Option<BusinessDayConvention>,
) -> Result<Date> {
    let convention = business_day_convention
        .or_else(|| benchmark.map(|entry| entry.market_business_day_convention))
        .unwrap_or(BusinessDayConvention::Unadjusted);
    let date = super::compute_reset_date(accrual_start, reset_lag_days, convention, calendar)?;
    // When `reset_lag_days > 0 || convention != Unadjusted`, `compute_reset_date` has already
    // placed `date` on a business day of `calendar`, which includes `entry.publication_calendar`.
    if let Some(entry) = benchmark
        && reset_lag_days == 0
        && convention == BusinessDayConvention::Unadjusted
    {
        entry.validate_term_fixing_key(index_id, date)?;
    }
    Ok(date)
}

#[inline]
pub(crate) fn rate_publication_date_with(
    convention: Option<&'static ResolvedIndex>,
    value_date: Date,
) -> Result<Date> {
    let Some(convention) = convention.filter(|entry| entry.publication_lag_days != 0) else {
        return Ok(value_date);
    };
    value_date.add_business_days(
        convention.publication_lag_days,
        convention.publication_calendar,
    )
}

fn validate_projection_tenor_with(
    registered: Option<&'static ResolvedIndex>,
    index_tenor: Option<Tenor>,
    curve: &ForwardCurve,
) -> Result<()> {
    let Some(curve_tenor) = curve.index_tenor() else {
        return Ok(());
    };
    let expected = index_tenor.or_else(|| registered.and_then(|r| r.tenor));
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

fn term_index_interval_with(
    index_id: &str,
    registered: Option<&'static ResolvedIndex>,
    index_tenor: Option<Tenor>,
    index_day_count: Option<DayCount>,
    fixing: Date,
    period: (Date, Date, f64),
    calendar: &dyn HolidayCalendar,
) -> Result<(Date, Date, f64)> {
    if let (Some(selected), Some(convention)) = (index_day_count, registered)
        && selected != convention.day_count
    {
        return Err(Error::Validation(format!(
            "index day count {selected:?} differs from the published convention {:?} for {index_id}",
            convention.day_count
        )));
    }
    let registered_tenor = registered.and_then(|r| r.tenor);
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
        let index_cal = reg.index_calendar;
        let spot_lag = reg.index_settlement_days.ok_or_else(|| {
            Error::Validation(format!(
                "missing index settlement convention for {index_id}"
            ))
        })?;
        let start = fixing.add_business_days(spot_lag, index_cal)?;
        let end = if reg.index_business_eom
            && start.add_business_days(1, index_cal)?.month() != start.month()
        {
            let unadjusted = tenor.add_to_date(start, None, BusinessDayConvention::Unadjusted)?;
            finstack_quant_core::dates::adjust(
                unadjusted.end_of_month(),
                BusinessDayConvention::Preceding,
                index_cal,
            )?
        } else {
            tenor.add_to_date(start, Some(index_cal), reg.market_business_day_convention)?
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

/// Per-schedule hoisted rate-index conventions resolved once during compilation.
#[derive(Clone)]
pub(crate) struct ResolvedTermConventions {
    registered: Option<&'static ResolvedIndex>,
    reset_calendar: &'static dyn HolidayCalendar,
    pub(crate) fixing_series_id: String,
}

impl ResolvedTermConventions {
    /// Resolve registry metadata, joint reset calendar, and canonical `FIXING:{index_id}` once.
    ///
    /// Does not eagerly validate `index_tenor`/`index_day_count`/`index_settlement_days` so
    /// seasoned historical periods that never enter the curve-projection branch preserve exact
    /// deferred-validation semantics.
    pub(crate) fn compile(
        index_id: &str,
        fixing_calendar_id: &str,
        fixing_calendar: &'static dyn HolidayCalendar,
        is_overnight: bool,
    ) -> Result<Self> {
        let registered = index(index_id)?;
        let reset_calendar = if is_overnight {
            fixing_calendar
        } else {
            match registered.filter(|entry| entry.tenor.is_some()) {
                Some(entry) if fixing_calendar_id == entry.publication_calendar_id => {
                    entry.publication_calendar
                }
                Some(entry) => {
                    resolve_joint_calendar(fixing_calendar_id, &entry.publication_calendar_id)?
                }
                None => fixing_calendar,
            }
        };
        Ok(Self {
            registered,
            reset_calendar,
            fixing_series_id: fixing_series_id(index_id),
        })
    }

    #[inline]
    pub(crate) fn term_reset_date(
        &self,
        index_id: &str,
        accrual_start: Date,
        reset_lag_days: i32,
        business_day_convention: BusinessDayConvention,
    ) -> Result<Date> {
        term_reset_date_with(
            index_id,
            self.registered.filter(|entry| entry.tenor.is_some()),
            self.reset_calendar,
            accrual_start,
            reset_lag_days,
            Some(business_day_convention),
        )
    }

    #[inline]
    pub(crate) fn publication_date(&self, value_date: Date) -> Result<Date> {
        rate_publication_date_with(self.registered, value_date)
    }

    #[inline]
    pub(crate) fn validate_projection_tenor(
        &self,
        index_tenor: Option<Tenor>,
        curve: &ForwardCurve,
    ) -> Result<()> {
        validate_projection_tenor_with(self.registered, index_tenor, curve)
    }

    #[inline]
    pub(crate) fn term_index_interval(
        &self,
        spec: &super::specs::FloatingRateSpec,
        fixing: Date,
        period: (Date, Date, f64),
        fixing_calendar: &dyn HolidayCalendar,
    ) -> Result<(Date, Date, f64)> {
        term_index_interval_with(
            spec.index_id.as_str(),
            self.registered,
            spec.index_tenor,
            spec.index_day_count,
            fixing,
            period,
            fixing_calendar,
        )
    }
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
///   publication calendar. Defaults to the registered index's own fixing calendar,
///   or weekends only for a custom series.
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
    let fixing_calendar_id = index_fixing_calendar_id(index_id, fixing_calendar_id)?;
    let calendar: &'static dyn HolidayCalendar = match benchmark {
        Some(entry) if fixing_calendar_id == entry.publication_calendar_id => {
            entry.publication_calendar
        }
        Some(entry) => resolve_joint_calendar(fixing_calendar_id, &entry.publication_calendar_id)?,
        None => calendar_by_id_strict(fixing_calendar_id)?,
    };
    term_reset_date_with(
        index_id,
        benchmark,
        calendar,
        accrual_start,
        reset_lag_days,
        business_day_convention,
    )
}

/// Pre-resolved benchmark publication calendar and lag for repeated daily lookups.
#[derive(Clone, Copy)]
pub struct RatePublication(Option<&'static ResolvedIndex>);

impl RatePublication {
    /// Resolve the publication schedule for `index_id` once outside a daily loop.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Exact benchmark identifier in the rate-index convention registry.
    ///   Unregistered custom series are treated as value-date publications.
    ///
    /// # Errors
    ///
    /// Returns an error if the global index convention registry fails to load.
    pub fn resolve(index_id: &str) -> Result<Self> {
        Ok(Self(index(index_id)?))
    }

    /// Earliest publication date for `value_date`.
    ///
    /// # Arguments
    ///
    /// * `value_date` - Business date used to key the underlying fixing.
    ///
    /// # Errors
    ///
    /// Returns an error for missing required publication calendar coverage.
    #[inline]
    pub fn date(self, value_date: Date) -> Result<Date> {
        rate_publication_date_with(self.0, value_date)
    }

    /// Whether every observation in `[first_obs_start, window_end)` is guaranteed
    /// to publish strictly after `as_of` when publication lag is non-negative.
    ///
    /// # Arguments
    ///
    /// * `first_obs_start` - Adjusted start date of the first observation.
    /// * `window_end` - Exclusive upper bound of the observation window.
    /// * `as_of` - Valuation date to compare against.
    #[inline]
    pub fn always_after(self, first_obs_start: Date, window_end: Date, as_of: Date) -> bool {
        let lag = self.0.map_or(0, |entry| entry.publication_lag_days);
        lag >= 0 && first_obs_start > as_of && window_end > first_obs_start
    }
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
    rate_publication_date_with(index(index_id)?, value_date)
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
    curve: &ForwardCurve,
) -> Result<()> {
    let registered = if index_tenor.is_none() && curve.index_tenor().is_some() {
        index(index_id)?
    } else {
        None
    };
    validate_projection_tenor_with(registered, index_tenor, curve)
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
    term_index_interval_with(
        index_id,
        index(index_id)?,
        index_tenor,
        index_day_count,
        fixing,
        period,
        calendar,
    )
}
