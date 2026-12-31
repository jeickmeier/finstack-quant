//! Explicit schedule conventions shared by coupons, fees and the period builder.

use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, GridMode, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::types::CalendarId;
use finstack_quant_core::{Error, Result};

/// Complete contractual inputs checked by [`ScheduleParams::new`].
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct ScheduleParamsInput {
    /// Positive interval between nominal coupons.
    pub frequency: Tenor,
    /// Contractual basis for coupon year fractions.
    pub day_count: DayCount,
    /// Adjustment applied to payment dates and, if selected, accrual dates.
    pub business_day_convention: BusinessDayConvention,
    /// Registered schedule calendar. Required for adjustments, positive payment lags and Bus/252.
    pub calendar_id: Option<CalendarId>,
    /// Which endpoint may depart from a regular grid and how to handle the stub.
    pub stub: StubKind,
    /// Natural tenor, calendar month-end or quarterly IMM roll.
    pub grid: GridMode,
    /// Nonnegative business days added after payment adjustment. Defaults to zero on the wire.
    #[serde(default)]
    pub payment_lag_days: i32,
    /// Apply the payment adjustment rule to each shared accrual boundary.
    pub adjust_accrual_dates: bool,
}

/// Validated contractual schedule conventions for coupons and periodic fees.
#[derive(serde::Serialize, Debug, Clone, schemars::JsonSchema)]
#[schemars(transparent)]
pub struct ScheduleParams(ScheduleParamsInput);

impl<'de> serde::Deserialize<'de> for ScheduleParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        Self::new(ScheduleParamsInput::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

pub(in crate::builder) fn validate_controls(
    frequency: Tenor,
    day_count: DayCount,
    grid: GridMode,
    business_day_convention: BusinessDayConvention,
    calendar_id: Option<&str>,
    payment_lag_days: i32,
) -> Result<()> {
    if payment_lag_days < 0 {
        return Err(Error::Validation(format!(
            "payment_lag_days must be non-negative; got {payment_lag_days}"
        )));
    }
    if let Some(id) = calendar_id {
        calendar_by_id_strict(id)
            .map_err(|err| Error::Validation(format!("unknown calendar_id '{id}': {err}")))?;
    } else if business_day_convention != BusinessDayConvention::Unadjusted
        || payment_lag_days > 0
        || day_count == DayCount::Bus252
    {
        return Err(Error::Validation(
            "calendar_id is required for payment lag, business-day adjustment or Bus/252".into(),
        ));
    }
    let months = frequency.months();
    if grid == GridMode::EndOfMonth && months.is_none() {
        return Err(Error::Validation(
            "an end-of-month grid requires a month or year frequency".into(),
        ));
    }
    if grid == GridMode::QuarterlyImm && !months.is_some_and(|m| m.is_multiple_of(3)) {
        return Err(Error::Validation(
            "IMM grids require a quarterly-multiple coupon frequency".into(),
        ));
    }
    if day_count == DayCount::ActActIsma && !matches!(months, Some(1 | 2 | 3 | 4 | 6 | 12)) {
        return Err(
            finstack_quant_core::InputError::ActActIsmaUnsupportedFrequency {
                frequency: frequency.to_string(),
            }
            .into(),
        );
    }
    Ok(())
}

impl ScheduleParams {
    /// Check all schedule conventions independent of contract dates.
    ///
    /// # Arguments
    ///
    /// * `input` - Complete coupon conventions including grid, stub, calendar and adjustment choices.
    pub fn new(input: ScheduleParamsInput) -> Result<Self> {
        let schedule = Self(input);
        schedule.validate()?;
        Ok(schedule)
    }

    /// Replace the conventions atomically after validating all edits.
    ///
    /// # Arguments
    ///
    /// * `edit` - Changes applied to a detached copy. Invalid changes leave the original unchanged.
    pub fn update(&mut self, edit: impl FnOnce(&mut ScheduleParamsInput)) -> Result<()> {
        let mut next = self.0.clone();
        edit(&mut next);
        *self = Self::new(next)?;
        Ok(())
    }

    /// Select the stub policy. The grid checks the corresponding anchor when dates are supplied.
    ///
    /// # Arguments
    ///
    /// * `stub` - Endpoint and length of the permitted irregular coupon.
    pub fn set_stub(&mut self, stub: StubKind) {
        self.0.stub = stub;
    }

    /// Return an independent copy for constructing a related schedule.
    pub fn get_input(&self) -> ScheduleParamsInput {
        self.0.clone()
    }
    /// Nominal coupon interval.
    pub fn get_frequency(&self) -> Tenor {
        self.0.frequency
    }
    /// Coupon accrual basis.
    pub fn get_day_count(&self) -> DayCount {
        self.0.day_count
    }
    /// Payment adjustment convention.
    pub fn get_business_day_convention(&self) -> BusinessDayConvention {
        self.0.business_day_convention
    }
    /// Calendar identifier selected for payments and accrual.
    pub fn get_calendar_id(&self) -> Option<&CalendarId> {
        self.0.calendar_id.as_ref()
    }
    /// Contractual stub handling.
    pub fn get_stub(&self) -> StubKind {
        self.0.stub
    }
    /// Contractual grid and roll convention.
    pub fn get_grid(&self) -> GridMode {
        self.0.grid
    }
    /// Extra business days after the adjusted payment date.
    pub fn get_payment_lag_days(&self) -> i32 {
        self.0.payment_lag_days
    }
    /// Whether payment adjustments also apply to accrual dates.
    pub fn get_adjust_accrual_dates(&self) -> bool {
        self.0.adjust_accrual_dates
    }

    /// Check the frequency, calendar roles and lag without building a date grid.
    pub fn validate(&self) -> Result<()> {
        validate_controls(
            self.0.frequency,
            self.0.day_count,
            self.0.grid,
            self.0.business_day_convention,
            self.0.calendar_id.as_ref().map(CalendarId::as_str),
            self.0.payment_lag_days,
        )
    }
}
