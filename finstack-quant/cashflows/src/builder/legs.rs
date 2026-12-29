//! Compiled legs: the accrual grid every leg shares, and the terms each kind adds.

use super::date_generation::{
    CompiledPeriod, build_schedule_period, icma_coupon_period, icma_sliced_year_fraction,
};
use super::index_conventions::TermResetRule;
use super::periods::{SchedulePeriod, contractual_accrual, schedule_cashflow_accrual};
use super::rate_helpers::FloatingRateParams;
use super::specs::{CouponType, FeeAccrualBasis, FeeBase, FloatingRateSpec, ScheduleParams};
use super::{FloatingCouponEconomics, FloatingLegCompounding};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{
    Date, DayCount, DayCountContext, DayCountContextState, HolidayCalendar,
};
use rust_decimal::Decimal;

/// Accrual periods of one leg and the conventions that measure them.
#[derive(Clone)]
pub(crate) struct AccrualGrid {
    /// Nominal roll anchor of the whole window, shared by all its rate groups.
    pub(crate) anchor: Date,
    pub(crate) schedule: ScheduleParams,
    pub(crate) calendar: &'static dyn HolidayCalendar,
    pub(crate) periods: Vec<CompiledPeriod>,
    /// Adjusted accrual end of the instrument maturity period, if this leg has it.
    pub(crate) terminal_accrual_end: Option<Date>,
    /// Full term of the last period when an early end cut it short.
    pub(super) cut: Option<CutPeriod>,
}

/// The contractual form of a period that an early end cut short.
#[derive(Clone, Copy)]
pub(super) struct CutPeriod {
    pub(super) period: SchedulePeriod,
    /// Contractual [`AccrualGrid::terminal_accrual_end`].
    terminal_accrual_end: Option<Date>,
}

impl AccrualGrid {
    /// Stop the grid on `end`. The dates before it stay where the full term puts them.
    pub(super) fn end_early(&mut self, end: Date) -> Result<()> {
        let started = self
            .periods
            .partition_point(|entry| entry.period.unadjusted_start < end);
        self.periods.truncate(started);
        let terminal_accrual_end = self.terminal_accrual_end.take();
        if let Some(last) = self.periods.last_mut() {
            if last.period.unadjusted_end > end {
                self.cut = Some(CutPeriod {
                    period: last.period,
                    terminal_accrual_end,
                });
                last.period = build_schedule_period(
                    last.period.unadjusted_start,
                    end,
                    self.schedule.business_day_convention,
                    self.schedule.payment_lag_days,
                    self.calendar,
                    self.schedule.adjust_accrual_dates,
                )?;
                last.is_stub = true;
            }
            if last.period.unadjusted_end == end {
                self.terminal_accrual_end = Some(last.period.accrual_end);
            }
        }
        Ok(())
    }

