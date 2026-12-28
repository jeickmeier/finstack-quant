//! Convertible contract mapping and node exercise decisions.

use std::collections::BTreeMap;

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::{CFKind, CashFlow};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::time_grid::map_date_to_step;
use finstack_quant_core::{Error, Result};

use super::engine::{
    ConvertibleModel, PricingInputs, entitlement_date, is_final_redemption,
    mandatory_conversion_date,
};
use super::soft_call::SoftCallProbability;
use crate::convertible::ConvertibleBond;
use crate::{ConversionEvent, ConversionPolicy};

/// Contractual debt events and exercise decisions shared by both credit models.
pub(super) struct ConvertibleBondValuator {
    /// Conversion ratio (shares per bond) - used for standard conversion policies.
    conversion_ratio: f64,
    /// Face value of the bond
    pub(super) face_value: f64,
    /// Coupon cashflows mapped to tree steps
    pub(super) coupon_map: FxHashMap<usize, f64>,
    /// Scheduled principal payments, distinct from coupons and PIK capitalization.
    pub(super) principal_map: FxHashMap<usize, f64>,
    /// Principal after scheduled events at each node; terminal entry is the
    /// amount exchangeable for shares immediately before final redemption.
    pub(super) principal_by_step: Vec<f64>,
    /// Discounted recovery of principal over each step, conditional on survival
    /// to the step start. Default extinguishes the stock and the bond.
    pub(super) recovery_by_step: Vec<f64>,
    /// Call prices mapped to tree steps (step -> price).
    /// For exercise periods, every step within the period maps to the call price.
    call_map: FxHashMap<usize, f64>,
    /// Put prices mapped to tree steps (step -> price).
    /// For exercise periods, every step within the period maps to the put price.
    put_map: FxHashMap<usize, f64>,
    /// Conversion policy
    conversion_policy: ConversionPolicy,
    /// Steps (or spot condition) at which conversion is permitted, resolved
    /// once from the policy so node decisions do no date arithmetic.
    conversion_window: ConversionWindow,
    /// Probability that the soft-call trigger is met at a node; `None` when
    /// the bond has no soft-call trigger (calls are then unconditional).
    soft_call: Option<SoftCallProbability>,
    /// Per-step risk-free discount factors: `rf_step_dfs[i] = curve.df(t_{i+1}) / curve.df(t_i)`.
    /// Uses the full discount curve term structure instead of a flat rate.
    pub(super) rf_step_dfs: Vec<f64>,
    /// Conditional survival factors; only `tree` applies them to all continuation claims.
    pub(super) survival_factors: Vec<f64>,
    /// Per-step credit discount of the cash part of the claim
    /// ([`ConvertibleModel::credit_discount`]).
    pub(super) credit_step_dfs: Vec<f64>,
    /// Whether the bond carries dividend protection (`AdjustPrice` or
    /// `AdjustRatio`). When set, the conversion ratio accretes at the
    /// dividend yield: `ratio(t) = ratio_0 * exp(q * t)`; see
    /// [`ConvertibleBondValuator::conversion_value`].
    pub(super) dividend_protected: bool,
    /// Whether rights exercisable today are live. The OAS search withholds
    /// them to price the bond held through today.
    pub(super) exercise_today: bool,
}

/// Where conversion is permitted on the tree, resolved from the policy.
enum ConversionWindow {
    /// Every step (voluntary conversion).
    Always,
    /// Inclusive step range (mandatory date or conversion window).
    Steps { start: usize, end: usize },
    /// Node spot must reach the threshold (price-trigger barrier approximation).
    SpotAtLeast(f64),
    /// Not modelable on the tree (IPO / change-of-control events).
    Never,
}

