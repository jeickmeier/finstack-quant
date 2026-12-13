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
    /// Conservative retained size in bytes, including the inline schedule.
    ///
    /// Includes spare vector and string capacity, nested accruals, projected
    /// fixings and identifiers. Shared allocations are charged in full for each
    /// reference so the bound remains valid when other owners release them.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        fn storage<T>(values: &Vec<T>) -> usize {
            values.capacity().saturating_mul(size_of::<T>())
        }
        fn shared_id(value: &str) -> usize {
            // Arc<str> includes the strong and weak counts plus tail padding.
            (2 * size_of::<usize>()).saturating_add(
                value
                    .len()
                    .div_ceil(size_of::<usize>())
                    .saturating_mul(size_of::<usize>()),
            )
        }
        let amortization = match &self.notional.amort {
            AmortizationSpec::StepRemaining { schedule: items }
            | AmortizationSpec::CustomPrincipal { items }
            | AmortizationSpec::Sculpted { items } => storage(items),
            AmortizationSpec::WeightedSchedule { weights, .. } => storage(weights),
            AmortizationSpec::None
            | AmortizationSpec::LinearTo { .. }
            | AmortizationSpec::PercentOfOriginalPerPeriod { .. }
            | AmortizationSpec::PercentOfRemainingPerPeriod { .. }
            | AmortizationSpec::LinearBetween { .. }
            | AmortizationSpec::LevelPayment { .. } => 0,
        };
        let meta = &self.meta;
        let mut bytes = size_of::<Self>()
            .saturating_add(storage(&self.flows))
            .saturating_add(amortization)
            .saturating_add(storage(&meta.calendar_ids))
            .saturating_add(storage(&meta.projected_fixings))
            .saturating_add(storage(&meta.overnight_coupons));
        for value in &meta.calendar_ids {
            bytes = bytes.saturating_add(value.capacity());
        }
        for fixing in &meta.projected_fixings {
            bytes = bytes.saturating_add(fixing.series_id.capacity());
        }
        for parent in &meta.overnight_coupons {
            let rate = &parent.spec.rate_spec;
            bytes = bytes
                .saturating_add(shared_id(rate.index_id.as_str()))
                .saturating_add(shared_id(rate.forward_curve_id.as_str()))
                .saturating_add(shared_id(parent.spec.schedule.calendar_id.as_str()));
            if let Some(id) = &rate.fixing_calendar_id {
                bytes = bytes.saturating_add(shared_id(id.as_str()));
            }
        }
        let accruals = self
            .flows
            .iter()
            .filter_map(|flow| flow.get_accrual().as_ref())
            .chain(meta.overnight_coupons.iter().map(|coupon| &coupon.accrual));
        for accrual in accruals {
            // Its inline fields were charged with the row containing it.
            bytes = bytes.saturating_add(accrual.retained_bytes() - std::mem::size_of_val(accrual));
        }
        bytes
    }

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
        mut flows: Vec<CashFlow>,
        notional: Notional,
        day_count: DayCount,
        meta: CashFlowMeta,
    ) -> finstack_quant_core::Result<Self> {
        sort_flows_canonical(&mut flows);
        Self::from_sorted_flows(flows, notional, day_count, meta)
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

    pub(crate) fn normalize_public(mut self, as_of: Date) -> finstack_quant_core::Result<Self> {
        let mut pending_principal = Vec::new();
        if !self.meta.untracked_principal {
            self.notional.initial = self.closing_balance_before(as_of)?;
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
                        .with_principal(delta, date)
                        .build()?,
                    );
                }
            }
        }
        self.flows.retain(|flow| flow.get_date() >= as_of);
        self.flows.extend(pending_principal);
        // The remaining rows already resolve the contractual amortization.
        // An inception recipe cannot be reapplied to the rebased opening balance.
        self.notional.amort = AmortizationSpec::None;
        sort_flows_canonical(&mut self.flows);
        self.notional.validate()?;
        validate_dates(&self.flows, self.meta.issue_date)?;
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
    ///         .with_principal(Money::from((-100_000_i64, Currency::USD)), date)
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
}

