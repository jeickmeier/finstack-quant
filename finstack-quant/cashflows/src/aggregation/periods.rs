//! Period bucketing and exact native-currency cash reports.

use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId, PeriodPlan};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Totals = IndexMap<PeriodId, IndexMap<Currency, Money>>;

/// Sparse native-currency totals with their complete reporting calendar.
///
/// Each contributed currency is present even when it nets to zero. Ordered
/// rows on the wire preserve chronology across canonical JSON key sorting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "AggregationWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct PeriodAggregation {
    plan: PeriodPlan,
    #[serde(serialize_with = "serialize_totals")]
    #[schemars(with = "Vec<PeriodTotal>")]
    totals: Totals,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AggregationWire {
    plan: PeriodPlan,
    totals: Vec<PeriodTotal>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PeriodTotal {
    period: PeriodId,
    currency: Currency,
    amount: Money,
}

fn serialize_totals<S: serde::Serializer>(
    totals: &Totals,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_seq(totals.iter().flat_map(|(&period, bucket)| {
        bucket.iter().map(move |(&currency, &amount)| PeriodTotal {
            period,
            currency,
            amount,
        })
    }))
}

fn validate_plan(plan: &PeriodPlan) -> Result<()> {
    if plan.len() > 100_000 {
        return Err(Error::Validation(
            "cash reporting supports at most 100000 periods".into(),
        ));
    }
    plan.validate_canonical()
}

fn require_period(plan: &PeriodPlan, period: PeriodId) -> Result<()> {
    // Structural ID ordering is chronological within a homogeneous plan.
    plan.binary_search_by_key(&period, Period::get_id)
        .map(|_| ())
        .map_err(|_| Error::Validation(format!("period '{period}' is outside the reporting plan")))
}

impl TryFrom<AggregationWire> for PeriodAggregation {
    type Error = Error;
    fn try_from(wire: AggregationWire) -> Result<Self> {
        validate_plan(&wire.plan)?;
        let mut totals = Totals::new();
        let mut previous = None;
        for PeriodTotal {
            period,
            currency,
            amount,
        } in wire.totals
        {
            require_period(&wire.plan, period)?;
            if previous.is_some_and(|last| last >= (period, currency)) {
                return Err(Error::Validation(
                    "period totals must be unique and ordered by plan and currency code".into(),
                ));
            }
            if amount.currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: amount.currency(),
                });
            }
            previous = Some((period, currency));
            totals.entry(period).or_default().insert(currency, amount);
        }
        Ok(Self {
            plan: wire.plan,
            totals,
        })
    }
}

impl PeriodAggregation {
    /// Complete reporting plan including empty periods and actual/forecast flags.
    pub fn get_plan(&self) -> &PeriodPlan {
        &self.plan
    }

    /// Read a period's contributions, returning None for an empty period.
    ///
    /// # Arguments
    ///
    /// * `period` - Identifier in the retained calendar. An ID outside the plan is an error.
    pub fn get_period(&self, period: PeriodId) -> Result<Option<&IndexMap<Currency, Money>>> {
        require_period(&self.plan, period)?;
        Ok(self.totals.get(&period))
    }

    /// Read an exact total, returning None for an absent in-plan contribution.
    ///
    /// # Arguments
    ///
    /// * `period` - Identifier in the retained calendar. An ID outside the plan is an error.
    /// * `currency` - Native currency to select without conversion.
    pub fn get_amount(&self, period: PeriodId, currency: Currency) -> Result<Option<Money>> {
        Ok(self
            .get_period(period)?
            .and_then(|bucket| bucket.get(&currency).copied()))
    }

    /// Contributing periods and native amounts, in plan and currency-code order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&PeriodId, &IndexMap<Currency, Money>)> {
        self.totals.iter()
    }

    /// Flatten into (period, currency, amount) rows in reporting order.
    #[must_use]
    pub fn rows(&self) -> Vec<(PeriodId, Currency, Money)> {
        self.iter()
            .flat_map(|(&period, bucket)| {
                bucket
                    .iter()
                    .map(move |(&currency, &amount)| (period, currency, amount))
            })
            .collect()
    }

    /// Export period labels, currency codes and exact major-unit decimal strings.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = self.rows();
        let mut period_col = Vec::with_capacity(rows.len());
        let mut currency_col = Vec::with_capacity(rows.len());
        let mut amount_col = Vec::with_capacity(rows.len());
        for (period, currency, amount) in rows {
            period_col.push(period.to_string());
            currency_col.push(currency.code().to_owned());
            amount_col.push(amount.amount_decimal().normalize().to_string());
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("period", TableColumnData::String(period_col)),
                TableColumn::new("currency", TableColumnData::String(currency_col)),
                TableColumn::new("amount", TableColumnData::String(amount_col)),
            ],
            Default::default(),
        )
    }
}

fn aggregate_bucket(bucket: &[(Date, Money)]) -> Result<IndexMap<Currency, Money>> {
    let mut grouped: BTreeMap<Currency, Vec<Money>> = BTreeMap::new();
    for &(_, amount) in bucket {
        grouped.entry(amount.currency()).or_default().push(amount);
    }
    grouped
        .into_iter()
        .map(|(currency, amounts)| Ok((currency, Money::zero(currency).checked_sum(amounts)?)))
        .collect()
}

