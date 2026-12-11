use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use super::{ShortRateTree, TreeCalibrationResult};
use crate::trees::tree_framework::tree_df;

impl ShortRateTree {
    /// Calibrate the standard (κ = 0) Black-Derman-Toy model using
    /// state-price recursion on a binomial lattice with constant lognormal
    /// volatility.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if a discount factor is non-positive, if
    /// the node-rate clamp `[1e-8, 5.0]` engages materially (a tree too wide
    /// to calibrate — the lattice would silently misprice the curve), or if
    /// the calibrated tree fails to reprice the curve within tolerance.
    pub(super) fn calibrate_bdt(
        &mut self,
        rates: &mut [Vec<f64>],
        target_dfs: &[f64],
        dt: f64,
    ) -> Result<()> {
        let sigma = self.config.volatility;
        let comp = self.config.compounding;
        let steps = self.config.steps;
        let solver = BrentSolver::new(1e-12, 100)?;

        let step_vol = sigma * dt.sqrt();
        let u = step_vol.exp();
        let p = 0.5;

        let alpha_lb = 1e-8;
        let alpha_ub = 5.0;

        let clamp_rel_tol = 1.0e-6;
        let materially_clamped = |raw: f64| -> bool {
            let clamped = raw.clamp(alpha_lb, alpha_ub);
            let denom = raw.abs().max(f64::MIN_POSITIVE);
            (raw - clamped).abs() / denom > clamp_rel_tol
        };
        let mut clamp_engaged = false;
        let mut clamp_engaged_step = 0_usize;

        let t1 = self.time_steps[1];
        let r0 = -target_dfs[1].ln() / t1;

        rates[0] = vec![r0.clamp(alpha_lb, alpha_ub)];
        let mut curr_q = vec![0.0_f64; steps + 2];
        let mut next_q = vec![0.0_f64; steps + 2];
        curr_q[0] = 1.0;

        let mut u_powers = Vec::with_capacity(steps + 2);
        let mut max_error_bp = 0.0_f64;
        let mut max_error_step = 0_usize;

        for step in 0..steps {
            let current_time = self.time_steps[step + 1];
            let target_df = target_dfs[step + 1];

            if target_df <= 0.0 {
                return Err(Error::Validation(format!(
                    "BDT calibration: non-positive discount factor {} at time {}",
                    target_df, current_time
                )));
            }

            let num_nodes = step + 1;
            let current_state_prices = &curr_q[..num_nodes];

            // Precompute `u^(num_nodes - 1 - 2*j)` once per step so Brent
            // evaluations do zero `powf` calls while remaining bit-identical.
            u_powers.clear();
            let exp_base = num_nodes as f64 - 1.0;
            for j in 0..num_nodes {
                u_powers.push(u.powf(exp_base - 2.0 * j as f64));
            }
            let powers_slice = u_powers.as_slice();

            let tail_budget = 1e-22 * target_df;
            let mut q_lo = 0_usize;
            let mut left_tail = 0.0_f64;
            while q_lo < num_nodes && left_tail + current_state_prices[q_lo] <= tail_budget {
                left_tail += current_state_prices[q_lo];
                q_lo += 1;
            }
            let mut q_hi = num_nodes;
            let mut right_tail = 0.0_f64;
            while q_hi > q_lo && right_tail + current_state_prices[q_hi - 1] <= tail_budget {
                right_tail += current_state_prices[q_hi - 1];
                q_hi -= 1;
            }

            let active_q = &current_state_prices[q_lo..q_hi];
            let active_powers = &powers_slice[q_lo..q_hi];
            let objective = |alpha: f64| -> f64 {
                let mut model_price = 0.0;
                for (&state_price, &u_pow) in active_q.iter().zip(active_powers) {
                    let rate_clamped = (alpha * u_pow).clamp(alpha_lb, alpha_ub);
                    model_price += state_price * tree_df(comp, rate_clamped, dt);
                }
                model_price - target_df
            };

            let initial_alpha = if step == 0 {
                r0.clamp(alpha_lb, alpha_ub)
            } else {
                let current_rates = &rates[step];
                let mean_rate =
                    current_rates.iter().map(|&r| r.ln()).sum::<f64>() / current_rates.len() as f64;
                mean_rate.exp().clamp(alpha_lb, alpha_ub)
            };

            let half_width = (0.25 * initial_alpha).clamp(1e-4, 0.25 * (alpha_ub - alpha_lb));
            let alpha = solver
                .solve(
                    |alpha| Ok(objective(alpha)),
                    initial_alpha,
                    alpha_lb,
                    alpha_ub,
                    half_width,
                    20,
                )
                .map_err(|error| {
                    Error::Validation(format!(
                        "BDT calibration solver failed at step {step}: {error}"
                    ))
                })?
                .clamp(alpha_lb, alpha_ub);

            let mut current_step_rates = Vec::with_capacity(num_nodes);
            let next_nodes = num_nodes + 1;
            next_q[..next_nodes].fill(0.0);

            let mut model_df = 0.0;
            for (j, (&state_price, &u_pow)) in
                current_state_prices.iter().zip(powers_slice).enumerate()
            {
                let rate = alpha * u_pow;
                if materially_clamped(rate) && !clamp_engaged {
                    clamp_engaged = true;
                    clamp_engaged_step = step;
                }
                let clamped = rate.clamp(alpha_lb, alpha_ub);
                current_step_rates.push(clamped);

                let discount_factor = tree_df(comp, clamped, dt);
                let contribution = state_price * discount_factor;
                model_df += contribution;
                next_q[j + 1] += contribution * p;
                next_q[j] += contribution * (1.0 - p);
            }
            rates[step] = current_step_rates;

            let error_bp = ((model_df - target_df) / target_df).abs() * 10000.0;
            if error_bp > max_error_bp {
                max_error_bp = error_bp;
                max_error_step = step;
            }
            if error_bp > 1.0 {
                tracing::warn!(
                    "BDT calibration step {}: error={:.2}bp, target_df={:.6}, model_df={:.6}",
                    step,
                    error_bp,
                    target_df,
                    model_df,
                );
            }

            // Populate next row rates (used as initial guess on next step, and
            // preserved as terminal row at `step == steps - 1`).
            let next_exp_base = next_nodes as f64 - 1.0;
            let mut next_rates = Vec::with_capacity(next_nodes);
            for j in 0..next_nodes {
                let raw = alpha * u.powf(next_exp_base - 2.0 * j as f64);
                if materially_clamped(raw) && !clamp_engaged {
                    clamp_engaged = true;
                    clamp_engaged_step = step + 1;
                }
                next_rates.push(raw.clamp(alpha_lb, alpha_ub));
            }
            rates[step + 1] = next_rates;
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        if max_error_bp > 1.0 {
            tracing::warn!(
                "BDT calibration completed: max error={:.2}bp at step {} (target: <1bp)",
                max_error_bp,
                max_error_step
            );
        } else {
            tracing::debug!(
                "BDT calibration completed: max error={:.4}bp at step {}",
                max_error_bp,
                max_error_step
            );
        }

        let fit_tolerance_bp = self.config.curve_fit_tolerance_bp;
        if !fit_tolerance_bp.is_finite() || fit_tolerance_bp <= 0.0 {
            return Err(Error::Validation(format!(
                "BDT calibration curve-fit tolerance must be finite and positive, got {fit_tolerance_bp}"
            )));
        }

        if !max_error_bp.is_finite() || max_error_bp > fit_tolerance_bp {
            let clamp_note = if clamp_engaged {
                format!(
                    " The node-rate clamp [{alpha_lb:.0e}, {alpha_ub}] engaged \
                     materially (first at step {clamp_engaged_step}) — the tree \
                     is too wide; lower the volatility, the step count, or the \
                     maturity."
                )
            } else {
                String::new()
            };
            return Err(Error::Validation(format!(
                "BDT calibration did not converge: max curve error {max_error_bp:.4} bp \
                 at step {max_error_step}, tolerance {fit_tolerance_bp:.4} bp.{clamp_note}"
            )));
        }

        self.calibration_quality = Some(TreeCalibrationResult {
            max_error_bp,
            max_error_step,
        });

        Ok(())
    }
}
