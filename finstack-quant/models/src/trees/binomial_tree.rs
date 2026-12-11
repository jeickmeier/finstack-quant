//! Binomial tree models for option pricing.
//!
//! Implements Cox-Ross-Rubinstein (CRR) and Leisen-Reimer binomial trees
//! for American and Bermudan options on the shared recombining-lattice engine.

use crate::closed_form::d1_d2;
use crate::types::{OptionMarketParams, OptionType};

use finstack_quant_core::validation::validate_f64_positive;
use finstack_quant_core::{Error, Result};

use super::tree_framework::EvolutionParams;

/// Binomial tree types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::upper_case_acronyms)]
pub enum TreeType {
    /// Cox-Ross-Rubinstein (standard binomial)
    CRR,
    /// Leisen-Reimer (improved convergence)
    LeisenReimer,
}

/// Exercise entitlement relative to the stock going ex-dividend at a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DividendPhase {
    /// Exercise before the entitlement transfers.
    Cum,
    /// Exercise after the entitlement transfers.
    Ex,
}

/// Early-exercise rights on a prepared uniform lattice.
pub enum LatticeExercise<'a> {
    /// All interior nodes; both sides of an interior dividend transfer are eligible.
    American,
    /// Only the specified node and phase, in contractual chronological order.
    Bermudan(&'a [(usize, DividendPhase)]),
}

/// Exercise-right bitmask flag for post-dividend (ex-dividend) exercise.
const EX_RIGHT: u8 = 1;

/// Exercise-right bitmask flag for pre-dividend (cum-dividend) exercise.
const CUM_RIGHT: u8 = 2;

/// Parameters for direct bit-pinned vanilla binomial backward induction.
struct VanillaInductParams<'a> {
    steps: usize,
    time_to_maturity: f64,
    rate: f64,
    strike: f64,
    option_type: OptionType,
    escrowed_spot: f64,
    factors: (f64, f64, f64),
    rights: &'a [u8],
    ex_dividends: &'a [f64],
    cum_dividends: &'a [f64],
}

#[inline]
fn reserve_at(reserves: &[f64], step: usize) -> f64 {
    reserves.get(step).copied().unwrap_or(0.0)
}

/// Binomial tree for option pricing
#[derive(Debug, Clone)]
pub struct BinomialTree {
    /// Number of time steps
    pub steps: usize,
    /// Tree type
    pub tree_type: TreeType,
}

impl BinomialTree {
    /// Create a fixed-size binomial lattice. Invalid configurations fail on pricing.
    ///
    /// # Arguments
    ///
    /// * `steps` - Literal positive interval count. Leisen–Reimer requires an odd count.
    /// * `tree_type` - CRR moment construction or strike-centered Leisen–Reimer construction.
    pub fn new(steps: usize, tree_type: TreeType) -> Self {
        Self { steps, tree_type }
    }

    /// Calculate tree parameters based on model type
    fn calculate_parameters(
        &self,
        spot: f64,
        strike: f64,
        r: f64,
        sigma: f64,
        t: f64,
        q: f64,
    ) -> Result<(f64, f64, f64)> {
        if !t.is_finite() || t <= 0.0 {
            return Err(Error::Validation(format!(
                "binomial tree requires positive time_to_maturity, got {t}"
            )));
        }
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(Error::Validation(format!(
                "binomial tree requires non-negative finite volatility, got {sigma}"
            )));
        }
        if self.steps == 0 || !r.is_finite() || !q.is_finite() {
            return Err(Error::Validation(
                "binomial tree requires positive steps and finite rate/carry".into(),
            ));
        }
        if self.tree_type == TreeType::LeisenReimer
            && (self.steps.is_multiple_of(2)
                || !spot.is_finite()
                || spot <= 0.0
                || !strike.is_finite()
                || strike <= 0.0)
        {
            return Err(Error::Validation("Leisen-Reimer requires an odd grid and positive finite spot and strike; generic payoffs must select a compatible tree".into()));
        }
        let dt = t / self.steps as f64;
        if sigma == 0.0 {
            let growth = ((r - q) * dt).exp();
            return Ok((growth, growth, 0.5));
        }

