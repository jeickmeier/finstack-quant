//! Interest Rate Swap pricing implementation.
//!
//! Provides NPV calculation for vanilla IRS and OIS swaps using multi-curve
//! pricing framework (separate discount and forward curves).
//!
//! # Numerical Stability
//!
//! All PV summations use Neumaier compensated summation to minimize floating-point
//! rounding errors, which is critical for long-dated swaps (30Y+) with many
//! periods. This ensures deterministic, accurate results across platforms.
//!
//! # Shared Infrastructure
//!
//! Leg specifications live in [`crate::swap_legs`], while fixed and floating
//! cashflow schedules are built by [`crate::irs::cashflow`] on top of
//! `finstack-quant-cashflows` and [`finstack_quant_valuations_core::instruments::pricing::overnight`].
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives*. Chapter 7. `docs/REFERENCES.md#hull-options-futures`
//! - Kahan, W. (1965). "Further Remarks on Reducing Truncation Errors." `docs/REFERENCES.md#kahan-1965`

use crate::irs::InterestRateSwap;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use rust_decimal::prelude::ToPrimitive;
use std::sync::{Arc, OnceLock};

use finstack_quant_cashflows::builder::FloatingLegCompounding;

/// Unsigned leg values retained by the discounting model for this request.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LegValues {
    pub(super) fixed: f64,
    pub(super) floating: f64,
    pub(super) annuity: f64,
}

impl LegValues {
    fn net(self, side: PayReceive) -> f64 {
        match side {
            PayReceive::Pay => self.floating - self.fixed,
            PayReceive::Receive => self.fixed - self.floating,
        }
    }
}

impl MetricSeed for LegValues {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(*self);
    }
}

#[derive(Debug, Clone, Copy)]
struct CompiledTermFloatPeriod {
    disc_idx: usize,
    yf: f64,
    fixed_amount: Option<f64>,
    index_start: Date,
    index_end: Date,
    index_alpha: f64,
    index_t: Option<(f64, f64)>,
    base_ell: Option<f64>,
}

type ConditionedFixedLock = Arc<OnceLock<Result<(f64, Vec<f64>)>>>;
type ConditionedFloatLock = Arc<OnceLock<Result<Vec<f64>>>>;

/// Precompiled swap schedules and curve-independent cashflows reused across
/// DV01/BucketedDv01/PV01 bump-and-reprice evaluations.
#[derive(Clone)]
pub(crate) struct IrsRateView {
    side: PayReceive,
    notional_amount: f64,
    spread_decimal: f64,
    discount_curve_id: CurveId,
    forward_curve_id: CurveId,
    projection_source_id: CurveId,
    single_curve_coupled: bool,
    scenario_price_shock_decimal: Option<f64>,
    unique_disc_dates: Arc<Vec<Date>>,
    unique_disc_dfs: Arc<Vec<f64>>,
    unique_disc_times: Option<Arc<Vec<f64>>>,
    disc_clock: (Date, DayCount),
    fwd_clock: Option<(Date, DayCount)>,
    fixed_flows: Arc<Vec<(usize, f64)>>,
    base_fixed_pv: f64,
    base_float_flows: Arc<Vec<(usize, f64)>>,
    base_float_dfs: Arc<Vec<f64>>,
    term_periods: Option<Arc<Vec<CompiledTermFloatPeriod>>>,
    conditioned_fixed: Option<ConditionedFixedLock>,
    conditioned_float_amounts: Option<ConditionedFloatLock>,
}

impl std::fmt::Debug for IrsRateView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrsRateView")
            .field("discount_curve_id", &self.discount_curve_id)
            .field("forward_curve_id", &self.forward_curve_id)
            .finish_non_exhaustive()
    }
}

impl MetricSeed for IrsRateView {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}

#[derive(Debug)]
struct IrsMetricSeed {
    legs: Option<LegValues>,
    rate_view: Option<IrsRateView>,
}

impl MetricSeed for IrsMetricSeed {
    fn seed(&self, context: &mut MetricContext) {
        if let Some(legs) = self.legs {
            context.set_ext(legs);
        }
        if let Some(rate_view) = &self.rate_view {
            context.set_ext(rate_view.clone());
        }
    }
}

#[inline]
fn round_model_amount(raw: f64) -> Result<f64> {
    if raw == 0.0 || (raw.is_finite() && raw.abs() >= 1.0e-20 && raw.abs() < 1.0e28) {
        Ok(raw)
    } else {
        Ok(
            finstack_quant_core::decimal::f64_to_decimal_model_value(raw)?
                .to_f64()
                .unwrap_or(raw),
        )
    }
}

