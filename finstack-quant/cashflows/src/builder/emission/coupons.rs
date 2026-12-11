//! Coupon cashflow emission (fixed and floating).

use crate::builder::FloatingLegCompounding;
use crate::builder::orchestrator::BuildState;
use crate::builder::pipeline::{
    CachedFloatComponent, CachedFloatPeriod, CachedFloatProjections, CouponEmitCtx,
    ResolvedFloatPair, ScheduleCursor,
};
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::builder::floating_replay::settle_floating_rate_amount;
use crate::builder::overnight::{
    MultiSegmentOvernightInput, OvernightObservationSchedule, OvernightRateConstraints,
    OvernightRateResolver, overnight_day_count_basis, project_multisegment_overnight,
    project_single_overnight_period,
};
#[cfg(test)]
use crate::builder::rate_helpers::project_overnight_rate;
use crate::builder::rate_helpers::{observed_published_fixing, project_index_rate};
use crate::builder::{FloatingCouponEconomics, FloatingRateObservation, SchedulePeriod};

use crate::builder::compiler::{FixedSchedule, FloatSchedule};
use crate::builder::periods::compute_reset_date;
use finstack_quant_core::decimal::f64_to_decimal;

/// Add a PIK cashflow if the amount is strictly positive.
///
/// # Errors
///
/// Returns `Error::Validation` when `pik_amt` is negative. A negative PIK
/// coupon (negative all-in rate on a PIK/split leg) would have to *reduce*
/// the outstanding balance; that de-capitalization policy is not modeled, so
/// it fails loudly instead of being silently dropped. Configure an
/// `all_in_floor_bp` of zero (or pay cash) for negative-rate PIK structures.
fn add_pik_flow_if_nonzero(
    flows: &mut Vec<CashFlow>,
    date: Date,
    pik_amt: Decimal,
    ccy: Currency,
    rate: Option<f64>,
    accrual_factor: f64,
    accrual: CashFlowAccrual,
) -> finstack_quant_core::Result<()> {
    if pik_amt < Decimal::ZERO {
        return Err(finstack_quant_core::Error::Validation(format!(
            "negative PIK coupon amount {pik_amt} on {date}: de-capitalizing PIK is not \
             supported; floor the all-in rate at zero or use a cash coupon"
        )));
    }
    if pik_amt > Decimal::ZERO {
        // The capitalized amount is an explicit balance increase
        // (record CORE-CONVENTIONS-015 #4).
        flows.push(
            // PIK is a noncash balance event: zero cash, explicit capitalization
            // (record CORE-CONVENTIONS-015 #1, #4).
            CashFlowParams::new(
                date,
                None,
                Money::zero(ccy),
                CFKind::Pik,
                accrual_factor,
                rate,
            )
            .with_principal_delta(Money::from_decimal(pik_amt, ccy))
            .with_principal_date(date)
            .with_accrual(accrual)
            .build()?,
        );
    }
    Ok(())
}

/// Resolve the exact released overnight quote, or project its full index value interval.
#[cfg(test)]
fn observed_overnight_rate(
    interval: (Date, Date),
    day_count_basis: f64,
    fwd: Option<&ForwardCurve>,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> finstack_quant_core::Result<f64> {
    let (value_date, maturity) = interval;
    let publication = crate::builder::rate_publication_date(index_id, value_date)?;
    if let Some(fixing) = observed_published_fixing(
        value_date,
        publication,
        fixings,
        index_id,
        as_of,
        published_today,
    )? {
        return Ok(fixing);
    }
    let curve = fwd.ok_or_else(|| InputError::NotFound {
        id: format!("forward curve for unpublished {index_id} observation on {value_date}"),
    })?;
    project_overnight_rate(curve, value_date, maturity, day_count_basis)
}

/// Split a contractual Decimal coupon total into `(cash, pik)` legs with the
/// PIK posted to representable stock. Split coupons settle the exact cash remainder.
fn split_cash_pik_decimal(
    total: Decimal,
    cash_fraction: Decimal,
    pik_fraction: Decimal,
    context: &str,
    stock: &mut Money,
) -> finstack_quant_core::Result<(Decimal, Decimal)> {
    let cash = if pik_fraction.is_zero() {
        total
    } else if cash_fraction.is_zero() {
        Decimal::ZERO
    } else {
        total.checked_mul(cash_fraction).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "{context} cash coupon amount exceeds the supported decimal range"
            ))
        })?
    };
    let pik = if pik_fraction.is_zero() {
        Decimal::ZERO
    } else if cash_fraction.is_zero() {
        total
    } else {
        total.checked_sub(cash).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "{context} PIK coupon amount exceeds the supported decimal range"
            ))
        })?
    };
    if pik.is_zero() {
        return Ok((cash, pik));
    }
    let ccy = stock.currency();
    let (closing, posted) = super::post_modelled_principal(*stock, Money::from_decimal(pik, ccy))?;
    *stock = closing;
    let cash = if !cash_fraction.is_zero() && posted.amount_decimal() != pik {
        let residual = Money::from_decimal(total, ccy)
            .checked_sum_exact([posted.checked_neg()])?
            .amount_decimal();
        if !total.is_zero()
            && (residual.is_zero() || residual.is_sign_negative() != total.is_sign_negative())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} split cannot preserve the cash coupon's sign at the capitalized stock's precision"
            )));
        }
        residual
    } else {
        cash
    };
    Ok((cash, posted.amount_decimal()))
}

/// Summary of coupons emitted for one accrual boundary `d`.
///
/// Consumed by [`super::emit_amortization_on`] for level-payment amortization
/// (including negative-amortization capping on `FixedPaymentNegativeAmort`).
#[derive(Debug, Clone, Default)]
pub(crate) struct PeriodCouponSummary {
    /// Total cash interest emitted across all legs on `d`.
    pub(crate) cash_interest: Decimal,
    /// Total PIK interest capitalized across all legs on `d`.
    pub(crate) pik_interest: Decimal,
    /// Indices in `BuildState::flows` of the cash coupon flows emitted on `d`.
    pub(crate) cash_flow_indices: Vec<usize>,
    /// Effective annual rate of the coupon period ending on `d`, if any.
    pub(crate) effective_rate: Option<f64>,
    /// Accrual factor of the coupon period ending on `d`, if any.
    pub(crate) year_fraction: Option<f64>,
    /// Contractual accrual metadata of the last complete coupon ending on `d`.
    pub(crate) last_accrual: Option<CashFlowAccrual>,
}

impl PeriodCouponSummary {
    fn record_cash(
        &mut self,
        index: usize,
        amount: Decimal,
        track_indices: bool,
    ) -> finstack_quant_core::Result<()> {
        if track_indices {
            self.cash_flow_indices.push(index);
        }
        self.cash_interest = self.cash_interest.checked_add(amount).ok_or_else(|| {
            finstack_quant_core::Error::Validation("cash coupon total exceeds Decimal range".into())
        })?;
        Ok(())
    }

    /// Merge another leg's coupon summary into `self`.
    pub(crate) fn merge(&mut self, other: Self) -> finstack_quant_core::Result<()> {
        self.cash_interest = self
            .cash_interest
            .checked_add(other.cash_interest)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "accumulated cash coupon exceeds the supported decimal range".into(),
                )
            })?;
        self.pik_interest = self
            .pik_interest
            .checked_add(other.pik_interest)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "accumulated PIK principal exceeds the supported decimal range".into(),
                )
            })?;
        self.cash_flow_indices.extend(other.cash_flow_indices);
        if other.effective_rate.is_some() {
            self.effective_rate = other.effective_rate;
        }
        if other.year_fraction.is_some() {
            self.year_fraction = other.year_fraction;
        }
        if other.last_accrual.is_some() {
            self.last_accrual = other.last_accrual;
        }
        Ok(())
    }
}

/// Contractual or curve-projected period rate summary for one coupon period.
///
/// Used both by [`crate::builder::AmortizationSpec::LevelPayment`] and by
/// [`crate::sculpting::sculpt_debt`] so annuity and sculpting math use the
/// exact same day-count, fixing, forward-curve, cap/floor, and overnight
/// compounding rules as coupon emission.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProjectedPeriodRate {
    /// Period accrual start date.
    pub(crate) accrual_start: Date,
    /// Period accrual end date (economic boundary).
    pub(crate) accrual_end: Date,
    /// Adjusted cash payment date.
    pub(crate) payment_date: Date,
    /// Exact contractual accrual year fraction for the full period.
    pub(crate) year_fraction: f64,
    /// Contractual fixed rate or projected all-in floating rate (decimal, e.g., 0.05 = 5%).
    pub(crate) rate: f64,
    /// `true` when this period belongs to a floating coupon schedule.
    pub(crate) is_floating: bool,
}

fn fixed_period_day_count_context(
    schedule: &FixedSchedule,
    period: &SchedulePeriod,
    is_stub: bool,
) -> finstack_quant_core::Result<DayCountContext<'static>> {
    let spec = &schedule.spec;
    crate::builder::periods::period_day_count_context(
        period,
        schedule.calendar,
        crate::builder::periods::AccrualConventions {
            grid_anchor: (spec.schedule.day_count == DayCount::ActActIsma)
                .then_some(schedule.grid_anchor),
            is_known_regular: !is_stub
                && spec.schedule.roll_rule == crate::builder::specs::RollRule::None,
            ..crate::builder::periods::AccrualConventions::from_schedule(&spec.schedule)
        },
        schedule.terminal_accrual_end == Some(period.accrual_end),
    )
}

