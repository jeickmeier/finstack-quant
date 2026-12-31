//! Backward induction with node coupons.

use super::super::exercise::ClaimOutcomes;
use super::super::tree_framework::{LatticeSpread, NodeState, TreeValuator, checked_node};
use finstack_quant_cashflows::builder::calculate_floating_rate;
use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;

use super::*;
use crate::capture::{TreeNode, TreeRecorder};

/// Flatten the factors using each level's actual width, independently of the
/// stride of the rollback buffers.
fn record_branches(
    rec: &mut TreeRecorder,
    step: usize,
    rate: usize,
    hazard: usize,
    (uu, ud, du, dd): (f64, f64, f64, f64),
) {
    let parent = rate * (step + 1) + hazard;
    let width = step + 2;
    let low = rate * width + hazard;
    // The residual branch is formed by three additions/subtractions of
    // unit-scale probabilities. Only correct roundoff outside the closed
    // interval for display. Rollback continues to use the original terms.
    const TOLERANCE: f64 = 4.0 * f64::EPSILON;
    for (child, probability) in [
        (low, dd),
        (low + 1, du),
        (low + width, ud),
        (low + width + 1, uu),
    ] {
        let weight = if (-TOLERANCE..=1.0 + TOLERANCE).contains(&probability) {
            probability.clamp(0.0, 1.0)
        } else {
            probability
        };
        rec.edge(step, parent, child, weight);
    }
}

impl RatesCreditTree {
    /// Publish the calibrated factor topology for a sampled valuation.
    ///
    /// No instrument values are available at these nodes. Interval weights
    /// describe the simulated factors before OAS and recovery adjustments.
    ///
    /// # Errors
    ///
    /// Returns an error for an uncalibrated tree when capture is requested.
    pub fn capture_topology(&self) -> Result<()> {
        let steps = self.config.steps;
        let Some(mut rec) =
            TreeRecorder::new("rates_credit_factors", steps, |k| (k + 1).saturating_pow(2))
        else {
            return Ok(());
        };
        let dt = self.calibrated_dt()?;
        for step in 0..=steps {
            if !rec.includes(step) {
                continue;
            }
            for i in 0..=step {
                let rate =
                    self.rate_node_terms(step, self.calibrated_rates[step].value_unchecked(i), dt);
                for j in 0..=step {
                    let hazard = self.hazard_node_terms(
                        step,
                        self.calibrated_hazards[step].value_unchecked(j),
                        dt,
                    );
                    rec.node(TreeNode {
                        step,
                        index: i * (step + 1) + j,
                        time: self.calibration_times[step],
                        short_rate: Some(rate.level),
                        hazard_rate: Some(hazard.level),
                        discount_factor: (step < steps).then_some(rate.decay_to_next),
                        survival_probability: (step < steps).then_some(hazard.decay_to_next),
                        ..TreeNode::default()
                    });
                    if step < steps {
                        record_branches(
                            &mut rec,
                            step,
                            i,
                            j,
                            self.joint_probabilities(rate.up_prob, hazard.up_prob),
                        );
                    }
                }
            }
        }
        rec.publish();
        Ok(())
    }

    /// Up-probability of a rate node and the rate's share of the joint moves'
    /// covariance, `ρ·√var_r`.
    #[inline]
    fn rate_moves(&self, rate: f64) -> (f64, f64) {
        let p_r = Self::up_prob_from_scale(rate, self.rate_ref, self.rate_prob_scale);
        (p_r, self.config.correlation * (p_r * (1.0 - p_r)).sqrt())
    }

