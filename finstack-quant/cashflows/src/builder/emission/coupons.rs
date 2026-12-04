//! Coupon cashflow emission (fixed and floating).

use crate::builder::FloatingLegCompounding;
use crate::builder::orchestrator::BuildState;
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::builder::floating_replay::settle_floating_rate_amount;
use crate::builder::overnight::overnight_day_count_basis;
use crate::builder::overnight::{OvernightObservationSchedule, OvernightRateConstraints};
use crate::builder::rate_helpers::{
    apply_bp_bounds, calculate_floating_rate, observed_index_fixing, project_index_rate,
    project_overnight_rate,
};
use crate::builder::{FloatingCouponEconomics, FloatingRateObservation, SchedulePeriod};

use crate::builder::compiler::{FixedSchedule, FloatSchedule};
use crate::builder::periods::compute_reset_date;
use finstack_quant_core::decimal::f64_to_decimal;

/// Add a PIK cashflow if the amount is strictly positive.
///
/// Returns the PIK amount for outstanding balance tracking (`0.0` when no
/// flow was added).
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
) -> finstack_quant_core::Result<Decimal> {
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
        Ok(pik_amt)
    } else {
        Ok(Decimal::ZERO)
    }
}

/// Resolve the overnight rate for a single observation date, seamlessly mixing
/// realized historical fixings with curve-projected forwards.
///
/// Seasoned compounding windows (ARRC 2020 SOFR conventions; ISDA 2021
/// Supp. 70 §7.1(g)) contain observation dates on both sides of the valuation
/// date: realized fixings before it and projected forwards after it. Both
/// carry the same `(rate, days)` weighting in the compounding product.
///
/// - `obs_date < as_of`: realized fixing, resolved exactly from the
///   `FIXING:{index_id}` series. Weekend/holiday carry is represented by the
///   observation day weight, so a missing business-day publication is an
///   error rather than permission to reuse an arbitrarily old rate. Missing
///   history diagnostics identify the observation and valuation dates. An incomplete
///   supplied series remains an error even when a fallback is configured.
/// - `obs_date == as_of`: a published same-day fixing (exact-date match)
///   is preferred when present — today's fixing may or may not be published
///   yet; otherwise the rate is projected on the curve's clock.
/// - `obs_date > as_of`: the overnight forward is projected from the
///   calendar observation interval, with both endpoints on the curve's clock.
fn observed_overnight_rate(
    obs_date: Date,
    day_count_basis: f64,
    fwd: &ForwardCurve,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if let Some(fixing) = observed_index_fixing(obs_date, fixings, index_id, as_of)? {
        return Ok(fixing);
    }
    project_overnight_rate(fwd, obs_date, day_count_basis)
}

/// Prevent a projection fallback from replacing incomplete supplied history.
///
/// Whenever a historical fixing series is supplied and a valuation cutoff is
/// known (explicit `observation_date` or the resolved curve's base date), every
/// strictly pre-cutoff observation must exist in that series under every fallback policy.
fn require_supplied_historical_fixings(
    observation: &FloatingRateObservation,
    observation_date: Option<Date>,
    curve: Option<&ForwardCurve>,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
) -> finstack_quant_core::Result<()> {
    let (Some(fixings), Some(as_of)) = (
        fixings,
        observation_date.or_else(|| curve.map(ForwardCurve::base_date)),
    ) else {
        return Ok(());
    };
    let require_historical =
        |date| observed_index_fixing(date, Some(fixings), index_id, as_of).map(drop);
    match observation {
        FloatingRateObservation::Term { reset_date, .. } => require_historical(*reset_date),
        FloatingRateObservation::Overnight { schedule, .. } => schedule
            .observations()
            .iter()
            .try_for_each(|slice| require_historical(slice.observation_date)),
    }
}

