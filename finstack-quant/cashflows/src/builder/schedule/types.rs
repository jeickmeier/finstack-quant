//! [`CashFlowSchedule`], [`CashFlowMeta`], and primary schedule operations.

use super::ordering::*;
use crate::builder::Notional;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::money::Money;

/// Meaning of the emitted schedule relative to pricing and waterfall policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OvernightCoupon {
    /// Original accrual period with its complete contractual day-count context.
    pub accrual: finstack_quant_core::cashflow::CashFlowAccrual,
    /// Cash settlement date for this parent; PIK capitalizes on its accrual end.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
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
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub issue_date: Option<Date>,
    /// Contractual maturity date, distinct from an adjusted final payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub maturity: Option<Date>,
}

/// Cashflow schedule output from the composable builder.
///
/// Contains ordered cashflows plus notional and a representative `DayCount`.
/// Methods provide convenient accessors commonly used by pricing and analysis.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CashFlowSchedule {
    /// Ordered cashflows (coupons, principal payments, fees)
    #[cfg_attr(feature = "json-schema", schemars(with = "Vec<CashFlow>"))]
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
        schedule.flows.sort_by(compare_flows);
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
        let flows = self
            .flows
            .iter()
            .map(|flow| {
                let mut params = CashFlowParams::from(flow);
                update(&mut params)?;
                params.build()
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        self.replace_checked_flows(flows)
    }

    fn replace_checked_flows(&mut self, flows: Vec<CashFlow>) -> finstack_quant_core::Result<()> {
        *self = Self::from_flows(
            flows,
            self.notional.clone(),
            self.day_count,
            self.meta.clone(),
        )?;
        Ok(())
    }

    /// Retain matching cashflows when the remaining schedule reconciles.
    ///
    /// # Arguments
    ///
    /// * `keep` - Predicate selecting rows to preserve in canonical order.
    pub fn retain_flows(
        &mut self,
        keep: impl FnMut(&CashFlow) -> bool,
    ) -> finstack_quant_core::Result<()> {
        let mut flows = self.flows.clone();
        flows.retain(keep);
        self.replace_checked_flows(flows)
    }

    /// Add one cashflow after verifying that the updated schedule reconciles.
    ///
    /// # Arguments
    ///
    /// * `flow` - Classified settlement or principal movement to insert.
    pub fn push_flow(&mut self, flow: CashFlow) -> finstack_quant_core::Result<()> {
        let mut flows = self.flows.clone();
        flows.push(flow);
        self.replace_checked_flows(flows)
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
        self.validate_structure()?;
        if !self.meta.untracked_principal {
            self.replay_balances()?;
        }
        self.validate_dates()
    }

    fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        let has_funding_flows = self.flows.iter().any(|flow| {
            flow.get_kind() == CFKind::Notional
                && flow
                    .get_principal_delta()
                    .is_some_and(|delta| delta.amount() > 0.0)
        });
        self.notional.validate_with_funding(has_funding_flows)?;
        if self
            .flows
            .windows(2)
            .any(|w| w[0].get_date() > w[1].get_date())
        {
            return Err(finstack_quant_core::Error::Validation(
                "cashflow schedule flows must be sorted by date".into(),
            ));
        }
        Ok(())
    }

    fn validate_dates(&self) -> finstack_quant_core::Result<()> {
        if let Some(issue_date) = self.meta.issue_date {
            let long_horizon = issue_date.add_months(1200)?;
            for flow in &self.flows {
                let interest_bearing = matches!(
                    flow.get_kind(),
                    CFKind::Fixed
                        | CFKind::Floating
                        | CFKind::InflationCoupon
                        | CFKind::Pik
                        | CFKind::Stub
                );
                if flow.get_date() < issue_date && interest_bearing {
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
            let path = self.replay_balances()?;
            if let Some((_, balance)) = path.iter().rev().find(|(date, _)| *date < as_of) {
                self.notional.initial = *balance;
            }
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
            self.flows.extend(pending_principal);
        }
        // The remaining rows already resolve the contractual amortization.
        // An inception recipe cannot be reapplied to the rebased opening balance.
        self.notional.amort = super::super::AmortizationSpec::None;
        self.flows.retain(|cf| cf.get_date() >= as_of);
        Self::from_flows(self.flows, self.notional, self.day_count, self.meta)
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
        self.flows
            .iter()
            .filter(|flow| flow.get_kind().is_cash_settlement())
            // A zero-cash row that moves principal is a balance marker, not a
            // settlement; a zero settlement that moves nothing stays.
            .filter(|flow| {
                flow.get_amount().amount() != 0.0
                    || flow
                        .get_principal_delta()
                        .is_none_or(|delta| delta.amount() == 0.0)
            })
            .map(|flow| (flow.get_date(), flow.get_amount()))
            .collect()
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
        let path = self.outstanding_by_date()?;
        let mut balance = self.notional.initial;
        let mut events = path.iter().peekable();
        let mut balances = Vec::with_capacity(dates.len());
        for &date in dates {
            while let Some(&&(event_date, event_balance)) = events.peek() {
                if event_date > date {
                    break;
                }
                balance = event_balance;
                events.next();
            }
            balances.push(balance);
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
        let mut balance = self.notional.initial;
        let order = self.balance_replay_order(|_| true);
        let mut closing = Vec::new();
        for group in order.chunk_by(|left, right| left.1 == right.1) {
            balance = self.closing_balance(balance, group)?;
            closing.push((group[0].1, balance));
        }
        Ok(closing)
    }

    fn closing_balance(
        &self,
        opening: Money,
        group: &[(usize, Date)],
    ) -> finstack_quant_core::Result<Money> {
        let changes = group.iter().filter_map(|&(index, _)| {
            self.flows[index]
                .get_principal_delta()
                .filter(|delta| !delta.amount_decimal().is_zero())
        });
        let closing = opening.checked_sum_exact(changes)?;
        if closing.amount_decimal().is_sign_negative() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "principal repayments exceed outstanding on {}: {}",
                group[0].1,
                closing.amount_decimal()
            )));
        }
        Ok(closing)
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
        let mut opening = self.notional.initial;
        let mut balances = vec![None; self.flows.len()];
        let mut path = Vec::new();
        let order = self.balance_replay_order(|_| true);
        for group in order.chunk_by(|left, right| left.1 == right.1) {
            let closing = self.closing_balance(opening, group)?;
            let mut current = opening;
            let mut moved = false;
            for &(index, _) in group {
                let delta = self.flows[index]
                    .get_principal_delta()
                    .filter(|delta| !delta.amount_decimal().is_zero());
                moved |= delta.is_some();
                let next = current.checked_sum_exact(delta);
                match next {
                    Ok(next) if !next.amount_decimal().is_sign_negative() => {
                        balances[index] = Some((current, next));
                        current = next;
                    }
                    _ => {
                        for &(unavailable, _) in group {
                            balances[unavailable] = None;
                        }
                        break;
                    }
                }
            }
            if moved {
                path.push((group[0].1, closing));
            }
            opening = closing;
        }
        for (flow, balance) in self.flows.iter().zip(&mut balances) {
            if flow.get_balance_date().is_none() {
                let moved = match flow.get_accrual() {
                    Some(accrual) => path.partition_point(|(date, _)| *date < accrual.get_end()),
                    None => {
                        let moved = path.partition_point(|(date, _)| *date < flow.get_date());
                        if path
                            .get(moved)
                            .is_some_and(|(date, _)| *date == flow.get_date())
                        {
                            continue;
                        }
                        moved
                    }
                };
                let held = moved
                    .checked_sub(1)
                    .map_or(self.notional.initial, |last| path[last].1);
                *balance = Some((held, held));
            }
        }
        Ok(balances)
    }

    /// The principal rows `keep` selects with their explicit balance dates, in
    /// balance-replay order (balance date, then schedule order). Rows that move
    /// no principal have no balance date and take no part in replay (record
    /// CORE-CONVENTIONS-015 #6, #11).
    fn balance_replay_order(&self, keep: impl Fn(&CashFlow) -> bool) -> Vec<(usize, Date)> {
        let mut order: Vec<(usize, Date)> = self
            .flows
            .iter()
            .enumerate()
            .filter(|(_, flow)| keep(flow))
            .filter_map(|(index, flow)| flow.get_balance_date().map(|date| (index, date)))
            .collect();
        order.sort_by(|&(left, left_date), &(right, right_date)| {
            left_date
                .cmp(&right_date)
                .then_with(|| compare_flows(&self.flows[left], &self.flows[right]))
        });
        order
    }
}
