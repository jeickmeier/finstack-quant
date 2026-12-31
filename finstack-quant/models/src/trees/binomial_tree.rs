//! Binomial tree models for option pricing.
//!
//! Implements the Leisen-Reimer binomial tree for American, Bermudan and
//! European options with a built-in vanilla payoff and backward induction.

use crate::capture::{TreeNode, TreeRecorder};
use crate::closed_form::{bs_price, d1_d2};
use crate::types::{OptionMarketParams, OptionType};
#[path = "dividends.rs"]
mod dividends;
pub use dividends::{DatedDividends, ex_claim};
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::special_functions::{log_beta_quantile, log_norm_cdf};
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::{Error, Result};

/// Early-exercise rights on a prepared uniform lattice.
pub enum LatticeExercise<'a> {
    /// All interior nodes; both sides of an interior dividend transfer are eligible.
    American,
    /// Only the specified nodes, strictly increasing; each right is exercised
    /// on the ex-dividend side of its node. An empty slice is European.
    Bermudan(&'a [usize]),
    /// Explicit strictly ordered rights, cum before ex at the same node.
    Phased(&'a [(usize, DividendPhase)]),
}

/// Spot side of an ex-dividend transfer, in chronological order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum DividendPhase {
    /// Cum-dividend spot before the claim detaches.
    Cum,
    /// Ex-dividend spot after detachment, or the sole phase at ordinary times.
    Ex,
}

/// Cash terms prepared on the owner's exact equal-step grid.
#[derive(Clone, Copy, Debug)]
pub struct DividendReserve<'a> {
    /// Spot phase at the root. Cum requires a live transfer at node zero.
    pub origin: DividendPhase,
    /// Ordered live jumps in spot units, already discounted from payment to ex.
    pub jumps: &'a [(usize, f64)],
    /// Reserve at expiry for later transfers through the owner's common horizon.
    pub after_expiry: f64,
    /// Spot observed for terminal intrinsic.
    pub terminal: DividendPhase,
}

/// Exercise-right bitmask flag for post-dividend (ex-dividend) exercise.
const EX_RIGHT: u8 = 1;

/// Exercise-right bitmask flag for pre-dividend (cum-dividend) exercise.
const CUM_RIGHT: u8 = 2;

/// Retain log moves and the small branch weight even when their standalone
/// binary64 values cannot represent a branch's contribution.
#[derive(Clone, Copy)]
struct Branches {
    log_up: f64,
    log_down: f64,
    p_up: f64,
    p_down: f64,
    log_small: f64,
}

impl Branches {
    fn validated(self) -> Result<Self> {
        if !self.log_up.is_finite()
            || !self.log_down.is_finite()
            || self.log_up <= self.log_down
            || !self.log_small.is_finite()
        {
            return Err(Error::Validation(
                "Leisen-Reimer log branches must be distinct and finite".into(),
            ));
        }
        Ok(self)
    }
}

/// Natural logs of the up and down weights for which at least `majority` of
/// `majority + minority - 1` moves are up with probability `Phi(z)`.
///
/// The binomial tail is an incomplete beta, `P(Bin(n, p) >= j) = I_p(j, n-j+1)`.
/// Solving for the smaller weight on log scale resolves both branches however
/// far `z` is in the wings.
fn majority_log_weights(majority: f64, minority: f64, z: f64) -> Result<(f64, f64)> {
    let log_tail = log_norm_cdf(-z.abs())?;
    if z < 0.0 {
        let log_up = log_beta_quantile(log_tail, majority, minority)?;
        Ok((log_up, (-log_up.exp()).ln_1p()))
    } else {
        let log_down = log_beta_quantile(log_tail, minority, majority)?;
        Ok(((-log_down.exp()).ln_1p(), log_down))
    }
}

/// Branch-parameterization method for a uniform binomial lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinomialMethod {
    /// Leisen–Reimer: Peizer–Pratt inversion on odd step counts and exact
    /// binomial inversion on even ones.
    #[default]
    LeisenReimer,
    /// Cox–Ross–Rubinstein (symmetric log steps), supporting even or odd step counts.
    Crr,
}

/// Parameters for direct bit-pinned vanilla binomial backward induction.
struct VanillaInductParams<'a> {
    recorder_name: &'static str,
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
    if rights & CUM_RIGHT != 0 && (side == OptionType::Call || rights & EX_RIGHT == 0) {
        reserve_at(cum, step)
    } else {
        reserve_at(ex, step)
    }
}

