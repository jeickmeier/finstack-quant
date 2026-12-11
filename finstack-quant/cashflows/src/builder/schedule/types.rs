//! [`CashFlowSchedule`], [`CashFlowMeta`], and primary schedule operations.

use super::ordering::*;
use crate::builder::{AmortizationSpec, Notional};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// Meaning of the emitted schedule relative to pricing and waterfall policy.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CashflowRepresentation {
    /// Fixed or contractually scheduled future dated cash amounts.
    #[default]
    Contractual,
    /// Current-market or model-projected future dated cash amounts.
    Projected,
    /// Intentionally empty because the contingent payoff policy is not modeled yet.
    Placeholder,
    /// Intentionally empty because no future dated cashflows remain.
    NoResidual,
}

/// An original overnight coupon retained for cutoff-specific exercise claims.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OvernightCoupon {
    /// Original accrual period with its complete contractual day-count context.
    pub accrual: finstack_quant_core::cashflow::CashFlowAccrual,
    /// Cash settlement date for this parent; PIK capitalizes on its accrual end.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Currency of the funded balance to which the overnight rate applies.
    pub currency: finstack_quant_core::currency::Currency,
    /// Effective contractual rate, observation conventions and cash/PIK split.
    pub spec: crate::builder::FloatingCouponSpec,
}

/// Metadata shared by an entire cashflow schedule.
///
/// Carries the representation tag, the issue and maturity dates, projected
/// fixings for time rolls, and two informational fields (`calendar_ids`,
/// `commitment`) that no Rust engine reads.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowMeta {
    /// Original overnight parents used to replay earned interest at an exercise cutoff.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overnight_coupons: Vec<OvernightCoupon>,
    /// Whether this collection contains native cash/events without a tracked principal
    /// account. Its representative notional supplies display currency only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untracked_principal: bool,
    /// Raw index observations used by projected floating coupons, before spread,
    /// gearing, caps and floors; retained for deterministic time-roll fixings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projected_fixings: Vec<crate::fixings::ProjectedFixing>,
    /// Meaning of the schedule relative to waterfall policy.
    #[serde(default)]
    pub representation: CashflowRepresentation,
    /// Holiday calendar IDs used for schedule adjustments.
    ///
    /// Informational: carried through merge and host views, but no Rust
    /// engine reads it; accrual uses each flow's `accrual.calendar_id`.
    pub calendar_ids: Vec<String>,
    /// Total facility commitment for revolving and delayed-draw facilities;
    /// `None` for instruments without one.
    ///
    /// Informational: carried through merge and host views, but no Rust
    /// engine reads it.
    pub commitment: Option<Money>,
    /// Issue date of the instrument.
    ///
    /// Used to validate that interest-bearing payments fall on or after issue.
    /// Merging schedules retains the date only when every input agrees. Each
    /// cash coupon carries its own accrual dates for quotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub issue_date: Option<Date>,
    /// Contractual maturity date, distinct from an adjusted final payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub maturity: Option<Date>,
}

/// Cashflow schedule output from the composable builder.
///
/// Contains ordered cashflows plus notional and a representative `DayCount`.
/// Methods provide convenient accessors commonly used by pricing and analysis.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowSchedule {
    /// Ordered cashflows (coupons, principal payments, fees)
    #[schemars(with = "Vec<CashFlow>")]
    pub(crate) flows: Vec<CashFlow>,
    /// Notional schedule (constant or amortizing)
    pub(crate) notional: Notional,
    /// Day count convention for interest calculations
    pub(crate) day_count: DayCount,
    /// Additional metadata (calendars, facility limits)
    pub(crate) meta: CashFlowMeta,
}

impl<'de> serde::Deserialize<'de> for CashFlowSchedule {
    /// Restore classified rows and verify the declared principal account.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Canonical schedule object containing the complete row set.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ScheduleInput {
            flows: Vec<CashFlow>,
            notional: Notional,
            day_count: DayCount,
            meta: CashFlowMeta,
        }
        let input = ScheduleInput::deserialize(deserializer)?;
        Self::from_flows(input.flows, input.notional, input.day_count, input.meta)
            .map_err(serde::de::Error::custom)
    }
}

