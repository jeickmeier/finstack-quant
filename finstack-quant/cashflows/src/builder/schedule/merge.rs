//! Composition of compatible native event collections.
use super::types::{CashFlowSchedule, CashflowRepresentation};
use finstack_quant_core::{Error, Result};

/// Concatenate compatible untracked schedules in canonical payment order.
///
/// # Arguments
///
/// * `schedules` - One or more untracked contractual collections or uniformly
///   empty NoResidual collections with identical terms. Rows are never netted.
///
/// # Errors
///
/// Rejects empty input, tracked sources, specialized fixing histories, projected sources, and conflicting metadata.
pub fn merge_cashflow_schedules<I>(schedules: I) -> Result<CashFlowSchedule>
where
    I: IntoIterator<Item = CashFlowSchedule>,
{
    let mut inputs = schedules.into_iter();
    let first = inputs
        .next()
        .ok_or_else(|| Error::Validation("merge requires at least one schedule".into()))?;
    fn check(schedule: &CashFlowSchedule) -> Result<()> {
        schedule.validate()?;
        if schedule.get_opening().is_some()
            || schedule.get_meta().representation == CashflowRepresentation::Projected
            || schedule.get_meta().retained_fixings.is_some()
            || !schedule.get_meta().projected_fixings.is_empty()
        {
            return Err(Error::Validation(
                "merge requires untracked, nonprojected schedules".into(),
            ));
        }
        Ok(())
    }
    check(&first)?;
    let (mut flows, _, mut meta) = first.into_parts();
    for schedule in inputs {
        check(&schedule)?;
        let (more, _, other) = schedule.into_parts();
        if meta.representation != other.representation
            || meta.calendar_ids != other.calendar_ids
            || meta.issue_date != other.issue_date
            || meta.maturity != other.maturity
            || meta.commitment != other.commitment
        {
            return Err(Error::Validation("conflicting schedule metadata".into()));
        }
        flows.extend(more);
        meta.overnight_coupons.extend(other.overnight_coupons);
        meta.coupon_calculations.extend(other.coupon_calculations);
    }
    CashFlowSchedule::from_flows(flows, None, meta)
}

impl CashFlowSchedule {
    /// Sum cash settlements by Gregorian payment year and native currency.
    ///
    /// The complete source is validated before removing PIK capitalizations
    /// and defaulted-notional write-downs. Principal cash includes draws and
    /// exchanges, while other cash includes fees, coupons and recoveries.
    /// No cutoff, FX conversion or discounting is applied.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid schedule or a total that exceeds
    /// the Money range or loses a minor unit.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
    /// };
    /// use finstack_quant_core::{currency::Currency, dates::Date, money::Money};
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(
    ///         Money::from((1_000_000_i64, Currency::USD)),
    ///         Date::from_calendar_date(2025, Month::January, 15)?, Date::from_calendar_date(2025, Month::January, 15)?,
    ///         Date::from_calendar_date(2026, Month::January, 15)?,
    ///     )?
    ///     .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)?
    ///     .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)?
    ///     .fixed_cf(FixedCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         rate: dec!(0.05),
    ///         schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
    ///             frequency: Tenor::semi_annual(),
    ///             day_count: DayCount::Thirty360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: Some("weekends_only".into()),
    ///             stub: StubKind::ShortFront,
    ///             grid: finstack_quant_core::dates::GridMode::Natural,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///         }).expect("valid schedule conventions"),
    ///     })?
    ///     .build(None, None)?;
    /// let ladder = schedule.calendar_year_ladder()?;
    /// assert_eq!(ladder.first().map(|row| row.get_year()), Some(2025));
    /// # Ok(())
    /// # }
    /// ```
    pub fn calendar_year_ladder(
        &self,
    ) -> finstack_quant_core::Result<crate::aggregation::CalendarYearLadder> {
        self.validate()?;
        crate::aggregation::calendar_year_ladder(
            self.get_flows()
                .iter()
                .filter(|flow| flow.get_kind().is_cash_settlement()),
        )
    }
}