/// Sum native Money in half-open reporting periods. Preserve zeros and omit
/// missing contributions without dropping any part of the supplied plan.
///
/// # Arguments
///
/// * `flows` - Dated Money in any order. Dates outside the plan are omitted.
/// * `periods` - Nonempty, contiguous, single-calendar plan of at most 100,000
///   periods. All actual and forecast periods participate.
///
/// # Errors
///
/// Returns an error for an invalid plan or a total outside the Money range or
/// unable to retain every minor unit.
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::aggregation::aggregate_by_period;
/// use finstack_quant_core::dates::build_periods;
/// let plan = build_periods("2025Q1..Q4", None)?;
/// let report = aggregate_by_period(&[], &plan)?;
/// assert_eq!(report.get_plan(), &plan);
/// assert!(report.rows().is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn aggregate_by_period(
    flows: &[(Date, Money)],
    periods: &PeriodPlan,
) -> Result<PeriodAggregation> {
    validate_plan(periods)?;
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
    for period in periods.get_periods() {
        while cursor < sorted.len() && sorted[cursor].0 < period.get_start() {
            cursor += 1;
        }
        let start = cursor;
        while cursor < sorted.len() && sorted[cursor].0 < period.get_end() {
            cursor += 1;
        }
        if start < cursor {
            out.insert(period.get_id(), aggregate_bucket(&sorted[start..cursor])?);
        }
    }
    Ok(PeriodAggregation {
        plan: periods.clone(),
        totals: out,
    })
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "YearWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct CalendarYearCash {
    /// Gregorian year of the payment dates.
    year: i32,
    /// Cash on principal rows: draws, repayments and exchanges.
    principal_cash: Money,
    /// Cash on every other kind: coupons, fees, recoveries and settlements.
    other_cash: Money,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YearWire {
    year: i32,
    principal_cash: Money,
    other_cash: Money,
}

impl TryFrom<YearWire> for CalendarYearCash {
    type Error = Error;
    fn try_from(row: YearWire) -> Result<Self> {
        if !(Date::MIN.year()..=Date::MAX.year()).contains(&row.year) {
            return Err(Error::Validation(
                "payment year is outside the supported date range".into(),
            ));
        }
        if row.principal_cash.currency() != row.other_cash.currency() {
            return Err(Error::CurrencyMismatch {
                expected: row.principal_cash.currency(),
                actual: row.other_cash.currency(),
            });
        }
        Ok(Self {
            year: row.year,
            principal_cash: row.principal_cash,
            other_cash: row.other_cash,
        })
    }
}

impl CalendarYearCash {
    /// Gregorian year of the supplied payment dates.
    pub fn get_year(&self) -> i32 {
        self.year
    }
    /// Signed cash on principal-capable settlements, including draws and premiums.
    pub fn get_principal_cash(&self) -> Money {
        self.principal_cash
    }
    /// Signed cash on all other settlements, including fees and recovery.
    pub fn get_other_cash(&self) -> Money {
        self.other_cash
    }
}

/// Exact nominal cash by unique payment year and native currency, in that order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "Vec<CalendarYearCash>")]
#[schemars(!try_from, transparent)]
pub struct CalendarYearLadder(Vec<CalendarYearCash>);

impl std::ops::Deref for CalendarYearLadder {
    type Target = [CalendarYearCash];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<Vec<CalendarYearCash>> for CalendarYearLadder {
    type Error = Error;
    fn try_from(rows: Vec<CalendarYearCash>) -> Result<Self> {
        let mut previous = None;
        for row in &rows {
            let key = (row.year, row.principal_cash.currency());
            if previous.is_some_and(|last| last >= key) {
                return Err(Error::Validation(
                    "cash rows must be uniquely ordered by year and currency".into(),
                ));
            }
            previous = Some(key);
        }
        Ok(Self(rows))
    }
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
/// assert_eq!((rows[0].get_year(), rows[0].get_other_cash()), (2027, usd(100)));
/// assert_eq!((rows[1].get_year(), rows[1].get_principal_cash()), (2034, usd(1000)));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn calendar_year_ladder<'a>(
    flows: impl IntoIterator<Item = &'a CashFlow>,
) -> Result<CalendarYearLadder> {
    let mut groups: BTreeMap<(i32, Currency), (Vec<Money>, Vec<Money>)> = BTreeMap::new();
    for flow in flows {
        flow.validate()?;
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
    let rows = groups
        .into_iter()
        .map(|((year, currency), (principal, other))| {
            Ok(CalendarYearCash {
                year,
                principal_cash: Money::zero(currency).checked_sum(principal)?,
                other_cash: Money::zero(currency).checked_sum(other)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    CalendarYearLadder::try_from(rows)
}

/// Export ladder rows as a columnar [`TableEnvelope`].
///
/// Columns are `year` (`Int64`), `currency` (ISO code), `principal_cash` and
/// `other_cash` (exact decimal strings in major units of `currency`).
///
/// # Arguments
///
/// * `rows` - Rows from [`calendar_year_ladder`], exported in the given order.
///
/// # Errors
///
/// Returns a validation error if the table columns cannot be constructed.
pub fn calendar_year_ladder_table(
    rows: &CalendarYearLadder,
) -> finstack_quant_core::Result<TableEnvelope> {
    let cash = |amount: fn(&CalendarYearCash) -> Money| {
        TableColumnData::String(
            rows.iter()
                .map(|row| amount(row).amount_decimal().normalize().to_string())
                .collect(),
        )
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