impl CashFlowSchedule {
    /// Construct a canonical schedule from classified flow rows.
    ///
    /// Every [`CashFlow`] is already valid (record CORE-CONVENTIONS-015 #10),
    /// so construction sorts the rows and verifies the schedule's economic dates
    /// and closing principal balances before returning it.
    ///
    /// # Arguments
    ///
    /// * `flows` - Classified cash, PIK, and notional rows in any order, for
    ///   example rows read from a table or deserialized from a host.
    /// * `notional` - Representative notional stamped on the schedule.
    /// * `day_count` - Day-count convention converting date pairs into year fractions.
    /// * `meta` - Schedule-level calendars, facility limit, issue/maturity
    ///   dates, and representation tag stamped on the result.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
    /// use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{Date, DayCount};
    /// use finstack_quant_core::money::Money;
    /// use time::Month;
    ///
    /// let date = Date::from_calendar_date(2025, Month::June, 15)?;
    /// let usd = |x| Money::new(x, Currency::USD);
    /// let coupon = CashFlowParams::new(date, None, usd(25.0)?, CFKind::Fixed, 0.25, Some(0.1));
    /// let schedule = CashFlowSchedule::from_flows(
    ///     vec![coupon.clone().build()?],
    ///     Notional::par(1_000.0, Currency::USD)?,
    ///     DayCount::Act360,
    ///     CashFlowMeta::default(),
    /// )?;
    /// assert_eq!(schedule.get_flows().len(), 1);
    ///
    /// // An invalid row never becomes a `CashFlow`.
    /// assert!(CashFlowParams { accrual_factor: -1.0, ..coupon }.build().is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_flows(
        flows: Vec<CashFlow>,
        notional: Notional,
        day_count: DayCount,
        meta: CashFlowMeta,
    ) -> finstack_quant_core::Result<Self> {
        let mut schedule = Self {
            flows,
            notional,
            day_count,
            meta,
        };
        sort_flows_canonical(&mut schedule.flows);
        schedule.validate()?;
        Ok(schedule)
    }

    pub(super) fn from_sorted_flows(
        flows: Vec<CashFlow>,
        notional: Notional,
        day_count: DayCount,
        meta: CashFlowMeta,
    ) -> finstack_quant_core::Result<Self> {
        debug_assert!(is_canonically_sorted(&flows));
        let schedule = Self {
            flows,
            notional,
            day_count,
            meta,
        };
        schedule.validate()?;
        Ok(schedule)
    }

    /// Return the canonical ordered cashflows.
    #[must_use]
    pub fn get_flows(&self) -> &[CashFlow] {
        &self.flows
    }

    /// Consume the schedule and return its canonical ordered cashflows.
    #[must_use]
    pub fn into_flows(self) -> Vec<CashFlow> {
        self.flows
    }

    /// Return the schedule notional.
    #[must_use]
    pub fn get_notional(&self) -> &Notional {
        &self.notional
    }

    /// Return the representative day-count convention.
    ///
    /// Builder-produced schedules take this from the first fixed coupon leg,
    /// else the first floating leg; schedules built with no coupon leg
    /// (principal-only) default to [`DayCount::Act365F`].
    #[must_use]
    pub fn get_day_count(&self) -> DayCount {
        self.day_count
    }

    /// Return schedule-level metadata.
    #[must_use]
    pub fn get_meta(&self) -> &CashFlowMeta {
        &self.meta
    }

    /// Rebuild every cashflow from edited inputs, atomically.
    ///
    /// Each row's [`CashFlowParams`] are passed to `update` in the current
    /// order and rebuilt through validation (record CORE-CONVENTIONS-015
    /// #10); the schedule is replaced and re-sorted only when every row
    /// succeeds, so on error it is unchanged.
    ///
    /// # Arguments
    ///
    /// * `update` - Closure editing one row's inputs in place; returning an
    ///   error stops the update.
    ///
    /// # Errors
    ///
    /// Propagates the first error from `update` or from rebuilding a row.
    pub fn update_flows(
        &mut self,
        mut update: impl FnMut(&mut CashFlowParams) -> finstack_quant_core::Result<()>,
    ) -> finstack_quant_core::Result<()> {
        let mut flows = Vec::with_capacity(self.flows.len());
        for flow in &self.flows {
            let mut params = CashFlowParams::from(flow);
            update(&mut params)?;
            flows.push(params.build()?);
        }
        self.replace_checked_flows(flows)
    }

    fn replace_checked_flows(
        &mut self,
        mut flows: Vec<CashFlow>,
    ) -> finstack_quant_core::Result<()> {
        sort_flows_canonical(&mut flows);
        validate_parts(&flows, &self.notional, &self.meta)?;
        self.flows = flows;
        Ok(())
    }

    /// Retain matching cashflows when the remaining schedule reconciles.
    ///
    /// # Arguments
    ///
    /// * `keep` - Predicate selecting rows to preserve in canonical order.
    pub fn retain_flows(
        &mut self,
        mut keep: impl FnMut(&CashFlow) -> bool,
    ) -> finstack_quant_core::Result<()> {
        let mut flows = Vec::with_capacity(self.flows.len());
        for flow in &self.flows {
            if keep(flow) {
                flows.push(flow.clone());
            }
        }
        self.replace_checked_flows(flows)
    }

    /// Add one cashflow after verifying that the updated schedule reconciles.
    ///
    /// # Arguments
    ///
    /// * `flow` - Classified settlement or principal movement to insert.
    pub fn push_flow(&mut self, flow: CashFlow) -> finstack_quant_core::Result<()> {
        let mut flows = Vec::with_capacity(self.flows.len() + 1);
        if is_canonically_sorted(&self.flows) {
            let pos = self.flows.partition_point(|existing| {
                compare_flows(existing, &flow) != std::cmp::Ordering::Greater
            });
            flows.extend_from_slice(&self.flows[..pos]);
            flows.push(flow);
            flows.extend_from_slice(&self.flows[pos..]);
            validate_parts(&flows, &self.notional, &self.meta)?;
            self.flows = flows;
            Ok(())
        } else {
            flows.extend_from_slice(&self.flows);
            flows.push(flow);
            self.replace_checked_flows(flows)
        }
    }

    /// Start a cashflow builder.
    ///
    /// # Example
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::Date;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_cashflows::builder::{CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams};
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let issue = Date::from_calendar_date(2025, Month::January, 15)?;
    /// let maturity = Date::from_calendar_date(2026, Month::January, 15)?;
    ///
    /// let notional = Money::from((1_000_000_i64, Currency::USD));
    /// let spec = FixedCouponSpec {
    ///     coupon_type: CouponType::Cash,
    ///     rate: dec!(0.05),
    ///     schedule: ScheduleParams::semiannual_30360(),
    /// };
    ///
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(notional, issue, maturity)
    ///     .fixed_cf(spec)
    ///     .build(None)?;
    /// # let _ = schedule;
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn builder() -> super::super::CashFlowBuilder {
        super::super::CashFlowBuilder::default()
    }

    /// Attach the economic representation produced by a raw schedule source.
    #[must_use]
    pub fn with_representation(mut self, representation: CashflowRepresentation) -> Self {
        self.meta.representation = representation;
        self
    }

    /// Replace the opening notional after verifying that its principal path reconciles.
    ///
    /// # Arguments
    ///
    /// * `notional` - Replacement opening principal in its native currency.
    pub fn with_notional(mut self, notional: Notional) -> finstack_quant_core::Result<Self> {
        self.notional = notional;
        self.validate()?;
        Ok(self)
    }

    /// Returns the list of dates for all flows in schedule order.
    pub fn dates(&self) -> Vec<Date> {
        self.flows.iter().map(|cf| cf.get_date()).collect()
    }

    /// Validate all schedule-level and per-flow invariants.
    ///
    /// Checks the representative notional, sorted flow dates, contractual dates
    /// and the economic closing balance of each tracked principal movement.
    /// Individual cashflow rows validate when constructed or deserialized.
    ///
    /// # Errors
    ///
    /// Returns the first invalid-notional or invalid-flow error, an error for
    /// out-of-order dates, or an error when a cross-flow economic invariant is
    /// violated.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        validate_parts(&self.flows, &self.notional, &self.meta)
    }

    fn validate_dates(&self) -> finstack_quant_core::Result<()> {
        if let Some(issue_date) = self.meta.issue_date {
            let long_horizon = issue_date.add_months(1200)?;
            for flow in &self.flows {
                if flow.get_date() < issue_date && is_interest_bearing(flow.get_kind()) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "interest-bearing cashflow ({:?}) dated {} is before issue date {}",
                        flow.get_kind(),
                        flow.get_date(),
                        issue_date
                    )));
                }
                if flow.get_date() > long_horizon {
                    tracing::warn!(
                        flow_date = %flow.get_date(),
                        issue_date = %issue_date,
                        horizon_date = %long_horizon,
                        "cashflow schedule contains a flow more than 100 years after issue date"
                    );
                }
            }
        }

        Ok(())
    }

    /// Internal future-flow filtering step for composed schedule normalization.
    pub(crate) fn normalize_public(mut self, as_of: Date) -> finstack_quant_core::Result<Self> {
        if !self.meta.untracked_principal {
            self.notional.initial = self.closing_balance_before(as_of)?;
            let mut pending_principal = Vec::new();
            for flow in &mut self.flows {
                let (Some(date), Some(delta)) =
                    (flow.get_balance_date(), flow.get_principal_delta())
                else {
                    continue;
                };
                if date < as_of && flow.get_date() >= as_of {
                    // The future cash remains due; its principal is in the opening balance.
                    *flow = flow.with_principal(Money::zero(delta.currency()), date)?;
                } else if date >= as_of
                    && flow.get_date() < as_of
                    && !delta.amount_decimal().is_zero()
                {
                    // Retain the future principal movement after its cash has settled.
                    pending_principal.push(
                        CashFlowParams::new(
                            date,
                            None,
                            Money::zero(delta.currency()),
                            CFKind::Notional,
                            0.0,
                            None,
                        )
                        .with_principal_delta(delta)
                        .with_principal_date(date)
                        .build()?,
                    );
                }
            }
            retain_on_or_after(&mut self.flows, as_of);
            self.flows.extend(pending_principal);
        } else {
            retain_on_or_after(&mut self.flows, as_of);
        }
        // The remaining rows already resolve the contractual amortization.
        // An inception recipe cannot be reapplied to the rebased opening balance.
        self.notional.amort = AmortizationSpec::None;
        sort_flows_canonical(&mut self.flows);
        self.notional.validate_with_funding(false)?;
        self.validate_dates()?;
        Ok(self)
    }

    /// Get an iterator over interest-like coupon cashflows.
    ///
    /// Filters the schedule via [`CFKind::is_coupon`] — currently
    /// `Fixed`, `Floating`, `InflationCoupon`, and `Stub`. PIK, fees,
    /// amortization, recovery, and notional flows are excluded.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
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
    ///     CashFlowParams::new(date, None, Money::from((100_000_i64, Currency::USD)), CFKind::Amortization, 0.0, None)
    ///         .with_principal_delta(Money::from((-100_000_i64, Currency::USD)))
    ///         .with_principal_date(date)
    ///         .build()?,
    /// ];
    /// let schedule = CashFlowSchedule::from_flows(
    ///     flows,
    ///     Notional::par(1_000_000.0, Currency::USD).expect("valid notional fixture"),
    ///     DayCount::Act365F,
    ///     CashFlowMeta::default(),
    /// )?;
    ///
    /// let coupons: Vec<_> = schedule.coupons().collect();
    /// assert_eq!(coupons.len(), 1);
    /// assert_eq!(coupons[0].get_kind(), CFKind::Fixed);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn coupons(&self) -> impl Iterator<Item = &CashFlow> {
        self.flows.iter().filter(|cf| cf.get_kind().is_coupon())
    }

    /// Outstanding balance after each unique date, including amortization, PIK, and draws/repays.
    ///
    /// # Balance Changes
    ///
    /// - **Amortization**: Reduces outstanding (stored as positive amounts)
    /// - **PIK**: Increases outstanding (capitalizes into principal)
    /// - **Notional**: Draws are negative (increase outstanding), repays are positive
    ///
    /// Every principal row moves the balance by its explicit delta from the
    /// opening `notional.initial`; an issue funding row whose principal the
    /// opening notional already holds carries a zero delta (record
    /// CORE-CONVENTIONS-015 #4, #5).
    ///
    /// # Negative Balances
    ///
    /// Replays starting from a non-negative opening notional must stay
    /// non-negative at the close of every economic balance date; over-repayments
    /// return [`finstack_quant_core::Error::Validation`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if a non-negative notional goes negative
    /// at the close of any balance date, or on a currency mismatch between
    /// flows and notional or decimal overflow during replay.
    pub fn outstanding_by_date(&self) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        self.replay_balances()
    }

    /// Extract currency-tagged settlement cashflows `(Date, Money)` from this schedule.
    ///
    /// Preserves schedule order and payment dates. PIK capitalizations and
    /// default write-downs are non-cash state changes and are omitted.
    ///
    /// # Returns
    ///
    /// Validated `Vec<(Date, Money)>` in schedule order.
    ///
    /// # Errors
    ///
    /// Returns the schedule validation error for invalid amounts, accrual
    /// metadata, currencies within a row, dates, or single-currency principal movements.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::{schedule_from_dated_flows, ScheduleBuildOpts};
    /// use finstack_quant_core::cashflow::CFKind;
    /// use finstack_quant_core::{currency::Currency, dates::{Date, DayCount}, money::Money};
    /// use time::Month;
    ///
    /// let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    /// let schedule = schedule_from_dated_flows(
    ///     vec![(date, Money::from((100_i64, Currency::USD)))],
    ///     CFKind::Fixed,
    ///     DayCount::Act360,
    ///     ScheduleBuildOpts::default(),
    /// )?;
    /// assert_eq!(schedule.dated_flows()?[0].1.currency(), Currency::USD);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn dated_flows(&self) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        self.validate()?;
        Ok(self.settlement_rows())
    }

    pub(crate) fn settlement_rows(&self) -> Vec<(Date, Money)> {
        let mut rows = Vec::with_capacity(self.flows.len());
        for flow in &self.flows {
            // A zero-cash row that moves principal is a balance marker, not a
            // settlement; a zero settlement that moves nothing stays.
            if flow.get_kind().is_cash_settlement()
                && (!flow.get_amount().amount_decimal().is_zero()
                    || flow
                        .get_principal_delta()
                        .is_none_or(|delta| delta.amount_decimal().is_zero()))
            {
                rows.push((flow.get_date(), flow.get_amount()));
            }
        }
        rows
    }

    /// Return the outstanding principal at each requested date.
    ///
    /// Replays economic principal dates once, then joins sorted query dates
    /// to the path in linear time. Before its first event, the balance is the
    /// schedule's opening notional; on an event date, its closing balance is used.
    ///
    /// # Arguments
    ///
    /// * `dates` - Nondecreasing balance snapshot dates; duplicate dates return
    ///   duplicate balances. Empty input returns an empty vector.
    ///
    /// # Returns
    ///
    /// Principal balances in the representative notional currency, in the
    /// same order and with the same length as `dates`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsorted dates or missing issue metadata,
    /// and propagates currency mismatches or decimal overflow from balance replay.
    pub fn outstanding_at_dates(&self, dates: &[Date]) -> finstack_quant_core::Result<Vec<Money>> {
        if dates.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(finstack_quant_core::Error::Validation(
                "outstanding snapshot dates must be sorted".into(),
            ));
        }
        self.require_tracked_principal()?;
        if dates.is_empty() {
            validate_balances_parts(&self.flows, self.notional.initial)?;
            return Ok(Vec::new());
        }
        let mut balances = Vec::with_capacity(dates.len());
        let mut q = 0usize;
        let mut cur = self.notional.initial;
        let streamed = try_stream_closing_balances(
            &self.flows,
            self.notional.initial,
            |event_date, event_balance| {
                while q < dates.len() && dates[q] < event_date {
                    balances.push(cur);
                    q += 1;
                }
                cur = event_balance;
            },
        );
        if streamed.is_some() {
            balances.resize(dates.len(), cur);
            return Ok(balances);
        }
        balances.clear();
        let path = replay_balances_sorted(&self.flows, self.notional.initial, self.flows.len())?;
        let mut balance = self.notional.initial;
        let mut event_idx = 0usize;
        for &date in dates {
            while event_idx < path.len() && path[event_idx].0 <= date {
                balance = path[event_idx].1;
                event_idx += 1;
            }
            balances.push(balance);
        }
        Ok(balances)
    }

    pub(super) fn outstanding_f64_at_dates(
        &self,
        dates: &[Date],
    ) -> finstack_quant_core::Result<Vec<f64>> {
        if dates.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(finstack_quant_core::Error::Validation(
                "outstanding snapshot dates must be sorted".into(),
            ));
        }
        self.require_tracked_principal()?;
        if dates.is_empty() {
            validate_balances_parts(&self.flows, self.notional.initial)?;
            return Ok(Vec::new());
        }
        let mut balances = Vec::with_capacity(dates.len());
        let mut q = 0usize;
        let mut cur = self.notional.initial;
        let mut cur_f64: Option<f64> = None;
        let streamed = try_stream_closing_balances(
            &self.flows,
            self.notional.initial,
            |event_date, event_balance| {
                while q < dates.len() && dates[q] < event_date {
                    let val = *cur_f64.get_or_insert_with(|| cur.amount());
                    balances.push(val);
                    q += 1;
                }
                if event_balance != cur {
                    cur = event_balance;
                    cur_f64 = None;
                }
            },
        );
        if streamed.is_some() {
            if q < dates.len() {
                let val = *cur_f64.get_or_insert_with(|| cur.amount());
                balances.resize(dates.len(), val);
            }
            return Ok(balances);
        }
        balances.clear();
        let path = replay_balances_sorted(&self.flows, self.notional.initial, self.flows.len())?;
        let mut balance = self.notional.initial;
        let mut balance_f64: Option<f64> = None;
        let mut event_idx = 0usize;
        for &date in dates {
            while event_idx < path.len() && path[event_idx].0 <= date {
                if path[event_idx].1 != balance {
                    balance = path[event_idx].1;
                    balance_f64 = None;
                }
                event_idx += 1;
            }
            let val = *balance_f64.get_or_insert_with(|| balance.amount());
            balances.push(val);
        }
        Ok(balances)
    }

    fn require_tracked_principal(&self) -> finstack_quant_core::Result<()> {
        if self.meta.untracked_principal {
            return Err(finstack_quant_core::Error::Validation(
                "this cash collection has no tracked principal balance".into(),
            ));
        }
        Ok(())
    }

    /// Closing balance after each economic date, with all same-day deltas netted
    /// exactly before checking the closing stock.
    fn replay_balances(&self) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        self.require_tracked_principal()?;
        let mut closing = Vec::new();
        let len = self.flows.len();
        if try_stream_closing_balances(&self.flows, self.notional.initial, |date, balance| {
            if closing.is_empty() {
                closing.reserve(len);
            }
            closing.push((date, balance));
        })
        .is_some()
        {
            return Ok(closing);
        }
        replay_balances_sorted(&self.flows, self.notional.initial, len)
    }

    fn closing_balance_before(&self, as_of: Date) -> finstack_quant_core::Result<Money> {
        let mut rebased = self.notional.initial;
        if try_stream_closing_balances(&self.flows, self.notional.initial, |date, balance| {
            if date < as_of {
                rebased = balance;
            }
        })
        .is_some()
        {
            return Ok(rebased);
        }
        let path = replay_balances_sorted(&self.flows, self.notional.initial, self.flows.len())?;
        Ok(path
            .iter()
            .rev()
            .find(|(date, _)| *date < as_of)
            .map_or(self.notional.initial, |&(_, balance)| balance))
    }

    /// Outstanding principal before and after each flow, aligned with
    /// [`Self::get_flows`].
    ///
    /// Closing stock follows the exact economic-date totals from
    /// [`Self::outstanding_by_date`]. Principal-row pairs show the explicit
    /// deltas in canonical reporting order. Contractual intraday event priority
    /// is product-specific. When an intermediate reporting balance is negative or
    /// unrepresentable, the group's pairs are unavailable and subsequent dates
    /// start from the exact closing stock.
    ///
    /// A coupon with no principal movement shows the stock immediately before
    /// its accrual end. Other settlements with no movement show stock on their
    /// payment date. Their pair is unavailable if principal also changes that
    /// day and the order of the cash settlement is unspecified.
    ///
    /// # Returns
    ///
    /// One optional `(before, after)` pair per flow, in the notional currency.
    ///
    /// # Errors
    ///
    /// Returns an error for untracked principal, a negative end-of-day stock,
    /// a currency mismatch, or an unrepresentable exact closing stock.
    pub fn balances_by_flow(&self) -> finstack_quant_core::Result<Vec<Option<(Money, Money)>>> {
        self.require_tracked_principal()?;
        let mut balances = vec![None; self.flows.len()];
        let mut path = Vec::with_capacity(self.flows.len());
        let mut opening = self.notional.initial;

        let mut fell_back = false;
        let mut prev_principal: Option<(Date, usize)> = None;
        let mut cur_group: Option<BalanceGroup> = None;

        for (idx, flow) in self.flows.iter().enumerate() {
            let Some(bal_date) = flow.get_balance_date() else {
                continue;
            };
            if let Some((prev_date, prev_idx)) = prev_principal
                && (bal_date < prev_date
                    || (bal_date == prev_date
                        && compare_flows(&self.flows[prev_idx], flow)
                            == std::cmp::Ordering::Greater))
            {
                fell_back = true;
                break;
            }
            prev_principal = Some((bal_date, idx));

            match cur_group {
                None => {
                    cur_group = Some(BalanceGroup {
                        date: bal_date,
                        start: idx,
                        end: idx + 1,
                        count: 1,
                    });
                }
                Some(ref mut grp) if grp.date == bal_date => {
                    grp.end = idx + 1;
                    grp.count += 1;
                }
                Some(grp) => {
                    match apply_monotonic_balance_group(
                        &self.flows,
                        opening,
                        grp,
                        &mut balances,
                        &mut path,
                    ) {
                        Ok(next_opening) => {
                            opening = next_opening;
                            cur_group = Some(BalanceGroup {
                                date: bal_date,
                                start: idx,
                                end: idx + 1,
                                count: 1,
                            });
                        }
                        Err(_) => {
                            fell_back = true;
                            break;
                        }
                    }
                }
            }
        }
        if !fell_back
            && let Some(grp) = cur_group
            && apply_monotonic_balance_group(&self.flows, opening, grp, &mut balances, &mut path)
                .is_err()
        {
            fell_back = true;
        }

        if fell_back {
            balances.fill(None);
            path.clear();
            opening = self.notional.initial;
            let order = balance_replay_order_with_cap(&self.flows, self.flows.len());
            for group in order.chunk_by(|left, right| left.1 == right.1) {
                let date = group[0].1;
                if let [(idx, _)] = group {
                    let delta = self.flows[*idx]
                        .get_principal_delta()
                        .filter(|d| !d.amount_decimal().is_zero());
                    let closing = match delta {
                        None => ensure_non_negative_closing(date, opening)?,
                        Some(d) => {
                            let closing = add_single_principal_delta(opening, d, date)?;
                            path.push((date, closing));
                            closing
                        }
                    };
                    balances[*idx] = Some((opening, closing));
                    opening = closing;
                    continue;
                }

                let closing = closing_balance_group(&self.flows, opening, date, group)?;
                let mut current = opening;
                let mut moved = false;
                for &(index, _) in group {
                    let delta = self.flows[index]
                        .get_principal_delta()
                        .filter(|delta| !delta.amount_decimal().is_zero());
                    moved |= delta.is_some();
                    let next = match delta {
                        None => (!current.amount_decimal().is_sign_negative()).then_some(current),
                        Some(d) => step_intraday(current, d),
                    };
                    if let Some(next) = next {
                        balances[index] = Some((current, next));
                        current = next;
                    } else {
                        for &(unavailable, _) in group {
                            balances[unavailable] = None;
                        }
                        break;
                    }
                }
                if moved {
                    path.push((date, closing));
                }
                opening = closing;
            }
        }

        let mut cursor = 0usize;
        for (flow, balance) in self.flows.iter().zip(&mut balances) {
            if flow.get_balance_date().is_none() {
                let (target, reject_same_day) = match flow.get_accrual() {
                    Some(accrual) => (accrual.get_end(), false),
                    None => (flow.get_date(), true),
                };
                if cursor == 0 || path[cursor - 1].0 < target {
                    while cursor < path.len() && path[cursor].0 < target {
                        cursor += 1;
                    }
                } else {
                    cursor = path.partition_point(|(date, _)| *date < target);
                }
                if reject_same_day && path.get(cursor).is_some_and(|(date, _)| *date == target) {
                    continue;
                }
                let held = cursor
                    .checked_sub(1)
                    .map_or(self.notional.initial, |last| path[last].1);
                *balance = Some((held, held));
            }
        }
        Ok(balances)
    }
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

