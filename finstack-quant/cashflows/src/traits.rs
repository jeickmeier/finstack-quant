//! Cashflow-related traits and helpers.
//!
//! [`CashflowScheduleSource`] is the implementation boundary for producing a
//! raw schedule. [`CashflowProvider`] is blanket-implemented over every source
//! and owns the non-overridable public normalization and dated-flow views.
//! [`schedule_from_dated_flows`] and [`schedule_from_classified_flows`] wrap
//! ad-hoc flow lists using [`ScheduleBuildOpts`].

use crate::builder::{CashFlowMeta, CashFlowSchedule, Notional};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Schedule-level inputs shared by the canonical `schedule_from_*` constructors.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ScheduleBuildOpts {
    /// Optional notional amount to stamp on the resulting schedule. When
    /// `None`, the constructor creates an untracked native cash collection with
    /// zero representative notional in the first flow's currency (USD if empty).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notional_hint: Option<Money>,
    /// Schedule-level metadata.
    pub meta: CashFlowMeta,
}

/// Implementation boundary for building an instrument's raw cashflow schedule.
///
/// Instruments implement this trait. Callers use [`CashflowProvider`], whose
/// blanket implementation applies the canonical public lifecycle exactly once.
pub trait CashflowScheduleSource: Send + Sync {
    /// Returns the instrument's notional amount, if applicable.
    ///
    /// Instruments with a defined notional should override this to return
    /// their principal amount. For multi-leg instruments (e.g., swaps),
    /// this typically returns the primary/receive leg notional.
    ///
    /// Default returns `None`, indicating the instrument doesn't have
    /// a simple notional concept or hasn't implemented this method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{Date, DayCount};
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_cashflows::builder::CashFlowSchedule;
    /// use finstack_quant_core::cashflow::CFKind;
    /// use finstack_quant_cashflows::{CashflowScheduleSource, schedule_from_dated_flows, ScheduleBuildOpts};
    ///
    /// struct MyInstrument {
    ///     notional: Money,
    /// }
    ///
    /// impl CashflowScheduleSource for MyInstrument {
    ///     fn raw_cashflow_schedule(
    ///         &self,
    ///         _curves: &MarketContext,
    ///         _as_of: Date,
    ///     ) -> finstack_quant_core::Result<CashFlowSchedule> {
    ///         schedule_from_dated_flows(
    ///             vec![],
    ///             CFKind::Fixed,
    ///             DayCount::Act365F,
    ///             ScheduleBuildOpts {
    ///                 notional_hint: Some(self.notional),
    ///                 ..Default::default()
    ///             },
    ///         )
    ///     }
    ///
    ///     fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
    ///         Ok(Some(self.notional))
    ///     }
    /// }
    ///
    /// let inst = MyInstrument { notional: Money::from((1_000_000_i64, Currency::USD)) };
    /// assert_eq!(inst.notional().expect("valid notional").unwrap().currency(), Currency::USD);
    /// ```
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(None)
    }

    /// Build the complete signed schedule before public lifecycle normalization.
    ///
    /// Implementations must preserve classification and attach the correct
    /// [`crate::builder::CashflowRepresentation`] to schedule metadata. They must not perform
    /// public date filtering or final sorting: `as_of` is a projection and
    /// fixing cutoff, never a row filter. Past rows must stay, because
    /// statements replays balances and period flows from this schedule, and
    /// [`CashflowProvider::cashflow_schedule`] applies the one public
    /// `date >= as_of` filter. The inflation-linked bond, FRA, convertible and
    /// DCF equity sources currently pre-filter by date; that is a known
    /// deviation, not a pattern to copy.
    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<crate::builder::CashFlowSchedule>;
}

/// Canonical public cashflow schedule and derived dated-flow views.
///
/// This trait is blanket-implemented for every [`CashflowScheduleSource`], so
/// instruments cannot override lifecycle normalization or dated-flow meaning.
pub trait CashflowProvider: CashflowScheduleSource {
    /// Return the canonical signed cashflow schedule, future-filtered by `as_of`.
    ///
    /// The returned schedule:
    /// - Contains only flows with `date >= as_of`
    /// - Preserves fees, signed notionals, and all valid cash events
    /// - Preserves PIK classification and accrued amounts; settlement views
    ///   exclude these non-cash capitalizations
    /// - Carries the balance before `as_of` as the opening schedule notional
    ///   with no amortization recipe, because the remaining rows are resolved
    /// - Is tagged `Projected` when amounts depend on market curve projection,
    ///   `Contractual` when all future amounts are fixed by contract terms
    ///
    /// Signs represent instrument economics. Position direction determines the
    /// portfolio-level sign; there is no separate counterparty-specific schedule API.
    ///
    /// # Errors
    /// Returns an error if the schedule cannot be built due to invalid
    /// instrument parameters or missing market data.
    fn cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<crate::builder::CashFlowSchedule> {
        self.raw_cashflow_schedule(curves, as_of)?
            .normalize_public(as_of)
    }

    /// Convenience: return flattened `(Date, Money)` flows derived from the canonical schedule.
    ///
    /// Extracts settlement rows from the [`CashFlowSchedule`] returned by
    /// [`CashflowProvider::cashflow_schedule`]. Non-cash PIK and default
    /// write-downs are excluded.
    /// Schedule signs represent instrument economics; position direction
    /// determines the portfolio-level sign.
    ///
    /// Unlike [`CashFlowSchedule::dated_flows`], this does not run the
    /// native-cash balance check: instrument schedules may legitimately mix
    /// settlement currencies (FX legs) or index principal above the notional
    /// (inflation-linked bonds).
    ///
    /// # Errors
    ///
    /// Forwards errors from [`CashflowProvider::cashflow_schedule`].
    fn dated_cashflows(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        let schedule = self.cashflow_schedule(curves, as_of)?;
        Ok(schedule.settlement_rows())
    }
}

