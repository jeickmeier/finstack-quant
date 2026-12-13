//! Backward induction with node coupons.

use super::super::tree_framework::{NodeState, TreeValuator, checked_node, tree_oas_rate};
use finstack_quant_cashflows::builder::calculate_floating_rate;
use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;

use super::*;

impl RatesCreditTree {
    /// Pricing-measure fold of one node coupon's increment onto its reset
    /// slice (flattened with tight stride `coupon.reset_step + 1`).
    pub(super) fn folded_increment_values(
        &self,
        coupon: &NodeCoupon,
        oas_decimal: f64,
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
                let df = Compounding::Continuous.df_from_rate(r + oas_decimal, dt)?;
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
            let delta_df = delta * Compounding::Continuous.df_from_rate(r + oas_decimal, dt)?;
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
    /// * `oas_bp` - option-adjusted spread in basis points, continuously
    ///   compounded; applied as a parallel shift to the calibrated short
    ///   rates and passed to the valuator as [`NodeState::oas_bp`]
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
        oas_bp: f64,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<f64> {
        let steps = self.config.steps;
        let dt = self.calibrated_dt()?;
        let oas_decimal = tree_oas_rate(oas_bp, Compounding::Continuous)?;
        let rho = self.config.correlation;
        let rate_scale = self.rate_prob_scale;
        let hazard_scale = self.hazard_prob_scale;

        let folded_by_step: Vec<Option<Vec<f64>>> = if node_coupons.is_empty() {
            Vec::new()
        } else {
            let mut by_step: Vec<Option<Vec<f64>>> = vec![None; steps];
            for coupon in node_coupons {
                coupon.validate(steps)?;
                let folded = self.folded_increment_values(coupon, oas_decimal)?;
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

        let terminal_state = NodeState {
            step: steps,
            oas_bp,
            ..NodeState::default()
        };
        for slot in &mut curr_values {
            *slot = checked_node(valuator.value_at_maturity(&terminal_state)?)?;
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
                let df = Compounding::Continuous.df_from_rate(r_t + oas_decimal, dt)?;

                let row_up = &curr_values[(i + 1) * max_nodes..(i + 1) * max_nodes + k + 2];
                let row_dn = &curr_values[i * max_nodes..i * max_nodes + k + 2];
                let dst = &mut next_values[i * max_nodes..i * max_nodes + k + 1];
                let folded_row =
                    folded_slice.map(|f| &f[i * folded_stride..(i + 1) * folded_stride]);

                let one_minus_pr = 1.0 - p_r;
                if let Some(f) = folded_row {
                    for ((((dst_val, &(p_h, sqrt_var_h, h_eff)), up_pair), dn_pair), &fold_val) in
                        dst.iter_mut()
                            .zip(&haz_nodes[..=k])
                            .zip(row_up.windows(2))
                            .zip(row_dn.windows(2))
                            .zip(f)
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
                        let state = NodeState {
                            step: k,
                            oas_bp,
                            interest_rate: Some(r_t),
                            hazard_rate: Some(h_eff),
                            df: Some(df),
                        };
                        *dst_val = checked_node(valuator.value_at_node(
                            &state,
                            checked_node(cont)?,
                            dt,
                        )?)?;
                    }
                } else {
                    for (((dst_val, &(p_h, sqrt_var_h, h_eff)), up_pair), dn_pair) in dst
                        .iter_mut()
                        .zip(&haz_nodes[..=k])
                        .zip(row_up.windows(2))
                        .zip(row_dn.windows(2))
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
                        let state = NodeState {
                            step: k,
                            oas_bp,
                            interest_rate: Some(r_t),
                            hazard_rate: Some(h_eff),
                            df: Some(df),
                        };
                        *dst_val = checked_node(valuator.value_at_node(
                            &state,
                            checked_node(cont)?,
                            dt,
                        )?)?;
                    }
                }
            }
            std::mem::swap(&mut curr_values, &mut next_values);
        }

        Ok(curr_values[0])
    }
}
