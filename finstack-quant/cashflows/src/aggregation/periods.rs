//! Period bucketing, [`PeriodAggregation`], and calendar-year ladders.

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

use indexmap::IndexMap;
use rust_decimal::Decimal;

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
    /// Read one period's currency totals by its exact display label.
    ///
    /// # Arguments
    ///
    /// * `period` - Exact case-sensitive `PeriodId` display label, such as
    ///   `"2025Q1"`. Whitespace is not trimmed and aliases are not parsed.
    ///
    /// # Returns
    ///
    /// A borrowed currency map, including an empty map if one was supplied
    /// during construction, or `None` for an absent or malformed label.
    #[must_use]
    pub fn get_period(&self, period: &str) -> Option<&IndexMap<Currency, Money>> {
        use core::fmt::Write as _;

        if self.0.is_empty() || period.is_empty() || period.len() > 32 {
            return None;
        }
        let id = period.parse::<PeriodId>().ok()?;
        let bucket = self.0.get(&id)?;
        let mut buf = StackBuf::<32>::new();
        if write!(buf, "{id}").is_err() || buf.as_bytes() != period.as_bytes() {
            return None;
        }
        Some(bucket)
    }

    /// Amount aggregated for one period code and currency.
    ///
    /// # Arguments
    ///
    /// * `period` - Period code exactly as the aggregation spells it (the
    ///   `Display` form of [`PeriodId`], for example `"2025Q1"`). An unknown
    ///   or malformed code is a miss, not an error.
    /// * `currency` - Currency bucket to read inside that period.
    ///
    /// # Returns
    ///
    /// The aggregated amount, or `None` when the period has no flows or no
    /// flows in `currency`.
    #[must_use]
    pub fn get_amount(&self, period: &str, currency: Currency) -> Option<Money> {
        self.get_period(period)
            .and_then(|per_currency| per_currency.get(&currency))
            .copied()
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
        let total_rows: usize = self.0.values().map(IndexMap::len).sum();
        let mut period_col = Vec::with_capacity(total_rows);
        let mut currency_col = Vec::with_capacity(total_rows);
        let mut amount_col = Vec::with_capacity(total_rows);
        for (period, per_currency) in &self.0 {
            let mut iter = per_currency.iter();
            if let Some((&last_currency, &last_amount)) = iter.next_back() {
                let label = period.to_string();
                for (&currency, &amount) in iter {
                    period_col.push(label.clone());
                    currency_col.push(currency.code().to_owned());
                    amount_col.push(amount.amount());
                }
                period_col.push(label);
                currency_col.push(last_currency.code().to_owned());
                amount_col.push(last_amount.amount());
            }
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

struct StackBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> core::fmt::Write for StackBuf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        let next_len = self.len.checked_add(bytes.len()).ok_or(core::fmt::Error)?;
        if next_len > N {
            return Err(core::fmt::Error);
        }
        self.buf[self.len..next_len].copy_from_slice(bytes);
        self.len = next_len;
        Ok(())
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

/// Visit each non-empty `[period.start, period.end)` slice of date-sorted items.
pub(super) fn for_each_period_bucket<T>(
    sorted: &[T],
    periods: &[Period],
    date_of: fn(&T) -> Date,
    mut on_bucket: impl FnMut(&Period, usize, &[T]) -> finstack_quant_core::Result<()>,
) -> finstack_quant_core::Result<()> {
    debug_assert!(
        sorted.windows(2).all(|w| date_of(&w[0]) <= date_of(&w[1])),
        "period bucketing requires flows to be sorted by date"
    );

    let mut flow_idx = 0;
    let n = sorted.len();

    for p in periods {
        while flow_idx < n && date_of(&sorted[flow_idx]) < p.start {
            flow_idx += 1;
        }
        let bucket_start = flow_idx;
        while flow_idx < n && date_of(&sorted[flow_idx]) < p.end {
            flow_idx += 1;
        }
        if flow_idx > bucket_start {
            on_bucket(p, bucket_start, &sorted[bucket_start..flow_idx])?;
        }
    }
    Ok(())
}

/// Largest representable `Decimal` coefficient (`2^96 - 1`).
const MAX_DECIMAL_COEFF: u128 = (1_u128 << 96) - 1;

/// Exact signed powers `10^0 ..= 10^28` (`10^28 < 2^94 < i128::MAX`).
const POW10_I128: [i128; 29] = {
    let mut table = [1_i128; 29];
    let mut i = 1;
    while i < 29 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// Exact lossless scaled `i128` addition; returns `None` only on `i128` overflow.
#[inline]
fn add_scaled_i128(acc_m: i128, acc_s: u32, rhs_m: i128, rhs_s: u32) -> Option<(i128, u32)> {
    if acc_s == rhs_s {
        return acc_m.checked_add(rhs_m).map(|m| (m, acc_s));
    }
    if rhs_s < acc_s {
        let factor = *POW10_I128.get((acc_s - rhs_s) as usize)?;
        let scaled = rhs_m.checked_mul(factor)?;
        acc_m.checked_add(scaled).map(|m| (m, acc_s))
    } else {
        let factor = *POW10_I128.get((rhs_s - acc_s) as usize)?;
        let scaled = acc_m.checked_mul(factor)?;
        scaled.checked_add(rhs_m).map(|m| (m, rhs_s))
    }
}

#[inline]
fn scaled_i128_to_money(mantissa: i128, scale: u32, currency: Currency) -> Option<Money> {
    (mantissa.unsigned_abs() <= MAX_DECIMAL_COEFF)
        .then(|| Money::from_decimal(Decimal::from_i128_with_scale(mantissa, scale), currency))
}

const STACK_CCY_SLOTS: usize = 4;

fn aggregate_bucket(
    bucket: &[(Date, Money)],
) -> finstack_quant_core::Result<IndexMap<Currency, Money>> {
    if let [(_, single)] = bucket {
        let mut totals = IndexMap::with_capacity(1);
        totals.insert(single.currency(), *single);
        return Ok(totals);
    }

    let mut slots = [(Currency::USD, 0_i128, 0_u32); STACK_CCY_SLOTS];
    let mut len = 0usize;
    for (idx, &(_, amount)) in bucket.iter().enumerate() {
        let ccy = amount.currency();
        let dec = amount.amount_decimal();
        let dec_m = dec.mantissa();
        let dec_s = dec.scale();
        if let Some(slot) = slots[..len].iter_mut().find(|(c, _, _)| *c == ccy) {
            let Some((next_m, next_s)) = add_scaled_i128(slot.1, slot.2, dec_m, dec_s) else {
                return aggregate_bucket_exact_fallback(bucket);
            };
            slot.1 = next_m;
            slot.2 = next_s;
        } else if len < STACK_CCY_SLOTS {
            slots[len] = (ccy, dec_m, dec_s);
            len += 1;
        } else {
            return aggregate_bucket_many_currencies(&slots, &bucket[idx..], bucket);
        }
    }

    let mut totals = IndexMap::with_capacity(len);
    for &(ccy, mantissa, scale) in &slots[..len] {
        let Some(money) = scaled_i128_to_money(mantissa, scale, ccy) else {
            return aggregate_bucket_exact_fallback(bucket);
        };
        totals.insert(ccy, money);
    }
    Ok(totals)
}

#[cold]
fn aggregate_bucket_many_currencies(
    prefix: &[(Currency, i128, u32); STACK_CCY_SLOTS],
    rest: &[(Date, Money)],
    full_bucket: &[(Date, Money)],
) -> finstack_quant_core::Result<IndexMap<Currency, Money>> {
    let mut accum: IndexMap<Currency, (i128, u32)> = IndexMap::with_capacity(STACK_CCY_SLOTS + 2);
    for &(ccy, mantissa, scale) in prefix {
        accum.insert(ccy, (mantissa, scale));
    }
    for &(_, amount) in rest {
        let ccy = amount.currency();
        let dec = amount.amount_decimal();
        let dec_m = dec.mantissa();
        let dec_s = dec.scale();
        if let Some(existing) = accum.get_mut(&ccy) {
            let Some((next_m, next_s)) = add_scaled_i128(existing.0, existing.1, dec_m, dec_s)
            else {
                return aggregate_bucket_exact_fallback(full_bucket);
            };
            *existing = (next_m, next_s);
        } else {
            accum.insert(ccy, (dec_m, dec_s));
        }
    }
    let mut totals = IndexMap::with_capacity(accum.len());
    for (ccy, (mantissa, scale)) in accum {
        let Some(money) = scaled_i128_to_money(mantissa, scale, ccy) else {
            return aggregate_bucket_exact_fallback(full_bucket);
        };
        totals.insert(ccy, money);
    }
    Ok(totals)
}

#[cold]
#[inline(never)]
fn aggregate_bucket_exact_fallback(
    bucket: &[(Date, Money)],
) -> finstack_quant_core::Result<IndexMap<Currency, Money>> {
    let mut grouped: IndexMap<Currency, Vec<Money>> = IndexMap::new();
    for &(_, amount) in bucket {
        grouped.entry(amount.currency()).or_default().push(amount);
    }
    grouped
        .into_iter()
        .map(|(currency, amounts)| {
            Ok((currency, Money::zero(currency).checked_sum_exact(amounts)?))
        })
        .collect()
}

/// Accumulate nominal [`Money`] values across non-overlapping reporting periods
/// using exact checked `Decimal` addition per currency.
pub(super) fn sum_by_period_money(
    sorted: &[(Date, Money)],
    periods: &[Period],
) -> finstack_quant_core::Result<PeriodAggregation> {
    let mut out: IndexMap<PeriodId, IndexMap<Currency, Money>> =
        IndexMap::with_capacity(periods.len().min(sorted.len()));
    for_each_period_bucket(
        sorted,
        periods,
        |row| row.0,
        |p, _, bucket| {
            out.insert(p.id, aggregate_bucket(bucket)?);
            Ok(())
        },
    )?;
    Ok(PeriodAggregation(out))
}

/// Validate the aggregation period contract: sorted by start, non-overlapping,
/// and free of duplicate `PeriodId`s.
///
/// The flow-bucketing cursor in [`for_each_period_bucket`] never rewinds, so unsorted
/// or overlapping periods would silently drop flows; duplicate ids would
/// silently overwrite earlier results. Both are rejected loudly instead.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if periods are not sorted by
/// start date, overlap (a period starts before the previous period ends), or
/// share a `PeriodId`.
pub(super) fn validate_periods(periods: &[Period]) -> finstack_quant_core::Result<()> {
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
/// Public wrapper that sorts flows before aggregation. For pre-sorted inputs,
/// this performs O(n log n) sort + O(n+m) aggregation.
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
/// checked `Decimal` addition via [`Money::checked_add`] (no per-flow ISO-4217
/// rounding).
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
    sum_by_period_money(&sorted, periods)
}

/// Currency-checked single-currency aggregation with explicit target currency.
///
/// - Empty input returns `Ok(0 target)`.
/// - All flows must match `target` currency; otherwise returns `Error::CurrencyMismatch`.
/// - Sums [`Money`] values with exact checked `Decimal` addition via
///   [`Money::checked_sum_exact`]; no per-flow ISO-4217 rounding is applied during
///   accumulation.
///
/// # Arguments
///
/// * `flows` - Dated cashflows to aggregate.
/// * `target` - Required currency for every flow and for the returned total.
///
/// # Returns
///
/// Single `Money` total in `target` currency.
///
/// # Errors
///
/// Returns `CurrencyMismatch` if any flow currency differs from `target`, or an
/// arithmetic overflow error if the exact final `Decimal` total exceeds the
/// representable range.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::aggregation::aggregate_cashflows_checked;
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
/// let total =
///     aggregate_cashflows_checked(&flows, Currency::USD).expect("aggregation succeeds");
/// assert_eq!(total.currency(), Currency::USD);
/// ```
pub fn aggregate_cashflows_checked(
    flows: &[(Date, Money)],
    target: Currency,
) -> finstack_quant_core::Result<Money> {
    let Some(&(_, first)) = flows.first() else {
        return Ok(Money::zero(target));
    };
    if first.currency() != target {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: target,
            actual: first.currency(),
        });
    }
    if flows.len() == 1 {
        return Ok(first);
    }
    let first_dec = first.amount_decimal();
    let mut acc_m = first_dec.mantissa();
    let mut acc_s = first_dec.scale();
    for &(_, amount) in &flows[1..] {
        if amount.currency() != target {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: target,
                actual: amount.currency(),
            });
        }
        let dec = amount.amount_decimal();
        let dec_s = dec.scale();
        if dec_s == acc_s {
            let Some(next_m) = acc_m.checked_add(dec.mantissa()) else {
                return Money::zero(target).checked_sum_exact(flows.iter().map(|(_, m)| *m));
            };
            acc_m = next_m;
        } else {
            let Some((next_m, next_s)) = add_scaled_i128(acc_m, acc_s, dec.mantissa(), dec_s)
            else {
                return Money::zero(target).checked_sum_exact(flows.iter().map(|(_, m)| *m));
            };
            acc_m = next_m;
            acc_s = next_s;
        }
    }
    if let Some(money) = scaled_i128_to_money(acc_m, acc_s, target) {
        return Ok(money);
    }
    Money::zero(target).checked_sum_exact(flows.iter().map(|(_, m)| *m))
}

