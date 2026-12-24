//! Period bucketing, [`PeriodAggregation`], cash totals and the calendar-year cash ladder.

use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

use indexmap::IndexMap;
use std::collections::BTreeMap;

/// Per-period, per-currency totals produced by [`aggregate_by_period`].
///
/// Wraps the ordered `period -> currency -> amount` map (insertion order
/// follows the supplied reporting periods; empty periods are omitted) and
/// dereferences to it, so map-style access keeps working. [`Self::rows`]
/// flattens the map into `(period, currency, amount)` rows for tabular
/// export. Serializes as the nested map with `PeriodId` labels as keys.
/// Construction and deserialization reject currency keys that differ from
/// their monetary values.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::aggregation::{aggregate_by_period, PeriodAggregation};
/// use finstack_quant_core::{currency::Currency, dates::{Date, Period, PeriodId}, money::Money};
/// use time::Month;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let flows = vec![(Date::from_calendar_date(2025, Month::March, 15).expect("date"), Money::from((100_i64, Currency::USD)))];
/// let periods = vec![Period {
///     id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
///     start: Date::from_calendar_date(2025, Month::January, 1).expect("date"),
///     end: Date::from_calendar_date(2025, Month::April, 1).expect("date"),
///     is_actual: true,
/// }];
/// let agg: PeriodAggregation = aggregate_by_period(&flows, &periods)?;
/// assert_eq!(agg.rows().len(), 1);
/// assert!(agg.contains_key(&PeriodId::quarter(2025, 1).expect("valid period fixture")));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct PeriodAggregation(pub(super) IndexMap<PeriodId, IndexMap<Currency, Money>>);

impl PeriodAggregation {
    /// Read one period's currency totals.
    ///
    /// # Arguments
    ///
    /// * `period` - Reporting period to read. Parse a text label with
    ///   [`str::parse`], which reports a malformed one.
    ///
    /// # Returns
    ///
    /// The period's totals by currency, or `None` when it received no flow.
    #[must_use]
    pub fn get_period(&self, period: PeriodId) -> Option<&IndexMap<Currency, Money>> {
        self.0.get(&period)
    }

    /// Read one period's total in one currency.
    ///
    /// # Arguments
    ///
    /// * `period` - Reporting period to read.
    /// * `currency` - Currency bucket to read inside that period.
    ///
    /// # Returns
    ///
    /// The total, or `None` when the period received no flow in `currency`.
    #[must_use]
    pub fn get_amount(&self, period: PeriodId, currency: Currency) -> Option<Money> {
        self.get_period(period)?.get(&currency).copied()
    }

    /// Flatten into `(period, currency, amount)` rows in map order.
    #[must_use]
    pub fn rows(&self) -> Vec<(PeriodId, Currency, Money)> {
        let total_rows: usize = self.0.values().map(IndexMap::len).sum();
        let mut out = Vec::with_capacity(total_rows);
        for (&period, per_currency) in &self.0 {
            for (&currency, &amount) in per_currency {
                out.push((period, currency, amount));
            }
        }
        out
    }

    /// Export period-currency totals as a columnar [`TableEnvelope`].
    ///
    /// Columns are `period` (`PeriodId` display string), `currency` (ISO code),
    /// and `amount` (major currency units in that currency; no FX conversion).
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let rows = self.rows();
        let mut period_col = Vec::with_capacity(rows.len());
        let mut currency_col = Vec::with_capacity(rows.len());
        let mut amount_col = Vec::with_capacity(rows.len());
        for (period, currency, amount) in rows {
            period_col.push(period.to_string());
            currency_col.push(currency.code().to_owned());
            amount_col.push(amount.amount());
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("period", TableColumnData::String(period_col)),
                TableColumn::new("currency", TableColumnData::String(currency_col)),
                TableColumn::new("amount", TableColumnData::Float64(amount_col)),
            ],
            Default::default(),
        )
    }
}

