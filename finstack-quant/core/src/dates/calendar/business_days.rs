//! Holiday calendars and business day adjustment conventions.
//!
//! This module implements industry-standard business day adjustment rules used
//! for cashflow date adjustments in fixed income and derivatives markets.
//!
//! # Core Components
//!
//! 1. [`HolidayCalendar`]: Trait for querying market-specific holidays
//! 2. [`BusinessDayConvention`]: ISDA-standard adjustment rules
//! 3. [`adjust`]: Date adjustment function applying conventions
//!
//! # Business Day Conventions
//!
//! Following ISDA 2006 Definitions Section 4.12:
//! - **Following**: Move to next business day
//! - **Preceding**: Move to previous business day
//! - **ModifiedFollowing**: Following, unless crosses month boundary
//! - **ModifiedPreceding**: Preceding, unless crosses month boundary
//! - **Nearest**: closer business day; a tie rolls Following (FpML / QuantLib)
//!
//! # Built-in Calendars
//!
//! Standard market calendars included:
//! - **TARGET2**: European Central Bank / SEPA
//! - **NYSE**: New York Stock Exchange
//! - **GBLO**: United Kingdom (London) bank holidays
//! - **USNY**: US Federal Reserve (New York)
//! - **JPTO**: Japan (Tokyo) bank holidays
//!
//! # Standards References
//!
//! - **ISDA**: 2006 ISDA Definitions, Section 4.12 (Business Day Conventions)
//! - **FpML**: BusinessDayConventionEnum
//! - **ISO 20022**: Business Day Convention codes
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::dates::{adjust, calendar_by_id_strict, BusinessDayConvention, Date};
//! use time::Month;
//!
//! let target2 = calendar_by_id_strict("target2")?;
//! let date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"); // New Year (holiday)
//! let adjusted = adjust(date, BusinessDayConvention::Following, target2)?;
//! assert!(adjusted > date); // Moved to next business day
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use crate::{Error, InputError};
use time::{Date, Duration};

/// The calendar day one `step_days` (±1) away from `date`, or `None` past the
/// supported date range.
#[inline]
fn step_date(date: Date, step_days: i32) -> Option<Date> {
    date.checked_add(Duration::days(i64::from(step_days)))
}

/// Seek the first business day strictly after `date` in the direction of
/// `step_days` (±1), classifying each candidate with `cal` while `within`
/// accepts it.
///
/// There is no closed-day cap (CORE-CONVENTIONS-006): the search ends on a
/// business day (`Ok(Some)`), on the first candidate `within` rejects or the
/// end of the supported date range (`Ok(None)`), or on the calendar's
/// membership error, which propagates.
pub(crate) fn seek_business_day_after<C: HolidayCalendar + ?Sized>(
    date: Date,
    step_days: i32,
    cal: &C,
    within: impl Fn(Date) -> bool,
) -> crate::Result<Option<Date>> {
    let mut current = date;
    while let Some(next) = step_date(current, step_days) {
        if !within(next) {
            return Ok(None);
        }
        if cal.is_business_day(next)? {
            return Ok(Some(next));
        }
        current = next;
    }
    Ok(None)
}

/// Nearest business day to the closed date `date`: the minimum calendar-day
/// distance, Following on a tie.
///
/// Both sides advance one day at a time and the search stops as soon as the
/// answer is proved, so no farther date is classified. A one-sided answer is
/// returned only when the other side has run out of representable dates.
fn seek_nearest<C: HolidayCalendar + ?Sized>(date: Date, cal: &C) -> crate::Result<Option<Date>> {
    let mut forward = Some(date);
    let mut backward = Some(date);
    loop {
        forward = forward.and_then(|d| step_date(d, 1));
        if let Some(candidate) = forward
            && cal.is_business_day(candidate)?
        {
            return Ok(Some(candidate));
        }
        backward = backward.and_then(|d| step_date(d, -1));
        if let Some(candidate) = backward
            && cal.is_business_day(candidate)?
        {
            return Ok(Some(candidate));
        }
        if forward.is_none() && backward.is_none() {
            return Ok(None);
        }
    }
}

/// Inclusive lower and upper bounds of one continuous calendar coverage period.
/// An absent bound extends to the corresponding limit of the date domain.
pub type CalendarPeriod = (Option<Date>, Option<Date>);