/// Identify whether a failed projection lacked an underlying market input.
///
/// Fallback policies (`SpreadOnly`, `FixedRate`) may recover only an absent
/// forward curve, a pre-cutoff observation without any `FIXING:` series, or a
/// forward observation prior to the supplied curve's base date. Computational,
/// day-count, or curve-range failures on supplied curves propagate directly.
fn is_absent_market_source(
    observation: &FloatingRateObservation,
    observation_date: Option<Date>,
    curve: Option<&ForwardCurve>,
    fixings: Option<&ScalarTimeSeries>,
) -> bool {
    let Some(curve) = curve else {
        return true;
    };
    let as_of = observation_date.unwrap_or(curve.base_date());
    let curve_base = curve.base_date();
    let lacks_source =
        |obs: Date| (obs < as_of && fixings.is_none()) || (obs >= as_of && obs < curve_base);
    match observation {
        FloatingRateObservation::Term { reset_date, .. } => lacks_source(*reset_date),
        FloatingRateObservation::Overnight { schedule, .. } => schedule
            .observations()
            .iter()
            .any(|slice| lacks_source(slice.observation_date)),
    }
}

/// Split a contractual Decimal coupon total into `(cash, pik)` legs with the
/// rounding residual allocated to PIK so `cash + pik == total`.
fn split_cash_pik_decimal(
    total: Decimal,
    cash_fraction: Decimal,
    pik_fraction: Decimal,
    context: &str,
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
    Ok((cash, pik))
}

/// Emit fixed coupon cashflows on a specific date.
///
/// Processes all fixed coupon schedules for the given date, computing coupon
/// amounts based on outstanding balances and splitting into cash/PIK according
/// to the coupon type. Cash and PIK flows are appended directly into the
/// provided `out_flows` buffer to avoid per-date allocations.
///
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
    /// Contractual accrual metadata of the last emitted coupon slice on `d`.
    pub(crate) last_accrual: Option<CashFlowAccrual>,
}