    /// Day-count inputs for the part of `period` that ends on `end`.
    fn context(&self, period: &SchedulePeriod, end: Date) -> Result<DayCountContext<'static>> {
        let schedule = &self.schedule;
        // Regularity uses unadjusted dates (ISDA 2006 §4.16(c)); ICMA stubs use the
        // adjacent regular coupon.
        let coupon_period = if schedule.day_count == DayCount::Act365L {
            (period.accrual_start, period.accrual_end)
        } else {
            icma_coupon_period(
                period.unadjusted_start,
                period.unadjusted_end,
                schedule.frequency,
                schedule.stub,
                schedule.end_of_month,
                (schedule.day_count == DayCount::ActActIsma).then_some(self.anchor),
            )?
        };
        Ok(DayCountContext {
            calendar: Some(self.calendar),
            frequency: Some(schedule.frequency),
            bus_basis: None,
            coupon_period: Some(coupon_period),
            end_is_termination_date: Some(
                self.terminal_accrual_end == Some(end)
                    || self
                        .cut
                        .is_some_and(|cut| cut.terminal_accrual_end == Some(end)),
            ),
        })
    }

    /// Contractual year fraction of `[start, end)` within `period`.
    pub(crate) fn year_fraction(
        &self,
        period: &SchedulePeriod,
        start: Date,
        end: Date,
    ) -> Result<f64> {
        let context = self.context(period, end)?;
        if self.schedule.day_count == DayCount::ActActIsma {
            return icma_sliced_year_fraction(
                start,
                end,
                context,
                Some(self.schedule.end_of_month),
                Some(self.anchor),
            );
        }
        contractual_accrual(
            self.schedule.day_count,
            (period.accrual_start, period.accrual_end),
            start,
            end,
            context,
        )
    }

    /// Accrual metadata of `[start, end)` within `period`.
    pub(crate) fn accrual(
        &self,
        period: &SchedulePeriod,
        start: Date,
        end: Date,
        projected_index_rate: Option<f64>,
    ) -> Result<CashFlowAccrual> {
        let schedule = &self.schedule;
        let context = self.context(period, end)?;
        let context = DayCountContextState::new(
            Some(schedule.calendar_id.as_ref().to_owned()),
            matches!(schedule.day_count, DayCount::ActActIsma | DayCount::Act365L)
                .then_some(schedule.frequency),
            None,
            context.coupon_period,
            context.end_is_termination_date,
        )?;
        schedule_cashflow_accrual(
            start,
            end,
            schedule.day_count,
            projected_index_rate,
            context,
            self.anchor,
            schedule.end_of_month,
        )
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
    /// Spread, gearing and every contractual bound.
    pub(crate) rate_params: FloatingRateParams,
    /// Terms applied to a projected index rate. The projection of an overnight
    /// index has already applied its bounds.
    pub(crate) settlement: FloatingCouponEconomics,
    pub(crate) fixing_calendar: &'static dyn HolidayCalendar,
    pub(super) term_reset: TermResetRule,
    /// Contractual starts of separately observed simple term components.
    pub(crate) reset_starts: Option<std::sync::Arc<[Date]>>,
}

impl FloatingTerms {
    pub(super) fn new(
        spec: FloatingRateSpec,
        coupon_type: CouponType,
        fixing_calendar: &'static dyn HolidayCalendar,
        reset_starts: Option<std::sync::Arc<[Date]>>,
    ) -> Result<Self> {
        let rate_params = FloatingRateParams::try_from(&spec)?;
        let mut settled = rate_params.clone();
        if overnight_method(&spec).is_some() {
            settled.index_floor_bp = None;
            settled.index_cap_bp = None;
            settled.all_in_floor_bp = None;
            settled.all_in_cap_bp = None;
        }
        let (cash_fraction, pik_fraction) = coupon_type.split_parts()?;
        let term_reset =
            TermResetRule::resolve(&spec.index_id, Some(spec.get_fixing_calendar_id()?))?;
        Ok(Self {
            spec,
            rate_params,
            settlement: FloatingCouponEconomics {
                cash_fraction: cash_fraction.as_f64(),
                pik_fraction: pik_fraction.as_f64(),
                rate_params: settled,
            },
            fixing_calendar,
            term_reset,
            reset_starts,
        })
    }

    /// Compounding method of an overnight coupon, or `None` for a term coupon.
    pub(crate) fn overnight(&self) -> Option<FloatingLegCompounding> {
        overnight_method(&self.spec)
    }
}

fn overnight_method(spec: &FloatingRateSpec) -> Option<FloatingLegCompounding> {
    spec.compounding
        .filter(FloatingLegCompounding::is_overnight)
}

/// Periodic fee leg.
#[derive(Clone)]
pub(super) struct PeriodicFee {
    pub(super) grid: AccrualGrid,
    pub(super) base: FeeBase,
    pub(super) bp: Decimal,
    pub(super) accrual_basis: FeeAccrualBasis,
}