    /// Up-probability, `√var_h` and effective hazard of every node on row
    /// `step`.
    fn hazard_moves(&self, step: usize) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
        self.calibrated_hazards[step].values().map(|hazard| {
            let p_h = Self::up_prob_from_scale(hazard, self.hazard_ref, self.hazard_prob_scale);
            (
                p_h,
                (p_h * (1.0 - p_h)).sqrt(),
                Self::effective_hazard(hazard),
            )
        })
    }

    /// Pricing-measure fold of one node coupon's increment onto its reset
    /// slice (flattened with tight stride `coupon.reset_step + 1`).
    pub(super) fn folded_increment_values(
        &self,
        coupon: &NodeCoupon,
        spread: &LatticeSpread,
    ) -> Result<Vec<f64>> {
        let dt = self.calibrated_dt()?;
        let reset = coupon.reset_step;
        let stride = coupon.payment_step + 1;

        // Node-dependent increment amounts from the forward-derivation
        // operator (raw rates, no OAS, no survival).
        let base_composed =
            calculate_floating_rate(coupon.base_index_rate, &coupon.params)?.as_f64();
        let increments: Vec<f64> = self
            .conditional_discount_factors(reset, coupon.payment_step)?
            .into_iter()
            .map(|df| {
                let node_forward = (1.0 / df - 1.0) / coupon.accrual;
                let delta_f = node_forward - coupon.base_discount_forward;
                let bumped =
                    calculate_floating_rate(coupon.base_index_rate + delta_f, &coupon.params)?
                        .as_f64();
                Ok(coupon.notional
                    * coupon.accrual
                    * coupon.timing_scale
                    * (bumped - base_composed))
            })
            .collect::<Result<_>>()?;

        // Roll a unit claim back on the joint lattice. The reset slice scales
        // it by the node's increment and leaves that interval's survival to
        // the valuator, which applies it to the whole continuation.
        let mut w = vec![1.0; stride * stride];
        let mut w_next = vec![0.0; stride * stride];
        let mut hazards = Vec::with_capacity(stride);
        for k in (reset..coupon.payment_step).rev() {
            let at_reset = k == reset;
            hazards.clear();
            hazards.extend(self.hazard_moves(k).map(|(p_h, sd_h, hazard)| {
                let survival = if at_reset { 1.0 } else { (-hazard * dt).exp() };
                (p_h, sd_h, survival)
            }));
            for (i, rate) in self.calibrated_rates[k].values().enumerate() {
                let (p_r, rho_sd_r) = self.rate_moves(rate);
                let mut df =
                    Compounding::Continuous.df_from_rate(rate + spread.shift(rate)?, dt)?;
                if at_reset {
                    df *= increments[i];
                }
                let up = &w[(i + 1) * stride..][..k + 2];
                let down = &w[i * stride..][..k + 2];
                let row = &mut w_next[i * stride..][..k + 1];
                for (j, (slot, &(p_h, sd_h, survival))) in row.iter_mut().zip(&hazards).enumerate()
                {
                    let (uu, ud, du, dd) = Self::joint_moves(p_r, p_h, rho_sd_r * sd_h);
                    let expected = uu * up[j + 1] + ud * up[j] + du * down[j + 1] + dd * down[j];
                    *slot = checked_node(survival * df * expected)?;
                }
            }
            std::mem::swap(&mut w, &mut w_next);
        }
        Ok((0..=reset)
            .flat_map(|i| &w[i * stride..][..=reset])
            .copied()
            .collect())
    }
}

impl RatesCreditTree {
    /// Price with node-dependent floating-coupon increments folded into
    /// continuation at their reset slices.
    ///
    /// # Arguments
    ///
    /// * `spread` - option-adjusted spread, added to each calibrated short
    ///   rate on its own compounding; the valuator receives each node's
    ///   continuous shift as [`NodeState::oas_bp`]
    /// * `valuator` - instrument value function driven by the induction
    /// * `node_coupons` - future floating-coupon increments to fold at
    ///   their reset slices
    ///
    /// # Errors
    ///
    /// Returns an error when the tree is uncalibrated, a descriptor violates
    /// its invariants (see [`NodeCoupon`]), or the valuator fails.
    pub fn price_with_node_coupons<V: TreeValuator>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<f64> {
        Ok(self
            .roll_back::<V, false>(spread, valuator, node_coupons)?
            .0)
    }

