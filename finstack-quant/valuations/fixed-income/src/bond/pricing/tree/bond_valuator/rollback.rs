//! Backward-induction rollback, exercise decisions, and deterministic/tree pricing passes.

use super::BondValuator;
use crate::rates_credit::recovery_pv;
use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;
use finstack_quant_models::capture::{TreeNode, TreeRecorder, update_tree};
use finstack_quant_models::trees::hull_white_tree::HullWhiteTree;
use finstack_quant_models::trees::kink_smoothing::{smoothed_call, smoothed_max};
use finstack_quant_models::trees::tree_framework::{
    CallCap, CallExercise, LatticeSpread, NodeClaim, NodeState, TreeValuator, tree_oas_rate,
    tree_oas_shift,
};
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree;

impl BondValuator {
    fn exercise_claim(&self, step: usize, hold: f64, cashflow: f64) -> NodeClaim {
        NodeClaim {
            hold,
            recovery: None,
            floor: self.put_at(step),
            cap: self.call_at(step).map(|price| CallCap {
                price,
                exercise: CallExercise::Threshold {
                    friction: self.outstanding_principal_at(step)
                        * (self.call_friction_cents / 10_000.0),
                },
            }),
            cashflow,
        }
    }

    fn capture_deterministic(
        &self,
        model: &str,
        last: usize,
        terminal: NodeClaim,
    ) -> Option<TreeRecorder> {
        let mut rec = TreeRecorder::new(model, last, |_| 1)?;
        if rec.includes(last) {
            let mut node = TreeNode {
                step: last,
                time: self.time_steps[last],
                value: Some(terminal.value()),
                ..TreeNode::default()
            };
            node.set_terminal_claim(terminal);
            rec.node(node);
        }
        Some(rec)
    }

    /// Apply holder put and issuer call rights to a value that excludes current
    /// contractual payments. Call friction raises only the issuer's exercise
    /// threshold; it never changes holder proceeds.
    #[inline]
    pub(super) fn apply_exercise(&self, step: usize, risky_continuation: f64) -> f64 {
        let mut exercised_or_held = risky_continuation;
        if let Some(put_price) = self.put_at(step) {
            exercised_or_held = exercised_or_held.max(put_price);
        }
        if let Some(call_price) = self.call_at(step) {
            let outstanding = self.outstanding_principal_at(step);
            let friction_amount = outstanding * (self.call_friction_cents / 10_000.0);
            if exercised_or_held > call_price + friction_amount {
                exercised_or_held = call_price;
            }
        }
        exercised_or_held
    }

    /// Apply holder put and issuer call rights across one lattice level whose
    /// values exclude current contractual payments.
    ///
    /// This is the level-wide form of [`Self::apply_exercise`]: the put floor
    /// and the call (its cap and, with friction, the drop in value at the
    /// exercise threshold) are corrected across neighbouring nodes, so the
    /// model price does not ripple with the rate level at the node spacing.
    fn apply_exercise_level(
        &self,
        step: usize,
        values: &mut [f64],
        scratch: &mut Vec<f64>,
        friction_scratch: &mut Vec<f64>,
    ) {
        if let Some(put_price) = self.put_at(step) {
            scratch.clear();
            scratch.resize(values.len(), put_price);
            smoothed_max(values, scratch);
        }
        if let Some(call_price) = self.call_at(step) {
            let friction_amount =
                self.outstanding_principal_at(step) * (self.call_friction_cents / 10_000.0);
            scratch.clear();
            scratch.resize(values.len(), call_price);
            friction_scratch.clear();
            friction_scratch.resize(values.len(), friction_amount);
            smoothed_call(values, scratch, friction_scratch);
        }
    }

    /// Terminal contractual payment with maturity exercise applied to the
    /// redemption component only. Coupons and scheduled amortization remain
    /// payable; the final notional repayment is the hold alternative.
    #[inline]
    fn dated_terminal(&self, step: usize, spread: f64, basis: Compounding) -> Result<NodeClaim> {
        let (cash, principal) = if spread == 0.0 {
            (self.cashflow_at(step), self.redemption_vec[step])
        } else {
            (
                crate::tree_cash::dated_amount(&self.cashflow_components[step], spread, basis)?,
                crate::tree_cash::dated_amount(&self.redemption_components[step], spread, basis)?,
            )
        };
        Ok(self.exercise_claim(step, principal, cash - principal))
    }