fn validate_parts(
    flows: &[CashFlow],
    notional: &Notional,
    meta: &CashFlowMeta,
) -> finstack_quant_core::Result<()> {
    notional.validate_structure()?;

    if !flows.is_sorted_by_key(CashFlow::get_date) {
        return Err(finstack_quant_core::Error::Validation(
            "cashflow schedule flows must be sorted by date".into(),
        ));
    }
    if !meta.untracked_principal {
        super::balances::validate_balances(flows, notional.initial)?;
        validate_recorded_funding(flows, notional, meta.maturity)?;
    }
    validate_dates(flows, meta.issue_date)
}

/// Recorded schedules have principal movements but no original prepayment
/// policy or complete coupon grid. Check necessary funding bounds here and
/// leave installment-by-installment feasibility to the builder.
fn validate_recorded_funding(
    flows: &[CashFlow],
    notional: &Notional,
    maturity: Option<Date>,
) -> finstack_quant_core::Result<()> {
    // The opening balance is already included. Its cash exchange has zero
    // delta, while a draw from an initially empty facility has positive delta.
    let additions = flows.iter().filter_map(|flow| {
        let delta = flow.get_principal_delta()?;
        (delta.amount_decimal() > Decimal::ZERO).then_some((
            flow.get_balance_date()?,
            flow.get_kind(),
            delta,
        ))
    });
    if let AmortizationSpec::StepRemaining { schedule } = &notional.amort {
        // Settlement order may differ from economic order. Consume each
        // positive movement once, including draws on a step's effective date.
        let mut funding: Vec<_> = additions.collect();
        funding.sort_unstable_by_key(|&(date, _, _)| date);
        let mut remaining = funding.as_slice();
        let mut prior = notional.initial;
        for &(date, target) in schedule {
            let count = remaining.partition_point(|&(effective, _, _)| effective <= date);
            let (current, later) = remaining.split_at(count);
            let increases = current.iter().map(|&(_, _, amount)| amount);
            if target.amount_decimal() > prior.amount_decimal()
                && target.amount_decimal() > prior.checked_sum_exact(increases)?.amount_decimal()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "StepRemaining target exceeds recorded funding on {date}"
                )));
            }
            prior = target;
            remaining = later;
        }
        return Ok(());
    }
    let Some(target) = notional.amort.final_target() else {
        return Ok(());
    };
    if target.amount_decimal() <= notional.initial.amount_decimal() {
        return Ok(());
    }
    let end = notional.amort.window_bounds().1.or_else(|| {
        flows
            .iter()
            .filter(|flow| flow.get_kind().is_coupon() || flow.get_kind() == CFKind::Pik)
            .filter_map(|flow| flow.get_accrual().as_ref().map(|a| a.get_end()))
            .max()
            .or(maturity)
    });
    let funding = additions.filter_map(|(date, kind, delta)| {
        end.is_none_or(|d| date < d || (date == d && kind == CFKind::Pik))
            .then_some(delta)
    });
    let funded = notional.initial.checked_sum_exact(funding)?;
    if target.amount_decimal() > funded.amount_decimal() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "final_notional ({}) exceeds recorded funding ({})",
            target.amount_decimal(),
            funded.amount_decimal()
        )));
    }
    Ok(())
}

// Validated schedules are in payment order, so only the outer rows can
// precede issue or extend beyond the warning horizon.
fn validate_dates(flows: &[CashFlow], issue_date: Option<Date>) -> finstack_quant_core::Result<()> {
    let Some(issue) = issue_date else {
        return Ok(());
    };
    let horizon = issue.add_months(1200)?;
    if let Some(flow) = flows
        .iter()
        .take_while(|f| f.get_date() < issue)
        .find(|f| f.get_kind().is_coupon() || f.get_kind() == CFKind::Pik)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "interest-bearing cashflow ({:?}) dated {} is before issue date {issue}",
            flow.get_kind(),
            flow.get_date()
        )));
    }
    if flows.last().is_some_and(|flow| flow.get_date() > horizon) {
        let start = flows.partition_point(|flow| flow.get_date() <= horizon);
        for flow in &flows[start..] {
            tracing::warn!(
                flow_date = %flow.get_date(),
                issue_date = %issue,
                horizon_date = %horizon,
                "cashflow schedule contains a flow more than 100 years after issue date"
            );
        }
    }
    Ok(())
}