impl PeriodCouponSummary {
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

/// Emit fixed coupon cashflows on a specific date.
///
/// # Returns
///
/// [`PeriodCouponSummary`] capturing total cash interest, PIK to capitalize,
/// cash flow indices, and period rate metadata for date `d`.
pub(crate) fn emit_fixed_coupons_on(
    d: Date,
    fixed_schedules: &[FixedSchedule],
    ccy: Currency,
    state: &mut BuildState,
) -> finstack_quant_core::Result<PeriodCouponSummary> {
    let BuildState {
        flows: out_flows,
        outstanding_history,
        outstanding: outstanding_fallback,
        ..
    } = state;
    let outstanding_fallback = *outstanding_fallback;
    let mut summary = PeriodCouponSummary::default();

    for schedule in fixed_schedules {
        let spec = &schedule.spec;
        let calendar = schedule.calendar;
        let first = schedule
            .periods
            .partition_point(|entry| entry.period.accrual_end < d);
        for entry in schedule.periods[first..]
            .iter()
            .take_while(|entry| entry.period.accrual_end == d)
        {
            let period = &entry.period;
            let d = period.payment_date;
            for (accrual_start, accrual_end, base_out) in super::balances::balance_segments(
                outstanding_history,
                period.accrual_start,
                period.accrual_end,
                outstanding_fallback,
            ) {
                let is_stub = entry.is_stub;
                let is_termination_date = schedule.terminal_accrual_end == Some(accrual_end);

                let day_count_ctx = crate::builder::periods::period_day_count_context(
                    period,
                    calendar,
                    crate::builder::periods::AccrualConventions {
                        grid_anchor: (spec.schedule.day_count == DayCount::ActActIsma)
                            .then_some(schedule.grid_anchor),
                        ..crate::builder::periods::AccrualConventions::from_schedule(&spec.schedule)
                    },
                    is_termination_date,
                )?;
                let coupon_period = day_count_ctx.coupon_period;
                let is_icma = spec.schedule.day_count == DayCount::ActActIsma;
                let mut nominal_dates = Vec::new();
                let mut reference = coupon_period;
                if is_icma
                    && coupon_period.is_some_and(|(lo, hi)| accrual_start < lo || accrual_end > hi)
                {
                    crate::builder::date_generation::visit_icma_periods(
                        accrual_start,
                        accrual_end,
                        day_count_ctx,
                        Some(spec.schedule.end_of_month),
                        Some(schedule.grid_anchor),
                        |lo, hi| {
                            if nominal_dates.is_empty() {
                                nominal_dates.push(lo);
                            }
                            nominal_dates.push(hi);
                            Ok(())
                        },
                    )?;
                    reference = match nominal_dates.as_slice() {
                        [lo, hi] => Some((*lo, *hi)),
                        _ => None,
                    };
                }
                let context =
                    super::accrual_context_state(&spec.schedule, reference, is_termination_date)?;
                let accrual = if nominal_dates.len() > 2 {
                    CashFlowAccrual::from_nominal_dates(
                        accrual_start,
                        accrual_end,
                        spec.schedule.day_count,
                        None,
                        context,
                        nominal_dates,
                    )
                } else {
                    CashFlowAccrual::new(
                        accrual_start,
                        accrual_end,
                        spec.schedule.day_count,
                        None,
                        context,
                    )
                }?;

                let yf = if is_icma {
                    accrual.year_fraction()
                } else {
                    crate::builder::periods::contractual_accrual(
                        spec.schedule.day_count,
                        (period.accrual_start, period.accrual_end),
                        accrual_start,
                        accrual_end,
                        day_count_ctx,
                    )
                }?;

                let yf_dec = f64_to_decimal(yf)?;
                let coupon_total_dec = base_out
                    .checked_mul(spec.rate)
                    .and_then(|amount| amount.checked_mul(yf_dec))
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "fixed coupon amount exceeds Decimal range".into(),
                        )
                    })?;

                let (cash_fraction, pik_fraction) = spec.coupon_type.split_parts()?;
                let (cash_amt_dec, pik_amt_dec) =
                    split_cash_pik_decimal(coupon_total_dec, cash_fraction, pik_fraction, "fixed")?;

                let rate_f64 = spec.rate.as_f64();
                // Gate on cash split, not amount sign, so negative-rate coupons emit.
                if cash_fraction > Decimal::ZERO {
                    let kind = if is_stub { CFKind::Stub } else { CFKind::Fixed };
                    let idx = out_flows.len();
                    out_flows.push(
                        CashFlowParams::new(
                            d,
                            None,
                            Money::from_decimal(cash_amt_dec, ccy),
                            kind,
                            yf,
                            Some(rate_f64),
                        )
                        .with_accrual(accrual.clone())
                        .build()?,
                    );
                    summary.cash_flow_indices.push(idx);
                    summary.cash_interest = summary
                        .cash_interest
                        .checked_add(cash_amt_dec)
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "accumulated fixed cash coupon exceeds Decimal range".into(),
                            )
                        })?;
                }
                summary.effective_rate = Some(rate_f64);
                summary.year_fraction = Some(yf);
                summary.last_accrual = Some(accrual.clone());

                // A PIK row is dated at its capitalization, the parent's actual
                // accrual end, not the cash payment date (record
                // CORE-CONVENTIONS-015 #6; CASHFLOWS-005 #10).
                let pik_added = add_pik_flow_if_nonzero(
                    out_flows,
                    period.accrual_end,
                    pik_amt_dec,
                    ccy,
                    Some(rate_f64),
                    yf,
                    accrual,
                )?;
                summary.pik_interest =
                    summary.pik_interest.checked_add(pik_added).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "accumulated PIK principal exceeds Decimal range".into(),
                        )
                    })?;
            }
        }
    }
    Ok(summary)
}

/// Per-build market data resolved once for floating coupon emission.
///
/// Both slices are aligned index-for-index with the builder's float
/// schedules; entries are `None` when the `MarketContext` lacks the
/// corresponding curve or `FIXING:{index_id}` series.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedFloatMarket<'a> {
    /// Explicit observation cutoff; absent for curve-base projection builds.
    pub(crate) observation_date: Option<Date>,
    /// Forward curves, one per float schedule.
    pub(crate) curves: &'a [Option<std::sync::Arc<ForwardCurve>>],
    /// Historical fixing series (`FIXING:{index_id}`), one per float schedule.
    pub(crate) fixings: &'a [Option<&'a ScalarTimeSeries>],
}

#[derive(Clone, Copy)]
struct FloatingAccrualSegment {
    start: Date,
    end: Date,
    notional: Decimal,
    year_fraction: f64,
}