/// Trait for market-specific holiday calendars.
///
/// Implementors define market-specific holidays in [`is_holiday`](Self::is_holiday)
/// and state their weekend rule in [`is_business_day`](Self::is_business_day).
///
/// # Implementation Guide
///
/// When implementing a custom calendar:
/// 1. Return `true` from [`is_holiday`](Self::is_holiday) for market-specific
///    non-working days (exchanges closed, bank holidays)
/// 2. Implement [`is_business_day`](Self::is_business_day) as "not a weekend
///    under the market's weekend convention and not a holiday"
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{DateExt, HolidayCalendar};
/// use time::Date;
///
/// struct CustomCalendar;
///
/// impl HolidayCalendar for CustomCalendar {
///     fn is_holiday(&self, date: Date) -> finstack_quant_core::Result<bool> {
///         // Example: Only New Year's Day
///         Ok(date.month() == time::Month::January && date.day() == 1)
///     }
///
///     fn is_business_day(&self, date: Date) -> finstack_quant_core::Result<bool> {
///         Ok(!date.is_weekend() && !self.is_holiday(date)?)
///     }
/// }
///
/// let cal = CustomCalendar;
/// let new_year = Date::from_calendar_date(2025, time::Month::January, 1).expect("Valid date");
/// assert!(cal.is_holiday(new_year)?);
/// assert!(!cal.is_business_day(new_year)?); // Holiday = not business day
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub trait HolidayCalendar: Send + Sync {
    /// Returns `true` if `date` is a holiday according to this calendar.
    ///
    /// A weekend day can carry a holiday label when a rule or dated closure
    /// applies. Calendars with `ignore_weekends` suppress labels on their
    /// ordinary weekends. Use [`HolidayCalendar::is_business_day`] for
    /// scheduling and settlement.
    ///
    /// # Errors
    ///
    /// Returns an error when the calendar cannot determine membership for
    /// `date` (for example missing required source data or an invalid
    /// definition). A failure is never reported as "not a holiday".
    ///
    /// # Arguments
    ///
    /// * `date` - Calendar date to classify.
    fn is_holiday(&self, date: Date) -> crate::Result<bool>;

    /// Returns `true` if the `date` is a business day according to the
    /// calendar.
    ///
    /// Built-in calendars normally close on Saturdays and Sundays, with
    /// documented exchange sessions listed as exceptions. Holiday labels
    /// follow [`Self::is_holiday`].
    ///
    /// # Errors
    ///
    /// Returns an error when the calendar cannot determine membership for
    /// `date`; a failure is never reported as a business day.
    ///
    /// # Arguments
    ///
    /// * `date` - Calendar date to classify.
    fn is_business_day(&self, date: Date) -> crate::Result<bool>;

    /// Counts business days in the half-open interval `[start, end)`.
    ///
    /// Returns zero when `start == end`. Implementors may override this method
    /// with an equivalent optimized count.
    ///
    /// # Errors
    ///
    /// Returns an error for a reversed range (`start > end`) and the first
    /// membership error for any date in the interval.
    ///
    /// # Arguments
    ///
    /// * `start` - First date included in the count.
    /// * `end` - Boundary date excluded from the count.
    fn count_business_days(&self, start: Date, end: Date) -> crate::Result<i32> {
        count_business_days_by_scan(self, start, end)
    }

    /// Optional human-friendly metadata for the calendar.
    #[inline]
    fn metadata(&self) -> Option<CalendarMetadata> {
        None
    }

    /// Sorted inclusive coverage periods. All included dates must be covered
    /// for a count to succeed. An unbounded period supplies no restriction.
    fn supported_periods(&self) -> &[CalendarPeriod] {
        &[(None, None)]
    }

    /// Canonical identifier that reconstructs this calendar through the
    /// registered calendar resolver.
    ///
    /// Custom calendars should return `None` unless their identifier is
    /// registered and resolves to identical behavior.
    fn calendar_id(&self) -> Option<String> {
        self.metadata().map(|metadata| metadata.id.to_string())
    }
}

impl<T: HolidayCalendar + ?Sized> HolidayCalendar for &T {
    fn is_holiday(&self, date: Date) -> crate::Result<bool> {
        (**self).is_holiday(date)
    }

    fn is_business_day(&self, date: Date) -> crate::Result<bool> {
        (**self).is_business_day(date)
    }

    fn count_business_days(&self, start: Date, end: Date) -> crate::Result<i32> {
        (**self).count_business_days(start, end)
    }

    fn metadata(&self) -> Option<CalendarMetadata> {
        (**self).metadata()
    }

    fn supported_periods(&self) -> &[CalendarPeriod] {
        (**self).supported_periods()
    }

    fn calendar_id(&self) -> Option<String> {
        (**self).calendar_id()
    }
}

/// Business days in `[start, end)` by testing each date with
/// [`HolidayCalendar::is_business_day`]; validates `start` before returning
/// zero when `start == end`, and errors when `start > end`.
pub(super) fn count_business_days_by_scan<C: HolidayCalendar + ?Sized>(
    calendar: &C,
    start: Date,
    end: Date,
) -> crate::Result<i32> {
    super::year_cache::reject_reversed(start, end)?;
    if start == end {
        calendar.is_business_day(start)?;
        return Ok(0);
    }
    let mut count = 0_i32;
    let mut current = start;
    while current < end {
        if calendar.is_business_day(current)? {
            count += 1;
        }
        current += Duration::days(1);
    }
    Ok(count)
}

/// Basic metadata describing a holiday calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CalendarMetadata {
    /// Lowercase identifier (stable code).
    pub id: &'static str,
    /// Human-readable name of the calendar.
    pub name: &'static str,
    /// Whether weekends are ignored when classifying holidays.
    pub ignore_weekends: bool,
    /// Sorted inclusive coverage periods. Gaps and dates outside the periods are unsupported.
    pub supported_periods: &'static [CalendarPeriod],
}