impl IrsRateView {
    fn prepare(
        swap: &InterestRateSwap,
        market: &MarketContext,
        as_of: Date,
        need_annuity: bool,
    ) -> Result<(LegValues, Self)> {
        let discount_curve_id = swap.fixed_leg.discount_curve_id.clone();
        let forward_curve_id = swap.float_leg.forward_curve_id.clone();
        let projection_source_id = market
            .get_overnight_projection_source(&forward_curve_id)
            .cloned()
            .unwrap_or_else(|| forward_curve_id.clone());
        let single_curve_coupled = swap.is_single_curve_ois()
            || discount_curve_id == forward_curve_id
            || discount_curve_id == projection_source_id;
        let float_spec = swap.resolved_float_leg()?;
        let spread_decimal = float_spec.spread_bp.as_f64() * ONE_BASIS_POINT;
        let scenario_price_shock_decimal =
            swap.scenario_pricing_overrides.scenario_price_shock_decimal;

        if as_of >= swap.fixed_leg.end.max(swap.float_leg.end)
            && swap
                .last_contractual_payment_date()?
                .is_none_or(|date| date <= as_of)
        {
            return Ok((
                LegValues::default(),
                Self {
                    side: swap.side,
                    notional_amount: swap.notional.amount(),
                    spread_decimal,
                    discount_curve_id,
                    forward_curve_id,
                    projection_source_id,
                    single_curve_coupled,
                    scenario_price_shock_decimal,
                    unique_disc_dates: Arc::new(Vec::new()),
                    unique_disc_dfs: Arc::new(Vec::new()),
                    unique_disc_times: None,
                    disc_clock: (as_of, swap.fixed_leg.day_count),
                    fwd_clock: None,
                    fixed_flows: Arc::new(Vec::new()),
                    base_fixed_pv: 0.0,
                    base_float_flows: Arc::new(Vec::new()),
                    base_float_dfs: Arc::new(Vec::new()),
                    term_periods: Some(Arc::new(Vec::new())),
                    conditioned_fixed: None,
                    conditioned_float_amounts: None,
                },
            ));
        }

        let disc = market.get_discounting(discount_curve_id.as_ref())?;
        let disc_ref = disc.as_ref();
        let disc_clock = (disc.base_date(), disc.day_count());
        let disc_fast_clock = disc.base_date() == as_of
            && disc.source_base_date() == as_of
            && disc.day_count_context().calendar.is_none();
        let disc_df_0 = if disc_fast_clock {
            let df_0 = disc_ref.df(0.0)?;
            if !df_0.is_finite() || df_0 <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Invalid discount factor at 'from' date ({as_of}): {df_0}"
                )));
            }
            df_0
        } else {
            1.0
        };
        let mut date_to_idx: FxHashMap<Date, usize> = FxHashMap::default();
        let mut unique_disc_dates: Vec<Date> = Vec::new();
        let mut unique_disc_dfs: Vec<f64> = Vec::new();
        let mut unique_disc_times: Vec<f64> = Vec::new();
        let mut intern_date_with_df = |date: Date| -> Result<(usize, f64)> {
            if let Some(&idx) = date_to_idx.get(&date) {
                Ok((idx, unique_disc_dfs[idx]))
            } else {
                let df = if disc_fast_clock {
                    let t = disc_clock
                        .1
                        .year_fraction(as_of, date, DayCountContext::default())?;
                    let df_to = disc_ref.df(t)?;
                    if !df_to.is_finite() || df_to <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Invalid discount factor on 'to' date ({date}): {df_to}"
                        )));
                    }
                    let rel = df_to / disc_df_0;
                    if !rel.is_finite() || rel <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Invalid relative discount factor from {as_of} to {date}: {rel}"
                        )));
                    }
                    unique_disc_times.push(t);
                    rel
                } else {
                    disc_ref.df_between_dates(as_of, date)?
                };
                let idx = unique_disc_dates.len();
                unique_disc_dates.push(date);
                unique_disc_dfs.push(df);
                date_to_idx.insert(date, idx);
                Ok((idx, df))
            }
        };

        let fixed_spec = swap.resolved_fixed_leg()?;
        #[cfg(test)]
        {
            use crate::irs::cashflow::FIXED_BUILDS;
            FIXED_BUILDS.set(FIXED_BUILDS.get() + 1);
        }
        let fixed_periods = finstack_quant_cashflows::builder::build_periods(
            fixed_spec.schedule_params(swap.adjust_fixed_accrual_dates),
        )?;
        let fixed_rate = fixed_spec.rate.as_f64();
        let mut fixed_flows = Vec::with_capacity(fixed_periods.len());
        let mut fixed_acc = NeumaierAccumulator::new();
        let mut annuity_acc = NeumaierAccumulator::new();
        for period in &fixed_periods {
            let date = period.payment_date;
            if date > as_of {
                let amount = swap.notional.amount() * fixed_rate * period.accrual_year_fraction;
                let (disc_idx, df) = intern_date_with_df(date)?;
                fixed_flows.push((disc_idx, amount));
                fixed_acc.add(amount * df)?;
                if need_annuity {
                    annuity_acc.add(period.accrual_year_fraction * df)?;
                }
            }
        }
        let base_fixed_pv = fixed_acc.get_total()?;
        let base_annuity = annuity_acc.get_total()?;

        let float_matured = as_of >= swap.float_leg.end
            && swap
                .last_float_payment_date()?
                .is_none_or(|date| date <= as_of);

        let mut base_float_flows = Vec::new();
        let mut base_float_dfs = Vec::new();
        let mut base_float_pv = 0.0;
        let mut term_periods = None;
        let mut fwd_needs_condition = false;
        let mut fwd_clock = None;

        if !float_matured {
            let is_simple = matches!(float_spec.compounding, FloatingLegCompounding::Simple);
            let mut float_acc = NeumaierAccumulator::new();
            let fixings = if is_simple {
                crate::swap_legs::optional_fixing_series(market, float_spec.index_id.as_str())?
            } else {
                None
            };
            let published_today = if is_simple {
                market.get_fixing_published(float_spec.index_id.as_str(), as_of)
            } else {
                false
            };
            let fixing_cal_opt = if is_simple {
                let cal_id = float_spec
                    .fixing_calendar_id
                    .as_deref()
                    .unwrap_or_else(|| float_spec.calendar_or_weekends());
                finstack_quant_core::dates::calendar_by_id_strict(cal_id).ok()
            } else {
                None
            };
            let fwd_opt = if is_simple {
                market.get_forward(forward_curve_id.as_str()).ok()
            } else {
                None
            };
            let fwd_fast_clock = fwd_opt.as_ref().and_then(|fwd| {
                fwd_needs_condition = fwd.base_date() != as_of;
                if fwd.base_date() == fwd.source_base_date()
                    && fwd.day_count_context().calendar.is_none()
                {
                    let clock = (fwd.base_date(), fwd.day_count());
                    fwd_clock = Some(clock);
                    Some(clock)
                } else {
                    None
                }
            });
            let fwd_concrete = fwd_fast_clock.and_then(|_| {
                let fwd = market.curve(forward_curve_id.as_str())?.forward()?;
                (fwd.base_date() == as_of
                    && fwd.source_base_date() == as_of
                    && fwd.day_count_context().calendar.is_none()
                    && fwd.extrapolation()
                        != finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
                    .then_some(fwd)
            });

            let mut used_direct_float = false;
            if is_simple
                && fixings.is_none()
                && !published_today
                && float_spec.reset_lag_days == 0
                && float_spec.fixing_calendar_id.is_none()
                && float_spec.calendar_id.is_some()
                && float_spec.business_day_convention
                    != finstack_quant_core::dates::BusinessDayConvention::Unadjusted
                && let (Some(fixing_cal), Some(fwd), Some((fwd_base, fwd_dc))) =
                    (fixing_cal_opt, fwd_concrete, fwd_fast_clock)
            {
                market.validate_projection_index(
                    &float_spec.forward_curve_id,
                    &float_spec.index_id,
                )?;
                let float_periods =
                    finstack_quant_cashflows::builder::build_periods(float_spec.schedule_params(
                        float_spec.calendar_or_weekends(),
                        Some(0),
                        swap.adjust_float_accrual_dates,
                    ))?;
                if float_periods
                    .iter()
                    .all(|p| p.payment_date <= as_of || p.accrual_start >= as_of)
                {
                    #[cfg(test)]
                    {
                        use crate::irs::cashflow::FLOAT_BUILDS;
                        FLOAT_BUILDS.set(FLOAT_BUILDS.get() + 1);
                    }
                    base_float_flows.reserve(float_periods.len());
                    base_float_dfs.reserve(float_periods.len());
                    let mut compiled = Vec::with_capacity(float_periods.len());
                    let mut prev_fwd_end: Option<(f64, f64)> = None;
                    let ctx = DayCountContext::default();
                    let mut direct_ok = true;

                    for period in &float_periods {
                        let payment_date = period.payment_date;
                        if payment_date <= as_of {
                            continue;
                        }
                        let yf = period.accrual_year_fraction;
                        let (disc_idx, df) = intern_date_with_df(payment_date)?;
                        if yf == 0.0 {
                            base_float_flows.push((disc_idx, 0.0));
                            base_float_dfs.push(df);
                            compiled.push(CompiledTermFloatPeriod {
                                disc_idx,
                                yf,
                                fixed_amount: Some(0.0),
                                index_start: payment_date,
                                index_end: payment_date,
                                index_alpha: 0.0,
                                index_t: None,
                                base_ell: None,
                            });
                            continue;
                        }
                        let Some(reset_date) = period.reset_date else {
                            direct_ok = false;
                            break;
                        };
                        let (index_start, index_end, index_alpha) =
                            finstack_quant_cashflows::builder::term_index_interval(
                                float_spec.index_id.as_str(),
                                None,
                                None,
                                reset_date,
                                (period.accrual_start, period.accrual_end, yf),
                                fixing_cal,
                            )?;
                        if index_start < fwd_base {
                            direct_ok = false;
                            break;
                        }
                        let t1 = fwd_dc.year_fraction(fwd_base, index_start, ctx)?;
                        let t2 = fwd_dc.year_fraction(fwd_base, index_end, ctx)?;
                        let p1 = match prev_fwd_end {
                            Some((pt, pp)) if pt.to_bits() == t1.to_bits() => pp,
                            _ => fwd.df(t1)?,
                        };
                        let p2 = fwd.df(t2)?;
                        prev_fwd_end = Some((t2, p2));
                        let (rate, base_ell) = if t2 > t1 && p1 >= 1.0e-290 && p2 >= 1.0e-290 {
                            let q = p1 / p2;
                            if p1.to_bits() == p2.to_bits() {
                                (0.0, Some(0.0))
                            } else if (0.5..=2.0).contains(&q) {
                                let r = ((p1 - p2) / p2) / index_alpha;
                                let ell = ((p1 - p2) / p2).ln_1p();
                                (r, (ell.is_finite() && ell.abs() < 10.0).then_some(ell))
                            } else {
                                let r = fwd.rate_between(t1, t2, index_alpha)?;
                                let ell = q.ln();
                                (r, (ell.is_finite() && ell.abs() < 10.0).then_some(ell))
                            }
                        } else {
                            let r = fwd.rate_between(t1, t2, index_alpha)?;
                            (r, None)
                        };
                        let amount = round_model_amount(
                            swap.notional.amount() * (rate + spread_decimal) * yf,
                        )?;
                        base_float_flows.push((disc_idx, amount));
                        base_float_dfs.push(df);
                        float_acc.add(amount * df)?;
                        compiled.push(CompiledTermFloatPeriod {
                            disc_idx,
                            yf,
                            fixed_amount: None,
                            index_start,
                            index_end,
                            index_alpha,
                            index_t: (t2 > t1).then_some((t1, t2)),
                            base_ell,
                        });
                    }
                    if direct_ok {
                        base_float_pv = float_acc.get_total()?;
                        term_periods = Some(Arc::new(compiled));
                        used_direct_float = true;
                    } else {
                        base_float_flows.clear();
                        base_float_dfs.clear();
                        float_acc = NeumaierAccumulator::new();
                    }
                }
            }

            if !used_direct_float {
                let float_sched = crate::irs::cashflow::float_leg_schedule_with_curves_as_of(
                    swap,
                    Some(market),
                    Some(as_of),
                    false,
                )?;
                let raw_flows = float_sched.get_flows();
                base_float_flows.reserve(raw_flows.len());
                base_float_dfs.reserve(raw_flows.len());
                let mut compiled_periods = if is_simple {
                    Some(Vec::with_capacity(raw_flows.len()))
                } else {
                    None
                };
                let fwd_supports_ell = fwd_concrete.is_some();

                for flow in raw_flows {
                    if flow.get_kind() != CFKind::Floating {
                        continue;
                    }
                    let payment_date = flow.get_date();
                    if payment_date <= as_of {
                        continue;
                    }
                    let amount = flow.get_amount().amount();
                    let (disc_idx, df) = intern_date_with_df(payment_date)?;
                    base_float_flows.push((disc_idx, amount));
                    base_float_dfs.push(df);
                    float_acc.add(amount * df)?;

                    if let Some(periods) = &mut compiled_periods {
                        if let (Some(reset_date), Some(accrual), Some(cal), Some(_fwd)) = (
                            flow.get_reset_date(),
                            flow.get_accrual().as_ref(),
                            fixing_cal_opt,
                            fwd_opt.as_ref(),
                        ) {
                            let publication =
                                finstack_quant_cashflows::builder::rate_publication_date(
                                    float_spec.index_id.as_str(),
                                    reset_date,
                                )?;
                            let is_fixed =
                                finstack_quant_cashflows::builder::observed_published_fixing(
                                    reset_date,
                                    publication,
                                    fixings,
                                    float_spec.index_id.as_str(),
                                    as_of,
                                    published_today,
                                )?
                                .is_some();
                            let yf = flow.get_accrual_factor();
                            if is_fixed || yf == 0.0 {
                                periods.push(CompiledTermFloatPeriod {
                                    disc_idx,
                                    yf,
                                    fixed_amount: Some(amount),
                                    index_start: payment_date,
                                    index_end: payment_date,
                                    index_alpha: 0.0,
                                    index_t: None,
                                    base_ell: None,
                                });
                            } else {
                                let (index_start, index_end, index_alpha) =
                                    finstack_quant_cashflows::builder::term_index_interval(
                                        float_spec.index_id.as_str(),
                                        None,
                                        None,
                                        reset_date,
                                        (accrual.get_start(), accrual.get_end(), yf),
                                        cal,
                                    )?;
                                let index_t = if let Some((fwd_base, fwd_dc)) = fwd_fast_clock
                                    && index_start >= fwd_base
                                {
                                    let ctx = DayCountContext::default();
                                    let t1 = fwd_dc.year_fraction(fwd_base, index_start, ctx)?;
                                    let t2 = fwd_dc.year_fraction(fwd_base, index_end, ctx)?;
                                    (t2 > t1).then_some((t1, t2))
                                } else {
                                    None
                                };
                                let base_ell = if index_t.is_some()
                                    && fwd_supports_ell
                                    && let Some(all_in_rate) = flow.get_rate()
                                {
                                    let r_base = all_in_rate - spread_decimal;
                                    let arg = r_base * index_alpha;
                                    if arg > -1.0 && arg.is_finite() {
                                        let ell = arg.ln_1p();
                                        (ell.is_finite() && ell.abs() < 10.0).then_some(ell)
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                };
                                periods.push(CompiledTermFloatPeriod {
                                    disc_idx,
                                    yf,
                                    fixed_amount: None,
                                    index_start,
                                    index_end,
                                    index_alpha,
                                    index_t,
                                    base_ell,
                                });
                            }
                        } else {
                            compiled_periods = None;
                        }
                    }
                }
                base_float_pv = float_acc.get_total()?;
                term_periods = compiled_periods.map(Arc::new);
            }
        } else if matches!(float_spec.compounding, FloatingLegCompounding::Simple) {
            term_periods = Some(Arc::new(Vec::new()));
        }

        let unique_disc_times = disc_fast_clock.then(|| Arc::new(unique_disc_times));

        let disc_needs_condition = disc.base_date() != as_of;
        let legs = LegValues {
            fixed: base_fixed_pv,
            floating: base_float_pv,
            annuity: base_annuity,
        };
        Ok((
            legs,
            Self {
                side: swap.side,
                notional_amount: swap.notional.amount(),
                spread_decimal,
                discount_curve_id,
                forward_curve_id,
                projection_source_id,
                single_curve_coupled,
                scenario_price_shock_decimal,
                unique_disc_dates: Arc::new(unique_disc_dates),
                unique_disc_dfs: Arc::new(unique_disc_dfs),
                unique_disc_times,
                disc_clock,
                fwd_clock,
                fixed_flows: Arc::new(fixed_flows),
                base_fixed_pv,
                base_float_flows: Arc::new(base_float_flows),
                base_float_dfs: Arc::new(base_float_dfs),
                term_periods,
                conditioned_fixed: disc_needs_condition.then(|| Arc::new(OnceLock::new())),
                conditioned_float_amounts: fwd_needs_condition.then(|| Arc::new(OnceLock::new())),
            },
        ))
    }

    fn compute_unique_dfs(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
        out: &mut [f64],
    ) -> Result<()> {
        if let Some(times) = &self.unique_disc_times
            && disc.base_date() == self.disc_clock.0
            && disc.source_base_date() == self.disc_clock.0
            && disc.day_count() == self.disc_clock.1
            && disc.day_count_context().calendar.is_none()
        {
            let df_0 = disc.df(0.0)?;
            if !df_0.is_finite() || df_0 <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Invalid discount factor at 'from' date ({as_of}): {df_0}"
                )));
            }
            for (slot, &t) in out.iter_mut().zip(times.iter()) {
                let df_to = disc.df(t)?;
                if !df_to.is_finite() || df_to <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Invalid discount factor at t={t}: {df_to}"
                    )));
                }
                let rel = df_to / df_0;
                if !rel.is_finite() || rel <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Invalid relative discount factor at t={t}: {rel}"
                    )));
                }
                *slot = rel;
            }
            return Ok(());
        }
        for (slot, &date) in out.iter_mut().zip(self.unique_disc_dates.iter()) {
            *slot = disc.df_between_dates(as_of, date)?;
        }
        Ok(())
    }

    #[inline]
    fn eval_fixed_from_dfs(&self, dfs: &[f64]) -> Result<f64> {
        let mut acc = NeumaierAccumulator::new();
        for &(disc_idx, amount) in self.fixed_flows.iter() {
            acc.add(amount * dfs[disc_idx])?;
        }
        acc.get_total()
    }

    #[inline]
    fn eval_period_rate_cached(
        &self,
        fwd: &finstack_quant_core::market_data::term_structures::ForwardCurve,
        period: &CompiledTermFloatPeriod,
        prev_end: &mut Option<(f64, f64)>,
    ) -> Result<f64> {
        if let (Some((t1, t2)), Some((fwd_base, fwd_dc))) = (period.index_t, self.fwd_clock)
            && fwd.base_date() == fwd_base
            && fwd.source_base_date() == fwd_base
            && fwd.day_count() == fwd_dc
            && fwd.day_count_context().calendar.is_none()
        {
            let p1 = match *prev_end {
                Some((pt, pp)) if pt.to_bits() == t1.to_bits() => pp,
                _ => fwd.df(t1)?,
            };
            let p2 = fwd.df(t2)?;
            *prev_end = Some((t2, p2));
            if p1.to_bits() == p2.to_bits() {
                return Ok(0.0);
            }
            if p1 >= 1e-290 && p2 >= 1e-290 {
                let q = p1 / p2;
                if (0.5..=2.0).contains(&q) {
                    return Ok(((p1 - p2) / p2) / period.index_alpha);
                }
            }
            return fwd.rate_between(t1, t2, period.index_alpha);
        }
        *prev_end = None;
        fwd.rate_between_dates(period.index_start, period.index_end, period.index_alpha)
    }

    fn eval_term_float_amounts(
        &self,
        fwd: &finstack_quant_core::market_data::term_structures::ForwardCurve,
        periods: &[CompiledTermFloatPeriod],
    ) -> Result<Vec<f64>> {
        let mut amounts = Vec::with_capacity(periods.len());
        let mut prev_end = None;
        for period in periods {
            if let Some(amt) = period.fixed_amount {
                amounts.push(amt);
            } else {
                let r = self.eval_period_rate_cached(fwd, period, &mut prev_end)?;
                let raw = self.notional_amount * (r + self.spread_decimal) * period.yf;
                amounts.push(round_model_amount(raw)?);
            }
        }
        Ok(amounts)
    }

    fn reprice(
        &self,
        context: &MetricContext,
        market: &MarketContext,
        changed_curve: Option<&CurveId>,
    ) -> Result<f64> {
        let as_of = context.as_of;
        let discount_changed =
            self.single_curve_coupled || changed_curve.is_none_or(|c| c == &self.discount_curve_id);
        let float_changed = self.single_curve_coupled
            || changed_curve
                .is_none_or(|c| c == &self.forward_curve_id || c == &self.projection_source_id);

        let n_dates = self.unique_disc_dates.len();
        let mut stack_dfs = [0.0_f64; 256];
        let mut heap_dfs = if n_dates > 256 && discount_changed {
            vec![0.0_f64; n_dates]
        } else {
            Vec::new()
        };

        let (fixed_pv, float_pv) = match (discount_changed, float_changed) {
            // Only the discount curve changed: fixed flows & pre-projected float amounts
            // stay fixed; re-discount both with a single pass over unique dates.
            (true, false) => {
                let disc = market.get_discounting(self.discount_curve_id.as_ref())?;
                let dfs: &mut [f64] = if n_dates <= 256 {
                    &mut stack_dfs[..n_dates]
                } else {
                    heap_dfs.as_mut_slice()
                };
                self.compute_unique_dfs(disc.as_ref(), as_of, dfs)?;
                let fixed_pv = self.eval_fixed_from_dfs(dfs)?;
                let mut float_acc = NeumaierAccumulator::new();
                if let (Some(lock), Some(periods)) =
                    (&self.conditioned_float_amounts, &self.term_periods)
                {
                    let amounts = lock
                        .get_or_init(|| {
                            let fwd = market.get_forward(self.forward_curve_id.as_str())?;
                            self.eval_term_float_amounts(fwd.as_ref(), periods)
                        })
                        .as_ref()
                        .map_err(Clone::clone)?;
                    for (period, &amount) in periods.iter().zip(amounts.iter()) {
                        float_acc.add(amount * dfs[period.disc_idx])?;
                    }
                } else {
                    for &(disc_idx, amount) in self.base_float_flows.iter() {
                        float_acc.add(amount * dfs[disc_idx])?;
                    }
                }
                (fixed_pv, float_acc.get_total()?)
            }
            // Only the forward curve changed: fixed PV and float DFs are constant!
            (false, true) => {
                let (fixed_pv, float_dfs): (f64, &[f64]) =
                    if let Some(lock) = &self.conditioned_fixed {
                        let (fpv, dfs) = lock
                            .get_or_init(|| {
                                let disc =
                                    market.get_discounting(self.discount_curve_id.as_ref())?;
                                let mut fpv_acc = NeumaierAccumulator::new();
                                for &(disc_idx, amount) in self.fixed_flows.iter() {
                                    fpv_acc.add(
                                        amount
                                            * disc.as_ref().df_between_dates(
                                                as_of,
                                                self.unique_disc_dates[disc_idx],
                                            )?,
                                    )?;
                                }
                                let mut dfs = Vec::with_capacity(self.base_float_flows.len());
                                for &(disc_idx, _) in self.base_float_flows.iter() {
                                    dfs.push(disc.as_ref().df_between_dates(
                                        as_of,
                                        self.unique_disc_dates[disc_idx],
                                    )?);
                                }
                                Ok((fpv_acc.get_total()?, dfs))
                            })
                            .as_ref()
                            .map_err(Clone::clone)?;
                        (*fpv, dfs.as_slice())
                    } else {
                        (self.base_fixed_pv, self.base_float_dfs.as_slice())
                    };

                let float_pv = if let Some(periods) = &self.term_periods {
                    if periods.is_empty() {
                        0.0
                    } else {
                        let fwd = market.get_forward(self.forward_curve_id.as_str())?;
                        let mut float_acc = NeumaierAccumulator::new();
                        let mut prev_end = None;
                        for (period, &df) in periods.iter().zip(float_dfs.iter()) {
                            let amount = if let Some(amt) = period.fixed_amount {
                                amt
                            } else {
                                let r = self.eval_period_rate_cached(
                                    fwd.as_ref(),
                                    period,
                                    &mut prev_end,
                                )?;
                                round_model_amount(
                                    self.notional_amount * (r + self.spread_decimal) * period.yf,
                                )?
                            };
                            float_acc.add(amount * df)?;
                        }
                        float_acc.get_total()?
                    }
                } else {
                    let swap = context.instrument_as::<InterestRateSwap>()?;
                    compute_float_leg_pv(swap, market, as_of)?
                };
                (fixed_pv, float_pv)
            }
            // Both curves changed (parallel bump) or single-curve OIS.
            (true, true) => {
                let disc = market.get_discounting(self.discount_curve_id.as_ref())?;
                let dfs: &mut [f64] = if n_dates <= 256 {
                    &mut stack_dfs[..n_dates]
                } else {
                    heap_dfs.as_mut_slice()
                };
                self.compute_unique_dfs(disc.as_ref(), as_of, dfs)?;
                let fixed_pv = self.eval_fixed_from_dfs(dfs)?;
                let float_pv = if !self.single_curve_coupled
                    && let Some(periods) = &self.term_periods
                {
                    if periods.is_empty() {
                        0.0
                    } else {
                        let fwd = market.get_forward(self.forward_curve_id.as_str())?;
                        let mut float_acc = NeumaierAccumulator::new();
                        let mut prev_end = None;
                        for period in periods.iter() {
                            let amount = if let Some(amt) = period.fixed_amount {
                                amt
                            } else {
                                let r = self.eval_period_rate_cached(
                                    fwd.as_ref(),
                                    period,
                                    &mut prev_end,
                                )?;
                                round_model_amount(
                                    self.notional_amount * (r + self.spread_decimal) * period.yf,
                                )?
                            };
                            float_acc.add(amount * dfs[period.disc_idx])?;
                        }
                        float_acc.get_total()?
                    }
                } else {
                    let swap = context.instrument_as::<InterestRateSwap>()?;
                    compute_float_leg_pv(swap, market, as_of)?
                };
                (fixed_pv, float_pv)
            }
            (false, false) => (self.base_fixed_pv, context.base_value.amount()),
        };

        let raw = match self.side {
            PayReceive::Pay => float_pv - fixed_pv,
            PayReceive::Receive => fixed_pv - float_pv,
        };
        Ok(self
            .scenario_price_shock_decimal
            .map_or(raw, |shock| raw * (1.0 + shock)))
    }
}

