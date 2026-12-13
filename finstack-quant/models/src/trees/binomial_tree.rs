//! Binomial tree models for option pricing.
//!
//! Implements the Leisen-Reimer binomial tree for American, Bermudan and
//! European options with a built-in vanilla payoff and backward induction.

use crate::capture::{TreeNode, TreeRecorder};
use crate::closed_form::{bs_price, d1_d2};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::{Error, Result};

/// Early-exercise rights on a prepared uniform lattice.
pub enum LatticeExercise<'a> {
    /// All interior nodes; both sides of an interior dividend transfer are eligible.
    American,
    /// Only the specified nodes, strictly increasing; each right is exercised
    /// on the ex-dividend side of its node. An empty slice is European.
    Bermudan(&'a [usize]),
}

/// Exercise-right bitmask flag for post-dividend (ex-dividend) exercise.
const EX_RIGHT: u8 = 1;

/// Exercise-right bitmask flag for pre-dividend (cum-dividend) exercise.
const CUM_RIGHT: u8 = 2;

/// Retain log moves and the small PP2 weight even when their standalone
/// binary64 values cannot represent a branch's contribution.
#[derive(Clone, Copy)]
struct Branches {
    log_up: f64,
    log_down: f64,
    p_up: f64,
    p_down: f64,
    log_small: f64,
}

/// Parameters for direct bit-pinned vanilla binomial backward induction.
struct VanillaInductParams<'a> {
    steps: usize,
    time_to_maturity: f64,
    rate: f64,
    strike: f64,
    option_type: OptionType,
    escrowed_spot: f64,
    factors: Branches,
    rights: &'a [u8],
    ex_dividends: &'a [f64],
    cum_dividends: &'a [f64],
}

#[inline]
fn reserve_at(reserves: &[f64], step: usize) -> f64 {
    reserves.get(step).copied().unwrap_or(0.0)
}

// When both sides of a dividend transfer are eligible, a call prefers
// the higher reserve and a put the lower one.
fn exercise_reserve(side: OptionType, rights: u8, step: usize, ex: &[f64], cum: &[f64]) -> f64 {
    if side == OptionType::Call && rights & CUM_RIGHT != 0 {
        reserve_at(cum, step)
    } else {
        reserve_at(ex, step)
    }
}

/// Attach the two possible exercise phases to a node. The quoted underlying is
/// always ex-dividend. Only the American call can strictly prefer a cum right.
fn record_exercise(
    mut node: TreeNode,
    side: OptionType,
    strike: f64,
    rights: u8,
    reserves: (f64, f64),
    escrowed: f64,
    exercised: bool,
) -> TreeNode {
    let (ex, cum) = reserves;
    let spot = escrowed + ex;
    node.spot = Some(spot);
    if cum > ex {
        node.cum_spot = Some(escrowed + cum);
    }
    if node.continuation.is_none() {
        node.exercise_value = node.value;
        node.decision = Some("maturity".into());
        return node;
    }
    if rights & EX_RIGHT != 0 {
        node.exercise_value = Some(side.intrinsic(spot, strike));
    }
    if rights & CUM_RIGHT != 0 {
        node.cum_exercise_value = Some(side.intrinsic(escrowed + cum, strike));
    }
    node.decision = Some(
        if exercised {
            if rights & CUM_RIGHT != 0 && side == OptionType::Call {
                node.cum_exercise_value = node.value;
                "exercise_cum"
            } else {
                node.exercise_value = node.value;
                "exercise"
            }
        } else {
            "hold"
        }
        .into(),
    );
    node
}

impl VanillaInductParams<'_> {
    /// Copy the actual pre- and post-exercise rows before the buffers rotate.
    /// Compare values in the native representation, before a log-price
    /// conversion might collapse two distinct alternatives onto the same quote.
    /// Spots use the same arithmetic as the pricing kernel, even at levels
    /// where the contract has no exercise rights and computes no intrinsic.
    fn capture_row(
        &self,
        recorder: &mut TreeRecorder,
        step: usize,
        continuation: &[f64],
        values: &[f64],
        mut spot: impl FnMut(usize) -> f64,
        log_weights: Option<(f64, f64)>,
    ) {
        let amount = |x: f64| if log_weights.is_some() { x.exp() } else { x };
        let dt = self.time_to_maturity / self.steps as f64;
        let discount_factor = (step < self.steps).then(|| (-self.rate * dt).exp());
        let time = self.time_to_maturity * (step as f64 / self.steps as f64);
        let reserves = (
            reserve_at(self.ex_dividends, step),
            reserve_at(self.cum_dividends, step),
        );
        for (index, &value) in values.iter().enumerate() {
            let node = TreeNode {
                step,
                index,
                time,
                discount_factor,
                continuation: continuation.get(index).copied().map(amount),
                value: Some(amount(value)),
                ..TreeNode::default()
            };
            recorder.node(record_exercise(
                node,
                self.option_type,
                self.strike,
                self.rights[step],
                reserves,
                spot(index),
                continuation.get(index).is_some_and(|&hold| value > hold),
            ));
            if step < self.steps {
                recorder.edge_with_log(
                    step,
                    index,
                    index,
                    self.factors.p_down,
                    log_weights.map(|(_, down)| down),
                );
                recorder.edge_with_log(
                    step,
                    index,
                    index + 1,
                    self.factors.p_up,
                    log_weights.map(|(up, _)| up),
                );
            }
        }
    }
}

/// Leisen-Reimer binomial tree for option pricing.
#[derive(Debug, Clone)]
pub struct BinomialTree {
    /// Number of time steps
    pub steps: usize,
}

impl BinomialTree {
    /// Create a fixed-size Leisen-Reimer lattice. Invalid configurations fail on pricing.
    ///
    /// # Arguments
    ///
    /// * `steps` - Literal positive interval count; Leisen–Reimer requires an odd count.
    pub fn new(steps: usize) -> Self {
        Self { steps }
    }

