//! Compiled legs: the accrual grid every leg shares, and the terms each kind adds.

use super::FloatingLegCompounding;
use super::date_generation::CompiledPeriod;
use super::periods::{SchedulePeriod, period_accrual};
use super::rate_helpers::RateControls;
use super::specs::{CouponType, FeeAccrualBasis, FeeBase, FloatingRateSpec, ScheduleParams};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{Date, HolidayCalendar};
use rust_decimal::Decimal;

/// Accrual periods of one leg and the conventions that measure them.
#[derive(Clone)]
pub(crate) struct AccrualGrid {
    /// Nominal roll anchor of the whole window, shared by all its rate groups.
    pub(crate) anchor: Date,
    pub(crate) schedule: ScheduleParams,
    pub(crate) calendar: Option<&'static dyn HolidayCalendar>,
    pub(crate) periods: Vec<CompiledPeriod>,
    /// Full term of the last period when an early end cut it short.
    pub(super) cut: Option<CutPeriod>,
}

/// The contractual form of a period that an early end cut short.
#[derive(Clone, Copy)]
pub(super) struct CutPeriod {
    pub(super) period: SchedulePeriod,
}

impl AccrualGrid {
    /// Stop the grid on `end`. The dates before it stay where the full term puts them.
    pub(super) fn end_early(&mut self, end: Date) -> Result<()> {
        let started = self
            .periods
            .partition_point(|entry| entry.period.unadjusted_start < end);
        self.periods.truncate(started);

        if let Some(last) = self.periods.last_mut()
            && last.period.unadjusted_end > end
        {
            self.cut = Some(CutPeriod {
                period: last.period,
            });
            last.period = last.period.cut(
                end,
                self.schedule.get_business_day_convention(),
                self.schedule.get_payment_lag_days(),
                self.schedule.get_adjust_accrual_dates(),
            )?;
            last.is_stub = true;
        }
        Ok(())
    }

    /// Contractual year fraction of `[start, end)` within `period`.
    pub(crate) fn year_fraction(
        &self,
        period: &SchedulePeriod,
        start: Date,
        end: Date,
    ) -> Result<f64> {
        period_accrual(period, start, end)
    }

    /// Accrual metadata of `[start, end)` within `period`.
    pub(crate) fn accrual(
        &self,
        period: &SchedulePeriod,
        start: Date,
        end: Date,
        projected_index_rate: Option<f64>,
    ) -> Result<CashFlowAccrual> {
        period.accrual(start, end, projected_index_rate)
    }
}

/// Coupon periods that share one rate and one cash/PIK split. The legs of a plan
/// run in date order and join up, so at most one coupon ends on any date.
#[derive(Clone)]
pub(crate) struct CouponLeg {
    pub(crate) grid: AccrualGrid,
    pub(crate) coupon_type: CouponType,
    pub(crate) rate: CouponRate,
}

/// Contractual rate of a coupon leg.
#[derive(Clone)]
pub(crate) enum CouponRate {
    /// Annual decimal rate.
    Fixed(Decimal),
    Floating(Box<FloatingTerms>),
}

/// Rate terms of a floating coupon leg.
#[derive(Clone)]
pub(crate) struct FloatingTerms {
    pub(crate) spec: FloatingRateSpec,
    /// Publication adjustment selected by the product after the contractual lag.
    pub(crate) fixing_convention: Option<finstack_quant_core::dates::BusinessDayConvention>,
    /// Product-resolved earning dates when several term coupons settle together.
    pub(crate) observation_starts: std::sync::Arc<[Date]>,
    /// Spread, gearing and every contractual bound.
    pub(crate) rate_params: RateControls,
    pub(crate) fixing_calendar: &'static dyn HolidayCalendar,
}

impl FloatingTerms {
    pub(super) fn new(
        spec: FloatingRateSpec,
        fixing_calendar: &'static dyn HolidayCalendar,
    ) -> Result<Self> {
        let rate_params = RateControls::try_from(&spec)?;
        Ok(Self {
            spec,
            fixing_convention: None,
            observation_starts: Default::default(),
            rate_params,
            fixing_calendar,
        })
    }

    /// Compounding method of an overnight coupon, or `None` for a term coupon.
    pub(crate) fn overnight(&self) -> Option<FloatingLegCompounding> {
        self.spec
            .compounding
            .is_overnight()
            .then_some(self.spec.compounding)
    }
}

/// Periodic fee leg.
#[derive(Clone)]
pub(super) struct PeriodicFee {
    pub(super) grid: AccrualGrid,
    pub(super) base: FeeBase,
    pub(super) bp: Decimal,
    pub(super) accrual_basis: FeeAccrualBasis,
}