/// Reprice an [`InterestRateSwap`] during rate-risk finite differencing using its
/// precompiled [`IrsRateView`] when seeded on `context`.
pub(crate) fn reprice_irs_rate_risk(
    context: &MetricContext,
    market: &MarketContext,
    changed_curve: Option<&CurveId>,
) -> Result<f64> {
    if let Some(view) = context.ext::<IrsRateView>() {
        return view.reprice(context, market, changed_curve);
    }
    context.reprice_raw(market, context.as_of)
}

#[inline]
fn irs_triangular_weight(t: f64, prev: Option<f64>, target: f64, next: Option<f64>) -> f64 {
    if let Some(p) = prev {
        if t <= p {
            return 0.0;
        }
        if t < target {
            return (t - p) / (target - p);
        }
    } else if t < target {
        return 1.0;
    }
    if let Some(n) = next {
        if t < n { (n - t) / (n - target) } else { 0.0 }
    } else {
        1.0
    }
}

/// Compute parallel or bucketed key-rate DV01 analytically from the seeded [`IrsRateView`]
/// when the swap's discount and forward curves are standard zero-bumped curves anchored at `as_of`.
pub(crate) fn try_analytical_rate_dv01(
    context: &mut MetricContext,
    bucketed: bool,
) -> Result<Option<f64>> {
    use finstack_quant_core::math::interp::ExtrapolationPolicy;
    use finstack_quant_core::math::summation::neumaier_sum;
    use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
    use finstack_quant_valuations_core::metrics::{
        format_key_rate_label, sensitivity_central_diff, validate_buckets_strictly_increasing,
    };

    let Some(view) = context.ext::<IrsRateView>().cloned() else {
        return Ok(None);
    };
    let as_of = context.as_of;
    if view.single_curve_coupled || view.unique_disc_dates.is_empty() {
        return Ok(None);
    }
    let Some(disc_times) = view.unique_disc_times.as_deref() else {
        return Ok(None);
    };
    if disc_times.len() != view.unique_disc_dfs.len() {
        return Ok(None);
    }
    let Some(periods) = view.term_periods.as_deref() else {
        return Ok(None);
    };
    if periods
        .iter()
        .any(|p| p.fixed_amount.is_none() && (p.index_t.is_none() || p.base_ell.is_none()))
    {
        return Ok(None);
    }
    if context
        .curves
        .get_overnight_projection_source(&view.discount_curve_id)
        .is_some()
        || context
            .curves
            .get_overnight_projection_source(&view.forward_curve_id)
            .is_some()
    {
        return Ok(None);
    }
    let Some(disc) = context
        .curves
        .curve(&view.discount_curve_id)
        .and_then(|c| c.discount())
    else {
        return Ok(None);
    };
    if disc.base_date() != as_of
        || disc.source_base_date() != as_of
        || disc.day_count() != view.disc_clock.1
        || disc.day_count_context().calendar.is_some()
        || disc.extrapolation() == ExtrapolationPolicy::Error
    {
        return Ok(None);
    }
    let Some((fwd_base, fwd_dc)) = view.fwd_clock else {
        return Ok(None);
    };
    let Some(fwd) = context
        .curves
        .curve(&view.forward_curve_id)
        .and_then(|c| c.forward())
    else {
        return Ok(None);
    };
    if fwd.base_date() != as_of
        || fwd.source_base_date() != as_of
        || fwd_base != as_of
        || fwd.day_count() != fwd_dc
        || fwd.day_count_context().calendar.is_some()
        || fwd.extrapolation() == ExtrapolationPolicy::Error
    {
        return Ok(None);
    }

    let defaults = bump_config::resolve(context)?;
    let bump_bp = defaults.rate_bump_bp;
    if !bump_bp.is_finite() || bump_bp <= 1.0e-12 {
        return Ok(None);
    }
    let delta_r = bump_bp * 1.0e-4;
    let shock_mult = view.scenario_price_shock_decimal.map_or(1.0, |s| 1.0 + s);
    let (fixed_sign, float_sign) = match view.side {
        PayReceive::Pay => (-1.0, 1.0),
        PayReceive::Receive => (1.0, -1.0),
    };
    let n_dates = disc_times.len();

    if !bucketed {
        let mut stack_up = [0.0_f64; 256];
        let mut stack_dn = [0.0_f64; 256];
        let mut heap_up = if n_dates > 256 {
            vec![0.0_f64; n_dates]
        } else {
            Vec::new()
        };
        let mut heap_dn = if n_dates > 256 {
            vec![0.0_f64; n_dates]
        } else {
            Vec::new()
        };
        let (dfs_up, dfs_dn): (&mut [f64], &mut [f64]) = if n_dates <= 256 {
            (&mut stack_up[..n_dates], &mut stack_dn[..n_dates])
        } else {
            (heap_up.as_mut_slice(), heap_dn.as_mut_slice())
        };
        for k in 0..n_dates {
            let t = disc_times[k];
            let base_df = view.unique_disc_dfs[k];
            if t > 0.0 {
                let x = delta_r * t;
                dfs_up[k] = base_df * (-x).exp();
                dfs_dn[k] = base_df * x.exp();
            } else {
                dfs_up[k] = base_df;
                dfs_dn[k] = base_df;
            }
        }
        let mut fixed_up = NeumaierAccumulator::new();
        let mut fixed_dn = NeumaierAccumulator::new();
        for &(disc_idx, amt) in view.fixed_flows.iter() {
            fixed_up.add(amt * dfs_up[disc_idx])?;
            fixed_dn.add(amt * dfs_dn[disc_idx])?;
        }
        let mut float_up = NeumaierAccumulator::new();
        let mut float_dn = NeumaierAccumulator::new();
        for period in periods.iter() {
            let (amt_up, amt_dn) = if let Some(amt) = period.fixed_amount {
                (amt, amt)
            } else if let (Some((t1, t2)), Some(ell_base)) = (period.index_t, period.base_ell) {
                let d_ell = delta_r * (t2 - t1);
                let r_up = (ell_base + d_ell).exp_m1() / period.index_alpha;
                let r_dn = (ell_base - d_ell).exp_m1() / period.index_alpha;
                (
                    round_model_amount(
                        view.notional_amount * (r_up + view.spread_decimal) * period.yf,
                    )?,
                    round_model_amount(
                        view.notional_amount * (r_dn + view.spread_decimal) * period.yf,
                    )?,
                )
            } else {
                return Ok(None);
            };
            float_up.add(amt_up * dfs_up[period.disc_idx])?;
            float_dn.add(amt_dn * dfs_dn[period.disc_idx])?;
        }
        let pv_up =
            (fixed_sign * fixed_up.get_total()? + float_sign * float_up.get_total()?) * shock_mult;
        let pv_dn =
            (fixed_sign * fixed_dn.get_total()? + float_sign * float_dn.get_total()?) * shock_mult;
        return Ok(Some(sensitivity_central_diff(pv_up, pv_dn, bump_bp)?));
    }

    let buckets = &defaults.dv01_buckets_years;
    validate_buckets_strictly_increasing(buckets)?;

    let mut stack_net = [0.0_f64; 256];
    let mut heap_net = if n_dates > 256 {
        vec![0.0_f64; n_dates]
    } else {
        Vec::new()
    };
    let net_amounts: &mut [f64] = if n_dates <= 256 {
        &mut stack_net[..n_dates]
    } else {
        heap_net.as_mut_slice()
    };
    for &(disc_idx, amt) in view.fixed_flows.iter() {
        net_amounts[disc_idx] += fixed_sign * amt;
    }
    for &(disc_idx, amt) in view.base_float_flows.iter() {
        net_amounts[disc_idx] += float_sign * amt;
    }
    let mut disc_entries: Vec<(f64, f64)> = Vec::with_capacity(n_dates);
    for k in 0..n_dates {
        let pv = net_amounts[k] * view.unique_disc_dfs[k] * shock_mult;
        if disc_times[k] > 0.0 && pv != 0.0 {
            disc_entries.push((disc_times[k], pv));
        }
    }
    disc_entries.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut disc_series: Vec<(String, f64)> = Vec::with_capacity(buckets.len());
    let mut start_idx = 0_usize;
    for (i, &target_time) in buckets.iter().enumerate() {
        let prev = buckets[..i].last().copied();
        let next = buckets.get(i + 1).copied();
        if let Some(p) = prev {
            while start_idx < disc_entries.len() && disc_entries[start_idx].0 <= p {
                start_idx += 1;
            }
        }
        let mut acc = NeumaierAccumulator::new();
        for &(t, pv) in &disc_entries[start_idx..] {
            if let Some(n) = next
                && t >= n
            {
                break;
            }
            let w = irs_triangular_weight(t, prev, target_time, next);
            if w > 0.0 {
                acc.add(-(pv * (delta_r * w * t).sinh()))?;
            }
        }
        let dv01 = acc.get_total()? / bump_bp;
        if !dv01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "non-finite IRS discount bucketed DV01".into(),
            ));
        }
        disc_series.push((format_key_rate_label(target_time), dv01));
    }

    let mut fwd_series: Vec<(String, f64)> = Vec::with_capacity(buckets.len());
    let fwd_scale = float_sign * shock_mult;
    let t1_monotone = periods
        .windows(2)
        .all(|w| match (w[0].index_t, w[1].index_t) {
            (Some((a1, _)), Some((b1, _))) => a1 <= b1,
            _ => false,
        });
    let mut fwd_start_idx = 0_usize;
    for (i, &target_time) in buckets.iter().enumerate() {
        let prev = buckets[..i].last().copied();
        let next = buckets.get(i + 1).copied();
        if t1_monotone && let Some(p) = prev {
            while fwd_start_idx < periods.len()
                && periods[fwd_start_idx]
                    .index_t
                    .is_some_and(|(_, t2)| t2 <= p)
            {
                fwd_start_idx += 1;
            }
        }
        let slice = if t1_monotone {
            &periods[fwd_start_idx..]
        } else {
            periods
        };
        let mut acc = NeumaierAccumulator::new();
        for period in slice.iter() {
            if period.fixed_amount.is_some() {
                continue;
            }
            let (Some((t1, t2)), Some(ell_base)) = (period.index_t, period.base_ell) else {
                return Ok(None);
            };
            if t1_monotone
                && let Some(n) = next
                && t1 >= n
            {
                break;
            }
            let w1 = irs_triangular_weight(t1, prev, target_time, next);
            let w2 = irs_triangular_weight(t2, prev, target_time, next);
            if w1 == 0.0 && w2 == 0.0 {
                continue;
            }
            let d_ell = delta_r * (w2 * t2 - w1 * t1);
            let r_up = (ell_base + d_ell).exp_m1() / period.index_alpha;
            let r_dn = (ell_base - d_ell).exp_m1() / period.index_alpha;
            let amt_up = round_model_amount(
                view.notional_amount * (r_up + view.spread_decimal) * period.yf,
            )?;
            let amt_dn = round_model_amount(
                view.notional_amount * (r_dn + view.spread_decimal) * period.yf,
            )?;
            acc.add((amt_up - amt_dn) * fwd_scale * view.unique_disc_dfs[period.disc_idx])?;
        }
        let dv01 = acc.get_total()? / (2.0 * bump_bp);
        if !dv01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "non-finite IRS forward bucketed DV01".into(),
            ));
        }
        fwd_series.push((format_key_rate_label(target_time), dv01));
    }

    let total = neumaier_sum(
        disc_series
            .iter()
            .chain(fwd_series.iter())
            .map(|(_, value)| *value),
    )?;
    context.store_bucketed_series(
        MetricId::composite(&MetricId::BucketedDv01, &[view.discount_curve_id.as_str()]),
        disc_series,
    );
    context.store_bucketed_series(
        MetricId::composite(&MetricId::BucketedDv01, &[view.forward_curve_id.as_str()]),
        fwd_series,
    );
    Ok(Some(total))
}