        let (u, d, p) = match self.tree_type {
            TreeType::LeisenReimer => {
                // QuantLib / Leisen-Reimer: p=PP(d2), p'=PP(d1),
                // u=exp((r-q)dt)*p'/p, d=exp((r-q)dt)*(1-p')/(1-p).
                let (d1, d2) = d1_d2(spot, strike, r, sigma, t, q);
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
                let beta_change = 2.0 * coefficient * ((spot / strike).ln() + (r - q) * t);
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
                let p = if d2 >= 0.0 {
                    0.5 * (1.0 + root2)
                } else {
                    (-beta2).exp() / (2.0 * (1.0 + root2))
                };
                let u = ((r - q) * dt + log_up_ratio).exp();
                let d = ((r - q) * dt + log_down_ratio).exp();
                if !u.is_finite() || !d.is_finite() || u < d || d <= 0.0 || !p.is_finite() {
                    return Err(Error::Validation(
                        "Leisen-Reimer factors exceed finite numerical range".into(),
                    ));
                }
                (u, d, p)
            }
            TreeType::CRR => Self::crr_parameters(sigma, r, q, dt)?,
        };

        Ok((u, d, p))
    }

    /// Cox-Ross-Rubinstein lattice factors `(u, d, p)` for one step.
    fn crr_parameters(sigma: f64, r: f64, q: f64, dt: f64) -> Result<(f64, f64, f64)> {
        let params = EvolutionParams::equity_crr(sigma, r, q, dt)?;
        Ok((params.up_factor, params.down_factor, params.prob_up))
    }

    /// Direct vanilla backward induction using double buffers and exact
    /// bit-pinned continuation and spot-recurrence arithmetic.
    fn induct_vanilla(params: &VanillaInductParams<'_>) -> f64 {
        let steps = params.steps;
        let dt = params.time_to_maturity / steps as f64;
        let flat_df = (-params.rate * dt).exp();
        let (up_factor, down_factor, p_up) = params.factors;
        let p_down = 1.0 - p_up;
        let ud_ratio = up_factor / down_factor;

        let mut curr = vec![0.0_f64; steps + 1];
        let mut next = vec![0.0_f64; steps + 1];

        let term_ex = reserve_at(params.ex_dividends, steps);
        let term_cum = reserve_at(params.cum_dividends, steps);
        let term_has_cum = (params.rights[steps] & CUM_RIGHT) != 0;
        let mut spot = params.escrowed_spot * down_factor.powi(steps as i32);
        for (i, slot) in curr.iter_mut().enumerate() {
            let mut value = params.option_type.intrinsic(spot + term_ex, params.strike);
            if term_has_cum {
                value = value.max(params.option_type.intrinsic(spot + term_cum, params.strike));
            }
            *slot = value;
            if i < steps {
                spot *= ud_ratio;
            }
        }

        for step in (0..steps).rev() {
            let curr_lo = &curr[..=step];
            let curr_hi = &curr[1..=step + 1];
            let next_row = &mut next[..=step];
            for i in 0..=step {
                next_row[i] = flat_df * (p_up * curr_hi[i] + p_down * curr_lo[i]);
            }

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

            std::mem::swap(&mut curr, &mut next);
        }

        curr[0]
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
    /// The terminal payoff uses ex-dividend spot. A terminal cum right is exercised separately.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Positive spot and strike, nonnegative annual volatility, flat continuous annual discount and dividend rates, and option expiry in years.
    /// * `exercise` - Permitted nodes and their contractual phases, or continuous American eligibility.
    /// * `dividends` - Sorted live ex-dividend node indices and positive ex-claim amounts per share.
    ///
    /// # Errors
    ///
    /// Returns an error if events, lattice inputs, or the opening ex-dividend component are invalid.
    pub fn price_at_nodes(
        &self,
        market_params: &OptionMarketParams,
        exercise: LatticeExercise<'_>,
        dividends: &[(usize, f64)],
    ) -> Result<f64> {
        if self.steps == 0
            || self.steps == usize::MAX
            || (self.tree_type == TreeType::LeisenReimer && self.steps.is_multiple_of(2))
        {
            return Err(Error::Validation(
                "a positive step count and odd Leisen–Reimer grid are required".into(),
            ));
        }
        market_params.validate_allow_zero_vol()?;
        validate_f64_positive(market_params.spot, "OptionMarketParams.spot")?;
        validate_f64_positive(market_params.strike, "OptionMarketParams.strike")?;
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
                for &(step, phase) in schedule {
                    let key = (step, phase == DividendPhase::Ex);
                    if step > self.steps || previous.is_some_and(|p| p >= key) {
                        return Err(Error::Validation("exercise opportunities must be strictly ordered by lattice node and cum/ex phase".into()));
                    }
                    previous = Some(key);
                    match phase {
                        DividendPhase::Cum => rights[step] |= CUM_RIGHT,
                        DividendPhase::Ex => rights[step] |= EX_RIGHT,
                    }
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

        let factors = self.calculate_parameters(
            escrowed_spot,
            market_params.strike,
            market_params.rate,
            market_params.volatility,
            market_params.time_to_expiry,
            market_params.dividend_yield,
        )?;

        if market_params.volatility == 0.0 {
            let opt = market_params.option_type;
            let strike = market_params.strike;
            let spot_at = |step: usize| escrowed_spot * (carry * (step as f64 * dt)).exp();
            let term_spot = spot_at(self.steps);
            let mut pv = opt.intrinsic(
                term_spot + reserve_at(&ex_dividend_values, self.steps),
                strike,
            );
            if (rights[self.steps] & CUM_RIGHT) != 0 {
                pv = pv.max(opt.intrinsic(
                    term_spot + reserve_at(&cum_dividend_values, self.steps),
                    strike,
                ));
            }
            let discount = (-market_params.rate * dt).exp();
            for step in (0..self.steps).rev() {
                pv *= discount;
                let r = rights[step];
                if r != 0 {
                    let spot = spot_at(step);
                    if (r & EX_RIGHT) != 0 {
                        pv = pv.max(
                            opt.intrinsic(spot + reserve_at(&ex_dividend_values, step), strike),
                        );
                    }
                    if (r & CUM_RIGHT) != 0 {
                        pv = pv.max(
                            opt.intrinsic(spot + reserve_at(&cum_dividend_values, step), strike),
                        );
                    }
                }
            }
            return Ok(pv);
        }

        Ok(Self::induct_vanilla(&VanillaInductParams {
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
        }))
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

    /// Price a European option with terminal ex-dividend settlement.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Positive spot and strike, continuous annual discount and dividend rates, nonnegative annual volatility, option side and expiry in years.
    #[must_use = "pricing result should not be discarded"]
    pub fn price_european(&self, market_params: &OptionMarketParams) -> Result<f64> {
        self.price_at_nodes(market_params, LatticeExercise::Bermudan(&[]), &[])
    }

    /// Price a Bermudan option, optionally with known cash dividends.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Positive spot and strike, continuous annual rate and
    ///   dividend yield, non-negative annual volatility, positive expiry in
    ///   years, and option side. Continuous yield remains active alongside the
    ///   scheduled cash dividends; it must exclude those scheduled payments.
    /// * `exercise_dates` - Permitted exercise times in years from the valuation date.
    /// * `dividends` - Cash-dividend schedule as `(time_in_years, cash_amount)`
    ///   pairs, each with a positive time inside the option life and a positive
    ///   amount. An empty slice prices the plain (continuous-yield-only) tree.
    ///
    /// # Errors
    ///
    /// Returns an error when the spot or strike is not positive, the tree
    /// parameters are invalid, or a dividend lies outside the option life.
    #[must_use = "pricing result should not be discarded"]
    pub fn price_bermudan(
        &self,
        market_params: &OptionMarketParams,
        exercise_dates: &[f64],
        dividends: &[(f64, f64)],
    ) -> Result<f64> {
        let nodes = self.dividend_nodes(market_params.time_to_expiry, dividends)?;
        let rights = exercise_dates
            .iter()
            .map(|&time| {
                Ok((
                    self.exact_node(time, market_params.time_to_expiry)?,
                    DividendPhase::Ex,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        self.price_at_nodes(market_params, LatticeExercise::Bermudan(&rights), &nodes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let prices = [
            BinomialTree::new(50, crate::trees::binomial_tree::TreeType::CRR)
                .price_american(&put, &[]),
            BinomialTree::new(50, crate::trees::binomial_tree::TreeType::CRR).price_european(&put),
            BinomialTree::new(51, crate::trees::binomial_tree::TreeType::LeisenReimer)
                .price_european(&call),
            BinomialTree::new(51, crate::trees::binomial_tree::TreeType::LeisenReimer)
                .price_bermudan(&put, &[13.0 / 51.0, 26.0 / 51.0, 38.0 / 51.0], &[]),
            BinomialTree::new(40, crate::trees::binomial_tree::TreeType::CRR)
                .price_american(&call, &[(0.75 * (16.0 / 40.0), 2.0)]),
            BinomialTree::new(40, crate::trees::binomial_tree::TreeType::CRR).price_bermudan(
                &put,
                &[0.5],
                &[(0.25, 1.5), (0.6, 1.5)],
            ),
        ];
        let bits: Vec<u64> = prices
            .into_iter()
            .map(|price| price.expect("price").to_bits())
            .collect();
        assert_eq!(
            bits,
            [
                4_622_935_351_032_042_556_u64,
                4_622_210_892_806_378_861,
                4_623_374_120_383_711_458,
                4_622_789_733_392_889_670,
                4_622_659_889_955_153_198,
                4_623_290_800_700_467_377,
            ]
        );
    }

    #[test]
    fn vanilla_tree_entry_points_reject_invalid_prices() {
        for tree in [
            BinomialTree::new(20, crate::trees::binomial_tree::TreeType::CRR),
            BinomialTree::new(21, crate::trees::binomial_tree::TreeType::LeisenReimer),
        ] {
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
                    assert!(tree.price_european(&params).is_err());
                    assert!(tree.price_american(&params, &[]).is_err());
                    assert!(tree.price_bermudan(&params, &[0.5], &[]).is_err());
                    assert!(tree.price_american(&params, &[(0.5, 2.0)]).is_err());
                    assert!(tree.price_bermudan(&params, &[0.5], &[(0.5, 2.0)]).is_err());
                }
            }
        }
    }

    #[test]
    fn cash_dividend_tree_preserves_continuous_carry_in_deterministic_limit() {
        for tree in [
            BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR),
            BinomialTree::new(101, crate::trees::binomial_tree::TreeType::LeisenReimer),
        ] {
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
                    let actual = tree
                        .price_bermudan(&params, &[], &[(cash_time, 2.0)])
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
        for tree in [
            BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR),
            BinomialTree::new(101, crate::trees::binomial_tree::TreeType::LeisenReimer),
        ] {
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
    fn test_crr_european_converges_to_black_scholes() {
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };

        let tree_50 = BinomialTree::new(50, crate::trees::binomial_tree::TreeType::CRR);
        let tree_200 = BinomialTree::new(200, crate::trees::binomial_tree::TreeType::CRR);

        let price_50 = tree_50
            .price_european(&market_params)
            .expect("should succeed");
        let price_200 = tree_200
            .price_european(&market_params)
            .expect("should succeed");

        // Binomial trees need not converge monotonically (odd/even oscillation).
        let bs_value = 10.45;
        let error_50 = (price_50 - bs_value).abs();
        let error_200 = (price_200 - bs_value).abs();

        // Higher steps should give better accuracy (with some tolerance for oscillation)
        assert!(
            error_200 < 0.2,
            "Price at 200 steps should be reasonably close to BS"
        );
        assert!(
            error_200 < error_50 * 1.5,
            "Higher steps should generally improve or maintain accuracy: err_50={}, err_200={}",
            error_50,
            error_200
        );

        assert!((price_200 - 10.45).abs() < 0.15);
    }

    #[test]
    fn test_leisen_reimer_better_convergence() {
        let market_params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: crate::types::OptionType::Call,
        };

        let crr = BinomialTree::new(401, crate::trees::binomial_tree::TreeType::CRR);
        let lr = BinomialTree::new(401, crate::trees::binomial_tree::TreeType::LeisenReimer);

        let crr_price = crr.price_european(&market_params).expect("should succeed");
        let lr_price = lr.price_european(&market_params).expect("should succeed");

        let bs_value = 10.4506;
        assert!(
            (crr_price - bs_value).abs() < 1.0,
            "CRR price {} should be close to BS value {}, diff={}",
            crr_price,
            bs_value,
            (crr_price - bs_value).abs()
        );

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

        let lr = BinomialTree::new(201, crate::trees::binomial_tree::TreeType::LeisenReimer);
        let lr_put = lr.price_european(&market_params).expect("should succeed");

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
            let tree = BinomialTree::new(51, crate::trees::binomial_tree::TreeType::LeisenReimer);
            let (u, d, p) = tree
                .calculate_parameters(spot, strike, r, sigma, t_small, q)
                .expect("LR params should compute");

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

        let tree = BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR); // Use CRR since LR has issues

        let american = tree
            .price_american(&market_params, &[])
            .expect("should succeed");
        let european = tree.price_european(&market_params).expect("should succeed");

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

        let tree = BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR);

        // Exercise allowed quarterly
        let exercise_dates = vec![0.25, 0.5, 0.75, 1.0];

        let american = tree
            .price_american(&market_params, &[])
            .expect("should succeed");
        let bermudan = tree
            .price_bermudan(&market_params, &exercise_dates, &[])
            .expect("should succeed");
        let european = tree.price_european(&market_params).expect("should succeed");

        // Bermudan should be between European and American
        assert!(bermudan >= european);
        assert!(bermudan <= american);
    }

    #[test]
    fn cum_and_ex_dividend_rights_give_distinct_call_values() {
        let params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            dividend_yield: 0.02,
            volatility: 0.2,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        };
        let tree = BinomialTree::new(2, TreeType::CRR);
        for (phase, expected) in [
            (DividendPhase::Cum, 7.12941962904),
            (DividendPhase::Ex, 5.67366622620),
        ] {
            let pv = tree
                .price_at_nodes(
                    &params,
                    LatticeExercise::Bermudan(&[(1, phase)]),
                    &[(1, 8.0)],
                )
                .expect("phase-specific value");
            assert!(
                (pv - expected).abs() < 1e-10,
                "{phase:?}: {pv} vs {expected}"
            );
        }
    }

    #[test]
    fn raw_bermudan_events_must_be_exact_nodes() {
        let tree = BinomialTree::new(201, TreeType::LeisenReimer);
        assert!(tree.exact_node(181.0 / 365.0, 1.0).is_err());
        assert!(tree.exact_node(182.0 / 365.0, 1.0).is_err());
        assert_eq!(tree.exact_node(99.0 / 201.0, 1.0).expect("node"), 99);
    }

    #[test]
    fn test_leisen_reimer_helper() {
        let tree = BinomialTree::new(100, TreeType::LeisenReimer);
        assert_eq!(tree.steps, 100);
        assert!(
            tree.calculate_parameters(100.0, 100.0, 0.05, 0.2, 1.0, 0.0)
                .is_err()
        );
    }

    /// Golden test: CRR ATM call vs Black-Scholes analytical value
    ///
    /// Black-Scholes formula for European call:
    /// C = S·N(d1) - K·e^(-rT)·N(d2)
    /// where d1 = [ln(S/K) + (r + σ²/2)T] / (σ√T)
    ///       d2 = d1 - σ√T
    #[test]
    fn test_golden_crr_atm_vs_black_scholes() {
        // ATM call: S=K=100, r=5%, σ=20%, T=1Y
        // Black-Scholes analytical: C ≈ 10.4506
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

        // CRR with high steps should be within 0.1% of BS
        let tree = BinomialTree::new(500, crate::trees::binomial_tree::TreeType::CRR);
        let crr_price = tree.price_european(&market_params).expect("should succeed");

        let relative_error = ((crr_price - bs_analytical) / bs_analytical).abs();
        assert!(
            relative_error < 0.001, // 0.1% tolerance
            "CRR(500) price {} should be within 0.1% of BS {} (error={}%)",
            crr_price,
            bs_analytical,
            relative_error * 100.0
        );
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
        let lr_tree = BinomialTree::new(101, crate::trees::binomial_tree::TreeType::LeisenReimer);
        assert_eq!(lr_tree.steps, 101, "literal odd size");

        let lr_price = lr_tree
            .price_european(&market_params)
            .expect("should succeed");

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
    fn test_calculate_parameters_rejects_invalid_time_or_volatility() {
        let tree = BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR);

        let time_err = tree
            .calculate_parameters(100.0, 100.0, 0.05, 0.2, 0.0, 0.0)
            .expect_err("zero maturity should fail");
        assert!(time_err.to_string().contains("positive time_to_maturity"));

        let vol_err = tree
            .calculate_parameters(100.0, 100.0, 0.05, -0.1, 1.0, 0.0)
            .expect_err("negative volatility should fail");
        assert!(
            vol_err
                .to_string()
                .contains("non-negative finite volatility"),
            "a volatility error must name volatility, not maturity: {vol_err}"
        );
    }

    /// W-07: CRR/Tian with σ·√dt underflowing to 0 must return a descriptive
    /// "degenerate" error, not silently produce NaN or a misleading probability
    /// range error.
    #[test]
    fn test_w07_degenerate_vol_times_sqrt_dt_returns_descriptive_error() {
        // sigma so small that sigma * sqrt(dt) underflows to 0.0 in f64,
        // causing u = d = 1.0 and division-by-zero in the probability formula.
        let epsilon_vol = 5e-162; // sqrt(dt=1/100) = 0.1; 5e-162 * 0.1 = 5e-163, underflows
        let steps = 100;

        // CRR: must return an explicit degenerate error
        let crr_tree = BinomialTree::new(steps, crate::trees::binomial_tree::TreeType::CRR);
        let crr_err = crr_tree
            .calculate_parameters(100.0, 100.0, 0.05, epsilon_vol, 1.0, 0.0)
            .expect_err("CRR with degenerate vol should fail");
        let msg = crr_err.to_string();
        assert!(
            msg.contains("degenerate"),
            "CRR degenerate error must mention 'degenerate', got: {msg}"
        );
    }

    #[test]
    fn test_leisen_reimer_rejects_missing_spot_or_strike() {
        let tree = BinomialTree::new(51, crate::trees::binomial_tree::TreeType::LeisenReimer);
        for (spot, strike) in [(0.0, 100.0), (100.0, 0.0), (-1.0, 100.0), (f64::NAN, 100.0)] {
            assert!(
                tree.calculate_parameters(spot, strike, 0.03, 0.25, 1.0, 0.01)
                    .is_err()
            );
        }
    }

    #[test]
    fn leisen_reimer_deterministic_limit_is_finite() {
        let tree = BinomialTree::new(201, crate::trees::binomial_tree::TreeType::LeisenReimer);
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
                let actual = tree
                    .price_european(&params)
                    .expect("finite deterministic price");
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
        let tree = BinomialTree::new(100, crate::trees::binomial_tree::TreeType::CRR);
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
        let actual = tree
            .price_bermudan(&params, &[], &[(1.0, div_amount)])
            .expect("terminal cash dividend");
        let terminal_spot = params.spot * params.rate.exp() - div_amount;
        let expected = (terminal_spot - params.strike).max(0.0) * (-params.rate).exp();
        assert!(
            (actual - expected).abs() < 1e-10,
            "terminal dividend must not be added back at expiry: got {actual}, expected {expected}"
        );
    }
}