fn fixed_period_accrual(
    schedule: &FixedSchedule,
    period: &SchedulePeriod,
    is_stub: bool,
) -> finstack_quant_core::Result<(DayCountContext<'static>, CashFlowAccrual)> {
    let spec = &schedule.spec;
    let day_count_ctx = fixed_period_day_count_context(schedule, period, is_stub)?;
    let original = crate::builder::schedule_cashflow_accrual(
        period.accrual_start,
        period.accrual_end,
        spec.schedule.day_count,
        None,
        super::accrual_context_state(
            &spec.schedule,
            day_count_ctx.coupon_period,
            schedule.terminal_accrual_end == Some(period.accrual_end),
        )?,
        schedule.grid_anchor,
        spec.schedule.end_of_month,
    )?;

    Ok((day_count_ctx, original))
}

fn fixed_accrual_fraction(
    schedule: &FixedSchedule,
    period: &SchedulePeriod,
    day_count_ctx: DayCountContext<'_>,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    let spec = &schedule.spec;
    if spec.schedule.day_count == DayCount::ActActIsma {
        crate::builder::date_generation::icma_sliced_year_fraction(
            start,
            end,
            day_count_ctx,
            Some(spec.schedule.end_of_month),
            Some(schedule.grid_anchor),
        )
    } else {
        crate::builder::periods::contractual_accrual(
            spec.schedule.day_count,
            (period.accrual_start, period.accrual_end),
            start,
            end,
            day_count_ctx,
        )
    }
}

struct FixedSegmentInput {
    pay_date: Date,
    accrual_end: Date,
    kind: CFKind,
    rate_f64: f64,
    yf: f64,
    base_out: Decimal,
    retain_accrual: bool,
}

#[inline]
fn emit_fixed_segment_flows(
    ctx: CouponEmitCtx,
    spec: &crate::builder::specs::FixedCouponSpec,
    seg: FixedSegmentInput,
    accrual: CashFlowAccrual,
    stock: &mut Money,
    out_flows: &mut Vec<CashFlow>,
    summary: &mut PeriodCouponSummary,
) -> finstack_quant_core::Result<Option<CashFlowAccrual>> {
    let yf_dec = f64_to_decimal(seg.yf)?;
    let coupon_total_dec = seg
        .base_out
        .checked_mul(spec.rate)
        .and_then(|amount| amount.checked_mul(yf_dec))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "fixed coupon amount exceeds Decimal range".into(),
            )
        })?;
    let (cash_fraction, pik_fraction) = spec.coupon_type.split_parts()?;
    let (cash_amt_dec, pik_amt_dec) = split_cash_pik_decimal(
        coupon_total_dec,
        cash_fraction,
        pik_fraction,
        "fixed",
        stock,
    )?;
    let emit_cash = cash_fraction > Decimal::ZERO;
    let emit_pik = !pik_amt_dec.is_zero();
    let mut accrual_slot = Some(accrual);
    if emit_cash {
        summary.record_cash(out_flows.len(), cash_amt_dec, ctx.track_neg_amort)?;
        let cash_accrual = if !emit_pik && !seg.retain_accrual {
            accrual_slot.take()
        } else {
            accrual_slot.clone()
        };
        let mut params = CashFlowParams::new(
            seg.pay_date,
            None,
            Money::from_decimal(cash_amt_dec, ctx.ccy),
            seg.kind,
            seg.yf,
            Some(seg.rate_f64),
        );
        if let Some(a) = cash_accrual {
            params = params.with_accrual(a);
        }
        out_flows.push(params.build()?);
    }
    if emit_pik {
        let pik_accrual = if !seg.retain_accrual {
            accrual_slot.take()
        } else {
            accrual_slot.clone()
        };
        if let Some(a) = pik_accrual {
            add_pik_flow_if_nonzero(
                out_flows,
                seg.accrual_end,
                pik_amt_dec,
                ctx.ccy,
                Some(seg.rate_f64),
                seg.yf,
                a,
            )?;
        }
    }
    Ok(accrual_slot)
}

#[inline]
fn next_schedule_on<S>(
    schedules: &[S],
    cursor: &mut ScheduleCursor,
    date: Date,
    periods_of: impl Fn(&S) -> &[crate::builder::date_generation::CompiledPeriod],
) -> Option<usize> {
    while cursor.schedule_idx < schedules.len() {
        let periods = periods_of(&schedules[cursor.schedule_idx]);
        while cursor.period_idx < periods.len()
            && periods[cursor.period_idx].period.accrual_end < date
        {
            cursor.period_idx += 1;
        }
        if cursor.period_idx >= periods.len() {
            cursor.schedule_idx += 1;
            cursor.period_idx = 0;
            continue;
        }
        return (periods[cursor.period_idx].period.accrual_end == date)
            .then_some(cursor.schedule_idx);
    }
    None
}

#[inline]
fn pik_delta(stock: Money, opening_stock: Money) -> finstack_quant_core::Result<Decimal> {
    if stock.amount_decimal() == opening_stock.amount_decimal() {
        Ok(Decimal::ZERO)
    } else {
        Ok(stock
            .checked_sum_exact([opening_stock.checked_neg()])?
            .amount_decimal())
    }
}

/// Emit fixed coupon cashflows on a specific date.
///
/// Processes all fixed coupon schedules for the given date, computing coupon
/// amounts based on outstanding balances and splitting into cash/PIK according
/// to the coupon type. Cash and PIK flows are appended directly into the
/// provided `out_flows` buffer to avoid per-date allocations.
pub(crate) fn emit_fixed_coupons_on(
    ctx: CouponEmitCtx,
    fixed_schedules: &[FixedSchedule],
    cursor: &mut ScheduleCursor,
    stock: &mut Money,
    state: &mut BuildState,
) -> finstack_quant_core::Result<PeriodCouponSummary> {
    let d = ctx.date;
    let track_neg_amort = ctx.track_neg_amort;
    let opening_stock = *stock;
    let mut summary = PeriodCouponSummary::default();
    let BuildState {
        flows: out_flows,
        outstanding_history,
        outstanding: outstanding_fallback,
        ..
    } = state;
    let outstanding_fallback = *outstanding_fallback;

    while let Some(sched_idx) = next_schedule_on(fixed_schedules, cursor, d, |s| &s.periods) {
        let schedule = &fixed_schedules[sched_idx];

        let spec = &schedule.spec;
        let rate_f64 = spec.rate.as_f64();
        while cursor.period_idx < schedule.periods.len()
            && schedule.periods[cursor.period_idx].period.accrual_end == d
        {
            let entry = &schedule.periods[cursor.period_idx];
            cursor.period_idx += 1;
            let period = &entry.period;
            let pay_date = period.payment_date;
            let is_stub = entry.is_stub;
            let kind = if is_stub { CFKind::Stub } else { CFKind::Fixed };
            let (day_count_ctx, original) = fixed_period_accrual(schedule, period, is_stub)?;
            let segments = super::balances::balance_segments(
                outstanding_history,
                period.accrual_start,
                period.accrual_end,
                outstanding_fallback,
            );
            let seg_slice = segments.as_slice();
            if let &[(seg_start, seg_end, base_out)] = seg_slice
                && seg_start == period.accrual_start
                && seg_end == period.accrual_end
            {
                let yf =
                    fixed_accrual_fraction(schedule, period, day_count_ctx, seg_start, seg_end)?;
                let retained = emit_fixed_segment_flows(
                    ctx,
                    spec,
                    FixedSegmentInput {
                        pay_date,
                        accrual_end: period.accrual_end,
                        kind,
                        rate_f64,
                        yf,
                        base_out,
                        retain_accrual: track_neg_amort,
                    },
                    original,
                    stock,
                    out_flows,
                    &mut summary,
                )?;
                if track_neg_amort {
                    summary.year_fraction = Some(yf);
                    summary.effective_rate = Some(rate_f64);
                    summary.last_accrual = retained;
                }
            } else {
                for &(accrual_start, accrual_end, base_out) in seg_slice {
                    let accrual = original
                        .subperiod(accrual_start, accrual_end)?
                        .with_coupon_period(&original)?;
                    let seg_ctx = DayCountContext {
                        end_is_termination_date: day_count_ctx
                            .end_is_termination_date
                            .map(|terminal| terminal && accrual_end == period.accrual_end),
                        ..day_count_ctx
                    };
                    let yf = fixed_accrual_fraction(
                        schedule,
                        period,
                        seg_ctx,
                        accrual_start,
                        accrual_end,
                    )?;
                    let _ = emit_fixed_segment_flows(
                        ctx,
                        spec,
                        FixedSegmentInput {
                            pay_date,
                            accrual_end: period.accrual_end,
                            kind,
                            rate_f64,
                            yf,
                            base_out,
                            retain_accrual: false,
                        },
                        accrual,
                        stock,
                        out_flows,
                        &mut summary,
                    )?;
                }
                if track_neg_amort {
                    summary.year_fraction = Some(fixed_accrual_fraction(
                        schedule,
                        period,
                        day_count_ctx,
                        period.accrual_start,
                        period.accrual_end,
                    )?);
                    summary.effective_rate = Some(rate_f64);
                    summary.last_accrual = Some(original);
                }
            }
        }
    }
    summary.pik_interest = pik_delta(*stock, opening_stock)?;
    Ok(summary)
}