    /// Leisen–Reimer factors for admitted inputs with positive volatility.
    fn calculate_parameters(
        &self,
        spot: f64,
        strike: f64,
        r: f64,
        sigma: f64,
        t: f64,
        q: f64,
    ) -> Result<Branches> {
        let dt = t / self.steps as f64;

        // QuantLib / Leisen-Reimer: p=PP(d2), p'=PP(d1),
        // u=exp((r-q)dt)*p'/p, d=exp((r-q)dt)*(1-p')/(1-p).
        let (d1, d2) = d1_d2(spot, strike, r, sigma, t, q)?;
        let n = self.steps as f64;
        let denominator = n + 1.0 / 3.0 + 0.1 / (n + 1.0);
        let coefficient = (n + 1.0 / 6.0) / denominator.powi(2);
        let beta1 = coefficient * d1 * d1;
        let beta2 = coefficient * d2 * d2;
        let root1 = (-(-beta1).exp_m1()).sqrt();
        let root2 = (-(-beta2).exp_m1()).sqrt();
        let large_change = root1.ln_1p() - root2.ln_1p();
        // d1²-d2² = 2*log(F/K): avoid subtracting huge squares
        // in near-deterministic deep-ITM/OTM inversion brackets.
        let ratio = spot / strike;
        let log_ratio = if ratio.is_normal() {
            ratio.ln()
        } else {
            spot.ln() - strike.ln()
        };
        let beta_change = 2.0 * coefficient * (log_ratio + (r - q) * t);
        let small_change = -beta_change - large_change;
        let (log_up_ratio, log_down_ratio) = if d2 >= 0.0 {
            (large_change, small_change)
        } else if d1 <= 0.0 {
            (small_change, large_change)
        } else {
            (
                root1.ln_1p() + beta2 + root2.ln_1p(),
                -beta1 - root1.ln_1p() - root2.ln_1p(),
            )
        };
        let small = (-beta2).exp() / (2.0 * (1.0 + root2));
        let (p_up, p_down) = if d2 >= 0.0 {
            (0.5 * (1.0 + root2), small)
        } else {
            (small, 1.0 - small)
        };
        let log_up = (r - q) * dt + log_up_ratio;
        let log_down = (r - q) * dt + log_down_ratio;
        let log_small = -beta2 - std::f64::consts::LN_2 - root2.ln_1p();
        if !log_up.is_finite()
            || !log_down.is_finite()
            || log_up <= log_down
            || !log_small.is_finite()
        {
            return Err(Error::Validation(
                "Leisen-Reimer log branches must be distinct and finite".into(),
            ));
        }
        Ok(Branches {
            log_up,
            log_down,
            p_up,
            p_down,
            log_small,
        })
    }

    /// Direct vanilla backward induction using double buffers and exact
    /// bit-pinned continuation and spot-recurrence arithmetic.
    fn induct_vanilla(params: &VanillaInductParams<'_>, up_factor: f64, down_factor: f64) -> f64 {
        let steps = params.steps;
        let dt = params.time_to_maturity / steps as f64;
        let flat_df = (-params.rate * dt).exp();
        let Branches { p_up, p_down, .. } = params.factors;
        let ud_ratio = up_factor / down_factor;
        let mut capture = TreeRecorder::new("leisen_reimer", steps, |step| step + 1);
        let spots = |step| {
            let mut spot = params.escrowed_spot * down_factor.powi(step as i32);
            move |_| {
                let current = spot;
                spot *= ud_ratio;
                current
            }
        };

        let mut curr = vec![0.0_f64; steps + 1];
        let mut next = vec![0.0_f64; steps + 1];

        let term_ex = reserve_at(params.ex_dividends, steps);
        let mut spot = params.escrowed_spot * down_factor.powi(steps as i32);
        for (i, slot) in curr.iter_mut().enumerate() {
            *slot = params.option_type.intrinsic(spot + term_ex, params.strike);
            if i < steps {
                spot *= ud_ratio;
            }
        }

        if let Some(rec) = capture.as_mut().filter(|r| r.includes(steps)) {
            params.capture_row(rec, steps, &[], &curr, spots(steps), None);
        }
        for step in (0..steps).rev() {
            let curr_lo = &curr[..=step];
            let curr_hi = &curr[1..=step + 1];
            let next_row = &mut next[..=step];
            for i in 0..=step {
                next_row[i] = flat_df * (p_up * curr_hi[i] + p_down * curr_lo[i]);
            }

            let retained = capture
                .as_mut()
                .filter(|r| r.includes(step))
                .map(|rec| (rec, next_row.to_vec()));
            let step_rights = params.rights[step];
            if step_rights != 0 {
                let has_ex = (step_rights & EX_RIGHT) != 0;
                let has_cum = (step_rights & CUM_RIGHT) != 0;
                let ex_res = reserve_at(params.ex_dividends, step);
                if has_ex
                    && !has_cum
                    && ex_res == 0.0
                    && params.option_type == OptionType::Put
                    && ud_ratio > 1.0
                {
                    let mut spot = params.escrowed_spot * down_factor.powi(step as i32);
                    for val in next_row.iter_mut() {
                        if spot >= params.strike {
                            break;
                        }
                        *val = val.max(params.strike - spot);
                        spot *= ud_ratio;
                    }
                } else if has_ex
                    && !has_cum
                    && ex_res == 0.0
                    && params.option_type == OptionType::Call
                {
                    let mut spot = params.escrowed_spot * down_factor.powi(step as i32);
                    for val in next_row.iter_mut() {
                        if spot > params.strike {
                            *val = val.max(spot - params.strike);
                        }
                        spot *= ud_ratio;
                    }
                } else {
                    let cum_res = reserve_at(params.cum_dividends, step);
                    let mut spot = params.escrowed_spot * down_factor.powi(step as i32);
                    for val in next_row.iter_mut() {
                        if has_ex {
                            *val =
                                val.max(params.option_type.intrinsic(spot + ex_res, params.strike));
                        }
                        if has_cum {
                            *val = val
                                .max(params.option_type.intrinsic(spot + cum_res, params.strike));
                        }
                        spot *= ud_ratio;
                    }
                }
            }

            if let Some((rec, continuation)) = retained {
                params.capture_row(rec, step, &continuation, next_row, spots(step), None);
            }
            std::mem::swap(&mut curr, &mut next);
        }

        if let Some(mut rec) = capture {
            rec.set_root(curr[0]);
            rec.publish();
        }
        curr[0]
    }

