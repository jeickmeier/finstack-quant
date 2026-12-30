//! Core schedule types ([`StubKind`], [`GridMode`], [`Schedule`]).

use super::generation::{check_final_count, require_strictly_increasing};
use crate::dates::Date;
#[cfg(doc)]
use crate::dates::ScheduleBuilder;

/// Stub period handling when start/end dates don't align with payment frequency.
///
/// Controls how schedules are generated when the start and end dates don't
/// divide evenly by the payment frequency, resulting in an irregular period
/// (stub) at the beginning or end of the schedule.
///
/// # Variants
///
/// - **`None`**: No stub allowed (default). Generates regular periods from
///   start to end and returns an error
///   ([`InputError::NonIntegerScheduleTenor`]) when the dates don't divide
///   evenly by the frequency. Use a stub variant for misaligned schedules.
///
/// [`InputError::NonIntegerScheduleTenor`]: crate::InputError::NonIntegerScheduleTenor
/// - **`ShortFront`**: Short stub period at the start. Schedule is built
///   backward from the end date, creating a short first period.
/// - **`ShortBack`**: Short stub period at the end. Schedule is built forward
///   from the start date, creating a short final period.
/// - **`LongFront`**: Long stub period at the start. Combines the first two
///   periods into a single longer period.
/// - **`LongBack`**: Long stub period at the end. Combines the last two periods
///   into a single longer period.
///
/// # Financial Context
///
/// Stub conventions are important for:
/// - Interest accrual calculations (short/long first coupons)
/// - Cash flow present value computations
/// - Matching market conventions for specific instruments
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{GridMode, Schedule, StubKind, Tenor};
/// use time::{Date, Month};
///
/// let start = Date::from_calendar_date(2025, Month::January, 10)?;
/// let end = Date::from_calendar_date(2025, Month::December, 15)?;
///
/// // Short stub at front
/// let sched = Schedule::builder(start, end)?
///     .frequency(Tenor::quarterly())
///     .stub_rule(StubKind::ShortFront)
///     .grid(GridMode::Natural)
///     .unadjusted()
///     .build()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # See Also
///
/// - [`ScheduleBuilder::stub_rule`] to configure stub behavior
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    Hash,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum StubKind {
    /// No stub allowed: start/end must align exactly with the frequency,
    /// otherwise schedule generation returns an error.
    #[default]
    None,
    /// Short stub period at the beginning of the schedule.
    ShortFront,
    /// Short stub period at the end of the schedule (final step truncated to maturity).
    ShortBack,
    /// Long stub period at the beginning of the schedule.
    LongFront,
    /// Long stub period at the end of the schedule (merges final two periods).
    LongBack,
}

impl std::fmt::Display for StubKind {
    /// Writes the serde label (`none`, `short_front`, ...).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

impl std::str::FromStr for StubKind {
    type Err = crate::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        crate::wire::serde_parse_ascii_lowercase_with_context("Unknown stub kind", s)
    }
}