impl TryFrom<IndexMap<PeriodId, IndexMap<Currency, Money>>> for PeriodAggregation {
    type Error = finstack_quant_core::Error;

    /// Construct totals whose currency keys match their monetary values.
    ///
    /// # Arguments
    ///
    /// * `map` - Ordered reporting-period totals, with each amount in the
    ///   currency named by its enclosing key. No FX conversion is performed.
    ///
    /// # Errors
    ///
    /// Returns a currency mismatch when an amount differs from its currency key.
    fn try_from(map: IndexMap<PeriodId, IndexMap<Currency, Money>>) -> Result<Self, Self::Error> {
        for per_currency in map.values() {
            for (&currency, amount) in per_currency {
                if amount.currency() != currency {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: currency,
                        actual: amount.currency(),
                    });
                }
            }
        }
        Ok(Self(map))
    }
}

impl<'de> serde::Deserialize<'de> for PeriodAggregation {
    /// Deserialize totals, rejecting currency keys that disagree with their amounts.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Serialized reporting-period map using ISO currency
    ///   keys and currency-tagged monetary amounts.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let map: IndexMap<PeriodId, IndexMap<Currency, Money>> =
            serde::Deserialize::deserialize(deserializer)?;
        Self::try_from(map).map_err(serde::de::Error::custom)
    }
}

impl std::ops::Deref for PeriodAggregation {
    type Target = IndexMap<PeriodId, IndexMap<Currency, Money>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Total one period's flows by currency, in first-seen currency order.
fn aggregate_bucket(
    bucket: &[(Date, Money)],
) -> finstack_quant_core::Result<IndexMap<Currency, Money>> {
    let mut grouped: IndexMap<Currency, Vec<Money>> = IndexMap::new();
    for &(_, amount) in bucket {
        grouped.entry(amount.currency()).or_default().push(amount);
    }
    grouped
        .into_iter()
        .map(|(currency, amounts)| Ok((currency, Money::zero(currency).checked_sum(amounts)?)))
        .collect()
}

/// Validate the aggregation period contract: sorted by start, non-overlapping,
/// and free of duplicate `PeriodId`s.
///
/// The bucket cursor only moves forward. Overlaps would drop flows and
/// duplicate identifiers would overwrite earlier results.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if periods are not sorted by
/// start date, overlap (a period starts before the previous period ends), or
/// share a `PeriodId`.
fn validate_periods(periods: &[Period]) -> finstack_quant_core::Result<()> {
    for p in periods {
        if p.start >= p.end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "aggregation period '{}' must have start {} strictly before end {}",
                p.id, p.start, p.end
            )));
        }
    }
    if periods.len() <= 1 {
        return Ok(());
    }
    for w in periods.windows(2) {
        if w[1].start < w[0].start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "aggregation periods must be sorted by start date: period '{}' (start {}) follows period '{}' (start {})",
                w[1].id, w[1].start, w[0].id, w[0].start
            )));
        }
        if w[1].start < w[0].end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "aggregation periods must be non-overlapping (half-open [start, end)): period '{}' starts {} before period '{}' ends {}",
                w[1].id, w[1].start, w[0].id, w[0].end
            )));
        }
    }
    if periods.windows(2).all(|w| w[0].id < w[1].id) {
        return Ok(());
    }
    let mut seen: finstack_quant_core::FxHashSet<PeriodId> =
        finstack_quant_core::FxHashSet::with_capacity_and_hasher(periods.len(), Default::default());
    for p in periods {
        if !seen.insert(p.id) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "aggregation periods contain duplicate PeriodId '{}'",
                p.id
            )));
        }
    }
    Ok(())
}