/// Use the ordinary raw and PV kernels unless enrichment needs the leg breakdown.
pub(crate) struct IrsPricer;

impl Pricer for IrsPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Irs, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swap = expect_inst::<InterestRateSwap>(instrument, InstrumentType::Irs)?;
        let retain = metrics.contains(&MetricId::Annuity)
            || metrics.contains(&MetricId::ParRate)
            || metrics.contains(&MetricId::PvFixed)
            || metrics.contains(&MetricId::PvFloat);
        let need_rate_view = metrics.contains(&MetricId::BucketedDv01)
            || metrics.contains(&MetricId::Dv01)
            || metrics.contains(&MetricId::Pv01);
        let map_error = |error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(swap).model(ModelKey::Discounting),
            )
        };
        let (legs, rate_view) = if need_rate_view {
            let (legs, view) =
                IrsRateView::prepare(swap, market, as_of, retain).map_err(map_error)?;
            (legs, Some(view))
        } else {
            (
                compute_legs(swap, market, as_of, retain).map_err(map_error)?,
                None,
            )
        };
        let pv = Money::from_model_value(legs.net(swap.side), swap.notional.currency())
            .map_err(map_error)?;
        let mut result = ValuationResult::stamped(swap.id(), as_of, pv);
        if let Some(details) = swap.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        if retain || rate_view.is_some() {
            result = result.with_metric_seed(Arc::new(IrsMetricSeed {
                legs: retain.then_some(legs),
                rate_view,
            }));
        }
        Ok(result)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let swap = expect_inst::<InterestRateSwap>(instrument, InstrumentType::Irs)?;
        swap.base_value_raw(market, as_of).map_err(|error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(swap).model(ModelKey::Discounting),
            )
        })
    }
}

