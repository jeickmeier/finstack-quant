//! Convertible binomial lattice engine supporting both defaultable-equity
//! (jump-to-default with explicit principal recovery) and canonical
//! Tsiveriotis-Fernandes (1998) two-component `(total, cash)` discounting.
//!
//! # References
//!
//! - Default jumps and survivor drift: `docs/REFERENCES.md#ayache-forsyth-vetzal-2003`
//! - Tsiveriotis, K., & Fernandes, C. (1998). "Valuing Convertible Bonds with
//!   Credit Risk." `docs/REFERENCES.md#tsiveriotis-fernandes-1998`

use super::exercise_level::{NodeExercise, apply_corrected_totals};
use finstack_quant_core::{Error, Result};

use finstack_quant_models::capture::{TreeNode, TreeRecorder};
use finstack_quant_models::trees::tree_framework::EvolutionParams;

use super::engine::ConvertibleModel;
use super::valuator::ConvertibleBondValuator;

/// Resolve the terminal exercise choice and its cash component.
///
/// The represented contract always retains the scheduled coupon on conversion.
/// Forced conversion takes precedence over cash redemption and holder puts.
/// For optional conversion, a positive `log_spacing` smooths only the cash/equity
/// split over a terminal lattice cell; exact-date valuation passes zero.
pub(super) fn terminal_payoff(
    conversion_value: f64,
    cash_level: f64,
    coupon: f64,
    can_convert: bool,
    mandatory: bool,
    log_spacing: f64,
) -> (f64, f64) {
    let (total, cash) = if can_convert && mandatory {
        (conversion_value, 0.0)
    } else if can_convert {
        // The cash/equity split jumps where conversion equals redemption.
        // Smooth the split over the node's log-spot cell to avoid spurious
        // finite-difference Greeks when a node lies exactly on that boundary.
        let equity_weight = if log_spacing > 0.0 && conversion_value > 0.0 {
            let log_distance = (conversion_value / cash_level).ln();
            (0.5 + log_distance / log_spacing).clamp(0.0, 1.0)
        } else if conversion_value > cash_level {
            1.0
        } else {
            0.0
        };
        (
            conversion_value.max(cash_level),
            (1.0 - equity_weight) * cash_level,
        )
    } else {
        (cash_level, cash_level)
    };
    (total + coupon, cash + coupon)
}

/// Equity market state shared by the two convertible lattices.
#[derive(Debug, Clone, Copy)]
pub(super) struct CreditTreeMarketInputs {
    /// Underlying share price in the bond's quote currency.
    pub(super) spot: f64,
    /// Annualized equity volatility (decimal).
    pub(super) volatility: f64,
    /// Continuous dividend yield (decimal).
    pub(super) dividend_yield: f64,
}

pub(super) struct CreditTreeEngine<'a> {
    pub(super) valuator: &'a ConvertibleBondValuator,
    pub(super) steps: usize,
    pub(super) time_to_maturity: f64,
    pub(super) model: ConvertibleModel,
}

/// Step-0 lattice spot grid paired with `(total, cash)` node states.
type StepZeroProfile = (Vec<f64>, Vec<(f64, f64)>);

impl<'a> CreditTreeEngine<'a> {
    /// Per-step credit discount of the cash part, or `None` when the
    /// whole claim uses the same discount law.
    fn cash_credit_dfs(&self) -> Option<&[f64]> {
        self.valuator
            .straight_debt
            .is_empty()
            .then_some(self.valuator.credit_step_dfs.as_slice())
    }

    pub(super) fn price(&self, market: CreditTreeMarketInputs) -> Result<(f64, f64)> {
        let (_, values) = self.price_with_width(market, 0)?;
        Ok(values[0])
    }

    /// Run a widened common-grid CRR lattice with `extra_half_width` extra
    /// nodes on each side of the root so that step 0 carries `2 * M + 1`
    /// spot-aligned values `(S_0 * exp(2 * (j - M) * log_u), V_0[j])` sharing
    /// the exact same interior lattice and free early-exercise boundary.
    ///
    /// Evaluating bumped spots on this shared step-0 profile eliminates the
    /// O(1) lattice-phase second-derivative noise that causes TF ATM gamma to
    /// oscillate across step counts (Rec 03 / Rec 17).
    pub(super) fn price_spot_profile(
        &self,
        market: CreditTreeMarketInputs,
        extra_half_width: usize,
    ) -> Result<(Vec<f64>, Vec<f64>)> {
        let (spots, values) = self.price_with_width(market, extra_half_width)?;
        Ok((spots, values.into_iter().map(|(total, _)| total).collect()))
    }