    /// When the wings exceed binary64 range, store log payoffs. Each
    /// continuation is scaled by its larger weighted leg before addition.
    /// Center each row independently so an unrepresentable tail cannot
    /// erase the at-the-money nodes or contaminate the opposite tail.
    fn induct_log_scaled(params: &VanillaInductParams<'_>) -> Result<f64> {
        fn log_add(a: f64, b: f64) -> f64 {
            if a == f64::NEG_INFINITY {
                return b;
            }
            if b == f64::NEG_INFINITY {
                return a;
            }
            a.max(b) + (-(a - b).abs()).exp().ln_1p()
        }

        let Branches {
            log_up,
            log_down,
            p_up,
            p_down,
            log_small,
        } = params.factors;
        let log_origin = params.escrowed_spot.ln();
        let log_discount = -params.rate * (params.time_to_maturity / params.steps as f64);
        let (log_p, log_q) = if p_up < p_down {
            (log_small, (-p_up).ln_1p())
        } else {
            ((-p_down).ln_1p(), log_small)
        };
        let log_weights = Some((log_p, log_q));
        let log_p = log_p + log_discount;
        let log_q = log_q + log_discount;
        let mut capture = TreeRecorder::new("leisen_reimer", params.steps, |step| step + 1);
        let mut values = vec![f64::NEG_INFINITY; params.steps + 1];
        for step in (0..=params.steps).rev() {
            if step < params.steps {
                for i in 0..=step {
                    values[i] = log_add(log_p + values[i + 1], log_q + values[i]);
                }
            }
            let rights = params.rights[step];
            let rec = capture.as_mut().filter(|r| r.includes(step));
            if step < params.steps && rights == 0 && rec.is_none() {
                continue;
            }

            let mid = 0.5 * step as f64;
            let center = log_origin + mid * (log_up + log_down);
            let spot = |i: usize| (center + (i as f64 - mid) * (log_up - log_down)).exp();
            if step < params.steps && rights == 0 {
                if let Some(rec) = rec {
                    params.capture_row(
                        rec,
                        step,
                        &values[..=step],
                        &values[..=step],
                        spot,
                        log_weights,
                    );
                }
                continue;
            }
            let retained = rec.map(|rec| {
                let before = if step == params.steps {
                    Vec::new()
                } else {
                    values[..=step].to_vec()
                };
                (rec, before)
            });
            let reserve = exercise_reserve(
                params.option_type,
                rights,
                step,
                params.ex_dividends,
                params.cum_dividends,
            );
            let strike = params.strike - reserve;
            let log_strike = strike.abs().ln();
            for (i, slot) in values[..=step].iter_mut().enumerate() {
                let log_spot = center + (i as f64 - mid) * (log_up - log_down);
                let intrinsic = if strike <= 0.0 {
                    match params.option_type {
                        OptionType::Call => log_add(log_spot, log_strike),
                        OptionType::Put => f64::NEG_INFINITY,
                    }
                } else {
                    let (large, small) = match params.option_type {
                        OptionType::Call => (log_spot, log_strike),
                        OptionType::Put => (log_strike, log_spot),
                    };
                    if large > small {
                        large + (-(small - large).exp_m1()).ln()
                    } else {
                        f64::NEG_INFINITY
                    }
                };
                *slot = slot.max(intrinsic);
            }
            if let Some((rec, before)) = retained {
                params.capture_row(rec, step, &before, &values[..=step], spot, log_weights);
            }
        }
        let price = values[0].exp();
        if !price.is_finite() || (price == 0.0 && values[0].is_finite()) {
            return Err(Error::Validation(
                "Leisen-Reimer price is outside the representable range".into(),
            ));
        }
        if let Some(mut rec) = capture {
            rec.set_root(price);
            rec.publish();
        }
        Ok(price)
    }

    fn exact_node(&self, time: f64, horizon: f64) -> Result<usize> {
        if !time.is_finite()
            || !horizon.is_finite()
            || horizon <= 0.0
            || !(0.0..=horizon).contains(&time)
            || self.steps == 0
        {
            return Err(Error::Validation(format!(
                "invalid lattice event time {time} on horizon {horizon}"
            )));
        }
        let step = ((time / horizon) * self.steps as f64).round() as usize;
        if (horizon * (step as f64 / self.steps as f64))
            .total_cmp(&time)
            .is_ne()
        {
            return Err(Error::Validation(format!(
                "event time {time} is off the {0}-step lattice with horizon {horizon}",
                self.steps
            )));
        }
        Ok(step)
    }

    fn dividend_nodes(&self, horizon: f64, dividends: &[(f64, f64)]) -> Result<Vec<(usize, f64)>> {
        dividends
            .iter()
            .map(|&(time, amount)| Ok((self.exact_node(time, horizon)?, amount)))
            .collect()
    }