    /// Price the bond using a calibrated Hull-White trinomial tree with OAS.
    ///
    /// Uses `HullWhiteTree::backward_induction_with_spread` with the bond's cashflow and
    /// call/put schedules applied at each node. The OAS is added to each
    /// node's short rate on `oas_compounding` when discounting.
    ///
    /// # Arguments
    ///
    /// * `hw_tree` - Calibrated Hull-White tree
    /// * `oas_bp` - Option-adjusted spread in basis points
    /// * `oas_compounding` - Continuous or periodic annual spread quote convention.
    ///
    /// # Returns
    ///
    /// Model dirty price of the bond.
    ///
    /// # Errors
    ///
    /// Propagates tree backward-induction validation failures.
    pub(crate) fn price_with_hw_tree(
        &self,
        hw_tree: &HullWhiteTree,
        oas_bp: f64,
        oas_compounding: Compounding,
    ) -> Result<f64> {
        let final_step = hw_tree.num_steps();
        if hw_tree.time_grid() != self.time_steps {
            return Err(finstack_quant_core::Error::Validation(
                "bond schedule and Hull-White grid differ".into(),
            ));
        }
        let oas_rate = tree_oas_rate(oas_bp, oas_compounding)?;
        let terminal = self.dated_terminal(final_step, oas_rate, oas_compounding)?;
        let terminal_values = vec![terminal.value(); hw_tree.num_nodes(final_step)?];
        let mut scratch = Vec::new();
        let mut friction_scratch = Vec::new();
        let price = hw_tree.backward_induction_with_spread(
            &terminal_values,
            oas_bp,
            oas_compounding,
            |step, values, shifts, observed| {
                if let Some(nodes) = observed {
                    for ((node, &hold), &shift) in nodes.iter_mut().zip(values.iter()).zip(shifts) {
                        node.set_claim(self.exercise_claim(
                            step,
                            hold,
                            self.cashflow_at_oas(step, shift)?,
                        ));
                    }
                }
                self.apply_exercise_level(step, values, &mut scratch, &mut friction_scratch);
                for (value, &shift) in values.iter_mut().zip(shifts) {
                    *value += self.cashflow_at_oas(step, shift)?;
                }
                Ok(())
            },
        )?;
        update_tree(|data| {
            for node in data
                .nodes
                .iter_mut()
                .rev()
                .take_while(|n| n.step == final_step)
            {
                node.set_terminal_claim(terminal);
            }
        });
        Ok(price)
    }