#[derive(Clone, Copy)]
struct BalanceGroup {
    date: Date,
    start: usize,
    end: usize,
    count: usize,
}

#[inline]
fn is_interest_bearing(kind: CFKind) -> bool {
    matches!(
        kind,
        CFKind::Fixed | CFKind::Floating | CFKind::InflationCoupon | CFKind::Pik | CFKind::Stub
    )
}

#[inline]
fn retain_on_or_after(flows: &mut Vec<CashFlow>, as_of: Date) {
    if flows.windows(2).all(|w| w[0].get_date() <= w[1].get_date()) {
        let cut = flows.partition_point(|cf| cf.get_date() < as_of);
        flows.drain(..cut);
    } else {
        flows.retain(|cf| cf.get_date() >= as_of);
    }
}

#[inline]
fn amort_needs_funding_flag(amort: &AmortizationSpec, initial: Money) -> bool {
    match amort {
        AmortizationSpec::LinearTo { final_notional } => {
            final_notional.amount_decimal() > initial.amount_decimal()
        }
        AmortizationSpec::LevelPayment {
            final_notional: Some(target),
            ..
        }
        | AmortizationSpec::WeightedSchedule {
            final_notional: Some(target),
            ..
        } => target.amount_decimal() > initial.amount_decimal(),
        _ => false,
    }
}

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