/// Per-build market data resolved once for floating coupon emission.
///
/// Deduplicated `(curve, fixing_series)` pairs are indexed via
/// `schedule_to_entry` (empty when every schedule shares `entries[0]`).
#[derive(Clone, Copy)]
pub(crate) struct ResolvedFloatMarket<'a> {
    pub(crate) snapshot: Option<&'a finstack_quant_core::market_data::context::MarketContext>,
    /// Explicit observation cutoff; absent for curve-base projection builds.
    pub(crate) observation_date: Option<Date>,
    /// Deduplicated `(forward_curve, fixing_series)` pairs.
    pub(crate) entries: &'a [ResolvedFloatPair<'a>],
    /// Maps schedule index to `entries` index; empty when all schedules share `entries[0]`.
    pub(crate) schedule_to_entry: &'a [usize],
    /// Optional Pass-1 projection cache populated during `LevelPayment` setup.
    pub(crate) cached_projections: Option<&'a CachedFloatProjections>,
}

impl<'a> ResolvedFloatMarket<'a> {
    #[inline]
    pub(crate) fn for_schedule(
        &self,
        sched_idx: usize,
    ) -> (Option<&'a ForwardCurve>, Option<&'a ScalarTimeSeries>) {
        let entry_idx = if self.schedule_to_entry.is_empty() {
            0
        } else {
            self.schedule_to_entry[sched_idx]
        };
        match self.entries.get(entry_idx) {
            Some((curve, fixings)) => (curve.as_deref(), *fixings),
            None => (None, None),
        }
    }

    /// Project all coupon period rates and cache floating component projections
    /// so `emit_float_coupons_on` can reuse Pass-1 results without re-projecting.
    pub(in crate::builder) fn project_rates_with_cache(
        self,
        fixed_schedules: &[FixedSchedule],
        float_schedules: &[FloatSchedule],
        projected_fixings: &mut Vec<crate::fixings::ProjectedFixing>,
    ) -> finstack_quant_core::Result<(Vec<ProjectedPeriodRate>, Option<CachedFloatProjections>)>
    {
        if float_schedules.is_empty() {
            let rates = project_coupon_period_rates_inner(
                fixed_schedules,
                float_schedules,
                self,
                None,
                None,
            )?;
            return Ok((rates, None));
        }
        let total_float_periods: usize = float_schedules.iter().map(|s| s.periods.len()).sum();
        let mut cache = CachedFloatProjections {
            schedule_period_bases: Vec::with_capacity(float_schedules.len()),
            periods: Vec::with_capacity(total_float_periods),
            components: Vec::with_capacity(total_float_periods),
        };
        let rates = project_coupon_period_rates_inner(
            fixed_schedules,
            float_schedules,
            self,
            Some(&mut cache),
            Some(projected_fixings),
        )?;
        Ok((rates, Some(cache)))
    }
}

#[derive(Clone, Copy)]
struct FloatingAccrualSegment {
    start: Date,
    end: Date,
    notional: Decimal,
    year_fraction: f64,
}

#[inline]
fn validate_segment_yf(yf: f64) -> finstack_quant_core::Result<()> {
    if !yf.is_finite() || yf < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "floating coupon segment accrual factor must be non-negative and finite".into(),
        ));
    }
    Ok(())
}

#[inline]
fn float_schedule_accrual(
    schedule: &FloatSchedule,
    start: Date,
    end: Date,
    projected_index_rate: Option<f64>,
    coupon_period: Option<(Date, Date)>,
) -> finstack_quant_core::Result<CashFlowAccrual> {
    let spec = &schedule.spec;
    crate::builder::schedule_cashflow_accrual(
        start,
        end,
        spec.schedule.day_count,
        projected_index_rate,
        super::accrual_context_state(
            &spec.schedule,
            coupon_period,
            schedule.terminal_accrual_end == Some(end),
        )?,
        schedule.grid_anchor,
        spec.schedule.end_of_month,
    )
}

fn floating_accrual_context(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    end: Date,
    is_known_regular: bool,
) -> finstack_quant_core::Result<DayCountContext<'static>> {
    crate::builder::periods::period_day_count_context(
        period,
        schedule.calendar,
        crate::builder::periods::AccrualConventions {
            grid_anchor: (schedule.spec.schedule.day_count == DayCount::ActActIsma)
                .then_some(schedule.grid_anchor),
            is_known_regular,
            ..crate::builder::periods::AccrualConventions::from_schedule(&schedule.spec.schedule)
        },
        schedule.terminal_accrual_end == Some(end),
    )
}

fn floating_year_fraction_with_ctx(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    context: DayCountContext<'_>,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    if schedule.spec.schedule.day_count == DayCount::ActActIsma {
        return crate::builder::date_generation::icma_sliced_year_fraction(
            start,
            end,
            context,
            Some(schedule.spec.schedule.end_of_month),
            Some(schedule.grid_anchor),
        );
    }
    crate::builder::periods::contractual_accrual(
        schedule.spec.schedule.day_count,
        (period.accrual_start, period.accrual_end),
        start,
        end,
        context,
    )
}

fn floating_year_fraction(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    let context = floating_accrual_context(schedule, period, end, false)?;
    floating_year_fraction_with_ctx(schedule, period, context, start, end)
}

fn resolve_term_index_rate(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    parent_accrual: Option<f64>,
    reset_date: Date,
    resolved: (Option<&ForwardCurve>, Option<&ScalarTimeSeries>),
    cutoff: (
        Option<Date>,
        Option<&finstack_quant_core::market_data::context::MarketContext>,
    ),
) -> finstack_quant_core::Result<f64> {
    let (curve, fixings) = resolved;
    let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
    let index_id = schedule.spec.rate_spec.index_id.as_str();
    let as_of = cutoff
        .0
        .or_else(|| curve.map(ForwardCurve::base_date))
        .ok_or_else(|| InputError::NotFound {
            id: format!("valuation cutoff or forward curve '{forward_curve_id}' for {index_id}"),
        })?;
    let published_today = cutoff
        .1
        .is_some_and(|market| market.get_fixing_published(index_id, as_of));
    let publication = schedule.term_conventions.publication_date(reset_date)?;
    if let Some(fixing) = observed_published_fixing(
        reset_date,
        publication,
        fixings,
        index_id,
        as_of,
        published_today,
    )? {
        return Ok(fixing);
    }
    let curve = curve.ok_or_else(|| InputError::NotFound {
        id: format!("forward curve '{forward_curve_id}' for {index_id} reset on {reset_date}"),
    })?;
    schedule
        .term_conventions
        .validate_projection_tenor(schedule.spec.rate_spec.index_tenor, curve)?;
    let parent_accrual = match parent_accrual {
        Some(yf) => yf,
        None => floating_year_fraction(schedule, period, period.accrual_start, period.accrual_end)?,
    };
    let (start, end, alpha) = schedule.term_conventions.term_index_interval(
        &schedule.spec.rate_spec,
        reset_date,
        (period.accrual_start, period.accrual_end, parent_accrual),
        schedule.fixing_calendar,
    )?;
    project_index_rate(curve, start, end, alpha)
}

#[inline]
fn project_single_term_period(
    schedule: &FloatSchedule,
    parent: &SchedulePeriod,
    yf: f64,
    resolved: (Option<&ForwardCurve>, Option<&ScalarTimeSeries>),
    cutoff: (
        Option<Date>,
        Option<&finstack_quant_core::market_data::context::MarketContext>,
    ),
    projected_fixings: Option<&mut Vec<crate::fixings::ProjectedFixing>>,
) -> finstack_quant_core::Result<(Date, f64)> {
    let spec = &schedule.spec;
    let reset_date = schedule.term_conventions.term_reset_date(
        spec.rate_spec.index_id.as_str(),
        parent.accrual_start,
        spec.rate_spec.reset_lag_days,
        spec.schedule.business_day_convention,
    )?;
    let index_rate =
        resolve_term_index_rate(schedule, parent, Some(yf), reset_date, resolved, cutoff)?;
    if let Some(dest) = projected_fixings {
        dest.push(crate::fixings::ProjectedFixing {
            series_id: schedule.term_conventions.fixing_series_id.clone(),
            date: reset_date,
            value: Some(index_rate),
        });
    }
    Ok((reset_date, index_rate))
}

