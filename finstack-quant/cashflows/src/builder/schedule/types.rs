//! [`CashFlowSchedule`], [`CashFlowMeta`], and primary schedule operations.

use super::ordering::*;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

/// Principal immediately before all modeled movements on the opening date.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    /// First day of modeled activity, including movements on this date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    pub opening_date: Date,
    /// Exact nonnegative opening principal in the tracked currency.
    pub balance: Money,
    /// Last economic date covered by the supplied history, inclusive.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    pub through_date: Date,
}

/// Meaning of the emitted schedule relative to pricing and waterfall policy.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CashflowRepresentation {
    /// Fixed or contractually scheduled dated cash amounts.
    Contractual,
    /// Current-market or model-projected dated cash amounts.
    Projected,
    /// The owner explicitly asserts an empty represented event scope.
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
    /// Frozen observed and projected inputs used by this coupon.
    pub observations: Vec<crate::builder::OvernightFixing>,
}

/// Metadata shared by an entire cashflow schedule.
///
/// Carries the representation tag, the issue and maturity dates, projected
/// fixings for time rolls, and two informational fields (`calendar_ids`,
/// `commitment`) that no Rust engine reads.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowMeta {
    /// Owner-resolved coupon parents, preserving source identity across payment splits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coupon_calculations: Vec<crate::builder::CouponCalculation>,
    /// Original overnight parents used to replay earned interest at an exercise cutoff.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overnight_coupons: Vec<OvernightCoupon>,
    /// Raw index observations used by projected floating coupons, before spread,
    /// gearing, caps and floors; retained for deterministic time-roll fixings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projected_fixings: Vec<crate::fixings::ProjectedFixing>,
    /// Exact history used by a single-index schedule that has no ordinary coupon parents.
    /// Prior hypothetical rows retain their model provenance separately from actual rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_fixings: Option<finstack_quant_core::market_data::scalars::ScalarTimeSeries>,
    /// Meaning of the schedule relative to waterfall policy.
    pub representation: CashflowRepresentation,
    /// Holiday calendar IDs used for schedule adjustments.
    ///
    /// Informational: carried through merge and host views, but no Rust
    /// engine reads it; accrual uses each flow's `accrual.calendar_id`.
    #[serde(default)]
    pub calendar_ids: Vec<String>,
    /// Total facility commitment for revolving and delayed-draw facilities;
    /// `None` for instruments without one.
    ///
    /// Informational: carried through merge and host views, but no Rust
    /// engine reads it.
    pub commitment: Option<Money>,
    /// Issue date of the instrument.
    ///
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub issue_date: Option<Date>,
    /// Contractual maturity date, distinct from an adjusted final payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub maturity: Option<Date>,
}

impl CashFlowMeta {
    /// Declare what the source represents, without additional observations or terms.
    ///
    /// # Arguments
    ///
    /// * `representation` - Owner assertion about the complete event scope, independent of payment cutoff.
    pub fn new(representation: CashflowRepresentation) -> Self {
        Self {
            coupon_calculations: Vec::new(),
            representation,
            calendar_ids: Vec::new(),
            commitment: None,
            issue_date: None,
            maturity: None,
            projected_fixings: Vec::new(),
            retained_fixings: None,
            overnight_coupons: Vec::new(),
        }
    }
}

/// Immutable classified events, their source context and optional principal history.
///
/// Both construction and deserialization go through [`Self::from_flows`].
/// Keeping the fields private preserves schedule validation for all readers.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowSchedule {
    flows: Vec<CashFlow>,
    opening: Option<Opening>,
    meta: CashFlowMeta,
}

