//! Pricing, lifecycle dispatch, and Greeks for [`FutureOptionTerms`].

use super::types::{
    FutureOptionExercise, FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement,
    FutureOptionTerms,
};
use crate::instruments::pricing_overrides::ModelConfig;
use crate::instruments::{OptionGreekKind, OptionGreeks, OptionGreeksRequest};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::capture::{TreeNode, TreeRecorder, update_tree};
use finstack_quant_models::closed_form::{
    bachelier_greeks, bachelier_price, black76_greeks, black76_price,
};
use finstack_quant_models::types::{ExerciseStyle, OptionType};

/// Default visited-node work cap across base and doubled delivery lattices.
const DEFAULT_TREE_NODE_BUDGET: usize = 10_000_000;

/// Configuration for the dated term-structured American futures-delivery lattice.
///
/// The lattice steps on an ACT/365F civil-day grid with `subdivisions_per_day`
/// intermediate steps per civil day. Exercise is permitted only on the exact
/// authored `eligible_exercise_dates` bound to civil-day boundaries. Continuation
/// values discount along adjacent curve-clock discount factor ratios.
#[derive(Clone, Debug, PartialEq)]
pub struct DatedDeliveryLattice {
    /// Positive number of subdivisions per civil day (`m >= 1`).
    pub subdivisions_per_day: usize,
    /// Eligible civil exercise dates (inclusive of expiry when exercised there).
    /// When `None`, every civil day boundary from `as_of` through `expiry` is eligible.
    pub eligible_exercise_dates: Option<Vec<Date>>,
    /// Maximum aggregate visited node evaluations across base (`m`) and doubled (`2m`) grids.
    pub node_budget: usize,
    /// Positive per-unit premium stability tolerance between base (`m`) and doubled (`2m`) grids.
    pub stability_tolerance: f64,
}

enum OptionLifecycleState {
    Terminal,
    PostExercise(FutureOptionExercise),
    Live,
}