/// Dated events on the equity grid, in contractual order.
///
/// A payment may share a step with an exercise on or after its entitlement
/// date, but not with an earlier one: the exercise would collect it.
struct EventSteps<N> {
    /// ACT/365F nearest step of a date.
    nearest: N,
    /// Last exercise that would round onto the terminal step of a later
    /// payment, and the step before it. Events through that date go no later.
    before_terminal: Option<(Date, usize)>,
    /// Payments moved past an earlier exercise: entitlement date to the first
    /// step allowed for that payment and every later event.
    shifts: BTreeMap<Date, usize>,
    /// Date at which each step accrues interest and measures principal: its
    /// grid date, or the exercise date where the two sides of a payment had
    /// to be separated.
    exercise_dates: Vec<Date>,
}

impl<N: Fn(Date) -> Result<usize>> EventSteps<N> {
    /// Order the payments of `schedule` against the last date of every
    /// conversion, call and put right, and the first date of every call, on
    /// the grid `step_dates`.
    ///
    /// A payment that rounds onto an earlier exercise moves to the next step
    /// and later events follow it. No step follows the terminal one, so there
    /// the exercise moves back instead.
    fn new(
        bond: &ConvertibleBond,
        schedule: &CashFlowSchedule,
        step_dates: &[Date],
        nearest: N,
    ) -> Result<Self> {
        let base_date = step_dates[0];
        let conversion_end = match &bond.conversion.policy {
            ConversionPolicy::Window { end, .. } => Some(*end),
            policy => mandatory_conversion_date(policy),
        };
        // The issuer gains by calling before a payment, so the start of a call
        // counts too. A holder with an open right waits for the payment.
        let cash_exits = bond.call_put.iter().flat_map(|schedule| {
            let calls = schedule
                .calls
                .iter()
                .flat_map(|call| [call.start, call.end]);
            calls.chain(schedule.puts.iter().map(|put| put.end))
        });
        let mut events = Vec::new();
        for date in conversion_end.into_iter().chain(cash_exits) {
            if date > base_date && date <= bond.maturity {
                events.push((date, true));
            }
        }
        for flow in schedule.get_flows() {
            let kind = flow.get_kind();
            let amount = flow.get_amount().amount();
            // PIK pays no cash but raises the principal a later exercise gets.
            // Negative principal is the purchase draw, which no exercise avoids.
            let owed = if kind.is_principal_like() {
                amount > 0.0
            } else {
                kind.is_cash_settlement() && amount != 0.0
            };
            if owed || kind == CFKind::Pik {
                let date = entitlement_date(flow);
                if date > base_date {
                    events.push((date, false));
                }
            }
        }
        // On equal dates the payment vests before the exercise.
        events.sort_unstable();
        let mut steps = Self {
            nearest,
            before_terminal: None,
            shifts: BTreeMap::new(),
            exercise_dates: step_dates.to_vec(),
        };
        let terminal = step_dates.len() - 1;
        // The root is today, so it cannot stand in for a future exercise.
        if terminal > 1
            && let Some(last_payment) = events.iter().rposition(|&(_, is_exercise)| !is_exercise)
            && let Some(&(exercise, _)) = events[..last_payment]
                .iter()
                .rfind(|(_, is_exercise)| *is_exercise)
            && (steps.nearest)(exercise)? == terminal
        {
            steps.before_terminal = Some((exercise, terminal - 1));
        }
        let (mut exercise, mut exercise_step) = (base_date, 0);
        for (date, is_exercise) in events {
            let step = steps.step(date)?;
            if is_exercise {
                if step != (steps.nearest)(date)? {
                    steps.exercise_dates[step] = date;
                }
                (exercise, exercise_step) = (date, step);
            } else if step == exercise_step {
                if step == terminal {
                    return Err(Error::Validation(format!(
                        "convertible payment on {date} must follow exercise on {exercise}; increase tree_steps"
                    )));
                }
                // The grid date can already include the later payment.
                steps.exercise_dates[step] = exercise;
                steps.shifts.insert(date, step + 1);
            }
        }
        Ok(steps)
    }

    /// Step of the event on `date`: the nearest one that keeps the order.
    fn step(&self, date: Date) -> Result<usize> {
        let mut step = (self.nearest)(date)?;
        if let Some((last, cap)) = self.before_terminal
            && date <= last
        {
            step = step.min(cap);
        }
        let floor = self
            .shifts
            .range(..=date)
            .next_back()
            .map_or(0, |(_, &step)| step);
        Ok(step.max(floor))
    }
}