/// Regular-grid selection for schedule generation (record
/// CORE-CONVENTIONS-008 #2, #5, #6).
///
/// Exactly one grid is chosen; there is no default. Every regular roll is
/// computed from the original anchor (`start` for no-stub and back-stub
/// policies, `end` for front-stub policies) and then snapped to the grid:
///
/// - **`Natural`**: the date the tenor arithmetic produces (month-end
///   clamping only for month/year tenors).
/// - **`EndOfMonth`**: the last calendar day of each target month. Requires a
///   month/year frequency and a calendar month-end regular anchor.
/// - **`QuarterlyImm`**: the third Wednesday of Mar/Jun/Sep/Dec. Requires a
///   whole number of quarters and an IMM-date regular anchor; the anchor's
///   month sets the phase of 6M, 9M, 1Y and longer frequencies.
///
/// Only the declared stub side of a schedule may be off the grid; with
/// [`StubKind::None`] both endpoints must be on it. These are unadjusted grid
/// dates, not exchange expiries or settlement dates.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::GridMode;
///
/// assert_eq!("end_of_month".parse::<GridMode>()?, GridMode::EndOfMonth);
/// assert_eq!(GridMode::QuarterlyImm.to_string(), "quarterly_imm");
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(
    Debug,
    Clone,
    Copy,
    Hash,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GridMode {
    /// Tenor-arithmetic dates with no snapping.
    Natural,
    /// Last calendar day of each month.
    EndOfMonth,
    /// Third Wednesday of March, June, September and December.
    QuarterlyImm,
}

impl std::fmt::Display for GridMode {
    /// Writes the serde label (`natural`, `end_of_month`, `quarterly_imm`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

impl std::str::FromStr for GridMode {
    type Err = crate::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        crate::wire::serde_parse_ascii_lowercase_with_context("Unknown schedule grid mode", s)
    }
}

/// Concrete schedule containing generated payment/coupon dates.
///
/// Represents the output of schedule generation: a sequence of dates
/// for cashflows, coupon payments, or other periodic events. A build either
/// returns a complete schedule or an error; there is no empty or warning
/// fallback (CORE-CONVENTIONS-008 #12).
///
/// # Invariants
///
/// Every `Schedule` (built, deserialized or constructed with
/// [`Schedule::new`]) satisfies record CORE-CONVENTIONS-008 #13:
///
/// - 2 to 100,000 strictly increasing raw grid dates (both endpoints once);
///   a grid that is not is an error, never repaired by dropping dates
/// - exactly one payment date per period (`dates.len() - 1`)
/// - either no fixing dates or exactly one per period
///
/// Payment and fixing collisions are kept, never deduplicated. Restoration
/// validates this shape only; it does not rebuild against a calendar or
/// prove consistency with a source specification.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{GridMode, Schedule, StubKind, Tenor};
/// use time::{Date, Month};
///
/// let start = Date::from_calendar_date(2025, Month::January, 15)?;
/// let end = Date::from_calendar_date(2025, Month::March, 15)?;
///
/// let schedule = Schedule::builder(start, end)?
///     .frequency(Tenor::monthly())
///     .stub_rule(StubKind::None)
///     .grid(GridMode::Natural)
///     .unadjusted()
///     .build()?;
///
/// assert_eq!(schedule.get_dates().len(), 3);
/// // Iterate over dates
/// for date in schedule.into_iter() {
///     println!("Payment date: {}", date);
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # See Also
///
/// - [`ScheduleBuilder`] for constructing schedules
#[derive(Clone, serde::Deserialize, schemars::JsonSchema)]
#[schemars(with = "ScheduleWire")]
#[serde(try_from = "ScheduleWire")]
pub struct Schedule {
    /// Unadjusted accrual grid (period start plus each period end).
    dates: Vec<Date>,
    /// Payment date for each accrual period (one per period end).
    // Stored as `None` when identical to `&dates[1..]` (unadjusted with zero payment lag).
    payment_dates: Option<Vec<Date>>,
    /// Fixing date for each accrual period, or empty when no fixing lag is
    /// configured.
    fixing_dates: Vec<Date>,
}

impl std::fmt::Debug for Schedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Schedule")
            .field("dates", &self.get_dates())
            .field("payment_dates", &self.get_payment_dates())
            .field("fixing_dates", &self.get_fixing_dates())
            .finish()
    }
}

impl PartialEq for Schedule {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.dates == other.dates
            && self.get_payment_dates() == other.get_payment_dates()
            && self.fixing_dates == other.fixing_dates
    }
}

impl Eq for Schedule {}

impl serde::Serialize for Schedule {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Schedule", 3)?;
        state.serialize_field("dates", self.get_dates())?;
        state.serialize_field("payment_dates", self.get_payment_dates())?;
        state.serialize_field("fixing_dates", self.get_fixing_dates())?;
        state.end()
    }
}

/// Wire form of [`Schedule`]: all three arrays are required (an omitted
/// fixing series is an empty array), and the shape is validated on
/// conversion.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ScheduleWire {
    /// Unadjusted accrual grid (period start plus each period end).
    #[schemars(with = "Vec<crate::wire::DateWire>")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_dates")]
    dates: Vec<Date>,
    /// Payment date for each accrual period (one per period end).
    #[schemars(with = "Vec<crate::wire::DateWire>")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_dates")]
    payment_dates: Vec<Date>,
    /// Fixing date for each accrual period, or empty when no fixing lag is
    /// configured.
    #[schemars(with = "Vec<crate::wire::DateWire>")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_dates")]
    fixing_dates: Vec<Date>,
}

impl TryFrom<ScheduleWire> for Schedule {
    type Error = crate::Error;

    fn try_from(wire: ScheduleWire) -> Result<Self, Self::Error> {
        Self::new(wire.dates, wire.payment_dates, wire.fixing_dates)
    }
}