/// Project each segment's raw and constrained index rates with one period replay.
fn project_segment_indices(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    segments: &[FloatingAccrualSegment],
    observation: &FloatingRateObservation,
    resolved: (Option<&ForwardCurve>, Option<&ScalarTimeSeries>),
    cutoff: (
        Option<Date>,
        Option<&finstack_quant_core::market_data::context::MarketContext>,
    ),
    projected_fixings: &mut Vec<crate::fixings::ProjectedFixing>,
) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
    let (curve, fixings) = resolved;
    let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
    let index_id = schedule.spec.rate_spec.index_id.as_str();
    let series_id = schedule.term_conventions.fixing_series_id.clone();
    let as_of = cutoff
        .0
        .or_else(|| curve.map(ForwardCurve::base_date))
        .ok_or_else(|| InputError::NotFound {
            id: format!("valuation cutoff or forward curve '{forward_curve_id}' for {index_id}"),
        })?;
    let published_today = cutoff
        .1
        .is_some_and(|market| market.get_fixing_published(index_id, as_of));
    match observation {
        FloatingRateObservation::Term { reset_date, .. } => {
            let index_rate =
                resolve_term_index_rate(schedule, period, None, *reset_date, resolved, cutoff)?;
            projected_fixings.push(crate::fixings::ProjectedFixing {
                series_id,
                date: *reset_date,
                value: Some(index_rate),
            });
            Ok(vec![(index_rate, index_rate); segments.len()])
        }
        FloatingRateObservation::Overnight {
            schedule: observations,
            day_count_basis,
            constraints,
        } => {
            let parent_fraction =
                floating_year_fraction(schedule, period, period.accrual_start, period.accrual_end)?;
            let mut resolver = OvernightRateResolver::from_resolved(
                schedule,
                *day_count_basis,
                (curve, fixings),
                as_of,
                published_today,
            );
            project_multisegment_overnight(
                &MultiSegmentOvernightInput {
                    schedule,
                    observations,
                    day_count_basis: *day_count_basis,
                    constraints: *constraints,
                    parent_fraction,
                },
                &mut resolver,
                segments
                    .iter()
                    .map(|segment| (segment.end, segment.year_fraction)),
                projected_fixings,
            )
        }
    }
}

fn reset_components(
    schedule: &FloatSchedule,
    parent: SchedulePeriod,
) -> impl Iterator<Item = SchedulePeriod> + '_ {
    let starts = schedule.term_reset_starts.as_deref().unwrap_or(&[]);
    let first = starts.partition_point(|start| *start <= parent.accrual_start);
    let last = starts.partition_point(|start| *start < parent.accrual_end);
    let mut start = parent.accrual_start;
    starts[first..last]
        .iter()
        .copied()
        .chain([parent.accrual_end])
        .map(move |end| {
            let period = SchedulePeriod {
                accrual_start: start,
                accrual_end: end,
                ..parent
            };
            start = end;
            period
        })
}

fn component_observation(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
) -> finstack_quant_core::Result<(Date, FloatingRateObservation)> {
    let spec = &schedule.spec;
    let overnight = spec
        .rate_spec
        .compounding
        .filter(FloatingLegCompounding::is_overnight);
    let reset_date = match overnight {
        // The overnight row records the contractual start. Daily fixings
        // are dated separately in the compiled observation schedule.
        Some(_) if spec.rate_spec.reset_lag_days == 0 => period.accrual_start,
        Some(_) => compute_reset_date(
            period.accrual_start,
            spec.rate_spec.reset_lag_days,
            spec.schedule.business_day_convention,
            schedule.fixing_calendar,
        )?,
        None => schedule.term_conventions.term_reset_date(
            spec.rate_spec.index_id.as_str(),
            period.accrual_start,
            spec.rate_spec.reset_lag_days,
            spec.schedule.business_day_convention,
        )?,
    };
    let params = &schedule.rate_params;
    let observation = if let Some(method) = overnight {
        let basis = spec
            .rate_spec
            .overnight_basis
            .unwrap_or(spec.schedule.day_count);
        let day_count_basis = overnight_day_count_basis(basis)?;
        let observations = OvernightObservationSchedule::compile(
            period.accrual_start,
            period.accrual_end,
            method,
            schedule.fixing_calendar,
        )?;
        let mut constraints = OvernightRateConstraints {
            application: spec.rate_spec.overnight_index_constraints,
            index_floor_bp: params.index_floor_bp,
            index_cap_bp: params.index_cap_bp,
        };
        if constraints.application == crate::builder::OvernightIndexConstraintApplication::Period {
            // Preserve unbounded prefixes; final period bounds are applied once below.
            constraints.index_floor_bp = None;
            constraints.index_cap_bp = None;
        }
        FloatingRateObservation::Overnight {
            schedule: observations,
            day_count_basis,
            constraints,
        }
    } else {
        FloatingRateObservation::Term { reset_date }
    };
    Ok((reset_date, observation))
}

fn coupon_economics(
    schedule: &FloatSchedule,
    is_overnight: bool,
) -> finstack_quant_core::Result<(Decimal, Decimal, FloatingCouponEconomics)> {
    let spec = &schedule.spec;
    let mut settlement_params = schedule.rate_params.clone();
    if is_overnight {
        settlement_params.index_floor_bp = None;
        settlement_params.index_cap_bp = None;
        settlement_params.all_in_floor_bp = None;
        settlement_params.all_in_cap_bp = None;
    }
    let (cash_fraction_dec, pik_fraction_dec) = spec.coupon_type.split_parts()?;
    let economics = FloatingCouponEconomics {
        cash_fraction: cash_fraction_dec.as_f64(),
        pik_fraction: pik_fraction_dec.as_f64(),
        rate_params: settlement_params,
    };
    Ok((cash_fraction_dec, pik_fraction_dec, economics))
}

fn build_float_segments(
    schedule: &FloatSchedule,
    parent: &SchedulePeriod,
    parent_ctx: DayCountContext<'_>,
    raw_slice: &[(Date, Date, Decimal)],
) -> finstack_quant_core::Result<Vec<FloatingAccrualSegment>> {
    raw_slice
        .iter()
        .map(|&(start, end, notional)| {
            let seg_ctx = DayCountContext {
                end_is_termination_date: Some(schedule.terminal_accrual_end == Some(end)),
                ..parent_ctx
            };
            let year_fraction =
                floating_year_fraction_with_ctx(schedule, parent, seg_ctx, start, end)?;
            validate_segment_yf(year_fraction)?;
            Ok(FloatingAccrualSegment {
                start,
                end,
                notional,
                year_fraction,
            })
        })
        .collect()
}

struct FloatFlowPush {
    payment_date: Date,
    parent_accrual_end: Date,
    reset_date: Date,
    year_fraction: f64,
    all_in_rate: f64,
    emit_cash: bool,
    cash_dec: Decimal,
    pik_dec: Decimal,
}

#[inline]
fn push_float_cash_and_pik(
    ctx: CouponEmitCtx,
    flow: FloatFlowPush,
    accrual: CashFlowAccrual,
    out_flows: &mut Vec<CashFlow>,
    summary: &mut PeriodCouponSummary,
) -> finstack_quant_core::Result<()> {
    let emit_pik = !flow.pik_dec.is_zero();
    let mut accrual_slot = Some(accrual);
    if flow.emit_cash {
        summary.record_cash(out_flows.len(), flow.cash_dec, ctx.track_neg_amort)?;
        let cash_accrual = if emit_pik {
            accrual_slot.clone()
        } else {
            accrual_slot.take()
        };
        let mut params = CashFlowParams::new(
            flow.payment_date,
            Some(flow.reset_date),
            Money::from_decimal(flow.cash_dec, ctx.ccy),
            CFKind::Floating,
            flow.year_fraction,
            Some(flow.all_in_rate),
        );
        if let Some(a) = cash_accrual {
            params = params.with_accrual(a);
        }
        out_flows.push(params.build()?);
    }
    if emit_pik {
        let mut params = CashFlowParams::new(
            flow.parent_accrual_end,
            None,
            Money::zero(ctx.ccy),
            CFKind::Pik,
            flow.year_fraction,
            Some(flow.all_in_rate),
        )
        .with_principal_delta(Money::from_decimal(flow.pik_dec, ctx.ccy))
        .with_principal_date(flow.parent_accrual_end);
        if let Some(a) = accrual_slot.take() {
            params = params.with_accrual(a);
        }
        out_flows.push(params.build()?);
    }
    Ok(())
}