/// Calendar-year non-principal / principal / PV totals for one reporting year.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarYearLadderRow {
    /// Calendar year of the grouped cashflows (Gregorian, as on `Date::year`).
    pub year: i32,
    /// Sum of amounts that are not [`CFKind::is_principal_like`] in that year,
    /// in the flow's native units (interest, fees, recovery, and unknown-kind
    /// flows are not mixed in: unknown labels are rejected).
    pub non_principal: f64,
    /// Sum of [`CFKind::is_principal_like`] amounts in that year.
    pub principal: f64,
    /// Sum of present values in that year, in the same units as `non_principal`.
    pub pv: f64,
}

/// Group dated cashflows into a calendar-year non-principal / principal / PV ladder.
///
/// Kind labels use canonical `CFKind` names after trimming whitespace and
/// ignoring ASCII case. Unknown labels are rejected rather than silently treated as interest. The `non_principal` column is every
/// classified kind that is not [`CFKind::is_principal_like`] (interest, fees,
/// recovery, accrued-on-default, …).
///
/// The ladder is a cash ladder: rows whose kind is not
/// [`CFKind::is_cash_settlement`] (PIK capitalization, defaulted-notional
/// write-down) are validated but contribute to no column, so a year holding
/// only such rows has no ladder row (record CORE-CONVENTIONS-015 #1).
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when the four slices
/// have different lengths, a kind label is unknown, or an amount or PV is
/// non-finite.
///
/// # Arguments
///
/// * `dates` - Payment dates; the Gregorian year of each date is the bucket.
/// * `kind_labels` - Canonical cashflow kind labels such as `"fixed"`, `"notional"`,
///   or `"pre_payment"`. Surrounding whitespace and ASCII case are ignored; unknown labels error.
/// * `amounts` - Signed finite cashflow amounts, one per date, in native currency units.
/// * `pvs` - Finite present values, one per date, in the same units as `amounts`.
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::aggregation::calendar_year_ladder;
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// let dates = [
///     Date::from_calendar_date(2027, Month::March, 15).expect("valid"),
///     Date::from_calendar_date(2034, Month::March, 15).expect("valid"),
/// ];
/// let rows = calendar_year_ladder(&dates, &["fixed", "notional"], &[100.0, 1000.0], &[90.0, 700.0])
///     .expect("ladder");
/// assert_eq!(rows.first().map(|row| row.year), Some(2027));
/// assert!((rows.last().expect("row").principal - 1000.0).abs() < 1e-12);
/// ```
pub fn calendar_year_ladder(
    dates: &[Date],
    kind_labels: &[&str],
    amounts: &[f64],
    pvs: &[f64],
) -> finstack_quant_core::Result<Vec<CalendarYearLadderRow>> {
    if dates.len() != kind_labels.len() || dates.len() != amounts.len() || dates.len() != pvs.len()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "calendar_year_ladder requires equal lengths, got dates={}, kinds={}, amounts={}, pvs={}",
            dates.len(),
            kind_labels.len(),
            amounts.len(),
            pvs.len()
        )));
    }

    let mut cache: [Option<(&str, CFKind)>; 4] = [None; 4];
    let mut next_slot = 0usize;

    calendar_year_ladder_rows(dates.iter().zip(kind_labels).zip(amounts).zip(pvs).map(
        |(((&date, &kind_label), &amount), &pv)| {
            let kind = if let Some((_, cached)) = cache
                .iter()
                .flatten()
                .find(|(label, _)| *label == kind_label)
            {
                Ok(*cached)
            } else {
                let parsed = kind_label
                    .trim()
                    .parse::<CFKind>()
                    .map_err(|err| match err {
                        finstack_quant_core::Error::Validation(message) => {
                            finstack_quant_core::Error::Validation(format!(
                                "calendar_year_ladder {message}"
                            ))
                        }
                        other => other,
                    });
                if let Ok(resolved) = parsed {
                    cache[next_slot] = Some((kind_label, resolved));
                    next_slot = (next_slot + 1) & 3;
                }
                parsed
            };
            (date, kind, amount, pv)
        },
    ))
}

