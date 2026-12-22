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

    /// Pricing-measure fold of one node coupon's increment onto its reset
    /// slice (flattened with tight stride `coupon.reset_step + 1`).
    pub(super) fn folded_increment_values(
        &self,
        coupon: &NodeCoupon,
        spread: &LatticeSpread,
    ) -> Result<Vec<f64>> {
        let dt = self.calibrated_dt()?;
        let n = coupon.reset_step;
        let m = coupon.payment_step;
        let stride = m + 1;
        let rho = self.config.correlation;
        let rate_scale = self.rate_prob_scale;
        let hazard_scale = self.hazard_prob_scale;

        // Node-dependent increment amounts from the forward-derivation
        // operator (raw rates, no OAS, no survival).
        let p_rf = self.conditional_discount_factors(n, m)?;
        let base_composed = calculate_floating_rate(coupon.base_index_rate, &coupon.params);
        let mut delta_amounts = vec![0.0; n + 1];
        for (i, slot) in delta_amounts.iter_mut().enumerate() {
            let node_forward = (1.0 / p_rf[i] - 1.0) / coupon.accrual;
            let delta_f = node_forward - coupon.base_discount_forward;
            let bumped = calculate_floating_rate(coupon.base_index_rate + delta_f, &coupon.params);
            *slot =
                coupon.notional * coupon.accrual * coupon.timing_scale * (bumped - base_composed);
        }

        // Unit-claim roll-back on the joint lattice with tight stride `m + 1`.
        let mut w = vec![1.0; stride * stride];
        let mut w_next = vec![0.0; stride * stride];
        let mut p_h_buf = vec![0.0; stride];
        let mut sqrt_var_h_buf = vec![0.0; stride];
        let mut p_surv_buf = vec![0.0; stride];

        for k in (n + 1..m).rev() {
            let haz_row = self.calibrated_hazards[k];
            for j in 0..=k {
                let h = haz_row.value_unchecked(j);
                let p_h = Self::up_prob_from_scale(h, self.hazard_ref, hazard_scale);
                p_h_buf[j] = p_h;
                sqrt_var_h_buf[j] = if rho == 0.0 {
                    0.0
                } else {
                    (p_h * (1.0 - p_h)).sqrt()
                };
                p_surv_buf[j] = (-Self::effective_hazard(h) * dt).exp();
            }

            let rate_row = self.calibrated_rates[k];
            for i in 0..=k {
                let r = rate_row.value_unchecked(i);
                let p_r = Self::up_prob_from_scale(r, self.rate_ref, rate_scale);
                let rho_sqrt_r = if rho == 0.0 {
                    0.0
                } else {
                    rho * (p_r * (1.0 - p_r)).sqrt()
                };
                let df = Compounding::Continuous.df_from_rate(r + spread.shift(r)?, dt)?;
                let w_up = &w[(i + 1) * stride..(i + 1) * stride + k + 2];
                let w_dn = &w[i * stride..i * stride + k + 2];
                let dst = &mut w_next[i * stride..i * stride + k + 1];

                for j in 0..=k {
                    let p_h = p_h_buf[j];
                    let a_target = if rho == 0.0 {
                        p_r * p_h
                    } else {
                        p_r * p_h + rho_sqrt_r * sqrt_var_h_buf[j]
                    };
                    let a_hi = p_r.min(p_h);
                    let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
                    let a = a_target.max(a_lo).min(a_hi);
                    let expectation = a * w_up[j + 1]
                        + (p_r - a) * w_up[j]
                        + (p_h - a) * w_dn[j + 1]
                        + (1.0 - p_r - p_h + a) * w_dn[j];
                    dst[j] = checked_node(p_surv_buf[j] * df * expectation)?;
                }
            }
            std::mem::swap(&mut w, &mut w_next);
        }

        // Assemble at the reset slice with tight stride `n + 1`.
        let reset_stride = n + 1;
        let haz_row_n = self.calibrated_hazards[n];
        for j in 0..=n {
            let h = haz_row_n.value_unchecked(j);
            let p_h = Self::up_prob_from_scale(h, self.hazard_ref, hazard_scale);
            p_h_buf[j] = p_h;
            sqrt_var_h_buf[j] = if rho == 0.0 {
                0.0
            } else {
                (p_h * (1.0 - p_h)).sqrt()
            };
        }

        let mut folded = vec![0.0; reset_stride * reset_stride];
        let rate_row_n = self.calibrated_rates[n];
        for (i, &delta) in delta_amounts.iter().enumerate() {
            let r = rate_row_n.value_unchecked(i);
            let p_r = Self::up_prob_from_scale(r, self.rate_ref, rate_scale);
            let rho_sqrt_r = if rho == 0.0 {
                0.0
            } else {
                rho * (p_r * (1.0 - p_r)).sqrt()
            };
            let delta_df =
                delta * Compounding::Continuous.df_from_rate(r + spread.shift(r)?, dt)?;
            let w_up = &w[(i + 1) * stride..(i + 1) * stride + n + 2];
            let w_dn = &w[i * stride..i * stride + n + 2];
            let dst = &mut folded[i * reset_stride..(i + 1) * reset_stride];

            for j in 0..=n {
                let p_h = p_h_buf[j];
                let a_target = if rho == 0.0 {
                    p_r * p_h
                } else {
                    p_r * p_h + rho_sqrt_r * sqrt_var_h_buf[j]
                };
                let a_hi = p_r.min(p_h);
                let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
                let a = a_target.max(a_lo).min(a_hi);
                let expectation = a * w_up[j + 1]
                    + (p_r - a) * w_up[j]
                    + (p_h - a) * w_dn[j + 1]
                    + (1.0 - p_r - p_h + a) * w_dn[j];
                dst[j] = checked_node(delta_df * expectation)?;
            }
        }
        Ok(folded)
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
        let rho = self.config.correlation;
        let rate_scale = self.rate_prob_scale;
        let hazard_scale = self.hazard_prob_scale;

        let folded_by_step: Vec<Option<Vec<f64>>> = if node_coupons.is_empty() {
            Vec::new()
        } else {
            let mut by_step: Vec<Option<Vec<f64>>> = vec![None; steps];
            for coupon in node_coupons {
                coupon.validate(steps)?;
                let folded = self.folded_increment_values(coupon, &spread)?;
                match &mut by_step[coupon.reset_step] {
                    Some(existing) => {
                        for (slot, add) in existing.iter_mut().zip(folded.iter()) {
                            *slot = checked_node(*slot + add)?;
                        }
                    }
                    slot @ None => *slot = Some(folded),
                }
            }
            by_step
        };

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
        let mut haz_nodes = vec![(0.0_f64, 0.0_f64, 0.0_f64); max_nodes];

        for k in (0..steps).rev() {
            let haz_row = self.calibrated_hazards[k];
            for (j, slot) in haz_nodes[..=k].iter_mut().enumerate() {
                let h_t = haz_row.value_unchecked(j);
                let p_h = Self::up_prob_from_scale(h_t, self.hazard_ref, hazard_scale);
                let sqrt_var_h = if rho == 0.0 {
                    0.0
                } else {
                    (p_h * (1.0 - p_h)).sqrt()
                };
                *slot = (p_h, sqrt_var_h, Self::effective_hazard(h_t));
            }

            let folded_slice = folded_by_step.get(k).and_then(Option::as_deref);
            let folded_stride = k + 1;
            let rate_row = self.calibrated_rates[k];

            for i in 0..=k {
                let r_t = rate_row.value_unchecked(i);
                let p_r = Self::up_prob_from_scale(r_t, self.rate_ref, rate_scale);
                let rho_sqrt_r = if rho == 0.0 {
                    0.0
                } else {
                    rho * (p_r * (1.0 - p_r)).sqrt()
                };
                let shift = spread.shift(r_t)?;
                let df = Compounding::Continuous.df_from_rate(r_t + shift, dt)?;

                let row_up = &curr_values[(i + 1) * max_nodes..(i + 1) * max_nodes + k + 2];
                let row_dn = &curr_values[i * max_nodes..i * max_nodes + k + 2];
                let dst = &mut next_values[i * max_nodes..i * max_nodes + k + 1];
                let folded_row =
                    folded_slice.map(|f| &f[i * folded_stride..(i + 1) * folded_stride]);

                let one_minus_pr = 1.0 - p_r;
                let mut level = trace.as_mut().filter(|rec| rec.includes(k));
                let mut resolve = |j: usize,
                                   h_eff: f64,
                                   cont: f64,
                                   a: f64,
                                   p_h: f64|
                 -> Result<f64> {
                    let state = NodeState {
                        step: k,
                        oas_bp: shift * 10_000.0,
                        interest_rate: Some(r_t),
                        hazard_rate: Some(h_eff),
                        df: Some(df),
                    };
                    let cont = checked_node(cont)?;
                    if !OUTCOMES && level.is_none() {
                        return checked_node(valuator.value_at_node(&state, cont, dt)?);
                    }
                    let claim = valuator.claim_at_node(&state, cont, dt)?;
                    let value = checked_node(claim.value())?;
                    if OUTCOMES {
                        let low = i * max_nodes + j;
                        let high = low + max_nodes;
                        let held = ClaimOutcomes::held(
                            [
                                (a, outcomes[high + 1]),
                                (p_r - a, outcomes[high]),
                                (p_h - a, outcomes[low + 1]),
                                (one_minus_pr - p_h + a, outcomes[low]),
                            ],
                            h_eff,
                            dt,
                        );
                        outcomes[low] = held.exercised(&claim, self.calibration_times[k]);
                    }
                    let Some(rec) = level.as_mut() else {
                        return Ok(value);
                    };
                    let mut node = TreeNode {
                        step: k,
                        index: i * (k + 1) + j,
                        time: self.calibration_times[k],
                        short_rate: Some(r_t),
                        hazard_rate: Some(h_eff),
                        discount_factor: Some(df),
                        survival_probability: Some((-h_eff * dt).exp()),
                        value: Some(value),
                        ..TreeNode::default()
                    };
                    node.set_claim(claim);
                    rec.node(node);
                    record_branches(rec, k, i, j, (a, p_r - a, p_h - a, one_minus_pr - p_h + a));
                    Ok(value)
                };
                if let Some(f) = folded_row {
                    for (
                        j,
                        ((((dst_val, &(p_h, sqrt_var_h, h_eff)), up_pair), dn_pair), &fold_val),
                    ) in dst
                        .iter_mut()
                        .zip(&haz_nodes[..=k])
                        .zip(row_up.windows(2))
                        .zip(row_dn.windows(2))
                        .zip(f)
                        .enumerate()
                    {
                        let a_target = p_r * p_h + rho_sqrt_r * sqrt_var_h;
                        let a_hi = p_r.min(p_h);
                        let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
                        let a = a_target.max(a_lo).min(a_hi);
                        let cont = df
                            * (a * up_pair[1]
                                + (p_r - a) * up_pair[0]
                                + (p_h - a) * dn_pair[1]
                                + (one_minus_pr - p_h + a) * dn_pair[0])
                            + fold_val;
                        *dst_val = resolve(j, h_eff, cont, a, p_h)?;
                    }
                } else {
                    for (j, (((dst_val, &(p_h, sqrt_var_h, h_eff)), up_pair), dn_pair)) in dst
                        .iter_mut()
                        .zip(&haz_nodes[..=k])
                        .zip(row_up.windows(2))
                        .zip(row_dn.windows(2))
                        .enumerate()
                    {
                        let a_target = p_r * p_h + rho_sqrt_r * sqrt_var_h;
                        let a_hi = p_r.min(p_h);
                        let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
                        let a = a_target.max(a_lo).min(a_hi);
                        let cont = df
                            * (a * up_pair[1]
                                + (p_r - a) * up_pair[0]
                                + (p_h - a) * dn_pair[1]
                                + (one_minus_pr - p_h + a) * dn_pair[0]);
                        *dst_val = resolve(j, h_eff, cont, a, p_h)?;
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