/// Emit floating coupon cashflows on a specific date.
///
/// Processes all floating coupon schedules for the given date, looking up forward
/// rates from the optional market context and computing coupon rates with
/// [`crate::builder::calculate_floating_rate`] (by default
/// `(index + spread) * gearing`). Splits into cash/PIK according to coupon type.
/// Cash and PIK flows are appended to the build state's flow buffer.
///
/// Seasoned coupons (observation dates before the valuation cutoff) resolve
/// realized index fixings from `market.entries`, the deduplicated
/// `FIXING:{index_id}` series aligned with `market.schedule_to_entry` (exact-date
/// observations for both overnight and term resets). The cutoff is the curve
/// base date under `build` and `as_of` under `build_as_of`. Missing required
/// published data and missing projection sources fail the coupon build.
pub(crate) fn emit_float_coupons_on(
    ctx: CouponEmitCtx,
    float_schedules: &[FloatSchedule],
    cursor: &mut ScheduleCursor,
    market: ResolvedFloatMarket<'_>,
    stock: &mut Money,
    state: &mut BuildState,
) -> finstack_quant_core::Result<PeriodCouponSummary> {
    let d = ctx.date;
    let ccy = ctx.ccy;
    let track_neg_amort = ctx.track_neg_amort;
    let opening_stock = *stock;
    let mut summary = PeriodCouponSummary::default();
    let BuildState {
        flows: out_flows,
        projected_fixings,
        overnight_coupons,
        outstanding_history,
        outstanding: outstanding_fallback,
        ..
    } = state;
    let outstanding_fallback = *outstanding_fallback;
    let mut scratch_fixings = Vec::new();

    while let Some(sched_idx) = next_schedule_on(float_schedules, cursor, d, |s| &s.periods) {
        let schedule = &float_schedules[sched_idx];
        let (resolved_curve, resolved_fixing) = market.for_schedule(sched_idx);
        let spec = &schedule.spec;
        let is_overnight = spec.rate_spec.compounding.is_some_and(|c| c.is_overnight());

        while cursor.period_idx < schedule.periods.len()
            && schedule.periods[cursor.period_idx].period.accrual_end == d
        {
            let period_idx = cursor.period_idx;
            let entry = &schedule.periods[period_idx];
            cursor.period_idx += 1;
            let parent = &entry.period;
            let is_known_regular =
                !entry.is_stub && spec.schedule.roll_rule == crate::builder::specs::RollRule::None;
            let parent_ctx =
                floating_accrual_context(schedule, parent, parent.accrual_end, is_known_regular)?;
            let cached_period = market
                .cached_projections
                .and_then(|c| c.period_and_components(sched_idx, period_idx));

            // Single-component, single full-period Term fast path (zero scratch Vecs / throwaway parent_accrual).
            if !is_overnight && schedule.term_reset_starts.is_none() {
                let raw_segments = super::balances::balance_segments(
                    outstanding_history,
                    parent.accrual_start,
                    parent.accrual_end,
                    outstanding_fallback,
                );
                if let &[(seg_start, seg_end, notional)] = raw_segments.as_slice()
                    && seg_start == parent.accrual_start
                    && seg_end == parent.accrual_end
                {
                    let yf = if let Some((cached_yf, _)) = cached_period {
                        cached_yf
                    } else {
                        floating_year_fraction_with_ctx(
                            schedule,
                            parent,
                            parent_ctx,
                            parent.accrual_start,
                            parent.accrual_end,
                        )?
                    };
                    validate_segment_yf(yf)?;
                    let (reset_date, index_rate, projected_index_rate) =
                        if let Some((_, [cached_comp])) = cached_period {
                            (
                                cached_comp.reset_date,
                                cached_comp.single_segment_rates.0,
                                cached_comp.single_segment_rates.1,
                            )
                        } else {
                            let (reset_date, index_rate) = project_single_term_period(
                                schedule,
                                parent,
                                yf,
                                (resolved_curve, resolved_fixing),
                                (market.observation_date, market.snapshot),
                                Some(projected_fixings),
                            )?;
                            (reset_date, index_rate, index_rate)
                        };
                    let (cash_fraction_dec, pik_fraction_dec, economics) =
                        coupon_economics(schedule, false)?;
                    let settlement = settle_floating_rate_amount(
                        &economics,
                        notional.as_f64(),
                        index_rate,
                        projected_index_rate,
                        yf,
                    )?;
                    if !settlement.pik_amount.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "PIK coupon on {} must capitalize a finite net amount, got {}",
                            parent.accrual_end, settlement.pik_amount,
                        )));
                    }
                    let total_dec = finstack_quant_core::decimal::f64_to_decimal_model_value(
                        settlement.total_amount,
                    )?;
                    let (cash_dec, pik_dec) = split_cash_pik_decimal(
                        total_dec,
                        cash_fraction_dec,
                        pik_fraction_dec,
                        "floating",
                        stock,
                    )?;
                    let accrual = float_schedule_accrual(
                        schedule,
                        parent.accrual_start,
                        parent.accrual_end,
                        Some(settlement.projected_index_rate),
                        parent_ctx.coupon_period,
                    )?;
                    push_float_cash_and_pik(
                        ctx,
                        FloatFlowPush {
                            payment_date: parent.payment_date,
                            parent_accrual_end: parent.accrual_end,
                            reset_date,
                            year_fraction: yf,
                            all_in_rate: settlement.all_in_rate,
                            emit_cash: !cash_fraction_dec.is_zero(),
                            cash_dec,
                            pik_dec,
                        },
                        accrual,
                        out_flows,
                        &mut summary,
                    )?;
                    if track_neg_amort {
                        let parent_accrual = float_schedule_accrual(
                            schedule,
                            parent.accrual_start,
                            parent.accrual_end,
                            None,
                            parent_ctx.coupon_period,
                        )?;
                        summary.year_fraction = Some(yf);
                        summary.effective_rate = Some(if yf > 0.0 {
                            (settlement.all_in_rate * yf) / yf
                        } else {
                            0.0
                        });
                        summary.last_accrual = Some(parent_accrual);
                    }
                    if pik_dec < Decimal::ZERO {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "negative PIK coupon net amount {pik_dec} on {}",
                            parent.accrual_end
                        )));
                    }
                    continue;
                }
            }

            // Single full-period Overnight fast path (single-pass streaming, zero FxHashMap/Arc).
            if is_overnight {
                let raw_segments = super::balances::balance_segments(
                    outstanding_history,
                    parent.accrual_start,
                    parent.accrual_end,
                    outstanding_fallback,
                );
                if let &[(seg_start, seg_end, notional)] = raw_segments.as_slice()
                    && seg_start == parent.accrual_start
                    && seg_end == parent.accrual_end
                {
                    let yf = if let Some((cached_yf, _)) = cached_period {
                        cached_yf
                    } else {
                        floating_year_fraction_with_ctx(
                            schedule,
                            parent,
                            parent_ctx,
                            parent.accrual_start,
                            parent.accrual_end,
                        )?
                    };
                    validate_segment_yf(yf)?;
                    let (reset_date, index_rate, projected_index_rate) =
                        if let Some((_, [cached_comp])) = cached_period {
                            (
                                cached_comp.reset_date,
                                cached_comp.single_segment_rates.0,
                                cached_comp.single_segment_rates.1,
                            )
                        } else {
                            let mut ov_resolver = None;
                            project_single_overnight_period(
                                schedule,
                                parent,
                                yf,
                                (resolved_curve, resolved_fixing),
                                (market.observation_date, market.snapshot),
                                &mut ov_resolver,
                                Some(projected_fixings),
                            )?
                        };
                    let parent_accrual = float_schedule_accrual(
                        schedule,
                        parent.accrual_start,
                        parent.accrual_end,
                        None,
                        parent_ctx.coupon_period,
                    )?;
                    let (cash_fraction_dec, pik_fraction_dec, economics) =
                        coupon_economics(schedule, true)?;
                    let settlement = settle_floating_rate_amount(
                        &economics,
                        notional.as_f64(),
                        index_rate,
                        projected_index_rate,
                        yf,
                    )?;
                    if !settlement.pik_amount.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "PIK coupon on {} must capitalize a finite net amount, got {}",
                            parent.accrual_end, settlement.pik_amount,
                        )));
                    }
                    let total_dec = finstack_quant_core::decimal::f64_to_decimal_model_value(
                        settlement.total_amount,
                    )?;
                    let (cash_dec, pik_dec) = split_cash_pik_decimal(
                        total_dec,
                        cash_fraction_dec,
                        pik_fraction_dec,
                        "floating",
                        stock,
                    )?;
                    let accrual = float_schedule_accrual(
                        schedule,
                        parent.accrual_start,
                        parent.accrual_end,
                        Some(settlement.projected_index_rate),
                        parent_ctx.coupon_period,
                    )?;
                    push_float_cash_and_pik(
                        ctx,
                        FloatFlowPush {
                            payment_date: parent.payment_date,
                            parent_accrual_end: parent.accrual_end,
                            reset_date,
                            year_fraction: yf,
                            all_in_rate: settlement.all_in_rate,
                            emit_cash: !cash_fraction_dec.is_zero(),
                            cash_dec,
                            pik_dec,
                        },
                        accrual,
                        out_flows,
                        &mut summary,
                    )?;
                    let ov_accrual = if track_neg_amort {
                        summary.year_fraction = Some(yf);
                        summary.effective_rate = Some(if yf > 0.0 {
                            (settlement.all_in_rate * yf) / yf
                        } else {
                            0.0
                        });
                        summary.last_accrual = Some(parent_accrual.clone());
                        parent_accrual
                    } else {
                        parent_accrual
                    };
                    overnight_coupons.push(crate::builder::OvernightCoupon {
                        accrual: ov_accrual,
                        payment_date: parent.payment_date,
                        currency: ccy,
                        spec: spec.clone(),
                    });
                    if pik_dec < Decimal::ZERO {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "negative PIK coupon net amount {pik_dec} on {}",
                            parent.accrual_end
                        )));
                    }
                    continue;
                }
            }

            let parent_accrual = float_schedule_accrual(
                schedule,
                parent.accrual_start,
                parent.accrual_end,
                None,
                parent_ctx.coupon_period,
            )?;
            let mut parent_pik = Decimal::ZERO;
            let mut total_rate_accrual = 0.0;
            for (comp_idx, component) in reset_components(schedule, *parent).enumerate() {
                let period = &component;
                let raw_segments = super::balances::balance_segments(
                    outstanding_history,
                    period.accrual_start,
                    period.accrual_end,
                    outstanding_fallback,
                );
                let raw_slice = raw_segments.as_slice();
                let cached_comp = cached_period
                    .and_then(|(_, comps)| comps.get(comp_idx))
                    .copied();

                let use_cached =
                    cached_comp.is_some_and(|cached| !cached.is_overnight || raw_slice.len() == 1);

                let (reset_date, segments, indices, cash_fraction_dec, pik_fraction_dec, economics) =
                    if use_cached && let Some(cached) = cached_comp {
                        let segments = if raw_slice.len() == 1 {
                            let (start, end, notional) = raw_slice[0];
                            validate_segment_yf(cached.component_fraction)?;
                            vec![FloatingAccrualSegment {
                                start,
                                end,
                                notional,
                                year_fraction: cached.component_fraction,
                            }]
                        } else {
                            build_float_segments(schedule, parent, parent_ctx, raw_slice)?
                        };
                        if cached.is_overnight {
                            overnight_coupons.push(crate::builder::OvernightCoupon {
                                accrual: parent_accrual.clone(),
                                payment_date: period.payment_date,
                                currency: ccy,
                                spec: spec.clone(),
                            });
                        }
                        let indices = vec![cached.single_segment_rates; segments.len()];
                        let (cash_fraction_dec, pik_fraction_dec, economics) =
                            coupon_economics(schedule, cached.is_overnight)?;
                        (
                            cached.reset_date,
                            segments,
                            indices,
                            cash_fraction_dec,
                            pik_fraction_dec,
                            economics,
                        )
                    } else {
                        let segments =
                            build_float_segments(schedule, parent, parent_ctx, raw_slice)?;
                        let (reset_date, observation) = component_observation(schedule, period)?;
                        let comp_overnight =
                            matches!(observation, FloatingRateObservation::Overnight { .. });
                        if comp_overnight {
                            let accrual = if period.accrual_start == parent.accrual_start
                                && period.accrual_end == parent.accrual_end
                            {
                                parent_accrual.clone()
                            } else {
                                let comp_ctx = floating_accrual_context(
                                    schedule,
                                    period,
                                    period.accrual_end,
                                    false,
                                )?;
                                float_schedule_accrual(
                                    schedule,
                                    period.accrual_start,
                                    period.accrual_end,
                                    None,
                                    comp_ctx.coupon_period,
                                )?
                            };
                            overnight_coupons.push(crate::builder::OvernightCoupon {
                                accrual,
                                payment_date: period.payment_date,
                                currency: ccy,
                                spec: spec.clone(),
                            });
                        }
                        let fixing_sink = if cached_comp.is_some() {
                            scratch_fixings.clear();
                            &mut scratch_fixings
                        } else {
                            &mut *projected_fixings
                        };
                        let indices = project_segment_indices(
                            schedule,
                            period,
                            &segments,
                            &observation,
                            (resolved_curve, resolved_fixing),
                            (market.observation_date, market.snapshot),
                            fixing_sink,
                        )?;
                        let (cash_fraction_dec, pik_fraction_dec, economics) =
                            coupon_economics(schedule, comp_overnight)?;
                        (
                            reset_date,
                            segments,
                            indices,
                            cash_fraction_dec,
                            pik_fraction_dec,
                            economics,
                        )
                    };

                let settlements = segments
                    .iter()
                    .zip(indices)
                    .map(|(segment, (index_rate, projected_index_rate))| {
                        settle_floating_rate_amount(
                            &economics,
                            segment.notional.as_f64(),
                            index_rate,
                            projected_index_rate,
                            segment.year_fraction,
                        )
                    })
                    .collect::<finstack_quant_core::Result<Vec<_>>>()?;
                let mut split_amounts = Vec::with_capacity(settlements.len());
                let mut period_pik = Decimal::ZERO;
                for settlement in &settlements {
                    if !settlement.pik_amount.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "PIK coupon on {} must capitalize a finite net amount, got {}",
                            period.accrual_end, settlement.pik_amount,
                        )));
                    }
                    let total_dec = finstack_quant_core::decimal::f64_to_decimal_model_value(
                        settlement.total_amount,
                    )?;
                    let (cash_dec, pik_dec) = split_cash_pik_decimal(
                        total_dec,
                        cash_fraction_dec,
                        pik_fraction_dec,
                        "floating",
                        stock,
                    )?;
                    period_pik = period_pik.checked_add(pik_dec).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "PIK coupon net amount exceeds the supported decimal range".into(),
                        )
                    })?;
                    split_amounts.push((cash_dec, pik_dec));
                }
                for ((segment, settlement), (cash_dec, pik_dec)) in
                    segments.iter().zip(settlements).zip(split_amounts)
                {
                    let accrual = float_schedule_accrual(
                        schedule,
                        segment.start,
                        segment.end,
                        Some(settlement.projected_index_rate),
                        parent_ctx.coupon_period,
                    )?
                    .with_coupon_period(&parent_accrual)?;
                    total_rate_accrual += settlement.all_in_rate * segment.year_fraction;
                    push_float_cash_and_pik(
                        ctx,
                        FloatFlowPush {
                            payment_date: period.payment_date,
                            parent_accrual_end: parent.accrual_end,
                            reset_date,
                            year_fraction: segment.year_fraction,
                            all_in_rate: settlement.all_in_rate,
                            emit_cash: !cash_fraction_dec.is_zero(),
                            cash_dec,
                            pik_dec,
                        },
                        accrual,
                        out_flows,
                        &mut summary,
                    )?;
                }
                parent_pik = parent_pik.checked_add(period_pik).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "coupon PIK exceeds the decimal range".into(),
                    )
                })?;
            }
            if track_neg_amort {
                let year_fraction = if let Some((cached_yf, _)) = cached_period {
                    cached_yf
                } else {
                    floating_year_fraction_with_ctx(
                        schedule,
                        parent,
                        parent_ctx,
                        parent.accrual_start,
                        parent.accrual_end,
                    )?
                };
                summary.year_fraction = Some(year_fraction);
                summary.effective_rate = Some(if year_fraction > 0.0 {
                    total_rate_accrual / year_fraction
                } else {
                    0.0
                });
                summary.last_accrual = Some(parent_accrual);
            }
            if parent_pik < Decimal::ZERO {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "negative PIK coupon net amount {parent_pik} on {}",
                    parent.accrual_end
                )));
            }
        }
    }
    summary.pik_interest = pik_delta(*stock, opening_stock)?;
    Ok(summary)
}