    /// Price a vanilla option on explicitly prepared exercise and ex-dividend nodes.
    /// The terminal payoff uses ex-dividend spot. Cum-dividend exercise is available only before expiry.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Positive spot and strike, nonnegative annual volatility, flat continuous annual discount and dividend rates, and positive option expiry in years.
    /// * `exercise` - Permitted ex-dividend exercise nodes, or continuous American eligibility.
    /// * `dividends` - Sorted live ex-dividend node indices and positive ex-claim amounts per share.
    ///
    /// # Errors
    ///
    /// Returns an error if events, lattice inputs, or the opening ex-dividend component are invalid,
    /// or when the rights, reserve and rollback buffers exceed 512 million bytes.
    pub fn price_at_nodes(
        &self,
        market_params: &OptionMarketParams,
        exercise: LatticeExercise<'_>,
        dividends: &[(usize, f64)],
    ) -> Result<f64> {
        if self.steps.is_multiple_of(2) {
            return Err(Error::Validation(
                "a positive step count and odd Leisen–Reimer grid are required".into(),
            ));
        }
        market_params.validate_allow_zero_vol()?;
        if market_params.time_to_expiry == 0.0 {
            return Err(Error::Validation(
                "binomial tree requires positive time_to_maturity".into(),
            ));
        }
        // One byte of rights per time level, two dividend reserves when
        // needed, and at most two value rows for stochastic induction.
        let buffers =
            usize::from(!dividends.is_empty()) + usize::from(market_params.volatility > 0.0);
        let bytes_per_level = size_of::<u8>() + 2 * buffers * size_of::<f64>();
        if self.steps >= MAX_WORKSPACE_BYTES / bytes_per_level {
            return Err(Error::Validation(
                "Leisen-Reimer lattice exceeds the live storage budget".into(),
            ));
        }
        if dividends.iter().any(|&(step, amount)| {
            step == 0 || step > self.steps || !amount.is_finite() || amount <= 0.0
        }) || dividends.windows(2).any(|p| p[0].0 > p[1].0)
        {
            return Err(Error::Validation("discrete-dividend tree requires ordered positive finite dividends on live lattice nodes".into()));
        }
        let mut rights = vec![0_u8; self.steps + 1];
        match exercise {
            LatticeExercise::American => {
                rights[..self.steps].fill(EX_RIGHT);
                for &(step, _) in dividends {
                    if step < self.steps {
                        rights[step] |= CUM_RIGHT;
                    }
                }
            }
            LatticeExercise::Bermudan(schedule) => {
                let mut previous = None;
                for &step in schedule {
                    if step > self.steps || previous.is_some_and(|p| p >= step) {
                        return Err(Error::Validation(
                            "exercise opportunities must be strictly ordered by lattice node"
                                .into(),
                        ));
                    }
                    previous = Some(step);
                    rights[step] |= EX_RIGHT;
                }
            }
        }

        let dt = market_params.time_to_expiry / self.steps as f64;
        let carry = market_params.rate - market_params.dividend_yield;

        let (escrowed_spot, ex_dividend_values, cum_dividend_values) = if dividends.is_empty() {
            (market_params.spot, Vec::new(), Vec::new())
        } else {
            let dividend_pv: f64 = dividends
                .iter()
                .map(|&(step, amount)| {
                    let time = market_params.time_to_expiry * (step as f64 / self.steps as f64);
                    amount * (-carry * time).exp()
                })
                .sum();
            let escrowed_spot = market_params.spot - dividend_pv;
            if !escrowed_spot.is_finite() || escrowed_spot <= 0.0 {
                return Err(Error::Validation(format!(
                    "Discrete-dividend tree requires spot above dividend PV; spot={}, dividend_pv={dividend_pv}",
                    market_params.spot
                )));
            }
            let mut ex_vals = vec![0.0; self.steps + 1];
            let mut cum_vals = vec![0.0; self.steps + 1];
            for &(step, amount) in dividends {
                cum_vals[step] += amount;
            }
            let reserve_discount = (-carry * dt).exp();
            for step in (0..self.steps).rev() {
                ex_vals[step] = cum_vals[step + 1] * reserve_discount;
                cum_vals[step] += ex_vals[step];
            }
            (escrowed_spot, ex_vals, cum_vals)
        };

        if market_params.volatility == 0.0 {
            // Compare each exercise value at time zero. The undiscounted
            // forward spot need not fit even when the premium does.
            let mut pv = 0.0_f64;
            let capture = TreeRecorder::new("leisen_reimer_deterministic", self.steps, |_| 1);
            let mut retained = Vec::new();
            let mut best_after = 0.0_f64;
            for (step, &right) in rights.iter().enumerate() {
                let visible = capture.as_ref().is_some_and(|rec| rec.includes(step));
                if step < self.steps && right == 0 {
                    if visible {
                        retained.push((step, None));
                    }
                    continue;
                }
                let time = market_params.time_to_expiry * (step as f64 / self.steps as f64);
                let reserve = exercise_reserve(
                    market_params.option_type,
                    right,
                    step,
                    &ex_dividend_values,
                    &cum_dividend_values,
                );
                let strike = market_params.strike - reserve;
                let exercise = if strike > 0.0 {
                    bs_price(&OptionMarketParams {
                        spot: escrowed_spot,
                        strike,
                        time_to_expiry: time,
                        ..*market_params
                    })?
                } else if market_params.option_type == OptionType::Call {
                    // The dividend reserve alone covers the strike.
                    (-market_params.dividend_yield)
                        .mul_add(time, escrowed_spot.ln())
                        .exp()
                        + (-market_params.rate).mul_add(time, (-strike).ln()).exp()
                } else {
                    0.0
                };
                if !reserve.is_finite() || !exercise.is_finite() {
                    return Err(Error::Validation(
                        "non-finite deterministic lattice price".into(),
                    ));
                }
                pv = pv.max(exercise);
                if visible {
                    retained.push((step, Some(exercise)));
                } else if !retained.is_empty() {
                    best_after = best_after.max(exercise);
                }
            }
            if let Some(mut rec) = capture {
                // The deterministic optimizer compares discounted exercise
                // opportunities directly. Keep just the visible candidates
                // and the best remaining PV, then express each in node units.
                let discount = (-market_params.rate * dt).exp();
                for (step, candidate) in retained.into_iter().rev() {
                    let time = market_params.time_to_expiry * (step as f64 / self.steps as f64);
                    let roll = (market_params.rate * time).exp();
                    let continuation = (step < self.steps).then_some(roll * best_after);
                    let exercised = candidate.is_some_and(|pv| pv > best_after);
                    best_after = best_after.max(candidate.unwrap_or(0.0));
                    rec.node(record_exercise(
                        TreeNode {
                            step,
                            index: 0,
                            time,
                            discount_factor: (step < self.steps).then_some(discount),
                            continuation,
                            value: Some(roll * best_after),
                            ..TreeNode::default()
                        },
                        market_params.option_type,
                        market_params.strike,
                        rights[step],
                        (
                            reserve_at(&ex_dividend_values, step),
                            reserve_at(&cum_dividend_values, step),
                        ),
                        escrowed_spot * (carry * time).exp(),
                        exercised,
                    ));
                    if step < self.steps {
                        rec.edge(step, 0, 0, 1.0);
                    }
                }
                rec.set_root(pv);
                rec.publish();
            }
            return Ok(pv);
        }

        let factors = self.calculate_parameters(
            escrowed_spot,
            market_params.strike,
            market_params.rate,
            market_params.volatility,
            market_params.time_to_expiry,
            market_params.dividend_yield,
        )?;

        let params = VanillaInductParams {
            steps: self.steps,
            time_to_maturity: market_params.time_to_expiry,
            rate: market_params.rate,
            strike: market_params.strike,
            option_type: market_params.option_type,
            escrowed_spot,
            factors,
            rights: &rights,
            ex_dividends: &ex_dividend_values,
            cum_dividends: &cum_dividend_values,
        };
        let up = factors.log_up.exp();
        let down = factors.log_down.exp();
        let log_seed = self.steps as f64 * factors.log_down;
        let low = escrowed_spot.ln() + log_seed.min(0.0);
        let high = escrowed_spot.ln() + (self.steps as f64 * factors.log_up).max(0.0);
        if !(-market_params.rate * dt).exp().is_normal()
            || !factors.p_up.min(factors.p_down).is_normal()
            || log_seed < f64::MIN_POSITIVE.ln()
            || log_seed >= f64::MAX.ln()
            || low < f64::MIN_POSITIVE.ln()
            || high >= f64::MAX.ln()
            || !(up / down).is_finite()
        {
            return Self::induct_log_scaled(&params);
        }
        if up <= down {
            return Err(Error::Validation(
                "Leisen-Reimer branches must be distinct".into(),
            ));
        }
        let price = Self::induct_vanilla(&params, up, down);
        if !price.is_finite() {
            return Err(Error::Validation("non-finite Leisen-Reimer price".into()));
        }
        Ok(price)
    }