impl<'de> serde::Deserialize<'de> for CashFlowSchedule {
    /// Restore classified rows and verify the declared principal account.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Canonical schedule object containing the complete row set.
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ScheduleInput {
            flows: Vec<CashFlow>,
            opening: Option<Opening>,
            meta: CashFlowMeta,
        }
        let input = ScheduleInput::deserialize(deserializer)?;
        Self::from_flows(input.flows, input.opening, input.meta).map_err(serde::de::Error::custom)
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
        let meta = &self.meta;
        let mut bytes = size_of::<Self>()
            .saturating_add(storage(&self.flows))
            .saturating_add(storage(&meta.calendar_ids))
            .saturating_add(storage(&meta.projected_fixings))
            .saturating_add(storage(&meta.overnight_coupons))
            .saturating_add(storage(&meta.coupon_calculations));
        for parent in &meta.coupon_calculations {
            bytes = bytes.saturating_add(
                parent
                    .retained_bytes()
                    .saturating_sub(std::mem::size_of_val(parent)),
            );
        }
        for value in &meta.calendar_ids {
            bytes = bytes.saturating_add(value.capacity());
        }
        for fixing in &meta.projected_fixings {
            bytes = bytes.saturating_add(fixing.index_id().len() + fixing.source().len());
        }
        if let Some(series) = &meta.retained_fixings {
            // ScalarTimeSeries owns two boxed columns and an Arc of model records.
            bytes = bytes
                .saturating_add(shared_id(series.id().as_str()))
                .saturating_add(
                    series
                        .len()
                        .saturating_mul(size_of::<i32>() + size_of::<f64>()),
                )
                .saturating_add(2 * size_of::<usize>())
                .saturating_add(std::mem::size_of_val(series.model_fixings()));
            if let Some(authority) = series.authority() {
                bytes = bytes
                    .saturating_add(authority.source.capacity())
                    .saturating_add(authority.version.capacity())
                    .saturating_add(authority.basis.capacity());
            }
            for model in series.model_fixings() {
                bytes = bytes
                    .saturating_add(shared_id(model.index_id()))
                    .saturating_add(model.source().len());
            }
        }
        for parent in &meta.overnight_coupons {
            for model in parent
                .observations
                .iter()
                .filter_map(|row| row.model.as_ref())
            {
                bytes = bytes
                    .saturating_add(shared_id(model.index_id()))
                    .saturating_add(model.source().len());
            }
            let rate = &parent.spec.rate_spec;
            bytes = bytes
                .saturating_add(storage(&parent.observations))
                .saturating_add(shared_id(rate.index_id.as_str()))
                .saturating_add(
                    rate.forward_curve_id
                        .as_ref()
                        .map_or(0, |id| shared_id(id.as_str())),
                )
                .saturating_add(
                    parent
                        .spec
                        .schedule
                        .get_calendar_id()
                        .map_or(0, |id| shared_id(id.as_str())),
                );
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

    /// Publish a complete schedule in deterministic payment order.
    ///
    /// # Arguments
    ///
    /// * `flows` - All classified rows, including past and noncash events. Duplicates are retained.
    /// * `opening` - Exact pre-movement stock and inclusive economic coverage, or `None`
    ///   for native events without a principal account.
    /// * `meta` - Owner-declared representation, contract terms and source context.
    ///
    /// # Errors
    ///
    /// Rejects invalid rows, inconsistent metadata or an invalid tracked closing balance.
    pub fn from_flows(
        mut flows: Vec<CashFlow>,
        opening: Option<Opening>,
        mut meta: CashFlowMeta,
    ) -> Result<Self> {
        flows.sort_by(compare_flows);
        meta.calendar_ids.sort();
        meta.calendar_ids.dedup();
        let schedule = Self {
            flows,
            opening,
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

    /// Return the pre-movement stock and its coverage, if this source tracks principal.
    #[must_use]
    pub fn get_opening(&self) -> Option<&Opening> {
        self.opening.as_ref()
    }

    /// Return schedule-level metadata.
    #[must_use]
    pub fn get_meta(&self) -> &CashFlowMeta {
        &self.meta
    }

    /// Split the schedule into the inputs of [`Self::from_flows`].
    ///
    /// Edit any part and pass all three back to `from_flows`, which sorts and
    /// validates the replacement.
    #[must_use]
    pub fn into_parts(self) -> (Vec<CashFlow>, Option<Opening>, CashFlowMeta) {
        (self.flows, self.opening, self.meta)
    }

    /// Start a cashflow builder.
    ///
    /// # Example
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
    /// };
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
    ///     schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
    ///         frequency: Tenor::semi_annual(),
    ///         day_count: DayCount::Thirty360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: Some("weekends_only".into()),
    ///         stub: StubKind::ShortFront,
    ///         grid: finstack_quant_core::dates::GridMode::Natural,
    ///         payment_lag_days: 0,
    ///         adjust_accrual_dates: false,
    ///     }).expect("valid schedule conventions"),
    /// };
    ///
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(notional, issue, issue, maturity)?
    ///     .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)?
    ///     .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)?
    ///     .fixed_cf(spec)?
    ///     .build(None, None)?;
    /// # let _ = schedule;
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn builder() -> super::super::CashFlowBuilder {
        super::super::CashFlowBuilder::default()
    }

    /// Returns the list of dates for all flows in schedule order.
    pub fn dates(&self) -> Vec<Date> {
        self.flows.iter().map(|cf| cf.get_date()).collect()
    }

    /// Check complete row order, source declarations and exact economic closing stock.
    ///
    /// # Errors
    ///
    /// Rejects an invalid row, metadata conflict, uncovered movement, currency mismatch,
    /// or a negative or unrepresentable closing balance.
    pub fn validate(&self) -> Result<()> {
        if !self.flows.is_sorted_by(|a, b| compare_flows(a, b).is_le()) {
            return Err(Error::Validation("noncanonical cashflow order".into()));
        }
        for row in &self.flows {
            row.validate()?;
        }
        if self.meta.representation == CashflowRepresentation::NoResidual
            && (!self.flows.is_empty()
                || !self.meta.coupon_calculations.is_empty()
                || !self.meta.overnight_coupons.is_empty()
                || self.meta.retained_fixings.is_some()
                || !self.meta.projected_fixings.is_empty())
        {
            return Err(Error::Validation(
                "NoResidual requires an empty event scope".into(),
            ));
        }
        if self
            .meta
            .commitment
            .is_some_and(|m| m.amount_decimal().is_sign_negative())
        {
            return Err(Error::Validation("commitment must be nonnegative".into()));
        }
        if self
            .meta
            .calendar_ids
            .iter()
            .any(|id| id.is_empty() || id.trim() != id)
        {
            return Err(Error::Validation(
                "calendar identifiers must be nonempty and trimmed".into(),
            ));
        }
        if self
            .meta
            .issue_date
            .zip(self.meta.maturity)
            .is_some_and(|(issue, end)| issue > end)
        {
            return Err(Error::Validation(
                "issue date exceeds contractual maturity".into(),
            ));
        }
        // Independently earned term coupons settling together must cover
        // their original quotation clock once, in contractual order.
        let mut pending = None;
        for parent in &self.meta.coupon_calculations {
            parent.validate()?;
            let Some(clock) = parent.accrual.get_coupon_period() else {
                if pending.is_some() {
                    return Err(Error::Validation("incomplete term payment period".into()));
                }
                continue;
            };
            let identity = (clock, parent.payment_date, parent.total.currency());
            let start = parent.accrual.get_start();
            if parent.term.is_none()
                || clock.get_projected_index_rate().is_some()
                || pending.unwrap_or((identity, clock.get_start())) != (identity, start)
            {
                return Err(Error::Validation("inconsistent term payment period".into()));
            }
            let end = parent.accrual.get_end();
            pending = (end != clock.get_end()).then_some((identity, end));
        }
        if pending.is_some() {
            return Err(Error::Validation("incomplete term payment period".into()));
        }
        for parent in &self.meta.overnight_coupons {
            parent.validate()?;
        }
        let mut seen = std::collections::BTreeMap::new();
        for fixing in &self.meta.projected_fixings {
            if let Some(previous) = seen.insert((fixing.index_id(), fixing.date()), fixing)
                && previous != fixing
            {
                return Err(Error::Validation("conflicting projected fixings".into()));
            }
        }
        if let Some(series) = &self.meta.retained_fixings {
            use finstack_quant_core::market_data::fixings::{
                FIXING_PREFIX, validate_fixing_index_id,
            };
            let id = series
                .id()
                .as_str()
                .strip_prefix(FIXING_PREFIX)
                .ok_or_else(|| {
                    Error::Validation("retained history requires a fixing series".into())
                })?;
            validate_fixing_index_id(id)?;
            if series.is_empty()
                || series
                    .observations()
                    .iter()
                    .any(|(date, _)| seen.contains_key(&(id, *date)))
            {
                return Err(Error::Validation(
                    "empty or overlapping retained fixing history".into(),
                ));
            }
        }
        if let Some(opening) = self.opening {
            super::balances::replay(&self.flows, opening, |_, _| {})?;
        }
        Ok(())
    }

    /// Iterate the original classified coupon rows in payment order.
    pub fn coupons(&self) -> impl Iterator<Item = &CashFlow> {
        self.flows.iter().filter(|cf| cf.get_kind().is_coupon())
    }

    /// Match each ledger row to its original coupon calculation, in row order.
    ///
    /// Each entry is the index into the schedule metadata's coupon calculations
    /// for cash, generated PIK or deferral. Other events, including independently
    /// supplied principal movements, have no index. Standalone schedules without
    /// calculation metadata return only absent indices. Identical settlements
    /// retain their original stable order.
    ///
    /// # Errors
    ///
    /// Rejects missing or inconsistent coupon rows when calculations are present.
    pub fn get_coupon_parent_indices(&self) -> Result<Vec<Option<usize>>> {
        let mut indices = vec![None; self.flows.len()];
        if self.meta.coupon_calculations.is_empty() {
            return Ok(indices);
        }
        let mut rows = Vec::new();
        for (index, parent) in self.meta.coupon_calculations.iter().enumerate() {
            for row in [
                parent.cash_row()?,
                parent.pik_row()?,
                parent.deferral_row()?,
            ]
            .into_iter()
            .flatten()
            {
                rows.push((index, row));
            }
        }
        rows.sort_by(|(_, a), (_, b)| compare_flows(a, b));
        let mut expected = rows.into_iter().peekable();
        for (ordinal, flow) in self.flows.iter().enumerate() {
            if expected
                .peek()
                .is_some_and(|(_, row)| compare_flows(flow, row).is_eq())
            {
                indices[ordinal] = expected.next().map(|(index, _)| index);
            } else if flow.get_kind().is_coupon() {
                return Err(Error::Validation(
                    "cash settlement disagrees with original coupon".into(),
                ));
            }
        }
        if expected.next().is_some() {
            return Err(Error::Validation(
                "cash coupon ledger is missing original parents or settlements".into(),
            ));
        }
        Ok(indices)
    }

    /// Select the classified settlement rows, keeping each row's original context.
    ///
    /// # Arguments
    ///
    /// * `cutoff` - Earliest payment date, independent of economic and observation dates.
    /// * `include_cutoff` - Keep payments on `cutoff` when true, otherwise require a later date.
    ///
    /// # Errors
    ///
    /// Validates the complete schedule before selecting any payment rows.
    pub fn settlement_rows(
        &self,
        cutoff: Date,
        include_cutoff: bool,
    ) -> Result<impl Iterator<Item = &CashFlow>> {
        self.validate()?;
        Ok(self.flows.iter().filter(move |flow| {
            flow.get_kind().is_cash_settlement()
                && (flow.get_date() > cutoff || (include_cutoff && flow.get_date() == cutoff))
        }))
    }

    /// Return native settlement cash in schedule order, preserving zeros and duplicates.
    ///
    /// # Arguments
    ///
    /// * `cutoff` - Lower bound on payment dates, independent of economic and observation dates.
    /// * `include_cutoff` - Include payments exactly on the cutoff when true.
    ///
    /// # Errors
    ///
    /// Propagates validation failures for the entire schedule before selecting cash.
    pub fn get_settlements(
        &self,
        cutoff: Date,
        include_cutoff: bool,
    ) -> Result<Vec<(Date, Money)>> {
        Ok(self
            .settlement_rows(cutoff, include_cutoff)?
            .map(|flow| (flow.get_date(), flow.get_amount()))
            .collect())
    }
}
