//! Convertible contract mapping and node exercise decisions.

use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::pricing::equity_lattice::aligned_lattice_nodes;

use super::engine::{
    ConvertibleModel, PricingInputs, entitlement_dates, interval_hazard, is_final_redemption,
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
    /// Defaultable straight debt before and after adding each node's payment.
    /// The split-discount model has separate equity and cash discount laws.
    pub(super) straight_debt: Vec<(f64, f64)>,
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
    /// First node at which the debt exists and conversion can be exercised.
    issue_step: usize,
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

/// Civil date at or before a uniform ACT/365F node and fraction of the next day.
#[derive(Clone, Copy)]
struct CivilPosition {
    date: Date,
    fraction: f64,
}

impl CivilPosition {
    fn log_factor_to(
        self,
        end: Self,
        log_factor: impl Fn(Date, Date) -> Result<f64>,
    ) -> Result<f64> {
        let daily = |date| log_factor(date, date + time::Duration::days(1));
        if self.date == end.date {
            return Ok((end.fraction - self.fraction) * daily(self.date)?);
        }
        let mut left = self.date;
        let mut result = 0.0;
        if self.fraction != 0.0 {
            result = (1.0 - self.fraction) * daily(left)?;
            left += time::Duration::days(1);
        }
        if left < end.date {
            result += log_factor(left, end.date)?;
        }
        if end.fraction != 0.0 {
            result += end.fraction * daily(end.date)?;
        }
        Ok(result)
    }
}

impl ConvertibleBondValuator {
    /// Create a new convertible bond valuator with full term structure discount factors.
    ///
    /// Unlike the flat-rate approach, this extracts per-step discount factors from the
    /// risk-free and credit curves, capturing the full shape of the yield curve.
    ///
    /// `model` decides how cash payable after entitlement is discounted to
    /// the exact entitlement node.
    pub(super) fn new(
        bond: &ConvertibleBond,
        inputs: &PricingInputs,
        requested_steps: usize,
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

        let balance_path = cashflow_schedule.outstanding_by_date()?;
        let entitlements = entitlement_dates(cashflow_schedule)?;
        let future_cash = cashflow_schedule
            .get_flows()
            .iter()
            .zip(entitlements.iter().copied())
            .filter(|(flow, _)| {
                flow.get_date() > base_date
                    && flow.get_kind().is_cash_settlement()
                    && !flow.get_amount().amount_decimal().is_zero()
            })
            .map(|(flow, earned)| (flow, earned.max(base_date)));
        let issue = bond.issue_date.max(base_date);
        let mut event_dates = vec![base_date, issue, bond.maturity];
        let mut previous_balance = cashflow_schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance;
        for (date, balance) in balance_path {
            if balance != previous_balance {
                event_dates.push(date);
                previous_balance = balance;
            }
        }
        event_dates.extend(future_cash.clone().map(|(_, date)| date));
        match &bond.conversion.policy {
            ConversionPolicy::Window { start, end } => event_dates.extend([*start, *end]),
            policy => event_dates.extend(mandatory_conversion_date(policy)),
        }
        if let Some(schedule) = &bond.call_put {
            event_dates.extend(
                schedule
                    .calls
                    .iter()
                    .chain(&schedule.puts)
                    .flat_map(|right| [right.start, right.end]),
            );
        }
        if let ConvertibleModel::FlatSpread { from, .. } = model {
            event_dates.push(from);
        }
        event_dates.retain(|&date| date >= base_date && date <= bond.maturity);
        event_dates.sort_unstable();
        event_dates.dedup();
        let aligned = aligned_lattice_nodes(
            &bond.instrument_pricing_overrides.model_config,
            requested_steps,
            base_date,
            bond.maturity,
            DayCount::Act365F,
            &event_dates,
            false,
        )?;
        let steps = aligned.steps;
        let to_step = |date: Date| {
            event_dates
                .binary_search(&date)
                .map(|index| aligned.nodes[index])
                .map_err(|_| Error::Validation(format!("no convertible lattice knot for {date}")))
        };
        let span = (bond.maturity - base_date).whole_days() as u128;
        let nodes: Vec<_> = (0..=steps)
            .map(|index| {
                let position = span * index as u128;
                CivilPosition {
                    date: base_date + time::Duration::days((position / steps as u128) as i64),
                    fraction: (position % steps as u128) as f64 / steps as f64,
                }
            })
            .collect();
        // Between civil dates, the next day's balance and exercise accrual
        // are not yet effective.
        let exercise_dates: Vec<_> = nodes.iter().map(|node| node.date).collect();

        let rf_curve = market_context.get_discount(bond.discount_curve_id.as_str())?;
        let hazard = model.hazard(bond, market_context)?;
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
        for (cf, entitled) in future_cash {
            // A completed coupon or repayment belongs to the holder even if
            // payment lags. Book it outside the exercise choice, at its value
            // on that step.
            let step = to_step(entitled)?;
            booked.push((step, cf));
            paid_through[step] = paid_through[step].max(cf.get_date());
            let correction = rf_curve.df_between_dates(entitled, cf.get_date())?
                * credit_discount(entitled, cf.get_date())?;
            let target = if cf.get_kind().is_principal_like() {
                &mut principal_map
            } else {
                &mut coupon_map
            };
            let tail_recovery = if model == ConvertibleModel::DefaultableEquity
                && cf.get_kind().is_principal_like()
                && cf.get_date() > bond.maturity
            {
                crate::rates_credit::recovery_pv(
                    rf_curve
                        .df_between_dates(bond.maturity, cf.get_date())?
                        .ln(),
                    interval_hazard(hazard.as_deref(), bond.maturity, cf.get_date())?,
                    1.0,
                    bond.recovery_rate.unwrap_or(0.0),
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
        // Before the purchase draw there is no funded principal or recovery
        // exposure. The issue-date cash itself stays in the tree's cash leg.
        let issued = exercise_dates.partition_point(|date| *date < bond.issue_date);
        let mut principal_by_step = vec![0.0; issued];
        principal_by_step.extend(
            cashflow_schedule
                .outstanding_at_dates(&exercise_dates[issued..])?
                .into_iter()
                .map(|balance| balance.amount()),
        );
        // At final conversion, the holder exchanges the residual redemption
        // claim. Earlier scheduled amortization is paid outside exercise.
        principal_by_step[steps] = cashflow_schedule
            .get_flows()
            .iter()
            .filter(|cf| is_final_redemption(cf, bond.maturity))
            .map(|cf| cf.get_amount().amount())
            .sum();

        // One accrual index serves every call/put exercise date below.
        let accrual = super::engine::accrual_index(cashflow_schedule, bond.notional.currency())?;

        // Map call/put schedules to tree steps, supporting exercise periods.
        let mut call_map: FxHashMap<usize, f64> = FxHashMap::default();
        let mut put_map: FxHashMap<usize, f64> = FxHashMap::default();

        if let Some(ref call_put) = bond.call_put {
            for call in &call_put.calls {
                if call.end >= base_date && call.start <= bond.maturity {
                    let start_step = to_step(call.start.max(base_date))?;
                    let end_step = to_step(call.end.min(bond.maturity))?;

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
                            .get_accrued_after_payments(exercise_date, paid_through[s])?
                            .amount();
                        let floor_price = principal_by_step[s] * call.price_pct_of_par / 100.0;
                        let call_price = if let Some((curve, spread)) = &reference_curve {
                            let mut pv_remaining = 0.0;
                            // A lagged coupon's payment date must not
                            // exclude principal still unpaid at the call.
                            for (_, cashflow) in booked.iter().filter(|(step, _)| *step > s) {
                                let end = CivilPosition {
                                    date: cashflow.get_date(),
                                    fraction: 0.0,
                                };
                                let log_df = nodes[s].log_factor_to(end, |start, end| {
                                    let df = curve.df_between_dates(start, end)?;
                                    let tau = curve.day_count().year_fraction(
                                        start,
                                        end,
                                        DayCountContext::default(),
                                    )?;
                                    Ok(df.ln() - spread * tau)
                                })?;
                                pv_remaining += cashflow.get_amount().amount() * log_df.exp();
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
                    let start_step = to_step(put.start.max(base_date))?;
                    let end_step = to_step(put.end.min(bond.maturity))?;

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
                                .get_accrued_after_payments(exercise_date, paid_through[s])?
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
        let dt = inputs.time_to_maturity / steps as f64;
        for (step, pair) in nodes.windows(2).enumerate() {
            let (start, end) = (pair[0], pair[1]);
            let log_df =
                start.log_factor_to(end, |a, b| Ok(rf_curve.df_between_dates(a, b)?.ln()))?;
            let df = log_df.exp();
            let integrated_hazard =
                start.log_factor_to(end, |a, b| interval_hazard(hazard.as_deref(), a, b))?;
            let survival = (-integrated_hazard).exp();
            if !(df > 0.0 && df.is_finite() && survival > 0.0 && survival <= 1.0) {
                return Err(Error::Validation(format!(
                    "convertible lattice step {step} requires positive finite discount and survival probability \
                     (survival at most 1), got discount={df}, survival={survival}"
                )));
            }
            rf_step_dfs.push(df);
            survival_factors.push(survival);
            let credit_df = match model {
                ConvertibleModel::DefaultableEquity => survival,
                ConvertibleModel::TsiveriotisFernandes => {
                    (-(1.0 - recovery) * integrated_hazard).exp()
                }
                ConvertibleModel::FlatSpread { from, .. } if start.date < from => 1.0,
                ConvertibleModel::FlatSpread {
                    spread,
                    compounding,
                    ..
                } => (-compounding.continuous_spread_shift(-log_df / dt, spread)? * dt).exp(),
            };
            if !(credit_df > 0.0 && credit_df.is_finite()) {
                return Err(Error::Validation(format!(
                    "convertible tree requires a positive credit discount factor per step, \
                     got {credit_df}"
                )));
            }
            credit_step_dfs.push(credit_df);
            // Balance changes are exact knots, so the departing balance
            // remains outstanding throughout this interval.
            recovery_by_step.push(crate::rates_credit::recovery_pv(
                log_df,
                integrated_hazard,
                principal_by_step[step],
                recovery,
            )?);
        }

        // The same deterministic cash is present on every surviving branch.
        // Discount to the next cash event directly so a long chain of rounded
        // one-day factors cannot create equity sensitivity on a cash claim.
        let mut straight_debt = Vec::new();
        // Without a credit source the TF cash and equity legs both use
        // risk-free discounting. Keep the same single-discount arithmetic.
        if model == ConvertibleModel::DefaultableEquity
            || (model == ConvertibleModel::TsiveriotisFernandes && hazard.is_none())
        {
            straight_debt.resize(steps + 1, (0.0, 0.0));
            let mut next = steps;
            for i in (0..=steps).rev() {
                let payment = coupon_map.get(&i).copied().unwrap_or(0.0)
                    + principal_map.get(&i).copied().unwrap_or(0.0);
                let recovery = recovery_by_step.get(i).copied().unwrap_or(0.0);
                let hold = if i == steps {
                    0.0
                } else {
                    let log_df = nodes[i].log_factor_to(nodes[next], |a, b| {
                        Ok(rf_curve.df_between_dates(a, b)?.ln())
                    })?;
                    let hazard = nodes[i].log_factor_to(nodes[next], |a, b| {
                        interval_hazard(hazard.as_deref(), a, b)
                    })?;
                    straight_debt[next].1 * (log_df - hazard).exp() + recovery
                };
                straight_debt[i] = (hold, hold + payment);
                if payment != 0.0 || recovery != 0.0 {
                    next = i;
                }
            }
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
            straight_debt,
            call_map,
            put_map,
            conversion_window: Self::conversion_window(
                &bond.conversion.policy,
                conversion_price,
                base_date,
                bond.maturity,
                to_step,
            )?,
            issue_step: to_step(issue)?,
            conversion_policy: bond.conversion.policy.clone(),
            soft_call: bond
                .soft_call_trigger
                .as_ref()
                .map(|trigger| SoftCallProbability::new(trigger, conversion_price, volatility))
                .transpose()?,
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
        if step < self.issue_step {
            return false;
        }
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
    /// Date-based policies use exact ACT/365F event nodes. `PriceTrigger` uses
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
                // ended. Intersect with the live interval before mapping.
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