impl Schedule {
    /// Build a schedule from its three date series, validating its shape.
    ///
    /// Use this to restore a previously generated schedule; to generate one,
    /// use [`Schedule::builder`]. No calendar or specification is consulted.
    ///
    /// # Arguments
    ///
    /// * `dates` - Unadjusted accrual grid: 2 to 100,000 strictly increasing
    ///   dates, the first and last being the schedule's start and end.
    /// * `payment_dates` - One payment date per period, `dates.len() - 1` in
    ///   all, in period order; collisions are allowed.
    /// * `fixing_dates` - Either empty (no fixing series) or one fixing date
    ///   per period, in period order; collisions are allowed.
    ///
    /// # Errors
    ///
    /// Returns a validation error when any of those shape rules is violated.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::dates::Schedule;
    /// use time::macros::date;
    ///
    /// let grid = vec![date!(2025 - 01 - 15), date!(2025 - 07 - 15)];
    /// let schedule = Schedule::new(grid, vec![date!(2025 - 07 - 15)], vec![])?;
    /// assert_eq!(schedule.get_payment_dates().len(), 1);
    /// assert!(Schedule::new(vec![date!(2025 - 01 - 15)], vec![], vec![]).is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(
        dates: Vec<Date>,
        payment_dates: Vec<Date>,
        fixing_dates: Vec<Date>,
    ) -> crate::Result<Self> {
        if dates.len() < 2 {
            return Err(crate::Error::Validation(format!(
                "a schedule needs at least two grid dates, got {}",
                dates.len()
            )));
        }
        let stored_payments = if payment_dates.as_slice() == &dates[1..] {
            None
        } else {
            Some(payment_dates)
        };
        Self::from_parts(dates, stored_payments, fixing_dates)
    }

    /// Validate and construct a schedule where `payment_dates = None` borrows `&dates[1..]`.
    pub(super) fn from_parts(
        dates: Vec<Date>,
        payment_dates: Option<Vec<Date>>,
        fixing_dates: Vec<Date>,
    ) -> crate::Result<Self> {
        if dates.len() < 2 {
            return Err(crate::Error::Validation(format!(
                "a schedule needs at least two grid dates, got {}",
                dates.len()
            )));
        }
        check_final_count(dates.len())?;
        require_strictly_increasing(&dates)?;
        let periods = dates.len() - 1;
        if let Some(ref payments) = payment_dates
            && payments.len() != periods
        {
            return Err(crate::Error::Validation(format!(
                "a schedule with {periods} periods needs {periods} payment dates, got {}",
                payments.len()
            )));
        }
        if !fixing_dates.is_empty() && fixing_dates.len() != periods {
            return Err(crate::Error::Validation(format!(
                "a schedule with {periods} periods needs no fixing dates or {periods}, got {}",
                fixing_dates.len()
            )));
        }
        Ok(Self {
            dates,
            payment_dates,
            fixing_dates,
        })
    }

    /// Unadjusted accrual grid (period start plus each period end).
    ///
    /// These dates are never business-day adjusted; payment adjustment and
    /// lags live on [`Self::get_payment_dates`] and fixing lags on
    /// [`Self::get_fixing_dates`].
    #[inline]
    pub fn get_dates(&self) -> &[Date] {
        &self.dates
    }

    /// Payment date for each accrual period, one per period end and in
    /// period order. Collisions are retained so the series stays 1:1 with
    /// period ends.
    #[inline]
    pub fn get_payment_dates(&self) -> &[Date] {
        match self.payment_dates.as_deref() {
            Some(payments) => payments,
            None => self.dates.get(1..).unwrap_or(&[]),
        }
    }

    /// Fixing date for each accrual period, or an empty slice when no fixing
    /// lag was configured.
    #[inline]
    pub fn get_fixing_dates(&self) -> &[Date] {
        &self.fixing_dates
    }

    /// Distinct payment dates in ascending order.
    ///
    /// Business-day adjustment can move several period ends onto one date,
    /// for example a daily grid adjusted `following` puts Saturday, Sunday
    /// and Monday on Monday; [`Self::get_payment_dates`] keeps one entry per
    /// period, this list keeps each date once. With an adjusted daily grid it
    /// is the calendar's business days after the start, the usual set of
    /// observation dates for an averaging or barrier contract.
    pub fn distinct_payment_dates(&self) -> Vec<Date> {
        let mut dates = self.get_payment_dates().to_vec();
        dates.sort_unstable();
        dates.dedup();
        dates
    }
}

impl IntoIterator for Schedule {
    type Item = Date;
    type IntoIter = std::vec::IntoIter<Date>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.dates.into_iter()
    }
}

#[cfg(test)]
mod schema_tests {
    use super::Schedule;
    use schemars::JsonSchema;
    use schemars::generate::{SchemaGenerator, SchemaSettings};

    #[test]
    fn schedule_schema_delegates_to_wire_for_serialize_and_deserialize() {
        assert_eq!(Schedule::schema_name(), "Schedule");

        let de_schema =
            serde_json::to_value(schemars::schema_for!(Schedule)).expect("deserialize schema json");
        let ser_draft2020 = serde_json::to_value(
            SchemaGenerator::new(SchemaSettings::draft2020_12().for_serialize())
                .into_root_schema_for::<Schedule>(),
        )
        .expect("serialize draft2020-12 schema json");
        let ser_draft07 = serde_json::to_value(
            SchemaGenerator::new(SchemaSettings::draft07().for_serialize())
                .into_root_schema_for::<Schedule>(),
        )
        .expect("serialize draft07 schema json");

        for schema in [&de_schema, &ser_draft2020, &ser_draft07] {
            assert_eq!(
                schema["properties"]["payment_dates"]["description"],
                "Payment date for each accrual period (one per period end)."
            );
            assert_eq!(schema["additionalProperties"], false);
            let required = schema["required"].as_array().expect("required array");
            assert!(required.iter().any(|k| k == "payment_dates"));
            let payment_rendered = schema["properties"]["payment_dates"].to_string();
            assert!(!payment_rendered.contains("None"));
            assert!(!payment_rendered.contains("Option"));
            assert!(!payment_rendered.contains("null"));
        }
        assert_eq!(de_schema["properties"], ser_draft2020["properties"]);
        assert_eq!(de_schema["required"], ser_draft2020["required"]);
    }
}