    fn price_with_width(
        &self,
        market: CreditTreeMarketInputs,
        extra_half_width: usize,
    ) -> Result<StepZeroProfile> {
        let CreditTreeMarketInputs {
            spot,
            volatility,
            dividend_yield,
        } = market;

        let dt = self.time_to_maturity / self.steps as f64;
        let cash_credit_dfs = self.cash_credit_dfs();
        let width_pad = 2 * extra_half_width;

        // Dividend protection does not accrete the conversion ratio via
        // continuous dividend yield (Rec 02 §6). Realized dividend events
        // adjust the ratio explicitly through `dilution_events`.
        let _ = dividend_yield;
        let ratio_accretion_at = |_step: usize| 1.0_f64;

        // Per-step probabilities driven by the per-step forward rates:
        // `r + lambda - q` for defaultable equity (conditional on survival),
        // `r - q` for the others (credit enters via discounting only).
        let mut step_params = Vec::with_capacity(self.steps);
        for (&df, &survival) in self
            .valuator
            .rf_step_dfs
            .iter()
            .zip(&self.valuator.survival_factors)
        {
            if df <= 0.0 {
                return Err(Error::Validation(format!(
                    "convertible tree requires positive per-step risk-free discount \
                     factors, got {df}"
                )));
            }
            let mut growth = -df.ln() - dividend_yield * dt;
            if matches!(self.model, ConvertibleModel::DefaultableEquity) {
                growth -= survival.ln();
            }
            step_params.push(EvolutionParams::crr_step(volatility, dt, growth)?);
        }

        // State tracking: (Total Value, Cash Component)
        let num_nodes = self.steps + 1 + width_pad;
        let mut values: Vec<(f64, f64)> = Vec::with_capacity(num_nodes);

        // CRR has d = 1/u. Preserve the quoted spot exactly at the root and
        // every central node, where an exp(ln(spot)) round trip can break a tie.
        let log_u = volatility * dt.sqrt();
        let log_spot = spot.ln();
        let get_spot = |step: usize, node: usize| -> f64 {
            let shifted = 2 * node as isize - 2 * extra_half_width as isize - step as isize;
            if shifted == 0 {
                return spot;
            }
            // Combine in log space: the move alone can overflow when the
            // share price does not.
            (log_spot + shifted as f64 * log_u).exp()
        };

        // 1. Terminal Step
        let mut trace = if extra_half_width == 0 {
            TreeRecorder::new(
                match self.model {
                    ConvertibleModel::DefaultableEquity => "defaultable_equity",
                    ConvertibleModel::TsiveriotisFernandes => "tsiveriotis_fernandes",
                    ConvertibleModel::FlatSpread { .. } => "flat_spread",
                },
                self.steps,
                |step| step + 1,
            )
        } else {
            None
        };
        // Keep the actual exercise decision while the kink correction updates
        // the level's total values. Never infer exercise from a smoothed mark.
        let mut decisions = Vec::<TreeNode>::new();
        let keep_terminal = trace.as_ref().is_some_and(|r| r.includes(self.steps));

        let mandatory = self.valuator.conversion_is_mandatory();
        let terminal_accretion = ratio_accretion_at(self.steps);
        let terminal_coupon = self
            .valuator
            .coupon_map
            .get(&self.steps)
            .copied()
            .unwrap_or(0.0);
        let terminal_put = self.valuator.put_price_at_step(self.steps);

        // Log-spot spacing between adjacent terminal nodes.
        // Rec 02 §3: remove diagnostic terminal cash/equity split smoothing on
        // `ModelKey::Tree` (DefaultableEquity). Rec 17 §4 retains one-cell
        // terminal split smoothing on `ModelKey::TsiveriotisFernandes` and
        // `FlatSpread`.
        let terminal_log_spacing = if matches!(self.model, ConvertibleModel::DefaultableEquity) {
            0.0
        } else {
            2.0 * log_u
        };

        // Exercise terms of the level being resolved; `None` marks a node
        // with no decision to correct (a forced conversion).
        let mut level: Vec<Option<NodeExercise>> = Vec::with_capacity(num_nodes);
        for i in 0..num_nodes {
            let node_spot = get_spot(self.steps, i);
            let conversion_val =
                self.valuator
                    .conversion_value(node_spot, terminal_accretion, self.steps);

            let principal = self
                .valuator
                .principal_map
                .get(&self.steps)
                .copied()
                .unwrap_or(0.0);
            let cash_level = principal.max(terminal_put.unwrap_or(principal));
            let can_convert = self.valuator.conversion_allowed(self.steps, node_spot);
            values.push(terminal_payoff(
                conversion_val,
                cash_level,
                terminal_coupon,
                can_convert,
                mandatory,
                terminal_log_spacing,
            ));
            if keep_terminal {
                let (total, cash) = values[i];
                let decision = if can_convert && (mandatory || conversion_val > cash_level) {
                    "convert"
                } else if cash_level > principal {
                    "put"
                } else {
                    "maturity"
                };
                decisions.push(TreeNode {
                    step: self.steps,
                    index: i,
                    time: self.time_to_maturity,
                    spot: Some(node_spot),
                    decision: Some(decision.into()),
                    conversion_value: can_convert.then_some(conversion_val),
                    put_value: terminal_put,
                    exercise_value: Some(total - terminal_coupon),
                    cashflow: Some(terminal_coupon),
                    raw_value: Some(total),
                    cash_value: Some(cash),
                    ..TreeNode::default()
                });
            }
            level.push((can_convert && !mandatory).then_some(NodeExercise {
                hold: cash_level,
                conversion: Some(conversion_val),
                call: None,
                call_probability: 1.0,
                put: None,
            }));
        }
        apply_corrected_totals(&level, terminal_coupon, &mut values, |node| &mut node.0);
        if let Some(rec) = trace.as_mut().filter(|_| keep_terminal) {
            for mut node in decisions.drain(..) {
                node.value = Some(values[node.index].0);
                rec.node(node);
            }
        }

        // 2. Backward Induction. Double-buffer the value layers so each per-step
        // layer reuses one allocation (cleared) instead of allocating a fresh Vec.
        let mut next_values: Vec<(f64, f64)> = Vec::with_capacity(values.len());
        // Keep the premium separately across unchanged hold decisions. A
        // near-zero conversion premium can otherwise round up to one ulp of
        // the debt at every level and propagate as fictitious stock risk.
        let debt = &self.valuator.straight_debt;
        let mut premium: Vec<_> = if let Some(&(_, redemption)) = debt.last() {
            values
                .iter()
                .map(|&(total, _)| (total - redemption, total))
                .collect()
        } else {
            Vec::new()
        };
        for step in (0..self.steps).rev() {
            let current_num_nodes = step + 1 + width_pad;

            // Per-step continuation from full term structure:
            // - DefaultableEquity: both components discounted at `rf * survival` + recovery.
            // - The others: canonical two-component TF98 backward induction
            //   discounting equity component `exp_total - exp_cash` at `rf` and
            //   cash component `exp_cash` at `rf * credit_df` (no default recovery leg).
            let rf_df = self.valuator.rf_step_dfs[step];
            let survival = self.valuator.survival_factors[step];
            let recovery = self.valuator.recovery_by_step[step];
            let cash_credit_df = cash_credit_dfs.map(|dfs| dfs[step]);
            let sp = &step_params[step];
            let step_accretion = ratio_accretion_at(step);
            // Exercise decisions are ex-coupon; the coupon is added after
            // conversion/call/put resolution so no branch can overwrite it.
            let coupon = self.valuator.coupon_map.get(&step).copied().unwrap_or(0.0)
                + self
                    .valuator
                    .principal_map
                    .get(&step)
                    .copied()
                    .unwrap_or(0.0);
            let call_price_here = self.valuator.call_price_at_step(step);
            let put_price_here = self.valuator.put_price_at_step(step);

            next_values.clear();
            level.clear();
            let keep_level = trace.as_ref().is_some_and(|r| r.includes(step));

            for i in 0..current_num_nodes {
                let (v_up, c_up) = values[i + 1];
                let (v_down, c_down) = values[i];
                // Interpolate from the more probable branch. This preserves
                // constant claims exactly and uses the directly resolved tail.
                let mean = |up: f64, down: f64| {
                    if sp.prob_up <= sp.prob_down {
                        sp.prob_up.mul_add(up - down, down)
                    } else {
                        sp.prob_down.mul_add(down - up, up)
                    }
                };
                let exp_total = mean(v_up, v_down);
                let exp_cash = mean(c_up, c_down);

                let (continuation_total, continuation_cash) = match cash_credit_df {
                    Some(credit_df) if (credit_df - 1.0).abs() > 0.0 => {
                        let exp_equity = exp_total - exp_cash;
                        let cont_cash = exp_cash * rf_df * credit_df;
                        (exp_equity * rf_df + cont_cash, cont_cash)
                    }
                    Some(_) => (exp_total * rf_df, exp_cash * rf_df),
                    None => {
                        let discount = rf_df * survival;
                        // Roll the optionality relative to straight debt. The
                        // deterministic hold already contains this recovery.
                        // Use the direct form far below the debt value where
                        // subtraction would lose the small remaining claim.
                        let (extra, hold) = if exp_total >= 0.5 * debt[step + 1].1 {
                            let extra = discount * mean(premium[i + 1].0, premium[i].0);
                            (extra, debt[step].0 + extra)
                        } else {
                            let hold = discount.mul_add(exp_total, recovery);
                            (hold - debt[step].0, hold)
                        };
                        // Ascending traversal has finished with child i.
                        premium[i] = (extra, hold + coupon);
                        (hold, discount.mul_add(exp_cash, recovery))
                    }
                };

                // Node decision logic
                let node_spot = get_spot(step, i);

                // 1. Conversion (uses variable delivery for MandatoryVariable,
                //    dividend-protection accretion at this step's time)
                let conversion_val =
                    self.valuator
                        .conversion_value(node_spot, step_accretion, step);
                let can_convert = self.valuator.conversion_allowed(step, node_spot);

                let mut final_total = continuation_total;
                let mut final_cash = continuation_cash;
                let mut action = "hold";

                if can_convert && mandatory {
                    // A forced delivery extinguishes the bond. Ordinary
                    // call/put alternatives must not overwrite that event.
                    next_values.push(terminal_payoff(
                        conversion_val,
                        self.valuator.face_value,
                        coupon,
                        true,
                        true,
                        0.0,
                    ));
                    level.push(None);
                    if keep_level {
                        decisions.push(TreeNode {
                            decision: Some("convert".into()),
                            conversion_value: Some(conversion_val),
                            exercise_value: Some(conversion_val),
                            continuation: Some(continuation_total),
                            spot: Some(node_spot),
                            ..TreeNode::default()
                        });
                    }
                    continue;
                } else if can_convert && conversion_val > final_total {
                    final_total = conversion_val;
                    final_cash = 0.0;
                    action = "convert";
                }

                // 2. Call (Issuer minimizes value).
                //
                // Issuer exercise rule:
                //   value = min(continuation, max(call_price, conversion_value))
                // The issuer calls only when doing so *reduces* the bond value,
                // i.e. when `continuation > value_if_called`, where
                // `value_if_called` is the holder's optimal response to a call:
                //   - convert (→ conversion_value, all-equity) iff conversion
                //     is permitted at this step AND conversion_value exceeds
                //     the call price;
                //   - otherwise accept the cash call price (all-cash).
                //
                // Critically the conversion branch must be gated on
                // `can_convert`: a previous form used `conversion_val` in the
                // cash/equity split unconditionally, which forced a conversion
                // (cash = 0) even at steps where conversion is not allowed,
                // corrupting both the value and the cash component that feeds
                // the next credit-risky discounting step.
                // A soft call is allowed only if the trigger was met over the
                // window ending here; the node knows only its spot, so the
                // call is weighted by the probability of that condition.
                let call_probability = if call_price_here.is_some() {
                    self.valuator.soft_call_probability(node_spot)
                } else {
                    0.0
                };
                let call_allowed = call_probability > 0.0;
                level.push(Some(NodeExercise {
                    hold: continuation_total,
                    conversion: can_convert.then_some(conversion_val),
                    call: call_price_here.filter(|_| call_allowed),
                    call_probability,
                    put: put_price_here,
                }));

                if call_allowed && let Some(call_price) = call_price_here {
                    // A live put floors the cash the holder accepts. The
                    // holder converts in response to a call only if
                    // conversion is genuinely permitted here and is worth
                    // more than that cash.
                    let cash_exit = put_price_here.map_or(call_price, |put| call_price.max(put));
                    let holder_converts = can_convert && conversion_val > cash_exit;
                    let value_if_called = if holder_converts {
                        conversion_val
                    } else {
                        cash_exit
                    };

                    // Issuer calls iff it strictly lowers the bond value, on
                    // the paths where the trigger allows it. A cash redemption
                    // is wholly cash (credit-risky); a forced
                    // conversion is wholly equity.
                    if final_total > value_if_called {
                        let cash_if_called = if holder_converts { 0.0 } else { cash_exit };
                        final_total += call_probability * (value_if_called - final_total);
                        final_cash += call_probability * (cash_if_called - final_cash);
                        // The capture reports the issuer's decision when the
                        // trigger is more likely met than not.
                        if call_probability >= 0.5 {
                            action = if holder_converts {
                                "call_convert"
                            } else if cash_exit > call_price {
                                "put"
                            } else {
                                "call"
                            };
                        }
                    }
                }

                // 3. Put (Holder maximizes value)
                if let Some(put_price) = put_price_here
                    && final_total < put_price
                {
                    final_total = put_price;
                    final_cash = final_total;
                    action = "put";
                }

                if keep_level {
                    decisions.push(TreeNode {
                        decision: Some(action.into()),
                        conversion_value: can_convert.then_some(conversion_val),
                        call_value: call_price_here.filter(|_| call_allowed),
                        put_value: put_price_here,
                        exercise_value: (action != "hold").then_some(final_total),
                        continuation: Some(continuation_total),
                        spot: Some(node_spot),
                        ..TreeNode::default()
                    });
                }
                final_total += coupon;
                final_cash += coupon;

                next_values.push((final_total, final_cash));
            }
            // The node-wise decisions above set the cash component; the total
            // takes the kink-corrected value of the same decisions.
            for (node, &(total, cash)) in decisions.iter_mut().zip(&next_values) {
                node.raw_value = Some(total);
                node.cash_value = Some(cash);
            }
            apply_corrected_totals(&level, coupon, &mut next_values, |node| &mut node.0);
            for ((extra, hold), &(total, _)) in premium.iter_mut().zip(&next_values) {
                // A one-ulp exercise correction is a real state change.
                if total.to_bits() != hold.to_bits() {
                    *extra = total - debt[step].1;
                }
            }
            if let Some(rec) = trace.as_mut().filter(|_| keep_level) {
                for (index, node) in decisions.drain(..).enumerate() {
                    rec.node(TreeNode {
                        index,
                        step,
                        time: step as f64 * dt,
                        discount_factor: Some(rf_df),
                        cash_discount_factor: Some(rf_df * cash_credit_df.unwrap_or(survival)),
                        recovery: (self.model == ConvertibleModel::DefaultableEquity)
                            .then_some(recovery),
                        survival_probability: Some(survival),
                        cashflow: Some(coupon),
                        value: Some(next_values[index].0),
                        ..node
                    });
                    rec.edge(step, index, index, sp.prob_down);
                    rec.edge(step, index, index + 1, sp.prob_up);
                }
            }
            std::mem::swap(&mut values, &mut next_values);
        }

        if let Some(mut rec) = trace {
            rec.set_root(values[0].0);
            rec.publish();
        }
        let root_spots: Vec<f64> = (0..=width_pad).map(|i| get_spot(0, i)).collect();
        Ok((root_spots, values))
    }

    /// Present value of the straight cash component (no conversion or options).
    pub(super) fn bond_floor(&self) -> Result<f64> {
        let Some(credit_dfs) = self.cash_credit_dfs() else {
            return Ok(self.valuator.straight_debt[0].1);
        };
        let payment = |step| {
            self.valuator.coupon_map.get(&step).copied().unwrap_or(0.0)
                + self
                    .valuator
                    .principal_map
                    .get(&step)
                    .copied()
                    .unwrap_or(0.0)
        };
        let mut value = payment(self.steps);
        for step in (0..self.steps).rev() {
            value = payment(step) + value * self.valuator.rf_step_dfs[step] * credit_dfs[step];
        }
        Ok(value)
    }
}