impl InterestRateSwap {
    /// Returns true if this swap is configured as *single-curve* compounded RFR:
    /// compounded-in-arrears and the floating index id matches the discount curve id.
    ///
    /// Note: this does **not** imply the OIS identity fast path is valid; lookback
    /// and observation shift can still require full daily compounding logic.
    pub(crate) fn is_single_curve_ois(&self) -> bool {
        matches!(
            self.float_leg.compounding,
            FloatingLegCompounding::CompoundedInArrears { .. }
                | FloatingLegCompounding::CompoundedWithObservationShift { .. }
                | FloatingLegCompounding::CompoundedWithRateCutoff { .. }
        ) && self.float_leg.forward_curve_id == self.fixed_leg.discount_curve_id
    }

    /// Compute PV of fixed leg (helper for value calculation).
    ///
    /// Discounts all future fixed coupon payments using the discount curve,
    /// applying the fixed leg's day count convention and payment schedule.
    ///
    /// # Arguments
    ///
    /// * `disc` - Discount curve for discounting cashflows
    /// * `as_of` - Valuation date (only future cashflows are included)
    ///
    /// # Returns
    ///
    /// Present value of the fixed leg in the swap's notional currency.
    ///
    /// # Numerical Stability
    ///
    /// Uses Kahan compensated summation for accurate PV calculation on
    /// long-dated swaps with many periods (30Y+ = 60+ semi-annual payments).
    /// Discounts the amounts and payment dates emitted by the fixed-leg schedule.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the valuation date discount factor is below
    /// the curve-level positivity check in `df_between_dates`.
    pub(crate) fn pv_fixed_leg(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.fixed_leg_values(disc, as_of, false)?.0)
    }

    // Read the accrual itself, even when the coupon rate is zero. Dividing
    // the fixed PV by the coupon would lose this information.
    fn fixed_leg_values(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
        need_annuity: bool,
    ) -> Result<(f64, f64)> {
        let sched = crate::irs::cashflow::fixed_leg_schedule(self)?;

        let mut pv = NeumaierAccumulator::new();
        let mut annuity = NeumaierAccumulator::new();
        for flow in sched.get_flows() {
            if flow.get_date() > as_of
                && matches!(
                    flow.get_kind(),
                    finstack_quant_core::cashflow::CFKind::Fixed
                        | finstack_quant_core::cashflow::CFKind::Stub
                )
            {
                let discount = disc.df_between_dates(as_of, flow.get_date())?;
                pv.add(flow.get_amount().amount() * discount)?;
                if need_annuity {
                    annuity.add(flow.get_accrual_factor() * discount)?;
                }
            }
        }
        Ok((pv.get_total()?, annuity.get_total()?))
    }

    /// Compute PV of floating leg (helper for value calculation).
    ///
    /// Projects floating rate coupons, applies any quoted spread, and discounts
    /// to present value. Term-rate legs (LIBOR-style, SOFR 3M) project from the
    /// forward curve; compounded RFR legs compound daily overnight rates from the
    /// forward curve (or, for single-curve OIS without one, the discount curve)
    /// and read past observations from the fixings stored under the index id.
    ///
    /// # Arguments
    ///
    /// * `context` - Market data holding the fixed-leg discount curve, the
    ///   floating-leg forward curve and any historical fixings (`FIXING:<index>`);
    ///   fixings are required when `reset_date < as_of` for any period
    /// * `as_of` - Valuation date (only future cashflows are included)
    ///
    /// # Returns
    ///
    /// Present value of the floating leg in the swap's notional currency.
    ///
    /// # Market Standards (ISDA 2021; ISDA 2006 legacy transactions)
    ///
    /// - Reset dates are computed as `accrual_start - reset_lag_days`, adjusted
    ///   using the fixing calendar if specified (otherwise the payment calendar).
    /// - Forward rates are projected using the forward curve's day count convention
    ///   and base date, ensuring consistency with curve construction.
    /// - Accrual fractions use the floating leg's day count convention (e.g., ACT/360).
    /// - For seasoned swaps with past resets, historical fixings are used instead of
    ///   forward projection.
    ///
    /// # Numerical Stability
    ///
    /// Uses Kahan compensated summation for accurate PV calculation on
    /// long-dated swaps with many periods (30Y+ = 120+ quarterly payments).
    /// Discounts the amounts and payment dates emitted by the floating-leg schedule.
    ///
    /// # Errors
    ///
    /// Returns a validation error if:
    /// - The valuation date discount factor is below the numerical stability threshold
    /// - Historical fixings are required but not provided or missing for a reset date
    pub(crate) fn pv_float_leg(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        // Reuse the floating schedule's exact period projection while omitting
        // the projected-fixing metadata needed only by cashflow exports.
        use finstack_quant_core::cashflow::CFKind;

        if as_of >= self.float_leg.end
            && self
                .last_float_payment_date()?
                .is_none_or(|date| date <= as_of)
        {
            return Ok(0.0);
        }
        let disc = context.get_discounting(self.fixed_leg.discount_curve_id.as_ref())?;
        let float_sched = crate::irs::cashflow::float_leg_schedule_with_curves_as_of(
            self,
            Some(context),
            Some(as_of),
            false,
        )?;

        let mut acc = NeumaierAccumulator::new();
        for flow in float_sched.get_flows() {
            if flow.get_kind() != CFKind::Floating {
                continue;
            }
            let payment_date = flow.get_date();
            if payment_date <= as_of {
                continue;
            }
            let df = disc.as_ref().df_between_dates(as_of, payment_date)?;
            acc.add(flow.get_amount().amount() * df)?;
        }
        acc.get_total()
    }
}