/// Convert a non-negative scaled `i128` into `Money` iff it fits `Decimal` losslessly.
#[inline]
fn non_negative_scaled_to_money(
    mantissa: i128,
    scale: u32,
    currency: finstack_quant_core::currency::Currency,
) -> Option<Money> {
    if mantissa < 0 || mantissa.unsigned_abs() > MAX_DECIMAL_COEFF {
        return None;
    }
    let dec = if mantissa == 0 {
        Decimal::ZERO
    } else {
        Decimal::from_i128_with_scale(mantissa, scale)
    };
    Some(Money::from_decimal(dec, currency))
}

#[inline]
fn ensure_non_negative_closing(date: Date, closing: Money) -> finstack_quant_core::Result<Money> {
    if closing.amount_decimal().is_sign_negative() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "principal repayments exceed outstanding on {date}: {}",
            closing.amount_decimal()
        )));
    }
    Ok(closing)
}

#[inline]
fn add_single_principal_delta(
    opening: Money,
    delta: Money,
    date: Date,
) -> finstack_quant_core::Result<Money> {
    let currency = opening.currency();
    if delta.currency() != currency {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: currency,
            actual: delta.currency(),
        });
    }
    let op_dec = opening.amount_decimal();
    let d_dec = delta.amount_decimal();
    if let Some((sum_m, sum_s)) = add_scaled_i128(
        op_dec.mantissa(),
        op_dec.scale(),
        d_dec.mantissa(),
        d_dec.scale(),
    ) && let Some(closing) = non_negative_scaled_to_money(sum_m, sum_s, currency)
    {
        return Ok(closing);
    }
    let closing = opening.checked_sum_exact([delta])?;
    ensure_non_negative_closing(date, closing)
}