fn project_coupon_period_rates_inner(
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
    market: ResolvedFloatMarket<'_>,
    mut cache: Option<&mut CachedFloatProjections>,
    mut out_fixings: Option<&mut Vec<crate::fixings::ProjectedFixing>>,
) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
    let total_periods: usize = fixed_schedules
        .iter()
        .map(|s| s.periods.len())
        .chain(float_schedules.iter().map(|s| s.periods.len()))
        .sum();
    let mut out = Vec::with_capacity(total_periods);
    for schedule in fixed_schedules {
        let rate = schedule.spec.rate.as_f64();
        for entry in &schedule.periods {
            let period = &entry.period;
            let ctx = fixed_period_day_count_context(schedule, period, entry.is_stub)?;
            let year_fraction = fixed_accrual_fraction(
                schedule,
                period,
                ctx,
                period.accrual_start,
                period.accrual_end,
            )?;
            out.push(ProjectedPeriodRate {
                accrual_start: period.accrual_start,
                accrual_end: period.accrual_end,
                payment_date: period.payment_date,
                year_fraction,
                rate,
                is_floating: false,
            });
        }
    }
    let mut scratch_fixings = Vec::new();
    for (sched_idx, schedule) in float_schedules.iter().enumerate() {
        let (curve, fixings) = market.for_schedule(sched_idx);
        let is_overnight = schedule
            .spec
            .rate_spec
            .compounding
            .is_some_and(|c| c.is_overnight());
        if let Some(c) = cache.as_deref_mut() {
            c.schedule_period_bases.push(c.periods.len());
        }
        let mut ov_resolver = None;
        for entry in &schedule.periods {
            let parent = &entry.period;
            let is_known_regular = !entry.is_stub
                && schedule.spec.schedule.roll_rule == crate::builder::specs::RollRule::None;
            let parent_ctx =
                floating_accrual_context(schedule, parent, parent.accrual_end, is_known_regular)?;
            let year_fraction = floating_year_fraction_with_ctx(
                schedule,
                parent,
                parent_ctx,
                parent.accrual_start,
                parent.accrual_end,
            )?;
            let comp_start = cache.as_deref().map_or(0, |c| c.components.len());
            let total_rate_accrual = if !is_overnight && schedule.term_reset_starts.is_none() {
                let (reset_date, index_rate) = project_single_term_period(
                    schedule,
                    parent,
                    year_fraction,
                    (curve, fixings),
                    (market.observation_date, market.snapshot),
                    out_fixings.as_deref_mut(),
                )?;
                let (_, _, economics) = coupon_economics(schedule, false)?;
                let settlement = settle_floating_rate_amount(
                    &economics,
                    1.0,
                    index_rate,
                    index_rate,
                    year_fraction,
                )?;
                if let Some(c) = cache.as_deref_mut() {
                    c.components.push(CachedFloatComponent {
                        reset_date,
                        is_overnight: false,
                        component_fraction: year_fraction,
                        single_segment_rates: (index_rate, index_rate),
                    });
                }
                settlement.all_in_rate * year_fraction
            } else if is_overnight {
                let (reset_date, index_rate, raw_rate) = project_single_overnight_period(
                    schedule,
                    parent,
                    year_fraction,
                    (curve, fixings),
                    (market.observation_date, market.snapshot),
                    &mut ov_resolver,
                    out_fixings.as_deref_mut(),
                )?;
                let (_, _, economics) = coupon_economics(schedule, true)?;
                let settlement = settle_floating_rate_amount(
                    &economics,
                    1.0,
                    index_rate,
                    raw_rate,
                    year_fraction,
                )?;
                if let Some(c) = cache.as_deref_mut() {
                    c.components.push(CachedFloatComponent {
                        reset_date,
                        is_overnight: true,
                        component_fraction: year_fraction,
                        single_segment_rates: (index_rate, raw_rate),
                    });
                }
                settlement.all_in_rate * year_fraction
            } else {
                let mut accum = 0.0;
                for component in reset_components(schedule, *parent) {
                    let component_fraction = if component.accrual_start == parent.accrual_start
                        && component.accrual_end == parent.accrual_end
                    {
                        year_fraction
                    } else {
                        let comp_ctx = DayCountContext {
                            end_is_termination_date: Some(
                                schedule.terminal_accrual_end == Some(component.accrual_end),
                            ),
                            ..parent_ctx
                        };
                        floating_year_fraction_with_ctx(
                            schedule,
                            parent,
                            comp_ctx,
                            component.accrual_start,
                            component.accrual_end,
                        )?
                    };
                    let segment = FloatingAccrualSegment {
                        start: component.accrual_start,
                        end: component.accrual_end,
                        notional: Decimal::ONE,
                        year_fraction: component_fraction,
                    };
                    let (reset_date, observation) = component_observation(schedule, &component)?;
                    let comp_overnight =
                        matches!(observation, FloatingRateObservation::Overnight { .. });
                    let fixing_sink = if let Some(dest) = out_fixings.as_deref_mut() {
                        dest
                    } else {
                        scratch_fixings.clear();
                        &mut scratch_fixings
                    };
                    let indices = project_segment_indices(
                        schedule,
                        &component,
                        &[segment],
                        &observation,
                        (curve, fixings),
                        (market.observation_date, market.snapshot),
                        fixing_sink,
                    )?;
                    let (_, _, economics) = coupon_economics(schedule, comp_overnight)?;
                    let (index_rate, raw_rate) = indices[0];
                    let settlement = settle_floating_rate_amount(
                        &economics,
                        1.0,
                        index_rate,
                        raw_rate,
                        component_fraction,
                    )?;
                    if let Some(c) = cache.as_deref_mut() {
                        c.components.push(CachedFloatComponent {
                            reset_date,
                            is_overnight: comp_overnight,
                            component_fraction,
                            single_segment_rates: (index_rate, raw_rate),
                        });
                    }
                    accum += settlement.all_in_rate * component_fraction;
                }
                accum
            };
            if let Some(c) = cache.as_deref_mut() {
                let comp_len = c.components.len() - comp_start;
                c.periods.push(CachedFloatPeriod {
                    parent_year_fraction: year_fraction,
                    comp_start,
                    comp_len,
                });
            }
            out.push(ProjectedPeriodRate {
                accrual_start: parent.accrual_start,
                accrual_end: parent.accrual_end,
                payment_date: parent.payment_date,
                year_fraction,
                rate: if year_fraction > 0.0 {
                    total_rate_accrual / year_fraction
                } else {
                    0.0
                },
                is_floating: true,
            });
        }
    }
    if !fixed_schedules.is_empty() && !float_schedules.is_empty() {
        out.sort_by_key(|p| p.accrual_end);
    }
    Ok(out)
}