    /// Price a calibrated rates-credit tree whose rate and hazard factors are
    /// both deterministic. Joint rollback uses one node per level and the
    /// calibrated branches, discounts and intensities.
    pub(crate) fn price_deterministic_rates_credit(
        &self,
        tree: &RatesCreditTree,
        oas_bp: f64,
        oas_compounding: Compounding,
    ) -> Result<f64> {
        if tree.get_config().rate_vol != 0.0 || tree.get_config().hazard_vol != 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "deterministic rates-credit bond rollback requires zero rate_vol and hazard_vol, got {} and {}",
                tree.get_config().rate_vol,
                tree.get_config().hazard_vol
            )));
        }
        if tree.time_grid()? != self.time_steps {
            return Err(finstack_quant_core::Error::Validation(
                "deterministic rates-credit tree grid does not match BondValuator grid".into(),
            ));
        }
        let value = tree.price_with_node_coupons(
            LatticeSpread {
                bp: oas_bp,
                compounding: oas_compounding,
                in_factor: 0.0,
            },
            self,
            &[],
        )?;
        update_tree(|data| data.model = "rates_credit_deterministic".into());
        Ok(value)
    }

    /// Price embedded options against the deterministic discount curve used to
    /// build this valuator. This is the zero-short-rate-volatility limit of the
    /// risk-free tree and avoids inventing volatility merely to satisfy a
    /// stochastic tree constructor.
    ///
    /// `oas_bp` is a spread in basis points on `oas_compounding`, added to
    /// each step's forward rate on that basis.
    pub(crate) fn price_deterministic_discount_curve(
        &self,
        oas_bp: f64,
        oas_compounding: Compounding,
    ) -> Result<f64> {
        if !oas_bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "deterministic bond OAS must be finite, got {oas_bp}"
            )));
        }
        if self.step_discount_factors.len() != self.time_steps.len() {
            return Err(finstack_quant_core::Error::Internal(
                "BondValuator discount-factor and time grids differ in length".into(),
            ));
        }

        let last = self.time_steps.len() - 1;
        let oas_rate = tree_oas_rate(oas_bp, oas_compounding)?;
        // Continuous OAS shift over the step starting at `step`: the spread is
        // added to that step's forward rate on the quote compounding.
        let step_shift = |step: usize| -> Result<(f64, f64, f64)> {
            let current_df = self.step_discount_factors[step];
            let next_df = self.step_discount_factors[step + 1];
            if !current_df.is_finite()
                || !next_df.is_finite()
                || current_df <= 0.0
                || next_df <= 0.0
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "BondValuator deterministic discount factors must be positive and finite at step {step}"
                )));
            }
            let dt = self.time_steps[step + 1] - self.time_steps[step];
            let rate =
                finstack_quant_core::math::stable_positive_log_ratio(current_df, next_df)? / dt;
            let shift = tree_oas_shift(rate, oas_rate, oas_compounding)?;
            let df = if shift == 0.0 {
                next_df / current_df
            } else {
                Compounding::Continuous.df_from_rate(rate + shift, dt)?
            };
            if !df.is_finite() || df <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid deterministic bond discount".into(),
                ));
            }
            Ok((df, rate, shift))
        };
        let terminal = self.dated_terminal(last, oas_rate, oas_compounding)?;
        let mut value = terminal.value();
        let mut capture =
            self.capture_deterministic("deterministic_discount_curve", last, terminal);
        for step in (0..last).rev() {
            let (interval_df, rate, shift) = step_shift(step)?;
            let hold = interval_df * value;
            let cashflow = self.cashflow_at_oas(step, shift)?;
            value = cashflow + self.apply_exercise(step, hold);
            if let Some(rec) = capture.as_mut().filter(|r| r.includes(step)) {
                let mut node = TreeNode {
                    step,
                    time: self.time_steps[step],
                    short_rate: Some(rate),
                    discount_factor: Some(interval_df),
                    value: Some(value),
                    ..TreeNode::default()
                };
                node.set_claim(self.exercise_claim(step, hold, cashflow));
                rec.node(node);
                rec.edge(step, 0, 0, 1.0);
            }
        }
        if let Some(mut rec) = capture {
            rec.set_root(value);
            rec.publish();
        }
        Ok(value)
    }
}

impl TreeValuator for BondValuator {
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim> {
        let final_step = self.time_steps.len() - 1;
        let basis = state.oas_basis.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing terminal spread basis".into())
        })?;
        self.dated_terminal(final_step, tree_oas_rate(state.oas_bp, basis)?, basis)
    }

    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> Result<NodeClaim> {
        let step = state.step;
        if step >= self.time_steps.len().saturating_sub(1) {
            return Err(finstack_quant_core::Error::Validation(
                "invalid departing bond step".into(),
            ));
        }
        let oas_rate = state.shift.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing departing shift".into())
        })?;
        // The tree has already rate/OAS-discounted `continuation_value` from
        // the child slice to this node. Apply only survival to that value, and
        // add continuously paid FRP recovery with the same interval discount.
        // Current contractual payments are at this node, so they are neither
        // survival weighted over the next interval nor included in recovery.
        let (risky_continuation, recovery) = if let Some(hazard) = state.hazard_rate {
            let rate = state.interest_rate.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "bond recovery requires the departing rate".into(),
                )
            })?;
            let recovery = recovery_pv(
                -(rate + oas_rate) * dt,
                hazard * dt,
                self.outstanding_principal_at(step),
                self.recovery_rate.unwrap_or(0.0),
            )?;
            (
                state.survival_weighted(continuation_value, dt)? + recovery,
                Some(recovery),
            )
        } else {
            (continuation_value, None)
        };

        // Same rights as `apply_exercise`, left unresolved so the lattice can
        // take the decision across the whole level.
        Ok(NodeClaim {
            recovery,
            ..self.exercise_claim(
                step,
                risky_continuation,
                self.cashflow_at_oas(step, oas_rate)?,
            )
        })
    }
}