/// Business day adjustment conventions per ISDA standards.
///
/// Defines how dates are adjusted when they fall on non-business days
/// (weekends or holidays). Used throughout fixed income and derivatives
/// markets for determining payment dates, fixing dates, and maturity dates.
///
/// # Standards References
///
/// - **ISDA**: 2006 ISDA Definitions, Section 4.12
/// - **FpML**: BusinessDayConventionEnum
/// - **ISO 20022**: Business Day Convention codes
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{adjust, calendar_by_id_strict, BusinessDayConvention, Date};
/// use time::Month;
///
/// let target2 = calendar_by_id_strict("target2")?;
/// // Saturday, January 4, 2025
/// let weekend = Date::from_calendar_date(2025, Month::January, 4).expect("Valid date");
///
/// // Following: moves to next Monday (Jan 6)
/// let adj = adjust(weekend, BusinessDayConvention::Following, target2)?;
/// assert_eq!(adj.day(), 6);
///
/// // Preceding: moves to previous Friday (Jan 3)
/// let adj = adjust(weekend, BusinessDayConvention::Preceding, target2)?;
/// assert_eq!(adj.day(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// There is no default convention: every roll selects one explicitly
/// (CORE-CONVENTIONS-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BusinessDayConvention {
    /// No adjustment - date remains as specified.
    ///
    /// **ISDA**: Section 4.12(a) - "Unadjusted"
    /// **FpML**: "NONE"
    Unadjusted,

    /// Adjust to next business day (may cross month boundary).
    ///
    /// **ISDA**: Section 4.12(b) - "Following Business Day Convention"
    /// **FpML**: "FOLLOWING"
    /// **ISO 20022**: "FWNG"
    Following,

    /// Following, unless that crosses into next month, then preceding.
    ///
    /// Ensures month-end dates don't shift to next month, important for
    /// consistent period calculations in swaps and bonds.
    ///
    /// **ISDA**: Section 4.12(c) - "Modified Following Business Day Convention"
    /// **FpML**: "MODFOLLOWING"
    /// **ISO 20022**: "MODF"
    ModifiedFollowing,

    /// Adjust to previous business day (may cross month boundary).
    ///
    /// **ISDA**: Section 4.12(d) - "Preceding Business Day Convention"
    /// **FpML**: "PRECEDING"
    /// **ISO 20022**: "PREC"
    Preceding,

    /// Preceding, unless that crosses into previous month, then following.
    ///
    /// **ISDA**: Section 4.12(e) - "Modified Preceding Business Day Convention"
    /// **FpML**: "MODPRECEDING"
    ModifiedPreceding,

    /// Adjust to the closer business day. A tie (equal calendar-day distance)
    /// rolls Following, matching FpML `NEAREST` and QuantLib `Nearest`.
    ///
    /// **FpML**: "NEAREST"
    Nearest,
}

/// `Display` emits the snake_case serde name so `to_string()` round-trips
/// through `FromStr` and matches the JSON wire form.
impl core::fmt::Display for BusinessDayConvention {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        crate::wire::write_serde_label(self, f)
    }
}

/// Parses the canonical snake_case serde name, ignoring surrounding whitespace
/// and ASCII case.
impl core::str::FromStr for BusinessDayConvention {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        crate::wire::serde_parse_ascii_lowercase_with_context("Unknown business day convention", s)
    }
}

/// Adjust `date` according to `conv` utilising `cal` for holiday lookup.
///
/// `Unadjusted` returns `date` without classifying it. Otherwise an open
/// `date` is returned unchanged and a closed one is rolled. There is no
/// closed-day cap: a long closure is searched through. The Modified
/// conventions reverse from the original date once every remaining day of
/// its year and month is proved closed, so a fully closed month can yield a
/// date in a neighboring month. Nearest stops as soon as the minimal distance
/// (Following on a tie) is proved.
///
/// # Errors
///
/// Returns [`InputError::AdjustmentFailed`] when the search reaches the end
/// of the supported date range without a business day, and propagates the
/// calendar's error when membership of a needed date cannot be determined.
///
/// Example:
/// ```
/// use finstack_quant_core::dates::{adjust, calendar_by_id_strict, BusinessDayConvention, Date};
/// use time::Month;
/// let cal = calendar_by_id_strict("target2").expect("built-in calendar");
/// let sat = Date::from_calendar_date(2025, Month::January, 4).expect("Valid date");
/// let adj = adjust(sat, BusinessDayConvention::Following, cal).expect("Adjustment should succeed");
/// assert_eq!(adj, Date::from_calendar_date(2025, Month::January, 6).expect("Valid date"));
/// ```
///
/// # Arguments
///
/// * `date` - Unadjusted date to test and, if necessary, roll to a business day.
/// * `conv` - Business-day convention that selects the roll direction and
///   month-crossing treatment.
/// * `cal` - Holiday calendar used to determine whether candidate dates are
///   business days.
pub fn adjust<C: HolidayCalendar + ?Sized>(
    date: Date,
    conv: BusinessDayConvention,
    cal: &C,
) -> Result<Date, Error> {
    if conv == BusinessDayConvention::Unadjusted || cal.is_business_day(date)? {
        return Ok(date);
    }
    let anywhere = |_: Date| true;
    // Search direction and whether leaving the original year/month reverses it.
    let (step, modified) = match conv {
        BusinessDayConvention::Unadjusted => return Ok(date),
        BusinessDayConvention::Following => (1, false),
        BusinessDayConvention::ModifiedFollowing => (1, true),
        BusinessDayConvention::Preceding => (-1, false),
        BusinessDayConvention::ModifiedPreceding => (-1, true),
        BusinessDayConvention::Nearest => {
            return seek_nearest(date, cal)?.ok_or_else(|| adjustment_failed(date, conv));
        }
    };
    let found = if modified {
        let same_month = |d: Date| (d.year(), d.month()) == (date.year(), date.month());
        match seek_business_day_after(date, step, cal, same_month)? {
            Some(candidate) => Some(candidate),
            None => seek_business_day_after(date, -step, cal, anywhere)?,
        }
    } else {
        seek_business_day_after(date, step, cal, anywhere)?
    };
    found.ok_or_else(|| adjustment_failed(date, conv))
}

/// The error for a business-day search that reached the end of the supported
/// date range without finding a business day.
pub(crate) fn adjustment_failed(date: Date, convention: BusinessDayConvention) -> Error {
    Error::Input(InputError::AdjustmentFailed { date, convention })
}

// Runtime discovery helpers