/// Attach the two possible exercise phases to a node. The quoted underlying is
/// always ex-dividend. A separate cum right can also precede an ex payoff at expiry.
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
        if rights & EX_RIGHT != 0 {
            node.exercise_value = node.value;
        }
        if rights & CUM_RIGHT != 0 {
            node.cum_exercise_value = Some(side.intrinsic(escrowed + cum, strike));
            if rights & EX_RIGHT != 0 && side == OptionType::Call {
                let payoff = side.intrinsic(spot, strike);
                if node.value.is_some_and(|v| v > payoff) {
                    node.exercise_value = Some(payoff);
                    node.cum_exercise_value = node.value;
                    node.decision = Some("exercise_cum".into());
                    return node;
                }
            }
        }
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
            if rights & CUM_RIGHT != 0 && (side == OptionType::Call || rights & EX_RIGHT == 0) {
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

/// Binomial tree for option pricing (Leisen–Reimer or Cox–Ross–Rubinstein).
#[derive(Debug, Clone)]
pub struct BinomialTree {
    /// Number of time steps.
    steps: usize,
    budget: usize,
    /// Lattice branching method.
    method: BinomialMethod,
}

impl BinomialTree {
    /// Construct a Leisen–Reimer lattice using the requested parity.
    ///
    /// # Arguments
    ///
    /// * `steps` - Literal positive number of equal intervals.
    /// * `budget` - Positive cap on visited nodes, including maturity.
    pub fn new(steps: usize, budget: usize) -> Result<Self> {
        if steps == 0 || budget == 0 || steps >= MAX_WORKSPACE_BYTES {
            return Err(Error::Validation(
                "invalid binomial count or node budget".into(),
            ));
        }
        Ok(Self {
            steps,
            budget,
            method: BinomialMethod::LeisenReimer,
        })
    }

    /// Construct a symmetric log-step Cox–Ross–Rubinstein lattice.
    ///
    /// # Arguments
    ///
    /// * `steps` - Literal positive number of equal intervals.
    /// * `budget` - Positive cap on visited nodes, including maturity.
    pub fn crr(steps: usize, budget: usize) -> Result<Self> {
        Ok(Self {
            method: BinomialMethod::Crr,
            ..Self::new(steps, budget)?
        })
    }

    /// Configured number of equal time intervals.
    pub fn steps(&self) -> usize {
        self.steps
    }

    /// Return the branching method configured for this lattice.
    pub fn method(&self) -> BinomialMethod {
        self.method
    }

    /// Cox–Ross–Rubinstein factors for admitted inputs with positive volatility.
    fn calculate_crr_parameters(&self, r: f64, sigma: f64, t: f64, q: f64) -> Result<Branches> {
        let dt = t / self.steps as f64;
        let log_up = sigma * dt.sqrt();
        let log_down = -log_up;
        let (p_up, p_down, log_small) =
            super::tree_framework::crr_weights(sigma, t, self.steps, Some((r, q)), 0.0)?;
        Ok(Branches {
            log_up,
            log_down,
            p_up,
            p_down,
            log_small,
        })
    }

    /// Leisen–Reimer factors for admitted inputs with positive volatility:
    /// `p = P(d2)`, `u = e^{(r-q)dt} P(d1)/P(d2)` and
    /// `d = e^{(r-q)dt} (1-P(d1))/(1-P(d2))`. `P` inverts the binomial majority
    /// probability to the normal one: by the Peizer–Pratt approximation when
    /// the step count is odd, and exactly when it is even, where that
    /// approximation does not apply.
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

        let (d1, d2) = d1_d2(spot, strike, r, sigma, t, q)?;
        let ratio = spot / strike;
        let log_ratio = if ratio.is_normal() {
            ratio.ln()
        } else {
            spot.ln() - strike.ln()
        };
        let log_moneyness = log_ratio + (r - q) * t;
        let n = self.steps as f64;
        if self.steps.is_multiple_of(2) {
            // The strike lies between the terminal nodes with half and with
            // one more than half of the moves up.
            let (majority, minority) = (0.5 * n + 1.0, 0.5 * n);
            let (up1, down1) = majority_log_weights(majority, minority, d1)?;
            let (up2, down2) = majority_log_weights(majority, minority, d2)?;
            // Subtracting two logs of order d² loses their ratio once the
            // volatility is negligible. Out there the tail is the single power
            // weight^shape, and d1²-d2² = 2*log(F/K) gives the ratio directly.
            // At this cutoff the neglected term is 1e-8 of the ratio, and the
            // weight is too small to reach any representable premium.
            const FAR_WING: f64 = 1e4;
            let (log_up_ratio, log_down_ratio) = if d2 > FAR_WING {
                (up1 - up2, -log_moneyness / minority)
            } else if d1 < -FAR_WING {
                (-log_moneyness / majority, down1 - down2)
            } else {
                (up1 - up2, down1 - down2)
            };
            return Branches {
                log_up: (r - q) * dt + log_up_ratio,
                log_down: (r - q) * dt + log_down_ratio,
                p_up: up2.exp(),
                p_down: down2.exp(),
                log_small: up2.min(down2),
            }
            .validated();
        }
        let denominator = n + 1.0 / 3.0 + 0.1 / (n + 1.0);
        let coefficient = (n + 1.0 / 6.0) / denominator.powi(2);
        let beta1 = coefficient * d1 * d1;
        let beta2 = coefficient * d2 * d2;
        let root = |beta: f64, z: f64| {
            if beta < f64::MIN_POSITIVE {
                coefficient.sqrt() * z.abs()
            } else {
                (-(-beta).exp_m1()).sqrt()
            }
        };
        let root1 = root(beta1, d1);
        let root2 = root(beta2, d2);
        let large_change = if (root1 - root2).abs() <= 1e-6 && root1 + root2 > 0.0 {
            // Factoring the root difference retains movement when the
            // two separately rounded roots agree in the same wing.
            let difference = 2.0 * coefficient * log_moneyness;
            let delta =
                (-beta1.min(beta2)).exp() * (-(-difference.abs()).exp_m1()) / (root1 + root2);
            (delta.copysign(difference) / (1.0 + root2)).ln_1p()
        } else {
            root1.ln_1p() - root2.ln_1p()
        };
        // d1²-d2² = 2*log(F/K): avoid subtracting huge squares
        // in near-deterministic deep-ITM/OTM inversion brackets.
        let beta_change = 2.0 * coefficient * log_moneyness;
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
        Branches {
            log_up: (r - q) * dt + log_up_ratio,
            log_down: (r - q) * dt + log_down_ratio,
            p_up,
            p_down,
            log_small: -beta2 - std::f64::consts::LN_2 - root2.ln_1p(),
        }
        .validated()
    }

    /// Direct vanilla backward induction using double buffers and exact
    /// bit-pinned continuation and spot-recurrence arithmetic.
    fn induct_vanilla(params: &VanillaInductParams<'_>, up_factor: f64, down_factor: f64) -> f64 {
        let steps = params.steps;
        let dt = params.time_to_maturity / steps as f64;
        let flat_df = (-params.rate * dt).exp();
        let Branches { p_up, p_down, .. } = params.factors;
        let ud_ratio = up_factor / down_factor;
        let mut capture = TreeRecorder::new(params.recorder_name, steps, |step| step + 1);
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

        let term_ex = exercise_reserve(
            params.option_type,
            params.rights[steps],
            steps,
            params.ex_dividends,
            params.cum_dividends,
        );
        let mut spot = params.escrowed_spot * down_factor.powi(steps as i32);
        for (i, slot) in curr.iter_mut().enumerate() {
            *slot = params.option_type.intrinsic(spot, params.strike - term_ex);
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
                                val.max(params.option_type.intrinsic(spot, params.strike - ex_res));
                        }
                        if has_cum {
                            *val = val
                                .max(params.option_type.intrinsic(spot, params.strike - cum_res));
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
        let mut capture = TreeRecorder::new(params.recorder_name, params.steps, |step| step + 1);
        let mut values = vec![f64::NEG_INFINITY; params.steps + 1];
        for step in (0..=params.steps).rev() {
            if step < params.steps {
                for i in 0..=step {
                    values[i] = log_add_exp(log_p + values[i + 1], log_q + values[i]);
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
            let distance = if strike > 0.0 {
                finstack_quant_core::math::stable_positive_log_ratio(params.escrowed_spot, strike)?
            } else {
                0.0
            };
            for (i, slot) in values[..=step].iter_mut().enumerate() {
                let movement = mid * (log_up + log_down) + (i as f64 - mid) * (log_up - log_down);
                let log_spot = log_origin + movement;
                let intrinsic = if strike <= 0.0 {
                    match params.option_type {
                        OptionType::Call => log_add_exp(log_spot, log_strike),
                        OptionType::Put => f64::NEG_INFINITY,
                    }
                } else {
                    let (large, gap) = match params.option_type {
                        OptionType::Call => (log_spot, distance + movement),
                        OptionType::Put => (log_strike, -(distance + movement)),
                    };
                    if gap > 0.0 {
                        large + (-(-gap).exp_m1()).ln()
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
        self.price_with_reserve(
            market_params,
            exercise,
            DividendReserve {
                origin: DividendPhase::Ex,
                jumps: dividends,
                after_expiry: 0.0,
                terminal: DividendPhase::Ex,
            },
        )
    }

    /// Value explicit exercise rights and a common-horizon dividend reserve.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Quoted spot in the declared origin phase, strike, continuous discount and residual yield,
    ///   expiry in model years, annual volatility of the risky component and option side.
    /// * `exercise` - Eligible phases on this lattice, including any cum right before ex expiry.
    /// * `reserve` - Ex-date claim jumps, post-expiry reserve in expiry spot units and terminal phase.
    pub fn price_with_reserve(
        &self,
        market_params: &OptionMarketParams,
        exercise: LatticeExercise<'_>,
        reserve: DividendReserve<'_>,
    ) -> Result<f64> {
        let dividends = reserve.jumps;
        if !reserve.after_expiry.is_finite() || reserve.after_expiry < 0.0 {
            return Err(Error::Validation("invalid post-expiry reserve".into()));
        }
        market_params.validate()?;
        if market_params.time_to_expiry == 0.0 {
            if !dividends.is_empty()
                || reserve.terminal != reserve.origin
                || !matches!(
                    exercise,
                    LatticeExercise::American
                        | LatticeExercise::Bermudan([])
                        | LatticeExercise::Phased([])
                )
            {
                return Err(Error::Validation(
                    "expiry requires a resolved spot and no earlier rights".into(),
                ));
            }
            return Ok(market_params
                .option_type
                .intrinsic(market_params.spot, market_params.strike));
        }
        let n = self.steps as u128;
        let nodes = if market_params.volatility == 0.0 {
            n + 1
        } else {
            (n + 1) * (n + 2) / 2
        };
        if nodes > self.budget as u128 || dividends.len() > self.budget {
            return Err(Error::Validation(
                "binomial lattice exceeds node budget".into(),
            ));
        }
        let t = market_params.time_to_expiry;
        let dt = t / self.steps as f64;
        if dt == 0.0
            || (dt < f64::MIN_POSITIVE
                && (1..=self.steps).any(|j| {
                    t * (j as f64 / self.steps as f64) <= t * ((j - 1) as f64 / self.steps as f64)
                }))
        {
            return Err(Error::Validation("collapsed binomial grid".into()));
        }
        let has_cash = !dividends.is_empty() || reserve.after_expiry != 0.0;
        // One byte of rights per time level, two dividend reserves when
        // needed, and at most two value rows for stochastic induction.
        let buffers = usize::from(has_cash) + usize::from(market_params.volatility > 0.0);
        let bytes_per_level = size_of::<u8>() + 2 * buffers * size_of::<f64>();
        if self.steps >= MAX_WORKSPACE_BYTES / bytes_per_level {
            return Err(Error::Validation(
                "Leisen-Reimer lattice exceeds the live storage budget".into(),
            ));
        }
        let root_transfer = dividends.first().is_some_and(|d| d.0 == 0);
        if root_transfer != (reserve.origin == DividendPhase::Cum) {
            return Err(Error::Validation(
                "root transfer and quoted origin phase disagree".into(),
            ));
        }
        if dividends
            .iter()
            .any(|&(step, amount)| step > self.steps || !amount.is_finite() || amount <= 0.0)
            || dividends.windows(2).any(|p| p[0].0 > p[1].0)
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
            LatticeExercise::Phased(schedule) => {
                for (i, &(step, phase)) in schedule.iter().enumerate() {
                    if step > self.steps
                        || (i > 0 && schedule[i - 1] >= (step, phase))
                        || (phase == DividendPhase::Cum
                            && dividends.binary_search_by_key(&step, |d| d.0).is_err())
                        || (step == self.steps && phase >= reserve.terminal)
                    {
                        return Err(Error::Validation(
                            "invalid or unordered phased exercise opportunity".into(),
                        ));
                    }
                    rights[step] |= if phase == DividendPhase::Cum {
                        CUM_RIGHT
                    } else {
                        EX_RIGHT
                    };
                }
            }
        }
        if reserve.terminal == DividendPhase::Cum {
            if dividends.last().is_none_or(|d| d.0 != self.steps)
                || rights[self.steps] & EX_RIGHT != 0
            {
                return Err(Error::Validation(
                    "cum expiry requires a coincident transfer and no later rights".into(),
                ));
            }
            rights[self.steps] = CUM_RIGHT;
        } else {
            rights[self.steps] |= EX_RIGHT;
        }
        let carry = market_params.rate - market_params.dividend_yield;

        let (escrowed_spot, ex_dividend_values, cum_dividend_values) = if !has_cash {
            (market_params.spot, Vec::new(), Vec::new())
        } else {
            use finstack_quant_core::math::{scale_mul_exp, summation::neumaier_sum};
            let mut ex_vals = vec![0.0; self.steps + 1];
            let mut cum_vals = vec![0.0; self.steps + 1];
            ex_vals[self.steps] = reserve.after_expiry;
            for group in dividends.chunk_by(|x, y| x.0 == y.0) {
                cum_vals[group[0].0] = neumaier_sum(group.iter().map(|d| d.1))?;
            }
            cum_vals[self.steps] = neumaier_sum([cum_vals[self.steps], reserve.after_expiry])?;
            for step in (0..self.steps).rev() {
                let next = cum_vals[step + 1];
                if next > 0.0 {
                    ex_vals[step] = scale_mul_exp(next, -carry * dt)?;
                }
                cum_vals[step] = neumaier_sum([cum_vals[step], ex_vals[step]])?;
            }
            let opening = if root_transfer {
                cum_vals[0]
            } else {
                ex_vals[0]
            };
            let escrowed_spot = market_params.spot - opening;
            if !escrowed_spot.is_finite() || escrowed_spot <= 0.0 {
                return Err(Error::Validation(
                    "Discrete-dividend tree requires spot above dividend PV".into(),
                ));
            }
            (escrowed_spot, ex_vals, cum_vals)
        };

        if market_params.volatility == 0.0 {
            // Compare each exercise value at time zero. The undiscounted
            // forward spot need not fit even when the premium does.
            let mut pv = 0.0_f64;
            let det_name = match self.method {
                BinomialMethod::LeisenReimer => "leisen_reimer_deterministic",
                BinomialMethod::Crr => "crr_deterministic",
            };
            let capture = TreeRecorder::new(det_name, self.steps, |_| 1);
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

        let terminal_reserve = match reserve.terminal {
            DividendPhase::Ex => reserve_at(&ex_dividend_values, self.steps),
            DividendPhase::Cum => reserve_at(&cum_dividend_values, self.steps),
        };
        let risky_strike = market_params.strike - terminal_reserve;
        if self.method == BinomialMethod::LeisenReimer && risky_strike <= 0.0 {
            return Err(Error::Validation(
                "stochastic Leisen-Reimer requires positive risky strike".into(),
            ));
        }
        let factors = match self.method {
            BinomialMethod::LeisenReimer => self.calculate_parameters(
                escrowed_spot,
                risky_strike,
                market_params.rate,
                market_params.volatility,
                market_params.time_to_expiry,
                market_params.dividend_yield,
            )?,
            BinomialMethod::Crr => self.calculate_crr_parameters(
                market_params.rate,
                market_params.volatility,
                market_params.time_to_expiry,
                market_params.dividend_yield,
            )?,
        };
        let recorder_name = match self.method {
            BinomialMethod::LeisenReimer => "leisen_reimer",
            BinomialMethod::Crr => "crr",
        };

        let params = VanillaInductParams {
            recorder_name,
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
            return Self::induct_log_scaled(&params);
        }
        let price = Self::induct_vanilla(&params, up, down);
        if !price.is_normal() {
            return Self::induct_log_scaled(&params);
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
#[path = "tests/binomial_tree.rs"]
mod tests;
