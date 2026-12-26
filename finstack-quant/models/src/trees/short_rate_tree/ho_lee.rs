use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use super::{ShortRateTree, TreeCalibrationResult};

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

        let comp = self.config.compounding;
        let steps = self.config.steps;
        let step_move = self.config.volatility * dt.sqrt();
        let node_df = |step: usize, node: usize, rate: f64| -> Result<f64> {
            let df = comp.df_from_rate(rate, dt)?;
            if (1.0e-30..=1.0e6).contains(&df) {
                return Ok(df);
            }
            Err(Error::Validation(format!(
                "Ho-Lee calibration produced a pathologically extreme node discount \
                 factor {df:.3e} at step {step}, node {node} (short rate {rate:.4}): the \
                 lattice is numerically degenerate and unfit for pricing. Reduce the \
                 volatility, the step count, or the maturity."
            )))
        };

        rates[0] = vec![comp.rate_from_df(target_dfs[1], self.time_steps[1])?];
        let mut curr_q = vec![0.0_f64; steps + 2];
        let mut next_q = vec![0.0_f64; steps + 2];
        curr_q[0] = 1.0;
        let mut fit = TreeCalibrationResult::default();

        for step in 0..steps {
            let next_nodes = step + 2;
            next_q[..next_nodes].fill(0.0);
            let mut next_rates = vec![0.0_f64; next_nodes];
            for (i, &rate) in rates[step].iter().enumerate() {
                let contribution = curr_q[i] * node_df(step, i, rate)? * 0.5;
                next_rates[i + 1] = rate + step_move;
                next_q[i + 1] += contribution;
                next_rates[i] = rate - step_move;
                next_q[i] += contribution;
            }

            let state_prices = &next_q[..next_nodes];
            if !fit
                .record(step, state_prices.iter().sum(), target_dfs[step + 1])
                .is_finite()
            {
                return Err(Error::Validation(format!(
                    "Ho-Lee calibration produced a non-finite repricing error at step {step}"
                )));
            }

            if let Some(&target) = target_dfs.get(step + 2) {
                let model_df = |comp: Compounding, theta: f64| -> Result<f64> {
                    let mut sum = 0.0;
                    for (&q, &rate) in state_prices.iter().zip(&next_rates) {
                        sum += q * comp.df_from_rate(rate + theta, dt)?;
                    }
                    Ok(sum)
                };
                // Exact under continuous compounding, a first guess otherwise.
                let undrifted = model_df(Compounding::Continuous, 0.0)?;
                if !undrifted.is_finite() || undrifted <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Ho-Lee calibration requires a finite positive model discount factor \
                         at step {step}: model={undrifted}, target={target}"
                    )));
                }
                let mut theta = (undrifted.ln() - target.ln()) / dt;
                if comp != Compounding::Continuous {
                    let bound = 10.0_f64.max(theta.abs() * 10.0);
                    let half_width = (0.1 * theta.abs()).max(0.01);
                    theta = BrentSolver::new(1e-12, 100)?
                        .solve(
                            |theta| Ok(model_df(comp, theta)? - target),
                            theta,
                            -bound,
                            bound,
                            half_width,
                            20,
                        )
                        .map_err(|error| {
                            Error::Validation(format!(
                                "Ho-Lee calibration: failed to solve drift theta at step \
                                 {step} under {comp:?} compounding: {error}"
                            ))
                        })?;
                }
                for rate in &mut next_rates {
                    *rate += theta;
                }
            }

            rates[step + 1] = next_rates;
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        // The loop has checked every row but the last.
        for (node, &rate) in rates[steps].iter().enumerate() {
            node_df(steps, node, rate)?;
        }
        self.accept_fit("Ho-Lee", fit, "")
    }
}