/// Returns the identifiers of all built-in holiday calendars that have been
/// compiled into the crate.
///
/// Identifiers are lowercase, stable market codes (e.g., `"gblo"`, `"target2"`).
/// They are suitable for serialization and long-lived pipelines.
///
/// Example using the strict resolution API:
/// ```
/// use finstack_quant_core::dates::{available_calendars, calendar_by_id_strict};
/// use finstack_quant_core::types::CalendarId;
/// let ids = available_calendars();
/// let id = CalendarId::from(ids[0]);
/// assert!(calendar_by_id_strict(id.as_str()).is_ok());
/// ```
#[inline]
pub const fn available_calendars() -> &'static [&'static str] {
    super::calendars_generated::registry::ALL_IDS
}

/// Resolve a calendar ID strictly, naming close matches on a miss.
///
/// This is the one resolver behind every optional-calendar API in the
/// workspace; use it instead of pairing the generated registry's `calendar_by_id` with
/// `Error::calendar_not_found_with_suggestions` by hand.
///
/// # Arguments
///
/// * `id` - Canonical lowercase calendar identifier (for example `"nyse"` or
///   `"target2"`); see [`available_calendars`] for the registry. Joining
///   identifiers with `+` (for example `"nyse+gblo"`) resolves to a union
///   calendar that is a business day only when every member is.
///
/// # Errors
///
/// Returns `InputError::CalendarNotFound` carrying fuzzy suggestions drawn
/// from [`available_calendars`] when `id` (or any `+`-joined member) is not
/// a built-in calendar.
pub fn calendar_by_id_strict(id: &str) -> crate::Result<&'static dyn HolidayCalendar> {
    if id.contains('+') {
        return joint_calendar(id);
    }
    super::calendars_generated::registry::calendar_by_id(id)
        .ok_or_else(|| crate::Error::calendar_not_found_with_suggestions(id, available_calendars()))
}

/// Canonical identifier of the calendar an id resolves to.
///
/// A built-in calendar reports its registry id (`"USNY"` gives `"usny"`); a
/// `+`-joined union reports its members trimmed, lower-cased, sorted and
/// de-duplicated (`"GBLO + nyse"` gives `"gblo+nyse"`), which is the key the
/// union is interned under. Two ids with the same canonical form resolve to
/// the same calendar.
///
/// # Arguments
///
/// * `id` - Calendar identifier accepted by [`calendar_by_id_strict`]: a
///   built-in id in any case, or `+`-joined built-in ids.
///
/// # Errors
///
/// Returns `InputError::CalendarNotFound` (with suggestions) when `id` or any
/// `+`-joined member is not a built-in calendar.
pub fn canonical_calendar_id(id: &str) -> crate::Result<String> {
    let calendar = calendar_by_id_strict(id)?;
    Ok(match calendar.metadata() {
        Some(metadata) => metadata.id.to_string(),
        None => joint_members(id).join("+"),
    })
}

/// Members of a `+`-joined calendar id: trimmed, lower-cased, sorted, de-duplicated.
pub(super) fn joint_members(id: &str) -> Vec<String> {
    let mut parts: Vec<String> = id
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    parts.sort_unstable();
    parts.dedup();
    parts
}

/// Resolve a canonical lowercase built-in calendar id to its concrete static [`Calendar`](super::types::Calendar).
pub(super) fn builtin_calendar(id: &str) -> Option<&'static super::types::Calendar> {
    use super::calendars_generated as g;
    match id {
        "asx" => Some(&g::ASX),
        "auce" => Some(&g::AUCE),
        "brbd" => Some(&g::BRBD),
        "bse" => Some(&g::BSE),
        "cato" => Some(&g::CATO),
        "chzh" => Some(&g::CHZH),
        "defr" => Some(&g::DEFR),
        "eurex" => Some(&g::EUREX),
        "ficc_gsd" => Some(&g::FICC_GSD),
        "gblo" => Some(&g::GBLO),
        "hkex" => Some(&g::HKEX),
        "hkhk" => Some(&g::HKHK),
        "jpto" => Some(&g::JPTO),
        "jpx" => Some(&g::JPX),
        "nerc" => Some(&g::NERC),
        "nse" => Some(&g::NSE),
        "nyse" => Some(&g::NYSE),
        "nzau" => Some(&g::NZAU),
        "sgsi" => Some(&g::SGSI),
        "sifma" => Some(&g::SIFMA),
        "six" => Some(&g::SIX),
        "sofr" => Some(&g::SOFR),
        "sse" => Some(&g::SSE),
        "target2" => Some(&g::TARGET2),
        "tsx" => Some(&g::TSX),
        "usny" => Some(&g::USNY),
        "weekends_only" => Some(&g::WEEKENDS_ONLY),
        _ => None,
    }
}

type JointCalendarMap = std::sync::RwLock<crate::FxHashMap<String, &'static dyn HolidayCalendar>>;

/// Interned union calendars keyed by their normalized `a+b` identifier.
///
/// Composite calendars borrow their members, so a `'static` handle needs a
/// `'static` member slice; leaking one boxed composite per distinct
/// combination is bounded by the number of combinations a process ever asks
/// for and keeps the resolver signature identical for built-in and joint ids.
static JOINT_CALENDARS: std::sync::OnceLock<JointCalendarMap> = std::sync::OnceLock::new();

fn joint_calendars() -> &'static JointCalendarMap {
    JOINT_CALENDARS.get_or_init(|| std::sync::RwLock::new(crate::FxHashMap::default()))
}

enum StackJointKey {
    /// Input had an empty `+`-separated segment (malformed).
    EmptyMember,
    /// Input collapsed to one distinct lowercase member written in `buf[..len]`.
    Single(usize),
    /// Input normalized to `>= 2` sorted unique members joined by `+` in `buf[..len]`.
    Joint(usize),
    /// Exceeded stack capacity or non-ASCII; caller falls back to heap path.
    Overflow,
}