/// Aggregate cashflows by period with currency preservation.
///
/// Sorted inputs are borrowed and scanned once. Unsorted flows are copied
/// and sorted by date before bucketing.
///
/// Flows are bucketed into half-open intervals `[period.start, period.end)`:
/// a flow dated exactly on `period.end` belongs to the next period. Periods
/// must be sorted by start date, non-overlapping, and have unique ids.
///
/// # Arguments
///
/// * `flows` - Dated cashflows to aggregate. Inputs do not need to be pre-sorted.
/// * `periods` - Sorted, disjoint reporting periods using half-open intervals
///   `[period.start, period.end)`.
///
/// # Returns
///
/// Map from `PeriodId` to currency-indexed nominal cashflow sums. Periods with
/// no cashflows are omitted from the result. Per-currency sums use exact
/// checked decimal addition without per-flow currency rounding.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if periods are unsorted,
/// overlapping, or contain duplicate `PeriodId`s, or a conversion/overflow
/// error if a currency sum exceeds the representable `Decimal` range.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::aggregation::aggregate_by_period;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{Date, Period, PeriodId};
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let flows = vec![(
///     Date::from_calendar_date(2025, Month::March, 15).expect("valid date"),
///     Money::from((100_i64, Currency::USD)),
/// )];
/// let periods = vec![Period {
///     id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
///     start: Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
///     end: Date::from_calendar_date(2025, Month::April, 1).expect("valid date"),
///     is_actual: true,
/// }];
///
/// let aggregated = aggregate_by_period(&flows, &periods)?;
/// assert!(aggregated.contains_key(&PeriodId::quarter(2025, 1).expect("valid period fixture")));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn aggregate_by_period(
    flows: &[(Date, Money)],
    periods: &[Period],
) -> finstack_quant_core::Result<PeriodAggregation> {
    validate_periods(periods)?;
    if flows.is_empty() || periods.is_empty() {
        return Ok(PeriodAggregation::default());
    }
    let sorted: std::borrow::Cow<'_, [(Date, Money)]> =
        if flows.windows(2).all(|w| w[0].0 <= w[1].0) {
            std::borrow::Cow::Borrowed(flows)
        } else {
            let mut rows = flows.to_vec();
            rows.sort_by_key(|(d, _)| *d);
            std::borrow::Cow::Owned(rows)
        };
    let mut out = IndexMap::with_capacity(periods.len().min(sorted.len()));
    let mut cursor = 0;
    for period in periods {
        while cursor < sorted.len() && sorted[cursor].0 < period.start {
            cursor += 1;
        }
        let start = cursor;
        while cursor < sorted.len() && sorted[cursor].0 < period.end {
            cursor += 1;
        }
        if start < cursor {
            out.insert(period.id, aggregate_bucket(&sorted[start..cursor])?);
        }
    }
    Ok(PeriodAggregation(out))
}

/// Total dated cash that must all be in one currency.
///
/// Amounts are added exactly and the total is rounded at most once, via
/// [`Money::checked_sum`]: a total that fits in Decimal's 28-29 digits is exact,
/// otherwise only digits below the currency's minor unit are rounded. No
/// ISO-4217 rounding is applied. Dates have no effect.
///
/// # Arguments
///
/// * `flows` - Dated cash amounts; every one must be in `currency`. Empty input
///   totals zero.
/// * `currency` - Currency of every flow and of the total. No FX conversion.
///
/// # Returns
///
/// The total in `currency`.
///
/// # Errors
///
/// Returns `CurrencyMismatch` if any flow is in another currency, or an
/// arithmetic overflow error if the total cannot keep every digit down to the
/// currency's minor unit.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::aggregation::cash_total;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let flows = vec![(
///     Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
///     Money::from((25_i64, Currency::USD)),
/// )];
///
/// let total = cash_total(&flows, Currency::USD)?;
/// assert_eq!(total, Money::from((25_i64, Currency::USD)));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn cash_total(
    flows: &[(Date, Money)],
    currency: Currency,
) -> finstack_quant_core::Result<Money> {
    Money::zero(currency).checked_sum(flows.iter().map(|&(_, amount)| amount))
}

/// One payment year's cash in one currency.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CalendarYearCash {
    /// Gregorian year of the payment dates.
    pub year: i32,
    /// Cash on principal rows: draws, repayments and exchanges.
    pub principal_cash: Money,
    /// Cash on every other kind: coupons, fees, recoveries and settlements.
    pub other_cash: Money,
}