#[inline]
fn step_intraday(current: Money, delta: Money) -> Option<Money> {
    let cur_dec = current.amount_decimal();
    let d_dec = delta.amount_decimal();
    if let Some((sum_m, sum_s)) = add_scaled_i128(
        cur_dec.mantissa(),
        cur_dec.scale(),
        d_dec.mantissa(),
        d_dec.scale(),
    ) {
        if sum_m < 0 {
            return None;
        }
        if let Some(next) = non_negative_scaled_to_money(sum_m, sum_s, current.currency()) {
            return Some(next);
        }
    }
    let next = current.checked_sum_exact([delta]).ok()?;
    (!next.amount_decimal().is_sign_negative()).then_some(next)
}

fn balance_replay_order_with_cap(flows: &[CashFlow], cap: usize) -> Vec<(usize, Date)> {
    let mut order: Vec<(usize, Date)> = Vec::with_capacity(cap);
    for (index, flow) in flows.iter().enumerate() {
        if let Some(date) = flow.get_balance_date() {
            order.push((index, date));
        }
    }
    if is_canonically_sorted(flows) {
        order.sort_unstable_by_key(|&(index, date)| (date, index));
    } else {
        order.sort_by(|&(left, left_date), &(right, right_date)| {
            left_date
                .cmp(&right_date)
                .then_with(|| compare_flows(&flows[left], &flows[right]))
        });
    }
    order
}