#[inline]
const fn is_ascii_trim_ws(b: u8) -> bool {
    b.is_ascii_whitespace() || b == b'\x0b'
}

fn canonicalize_joint_stack(id: &str, out_buf: &mut [u8; 128]) -> StackJointKey {
    let bytes = id.as_bytes();
    if bytes.len() > 128 || !id.is_ascii() {
        return StackJointKey::Overflow;
    }
    let mut lower_buf = [0u8; 128];
    let mut spans = [(0usize, 0usize); 8];
    let mut count = 0usize;
    let mut write_pos = 0usize;

    for raw in bytes.split(|&b| b == b'+') {
        let mut start = 0usize;
        let mut end = raw.len();
        while start < end && is_ascii_trim_ws(raw[start]) {
            start += 1;
        }
        while end > start && is_ascii_trim_ws(raw[end - 1]) {
            end -= 1;
        }
        let seg = &raw[start..end];
        if seg.is_empty() {
            return StackJointKey::EmptyMember;
        }
        if count >= spans.len() || write_pos + seg.len() > lower_buf.len() {
            return StackJointKey::Overflow;
        }
        let seg_start = write_pos;
        for &b in seg {
            lower_buf[write_pos] = b.to_ascii_lowercase();
            write_pos += 1;
        }
        spans[count] = (seg_start, seg.len());
        count += 1;
    }
    if count == 0 {
        return StackJointKey::EmptyMember;
    }

    spans[..count].sort_unstable_by(|&(a_off, a_len), &(b_off, b_len)| {
        lower_buf[a_off..a_off + a_len].cmp(&lower_buf[b_off..b_off + b_len])
    });

    // Deduplicate sorted spans in place.
    let mut unique = 1usize;
    for i in 1..count {
        let (p_off, p_len) = spans[unique - 1];
        let (c_off, c_len) = spans[i];
        if lower_buf[p_off..p_off + p_len] != lower_buf[c_off..c_off + c_len] {
            spans[unique] = spans[i];
            unique += 1;
        }
    }

    if unique == 1 {
        let (off, len) = spans[0];
        out_buf[..len].copy_from_slice(&lower_buf[off..off + len]);
        return StackJointKey::Single(len);
    }

    let mut key_len = 0usize;
    for (idx, &(off, len)) in spans[..unique].iter().enumerate() {
        if idx > 0 {
            if key_len >= out_buf.len() {
                return StackJointKey::Overflow;
            }
            out_buf[key_len] = b'+';
            key_len += 1;
        }
        if key_len + len > out_buf.len() {
            return StackJointKey::Overflow;
        }
        out_buf[key_len..key_len + len].copy_from_slice(&lower_buf[off..off + len]);
        key_len += len;
    }
    StackJointKey::Joint(key_len)
}

/// Resolve a `+`-joined identifier such as `"nyse+gblo"` to a union calendar.
///
/// Members are trimmed, lower-cased, sorted and de-duplicated, so
/// `"GBLO + nyse"` and `"nyse+gblo"` share one interned composite; a single
/// distinct member resolves to that built-in calendar directly.
fn joint_calendar(id: &str) -> crate::Result<&'static dyn HolidayCalendar> {
    // Fast read-lock path (zero heap allocation on warm canonical or unnormalized hits).
    {
        let guard = joint_calendars()
            .read()
            .map_err(|_| crate::Error::Internal("joint calendar cache lock poisoned".into()))?;
        if let Some(&existing) = guard.get(id) {
            return Ok(existing);
        }
        let mut key_buf = [0u8; 128];
        match canonicalize_joint_stack(id, &mut key_buf) {
            StackJointKey::EmptyMember => {
                return Err(crate::Error::Validation(format!(
                    "malformed joint calendar id {id:?}: every '+'-separated member must be a calendar id"
                )));
            }
            StackJointKey::Single(len) => {
                drop(guard);
                if let Ok(single) = core::str::from_utf8(&key_buf[..len]) {
                    return super::calendars_generated::registry::calendar_by_id(single)
                        .ok_or_else(|| {
                            crate::Error::calendar_not_found_with_suggestions(
                                single,
                                available_calendars(),
                            )
                        });
                }
            }
            StackJointKey::Joint(len) => {
                if let Ok(key) = core::str::from_utf8(&key_buf[..len])
                    && let Some(&existing) = guard.get(key)
                {
                    return Ok(existing);
                }
            }
            StackJointKey::Overflow => {}
        }
    }

    // Cold miss or slow path (> 8 segments, > 128 bytes, or non-ASCII).
    // `+a`, `a+`, `a++b` and `a+ +b` name an empty member: reject rather than
    // silently drop it (CORE-CONVENTIONS-006 item 9).
    if id.split('+').any(|member| member.trim().is_empty()) {
        return Err(crate::Error::Validation(format!(
            "malformed joint calendar id {id:?}: every '+'-separated member must be a calendar id"
        )));
    }
    let parts = joint_members(id);
    if parts.is_empty() {
        return Err(crate::Error::calendar_not_found_with_suggestions(
            id,
            available_calendars(),
        ));
    }
    let mut builtin_members: Vec<&'static super::types::Calendar> = Vec::with_capacity(parts.len());
    let mut trait_members: Vec<&'static dyn HolidayCalendar> = Vec::with_capacity(parts.len());
    let mut all_builtin = true;
    for part in &parts {
        if let Some(cal) = builtin_calendar(part) {
            builtin_members.push(cal);
            trait_members.push(cal);
        } else if let Some(cal) = super::calendars_generated::registry::calendar_by_id(part) {
            all_builtin = false;
            trait_members.push(cal);
        } else {
            return Err(crate::Error::calendar_not_found_with_suggestions(
                part,
                available_calendars(),
            ));
        }
    }
    if let [single] = trait_members.as_slice() {
        return Ok(*single);
    }
    let key = parts.join("+");
    let composite = if all_builtin {
        super::composite::CompositeCalendar::try_new_builtin(&builtin_members)?
    } else {
        super::composite::CompositeCalendar::try_new(&trait_members)?
    };
    let mut interned = joint_calendars()
        .write()
        .map_err(|_| crate::Error::Internal("joint calendar cache lock poisoned".into()))?;
    if let Some(&existing) = interned.get(&key) {
        return Ok(existing);
    }
    let composite: &'static super::composite::CompositeCalendar<'static> =
        Box::leak(Box::new(composite));
    interned.insert(key, composite);
    Ok(composite)
}