#[inline]
fn new_year_accumulators() -> [NeumaierAccumulator; 3] {
    [
        NeumaierAccumulator::new(),
        NeumaierAccumulator::new(),
        NeumaierAccumulator::new(),
    ]
}

#[inline]
fn add_to_year_slot(
    slot: &mut [NeumaierAccumulator; 3],
    is_principal: bool,
    amount: f64,
    pv: f64,
) -> finstack_quant_core::Result<()> {
    if is_principal {
        slot[1].add(amount)?;
    } else {
        slot[0].add(amount)?;
    }
    slot[2].add(pv)
}

enum YearBuckets {
    Sorted(Vec<(i32, [NeumaierAccumulator; 3])>),
    Map(std::collections::BTreeMap<i32, [NeumaierAccumulator; 3]>),
}

impl YearBuckets {
    fn new() -> Self {
        Self::Sorted(Vec::new())
    }

    fn add_row(
        &mut self,
        year: i32,
        is_principal: bool,
        amount: f64,
        pv: f64,
    ) -> finstack_quant_core::Result<()> {
        match self {
            Self::Sorted(entries) => {
                if let Some((last_year, slot)) = entries.last_mut()
                    && *last_year == year
                {
                    return add_to_year_slot(slot, is_principal, amount, pv);
                }
                if entries
                    .last()
                    .is_none_or(|(last_year, _)| year > *last_year)
                {
                    entries.push((year, new_year_accumulators()));
                    if let Some((_, slot)) = entries.last_mut() {
                        return add_to_year_slot(slot, is_principal, amount, pv);
                    }
                    return Ok(());
                }
                match entries.binary_search_by_key(&year, |&(y, _)| y) {
                    Ok(idx) => {
                        if let Some((_, slot)) = entries.get_mut(idx) {
                            return add_to_year_slot(slot, is_principal, amount, pv);
                        }
                        Ok(())
                    }
                    Err(idx) if entries.len() < 64 => {
                        entries.insert(idx, (year, new_year_accumulators()));
                        if let Some((_, slot)) = entries.get_mut(idx) {
                            return add_to_year_slot(slot, is_principal, amount, pv);
                        }
                        Ok(())
                    }
                    Err(_) => {
                        let mut map: std::collections::BTreeMap<i32, [NeumaierAccumulator; 3]> =
                            std::mem::take(entries).into_iter().collect();
                        let slot = map.entry(year).or_insert_with(new_year_accumulators);
                        add_to_year_slot(slot, is_principal, amount, pv)?;
                        *self = Self::Map(map);
                        Ok(())
                    }
                }
            }
            Self::Map(map) => {
                let slot = map.entry(year).or_insert_with(new_year_accumulators);
                add_to_year_slot(slot, is_principal, amount, pv)
            }
        }
    }