    /// Price an American option, optionally with known cash dividends.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Positive spot and strike, continuous annual rate and
    ///   dividend yield, non-negative annual volatility, positive expiry in
    ///   years, and option side. Continuous yield remains active alongside the
    ///   scheduled cash dividends; it must exclude those scheduled payments.
    /// * `dividends` - Cash-dividend schedule as `(time_in_years, cash_amount)`
    ///   pairs, each with a positive time inside the option life and a positive
    ///   amount. An empty slice prices the plain (continuous-yield-only) tree.
    ///
    /// # Errors
    ///
    /// Returns an error when the spot or strike is not positive, the tree
    /// parameters are invalid, or a dividend lies outside the option life.
    #[must_use = "pricing result should not be discarded"]
    pub fn price_american(
        &self,
        market_params: &OptionMarketParams,
        dividends: &[(f64, f64)],
    ) -> Result<f64> {
        let nodes = self.dividend_nodes(market_params.time_to_expiry, dividends)?;
        self.price_at_nodes(market_params, LatticeExercise::American, &nodes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};

    #[test]
    fn capture_american_lattice_keeps_rollback_and_dividend_phases() -> Result<()> {
        let market = OptionMarketParams {
            spot: 100.0,
            strike: 70.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        let lattice = BinomialTree::new(3);
        let price = || lattice.price_at_nodes(&market, LatticeExercise::American, &[(1, 15.0)]);
        let request = CaptureRequest {
            paths: None,
            tree: Some(TreeWindow::default()),
        };
        let expected = price()?;
        let (actual, capture) = with_capture(Some(&request), price)?;
        let tree = capture.expect("capture").tree.expect("lattice");
        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(tree.root_value, Some(actual));
        assert_eq!(tree.nodes.len(), 10);
        assert_eq!(tree.edges.len(), 12);
        assert!(!tree.truncated);
        assert!(
            tree.nodes
                .iter()
                .any(|n| n.decision.as_deref() == Some("exercise_cum"))
        );
        for node in &tree.nodes {
            if node.step == 1 {
                assert_eq!(node.cum_spot, node.spot.map(|s| s + 15.0));
                assert_eq!(
                    node.cum_exercise_value,
                    node.cum_spot.map(|s| (s - market.strike).max(0.0))
                );
            }
            if node.step == tree.total_steps {
                assert_eq!(node.decision.as_deref(), Some("maturity"));
                assert_eq!(node.continuation, None);
                continue;
            }
            let mut probability = 0.0;
            let mut value = 0.0;
            for edge in tree
                .edges
                .iter()
                .filter(|e| e.step == node.step && e.parent == node.index)
            {
                let child = tree
                    .nodes
                    .iter()
                    .find(|n| n.step == edge.step + 1 && n.index == edge.child)
                    .expect("retained successor");
                probability += edge.probability;
                value += edge.probability * child.value.expect("option value");
            }
            assert!((probability - 1.0).abs() < 1e-14);
            assert_eq!(node.continuation, node.discount_factor.map(|df| value * df));
        }
        Ok(())
    }

    #[test]
    fn capture_later_window_covers_log_and_deterministic_prices() -> Result<()> {
        let lattice = BinomialTree::new(101);
        let request = CaptureRequest {
            paths: None,
            tree: Some(TreeWindow {
                start_step: 7,
                levels: 2,
                ..TreeWindow::default()
            }),
        };
        for volatility in [0.0, 1.0e-8, 0.2] {
            let market = OptionMarketParams {
                spot: 125.0,
                strike: 100.0,
                rate: 0.03,
                volatility,
                time_to_expiry: 1.0,
                dividend_yield: 0.0,
                option_type: OptionType::Call,
            };
            let (price, capture) = with_capture(Some(&request), || european(&lattice, &market))?;
            let tree = capture.expect("capture").tree.expect("later levels");
            assert_eq!(price.to_bits(), european(&lattice, &market)?.to_bits());
            assert_eq!(tree.root_value, Some(price));
            assert_eq!(
                tree.model,
                if volatility == 0.0 {
                    "leisen_reimer_deterministic"
                } else {
                    "leisen_reimer"
                }
            );
            assert_eq!(
                (tree.total_steps, tree.start_step, tree.end_step),
                (101, 7, 8)
            );
            assert_eq!(tree.nodes.len(), if volatility == 0.0 { 2 } else { 17 });
            assert!(
                tree.nodes
                    .iter()
                    .all(|n| n.exercise_value.is_none() && n.value == n.continuation)
            );
            assert!(tree.edges.iter().all(|e| e.step == 7));
            assert_eq!(tree.edges.len(), if volatility == 0.0 { 1 } else { 16 });
        }
        Ok(())
    }

    #[test]
    fn capture_log_weights_recover_rare_branch_price() -> Result<()> {
        let lattice = BinomialTree::new(1);
        let request = CaptureRequest {
            tree: Some(TreeWindow::default()),
            paths: None,
        };
        for (log_spot, option_type, rare_child) in
            [(0.0_f64, OptionType::Call, 1), (700.0, OptionType::Put, 0)]
        {
            let market = OptionMarketParams {
                spot: log_spot.exp(),
                strike: 300.0_f64.exp(),
                time_to_expiry: 1.0,
                volatility: 10.0,
                rate: 0.0,
                dividend_yield: 0.0,
                option_type,
            };
            let plain = european(&lattice, &market)?;
            let (price, capture) = with_capture(Some(&request), || european(&lattice, &market))?;
            assert_eq!(price.to_bits(), plain.to_bits());
            let mut data = capture.expect("capture").tree.expect("finite tree");
            let edge = data.edges[rare_child];
            assert_eq!(edge.child, rare_child);
            assert_eq!(edge.probability, 0.0);
            let log_weight = edge.log_probability.expect("rare log weight");
            let payoff = data.nodes[1 + edge.child].value.expect("terminal payoff");
            let repriced = (log_weight + payoff.ln()).exp();
            assert!(price > 0.0 && (repriced / price - 1.0).abs() < 1e-12);
            let json = serde_json::to_string(&data).unwrap();
            assert_eq!(
                serde_json::from_str::<crate::capture::TreeDataset>(&json).unwrap(),
                data
            );
            data.edges[rare_child].log_probability = None;
            assert!(data.validate().is_err());
        }
        Ok(())
    }

    fn european(tree: &BinomialTree, params: &OptionMarketParams) -> Result<f64> {
        tree.price_at_nodes(params, LatticeExercise::Bermudan(&[]), &[])
    }

    fn bermudan(
        tree: &BinomialTree,
        params: &OptionMarketParams,
        exercise_times: &[f64],
        dividends: &[(f64, f64)],
    ) -> Result<f64> {
        let horizon = params.time_to_expiry;
        let rights = exercise_times
            .iter()
            .map(|&time| tree.exact_node(time, horizon))
            .collect::<Result<Vec<_>>>()?;
        let nodes = tree.dividend_nodes(horizon, dividends)?;
        tree.price_at_nodes(params, LatticeExercise::Bermudan(&rights), &nodes)
    }

    #[test]
    fn excessive_lattice_workspace_fails_before_allocating_rows() {
        let market = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            time_to_expiry: 1.0,
            volatility: 0.20,
            rate: 0.03,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        for steps in [usize::MAX, i32::MAX as usize, 31_000_001] {
            assert!(matches!(
                european(&BinomialTree::new(steps), &market),
                Err(Error::Validation(_))
            ));
        }
    }

    #[test]
    fn extreme_lattice_preserves_call_put_parity_when_both_wings_exceed_float_range() {
        let tree = BinomialTree::new(4001);
        let mut market = OptionMarketParams {
            spot: 100.0,
            strike: 90.0,
            time_to_expiry: 25.0,
            volatility: 2.5,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        let call = european(&tree, &market).unwrap();
        assert!((99.99..=100.0).contains(&call), "call={call}");
        market.option_type = OptionType::Put;
        let put = european(&tree, &market).unwrap();
        assert!((89.99..=90.0).contains(&put), "put={put}");
        assert!((call - put - 10.0).abs() < 1.0e-8);
        assert!(tree.price_american(&market, &[]).unwrap() >= put);
    }

    #[test]
    fn rare_down_branch_survives_a_rounded_up_probability() {
        let market = OptionMarketParams {
            spot: 1.2,
            strike: 1.0,
            time_to_expiry: 1.0,
            volatility: 0.02,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type: OptionType::Put,
        };
        let actual = european(&BinomialTree::new(1), &market).expect("small put");
        let c = (1.0 + 1.0 / 6.0) / (1.0_f64 + 1.0 / 3.0 + 0.05).powi(2);
        let d2 = market.spot.ln() / market.volatility - 0.5 * market.volatility;
        // Both positive-ordinate PP roots round to one. The complementary
        // weights are still representable on the original price scale.
        let q = (-c * d2 * d2).exp() / 4.0;
        let expected = q * (1.0 - market.spot.powf(1.0 - 2.0 * c));
        assert!(
            (actual / expected - 1.0).abs() < 1e-12,
            "{actual} vs {expected}"
        );
    }

    #[test]
    fn rare_branch_survives_underflow_before_spot_scaling() {
        // At d1=-25 and d2=-35, both PP2 roots round to one. The direct
        // one-step sum S*P(d1)-K*P(d2) is evaluated in 70-digit arithmetic
        // as (exp(log(S)-625*c)-exp(log(K)-1225*c))/4, c=4200/6889.
        // For the put use d1=45 and d2=35 and K*Q(d2)-S*Q(d1).
        for (log_s, log_k, option_type, expected) in [
            (
                400.0_f64,
                700.0_f64,
                OptionType::Call,
                42_775_000.297_896_15,
            ),
            (0.0, 300.0, OptionType::Call, 8.192_138_006_996_324e-167),
            (700.0, 300.0, OptionType::Put, 2.170_604_965_273_872_4e-195),
        ] {
            let market = OptionMarketParams {
                spot: log_s.exp(),
                strike: log_k.exp(),
                time_to_expiry: 1.0,
                volatility: 10.0,
                rate: 0.0,
                dividend_yield: 0.0,
                option_type,
            };
            let price = european(&BinomialTree::new(1), &market).expect("scaled premium");
            assert!(
                (price / expected - 1.0).abs() < 2e-12,
                "{price} vs {expected}"
            );
        }
    }

    #[test]
    fn deterministic_exercise_discounts_before_restoring_spot_scale() {
        let tree = BinomialTree::new(3);
        let market = OptionMarketParams {
            spot: 100.0,
            strike: 90.0,
            time_to_expiry: 1.0,
            volatility: 0.0,
            rate: 1000.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        // Terminal spot overflows but the discounted strike vanishes.
        assert_eq!(european(&tree, &market).unwrap(), 100.0);
        assert_eq!(tree.price_american(&market, &[]).unwrap(), 100.0);

        // The first cum-dividend right is optimal. Its reserve alone
        // exceeds the strike, so both discounted terms contribute.
        let market = OptionMarketParams {
            rate: 0.3,
            strike: 30.0,
            ..market
        };
        let actual = tree
            .price_at_nodes(&market, LatticeExercise::American, &[(1, 50.0)])
            .unwrap();
        let expected = 100.0 - 30.0 * (-0.1_f64).exp();
        assert!((actual - expected).abs() < 1e-12);
    }

    #[test]
    fn positive_volatility_cannot_silently_collapse_both_branches() {
        let market = OptionMarketParams {
            spot: 1e20,
            strike: 1e20,
            time_to_expiry: 1.0,
            volatility: 2.0_f64.powi(-58),
            rate: 0.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        assert!(european(&BinomialTree::new(1), &market).is_err());
    }

    #[test]
    fn discount_scale_must_not_erase_a_representable_terminal_claim() {
        let market = OptionMarketParams {
            spot: 1e300,
            strike: 1e300,
            time_to_expiry: 1.0,
            volatility: 0.2,
            rate: 1000.0,
            dividend_yield: 1000.0,
            option_type: OptionType::Call,
        };
        let tree = BinomialTree::new(1);
        let ordinary = OptionMarketParams {
            rate: 0.0,
            dividend_yield: 0.0,
            ..market
        };
        let expected = (european(&tree, &ordinary).expect("unscaled price").ln() - 1000.0).exp();
        let actual = european(&tree, &market).expect("discounted price");
        assert!((actual / expected - 1.0).abs() < 2e-12);
        let deterministic = OptionMarketParams {
            strike: 5e299,
            volatility: 0.0,
            ..market
        };
        let expected = (5e299_f64.ln() - 1000.0).exp();
        let actual = european(&tree, &deterministic).expect("discounted intrinsic");
        assert!((actual / expected - 1.0).abs() < 2e-12);
    }

    #[test]
    fn one_step_put_call_parity_preserves_spot_and_flat_rate() {
        let tree = BinomialTree::new(1);
        let call = OptionMarketParams {
            spot: 100.0,
            strike: 101.0,
            rate: 0.03,
            volatility: 0.2,
            time_to_expiry: 1.0,
            dividend_yield: 0.01,
            option_type: OptionType::Call,
        };
        let put = OptionMarketParams {
            option_type: OptionType::Put,
            ..call
        };
        let spread = european(&tree, &call).unwrap() - european(&tree, &put).unwrap();
        let expected = call.spot * (-call.dividend_yield).exp() - call.strike * (-call.rate).exp();
        assert!((spread - expected).abs() < 1e-12);
    }

    /// Bit-exact prices across lattice kinds and exercise styles: the node
    /// state plumbing must not perturb the backward induction arithmetic.
    #[test]
    fn binomial_tree_prices_are_bit_pinned() {
        let put = OptionMarketParams {
            spot: 100.0,
            strike: 110.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Put,
        };
        let call = OptionMarketParams {
            spot: 100.0,
            strike: 95.0,
            rate: 0.04,
            volatility: 0.25,
            time_to_expiry: 0.75,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };
        let tree = BinomialTree::new(51);
        let prices = [
            european(&tree, &call),
            bermudan(&tree, &put, &[13.0 / 51.0, 26.0 / 51.0, 38.0 / 51.0], &[]),
        ];
        let bits: Vec<u64> = prices
            .into_iter()
            .map(|price| price.expect("price").to_bits())
            .collect();
        assert_eq!(
            bits,
            [4_623_374_120_383_711_458_u64, 4_622_789_733_392_889_670]
        );
    }

    #[test]
    fn vanilla_tree_entry_points_reject_invalid_prices() {
        {
            let tree = BinomialTree::new(21);
            for invalid in [0.0, -100.0, f64::NAN, f64::INFINITY] {
                for (spot, strike) in [(invalid, 100.0), (100.0, invalid)] {
                    let params = OptionMarketParams {
                        spot,
                        strike,
                        rate: 0.05,
                        volatility: 0.2,
                        time_to_expiry: 1.0,
                        dividend_yield: 0.0,
                        option_type: crate::types::OptionType::Call,
                    };
                    assert!(european(&tree, &params).is_err());
                    assert!(tree.price_american(&params, &[]).is_err());
                    assert!(tree.price_american(&params, &[(10.0 / 21.0, 2.0)]).is_err());
                    assert!(bermudan(&tree, &params, &[10.0 / 21.0], &[]).is_err());
                }
            }
        }
    }

    #[test]
    fn cash_dividend_tree_preserves_continuous_carry_in_deterministic_limit() {
        {
            let tree = BinomialTree::new(101);
            for yield_rate in [-0.02, 0.0, 0.03, 0.08] {
                for option_type in [OptionType::Call, OptionType::Put] {
                    let params = OptionMarketParams {
                        spot: 100.0,
                        strike: 100.0,
                        rate: 0.05,
                        volatility: 0.0,
                        time_to_expiry: 1.0,
                        dividend_yield: yield_rate,
                        option_type,
                    };
                    let cash_time = 50.0 / tree.steps as f64;
                    let actual = bermudan(&tree, &params, &[], &[(cash_time, 2.0)])
                        .expect("deterministic cash dividend and continuous carry");
                    let carry = params.rate - params.dividend_yield;
                    let terminal_spot =
                        params.spot * carry.exp() - 2.0 * (carry * (1.0 - cash_time)).exp();
                    let expected =
                        option_type.intrinsic(terminal_spot, params.strike) * (-params.rate).exp();
                    assert!(
                        (actual - expected).abs() < 1e-10,
                        "yield={yield_rate}, side={option_type}: {actual} vs {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn vanishing_cash_dividend_converges_to_continuous_yield_price() {
        let mut params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.2,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };
        params.dividend_yield = 0.05;
        {
            let tree = BinomialTree::new(101);
            let without_cash = tree.price_american(&params, &[]).expect("continuous yield");
            let with_cash = tree
                .price_american(&params, &[(50.0 / tree.steps as f64, 1e-8)])
                .expect("vanishing cash dividend");
            assert!(
                (with_cash - without_cash).abs() < 1e-6,
                "cash-dividend limit must retain yield: {with_cash} vs {without_cash}"
            );
        }
    }

    #[test]
    fn test_leisen_reimer_converges_call() {
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };

        let lr = BinomialTree::new(401);
        let lr_price = european(&lr, &market_params).expect("should succeed");

        let bs_value = 10.4506;

        assert!(
            (lr_price - bs_value).abs() < 0.10,
            "LR(401) price {} should be within 10c of BS {}, diff={}",
            lr_price,
            bs_value,
            (lr_price - bs_value).abs()
        );
    }

    #[test]
    fn test_leisen_reimer_converges_put() {
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Put,
        };

        let lr = BinomialTree::new(201);
        let lr_put = european(&lr, &market_params).expect("should succeed");

        // P = C − S e^{−qT} + K e^{−rT}
        let bs_call = 10.4506;
        let bs_put = bs_call
            - market_params.spot
                * (-market_params.dividend_yield * market_params.time_to_expiry).exp()
            + market_params.strike * (-market_params.rate * market_params.time_to_expiry).exp();

        assert!(
            (lr_put - bs_put).abs() < 0.10,
            "LR(201) put {} should be within 10c of BS put {}, diff={}",
            lr_put,
            bs_put,
            (lr_put - bs_put).abs()
        );
    }

    #[test]
    fn test_leisen_reimer_parameter_sanity_edges() {
        let spot = 100.0;
        let strike = 100.0;
        let r = 0.02;
        let q = 0.01;
        let t_small = 1e-3;

        for &sigma in &[0.01, 0.10, 0.50] {
            let tree = BinomialTree::new(51);
            let factors = tree
                .calculate_parameters(spot, strike, r, sigma, t_small, q)
                .expect("LR params should compute");
            let (u, d, p) = (factors.log_up.exp(), factors.log_down.exp(), factors.p_up);

            assert!((0.0..=1.0).contains(&p), "p must be in [0,1], got {}", p);
            assert!(
                u > 1.0 && d < 1.0 && u > d,
                "u>1>d must hold: u={}, d={}",
                u,
                d
            );
        }
    }

    #[test]
    fn test_american_put_early_exercise_premium() {
        // American put should be worth more than European put
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 110.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Put,
        };

        let tree = BinomialTree::new(101);

        let american = tree
            .price_american(&market_params, &[])
            .expect("should succeed");
        let european = european(&tree, &market_params).expect("should succeed");

        println!(
            "American put: {}, European put: {}, Premium: {}",
            american,
            european,
            american - european
        );

        // American should be worth more due to early exercise
        assert!(american >= european);
        assert!(
            american - european > 0.001,
            "Early exercise premium {} should be meaningful",
            american - european
        ); // Should have some early exercise premium
    }

    #[test]
    fn test_bermudan_between_european_and_american() {
        // Bermudan should be between European and American
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 110.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Put,
        };

        let tree = BinomialTree::new(101);

        // Exercise allowed roughly quarterly, on exact lattice nodes.
        let exercise_dates = [25.0 / 101.0, 50.0 / 101.0, 76.0 / 101.0, 1.0];

        let american = tree
            .price_american(&market_params, &[])
            .expect("should succeed");
        let bermudan =
            bermudan(&tree, &market_params, &exercise_dates, &[]).expect("should succeed");
        let european = european(&tree, &market_params).expect("should succeed");

        // Bermudan should be between European and American
        assert!(bermudan >= european);
        assert!(bermudan <= american);
    }

    #[test]
    fn raw_bermudan_events_must_be_exact_nodes() {
        let tree = BinomialTree::new(201);
        assert!(tree.exact_node(181.0 / 365.0, 1.0).is_err());
        assert!(tree.exact_node(182.0 / 365.0, 1.0).is_err());
        assert_eq!(tree.exact_node(99.0 / 201.0, 1.0).expect("node"), 99);
    }

    /// Golden test: LR odd-step tree achieves better convergence
    #[test]
    fn test_golden_lr_odd_converges_faster() {
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };
        let bs_analytical = 10.4506;

        // LR with odd steps (101) should be within 1 cent of BS
        let lr_tree = BinomialTree::new(101);
        assert_eq!(lr_tree.steps, 101, "literal odd size");

        let lr_price = european(&lr_tree, &market_params).expect("should succeed");

        let error = (lr_price - bs_analytical).abs();
        assert!(
            error < 0.05, // 5 cents tolerance
            "LR(101) price {} should be within 5c of BS {} (error={})",
            lr_price,
            bs_analytical,
            error
        );
    }

    #[test]
    fn pricing_rejects_even_counts_zero_time_and_negative_volatility() {
        let mut market = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        for steps in [0, 100] {
            assert!(european(&BinomialTree::new(steps), &market).is_err());
        }
        let tree = BinomialTree::new(101);
        market.time_to_expiry = 0.0;
        for volatility in [0.0, 0.20] {
            market.volatility = volatility;
            assert!(european(&tree, &market).is_err());
        }
        market.time_to_expiry = 1.0;
        market.volatility = -0.1;
        let err = european(&tree, &market).expect_err("negative volatility should fail");
        assert!(err.to_string().contains("volatility"), "{err}");
    }

    #[test]
    fn leisen_reimer_distinguishes_zero_intrinsic_from_tail_underflow() {
        let tree = BinomialTree::new(201);
        for spot in [50.0, 100.0, 200.0] {
            for volatility in [0.0, 1e-8, 1e-4] {
                let mut params = OptionMarketParams {
                    spot,
                    strike: 100.0,
                    rate: 0.05,
                    volatility,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.0,
                    option_type: crate::types::OptionType::Call,
                };
                params.dividend_yield = 0.02;
                let price = european(&tree, &params);
                if spot < 100.0 && volatility > 0.0 {
                    // The all-up node pays, but its contribution and the
                    // entire premium are below the smallest subnormal.
                    let error = price.expect_err("positive out-of-range tail");
                    assert!(
                        error
                            .to_string()
                            .contains("outside the representable range")
                    );
                    continue;
                }
                let actual = price.expect("finite deterministic price");
                let expected = (spot * (-0.02_f64).exp() - 100.0 * (-0.05_f64).exp()).max(0.0);
                assert!(
                    (actual - expected).abs() < 1e-8,
                    "{spot}/{volatility}: {actual} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn cash_dividend_at_maturity_is_ex_dividend_at_expiry() {
        let tree = BinomialTree::new(101);
        let params = OptionMarketParams {
            spot: 100.0,
            strike: 90.0,
            rate: 0.05,
            volatility: 0.0,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        let div_amount = 5.0;
        let actual =
            bermudan(&tree, &params, &[], &[(1.0, div_amount)]).expect("terminal cash dividend");
        let terminal_spot = params.spot * params.rate.exp() - div_amount;
        let expected = (terminal_spot - params.strike).max(0.0) * (-params.rate).exp();
        assert!(
            (actual - expected).abs() < 1e-10,
            "terminal dividend must not be added back at expiry: got {actual}, expected {expected}"
        );
    }
}