fn floating_accrual_context(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    end: Date,
) -> finstack_quant_core::Result<finstack_quant_core::dates::DayCountContext<'static>> {
    crate::builder::periods::period_day_count_context(
        period,
        schedule.calendar,
        crate::builder::periods::AccrualConventions::from_schedule(&schedule.spec.schedule),
        schedule.terminal_accrual_end == Some(end),
    )
}

fn floating_year_fraction(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    crate::builder::periods::contractual_accrual(
        schedule.spec.schedule.day_count,
        (period.accrual_start, period.accrual_end),
        start,
        end,
        floating_accrual_context(schedule, period, end)?,
    )
}

/// Project each segment's raw and constrained index rates with one period replay.
fn project_segment_indices(
    schedule: &FloatSchedule,
    period: &SchedulePeriod,
    segments: &[FloatingAccrualSegment],
    observation: &FloatingRateObservation,
    resolved: (Option<&ForwardCurve>, Option<&ScalarTimeSeries>),
    observation_date: Option<Date>,
    projected_fixings: &mut Vec<crate::fixings::ProjectedFixing>,
) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
    let (curve, fixings) = resolved;
    let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
    let index_id = schedule.spec.rate_spec.index_id.as_str();
    let series_id = fixing_series_id(index_id);
    let curve = curve.ok_or_else(|| {
        finstack_quant_core::Error::Input(InputError::NotFound {
            id: format!(
                "forward curve '{forward_curve_id}' not found for coupon ending {}",
                period.accrual_end
            ),
        })
    })?;
    let as_of = observation_date.unwrap_or(curve.base_date());
    match observation {
        FloatingRateObservation::Term { reset_date, .. } => {
            let index_rate = if let Some(fixing) =
                observed_index_fixing(*reset_date, fixings, index_id, as_of)?
            {
                fixing
            } else {
                project_index_rate(
                    *reset_date,
                    curve,
                    period.accrual_start,
                    period.accrual_end,
                    floating_year_fraction(
                        schedule,
                        period,
                        period.accrual_start,
                        period.accrual_end,
                    )?,
                )?
            };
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
            let mut accumulator = observations.accumulator(*day_count_basis, *constraints)?;
            let mut raw_fixings = finstack_quant_core::FxHashMap::default();
            for slice in observations.observations() {
                if raw_fixings.contains_key(&slice.observation_date) {
                    continue;
                }
                // Carry weights do not change a published one-day index fixing.
                let rate = observed_overnight_rate(
                    slice.observation_date,
                    *day_count_basis,
                    curve,
                    fixings,
                    index_id,
                    as_of,
                )?;
                raw_fixings.insert(slice.observation_date, rate);
                projected_fixings.push(crate::fixings::ProjectedFixing {
                    series_id: series_id.clone(),
                    date: slice.observation_date,
                    value: Some(rate),
                });
            }
            let mut rates = Vec::with_capacity(segments.len());
            let mut previous_constrained = 0.0;
            let mut previous_projected = 0.0;
            for segment in segments {
                let replay = observations.advance(&mut accumulator, segment.end, |slice| {
                    raw_fixings
                        .get(&slice.observation_date)
                        .copied()
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "compiled overnight observation is missing its raw fixing".into(),
                            )
                        })
                })?;
                let elapsed =
                    floating_year_fraction(schedule, period, period.accrual_start, segment.end)?;
                let constrained = replay.constrained_rate * elapsed;
                let projected = replay.projected_rate * elapsed;
                rates.push(if segment.year_fraction == 0.0 {
                    (0.0, 0.0)
                } else {
                    (
                        (constrained - previous_constrained) / segment.year_fraction,
                        (projected - previous_projected) / segment.year_fraction,
                    )
                });
                previous_constrained = constrained;
                previous_projected = projected;
            }

            let final_index_rate = accumulator.result()?.constrained_rate;
            let params = &schedule.rate_params;
            let mut affine_params = params.clone();
            affine_params.index_floor_bp = None;
            affine_params.index_cap_bp = None;
            affine_params.all_in_floor_bp = None;
            affine_params.all_in_cap_bp = None;
            let mut final_params = params.clone();
            if constraints.application == crate::builder::OvernightIndexConstraintApplication::Daily
            {
                // Daily index bounds have already been applied before compounding.
                final_params.index_floor_bp = None;
                final_params.index_cap_bp = None;
            }
            // Period bounds apply once to the completed coupon. Allocate their
            // final rate adjustment over contractual accrual time, preserving
            // the original daily compounded increments as principal changes.
            let adjustment = (calculate_floating_rate(final_index_rate, &final_params)
                - calculate_floating_rate(final_index_rate, &affine_params))
                / params.gearing;
            for (constrained, _) in &mut rates {
                *constrained += adjustment;
            }
            Ok(rates)
        }
    }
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
/// realized index fixings from `market.fixings`, the per-schedule
/// `FIXING:{index_id}` series aligned with `market.curves` (exact-date
/// observations for both overnight and term resets). The cutoff is the curve
/// base date under `build` and `as_of` under `build_as_of`. A failed
/// projection, including pre-cutoff observations with no series, routes the
/// whole coupon through the spec's [`crate::builder::FloatingRateFallback`]
/// policy.
///
/// # Returns
///
/// [`PeriodCouponSummary`] capturing total cash interest, PIK to capitalize,
/// cash flow indices, and period rate metadata for date `d`.
pub(crate) fn emit_float_coupons_on(
    d: Date,
    float_schedules: &[FloatSchedule],
    ccy: Currency,
    market: ResolvedFloatMarket<'_>,
    state: &mut BuildState,
) -> finstack_quant_core::Result<PeriodCouponSummary> {
    let BuildState {
        flows: out_flows,
        projected_fixings,
        outstanding_history,
        outstanding: outstanding_fallback,
        ..
    } = state;
    let outstanding_fallback = *outstanding_fallback;
    let mut summary = PeriodCouponSummary::default();
    for ((schedule, resolved_curve), resolved_fixing) in float_schedules
        .iter()
        .zip(market.curves)
        .zip(market.fixings)
    {
        let spec = &schedule.spec;
        let first = schedule
            .periods
            .partition_point(|entry| entry.period.accrual_end < d);
        for entry in schedule.periods[first..]
            .iter()
            .take_while(|entry| entry.period.accrual_end == d)
        {
            let period = &entry.period;
            let segments = super::balances::balance_segments(
                outstanding_history,
                period.accrual_start,
                period.accrual_end,
                outstanding_fallback,
            )
            .into_iter()
            .map(|(start, end, notional)| {
                let year_fraction = floating_year_fraction(schedule, period, start, end)?;
                if !year_fraction.is_finite() || year_fraction < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "floating coupon segment accrual factor must be non-negative and finite"
                            .into(),
                    ));
                }
                Ok(FloatingAccrualSegment {
                    start,
                    end,
                    notional,
                    year_fraction,
                })
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
            let reset_date = compute_reset_date(
                period.accrual_start,
                spec.rate_spec.reset_lag_days,
                spec.schedule.business_day_convention,
                schedule.fixing_calendar,
            )?;
            let params = &schedule.rate_params;
            let observation = if let Some(method) = spec
                .rate_spec
                .compounding
                .filter(FloatingLegCompounding::is_overnight)
            {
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
                if constraints.application
                    == crate::builder::OvernightIndexConstraintApplication::Period
                {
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
            let series_id = fixing_series_id(spec.rate_spec.index_id.as_str());
            match &observation {
                FloatingRateObservation::Term { reset_date, .. } => {
                    projected_fixings.push(crate::fixings::ProjectedFixing {
                        series_id,
                        date: *reset_date,
                        value: None,
                    })
                }
                FloatingRateObservation::Overnight { schedule, .. } => {
                    projected_fixings.extend(schedule.observations().iter().map(|slice| {
                        crate::fixings::ProjectedFixing {
                            series_id: series_id.clone(),
                            date: slice.observation_date,
                            value: None,
                        }
                    }))
                }
            }
            let mut settlement_params = params.clone();
            let indices = match project_segment_indices(
                schedule,
                period,
                &segments,
                &observation,
                (resolved_curve.as_deref(), *resolved_fixing),
                market.observation_date,
                projected_fixings,
            ) {
                Ok(indices) => {
                    if matches!(observation, FloatingRateObservation::Overnight { .. }) {
                        settlement_params.index_floor_bp = None;
                        settlement_params.index_cap_bp = None;
                        settlement_params.all_in_floor_bp = None;
                        settlement_params.all_in_cap_bp = None;
                    }
                    indices
                }
                Err(error) => {
                    require_supplied_historical_fixings(
                        &observation,
                        market.observation_date,
                        resolved_curve.as_deref(),
                        *resolved_fixing,
                        spec.rate_spec.index_id.as_str(),
                    )?;
                    if !is_absent_market_source(
                        &observation,
                        market.observation_date,
                        resolved_curve.as_deref(),
                        *resolved_fixing,
                    ) {
                        return Err(error);
                    }
                    let index_rate = spec.rate_spec.fallback.resolve_with_warning(
                        error,
                        reset_date,
                        params.spread_bp,
                        "Floating rate unavailable, using the configured fallback index rate",
                    )?;
                    let constrained_index =
                        apply_bp_bounds(index_rate, params.index_floor_bp, params.index_cap_bp);
                    vec![(constrained_index, index_rate); segments.len()]
                }
            };
            let (cash_fraction_dec, pik_fraction_dec) = spec.coupon_type.split_parts()?;
            settlement_params.validate()?;
            let economics = FloatingCouponEconomics {
                cash_fraction: cash_fraction_dec.as_f64(),
                pik_fraction: pik_fraction_dec.as_f64(),
                rate_params: settlement_params,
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
                )?;
                period_pik = period_pik.checked_add(pik_dec).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "PIK coupon net amount exceeds the supported decimal range".into(),
                    )
                })?;
                split_amounts.push((cash_dec, pik_dec));
            }
            if period_pik < Decimal::ZERO {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "negative PIK coupon net amount {period_pik} on {}: de-capitalizing PIK is not \
                     supported; floor the all-in rate at zero or use a cash coupon",
                    period.accrual_end,
                )));
            }
            for ((segment, settlement), (cash_dec, pik_dec)) in
                segments.iter().zip(settlements).zip(split_amounts)
            {
                let float_ctx = floating_accrual_context(schedule, period, segment.end)?;
                let accrual = CashFlowAccrual::new(
                    segment.start,
                    segment.end,
                    spec.schedule.day_count,
                    Some(settlement.projected_index_rate),
                    super::accrual_context_state(
                        &spec.schedule,
                        float_ctx.coupon_period,
                        schedule.terminal_accrual_end == Some(segment.end),
                    )?,
                )?;
                if !cash_fraction_dec.is_zero() {
                    let idx = out_flows.len();
                    out_flows.push(
                        CashFlowParams::new(
                            period.payment_date,
                            Some(reset_date),
                            Money::from_decimal(cash_dec, ccy),
                            CFKind::Floating,
                            segment.year_fraction,
                            Some(settlement.all_in_rate),
                        )
                        .with_accrual(accrual.clone())
                        .build()?,
                    );
                    summary.cash_flow_indices.push(idx);
                    summary.cash_interest =
                        summary.cash_interest.checked_add(cash_dec).ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "accumulated floating cash coupon exceeds Decimal range".into(),
                            )
                        })?;
                }
                summary.effective_rate = Some(settlement.all_in_rate);
                summary.year_fraction = Some(segment.year_fraction);
                summary.last_accrual = Some(accrual.clone());
                if !pik_dec.is_zero() {
                    // Signed rows allocate one non-negative contractual PIK
                    // coupon. Every row capitalizes on the same final boundary.
                    out_flows.push(
                        // Dated at its capitalization boundary, not the cash
                        // payment date (record CORE-CONVENTIONS-015 #6).
                        CashFlowParams::new(
                            period.accrual_end,
                            None,
                            Money::zero(ccy),
                            CFKind::Pik,
                            segment.year_fraction,
                            Some(settlement.all_in_rate),
                        )
                        .with_principal_delta(Money::from_decimal(pik_dec, ccy))
                        .with_principal_date(period.accrual_end)
                        .with_accrual(accrual)
                        .build()?,
                    );
                }
            }
            summary.pik_interest =
                summary
                    .pik_interest
                    .checked_add(period_pik)
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "accumulated PIK principal exceeds the supported decimal range".into(),
                        )
                    })?;
        }
    }
    Ok(summary)
}