/// Identifier of the holiday-free [`WEEKENDS_ONLY`](crate::dates::WEEKENDS_ONLY) calendar.
///
/// Use it wherever a calendar id is required but only Saturday/Sunday
/// adjustment applies; [`calendar_by_id_strict`]
/// resolves it to [`WEEKENDS_ONLY`](crate::dates::WEEKENDS_ONLY).
pub const WEEKENDS_ONLY_ID: &str = "weekends_only";

#[cfg(test)]
mod serde_tests {
    use super::*;
    use crate::dates::{DateExt, create_date};
    use time::Month;
    use time::macros::date;

    struct Jan29Holiday;
    struct Jan30And31Holidays;

    impl HolidayCalendar for Jan29Holiday {
        fn is_holiday(&self, date: Date) -> crate::Result<bool> {
            Ok(date.year() == 2025 && date.month() == Month::January && date.day() == 29)
        }

        fn is_business_day(&self, date: Date) -> crate::Result<bool> {
            Ok(!date.is_weekend() && !self.is_holiday(date).expect("calendar lookup"))
        }
    }

    impl HolidayCalendar for Jan30And31Holidays {
        fn is_holiday(&self, date: Date) -> crate::Result<bool> {
            Ok(date.year() == 2025
                && date.month() == Month::January
                && matches!(date.day(), 30 | 31))
        }

        fn is_business_day(&self, date: Date) -> crate::Result<bool> {
            Ok(!date.is_weekend() && !self.is_holiday(date).expect("calendar lookup"))
        }
    }

    static JAN_29_HOLIDAY: Jan29Holiday = Jan29Holiday;
    static JAN_30_AND_31_HOLIDAYS: Jan30And31Holidays = Jan30And31Holidays;

    #[test]
    fn test_business_day_convention_serde_roundtrip() {
        use serde_json;

        // Test all BusinessDayConvention variants
        let conventions = vec![
            BusinessDayConvention::Unadjusted,
            BusinessDayConvention::Following,
            BusinessDayConvention::ModifiedFollowing,
            BusinessDayConvention::Preceding,
            BusinessDayConvention::ModifiedPreceding,
            BusinessDayConvention::Nearest,
        ];

        for conv in conventions {
            let json =
                serde_json::to_string(&conv).expect("JSON serialization should succeed in test");
            let deserialized: BusinessDayConvention =
                serde_json::from_str(&json).expect("JSON deserialization should succeed in test");
            assert_eq!(conv, deserialized);
        }
    }

    #[test]
    fn test_business_day_convention_snake_case() {
        use serde_json;

        // Test that the snake_case renaming works
        let conv = BusinessDayConvention::ModifiedFollowing;
        let json = serde_json::to_string(&conv).expect("JSON serialization should succeed in test");
        assert_eq!(json, "\"modified_following\"");

        let conv = BusinessDayConvention::ModifiedPreceding;
        let json = serde_json::to_string(&conv).expect("JSON serialization should succeed in test");
        assert_eq!(json, "\"modified_preceding\"");
    }

    #[test]
    fn joint_id_resolves_to_union_calendar_and_is_interned() {
        // 2025-07-04 (US Independence Day): NYSE holiday, GBLO business day.
        let july4 = date!(2025 - 07 - 04);
        let joint = calendar_by_id_strict("nyse+gblo").expect("joint");
        assert!(!joint.is_business_day(july4).expect("calendar lookup"));
        assert!(
            calendar_by_id_strict("gblo")
                .expect("gblo")
                .is_business_day(july4)
                .expect("calendar lookup")
        );
        // 2025-08-25 (UK Summer bank holiday): GBLO holiday, NYSE open.
        assert!(
            !joint
                .is_business_day(date!(2025 - 08 - 25))
                .expect("calendar lookup")
        );

        let same = calendar_by_id_strict("GBLO + nyse").expect("normalized");
        assert!(std::ptr::eq(
            joint as *const dyn HolidayCalendar as *const u8,
            same as *const dyn HolidayCalendar as *const u8
        ));
        assert!(calendar_by_id_strict("nyse+bogus").is_err());
        assert!(calendar_by_id_strict("+").is_err());
    }

    #[test]
    fn canonical_id_is_registry_id_for_builtin_calendars() {
        assert_eq!(canonical_calendar_id("NYSE").expect("nyse"), "nyse");
    }

    #[test]
    fn canonical_id_normalizes_union_members() {
        assert_eq!(
            canonical_calendar_id(" nyse + GBLO+nyse").expect("union"),
            "gblo+nyse"
        );
        // A union of one distinct member is that built-in calendar.
        assert_eq!(canonical_calendar_id("nyse+NYSE").expect("single"), "nyse");
    }

    #[test]
    fn canonical_id_rejects_unknown_members() {
        assert!(canonical_calendar_id("nyse+nope").is_err());
        assert!(canonical_calendar_id("+").is_err());
    }