impl ConvertibleBondValuator {
    /// Create a new convertible bond valuator with full term structure discount factors.
    ///
    /// Unlike the flat-rate approach, this extracts per-step discount factors from the
    /// risk-free and credit curves, capturing the full shape of the yield curve.
    ///
    /// `model` decides how a payment moved onto the lattice grid keeps its
    /// present value: by survival and recovery on the defaultable-equity
    /// lattice, by the credit spread on the others.
    pub(super) fn new(
        bond: &ConvertibleBond,
        inputs: &PricingInputs,
        steps: usize,
        base_date: Date,
        market_context: &MarketContext,
        model: ConvertibleModel,
    ) -> Result<Self> {
        let cashflow_schedule = &inputs.cashflow_schedule;
        let volatility = inputs.volatility;
        // Use effective conversion ratio (includes anti-dilution adjustments)
        let conversion_ratio = bond.effective_conversion_ratio().ok_or_else(|| {
            Error::Internal("convertible tree pricer requires effective conversion ratio".into())
        })?;

        // Date mapping uses the same ACT/365F clock as the equity process.
        // Coupon day counts determine amounts only, never event locations.
        let nearest = |date: Date| {
            map_date_to_step(
                base_date,
                date.clamp(base_date, bond.maturity),
                bond.maturity,
                steps,
                DayCount::Act365F,
                DayCountContext::default(),
            )
        };
        let mut step_dates = Vec::with_capacity(steps + 1);
        let total_calendar_days = (bond.maturity - base_date).whole_days();

        for i in 0..=steps {
            let offset_days = if i == steps {
                total_calendar_days
            } else {
                ((total_calendar_days as f64) * (i as f64 / steps as f64)).round() as i64
            };
            step_dates.push(base_date + time::Duration::days(offset_days));
        }
        let events = EventSteps::new(bond, cashflow_schedule, &step_dates, nearest)?;
        let exercise_dates = &events.exercise_dates;
        let to_step = |date: Date| events.step(date);

        let rf_curve = market_context.get_discount(bond.discount_curve_id.as_str())?;
        let hazard = model.hazard(bond, market_context)?;
        let survival_between = |start: Date, end: Date| {
            super::engine::conditional_survival(hazard.as_deref(), start, end)
        };
        let credit_discount = |start: Date, end: Date| {
            let recovery_rate = bond.recovery_rate.unwrap_or(0.0);
            model.credit_discount(
                rf_curve.as_ref(),
                hazard.as_deref(),
                recovery_rate,
                start,
                end,
            )
        };
        let mut coupon_map: FxHashMap<usize, f64> = FxHashMap::default();
        let mut principal_map: FxHashMap<usize, f64> = FxHashMap::default();
        // Exercise and make-whole amounts must exclude separately booked cash.
        let mut booked: Vec<(usize, &CashFlow)> = Vec::new();
        let mut paid_through = exercise_dates.clone();
        let mut effective_step_dates = exercise_dates.clone();
        for cf in cashflow_schedule.get_flows() {
            if cf.get_date() <= base_date || !cf.get_kind().is_cash_settlement() {
                continue;
            }
            // A completed coupon or repayment belongs to the holder even if
            // payment lags. Book it outside the exercise choice, at its value
            // on that step.
            let entitled = entitlement_date(cf);
            let step = to_step(entitled)?;
            booked.push((step, cf));
            paid_through[step] = paid_through[step].max(cf.get_date());
            if cf.get_date() <= bond.maturity && cf.get_kind().is_principal_like() {
                for slot in &mut effective_step_dates[step..] {
                    *slot = (*slot).max(entitled);
                }
            }
            // Preserve the contractual payment PV when a date is rounded onto
            // the equity grid, including final coupons paid after maturity.
            let correction = rf_curve.df_between_dates(base_date, cf.get_date())?
                * credit_discount(base_date, cf.get_date())?
                / (rf_curve.df_between_dates(base_date, step_dates[step])?
                    * credit_discount(base_date, step_dates[step])?);
            let target = if cf.get_kind().is_principal_like() {
                &mut principal_map
            } else {
                &mut coupon_map
            };
            let tail_recovery = if model == ConvertibleModel::DefaultableEquity
                && cf.get_kind().is_principal_like()
                && cf.get_date() > bond.maturity
            {
                bond.recovery_rate.unwrap_or(0.0)
                    * crate::rates_credit::continuous_frp_weight(
                        rf_curve.df_between_dates(bond.maturity, cf.get_date())?,
                        survival_between(bond.maturity, cf.get_date())?,
                    )?
            } else {
                0.0
            };
            *target.entry(step).or_insert(0.0) +=
                cf.get_amount().amount() * (correction + tail_recovery);
        }
        // The exclusion lasts through the payment lag, not just on the
        // accrual-end step. New-period accrual still belongs to a cash exit.
        for step in 1..=steps {
            paid_through[step] = paid_through[step].max(paid_through[step - 1]);
        }
        let balance_path = cashflow_schedule.outstanding_by_date()?;
        let mut principal_by_step: Vec<f64> = cashflow_schedule
            .outstanding_at_dates(&effective_step_dates)?
            .into_iter()
            .map(|balance| balance.amount().max(0.0))
            .collect();
        // At final conversion, the holder exchanges the residual redemption
        // claim. Earlier scheduled amortization is paid outside exercise.
        principal_by_step[steps] = cashflow_schedule
            .get_flows()
            .iter()
            .filter(|cf| is_final_redemption(cf, bond.maturity))
            .map(|cf| cf.get_amount().amount())
            .sum();

        // One accrual index serves every call/put exercise date below.
        let accrual = super::engine::accrual_index(cashflow_schedule)?;

        // Map call/put schedules to tree steps, supporting exercise periods.
        let mut call_map: FxHashMap<usize, f64> = FxHashMap::default();
        let mut put_map: FxHashMap<usize, f64> = FxHashMap::default();

        if let Some(ref call_put) = bond.call_put {
            for call in &call_put.calls {
                if call.end >= base_date && call.start <= bond.maturity {
                    let start_step = to_step(call.start)?;
                    let end_step = to_step(call.end)?;

                    let reference_curve = if let Some(spec) = &call.make_whole {
                        Some((
                            market_context.get_discount(&spec.reference_curve_id)?,
                            spec.spread_bp / 10_000.0,
                        ))
                    } else {
                        None
                    };

                    // For overlapping call windows (e.g., step-down calls), the issuer
                    // will select the *cheapest* call price available at each step.
                    for (s, &exercise_date) in exercise_dates
                        .iter()
                        .enumerate()
                        .take(end_step + 1)
                        .skip(start_step)
                    {
                        let accrued = accrual
                            .accrued_after_payments(exercise_date, paid_through[s])?
                            .amount();
                        let floor_price = principal_by_step[s] * call.price_pct_of_par / 100.0;
                        let call_price = if let Some((curve, spread)) = &reference_curve {
                            let mut pv_remaining = 0.0;
                            // A lagged coupon's payment date must not
                            // exclude principal still unpaid at the call.
                            for (_, cashflow) in booked.iter().filter(|(step, _)| *step > s) {
                                let df =
                                    curve.df_between_dates(exercise_date, cashflow.get_date())?;
                                let tau = curve.day_count().year_fraction(
                                    exercise_date,
                                    cashflow.get_date(),
                                    finstack_quant_core::dates::DayCountContext::default(),
                                )?;
                                pv_remaining +=
                                    cashflow.get_amount().amount() * df * (-spread * tau).exp();
                            }
                            (floor_price + accrued).max(pv_remaining)
                        } else {
                            floor_price + accrued
                        };
                        call_map
                            .entry(s)
                            .and_modify(|p| *p = p.min(call_price))
                            .or_insert(call_price);
                    }
                }
            }

            for put in &call_put.puts {
                if put.end >= base_date && put.start <= bond.maturity {
                    let start_step = to_step(put.start)?;
                    let end_step = to_step(put.end)?;

                    // For overlapping put windows, the holder will select the *highest*
                    // put price available at each step.
                    for (s, &exercise_date) in exercise_dates
                        .iter()
                        .enumerate()
                        .take(end_step + 1)
                        .skip(start_step)
                    {
                        let dirty_put_price = principal_by_step[s] * put.price_pct_of_par / 100.0
                            + accrual
                                .accrued_after_payments(exercise_date, paid_through[s])?
                                .amount();
                        put_map
                            .entry(s)
                            .and_modify(|p| *p = p.max(dirty_put_price))
                            .or_insert(dirty_put_price);
                    }
                }
            }
        }

        // Derive conversion price from notional / ratio
        let conversion_price = if conversion_ratio > 0.0 {
            bond.notional.amount() / conversion_ratio
        } else {
            0.0
        };

        // ---- M1: Per-step discount factors from full term structure ----
        let recovery = match (bond.recovery_rate, bond.credit_curve_id.as_ref()) {
            (Some(r), _) if !r.is_finite() || !(0.0..=1.0).contains(&r) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Convertible bond {} has recovery_rate={r}; expected finite value in \
                     [0.0, 1.0] (was previously clamped silently, which masked invalid input)",
                    bond.id.as_str()
                )));
            }
            (Some(r), _) => r,
            (None, Some(_)) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Convertible bond {} requires an explicit recovery_rate when credit_curve_id is set",
                    bond.id.as_str()
                )));
            }
            (None, None) => 0.0,
        };

        let mut rf_step_dfs = Vec::with_capacity(steps);
        let mut survival_factors = Vec::with_capacity(steps);
        let mut credit_step_dfs = Vec::with_capacity(steps);
        let mut recovery_by_step = Vec::with_capacity(steps);
        let mut boundaries = Vec::new();
        let mut bal_start_idx = 0usize;
        for dates in step_dates.windows(2) {
            let start = dates[0];
            let end = dates[1];
            rf_step_dfs.push(rf_curve.df_between_dates(start, end)?);
            let survival = survival_between(start, end)?;
            if !(survival > 0.0 && survival.is_finite()) {
                return Err(Error::Validation(format!(
                    "convertible tree requires a positive finite survival probability per step, \
                     got {survival}"
                )));
            }
            survival_factors.push(survival);
            let credit_df = credit_discount(start, end)?;
            if !(credit_df > 0.0 && credit_df.is_finite()) {
                return Err(Error::Validation(format!(
                    "convertible tree requires a positive credit discount factor per step, \
                     got {credit_df}"
                )));
            }
            credit_step_dfs.push(credit_df);
            // Split default integration at actual principal events. In
            // particular, never average in an amortization or PIK event that
            // has not yet happened.
            while bal_start_idx < balance_path.len() && balance_path[bal_start_idx].0 <= start {
                bal_start_idx += 1;
            }
            boundaries.clear();
            boundaries.push(start);
            let mut scan = bal_start_idx;
            while scan < balance_path.len() && balance_path[scan].0 < end {
                boundaries.push(balance_path[scan].0);
                scan += 1;
            }
            boundaries.push(end);
            let mut recovery_pv = 0.0;
            let mut principal_idx = bal_start_idx;
            for interval in boundaries.windows(2) {
                let left = interval[0];
                let right = interval[1];
                while principal_idx < balance_path.len() && balance_path[principal_idx].0 <= left {
                    principal_idx += 1;
                }
                let principal = if principal_idx > 0 {
                    balance_path[principal_idx - 1].1.amount()
                } else {
                    bond.notional.amount()
                }
                .max(0.0);
                let weight = crate::rates_credit::continuous_frp_weight(
                    rf_curve.df_between_dates(left, right)?,
                    survival_between(left, right)?,
                )?;
                recovery_pv += recovery
                    * principal
                    * weight
                    * rf_curve.df_between_dates(start, left)?
                    * survival_between(start, left)?;
            }
            recovery_by_step.push(recovery_pv);
        }

        if let ConversionPolicy::MandatoryVariable {
            upper_conversion_price,
            lower_conversion_price,
            ..
        } = &bond.conversion.policy
        {
            super::engine::validate_mandatory_variable_bounds(
                *lower_conversion_price,
                *upper_conversion_price,
            )?;
        }

        Ok(Self {
            conversion_ratio,
            face_value: bond.notional.amount(),
            coupon_map,
            principal_map,
            principal_by_step,
            recovery_by_step,
            call_map,
            put_map,
            conversion_window: Self::conversion_window(
                &bond.conversion.policy,
                conversion_price,
                base_date,
                bond.maturity,
                to_step,
            )?,
            conversion_policy: bond.conversion.policy.clone(),
            soft_call: bond
                .soft_call_trigger
                .as_ref()
                .map(|trigger| SoftCallProbability::new(trigger, conversion_price, volatility)),
            rf_step_dfs,
            survival_factors,
            credit_step_dfs,
            dividend_protected: bond.conversion.dividend_adjustment.is_protected(),
            exercise_today: true,
        })
    }

    /// Whether conversion is mandatory (forced) when allowed, regardless of optimality.
    ///
    /// For `MandatoryOn` and `MandatoryVariable` policies, the holder **must** convert
    /// at the specified date -- even if conversion value is below redemption value.
    /// This correctly models PERCS/DECS where holders bear downside equity risk.
    pub(super) fn conversion_is_mandatory(&self) -> bool {
        super::engine::is_mandatory_policy(&self.conversion_policy)
    }

    /// Check if conversion is allowed at a given time step.
    ///
    /// Date-based policies (`MandatoryOn`, `Window`, `MandatoryVariable`) use
    /// the same ordered date mapping as coupons and cash exercise.
    ///
    /// For `PriceTrigger`, we use a barrier approximation: the node spot price
    /// is compared against the trigger level (a percent of the conversion
    /// price).
    ///
    /// ## Modeling scope (mandatory convertibles)
    ///
    /// For `MandatoryOn` and `MandatoryVariable`, conversion is modeled ONLY at
    /// the single tree step mapped from the mandatory conversion date. Early
    /// voluntary conversion before that date (a feature of some mandatory
    /// structures) is not modeled; before the mandatory step the holder simply
    /// carries the continuation value.
    pub(super) fn conversion_allowed(&self, step: usize, node_spot: f64) -> bool {
        if step == 0 && !self.exercise_today && !self.conversion_is_mandatory() {
            return false;
        }
        match self.conversion_window {
            ConversionWindow::Always => true,
            ConversionWindow::Steps { start, end } => step >= start && step <= end,
            ConversionWindow::SpotAtLeast(threshold) => node_spot >= threshold,
            ConversionWindow::Never => false,
        }
    }

    /// Resolve the conversion policy to tree steps once per valuator.
    ///
    /// Date-based policies use the nearest ACT/365F step subject to coupon
    /// ordering. `PriceTrigger` uses
    /// the instantaneous node spot against `conversion_price × threshold_pct /
    /// 100` as a barrier approximation (its k-of-n-day observation window is
    /// path-dependent and not modeled); IPO / change-of-control events need
    /// external event probabilities and are treated as no conversion.
    fn conversion_window(
        policy: &ConversionPolicy,
        conversion_price: f64,
        base_date: Date,
        maturity: Date,
        to_step: impl Fn(Date) -> Result<usize>,
    ) -> Result<ConversionWindow> {
        Ok(match policy {
            ConversionPolicy::Voluntary => ConversionWindow::Always,
            ConversionPolicy::MandatoryOn(date) => {
                let step = to_step(*date)?;
                ConversionWindow::Steps {
                    start: step,
                    end: step,
                }
            }
            ConversionPolicy::MandatoryVariable {
                conversion_date, ..
            } => {
                let step = to_step(*conversion_date)?;
                ConversionWindow::Steps {
                    start: step,
                    end: step,
                }
            }
            ConversionPolicy::Window { start, end } => {
                // A seasoned voluntary window can already be open, or have
                // ended. Intersect with the live interval before mapping:
                // map_date_to_step does not accept dates before base_date.
                let live_start = (*start).max(base_date);
                let live_end = (*end).min(maturity);
                if live_start > live_end {
                    ConversionWindow::Never
                } else {
                    ConversionWindow::Steps {
                        start: to_step(live_start)?,
                        end: to_step(live_end)?,
                    }
                }
            }
            ConversionPolicy::UponEvent(ConversionEvent::PriceTrigger(trigger)) => {
                ConversionWindow::SpotAtLeast(trigger.level(conversion_price))
            }
            ConversionPolicy::UponEvent(
                ConversionEvent::QualifiedIpo | ConversionEvent::ChangeOfControl,
            ) => ConversionWindow::Never,
        })
    }

    /// Compute the conversion value at a given node, accounting for variable delivery
    /// ratios under `MandatoryVariable` policies (PERCS/DECS/ACES).
    ///
    /// For standard policies, conversion value = conversion_ratio * spot.
    /// For `MandatoryVariable`:
    ///   - spot <= lower_price: max_ratio * spot = (face/lower_price) * spot (loss)
    ///   - lower_price < spot <= upper_price: face value (variable ratio delivers par)
    ///   - spot > upper_price: min_ratio * spot = (face/upper_price) * spot (capped upside)
    ///
    /// ## Dividend protection (`ratio_accretion`)
    ///
    /// `ratio_accretion` is the dividend-protection factor `exp(q * t)` at the
    /// node's step time `t` (1.0 when the bond is unprotected; see
    /// [`DividendAdjustment`](crate::DividendAdjustment)).
    /// The stored
    /// `conversion_ratio` already includes anti-dilution event adjustments, so
    /// protection composes multiplicatively on top of those (event-adjusted
    /// ratio first, then time accretion). For `MandatoryVariable`, the same
    /// factor is applied uniformly to every delivery-ratio regime — the
    /// max-ratio, par-delivery, and min-ratio branches all scale by
    /// `ratio_accretion` while the regime boundaries stay at their contractual
    /// spot levels.
    pub(super) fn conversion_value(&self, spot: f64, ratio_accretion: f64, step: usize) -> f64 {
        let base = match &self.conversion_policy {
            ConversionPolicy::MandatoryVariable {
                upper_conversion_price,
                lower_conversion_price,
                ..
            } => super::engine::mandatory_variable_value(
                self.face_value,
                *lower_conversion_price,
                *upper_conversion_price,
                spot,
            ),
            _ => spot * self.conversion_ratio,
        };
        // Take the principal fraction first: the product can overflow alone.
        base * ratio_accretion * (self.principal_by_step[step] / self.face_value)
    }

    /// Get call price at a given step (if callable)
    pub(super) fn call_price_at_step(&self, step: usize) -> Option<f64> {
        if step == 0 && !self.exercise_today {
            return None;
        }
        self.call_map.get(&step).copied()
    }

    /// Get put price at a given step (if puttable)
    pub(super) fn put_price_at_step(&self, step: usize) -> Option<f64> {
        if step == 0 && !self.exercise_today {
            return None;
        }
        self.put_map.get(&step).copied()
    }

    /// Probability that the issuer may call at a node with spot `node_spot`.
    ///
    /// Without a soft-call trigger every call is allowed (`1.0`). With one, it
    /// is the probability that the share price closed at or above the trigger
    /// on at least `required_days_above` of the `observation_days` trading days
    /// ending at the node, given the node's spot; see
    /// [`SoftCallProbability`]. A single trigger gates the whole callable life:
    /// a soft-call period followed by an unconditional hard-call period is not
    /// representable.
    ///
    /// # Arguments
    ///
    /// * `node_spot` - Share price at the node, in currency per share.
    pub(super) fn soft_call_probability(&self, node_spot: f64) -> f64 {
        self.soft_call
            .as_ref()
            .map_or(1.0, |probability| probability.at_spot(node_spot))
    }
}