fn closing_balance_group(
    flows: &[CashFlow],
    opening: Money,
    date: Date,
    group: &[(usize, Date)],
) -> finstack_quant_core::Result<Money> {
    let currency = opening.currency();
    let op_dec = opening.amount_decimal();
    let mut acc = Some((op_dec.mantissa(), op_dec.scale()));
    for &(index, _) in group {
        if let Some(delta) = flows[index]
            .get_principal_delta()
            .filter(|d| !d.amount_decimal().is_zero())
        {
            if delta.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: delta.currency(),
                });
            }
            if let Some((m, s)) = acc {
                let d_dec = delta.amount_decimal();
                acc = add_scaled_i128(m, s, d_dec.mantissa(), d_dec.scale());
            }
        }
    }
    if let Some((m, s)) = acc
        && let Some(closing) = non_negative_scaled_to_money(m, s, currency)
    {
        return Ok(closing);
    }
    let changes = group.iter().filter_map(|&(index, _)| {
        flows[index]
            .get_principal_delta()
            .filter(|delta| !delta.amount_decimal().is_zero())
    });
    let closing = opening.checked_sum_exact(changes)?;
    ensure_non_negative_closing(date, closing)
}

fn closing_balance_slice(
    flows: &[CashFlow],
    opening: Money,
    date: Date,
    start: usize,
    end: usize,
) -> finstack_quant_core::Result<Money> {
    let currency = opening.currency();
    let op_dec = opening.amount_decimal();
    let mut acc = Some((op_dec.mantissa(), op_dec.scale()));
    for flow in &flows[start..end] {
        if flow.get_balance_date() != Some(date) {
            continue;
        }
        if let Some(delta) = flow
            .get_principal_delta()
            .filter(|d| !d.amount_decimal().is_zero())
        {
            if delta.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: delta.currency(),
                });
            }
            if let Some((m, s)) = acc {
                let d_dec = delta.amount_decimal();
                acc = add_scaled_i128(m, s, d_dec.mantissa(), d_dec.scale());
            }
        }
    }
    if let Some((m, s)) = acc
        && let Some(closing) = non_negative_scaled_to_money(m, s, currency)
    {
        return Ok(closing);
    }
    let changes = flows[start..end].iter().filter_map(|flow| {
        if flow.get_balance_date() == Some(date) {
            flow.get_principal_delta()
                .filter(|delta| !delta.amount_decimal().is_zero())
        } else {
            None
        }
    });
    let closing = opening.checked_sum_exact(changes)?;
    ensure_non_negative_closing(date, closing)
}