impl<T> CashflowProvider for T where T: CashflowScheduleSource + ?Sized {}

/// Build a [`CashFlowSchedule`] from instrument-signed `(Date, Money)` flows.
///
/// Schedule metadata and an optional notional hint are configured through
/// [`ScheduleBuildOpts`]. The flow kind is explicit because only this
/// constructor classifies untyped dated amounts.
///
/// # Arguments
///
/// * `flows` - List of dated cashflows as `(Date, Money)` pairs.
/// * `kind` - Classification applied to every supplied amount.
/// * `day_count` - Day count convention. **Must be explicitly specified**
///   to avoid incorrect yield/accrual calculations.
/// * `opts` - See [`ScheduleBuildOpts`]. Pass [`Default::default()`] for
///   the standard contractual schedule.
///
/// # Errors
///
/// Returns an error when a flow fails [`CashFlow::validate`].
///
/// # Example
///
/// ```rust
/// use finstack_quant_cashflows::{schedule_from_dated_flows, ScheduleBuildOpts};
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let flows = vec![
///     (Date::from_calendar_date(2025, Month::June, 15).unwrap(), Money::from((50_000_i64, Currency::USD))),
///     (Date::from_calendar_date(2025, Month::December, 15).unwrap(), Money::from((1_050_000_i64, Currency::USD))),
/// ];
/// let schedule = schedule_from_dated_flows(
///     flows,
///     finstack_quant_core::cashflow::CFKind::Fixed,
///     DayCount::Thirty360,
///     ScheduleBuildOpts::default(),
/// )
/// .expect("valid flows");
/// assert_eq!(schedule.get_day_count(), DayCount::Thirty360);
/// ```
pub fn schedule_from_dated_flows(
    flows: Vec<(Date, Money)>,
    kind: CFKind,
    day_count: DayCount,
    opts: ScheduleBuildOpts,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    // A dated amount cannot state a principal effect, so principal kinds must
    // be built as classified flows with explicit deltas (record
    // CORE-CONVENTIONS-015 #4).
    if kind.is_principal_like() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "schedule_from_dated_flows cannot build {kind} rows: a principal row needs an \
             explicit principal_delta and principal_date; use schedule_from_classified_flows"
        )));
    }
    let mut classified = Vec::with_capacity(flows.len());
    for (date, amount) in flows {
        classified.push(CashFlowParams::new(date, None, amount, kind, 0.0, None).build()?);
    }
    schedule_from_classified_flows(classified, day_count, opts)
}

/// Build a [`CashFlowSchedule`] from pre-classified [`CashFlow`] values.
///
/// Preserves the supplied [`CFKind`] on each flow. Use this constructor when
/// callers already carry classified flows (PIK,
/// Recovery, DefaultedNotional, etc.) and want them surfaced verbatim in the
/// resulting schedule. For raw `(Date, Money)` pairs use
/// [`schedule_from_dated_flows`] instead.
///
/// # Arguments
///
/// * `flows` - Pre-classified [`CashFlow`] values; each flow's [`CFKind`] is
///   preserved as-is.
/// * `day_count` - Day count convention attached to the schedule. **Must be
///   explicitly specified** to avoid incorrect downstream yield/accrual
///   calculations.
/// * `opts` - See [`ScheduleBuildOpts`].
///
/// # Returns
///
/// A [`CashFlowSchedule`] whose flows are deterministically sorted by the
/// canonical schedule ordering and whose metadata reflects `opts.meta`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::{schedule_from_classified_flows, ScheduleBuildOpts};
/// use finstack_quant_core::cashflow::{CashFlowParams, CFKind};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
/// let flows = vec![
///     CashFlowParams::new(date, None, Money::from((50_000_i64, Currency::USD)), CFKind::Fixed, 0.5, Some(0.05))
///         .build()?,
///     // PIK carries zero cash; its capitalization is the explicit delta.
///     CashFlowParams::new(date, None, Money::zero(Currency::USD), CFKind::Pik, 0.5, Some(0.01))
///         .with_principal(Money::from((10_000_i64, Currency::USD)), date)
///         .build()?,
/// ];
/// let schedule = schedule_from_classified_flows(
///     flows,
///     DayCount::Act365F,
///     ScheduleBuildOpts {
///         notional_hint: Some(Money::from((1_000_000_i64, Currency::USD))),
///         ..Default::default()
///     },
/// )?;
/// assert_eq!(schedule.get_flows().len(), 2);
/// // Original CFKind values are preserved.
/// assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::Fixed);
/// assert_eq!(schedule.get_flows()[1].get_kind(), CFKind::Pik);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn schedule_from_classified_flows(
    flows: Vec<CashFlow>,
    day_count: DayCount,
    opts: ScheduleBuildOpts,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    // Without a hint the notional is zero in the first flow's currency (USD
    // for an empty stream, which has no currency to inherit).
    let currency = flows
        .first()
        .map_or(Currency::USD, |cf| cf.get_amount().currency());
    let notional = Notional {
        initial: opts
            .notional_hint
            .unwrap_or_else(|| Money::from((0_i64, currency))),
        amort: crate::builder::AmortizationSpec::None,
    };
    let mut meta = opts.meta;
    meta.untracked_principal |= opts.notional_hint.is_none();
    CashFlowSchedule::from_flows(flows, notional, day_count, meta)
}