/// Project exact `(year_fraction, rate)` for every coupon period across compiled
/// fixed and floating schedules, sorted by `accrual_end`.
///
/// Mirrors the exact day-count, ICMA, fixing, forward-curve, overnight
/// compounding, and fallback conventions of [`emit_fixed_coupons_on`] and
/// [`emit_float_coupons_on`].
pub(crate) fn project_coupon_period_rates(
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
    market: ResolvedFloatMarket<'_>,
) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
    let mut out = Vec::new();

    for schedule in fixed_schedules {
        let spec = &schedule.spec;
        let calendar = schedule.calendar;
        let is_icma = spec.schedule.day_count == DayCount::ActActIsma;
        let rate_f64 = spec.rate.as_f64();
        for entry in &schedule.periods {
            let period = &entry.period;
            let is_termination_date = schedule.terminal_accrual_end == Some(period.accrual_end);
            let day_count_ctx = crate::builder::periods::period_day_count_context(
                period,
                calendar,
                crate::builder::periods::AccrualConventions {
                    grid_anchor: is_icma.then_some(schedule.grid_anchor),
                    ..crate::builder::periods::AccrualConventions::from_schedule(&spec.schedule)
                },
                is_termination_date,
            )?;
            let yf = if is_icma {
                let mut nominal_dates = Vec::new();
                let mut reference = day_count_ctx.coupon_period;
                if day_count_ctx
                    .coupon_period
                    .is_some_and(|(lo, hi)| period.accrual_start < lo || period.accrual_end > hi)
                {
                    crate::builder::date_generation::visit_icma_periods(
                        period.accrual_start,
                        period.accrual_end,
                        day_count_ctx,
                        Some(spec.schedule.end_of_month),
                        Some(schedule.grid_anchor),
                        |lo, hi| {
                            if nominal_dates.is_empty() {
                                nominal_dates.push(lo);
                            }
                            nominal_dates.push(hi);
                            Ok(())
                        },
                    )?;
                    reference = match nominal_dates.as_slice() {
                        [lo, hi] => Some((*lo, *hi)),
                        _ => None,
                    };
                }
                let context =
                    super::accrual_context_state(&spec.schedule, reference, is_termination_date)?;
                let accrual = if nominal_dates.len() > 2 {
                    CashFlowAccrual::from_nominal_dates(
                        period.accrual_start,
                        period.accrual_end,
                        spec.schedule.day_count,
                        None,
                        context,
                        nominal_dates,
                    )?
                } else {
                    CashFlowAccrual::new(
                        period.accrual_start,
                        period.accrual_end,
                        spec.schedule.day_count,
                        None,
                        context,
                    )?
                };
                accrual.year_fraction()?
            } else {
                crate::builder::periods::contractual_accrual(
                    spec.schedule.day_count,
                    (period.accrual_start, period.accrual_end),
                    period.accrual_start,
                    period.accrual_end,
                    day_count_ctx,
                )?
            };
            out.push(ProjectedPeriodRate {
                accrual_start: period.accrual_start,
                accrual_end: period.accrual_end,
                payment_date: period.payment_date,
                year_fraction: yf,
                rate: rate_f64,
                is_floating: false,
            });
        }
    }

    let mut scratch_fixings = Vec::new();
    for ((schedule, resolved_curve), resolved_fixing) in float_schedules
        .iter()
        .zip(market.curves)
        .zip(market.fixings)
    {
        let spec = &schedule.spec;
        let params = &schedule.rate_params;
        for entry in &schedule.periods {
            let period = &entry.period;
            let yf =
                floating_year_fraction(schedule, period, period.accrual_start, period.accrual_end)?;
            let segment = FloatingAccrualSegment {
                start: period.accrual_start,
                end: period.accrual_end,
                notional: Decimal::ONE,
                year_fraction: yf,
            };
            let reset_date = compute_reset_date(
                period.accrual_start,
                spec.rate_spec.reset_lag_days,
                spec.schedule.business_day_convention,
                schedule.fixing_calendar,
            )?;
            let observation = if let Some(method) = spec
                .rate_spec
                .compounding
                .filter(FloatingLegCompounding::is_overnight)
            {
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
                if constraints.application
                    == crate::builder::OvernightIndexConstraintApplication::Period
                {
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
            let mut settlement_params = params.clone();
            scratch_fixings.clear();
            let indices = match project_segment_indices(
                schedule,
                period,
                &[segment],
                &observation,
                (resolved_curve.as_deref(), *resolved_fixing),
                market.observation_date,
                &mut scratch_fixings,
            ) {
                Ok(indices) => {
                    if matches!(observation, FloatingRateObservation::Overnight { .. }) {
                        settlement_params.index_floor_bp = None;
                        settlement_params.index_cap_bp = None;
                        settlement_params.all_in_floor_bp = None;
                        settlement_params.all_in_cap_bp = None;
                    }
                    indices
                }
                Err(error) => {
                    require_supplied_historical_fixings(
                        &observation,
                        market.observation_date,
                        resolved_curve.as_deref(),
                        *resolved_fixing,
                        spec.rate_spec.index_id.as_str(),
                    )?;
                    if !is_absent_market_source(
                        &observation,
                        market.observation_date,
                        resolved_curve.as_deref(),
                        *resolved_fixing,
                    ) {
                        return Err(error);
                    }
                    let index_rate = spec.rate_spec.fallback.resolve_with_warning(
                        error,
                        reset_date,
                        params.spread_bp,
                        "Floating rate unavailable, using the configured fallback index rate",
                    )?;
                    let constrained_index =
                        apply_bp_bounds(index_rate, params.index_floor_bp, params.index_cap_bp);
                    vec![(constrained_index, index_rate)]
                }
            };
            let (cash_fraction_dec, pik_fraction_dec) = spec.coupon_type.split_parts()?;
            settlement_params.validate()?;
            let economics = FloatingCouponEconomics {
                cash_fraction: cash_fraction_dec.as_f64(),
                pik_fraction: pik_fraction_dec.as_f64(),
                rate_params: settlement_params,
            };
            let (index_rate, projected_index_rate) = indices.first().copied().unwrap_or((0.0, 0.0));
            let settlement =
                settle_floating_rate_amount(&economics, 1.0, index_rate, projected_index_rate, yf)?;
            out.push(ProjectedPeriodRate {
                accrual_start: period.accrual_start,
                accrual_end: period.accrual_end,
                payment_date: period.payment_date,
                year_fraction: yf,
                rate: settlement.all_in_rate,
                is_floating: true,
            });
        }
    }

    out.sort_by_key(|p| p.accrual_end);
    Ok(out)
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
            let actual =
                observed_overnight_rate(date, 360.0, &curve, Some(&complete), "TEST-ON", as_of)
                    .expect("realized or projected rate");
            assert!((actual - expected).abs() < 1e-12);
        }
        let unpublished = observed_overnight_rate(as_of, 360.0, &curve, None, "TEST-ON", as_of)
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
            let error =
                observed_overnight_rate(observation, 360.0, &curve, history, "TEST-ON", as_of)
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
                date,
                360.0,
                &curve,
                Some(&fixings),
                "TEST-ON",
                curve.base_date(),
            )
            .expect("observed fixing");
            assert!((actual - expected).abs() < 1e-14);
        }
        let projected = observed_overnight_rate(
            future,
            360.0,
            &curve,
            Some(&fixings),
            "TEST-ON",
            curve.base_date(),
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
            .replay(end, 360.0, OvernightRateConstraints::default(), |slice| {
                observed_overnight_rate(
                    slice.observation_date,
                    360.0,
                    &curve,
                    None,
                    "TEST-ON",
                    curve.base_date(),
                )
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
            .replay(end, 360.0, OvernightRateConstraints::default(), |slice| {
                observed_overnight_rate(
                    slice.observation_date,
                    360.0,
                    &curve,
                    None,
                    "TEST-ON",
                    curve.base_date(),
                )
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
}