/// Compute the net present value (NPV) of an interest rate swap.
///
/// Calculates the swap's mark-to-market value by computing the present value
/// of both fixed and floating legs, then taking their difference according to
/// the swap's pay/receive direction.
///
/// For OIS swaps (overnight-indexed with compounding), uses the discount-only
/// method. For term-rate swaps, projects floating rates from the forward curve.
///
/// # Arguments
///
/// * `irs` - The interest rate swap to value
/// * `context` - Market context containing discount and forward curves
/// * `as_of` - Valuation date
///
/// # Returns
///
/// Net present value of the swap in the notional currency. Positive values
/// indicate the swap is in-the-money for the holder (based on pay/receive side).
///
/// # Errors
///
/// Returns an error if:
/// - Required curves (discount or forward) are not found in the market context
/// - Discount factor calculations fail due to numerical instability
/// - Date calculations fail
///
/// # Examples
///
/// ```text
/// use finstack_quant_valuations_rates::irs::{InterestRateSwap, pricer};
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::dates::Date;
/// # use time::Month;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let irs = InterestRateSwap::example()?;
/// // Build market context with required curves
/// let mut context = MarketContext::new();
/// // ... add USD-OIS and USD-SOFR-3M curves ...
///
/// let as_of = Date::from_calendar_date(2024, Month::January, 1)
///     .map_err(|e| finstack_quant_core::Error::Validation(format!("{}", e)))?;
///
/// let npv = pricer::compute_pv(&irs, &context, as_of)?;
/// println!("Swap NPV: {}", npv);
/// # Ok(())
/// # }
/// ```
pub(crate) fn compute_pv(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let npv_val = compute_pv_raw(irs, context, as_of)?;
    Money::from_model_value(npv_val, irs.notional.currency())
}

