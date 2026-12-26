//! Schedule parameter types for cashflow generation.

use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

/// Roll-date rule applied when generating schedule anchors.
///
/// Selects the core `ScheduleBuilder` date-generation mode.
///
/// # Variants
///
/// - **`None`**: plain tenor stepping from the schedule boundaries (default).
/// - **`Imm`**: the IMM roll convention (FpML `IMM`). Regular periods roll on
///   the third Wednesday of Mar/Jun/Sep/Dec at the schedule `frequency`, which
///   must be a whole number of quarters; the `stub` rule picks forward or
///   backward generation and short or long stubs, as in
///   `ScheduleBuilder::imm`. The contractual start and maturity are always
///   kept, so an off-cycle date becomes a stub period, and a schedule with no
///   IMM date strictly inside it is a single period.
///
/// There is no generic CDS grid: a CDS product selects its own named date
/// regime (record CALIBRATION-FRAMEWORK-007, O7).
///
/// An IMM roll grid cannot be combined with `end_of_month`. Third-Wednesday
/// IMM with ACT/ACT ICMA is rejected because the available ICMA reference
/// calculation requires nominal month-grid coupons.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::RollRule;
///
/// let rule = RollRule::default();
/// assert_eq!(rule, RollRule::None);
/// ```
///
/// # References
///
/// - `docs/REFERENCES.md#isda-cds-standard-model`
/// - CME IMM date rules (third Wednesday of the contract month)
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum RollRule {
    /// Plain tenor stepping from the schedule boundaries (no roll-date grid).
    #[default]
    None,
    /// Standard IMM dates: third Wednesday of Mar/Jun/Sep/Dec.
    Imm,
}

impl RollRule {
    /// Returns `true` for [`RollRule::None`].
    ///
    /// Used by serde to keep the default rule off the wire so existing
    /// payloads are unchanged.
    #[must_use]
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// Canonical schedule-generation parameters for coupons and periodic fees.
///
/// This type controls how accrual boundaries and payment dates are generated.
/// The fields describe schedule construction conventions, not discounting or
/// valuation conventions.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduleParams {
    /// Accrual and payment frequency used to generate the schedule boundaries.
    pub frequency: Tenor,
    /// Day-count convention used to convert each generated accrual period into a
    /// year fraction.
    pub day_count: DayCount,
    /// Business-day convention applied when rolling **payment dates** onto
    /// valid business days.
    ///
    /// Accrual boundaries are left unadjusted (bond/ICMA convention) unless
    /// [`Self::adjust_accrual_dates`] is `true`, in which case the same
    /// convention also rolls both accrual-period boundaries (swap/ISDA 2006
    /// §4.10 convention). Required: there is no default convention.
    pub business_day_convention: BusinessDayConvention,
    /// Holiday calendar identifier used together with `business_day_convention`.
    ///
    /// Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
    pub calendar_id: finstack_quant_core::types::CalendarId,
    /// Stub-handling rule used when the start/end dates do not fit an exact
    /// whole number of periods.
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Whether end-of-month rolling should be preserved when generating the
    /// schedule.
    ///
    /// Incompatible with explicit IMM roll rules. With ACT/ACT ICMA, the
    /// regular grid anchor must be month-end: maturity for front stubs, or
    /// start for back stubs and schedules without stubs. An irregular opposite
    /// endpoint remains supported.
    #[serde(default)]
    pub end_of_month: bool,
    /// Payment lag in business days after the adjusted accrual end date.
    #[serde(default)]
    pub payment_lag_days: i32,
    /// Whether accrual-period boundaries are business-day adjusted with
    /// `business_day_convention`.
    ///
    /// - `false` (default, bond convention): accrual periods run between the
    ///   unadjusted schedule anchors; only payment dates roll.
    /// - `true` (swap convention, ISDA 2006 §4.10 / ARRC SOFR conventions):
    ///   both accrual-period boundaries are rolled with `business_day_convention` before year
    ///   fractions and overnight observation windows are computed.
    ///
    /// Serialized only when `true`, so existing wire payloads are unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adjust_accrual_dates: bool,
    /// Roll-date rule for schedule anchors (plain or standard IMM grid).
    ///
    /// [`RollRule::None`] (default) keeps plain tenor stepping.
    /// [`RollRule::Imm`] rolls on IMM dates at `frequency` with `stub`;
    /// See [`RollRule`].
    ///
    /// Serialized only when not `None`, so existing wire payloads are
    /// unchanged.
    #[serde(default, skip_serializing_if = "RollRule::is_none")]
    pub roll_rule: RollRule,
}

impl ScheduleParams {
    /// Fail-fast validation of the schedule conventions.
    ///
    /// Checks that `calendar_id` resolves to a registered holiday calendar
    /// (or `"weekends_only"`) and that `payment_lag_days` is non-negative, so
    /// a typo in a calendar id surfaces at construction time instead of deep
    /// inside a schedule build.
    ///
    /// # Arguments
    ///
    /// None beyond `self`; every field of the parameters is inspected.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the calendar id
    /// is unknown or the payment lag is negative.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{RollRule, ScheduleParams};
    /// use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    ///
    /// let mut params = ScheduleParams {
    ///     frequency: Tenor::semi_annual(),
    ///     day_count: DayCount::Thirty360,
    ///     business_day_convention: BusinessDayConvention::Following,
    ///     calendar_id: "usny".into(),
    ///     stub: StubKind::ShortFront,
    ///     end_of_month: false,
    ///     payment_lag_days: 0,
    ///     adjust_accrual_dates: false,
    ///     roll_rule: RollRule::None,
    /// };
    /// assert!(params.validate().is_ok());
    /// params.calendar_id = "not-a-calendar".into();
    /// assert!(params.validate().is_err());
    /// ```
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::dates::calendar_by_id_strict(&self.calendar_id).map_err(|err| {
            finstack_quant_core::Error::Validation(format!(
                "unknown calendar_id '{}': {err}",
                self.calendar_id
            ))
        })?;
        if self.payment_lag_days < 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "payment_lag_days must be non-negative; got {}",
                self.payment_lag_days
            )));
        }
        Ok(())
    }
}