    #[test]
    fn all_builtin_calendars_resolve_to_concrete_calendar() {
        for &id in available_calendars() {
            let cal = builtin_calendar(id);
            assert!(cal.is_some(), "missing builtin_calendar mapping for {id}");
            assert_eq!(cal.map(|c| c.id), Some(id));
        }
    }

    #[test]
    fn joint_calendar_stack_fast_path_matches_slow_path() {
        let a = calendar_by_id_strict("nyse+gblo").expect("nyse+gblo");
        let b = calendar_by_id_strict("gblo+nyse").expect("gblo+nyse");
        let c = calendar_by_id_strict("  GBLO + NYSE + gblo ").expect("whitespace + dup");
        assert!(std::ptr::eq(
            a as *const dyn HolidayCalendar as *const u8,
            b as *const dyn HolidayCalendar as *const u8,
        ));
        assert!(std::ptr::eq(
            a as *const dyn HolidayCalendar as *const u8,
            c as *const dyn HolidayCalendar as *const u8,
        ));

        let triple_a = calendar_by_id_strict("usny+target2+jpto").expect("triple");
        let triple_b = calendar_by_id_strict("jpto+target2+usny").expect("triple canonical");
        assert!(std::ptr::eq(
            triple_a as *const dyn HolidayCalendar as *const u8,
            triple_b as *const dyn HolidayCalendar as *const u8,
        ));

        // Single deduplicated member returns exact built-in static.
        let single = calendar_by_id_strict("nyse+NYSE").expect("single");
        let direct = calendar_by_id_strict("nyse").expect("direct");
        assert!(std::ptr::eq(
            single as *const dyn HolidayCalendar as *const u8,
            direct as *const dyn HolidayCalendar as *const u8,
        ));

        // Malformed empty member & unknown member rejections.
        for bad in ["+nyse", "nyse+", "nyse++gblo", "nyse+ +gblo", "nyse+bogus"] {
            assert!(calendar_by_id_strict(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn test_calendar_by_id_strict_unknown_id() {
        let result = calendar_by_id_strict("unknown_calendar_id");
        assert!(result.is_err(), "Unknown calendar ID should error");
        let err = result.err().expect("unknown calendar must error");
        assert!(
            matches!(err, Error::Input(ref e) if matches!(
                e,
                crate::InputError::CalendarNotFound { .. }
            )),
            "Should be CalendarNotFound error, got: {:?}",
            err
        );
    }

    #[test]
    fn test_calendar_by_id_strict_weekends_only_explicit() {
        let result = calendar_by_id_strict("weekends_only");
        assert!(result.is_ok(), "Explicit weekends_only should succeed");
        let cal = result.unwrap();
        let saturday = create_date(2024, Month::January, 13).unwrap();
        let sunday = create_date(2024, Month::January, 14).unwrap();
        let monday = create_date(2024, Month::January, 15).unwrap();
        assert!(!cal.is_business_day(saturday).expect("calendar lookup"));
        assert!(!cal.is_business_day(sunday).expect("calendar lookup"));
        assert!(cal.is_business_day(monday).expect("calendar lookup"));
    }

    #[test]
    fn modified_following_is_evaluated_on_the_union_calendar() {
        let members: [&dyn HolidayCalendar; 2] = [&JAN_29_HOLIDAY, &JAN_30_AND_31_HOLIDAYS];
        let joint = crate::dates::calendar::composite::CompositeCalendar::try_new(&members)
            .expect("non-empty composite");

        let date = create_date(2025, Month::January, 29).unwrap();
        let adjusted = adjust(date, BusinessDayConvention::ModifiedFollowing, &joint)
            .expect("Union calendar adjustment should succeed");

        let expected = create_date(2025, Month::January, 28).unwrap();
        assert_eq!(
            adjusted, expected,
            "ModifiedFollowing must be evaluated on the joint calendar, not sequentially"
        );
    }
}

#[cfg(test)]
mod joint_calendar_tests {
    use super::*;
    use crate::dates::{DateExt, create_date};
    use time::Month;

    #[test]
    fn test_joint_business_days_no_holidays() {
        // Test with weekends-only calendars (no holidays)
        let start = create_date(2024, Month::January, 15).unwrap(); // Monday
        let result = calendar_by_id_strict("weekends_only+weekends_only")
            .and_then(|cal| start.add_business_days(2, cal))
            .expect("Should succeed with no holidays");

        // 2 business days from Monday (Jan 15) should be Wednesday (Jan 17)
        let expected = create_date(2024, Month::January, 17).unwrap();
        assert_eq!(result, expected, "Should add 2 business days");
    }

    #[test]
    fn test_joint_business_days_base_holiday() {
        // Test when base calendar has a holiday
        // Using NYSE (US markets closed on holidays) vs weekends-only
        let start = create_date(2024, Month::January, 12).unwrap(); // Friday before MLK day (Jan 15, 2024)

        let result = calendar_by_id_strict("nyse+weekends_only")
            .and_then(|cal| start.add_business_days(3, cal))
            .expect("Should succeed");

        // From Friday Jan 12:
        // - Skip Sat 13, Sun 14 (weekend)
        // - Skip Mon 15 (MLK day, NYSE closed)
        // - Count Tue 16 (business day 1)
        // - Count Wed 17 (business day 2)
        // - Count Thu 18 (business day 3)
        let expected = create_date(2024, Month::January, 18).unwrap();
        assert_eq!(result, expected, "Should skip MLK day on NYSE calendar");
    }

    #[test]
    fn test_joint_business_days_quote_holiday() {
        // Test when quote calendar has a holiday
        // Using weekends-only vs UK calendar
        let start = create_date(2024, Month::December, 23).unwrap(); // Monday before Christmas

        let result = calendar_by_id_strict("weekends_only+gblo")
            .and_then(|cal| start.add_business_days(3, cal))
            .expect("Should succeed");

        // From Monday Dec 23:
        // - Count Tue 24 (business day 1, both calendars open)
        // - Skip Wed 25 (Christmas, GBLO closed)
        // - Skip Thu 26 (Boxing Day, GBLO closed)
        // - Count Fri 27 (business day 2)
        // - Skip Sat 28, Sun 29 (weekend)
        // - Count Mon 30 (business day 3)
        let expected = create_date(2024, Month::December, 30).unwrap();
        assert_eq!(result, expected, "Should skip UK holidays");
    }

    #[test]
    fn test_joint_business_days_both_holidays() {
        // Test when both calendars have holidays (joint closure)
        // New Year's Day is typically closed on both NYSE and GBLO
        let start = create_date(2023, Month::December, 29).unwrap(); // Friday before New Year

        let result = calendar_by_id_strict("nyse+gblo")
            .and_then(|cal| start.add_business_days(2, cal))
            .expect("Should succeed");

        // From Friday Dec 29:
        // - Skip Sat 30, Sun 31 (weekend)
        // - Skip Mon Jan 1 (New Year's Day, both closed)
        // - Count Tue Jan 2 (business day 1, both open)
        // - Count Wed Jan 3 (business day 2, both open)
        let expected = create_date(2024, Month::January, 3).unwrap();
        assert_eq!(result, expected, "Should skip joint holidays");
    }

    #[test]
    fn test_joint_business_days_near_holiday() {
        // Test T+2 spot rolling near a holiday
        let trade_date = create_date(2024, Month::January, 12).unwrap(); // Friday before MLK day

        let spot_date = calendar_by_id_strict("nyse+weekends_only")
            .and_then(|cal| trade_date.add_business_days(2, cal))
            .expect("Should succeed");

        // From Friday Jan 12, T+2 joint business days:
        // - Skip Sat 13, Sun 14 (weekend)
        // - Skip Mon 15 (MLK day, NYSE closed)
        // - Count Tue 16 (business day 1)
        // - Count Wed 17 (business day 2)
        let expected = create_date(2024, Month::January, 17).unwrap();
        assert_eq!(spot_date, expected, "T+2 should skip MLK day");
    }

    #[test]
    fn test_joint_business_days_zero_days() {
        // Edge case: adding 0 days should return the start date
        let start = create_date(2024, Month::January, 15).unwrap();
        let result = calendar_by_id_strict("weekends_only+weekends_only")
            .and_then(|cal| start.add_business_days(0, cal))
            .expect("Should succeed");

        assert_eq!(result, start, "Adding 0 days should return start date");
    }

    #[test]
    fn test_joint_calendar_adjust_unknown_base() {
        // Test that adjusting on the joint calendar errors on unknown base calendar
        let date = create_date(2024, Month::January, 15).unwrap();
        let result = calendar_by_id_strict("unknown_base+weekends_only")
            .and_then(|cal| adjust(date, BusinessDayConvention::Following, cal));

        assert!(result.is_err(), "Unknown base calendar should error");
    }

    #[test]
    fn test_joint_calendar_adjust_unknown_quote() {
        // Test that adjusting on the joint calendar errors on unknown quote calendar
        let date = create_date(2024, Month::January, 15).unwrap();
        let result = calendar_by_id_strict("weekends_only+unknown_quote")
            .and_then(|cal| adjust(date, BusinessDayConvention::Following, cal));

        assert!(result.is_err(), "Unknown quote calendar should error");
    }

    #[test]
    fn test_joint_business_days_unknown_calendar() {
        let trade_date = create_date(2024, Month::January, 15).unwrap();
        let result = calendar_by_id_strict("unknown_cal+weekends_only")
            .and_then(|cal| trade_date.add_business_days(2, cal));

        assert!(result.is_err(), "Unknown calendar should error");
    }

    #[test]
    fn joint_calendar_ids_reject_empty_members() {
        for bad in ["+nyse", "nyse+", "nyse++gblo", "nyse+ +gblo", "+"] {
            assert!(super::calendar_by_id_strict(bad).is_err(), "{bad:?}");
        }
        assert!(super::calendar_by_id_strict("NYSE + gblo").is_ok());
        assert_eq!(
            super::canonical_calendar_id("GBLO + nyse").expect("joint id"),
            "gblo+nyse"
        );
    }

    #[test]
    fn joint_calendar_ids_trim_ascii_vertical_tab_like_str_trim() {
        for b in 0u8..128 {
            assert_eq!(
                super::is_ascii_trim_ws(b),
                (b as char).is_whitespace(),
                "ASCII byte 0x{b:02x}"
            );
        }

        let cal = super::calendar_by_id_strict("\x0bnyse+\x0bnyse")
            .expect("vertical-tab padded duplicate nyse resolves to nyse");
        assert_eq!(cal.metadata().expect("nyse metadata").id, "nyse");
        assert_eq!(
            super::canonical_calendar_id("\x0bnyse+\x0bnyse").expect("canonical nyse"),
            "nyse"
        );
        assert!(matches!(
            super::calendar_by_id_strict("\x0b+\x0b"),
            Err(crate::Error::Validation(_))
        ));
    }
}

#[cfg(test)]
mod weekends_only_id_tests {
    #[test]
    fn weekends_only_id_matches_the_generated_calendar() {
        assert_eq!(super::super::WEEKENDS_ONLY.id, super::WEEKENDS_ONLY_ID);
    }
}