/// Total cash rows by payment year and currency.
///
/// Rows come back by year, then by currency code. A year appears when it has a
/// cash row, even if its cash nets to zero.
///
/// # Arguments
///
/// * `flows` - Cash rows in any order and currency. Past and future payment
///   dates are both counted; select a window before the call.
///
/// # Returns
///
/// One [`CalendarYearCash`] for each year and currency with cash.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] for a row that is not a
/// cash settlement (PIK capitalization, defaulted-notional write-down), or an
/// arithmetic error when a total loses minor-unit digits.
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::aggregation::calendar_year_ladder;
/// use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let usd = |amount: i64| Money::from((amount, Currency::USD));
/// let row = |year, amount, kind| -> finstack_quant_core::Result<CashFlow> {
///     let date = Date::from_calendar_date(year, Month::March, 15).expect("valid");
///     let params = CashFlowParams::new(date, None, usd(amount), kind, 0.0, None);
///     let params = if kind.is_principal_like() {
///         params.with_principal(usd(amount).checked_neg(), date)
///     } else {
///         params
///     };
///     params.build()
/// };
/// let rows = calendar_year_ladder(&[
///     row(2027, 100, CFKind::Fixed)?,
///     row(2034, 1000, CFKind::Notional)?,
/// ])?;
/// assert_eq!((rows[0].year, rows[0].other_cash), (2027, usd(100)));
/// assert_eq!((rows[1].year, rows[1].principal_cash), (2034, usd(1000)));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn calendar_year_ladder<'a>(
    flows: impl IntoIterator<Item = &'a CashFlow>,
) -> finstack_quant_core::Result<Vec<CalendarYearCash>> {
    let mut groups: BTreeMap<(i32, Currency), (Vec<Money>, Vec<Money>)> = BTreeMap::new();
    for flow in flows {
        let kind = flow.get_kind();
        if !kind.is_cash_settlement() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "calendar_year_ladder takes cash rows, got {kind} on {}",
                flow.get_date()
            )));
        }
        let amount = flow.get_amount();
        let (principal, other) = groups
            .entry((flow.get_date().year(), amount.currency()))
            .or_default();
        if kind.is_principal_like() {
            principal.push(amount);
        } else {
            other.push(amount);
        }
    }
    groups
        .into_iter()
        .map(|((year, currency), (principal, other))| {
            Ok(CalendarYearCash {
                year,
                principal_cash: Money::zero(currency).checked_sum(principal)?,
                other_cash: Money::zero(currency).checked_sum(other)?,
            })
        })
        .collect()
}

/// Export ladder rows as a columnar [`TableEnvelope`].
///
/// Columns are `year` (`Int64`), `currency` (ISO code), `principal_cash` and
/// `other_cash` (`Float64`, major units of `currency`).
///
/// # Arguments
///
/// * `rows` - Rows from [`calendar_year_ladder`], exported in the given order.
///
/// # Errors
///
/// Returns a validation error if the table columns cannot be constructed.
pub fn calendar_year_ladder_table(
    rows: &[CalendarYearCash],
) -> finstack_quant_core::Result<TableEnvelope> {
    let cash = |amount: fn(&CalendarYearCash) -> Money| {
        TableColumnData::Float64(rows.iter().map(|row| amount(row).amount()).collect())
    };
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "year",
                TableColumnData::Int64(rows.iter().map(|row| i64::from(row.year)).collect()),
            ),
            TableColumn::new(
                "currency",
                TableColumnData::String(
                    rows.iter()
                        .map(|row| row.principal_cash.currency().code().to_owned())
                        .collect(),
                ),
            ),
            TableColumn::new("principal_cash", cash(|row| row.principal_cash)),
            TableColumn::new("other_cash", cash(|row| row.other_cash)),
        ],
        Default::default(),
    )
}