    /// Price as [`Self::price_with_node_coupons`] does and report how and when
    /// the instrument ends.
    ///
    /// The price is the same number. The outcomes follow the decision that
    /// prices each node, and default follows the tree's hazard, so the
    /// valuator must discount for survival over each step. The OAS moves the
    /// outcomes only through those decisions.
    ///
    /// # Arguments
    ///
    /// * `spread` - option-adjusted spread at which the exercise decisions are
    ///   taken, applied as in [`Self::price_with_node_coupons`]
    /// * `valuator` - instrument value function whose
    ///   [`claim_at_node`](TreeValuator::claim_at_node) reports its puts and
    ///   calls; one that reports none only defaults or matures
    /// * `node_coupons` - future floating-coupon increments to fold at
    ///   their reset slices
    ///
    /// # Errors
    ///
    /// Returns an error in the cases of [`Self::price_with_node_coupons`].
    pub fn price_with_outcomes<V: TreeValuator>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<(f64, ClaimOutcomes)> {
        self.roll_back::<V, true>(spread, valuator, node_coupons)
    }

    /// Backward induction. `OUTCOMES` is a compile-time switch, so ordinary
    /// pricing carries none of the work.
    fn roll_back<V: TreeValuator, const OUTCOMES: bool>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<(f64, ClaimOutcomes)> {
        let steps = self.config.steps;
        let dt = self.calibrated_dt()?;

        let mut folded_by_step: Vec<Option<Vec<f64>>> = vec![None; steps];
        for coupon in node_coupons {
            coupon.validate(steps)?;
            let folded = self.folded_increment_values(coupon, &spread)?;
            match &mut folded_by_step[coupon.reset_step] {
                Some(existing) => {
                    for (slot, add) in existing.iter_mut().zip(folded) {
                        *slot = checked_node(*slot + add)?;
                    }
                }
                slot @ None => *slot = Some(folded),
            }
        }

        let max_nodes = steps + 1;
        let mut curr_values: Vec<f64> = vec![0.0; max_nodes * max_nodes];
        let mut next_values: Vec<f64> = vec![0.0; max_nodes * max_nodes];
        // One level, overwritten in place: a node reads only itself and nodes
        // after it, which still hold the next level.
        let mut outcomes = if OUTCOMES {
            vec![ClaimOutcomes::matured(); max_nodes * max_nodes]
        } else {
            Vec::new()
        };

        let mut trace = TreeRecorder::new("rates_credit", steps, |k| (k + 1).saturating_pow(2));
        let mut terminal_capture = trace.as_mut().filter(|rec| rec.includes(steps));
        for (index, value) in curr_values.iter_mut().enumerate() {
            let rate = self.calibrated_rates[steps].value_unchecked(index / max_nodes);
            let claim = valuator.claim_at_maturity(&NodeState {
                step: steps,
                oas_bp: spread.shift(rate)? * 10_000.0,
                ..NodeState::default()
            })?;
            *value = checked_node(claim.value())?;
            if OUTCOMES {
                outcomes[index] = outcomes[index].exercised(&claim, self.calibration_times[steps]);
            }
            if let Some(rec) = terminal_capture.as_mut() {
                let hazard = self.calibrated_hazards[steps].value_unchecked(index % max_nodes);
                let mut node = TreeNode {
                    step: steps,
                    index,
                    time: self.calibration_times[steps],
                    short_rate: Some(rate),
                    hazard_rate: Some(Self::effective_hazard(hazard)),
                    value: Some(*value),
                    ..TreeNode::default()
                };
                node.set_terminal_claim(claim);
                rec.node(node);
            }
        }

        let mut hazards = Vec::with_capacity(max_nodes);
        let no_coupon = vec![0.0; max_nodes];
        for k in (0..steps).rev() {
            let width = k + 1;
            let mut level = trace.as_mut().filter(|rec| rec.includes(k));
            hazards.clear();
            hazards.extend(self.hazard_moves(k));

            for (i, rate) in self.calibrated_rates[k].values().enumerate() {
                let (p_r, rho_sd_r) = self.rate_moves(rate);
                let shift = spread.shift(rate)?;
                let df = Compounding::Continuous.df_from_rate(rate + shift, dt)?;

                let up = &curr_values[(i + 1) * max_nodes..][..width + 1];
                let down = &curr_values[i * max_nodes..][..width + 1];
                let coupons = folded_by_step[k]
                    .as_ref()
                    .map_or(&no_coupon[..width], |folded| &folded[i * width..][..width]);
                let row = &mut next_values[i * max_nodes..][..width];
                for (j, ((slot, &(p_h, sd_h, hazard)), &coupon)) in
                    row.iter_mut().zip(&hazards).zip(coupons).enumerate()
                {
                    let moves = Self::joint_moves(p_r, p_h, rho_sd_r * sd_h);
                    let (uu, ud, du, dd) = moves;
                    let expected = uu * up[j + 1] + ud * up[j] + du * down[j + 1] + dd * down[j];
                    let state = NodeState {
                        step: k,
                        oas_bp: shift * 10_000.0,
                        interest_rate: Some(rate),
                        hazard_rate: Some(hazard),
                        df: Some(df),
                    };
                    let continuation = checked_node(df * expected + coupon)?;
                    let claim = valuator.claim_at_node(&state, continuation, dt)?;
                    *slot = checked_node(claim.value())?;
                    if OUTCOMES {
                        let low = i * max_nodes + j;
                        let high = low + max_nodes;
                        let held = ClaimOutcomes::held(
                            [
                                (uu, outcomes[high + 1]),
                                (ud, outcomes[high]),
                                (du, outcomes[low + 1]),
                                (dd, outcomes[low]),
                            ],
                            hazard,
                            dt,
                        );
                        outcomes[low] = held.exercised(&claim, self.calibration_times[k]);
                    }
                    if let Some(rec) = level.as_mut() {
                        let mut node = TreeNode {
                            step: k,
                            index: i * width + j,
                            time: self.calibration_times[k],
                            short_rate: Some(rate),
                            hazard_rate: Some(hazard),
                            discount_factor: Some(df),
                            survival_probability: Some((-hazard * dt).exp()),
                            value: Some(*slot),
                            ..TreeNode::default()
                        };
                        node.set_claim(claim);
                        rec.node(node);
                        record_branches(rec, k, i, j, moves);
                    }
                }
            }
            std::mem::swap(&mut curr_values, &mut next_values);
        }

        if let Some(mut rec) = trace {
            rec.set_root(curr_values[0]);
            rec.publish();
        }
        Ok((
            curr_values[0],
            outcomes.first().copied().unwrap_or_default(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};

    #[test]
    fn capture_joint_branches_preserves_saturated_marginals() -> Result<()> {
        let request = CaptureRequest {
            tree: Some(TreeWindow::default()),
            paths: None,
        };
        let p_rate = 0.445;
        let p_hazard = 1.0;
        let residual = 1.0 - p_rate - p_hazard + p_rate;
        assert!(residual < 0.0);
        for dd in [residual, -1e-9] {
            let (_, capture) = with_capture(Some(&request), || -> Result<()> {
                let mut rec =
                    TreeRecorder::new("rates_credit_factors", 1, |step| (step + 1).pow(2))
                        .expect("valid window");
                rec.node(TreeNode::default());
                for index in 0..4 {
                    rec.node(TreeNode {
                        step: 1,
                        index,
                        time: 1.0,
                        ..TreeNode::default()
                    });
                }
                record_branches(&mut rec, 0, 0, 0, (p_rate, 0.0, p_hazard - p_rate, dd));
                rec.publish();
                Ok(())
            })?;
            let capture = capture.expect("requested capture");
            if dd == residual {
                let tree = capture.tree.expect("saturated hazard is admissible");
                let weights: Vec<_> = tree.edges.iter().map(|e| e.probability).collect();
                assert_eq!(weights, [0.0, 1.0 - p_rate, 0.0, p_rate]);
            } else {
                assert!(capture.error.is_some());
                assert!(capture.tree.is_none());
            }
        }
        Ok(())
    }
}