impl FutureOptionTerms {
    /// Resolve the flat option volatility for a live (unexercised) option.
    fn live_volatility(implied_volatility: Option<f64>) -> finstack_quant_core::Result<f64> {
        let volatility = implied_volatility.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "a live futures option requires instrument_pricing_overrides.market_quotes.implied_volatility"
                    .to_string(),
            )
        })?;
        finstack_quant_core::validation::validate_f64_non_negative(
            volatility,
            "instrument_pricing_overrides.market_quotes.implied_volatility",
        )?;
        Ok(volatility)
    }

    pub(crate) fn intrinsic(&self, futures_price: f64) -> f64 {
        match self.option_type {
            OptionType::Call => (futures_price - self.strike).max(0.0),
            OptionType::Put => (self.strike - futures_price).max(0.0),
        }
    }

    pub(crate) fn is_in_the_money(&self, futures_price: f64) -> bool {
        match self.option_type {
            OptionType::Call => futures_price > self.strike,
            OptionType::Put => futures_price < self.strike,
        }
    }

    pub(crate) fn exercise_direction(&self) -> f64 {
        let option_direction = match self.option_type {
            OptionType::Call => 1.0,
            OptionType::Put => -1.0,
        };
        self.position.sign() * option_direction
    }

    fn time_to_expiry(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        if as_of >= self.expiry {
            return Ok(0.0);
        }
        self.day_count
            .year_fraction(as_of, self.expiry, DayCountContext::default())
    }

    fn discount_factor(
        &self,
        market: &MarketContext,
        as_of: Date,
        date: Date,
    ) -> finstack_quant_core::Result<f64> {
        let df = market
            .get_discount(&self.discount_curve_id)?
            .df_between_dates(as_of, date)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms discount factor from {as_of} to {date} must be finite and positive, got {df}"
            )));
        }
        Ok(df)
    }

    pub(crate) fn pricing_discount_factor(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        if self.premium_style == FutureOptionPremiumStyle::FuturesStyle {
            return Ok(1.0);
        }
        let payment_date = match self.settlement {
            FutureOptionSettlement::Cash { payment_date } => payment_date,
            FutureOptionSettlement::Future { .. } => self.expiry,
        };
        self.discount_factor(market, as_of, payment_date)
    }

    fn european_unit_price(
        &self,
        futures_price: f64,
        volatility: f64,
        t: f64,
        df: f64,
    ) -> finstack_quant_core::Result<f64> {
        if t <= 0.0 || volatility <= 0.0 {
            return Ok(df * self.intrinsic(futures_price));
        }
        let undiscounted = match self.model {
            FutureOptionModel::Black76 => {
                black76_price(futures_price, self.strike, volatility, t, self.option_type)?
            }
            FutureOptionModel::Normal => {
                bachelier_price(futures_price, self.strike, volatility, t, self.option_type)?
            }
        };
        Ok(df * undiscounted)
    }

    fn delivery_node_dfs(
        &self,
        market: &MarketContext,
        as_of: Date,
        total_steps: usize,
        span_days: usize,
        subdivisions_per_day: Option<usize>,
    ) -> finstack_quant_core::Result<Vec<f64>> {
        if self.premium_style == FutureOptionPremiumStyle::FuturesStyle {
            return Ok(vec![1.0; total_steps + 1]);
        }
        let curve = market.get_discount(&self.discount_curve_id)?;
        let df_as_of = curve.df_on_date(as_of)?;
        if !df_as_of.is_finite() || df_as_of <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms discount factor on {as_of} must be finite and positive, got {df_as_of}"
            )));
        }
        let day_count = curve.day_count();
        let ctx = curve.day_count_context();
        let base = curve.base_date();
        let mut dfs = Vec::with_capacity(total_steps + 1);
        for step in 0..=total_steps {
            let t = if let Some(m) = subdivisions_per_day {
                let day_idx = step / m;
                let rem = step % m;
                let d0 = as_of + time::Duration::days(day_idx as i64);
                let t0 = day_count.signed_year_fraction(base, d0, ctx)?;
                if rem == 0 {
                    t0
                } else {
                    let d1 = d0 + time::Duration::days(1);
                    let t1 = day_count.signed_year_fraction(base, d1, ctx)?;
                    t0 + (rem as f64 / m as f64) * (t1 - t0)
                }
            } else {
                let t_start = day_count.signed_year_fraction(base, as_of, ctx)?;
                let t_end = day_count.signed_year_fraction(base, self.expiry, ctx)?;
                let _ = span_days;
                t_start + (step as f64 / total_steps as f64) * (t_end - t_start)
            };
            let df_node = curve.df(t)? / df_as_of;
            if !df_node.is_finite() || df_node <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FutureOptionTerms relative discount factor at step {step} must be finite and positive, got {df_node}"
                )));
            }
            dfs.push(df_node);
        }
        Ok(dfs)
    }

    fn step_discount_ratios(dfs: &[f64]) -> finstack_quant_core::Result<Vec<f64>> {
        let mut ratios = Vec::with_capacity(dfs.len().saturating_sub(1));
        for pair in dfs.windows(2) {
            let ratio = pair[1] / pair[0];
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FutureOptionTerms step discount ratio must be finite and positive, got {ratio}"
                )));
            }
            ratios.push(ratio);
        }
        Ok(ratios)
    }

    fn checked_delivery_tree_work(
        steps: usize,
        budget: usize,
        deterministic: bool,
    ) -> finstack_quant_core::Result<u128> {
        let n = steps as u128;
        let nodes = if deterministic {
            n + 1
        } else {
            (n + 1) * (n + 2) / 2
        };
        if nodes > budget as u128 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms delivery lattice requires {nodes} node evaluations for {steps} steps, exceeding {budget} node evaluations"
            )));
        }
        Ok(nodes)
    }

    fn price_delivery_tree_pass(
        &self,
        futures_price: f64,
        volatility: f64,
        t: f64,
        dfs: &[f64],
        eligible: &[bool],
        capture_model: &str,
    ) -> finstack_quant_core::Result<f64> {
        let steps = dfs.len() - 1;
        if steps == 0 {
            return Ok(self.intrinsic(futures_price));
        }
        if eligible.len() != steps + 1 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms exercise mask must match lattice step count".to_string(),
            ));
        }
        if volatility == 0.0 {
            // Deterministic constant futures path: maximize discounted intrinsic
            // over every eligible exercise node, including interior dates.
            let intrinsic = self.intrinsic(futures_price);
            let mut best: Option<f64> = None;
            for (step, (&df, &can_exercise)) in dfs.iter().zip(eligible.iter()).enumerate() {
                if can_exercise || step == steps {
                    let pv = df * intrinsic;
                    if !pv.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(
                            "FutureOptionTerms zero-vol exercise value must be finite".to_string(),
                        ));
                    }
                    best = Some(best.map_or(pv, |cur| cur.max(pv)));
                }
            }
            return best.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FutureOptionTerms zero-vol delivery lattice has no eligible exercise nodes"
                        .to_string(),
                )
            });
        }
        let step_dfs = Self::step_discount_ratios(dfs)?;
        let h = t / steps as f64;
        if !h.is_finite() || h <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice step size must be finite and positive"
                    .to_string(),
            ));
        }
        let (p_up, p_down, up_factor, down_factor, move_size) = match self.model {
            FutureOptionModel::Black76 => {
                let exponent = volatility * h.sqrt();
                let u = exponent.exp();
                let d = 1.0 / u;
                let p_u = 1.0 / (1.0 + u);
                let p_d = 1.0 - p_u;
                if !u.is_finite()
                    || u <= 0.0
                    || !d.is_finite()
                    || d <= 0.0
                    || !p_u.is_finite()
                    || !(0.0..=1.0).contains(&p_u)
                    || !p_d.is_finite()
                    || !(0.0..=1.0).contains(&p_d)
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms checked CRR parameters are outside the valid finite domain"
                            .to_string(),
                    ));
                }
                (p_u, p_d, u, d, 0.0)
            }
            FutureOptionModel::Normal => {
                let ms = volatility * h.sqrt();
                if !ms.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms additive lattice move size must be finite".to_string(),
                    ));
                }
                (0.5, 0.5, 1.0, 1.0, ms)
            }
        };
        let price_at = |step: usize, up_moves: usize| -> finstack_quant_core::Result<f64> {
            let p = match self.model {
                FutureOptionModel::Black76 => {
                    let net = up_moves as i32 - (step - up_moves) as i32;
                    let factor = if net >= 0 {
                        up_factor.powi(net)
                    } else {
                        down_factor.powi(-net)
                    };
                    futures_price * factor
                }
                FutureOptionModel::Normal => {
                    futures_price + (2.0 * up_moves as f64 - step as f64) * move_size
                }
            };
            if !p.is_finite() || (self.model == FutureOptionModel::Black76 && p <= 0.0) {
                return Err(finstack_quant_core::Error::Validation(
                    "FutureOptionTerms lattice node futures price is outside the valid domain"
                        .to_string(),
                ));
            }
            Ok(p)
        };

        let mut capture = TreeRecorder::new(capture_model, steps, |step| step + 1);
        let mut values = Vec::with_capacity(steps + 1);
        for up_moves in 0..=steps {
            let node_price = price_at(steps, up_moves)?;
            values.push(self.intrinsic(node_price));
        }
        if let Some(rec) = capture.as_mut().filter(|r| r.includes(steps)) {
            for (index, &value) in values.iter().enumerate() {
                let node_price = price_at(steps, index)?;
                rec.node(TreeNode {
                    step: steps,
                    index,
                    time: t,
                    spot: Some(node_price),
                    exercise_value: Some(value),
                    value: Some(value),
                    decision: Some("maturity".into()),
                    ..TreeNode::default()
                });
            }
        }
        for step in (0..steps).rev() {
            let discount = step_dfs[step];
            let can_exercise = eligible[step];
            let mut visible = capture.as_mut().filter(|r| r.includes(step));
            for up_moves in 0..=step {
                let continuation =
                    discount * (p_down * values[up_moves] + p_up * values[up_moves + 1]);
                let node_price = price_at(step, up_moves)?;
                let exercise = if can_exercise {
                    self.intrinsic(node_price)
                } else {
                    f64::NEG_INFINITY
                };
                let value = if can_exercise {
                    continuation.max(exercise)
                } else {
                    continuation
                };
                if !value.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms lattice value became non-finite".to_string(),
                    ));
                }
                values[up_moves] = value;
                if let Some(rec) = &mut visible {
                    rec.node(TreeNode {
                        step,
                        index: up_moves,
                        time: h * step as f64,
                        spot: Some(node_price),
                        discount_factor: Some(discount),
                        continuation: Some(continuation),
                        exercise_value: can_exercise.then_some(exercise),
                        value: Some(value),
                        decision: Some(
                            if can_exercise && exercise > continuation {
                                "exercise"
                            } else {
                                "hold"
                            }
                            .into(),
                        ),
                        ..TreeNode::default()
                    });
                    rec.edge(step, up_moves, up_moves, p_down);
                    rec.edge(step, up_moves, up_moves + 1, p_up);
                }
            }
        }
        if let Some(mut rec) = capture {
            rec.set_root(values[0]);
            rec.publish();
        }
        Ok(values[0])
    }

    fn build_exercise_mask(
        as_of: Date,
        expiry: Date,
        subdivisions_per_day: usize,
        eligible_dates: Option<&[Date]>,
    ) -> finstack_quant_core::Result<Vec<bool>> {
        let span_days = (expiry - as_of).whole_days();
        if span_days <= 0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice requires expiry > as_of".to_string(),
            ));
        }
        let span_usize = usize::try_from(span_days).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice day span overflows usize".to_string(),
            )
        })?;
        let total_steps = span_usize
            .checked_mul(subdivisions_per_day)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FutureOptionTerms delivery lattice step count overflows usize".to_string(),
                )
            })?;
        let mut mask = vec![false; total_steps + 1];
        match eligible_dates {
            None => {
                for day in 0..=span_usize {
                    mask[day * subdivisions_per_day] = true;
                }
            }
            Some(dates) => {
                if dates.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms eligible_exercise_dates must be non-empty".to_string(),
                    ));
                }
                if !dates.windows(2).all(|w| w[0] < w[1]) {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms eligible_exercise_dates must be strictly increasing"
                            .to_string(),
                    ));
                }
                for &d in dates {
                    if d < as_of || d > expiry {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "FutureOptionTerms eligible exercise date {d} is outside [{as_of}, {expiry}]"
                        )));
                    }
                    let offset = (d - as_of).whole_days() as usize;
                    mask[offset * subdivisions_per_day] = true;
                }
                if !mask[total_steps] {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms eligible_exercise_dates must include expiry".to_string(),
                    ));
                }
            }
        }
        Ok(mask)
    }

    /// Price a live American futures-delivery option on the accepted dated
    /// term-structured lattice with base (`m`) versus doubled (`2m`) stability
    /// verification.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context holding the settlement discount curve.
    /// * `as_of` - Valuation date (`< expiry`).
    /// * `futures_price` - Futures mark in contract price points.
    /// * `volatility` - Native scalar volatility (decimal Black-76 or price-point Normal).
    /// * `lattice` - Explicit subdivisions per civil day, eligible exercise closes,
    ///   aggregate node work budget, and positive per-unit premium stability tolerance.
    ///
    /// # Returns
    ///
    /// The finer (`2m`) qualified unit option quote.
    ///
    /// # Errors
    ///
    /// Rejects invalid terms/inputs, work exceeding `node_budget`, non-positive
    /// discount factors, or a base-vs-doubled difference exceeding `stability_tolerance`.
    pub fn price_american_delivery_lattice(
        &self,
        market: &MarketContext,
        as_of: Date,
        futures_price: f64,
        volatility: f64,
        lattice: &DatedDeliveryLattice,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of >= self.expiry {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice requires live option (as_of < expiry)"
                    .to_string(),
            ));
        }
        if !volatility.is_finite() || volatility < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms volatility must be finite and non-negative".to_string(),
            ));
        }
        if lattice.subdivisions_per_day == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms subdivisions_per_day must be at least 1".to_string(),
            ));
        }
        if !lattice.stability_tolerance.is_finite() || lattice.stability_tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms stability_tolerance must be finite and positive".to_string(),
            ));
        }
        if lattice.node_budget == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "FutureOptionTerms node_budget must be positive".to_string(),
            ));
        }
        let span_days = usize::try_from((self.expiry - as_of).whole_days()).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice day span overflows usize".to_string(),
            )
        })?;
        let m_base = lattice.subdivisions_per_day;
        let m_fine = m_base.checked_mul(2).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms doubled subdivisions_per_day overflows usize".to_string(),
            )
        })?;
        let base_steps = span_days.checked_mul(m_base).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms base lattice step count overflows usize".to_string(),
            )
        })?;
        let fine_steps = span_days.checked_mul(m_fine).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms fine lattice step count overflows usize".to_string(),
            )
        })?;
        let deterministic = volatility == 0.0;
        let base_work =
            Self::checked_delivery_tree_work(base_steps, lattice.node_budget, deterministic)?;
        let fine_work =
            Self::checked_delivery_tree_work(fine_steps, lattice.node_budget, deterministic)?;
        let total_work = base_work.checked_add(fine_work).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms aggregate lattice work overflows u128".to_string(),
            )
        })?;
        if total_work > lattice.node_budget as u128 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms aggregate lattice work ({total_work}) exceeds budget {}",
                lattice.node_budget
            )));
        }

        let t = span_days as f64 / 365.0;
        let capture_name = match self.model {
            FutureOptionModel::Black76 => "crr_zero_carry",
            FutureOptionModel::Normal => "normal_futures",
        };
        let base_mask = Self::build_exercise_mask(
            as_of,
            self.expiry,
            m_base,
            lattice.eligible_exercise_dates.as_deref(),
        )?;
        let fine_mask = Self::build_exercise_mask(
            as_of,
            self.expiry,
            m_fine,
            lattice.eligible_exercise_dates.as_deref(),
        )?;
        let base_dfs =
            self.delivery_node_dfs(market, as_of, base_steps, span_days, Some(m_base))?;
        let fine_dfs =
            self.delivery_node_dfs(market, as_of, fine_steps, span_days, Some(m_fine))?;

        let base_val = finstack_quant_models::capture::without_capture(|| {
            self.price_delivery_tree_pass(
                futures_price,
                volatility,
                t,
                &base_dfs,
                &base_mask,
                capture_name,
            )
        })?;
        let fine_val = self.price_delivery_tree_pass(
            futures_price,
            volatility,
            t,
            &fine_dfs,
            &fine_mask,
            capture_name,
        )?;
        let diff = (fine_val - base_val).abs();
        if !diff.is_finite() || diff > lattice.stability_tolerance {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms delivery lattice failed stability check: |fine({m_fine}) - base({m_base})| = {diff} > tolerance {}",
                lattice.stability_tolerance
            )));
        }
        Ok(fine_val)
    }

    pub(crate) fn live_unit_price(
        &self,
        market: &MarketContext,
        as_of: Date,
        futures_price: f64,
        volatility: f64,
        model_config: &ModelConfig,
    ) -> finstack_quant_core::Result<f64> {
        let t = self.time_to_expiry(as_of)?;
        let df = self.pricing_discount_factor(market, as_of)?;
        if self.exercise_style == ExerciseStyle::European
            || matches!(self.settlement, FutureOptionSettlement::Cash { .. })
        {
            // Every exercise time has the same contractual cash payment date.
            // Convexity and the martingale futures price make waiting optimal.
            return self.european_unit_price(futures_price, volatility, t, df);
        }
        if t <= 0.0 {
            return Ok(self.intrinsic(futures_price));
        }
        let budget = model_config
            .tree_node_budget
            .unwrap_or(DEFAULT_TREE_NODE_BUDGET);
        let span_days = usize::try_from((self.expiry - as_of).whole_days()).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms delivery lattice day span overflows usize".to_string(),
            )
        })?;
        let (steps, subdivisions, act365_t) = match model_config.tree_steps {
            Some(explicit_steps) => {
                if explicit_steps == 0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "FutureOptionTerms lattice requires at least one step".to_string(),
                    ));
                }
                (explicit_steps, None, t)
            }
            None => (span_days, Some(1), span_days as f64 / 365.0),
        };
        Self::checked_delivery_tree_work(steps, budget, volatility == 0.0)?;
        let dfs = self.delivery_node_dfs(market, as_of, steps, span_days, subdivisions)?;
        let eligible = vec![true; steps + 1];
        let capture_name = match self.model {
            FutureOptionModel::Black76 => "crr_zero_carry",
            FutureOptionModel::Normal => "normal_futures",
        };
        let quote = self.price_delivery_tree_pass(
            futures_price,
            volatility,
            act365_t,
            &dfs,
            &eligible,
            capture_name,
        )?;
        update_tree(|tree| {
            tree.quantity = Some(self.position_scale());
            tree.currency = Some(self.currency.to_string());
            tree.basis = Some("futures_option_unit_quote".into());
            if self.premium_style == FutureOptionPremiumStyle::FuturesStyle {
                tree.reference_price = self.option_reference_price;
            }
        });
        Ok(quote)
    }

    pub(crate) fn position_scale(&self) -> f64 {
        self.position.sign() * self.contracts * self.multiplier
    }

    pub(crate) fn position_value_from_unit_quote(
        &self,
        unit_quote: f64,
    ) -> finstack_quant_core::Result<f64> {
        if !unit_quote.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms option or delivered-future quote must be finite, got {unit_quote}"
            )));
        }
        let reference = match self.premium_style {
            FutureOptionPremiumStyle::PremiumPaid => 0.0,
            FutureOptionPremiumStyle::FuturesStyle => {
                self.option_reference_price.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "FutureOptionTerms futures-style margining requires option_reference_price"
                            .to_string(),
                    )
                })?
            }
        };
        Ok(self.position_scale() * (unit_quote - reference))
    }

    /// Terms with the expiry observation a theta roll reaches, if any.
    ///
    /// Returns `Some` when expiry lies in `(as_of, rolled_date]`: the copy
    /// expires at the quoted `futures_price`, which theta holds fixed. An
    /// exercise recorded after `as_of` is unknown to the opening valuation and
    /// is replaced; one dated on or before it is kept.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    pub fn expired_over_roll(
        &self,
        as_of: Date,
        rolled_date: Date,
    ) -> finstack_quant_core::Result<Option<Self>> {
        if self.exercise.is_some_and(|exercise| exercise.date <= as_of)
            || self.expiry <= as_of
            || self.expiry > rolled_date
        {
            return Ok(None);
        }
        let mut observed = self.clone();
        observed.exercise = Some(FutureOptionExercise::new(self.expiry, self.futures_price)?);
        Ok(Some(observed))
    }

    /// Whether the terms record the price that fixes the last payment: the
    /// exercise, and the delivered future's settlement price when an exercised
    /// option delivers one.
    pub fn has_settlement_record(&self) -> bool {
        self.exercise
            .is_some_and(|exercise| match &self.settlement {
                FutureOptionSettlement::Cash { .. } => true,
                FutureOptionSettlement::Future {
                    underlying_settlement_price,
                    ..
                } => {
                    underlying_settlement_price.is_some()
                        || !self.is_in_the_money(exercise.futures_price)
                }
            })
    }

    fn finite_difference_bump(&self, relative: f64, minimum: f64) -> f64 {
        let requested = (self.futures_price.abs() * relative).max(minimum);
        if self.model == FutureOptionModel::Black76 {
            requested.min(self.futures_price * 0.5)
        } else {
            requested
        }
    }

    fn lifecycle_state(
        &self,
        instrument_id: Option<&InstrumentId>,
        as_of: Date,
    ) -> finstack_quant_core::Result<OptionLifecycleState> {
        if as_of > self.settlement.terminal_date() {
            return Ok(OptionLifecycleState::Terminal);
        }
        if let Some(exercise) = self.exercise
            && as_of >= exercise.date
        {
            return Ok(OptionLifecycleState::PostExercise(exercise));
        }
        if as_of >= self.expiry {
            let label = instrument_id.map_or("futures option", |id| id.as_str());
            return Err(finstack_quant_core::Error::Validation(format!(
                "FutureOptionTerms '{}' requires an exercise/expiry observation from expiry {} onward",
                label, self.expiry
            )));
        }
        Ok(OptionLifecycleState::Live)
    }

    fn post_exercise_value(
        &self,
        instrument_id: &InstrumentId,
        market: &MarketContext,
        as_of: Date,
        exercise: FutureOptionExercise,
    ) -> finstack_quant_core::Result<f64> {
        let exercised = self.is_in_the_money(exercise.futures_price);
        match self.settlement {
            FutureOptionSettlement::Cash { payment_date } => {
                if as_of > payment_date {
                    return Ok(0.0);
                }
                let df = if self.premium_style == FutureOptionPremiumStyle::PremiumPaid {
                    self.discount_factor(market, as_of, payment_date)?
                } else {
                    1.0
                };
                self.position_value_from_unit_quote(self.intrinsic(exercise.futures_price) * df)
            }
            FutureOptionSettlement::Future {
                underlying_last_trading_date,
                underlying_settlement_date,
                underlying_settlement_price,
            } => {
                if as_of > underlying_settlement_date {
                    return Ok(0.0);
                }
                let mark = if as_of > underlying_last_trading_date {
                    underlying_settlement_price.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "FutureOptionTerms '{}' requires underlying_settlement_price after underlying last trading date {}",
                            instrument_id, underlying_last_trading_date
                        ))
                    })?
                } else {
                    self.futures_price
                };
                let delivered_future_quote = if exercised {
                    let option_direction = match self.option_type {
                        OptionType::Call => 1.0,
                        OptionType::Put => -1.0,
                    };
                    option_direction * (mark - self.strike)
                } else {
                    0.0
                };
                if !delivered_future_quote.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FutureOptionTerms delivered-future quote must be finite, got {delivered_future_quote}"
                    )));
                }
                // Clear the option reference from the delivered-future position mark:
                // a futures-style option's prior option reference belongs to the option
                // variation margin ledger, never to the delivered future.
                Ok(self.position_scale() * delivered_future_quote)
            }
        }
    }

    /// Return the contract's signed fair value in settlement currency.
    ///
    /// From expiry onward, `exercise` is required to distinguish an expired
    /// out-of-the-money option from an exercised or assigned position.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Concrete asset-class instrument identifier used in lifecycle errors.
    /// * `model_config` - American delivery lattice settings. The default step target is 401.
    ///   Black-76 uses the first odd count at or above the target and enforces
    ///   `tree_node_budget` (default 10,000,000 visited nodes). Fixed-date cash settlement is analytic.
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`: decimal
    ///   lognormal for Black-76, futures-price points per square-root year for
    ///   the normal model. Required while the option is live; ignored once it
    ///   is exercised.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date controlling live versus exercised lifecycle state.
    pub fn npv_raw(
        &self,
        instrument_id: &InstrumentId,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self.lifecycle_state(Some(instrument_id), as_of)? {
            OptionLifecycleState::Terminal => Ok(0.0),
            OptionLifecycleState::PostExercise(exercise) => {
                self.post_exercise_value(instrument_id, market, as_of, exercise)
            }
            OptionLifecycleState::Live => {
                let volatility = Self::live_volatility(implied_volatility)?;
                let unit_quote = self.live_unit_price(
                    market,
                    as_of,
                    self.futures_price,
                    volatility,
                    model_config,
                )?;
                self.position_value_from_unit_quote(unit_quote)
            }
        }
    }

    /// Evaluate a live unit quote on the same lattice resolution as PV
    /// without replacing or duplicating an outer capture tree.
    fn risk_unit_price(
        &self,
        market: &MarketContext,
        as_of: Date,
        futures_price: f64,
        volatility: f64,
        model_config: &ModelConfig,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_models::capture::without_capture(|| {
            self.live_unit_price(market, as_of, futures_price, volatility, model_config)
        })
    }

    fn is_european_equivalent(&self) -> bool {
        self.exercise_style == ExerciseStyle::European
            || matches!(self.settlement, FutureOptionSettlement::Cash { .. })
    }

    fn analytic_european_greeks(
        &self,
        market: &MarketContext,
        as_of: Date,
        volatility: f64,
    ) -> finstack_quant_core::Result<(f64, f64, f64)> {
        let t = self.time_to_expiry(as_of)?;
        let df = self.pricing_discount_factor(market, as_of)?;
        let bundle = match self.model {
            FutureOptionModel::Black76 => black76_greeks(
                self.futures_price,
                self.strike,
                volatility,
                t,
                self.option_type,
            )?,
            FutureOptionModel::Normal => bachelier_greeks(
                self.futures_price,
                self.strike,
                volatility,
                t,
                self.option_type,
            )?,
        }
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FutureOptionTerms analytic Greeks are unavailable at zero time or zero volatility"
                    .to_string(),
            )
        })?;
        let scale = self.position_scale() * df;
        let delta = finstack_quant_core::validation::require_finite_f64(
            scale * bundle.get_delta(),
            "FutureOptionTerms delta",
        )?;
        let gamma = finstack_quant_core::validation::require_finite_f64(
            scale * bundle.get_gamma(),
            "FutureOptionTerms gamma",
        )?;
        let vega = finstack_quant_core::validation::require_finite_f64(
            scale * bundle.get_vega() * 0.01,
            "FutureOptionTerms vega",
        )?;
        Ok((delta, gamma, vega))
    }

    fn cash_delta_with_bump(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
        relative_spot_bump: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self.lifecycle_state(None, as_of)? {
            OptionLifecycleState::Terminal => Ok(0.0),
            OptionLifecycleState::PostExercise(exercise) => match self.settlement {
                FutureOptionSettlement::Future {
                    underlying_last_trading_date,
                    underlying_settlement_date,
                    underlying_settlement_price,
                } if as_of <= underlying_settlement_date => {
                    if as_of > underlying_last_trading_date {
                        underlying_settlement_price.ok_or_else(|| {
                            finstack_quant_core::Error::Validation(format!(
                                "FutureOptionTerms requires underlying_settlement_price after underlying last trading date {underlying_last_trading_date}"
                            ))
                        })?;
                        Ok(0.0)
                    } else if self.is_in_the_money(exercise.futures_price) {
                        finstack_quant_core::validation::require_finite_f64(
                            self.exercise_direction() * self.contracts * self.multiplier,
                            "FutureOptionTerms delta",
                        )
                    } else {
                        Ok(0.0)
                    }
                }
                _ => Ok(0.0),
            },
            OptionLifecycleState::Live => {
                finstack_quant_core::validation::validate_f64_positive(
                    relative_spot_bump,
                    "FutureOptionTerms spot bump",
                )?;
                let rel_bump = relative_spot_bump;
                let volatility = Self::live_volatility(implied_volatility)?;
                let bump = self.finite_difference_bump(rel_bump, rel_bump.min(1e-4));
                let up = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price + bump,
                    volatility,
                    model_config,
                )?;
                let down = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price - bump,
                    volatility,
                    model_config,
                )?;
                finstack_quant_core::validation::require_finite_f64(
                    self.position_scale() * (up - down) / (2.0 * bump),
                    "FutureOptionTerms delta",
                )
            }
        }
    }

    /// Cash delta for a one-point move in the underlying futures price.
    ///
    /// After delivery, live futures-price delta remains until last trading.
    /// Once official settlement fixes the mark, that live-price delta is zero;
    /// a missing required official settlement price returns a validation error.
    ///
    /// # Arguments
    ///
    /// * `model_config` - American delivery lattice settings. Each Greek reprice defaults to
    ///   201 steps and uses the instrument's Black-76 node-evaluation budget (default 10,000,000).
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`, in the
    ///   model's units; required while the option is live.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date for the base position and its remaining exercise horizon.
    pub fn cash_delta(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if matches!(
            self.lifecycle_state(None, as_of)?,
            OptionLifecycleState::Live
        ) && self.is_european_equivalent()
        {
            let volatility = Self::live_volatility(implied_volatility)?;
            return Ok(self.analytic_european_greeks(market, as_of, volatility)?.0);
        }
        self.cash_delta_with_bump(model_config, implied_volatility, market, as_of, 1e-4)
    }

    fn cash_gamma_with_bump(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
        relative_spot_bump: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self.lifecycle_state(None, as_of)? {
            OptionLifecycleState::Terminal | OptionLifecycleState::PostExercise(_) => Ok(0.0),
            OptionLifecycleState::Live => {
                finstack_quant_core::validation::validate_f64_positive(
                    relative_spot_bump,
                    "FutureOptionTerms spot bump",
                )?;
                let rel_bump = relative_spot_bump;
                let volatility = Self::live_volatility(implied_volatility)?;
                let bump = self.finite_difference_bump(rel_bump, rel_bump.min(1e-3));
                let base = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price,
                    volatility,
                    model_config,
                )?;
                let up = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price + bump,
                    volatility,
                    model_config,
                )?;
                let down = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price - bump,
                    volatility,
                    model_config,
                )?;
                finstack_quant_core::validation::require_finite_f64(
                    self.position_scale() * (up - 2.0 * base + down) / (bump * bump),
                    "FutureOptionTerms gamma",
                )
            }
        }
    }

    /// Cash gamma for a one-point squared move in the underlying futures price.
    ///
    /// # Arguments
    ///
    /// * `model_config` - American delivery lattice settings. Each Greek reprice defaults to
    ///   201 steps and uses the instrument's Black-76 node-evaluation budget (default 10,000,000).
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`, in the
    ///   model's units; required while the option is live.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date for the base position and its remaining exercise horizon.
    pub fn cash_gamma(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if matches!(
            self.lifecycle_state(None, as_of)?,
            OptionLifecycleState::Live
        ) && self.is_european_equivalent()
        {
            let volatility = Self::live_volatility(implied_volatility)?;
            return Ok(self.analytic_european_greeks(market, as_of, volatility)?.1);
        }
        self.cash_gamma_with_bump(model_config, implied_volatility, market, as_of, 1e-3)
    }

    fn cash_vega_with_bump(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
        vol_bump: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self.lifecycle_state(None, as_of)? {
            OptionLifecycleState::Terminal | OptionLifecycleState::PostExercise(_) => Ok(0.0),
            OptionLifecycleState::Live => {
                finstack_quant_core::validation::validate_f64_positive(
                    vol_bump,
                    "FutureOptionTerms volatility bump",
                )?;
                let bump = vol_bump;
                let volatility = Self::live_volatility(implied_volatility)?;
                let vega = if volatility >= bump {
                    let up = self.risk_unit_price(
                        market,
                        as_of,
                        self.futures_price,
                        volatility + bump,
                        model_config,
                    )?;
                    let down = self.risk_unit_price(
                        market,
                        as_of,
                        self.futures_price,
                        volatility - bump,
                        model_config,
                    )?;
                    self.position_scale() * (up - down) * (0.01 / (2.0 * bump))
                } else {
                    let base = self.risk_unit_price(
                        market,
                        as_of,
                        self.futures_price,
                        volatility,
                        model_config,
                    )?;
                    let up = self.risk_unit_price(
                        market,
                        as_of,
                        self.futures_price,
                        volatility + bump,
                        model_config,
                    )?;
                    self.position_scale() * (up - base) * (0.01 / bump)
                };
                finstack_quant_core::validation::require_finite_f64(vega, "FutureOptionTerms vega")
            }
        }
    }

    /// Cash vega for a +0.01 absolute bump in the `implied_volatility` units.
    ///
    /// For Black-76 this is one lognormal vol point. For the normal model it is
    /// 0.01 futures-price points per square-root year (one basis point when a
    /// rate future is quoted as `100 - rate_percent`).
    ///
    /// # Arguments
    ///
    /// * `model_config` - American delivery lattice settings. Each Greek reprice defaults to
    ///   201 steps and uses the instrument's Black-76 node-evaluation budget (default 10,000,000).
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`, in the
    ///   model's units; required while the option is live.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date for the base position and its remaining exercise horizon.
    pub fn cash_vega(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if matches!(
            self.lifecycle_state(None, as_of)?,
            OptionLifecycleState::Live
        ) && self.is_european_equivalent()
        {
            let volatility = Self::live_volatility(implied_volatility)?;
            return Ok(self.analytic_european_greeks(market, as_of, volatility)?.2);
        }
        self.cash_vega_with_bump(model_config, implied_volatility, market, as_of, 0.01)
    }

    /// One-calendar-day theta with market quotes held fixed.
    ///
    /// # Arguments
    ///
    /// * `model_config` - American delivery lattice settings. Each Greek reprice defaults to
    ///   201 steps and uses the instrument's Black-76 node-evaluation budget (default 10,000,000).
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`, in the
    ///   model's units; required while the option is live.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date for the base position and its remaining exercise horizon.
    pub fn cash_theta(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self.lifecycle_state(None, as_of)? {
            OptionLifecycleState::Terminal | OptionLifecycleState::PostExercise(_) => Ok(0.0),
            OptionLifecycleState::Live => {
                let volatility = Self::live_volatility(implied_volatility)?;
                let next_date = as_of + time::Duration::days(1);
                if next_date >= self.expiry
                    || self
                        .exercise
                        .is_some_and(|exercise| exercise.date <= next_date)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FutureOptionTerms cash_theta requires both closes ({as_of} and {next_date}) to be live before expiry {}",
                        self.expiry
                    )));
                }
                let base = self.risk_unit_price(
                    market,
                    as_of,
                    self.futures_price,
                    volatility,
                    model_config,
                )?;
                let next = self.risk_unit_price(
                    market,
                    next_date,
                    self.futures_price,
                    volatility,
                    model_config,
                )?;
                finstack_quant_core::validation::require_finite_f64(
                    self.position_scale() * (next - base),
                    "FutureOptionTerms theta",
                )
            }
        }
    }

    /// Compute the requested option Greek honoring the bump configuration.
    ///
    /// # Arguments
    ///
    /// * `model_config` - American delivery lattice settings. Each Greek reprice defaults to
    ///   201 steps and uses the instrument's Black-76 node-evaluation budget (default 10,000,000).
    /// * `implied_volatility` - Flat option volatility from
    ///   `instrument_pricing_overrides.market_quotes.implied_volatility`, in the
    ///   model's units; required while the option is live.
    /// * `market` - Market context containing the settlement discount curve.
    /// * `as_of` - Valuation date for the base position and its remaining exercise horizon.
    /// * `request` - Metric request carrying the target [`OptionGreekKind`] and
    ///   finite-difference bump sizes.
    pub fn option_greeks(
        &self,
        model_config: &ModelConfig,
        implied_volatility: Option<f64>,
        market: &MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        let mut greeks = OptionGreeks::default();
        self.validate()?;
        let is_live_european = matches!(
            self.lifecycle_state(None, as_of)?,
            OptionLifecycleState::Live
        ) && self.is_european_equivalent();
        match request.greek {
            OptionGreekKind::Delta => {
                greeks.delta = Some(if is_live_european {
                    let volatility = Self::live_volatility(implied_volatility)?;
                    self.analytic_european_greeks(market, as_of, volatility)?.0
                } else {
                    self.cash_delta_with_bump(
                        model_config,
                        implied_volatility,
                        market,
                        as_of,
                        request.bumps.spot_bump_decimal,
                    )?
                });
            }
            OptionGreekKind::Gamma => {
                greeks.gamma = Some(if is_live_european {
                    let volatility = Self::live_volatility(implied_volatility)?;
                    self.analytic_european_greeks(market, as_of, volatility)?.1
                } else {
                    self.cash_gamma_with_bump(
                        model_config,
                        implied_volatility,
                        market,
                        as_of,
                        request.bumps.spot_bump_decimal,
                    )?
                });
            }
            OptionGreekKind::Vega => {
                greeks.vega = Some(if is_live_european {
                    let volatility = Self::live_volatility(implied_volatility)?;
                    self.analytic_european_greeks(market, as_of, volatility)?.2
                } else {
                    self.cash_vega_with_bump(
                        model_config,
                        implied_volatility,
                        market,
                        as_of,
                        request.bumps.vol_bump_decimal,
                    )?
                });
            }
            OptionGreekKind::Theta => {
                greeks.theta =
                    Some(self.cash_theta(model_config, implied_volatility, market, as_of)?);
            }
            _ => {}
        }
        Ok(greeks)
    }
}