fn try_stream_closing_balances(
    flows: &[CashFlow],
    initial: Money,
    mut visit: impl FnMut(Date, Money),
) -> Option<()> {
    let currency = initial.currency();
    let init_dec = initial.amount_decimal();
    let mut acc_m = init_dec.mantissa();
    let mut acc_s = init_dec.scale();
    let mut cur_date: Option<Date> = None;

    for flow in flows {
        let Some(bal_date) = flow.get_balance_date() else {
            continue;
        };
        match cur_date {
            None => {
                cur_date = Some(bal_date);
            }
            Some(prev) if bal_date > prev => {
                let closing = non_negative_scaled_to_money(acc_m, acc_s, currency)?;
                visit(prev, closing);
                if acc_m == 0 {
                    acc_s = 0;
                }
                cur_date = Some(bal_date);
            }
            Some(prev) if bal_date == prev => {}
            Some(_) => return None,
        }
        if let Some(delta) = flow
            .get_principal_delta()
            .filter(|d| !d.amount_decimal().is_zero())
        {
            if delta.currency() != currency {
                return None;
            }
            let d_dec = delta.amount_decimal();
            let (next_m, next_s) = add_scaled_i128(acc_m, acc_s, d_dec.mantissa(), d_dec.scale())?;
            acc_m = next_m;
            acc_s = next_s;
        }
    }
    if let Some(last_date) = cur_date {
        let closing = non_negative_scaled_to_money(acc_m, acc_s, currency)?;
        visit(last_date, closing);
    }
    Some(())
}

#[cold]
fn replay_balances_sorted(
    flows: &[CashFlow],
    initial: Money,
    cap: usize,
) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
    let mut balance = initial;
    let order = balance_replay_order_with_cap(flows, cap);
    let mut closing = Vec::with_capacity(order.len());
    for group in order.chunk_by(|left, right| left.1 == right.1) {
        let date = group[0].1;
        balance = closing_balance_group(flows, balance, date, group)?;
        closing.push((date, balance));
    }
    Ok(closing)
}

#[cold]
fn validate_balances_sorted(flows: &[CashFlow], initial: Money) -> finstack_quant_core::Result<()> {
    let mut balance = initial;
    let order = balance_replay_order_with_cap(flows, flows.len());
    for group in order.chunk_by(|left, right| left.1 == right.1) {
        balance = closing_balance_group(flows, balance, group[0].1, group)?;
    }
    Ok(())
}

fn validate_balances_parts(flows: &[CashFlow], initial: Money) -> finstack_quant_core::Result<()> {
    if try_stream_closing_balances(flows, initial, |_, _| {}).is_some() {
        return Ok(());
    }
    validate_balances_sorted(flows, initial)
}