    fn into_rows(self) -> finstack_quant_core::Result<Vec<CalendarYearLadderRow>> {
        let finalize = |(year, [non_principal, principal, pv]): (i32, [NeumaierAccumulator; 3])| {
            Ok(CalendarYearLadderRow {
                year,
                non_principal: non_principal.get_total()?,
                principal: principal.get_total()?,
                pv: pv.get_total()?,
            })
        };
        match self {
            Self::Sorted(entries) => entries.into_iter().map(finalize).collect(),
            Self::Map(map) => map.into_iter().map(finalize).collect(),
        }
    }
}

/// Accumulate typed rows in input order, preserving compensated summation.
pub(crate) fn calendar_year_ladder_rows(
    rows: impl IntoIterator<Item = (Date, finstack_quant_core::Result<CFKind>, f64, f64)>,
) -> finstack_quant_core::Result<Vec<CalendarYearLadderRow>> {
    let mut by_year = YearBuckets::new();
    for (date, kind, amount, pv) in rows {
        if !amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "calendar_year_ladder amount must be finite, got {amount}"
            )));
        }
        if !pv.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "calendar_year_ladder pv must be finite, got {pv}"
            )));
        }
        let kind = kind?;
        if !kind.is_cash_settlement() {
            continue;
        }
        by_year.add_row(date.year(), kind.is_principal_like(), amount, pv)?;
    }

    by_year.into_rows()
}