/// Determine each contractual coupon's accrual and annualized rate for annuities and sculpting.
pub(crate) fn project_coupon_period_rates(
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
    market: ResolvedFloatMarket<'_>,
) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
    project_coupon_period_rates_inner(fixed_schedules, float_schedules, market, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::FloatingLegCompounding;
    use finstack_quant_core::dates::{DayCount, calendar_by_id_strict};
    use time::Month;

    #[test]
    fn overnight_fixing_policy_uses_valuation_cutoff_not_curve_base() {
        let base = Date::from_calendar_date(2025, Month::January, 2).expect("base");
        let past = Date::from_calendar_date(2025, Month::January, 3).expect("past");
        let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
        let future = Date::from_calendar_date(2025, Month::January, 7).expect("future");
        let cont_rate = 360.0 * (0.04_f64 / 360.0).ln_1p();
        let curve =
            ForwardCurve::flat("TEST-ON", base, cont_rate, DayCount::Act360).expect("curve");
        let complete = ScalarTimeSeries::new(
            "FIXING:TEST-ON",
            vec![(past, 0.051), (as_of, 0.052), (future, 0.99)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series");
        for (date, expected) in [(past, 0.051), (as_of, 0.052), (future, 0.04)] {
            let actual = observed_overnight_rate(
                (date, date.next_day().expect("next day")),
                360.0,
                Some(&curve),
                Some(&complete),
                "TEST-ON",
                as_of,
                true,
            )
            .expect("realized or projected rate");
            assert!((actual - expected).abs() < 1e-12);
        }
        let unpublished = observed_overnight_rate(
            (as_of, future),
            360.0,
            Some(&curve),
            None,
            "TEST-ON",
            as_of,
            false,
        )
        .expect("unpublished valuation-day fixing projects");
        assert!((unpublished - 0.04).abs() < 1e-12);
    }

    #[test]
    fn overnight_history_diagnostics_use_valuation_date_after_curve_base() {
        let base = Date::from_calendar_date(2025, Month::January, 2).expect("base");
        let observation = Date::from_calendar_date(2025, Month::January, 3).expect("observation");
        let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
        let curve = ForwardCurve::flat("TEST-ON", base, 0.04, DayCount::Act360).expect("curve");
        let incomplete = ScalarTimeSeries::new(
            "FIXING:TEST-ON",
            vec![(base, 0.04)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("incomplete history");
        for history in [None, Some(&incomplete)] {
            let error = observed_overnight_rate(
                (observation, as_of),
                360.0,
                Some(&curve),
                history,
                "TEST-ON",
                as_of,
                true,
            )
            .expect_err("past observations require exact history");
            assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
            let message = error.to_string();
            assert!(message.contains("TEST-ON") && message.contains("2025-01-03"));
            assert!(message.contains("valuation date: 2025-01-06"));
            assert!(!message.contains("curve base"));
            if history.is_none() {
                assert!(message.contains("FIXING:TEST-ON"));
            } else {
                assert!(message.contains("no exact observation"));
            }
        }
    }

    #[test]
    fn overnight_projection_converts_curve_basis_but_preserves_observed_fixings() {
        let past = Date::from_calendar_date(2025, Month::January, 3).expect("past fixing");
        let base = Date::from_calendar_date(2025, Month::January, 6).expect("curve base");
        let future = Date::from_calendar_date(2025, Month::January, 7).expect("future fixing");
        let cont_rate = 365.0 * (0.04_f64 / 365.0).ln_1p();
        let curve =
            ForwardCurve::flat("TEST-ON", base, cont_rate, DayCount::Act365F).expect("curve");
        let fixings = ScalarTimeSeries::new(
            "FIXING:TEST-ON",
            vec![(past, 0.041), (base, 0.042)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("observed ACT/360 fixings");
        for (date, expected) in [(past, 0.041), (base, 0.042)] {
            let actual = observed_overnight_rate(
                (date, date.next_day().expect("next date")),
                360.0,
                Some(&curve),
                Some(&fixings),
                "TEST-ON",
                curve.base_date(),
                true,
            )
            .expect("observed fixing");
            assert!((actual - expected).abs() < 1e-14);
        }
        let projected = observed_overnight_rate(
            (future, future.next_day().expect("next date")),
            360.0,
            Some(&curve),
            Some(&fixings),
            "TEST-ON",
            curve.base_date(),
            true,
        )
        .expect("projected ACT/360 fixing");
        assert!((projected - 0.04 * 360.0 / 365.0).abs() < 1e-12);
    }

    #[test]
    fn overnight_replay_propagates_curve_range_errors() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::January, 3).expect("valid date");
        let curve = ForwardCurve::builder("TEST-ON")
            .base_date(base)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (1.0 / 360.0, (-0.05_f64 / 360.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("valid forward curve");
        let calendar = calendar_by_id_strict("weekends_only").expect("calendar registered");

        let observations = OvernightObservationSchedule::compile(
            base,
            end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            calendar,
        )
        .expect("observation schedule");
        let err = observations
            .accumulator(360.0, OvernightRateConstraints::default())
            .and_then(|mut acc| {
                observations.advance(&mut acc, end, |slice| {
                    observed_overnight_rate(
                        (slice.observation_date, slice.observation_end),
                        360.0,
                        Some(&curve),
                        None,
                        "TEST-ON",
                        curve.base_date(),
                        false,
                    )
                })
            })
            .expect_err("out-of-range observation must error");

        assert!(
            matches!(err, finstack_quant_core::Error::Input(_))
                || err.to_string().contains("exceeds")
                || err.to_string().contains("knot")
                || err.to_string().contains("range")
                || err.to_string().contains("extrapolat")
                || err.to_string().contains("Out"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn overnight_lookback_replay_propagates_curve_range_errors() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let start = Date::from_calendar_date(2025, Month::January, 6).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::January, 7).expect("valid date");
        let curve = ForwardCurve::builder("TEST-ON")
            .base_date(base)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (2.0 / 360.0, (-0.05_f64 / 180.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("valid forward curve");
        let calendar = calendar_by_id_strict("weekends_only").expect("calendar registered");

        let observations = OvernightObservationSchedule::compile(
            start,
            end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 },
            calendar,
        )
        .expect("observation schedule");
        let err = observations
            .accumulator(360.0, OvernightRateConstraints::default())
            .and_then(|mut acc| {
                observations.advance(&mut acc, end, |slice| {
                    observed_overnight_rate(
                        (slice.observation_date, slice.observation_end),
                        360.0,
                        Some(&curve),
                        None,
                        "TEST-ON",
                        curve.base_date(),
                        false,
                    )
                })
            })
            .expect_err("out-of-range observation must error");

        assert!(
            matches!(err, finstack_quant_core::Error::Input(_))
                || err.to_string().contains("exceeds")
                || err.to_string().contains("knot")
                || err.to_string().contains("range")
                || err.to_string().contains("extrapolat")
                || err.to_string().contains("Out"),
            "unexpected error: {err}"
        );
    }

    fn custom_variable_term_float_spec(
        pay_frequency: finstack_quant_core::dates::Tenor,
        reset_frequency: finstack_quant_core::dates::Tenor,
        day_count: DayCount,
        end_of_month: bool,
    ) -> crate::builder::specs::FloatingCouponSpec {
        crate::builder::specs::FloatingCouponSpec {
            rate_spec: crate::builder::specs::FloatingRateSpec {
                index_id: "CUSTOM-VAR-TERM".into(),
                forward_curve_id: "CUSTOM-FWD".into(),
                spread_bp: Decimal::ZERO,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: Default::default(),
                reset_frequency,
                index_tenor: None,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: None,
                overnight_basis: None,
                index_day_count: None,
            },
            coupon_type: crate::builder::specs::CouponType::Cash,
            schedule: crate::builder::specs::ScheduleParams {
                frequency: pay_frequency,
                day_count,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: finstack_quant_core::dates::StubKind::None,
                end_of_month,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: crate::builder::specs::RollRule::None,
            },
        }
    }

    fn build_term_reset_schedule(
        issue: Date,
        maturity: Date,
        spec: crate::builder::specs::FloatingCouponSpec,
        reset_starts: Vec<Date>,
        market: &finstack_quant_core::market_data::context::MarketContext,
        mid_draw: Option<Date>,
        level_payment: bool,
    ) -> crate::builder::CashFlowSchedule {
        let mut builder = crate::builder::CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::from_decimal(Decimal::from(1_000_000), Currency::USD),
                issue,
                maturity,
            )
            .term_reset_starts(reset_starts)
            .floating_cf(spec);
        if let Some(draw_date) = mid_draw {
            let _ = builder.add_principal_event(
                draw_date,
                draw_date,
                Money::from_decimal(Decimal::from(100_000), Currency::USD),
                None,
                CFKind::Notional,
            );
        }
        if level_payment {
            let _ = builder.amortization(crate::builder::specs::AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: None,
                reset_policy: crate::builder::specs::LevelPaymentResetPolicy::ReamortizeOnReset,
            });
        }
        builder.build(Some(market)).expect("build schedule")
    }

    #[test]
    fn term_reset_starts_thirty360_eom_uses_component_accrual_across_segments_and_level_payment() {
        let issue = Date::from_calendar_date(2025, Month::January, 31).expect("issue");
        let feb28 = Date::from_calendar_date(2025, Month::February, 28).expect("feb28");
        let mar15 = Date::from_calendar_date(2025, Month::March, 15).expect("mar15");
        let mar31 = Date::from_calendar_date(2025, Month::March, 31).expect("mar31");
        let apr30 = Date::from_calendar_date(2025, Month::April, 30).expect("apr30");
        let may31 = Date::from_calendar_date(2025, Month::May, 31).expect("may31");
        let jun30 = Date::from_calendar_date(2025, Month::June, 30).expect("jun30");
        let maturity = Date::from_calendar_date(2025, Month::July, 31).expect("maturity");

        let curve = ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act360).expect("curve");
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(curve.clone())
            .expect("market");
        let spec = custom_variable_term_float_spec(
            finstack_quant_core::dates::Tenor::quarterly(),
            finstack_quant_core::dates::Tenor::monthly(),
            DayCount::Thirty360,
            true,
        );
        let reset_starts = vec![issue, feb28, mar31, apr30, may31, jun30];

        let expected_component = project_index_rate(&curve, feb28, mar31, 30.0 / 360.0)
            .expect("component-scoped 30/360 rate");
        let wrong_parent_scoped = project_index_rate(&curve, feb28, mar31, 32.0 / 360.0)
            .expect("parent-scoped 32/360 rate");
        assert!((expected_component - wrong_parent_scoped).abs() > 3e-3);

        for level_payment in [false, true] {
            let one_seg = build_term_reset_schedule(
                issue,
                maturity,
                spec.clone(),
                reset_starts.clone(),
                &market,
                None,
                level_payment,
            );
            let two_seg = build_term_reset_schedule(
                issue,
                maturity,
                spec.clone(),
                reset_starts.clone(),
                &market,
                Some(mar15),
                level_payment,
            );
            let one_seg_rates: Vec<f64> = one_seg
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(feb28))
                .map(|f| f.get_rate().expect("floating rate"))
                .collect();
            let two_seg_rates: Vec<f64> = two_seg
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(feb28))
                .map(|f| f.get_rate().expect("floating rate"))
                .collect();

            assert_eq!(one_seg_rates.len(), 1);
            assert_eq!(two_seg_rates.len(), 2);
            assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
            assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
            assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
        }
    }

    #[test]
    fn term_reset_starts_act365l_across_leap_year_uses_component_denominator() {
        let issue = Date::from_calendar_date(2023, Month::July, 1).expect("issue");
        let aug15 = Date::from_calendar_date(2023, Month::August, 15).expect("aug15");
        let oct01 = Date::from_calendar_date(2023, Month::October, 1).expect("oct01");
        let jan01 = Date::from_calendar_date(2024, Month::January, 1).expect("jan01");
        let apr01 = Date::from_calendar_date(2024, Month::April, 1).expect("apr01");
        let maturity = Date::from_calendar_date(2024, Month::July, 1).expect("maturity");

        let curve =
            ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act365F).expect("curve");
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(curve.clone())
            .expect("market");
        let spec = custom_variable_term_float_spec(
            finstack_quant_core::dates::Tenor::annual(),
            finstack_quant_core::dates::Tenor::quarterly(),
            DayCount::Act365L,
            false,
        );
        let reset_starts = vec![issue, oct01, jan01, apr01];

        let expected_component = project_index_rate(&curve, issue, oct01, 92.0 / 365.0)
            .expect("component-scoped 92/365 rate");
        let wrong_parent_scoped = project_index_rate(&curve, issue, oct01, 92.0 / 366.0)
            .expect("parent-scoped 92/366 rate");
        assert!((expected_component - wrong_parent_scoped).abs() > 1e-4);

        let one_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec.clone(),
            reset_starts.clone(),
            &market,
            None,
            false,
        );
        let two_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec,
            reset_starts,
            &market,
            Some(aug15),
            false,
        );
        let one_seg_rates: Vec<f64> = one_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();
        let two_seg_rates: Vec<f64> = two_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();

        assert_eq!(one_seg_rates.len(), 1);
        assert_eq!(two_seg_rates.len(), 2);
        assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
    }

    #[test]
    fn term_reset_starts_one_one_uses_unit_component_accrual() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("issue");
        let jan15 = Date::from_calendar_date(2025, Month::January, 15).expect("jan15");
        let feb01 = Date::from_calendar_date(2025, Month::February, 1).expect("feb01");
        let mar01 = Date::from_calendar_date(2025, Month::March, 1).expect("mar01");
        let maturity = Date::from_calendar_date(2025, Month::April, 1).expect("maturity");

        let curve = ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act360).expect("curve");
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(curve.clone())
            .expect("market");
        let spec = custom_variable_term_float_spec(
            finstack_quant_core::dates::Tenor::quarterly(),
            finstack_quant_core::dates::Tenor::monthly(),
            DayCount::OneOne,
            false,
        );
        let reset_starts = vec![issue, feb01, mar01];

        let expected_component =
            project_index_rate(&curve, issue, feb01, 1.0).expect("component-scoped 1.0 rate");
        let wrong_parent_scoped = project_index_rate(&curve, issue, feb01, 31.0 / 90.0)
            .expect("parent-prorated 31/90 rate");
        assert!((expected_component - wrong_parent_scoped).abs() > 8e-3);

        let one_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec.clone(),
            reset_starts.clone(),
            &market,
            None,
            false,
        );
        let two_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec,
            reset_starts,
            &market,
            Some(jan15),
            false,
        );
        let one_seg_rates: Vec<f64> = one_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();
        let two_seg_rates: Vec<f64> = two_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();

        assert_eq!(one_seg_rates.len(), 1);
        assert_eq!(two_seg_rates.len(), 2);
        assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
    }
}