/// Compute the raw Net Present Value (f64) without rounding.
pub(crate) fn compute_pv_raw(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    Ok(compute_legs(irs, context, as_of, false)?.net(irs.side))
}

fn compute_legs(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
    need_annuity: bool,
) -> Result<LegValues> {
    if as_of >= irs.fixed_leg.end.max(irs.float_leg.end)
        && irs
            .last_contractual_payment_date()?
            .is_none_or(|date| date <= as_of)
    {
        return Ok(LegValues::default());
    }
    let disc = context.get_discounting(irs.fixed_leg.discount_curve_id.as_ref())?;
    let (fixed, annuity) = irs.fixed_leg_values(disc.as_ref(), as_of, need_annuity)?;
    Ok(LegValues {
        fixed,
        floating: compute_float_leg_pv(irs, context, as_of)?,
        annuity,
    })
}

/// Compute the floating-leg PV.
///
/// Every supported compounding goes through [`InterestRateSwap::pv_float_leg`],
/// which discounts the same signed schedule the cashflow surface emits
/// (term-rate projection for `Simple`, daily compounded RFR projection with
/// fixings for the compounded variants).
///
/// # Arguments
///
/// * `irs` - Swap whose floating leg is valued
/// * `context` - Market data holding the discount/forward curves and fixings
/// * `as_of` - Valuation date; payments on or before it are excluded
///
/// # Errors
///
/// Returns an error for `SimpleAverage` legs (unsupported), when a required
/// curve is missing, or when the leg projection fails.
pub(crate) fn compute_float_leg_pv(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if matches!(
        irs.float_leg.compounding,
        FloatingLegCompounding::SimpleAverage
    ) {
        return Err(crate::swap_legs::simple_average_unsupported());
    }
    irs.pv_float_leg(context, as_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::irs::cashflow::full_signed_schedule_with_curves;
    use crate::swap_legs::add_payment_delay;
    use finstack_quant_valuations_core::instruments::Instrument;

    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    #[test]
    fn is_single_curve_ois_classification() {
        // Start from the example vanilla IRS (term-rate style)
        let mut irs = InterestRateSwap::example().expect("Example should construct successfully");
        assert!(
            !irs.is_single_curve_ois(),
            "Vanilla term-rate IRS with Simple compounding must not be OIS"
        );

        // Turn it into an OIS-style swap: use overnight compounding and align
        // the floating index with the fixed-leg discount curve.
        irs.float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        irs.float_leg.forward_curve_id = irs.fixed_leg.discount_curve_id.clone();

        assert!(
            irs.is_single_curve_ois(),
            "Swap with overnight compounding and matching index/discount curves \
             should be classified as OIS"
        );
    }

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), d)
            .expect("valid date")
    }

    #[test]
    fn price_and_leg_metrics_build_each_schedule_once() {
        use crate::irs::cashflow::{FIXED_BUILDS, FLOAT_BUILDS};
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date(2023, 12, 20);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act365F).unwrap())
            .unwrap();
        let mut swap = InterestRateSwap::example().unwrap();
        swap.fixed_leg.payment_lag_days = 2;
        swap.fixed_leg.end = date(2028, 12, 20);
        swap.float_leg.end = date(2028, 11, 20);
        assert!(
            crate::irs::cashflow::fixed_leg_schedule(&swap)
                .unwrap()
                .get_flows()
                .iter()
                .any(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        );
        let metrics = [
            MetricId::ParRate,
            MetricId::Annuity,
            MetricId::PvFloat,
            MetricId::PvFixed,
        ];
        for side in [PayReceive::Pay, PayReceive::Receive] {
            swap.side = side;
            let expected = discount_irs_schedule(&swap, &market, as_of).unwrap();
            FIXED_BUILDS.set(0);
            FLOAT_BUILDS.set(0);
            let result = swap
                .price_with_metrics(&market, as_of, &metrics, Default::default())
                .unwrap();
            assert_eq!((FIXED_BUILDS.get(), FLOAT_BUILDS.get()), (1, 1));
            let fixed = result.measures[&MetricId::PvFixed];
            let floating = result.measures[&MetricId::PvFloat];
            let annuity = result.measures[&MetricId::Annuity];
            assert!(fixed > 0.0 && floating > 0.0 && annuity > 0.0);
            assert!((result.value.amount() - expected).abs() < 1e-7);
            assert!((fixed - swap.notional.amount() * 0.04 * annuity).abs() < 1e-7);
            assert_eq!(
                result.measures[&MetricId::ParRate],
                floating / (swap.notional.amount() * annuity)
            );
        }
    }

    fn discount_irs_schedule(
        swap: &InterestRateSwap,
        ctx: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let disc = ctx.get_discount(swap.fixed_leg.discount_curve_id.as_ref())?;
        let schedule = full_signed_schedule_with_curves(swap, Some(ctx))?;
        schedule.get_flows().iter().try_fold(0.0, |acc, flow| {
            let payment_date = flow.get_date();
            let df = disc.df_between_dates(as_of, payment_date)?;
            Ok(acc + flow.get_amount().amount() * df)
        })
    }

    #[test]
    fn compounded_ois_seasoned_uses_fixings_and_projection() {
        use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

        // Use August 2024 dates: no NYSE holidays between Aug 1 and Aug 30, so
        // weekday stepping (used by the hand-computed expected value) and NYSE
        // business-day stepping (used by the pricer after M-10 calendar defaulting)
        // produce identical daily schedules and the two valuations agree.
        let as_of = date(2024, 8, 14);
        let start = date(2024, 8, 1);
        let end = date(2024, 8, 30);

        let disc_id = CurveId::new("USD-OIS");
        let fwd_id = CurveId::new("USD-OIS-FWD");
        let disc_rate: f64 = 0.02;
        let df_1y = (-disc_rate).exp();
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, df_1y)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let fwd_rate = 0.03;
        let fwd = ForwardCurve::flat(fwd_id.clone(), as_of, fwd_rate, DayCount::Act360)
            .expect("forward curve");

        let fixing_rate = 0.05;
        let mut obs = Vec::new();
        let mut d = start;
        while d < as_of {
            obs.push((d, fixing_rate));
            d = d.add_weekdays(1).expect("valid date shift");
        }
        let fixings = ScalarTimeSeries::new(
            format!("FIXING:{}", fwd_id.as_str()),
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings series");

        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(fixings);

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SEASONED"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id,
                index_id: fwd_id.as_str().into(),
                forward_curve_id: fwd_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let pv = swap.value(&ctx, as_of).expect("seasoned OIS PV");

        let mut acc = 1.0;
        let mut day = start;
        while day < end {
            let next = day.add_weekdays(1).expect("valid date shift");
            let step_end = if next > end { end } else { next };
            let dcf = DayCount::Act360
                .year_fraction(day, step_end, DayCountContext::default())
                .expect("dcf");
            if day < as_of {
                acc *= 1.0 + fixing_rate * dcf;
            } else {
                // ForwardCurve::flat models continuous growth exp(fwd_rate * dcf).
                acc *= (fwd_rate * dcf).exp();
            }
            day = step_end;
        }

        let payment_date = add_payment_delay(end, 0, None).expect("payment delay");
        let df = disc.df_between_dates(as_of, payment_date).expect("df");
        let expected = 1_000_000.0 * (acc - 1.0) * df;

        let diff = (pv.amount() - expected).abs();
        // Allow small tolerance for day count/business day handling differences
        assert!(
            diff < 0.01,
            "Seasoned OIS PV should match fixing/projection compounding, diff={}",
            diff
        );
    }

    #[test]
    fn compounded_ois_with_lookback_uses_discount_only_projection_when_forward_missing() {
        // Single-curve OIS setups often only load the discount curve. We still want
        // lookback/shift to take effect (i.e., not be silently ignored).
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let swap_no_lookback = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-NO-LOOKBACK"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id, // single-curve: same id as discount
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }, // lookback=0
                fixing_calendar_id: None,
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let mut swap_lookback = swap_no_lookback.clone();
        swap_lookback.id = InstrumentId::new("OIS-LOOKBACK-2D");
        // Cleared-OIS presets (sofr/sonia/...) are plain in-arrears with no
        // lookback; use an explicit FRN-style 2-day lookback to exercise the
        // lookback path without a forward curve.
        swap_lookback.float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };

        // Both should price without a forward curve present.
        let pv0 = swap_no_lookback.value(&ctx, as_of).expect("pv no lookback");
        let pv2 = swap_lookback.value(&ctx, as_of).expect("pv lookback");

        // The lookback should have a non-zero effect under a non-flat curve.
        assert!(
            (pv0.amount() - pv2.amount()).abs() > 1e-8,
            "Expected PV to differ with lookback; pv0={}, pv2={}",
            pv0.amount(),
            pv2.amount()
        );
    }

    /// Tests that compounded OIS pricing fails when fixing_calendar_id is specified but not
    /// found in the calendar_by_id.
    ///
    /// This validates the fix for the silent fallback to weekday stepping issue identified
    /// in the quant code review. For RFR compounding (SOFR, ESTR), incorrect calendar
    /// handling produces material accrual errors.
    #[test]
    fn compounded_ois_fails_when_calendar_missing() {
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        // Create swap with an explicitly specified but non-existent fixing calendar
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-MISSING-CAL"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                // This calendar ID does not exist in the registry
                fixing_calendar_id: Some("NONEXISTENT-CALENDAR-XYZ".into()),
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        // Pricing should fail with a validation error about the missing calendar
        let result = swap.value(&ctx, as_of);
        assert!(
            result.is_err(),
            "Expected pricing to fail when fixing_calendar_id is specified but not found"
        );

        let err = result.expect_err("Expected pricing to fail");
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("NONEXISTENT-CALENDAR-XYZ") || err_msg.contains("calendar"),
            "Error message should mention the missing calendar ID, got: {}",
            err_msg
        );
    }

    /// Tests that compounded OIS pricing succeeds with convention defaults when no
    /// fixing calendar is specified.
    ///
    /// When fixing_calendar_id is None, we fall back to the rate index conventions
    /// (calendar + payment lag) instead of weekday-only stepping.
    #[test]
    fn compounded_ois_succeeds_with_weekday_stepping_when_no_calendar() {
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        // Create swap with NO fixing_calendar_id (defaults should be applied)
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-NO-CALENDAR"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                // No fixing_calendar_id - intentional weekday stepping
                fixing_calendar_id: None,
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let resolved = swap.resolved_float_leg().expect("resolved float leg");
        // calendar_id: None stays None (no longer overridden by convention).
        // Users wanting convention calendars should set them explicitly.
        assert_eq!(resolved.calendar_id.as_deref(), None);
        assert_eq!(resolved.fixing_calendar_id.as_deref(), None);
        // payment_lag_days: 0 is explicitly set and stays 0 (not overridden by convention).
        // Use negative value (e.g., -1) to request convention default.
        assert_eq!(resolved.payment_lag_days, 0);

        // Pricing should succeed when defaults are applied
        let result = swap.value(&ctx, as_of);
        assert!(
            result.is_ok(),
            "Expected pricing to succeed with convention defaults, got: {:?}",
            result.err()
        );

        // Verify we get a reasonable PV (non-zero, finite)
        let pv = result.expect("Pricing should succeed");
        assert!(
            pv.amount().is_finite(),
            "PV should be finite, got: {}",
            pv.amount()
        );
    }

    #[test]
    fn compounded_ois_value_raw_matches_leg_pricer_without_forward_curve() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve");

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-VALUE-RAW-NO-FWD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let pv_fixed = swap.pv_fixed_leg(&disc, as_of).expect("fixed leg");
        let pv_float = swap
            .pv_float_leg(&ctx, as_of)
            .expect("compounded float leg");
        let expected = pv_float - pv_fixed;

        let actual = compute_pv_raw(&swap, &ctx, as_of).expect("value_raw should succeed");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "value_raw should use compounded OIS leg pricing, diff={diff}"
        );
    }

    #[test]
    fn compounded_ois_schedule_matches_leg_pricer_without_forward_curve() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SCHEDULE-NO-FWD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
        let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "canonical IRS schedule should support single-curve compounded OIS, diff={diff}"
        );
        let mut lagged = swap;
        lagged.fixed_leg.payment_lag_days = 3;
        lagged.float_leg.payment_lag_days = 3;
        let lagged_pv = compute_pv_raw(&lagged, &ctx, as_of).expect("lagged leg-pricer pv");
        let schedule_pv = discount_irs_schedule(&lagged, &ctx, as_of).expect("lagged schedule pv");
        assert!(
            (lagged_pv - schedule_pv).abs() < 1e-8,
            "payment lag must be applied once and fixed coupons must retain contractual accrual"
        );
    }

    #[test]
    fn compounded_ois_schedule_matches_seasoned_fixings_and_projection() {
        use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

        let as_of = date(2024, 8, 14);
        let start = date(2024, 8, 1);
        let end = date(2024, 8, 30);

        let disc_id = CurveId::new("USD-OIS");
        let fwd_id = CurveId::new("USD-OIS-FWD");
        let disc_rate: f64 = 0.02;
        let df_1y = (-disc_rate).exp();
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, df_1y)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let fwd_rate = 0.03;
        let fwd = ForwardCurve::flat(fwd_id.clone(), as_of, fwd_rate, DayCount::Act360)
            .expect("forward curve");

        let fixing_rate = 0.05;
        let mut obs = Vec::new();
        let mut d = start;
        while d < as_of {
            obs.push((d, fixing_rate));
            d = d.add_weekdays(1).expect("valid date shift");
        }
        let fixings = ScalarTimeSeries::new(
            format!("FIXING:{}", fwd_id.as_str()),
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings series");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(fixings);

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SCHEDULE-SEASONED"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id,
                index_id: fwd_id.as_str().into(),
                forward_curve_id: fwd_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
        let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "canonical IRS schedule should preserve seasoned compounded OIS economics, diff={diff}"
        );
    }

    /// Test OIS floating leg PV matches analytical identity: PV_float = N × (DF(start) - DF(end))
    ///
    /// For single-curve OIS with no lookback, no observation shift, and no spread,
    /// the compounded floating leg PV should exactly equal the discount factor identity.
    /// This is a fundamental property of OIS pricing that must hold.
    ///
    /// # References
    ///
    /// - Hull, J.C. "Options, Futures, and Other Derivatives", Chapter 7 `docs/REFERENCES.md#hull-options-futures`
    /// - The identity follows from: ∏(1 + r_i × dcf_i) = DF(start)/DF(end)
    ///   when r_i is derived from the discount curve.
    #[test]
    fn ois_floating_leg_matches_analytical_identity() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 2); // Tuesday
        // Use dates that don't require business day adjustment (both weekdays)
        let start = date(2024, 3, 4); // Monday
        let end = date(2024, 6, 3); // Monday

        // Create a non-flat curve to make the test meaningful
        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.9925), // ~3% rate
                (0.5, 0.9850),  // ~3% rate
                (1.0, 0.9650),  // ~3.5% rate
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve");

        // Create an OIS swap with NO lookback, NO observation shift, NO spread.
        // These are the conditions under which the identity is exact.
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-IDENTITY-TEST"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO, // Zero fixed rate for this test
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0, // No payment delay for exact identity
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id, // Single-curve: forward = discount
                spread_bp: rust_decimal::Decimal::ZERO, // No spread
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears {
                    lookback_days: 0, // No lookback // No observation shift
                },
                fixing_calendar_id: None,
                payment_lag_days: 0, // No payment delay
                end_of_month: false,
            })
            .build()
            .expect("swap");

        // Calculate floating leg PV using the pricer
        let pv_float = swap.pv_float_leg(&ctx, as_of).expect("float leg PV");

        // Calculate analytical identity: N × (DF(start) - DF(end))
        // Note: This is the PV of receiving the floating leg payments
        let df_start = disc.df_between_dates(as_of, start).expect("df_start");
        let df_end = disc.df_between_dates(as_of, end).expect("df_end");
        let expected_pv = swap.notional.amount() * (df_start - df_end);

        // The identity should hold to high precision (< 1 currency unit on 10MM)
        let error = (pv_float - expected_pv).abs();
        assert!(
            error < 1.0,
            "OIS floating leg identity violated!\n\
             Computed PV:  {:.6}\n\
             Expected PV:  {:.6}\n\
             Error:        {:.6}\n\
             DF(start):    {:.6}\n\
             DF(end):      {:.6}",
            pv_float,
            expected_pv,
            error,
            df_start,
            df_end
        );

        // Additional check: error should be < 0.01% of notional
        let relative_error = error / swap.notional.amount();
        assert!(
            relative_error < 1e-6,
            "OIS identity relative error too large: {:.2e}",
            relative_error
        );
    }
}
