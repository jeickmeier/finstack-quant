use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use super::{ShortRateTree, TreeCalibrationResult};
use crate::trees::tree_framework::{tree_df, tree_rate_from_df};

impl ShortRateTree {
    /// Calibrate Ho-Lee model parameters.
    ///
    /// Ho-Lee does **not** support mean reversion because the rate-dependent
    /// drift `κ·r` breaks lattice recombination. Use
    /// [`HullWhiteTree`](crate::trees::hull_white_tree::HullWhiteTree) for mean-reverting
    /// normal short-rate models.
    ///
    /// Negative short rates are a correct and expected feature of Ho-Lee and
    /// are not treated as errors.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `mean_reversion` is non-zero, or if an
    /// extreme volatility drives the lattice to a pathologically extreme node
    /// discount factor (a numerically degenerate tree unfit for pricing).
    pub(super) fn calibrate_ho_lee(
        &mut self,
        rates: &mut [Vec<f64>],
        target_dfs: &[f64],
        dt: f64,
    ) -> Result<()> {
        if self.config.mean_reversion.abs() > 1e-12 {
            return Err(Error::Validation(
                "Ho-Lee model does not support mean reversion (breaks lattice recombination); \
                 use HullWhiteTree for mean-reverting normal short-rate models"
                    .into(),
            ));
        }

        const MAX_NODE_DISCOUNT_FACTOR: f64 = 1.0e6;
        const MIN_NODE_DISCOUNT_FACTOR: f64 = 1.0e-30;

        let sigma = self.config.volatility;
        let comp = self.config.compounding;
        let steps = self.config.steps;
        let step_move = sigma * dt.sqrt();

        let t1 = self.time_steps[1];
        let r0 = tree_rate_from_df(comp, target_dfs[1], t1);
        rates[0] = vec![r0];

        let mut curr_q = vec![0.0_f64; steps + 2];
        let mut next_q = vec![0.0_f64; steps + 2];
        curr_q[0] = 1.0;

        let mut max_error_bp = 0.0_f64;
        let mut max_error_step = 0_usize;

        for step in 0..steps {
            let next_nodes = step + 2;
            next_q[..next_nodes].fill(0.0);
            let mut next_rates = vec![0.0_f64; next_nodes];

            for (i, &current_rate) in rates[step].iter().enumerate() {
                let q = curr_q[i];
                let df = tree_df(comp, current_rate, dt);
                if !(MIN_NODE_DISCOUNT_FACTOR..=MAX_NODE_DISCOUNT_FACTOR).contains(&df) {
                    return Err(Error::Validation(format!(
                        "Ho-Lee calibration produced a pathologically extreme \
                         node discount factor {df:.3e} at step {step}, \
                         node {i} (short rate {current_rate:.4}): the lattice is \
                         numerically degenerate and unfit for pricing. Reduce \
                         the volatility, the step count, or the maturity."
                    )));
                }

                let contrib = q * df * 0.5;
                next_rates[i + 1] = current_rate + step_move;
                next_q[i + 1] += contrib;
                next_rates[i] = current_rate - step_move;
                next_q[i] += contrib;
            }

            let next_slice = &next_q[..next_nodes];
            let model_df: f64 = next_slice.iter().sum();
            let target_df = target_dfs[step + 1];
            let err = ((model_df - target_df) / target_df).abs() * 10_000.0;
            if !err.is_finite() {
                return Err(Error::Validation(format!(
                    "Ho-Lee calibration produced a non-finite repricing error at step {step}"
                )));
            }
            if err > max_error_bp {
                max_error_bp = err;
                max_error_step = step;
            }

            let theta = if step + 2 < self.time_steps.len() {
                let p_target = target_dfs[step + 2];
                let (p_model_base, p_model_base_cont) = if comp == Compounding::Continuous {
                    let mut acc = 0.0;
                    for (j, &q_next) in next_slice.iter().enumerate() {
                        acc += q_next * (-next_rates[j] * dt).exp();
                    }
                    (acc, acc)
                } else {
                    let mut p_base = 0.0;
                    let mut p_cont = 0.0;
                    for (j, &q_next) in next_slice.iter().enumerate() {
                        let r_base = next_rates[j];
                        p_base += q_next * tree_df(comp, r_base, dt);
                        p_cont += q_next * (-r_base * dt).exp();
                    }
                    (p_base, p_cont)
                };

                if p_model_base.is_finite()
                    && p_model_base > 0.0
                    && p_model_base_cont.is_finite()
                    && p_model_base_cont > 0.0
                    && p_target.is_finite()
                    && p_target > 0.0
                {
                    let theta_cont = (p_model_base_cont.ln() - p_target.ln()) / dt;
                    if comp == Compounding::Continuous {
                        theta_cont
                    } else {
                        let objective = |theta: f64| -> f64 {
                            let mut p_model = 0.0;
                            for (j, &q_next) in next_slice.iter().enumerate() {
                                p_model += q_next * tree_df(comp, next_rates[j] + theta, dt);
                            }
                            p_model - p_target
                        };
                        let bound = 10.0_f64.max(theta_cont.abs() * 10.0);
                        let half_width = (0.1 * theta_cont.abs()).max(0.01);
                        match BrentSolver::new(1e-12, 100).and_then(|solver| {
                            solver.solve(
                                |t| Ok(objective(t)),
                                theta_cont,
                                -bound,
                                bound,
                                half_width,
                                20,
                            )
                        }) {
                            Ok(t) => t,
                            Err(e) => {
                                return Err(Error::Validation(format!(
                                    "Ho-Lee calibration: failed to solve drift theta at \
                                     step {step} under {comp:?} compounding: {e}"
                                )));
                            }
                        }
                    }
                } else {
                    return Err(Error::Validation(format!(
                        "Ho-Lee calibration requires finite positive model and target discount factors at step {step}: model={p_model_base}, continuous_model={p_model_base_cont}, target={p_target}"
                    )));
                }
            } else {
                0.0
            };

            if theta != 0.0 {
                for r in &mut next_rates {
                    *r += theta;
                }
            }

            rates[step + 1] = next_rates;
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        // Check terminal row discount factors against the pathological window.
        for (node, &rate) in rates[steps].iter().enumerate() {
            let node_df = tree_df(comp, rate, dt);
            if !(MIN_NODE_DISCOUNT_FACTOR..=MAX_NODE_DISCOUNT_FACTOR).contains(&node_df) {
                return Err(Error::Validation(format!(
                    "Ho-Lee calibration produced a pathologically extreme \
                     node discount factor {node_df:.3e} at step {steps}, \
                     node {node} (short rate {rate:.4}): the lattice is \
                     numerically degenerate and unfit for pricing. Reduce \
                     the volatility, the step count, or the maturity."
                )));
            }
        }

        if max_error_bp > self.config.curve_fit_tolerance_bp {
            return Err(Error::Validation(format!(
                "Ho-Lee calibration did not reprice the discount curve: max error {max_error_bp:.4} bp at step {max_error_step}, tolerance {:.4} bp",
                self.config.curve_fit_tolerance_bp
            )));
        }

        self.calibration_quality = Some(TreeCalibrationResult {
            max_error_bp,
            max_error_step,
        });

        Ok(())
    }
}