fn apply_monotonic_balance_group(
    flows: &[CashFlow],
    opening: Money,
    group: BalanceGroup,
    balances: &mut [Option<(Money, Money)>],
    path: &mut Vec<(Date, Money)>,
) -> finstack_quant_core::Result<Money> {
    if group.count == 1 {
        let idx = group.start;
        let delta = flows[idx]
            .get_principal_delta()
            .filter(|d| !d.amount_decimal().is_zero());
        let closing = match delta {
            None => ensure_non_negative_closing(group.date, opening)?,
            Some(d) => {
                let closing = add_single_principal_delta(opening, d, group.date)?;
                path.push((group.date, closing));
                closing
            }
        };
        balances[idx] = Some((opening, closing));
        return Ok(closing);
    }

    let closing = closing_balance_slice(flows, opening, group.date, group.start, group.end)?;
    let mut current = opening;
    let mut moved = false;
    for (offset, flow) in flows[group.start..group.end].iter().enumerate() {
        if flow.get_balance_date() != Some(group.date) {
            continue;
        }
        let idx = group.start + offset;
        let delta = flow
            .get_principal_delta()
            .filter(|d| !d.amount_decimal().is_zero());
        moved |= delta.is_some();
        let next = match delta {
            None => (!current.amount_decimal().is_sign_negative()).then_some(current),
            Some(d) => step_intraday(current, d),
        };
        if let Some(next) = next {
            balances[idx] = Some((current, next));
            current = next;
        } else {
            for (clear_off, clear_flow) in flows[group.start..group.end].iter().enumerate() {
                if clear_flow.get_balance_date() == Some(group.date) {
                    balances[group.start + clear_off] = None;
                }
            }
            break;
        }
    }
    if moved {
        path.push((group.date, closing));
    }
    Ok(closing)
}

fn validate_parts(
    flows: &[CashFlow],
    notional: &Notional,
    meta: &CashFlowMeta,
) -> finstack_quant_core::Result<()> {
    let has_funding_flows = if amort_needs_funding_flag(&notional.amort, notional.initial) {
        flows.iter().any(|flow| {
            flow.get_kind() == CFKind::Notional
                && flow
                    .get_principal_delta()
                    .is_some_and(|delta| delta.amount_decimal() > Decimal::ZERO)
        })
    } else {
        false
    };
    notional.validate_with_funding(has_funding_flows)?;

    let check_balances = !meta.untracked_principal;
    let currency = notional.initial.currency();
    let init_dec = notional.initial.amount_decimal();
    let mut acc_m = init_dec.mantissa();
    let mut acc_s = init_dec.scale();
    let mut cur_date: Option<Date> = None;
    let mut need_sorted_balance = false;

    let issue_date = meta.issue_date;
    let long_horizon = issue_date.and_then(|d| d.add_months(1200).ok());
    let mut first_pre_issue: Option<(CFKind, Date)> = None;
    let mut has_long_horizon = false;
    let mut prev_flow_date: Option<Date> = None;

    for flow in flows {
        let flow_date = flow.get_date();
        if let Some(prev) = prev_flow_date
            && flow_date < prev
        {
            return Err(finstack_quant_core::Error::Validation(
                "cashflow schedule flows must be sorted by date".into(),
            ));
        }
        prev_flow_date = Some(flow_date);

        if check_balances
            && !need_sorted_balance
            && let Some(bal_date) = flow.get_balance_date()
        {
            match cur_date {
                None => {
                    cur_date = Some(bal_date);
                }
                Some(prev) if bal_date > prev => {
                    if acc_m < 0 || acc_m.unsigned_abs() > MAX_DECIMAL_COEFF {
                        need_sorted_balance = true;
                    } else {
                        if acc_m == 0 {
                            acc_s = 0;
                        }
                        cur_date = Some(bal_date);
                    }
                }
                Some(prev) if bal_date == prev => {}
                Some(_) => {
                    need_sorted_balance = true;
                }
            }
            if !need_sorted_balance
                && let Some(delta) = flow
                    .get_principal_delta()
                    .filter(|d| !d.amount_decimal().is_zero())
            {
                if delta.currency() != currency {
                    need_sorted_balance = true;
                } else {
                    let d_dec = delta.amount_decimal();
                    if let Some((next_m, next_s)) =
                        add_scaled_i128(acc_m, acc_s, d_dec.mantissa(), d_dec.scale())
                    {
                        acc_m = next_m;
                        acc_s = next_s;
                    } else {
                        need_sorted_balance = true;
                    }
                }
            }
        }

        if let Some(issue) = issue_date {
            if first_pre_issue.is_none()
                && flow_date < issue
                && is_interest_bearing(flow.get_kind())
            {
                first_pre_issue = Some((flow.get_kind(), flow_date));
            }
            if let Some(horizon) = long_horizon
                && flow_date > horizon
            {
                has_long_horizon = true;
            }
        }
    }

    if check_balances {
        if !need_sorted_balance
            && cur_date.is_some()
            && (acc_m < 0 || acc_m.unsigned_abs() > MAX_DECIMAL_COEFF)
        {
            need_sorted_balance = true;
        }
        if need_sorted_balance {
            validate_balances_sorted(flows, notional.initial)?;
        }
    }

    validate_dates_deferred(
        flows,
        issue_date,
        long_horizon,
        first_pre_issue,
        has_long_horizon,
    )
}

fn validate_dates_deferred(
    flows: &[CashFlow],
    issue_date: Option<Date>,
    long_horizon: Option<Date>,
    first_pre_issue: Option<(CFKind, Date)>,
    has_long_horizon: bool,
) -> finstack_quant_core::Result<()> {
    let Some(issue) = issue_date else {
        return Ok(());
    };
    let horizon = match long_horizon {
        Some(h) => h,
        None => issue.add_months(1200)?,
    };
    if let Some((kind, date)) = first_pre_issue {
        return Err(finstack_quant_core::Error::Validation(format!(
            "interest-bearing cashflow ({kind:?}) dated {date} is before issue date {issue}"
        )));
    }
    if has_long_horizon {
        for flow in flows {
            if flow.get_date() > horizon {
                tracing::warn!(
                    flow_date = %flow.get_date(),
                    issue_date = %issue,
                    horizon_date = %horizon,
                    "cashflow schedule contains a flow more than 100 years after issue date"
                );
            }
        }
    }
    Ok(())
}
