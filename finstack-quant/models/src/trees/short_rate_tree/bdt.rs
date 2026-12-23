use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use super::tree::active_nodes;
use super::{ShortRateTree, TreeCalibrationResult};

impl ShortRateTree {
    /// Calibrate the standard (κ = 0) Black-Derman-Toy model using
    /// state-price recursion on a binomial lattice with constant lognormal
    /// volatility.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the drift solve fails, or if the
    /// lattice misses the curve by more than the tolerance; the message says
    /// when the node-rate clamp `[1e-8, 5.0]` engaged materially, which means
    /// the tree is too wide. The caller supplies finite, strictly positive
    /// discount targets.
    pub(super) fn calibrate_bdt(
        &mut self,
        rates: &mut [Vec<f64>],
        target_dfs: &[f64],
        dt: f64,
    ) -> Result<()> {
        const RATE_MIN: f64 = 1e-8;
        const RATE_MAX: f64 = 5.0;

        let comp = self.config.compounding;
        let steps = self.config.steps;
        let solver = BrentSolver::new(1e-12, 100)?;
        let u = (self.config.volatility * dt.sqrt()).exp();

        let mut clamped_at = None;
        let mut node_rate = |raw: f64, step: usize| {
            let rate = raw.clamp(RATE_MIN, RATE_MAX);
            if (raw - rate).abs() / raw.abs().max(f64::MIN_POSITIVE) > 1.0e-6 {
                clamped_at.get_or_insert(step);
            }
            rate
        };

        let r0 = comp
            .rate_from_df(target_dfs[1], self.time_steps[1])?
            .clamp(RATE_MIN, RATE_MAX);
        rates[0] = vec![r0];
        let mut curr_q = vec![0.0_f64; steps + 2];
        let mut next_q = vec![0.0_f64; steps + 2];
        curr_q[0] = 1.0;
        // `u^(step - 2j)`, each node's rate as a multiple of the level's median.
        let mut u_powers = Vec::with_capacity(steps + 1);
        u_powers.push(1.0);
        let mut fit = TreeCalibrationResult::default();

        for step in 0..steps {
            let target_df = target_dfs[step + 1];
            let state_prices = &curr_q[..=step];
            let active = active_nodes(state_prices, target_df);
            let active_q = &state_prices[active.clone()];
            let active_powers = &u_powers[active];
            let objective = |alpha: f64| -> Result<f64> {
                let mut model_price = 0.0;
                for (&state_price, &u_pow) in active_q.iter().zip(active_powers) {
                    let rate = (alpha * u_pow).clamp(RATE_MIN, RATE_MAX);
                    model_price += state_price * comp.df_from_rate(rate, dt)?;
                }
                Ok(model_price - target_df)
            };

            let initial_alpha = if step == 0 {
                r0
            } else {
                let guess = &rates[step];
                let mean_log = guess.iter().map(|&r| r.ln()).sum::<f64>() / guess.len() as f64;
                mean_log.exp().clamp(RATE_MIN, RATE_MAX)
            };
            let half_width = (0.25 * initial_alpha).clamp(1e-4, 0.25 * (RATE_MAX - RATE_MIN));
            let alpha = solver
                .solve(objective, initial_alpha, RATE_MIN, RATE_MAX, half_width, 20)
                .map_err(|error| {
                    Error::Validation(format!(
                        "BDT calibration solver failed at step {step}: {error}"
                    ))
                })?
                .clamp(RATE_MIN, RATE_MAX);

            rates[step].clear();
            next_q[..step + 2].fill(0.0);
            let mut model_df = 0.0;
            for (j, (&state_price, &u_pow)) in state_prices.iter().zip(&u_powers).enumerate() {
                let rate = node_rate(alpha * u_pow, step);
                rates[step].push(rate);
                let contribution = state_price * comp.df_from_rate(rate, dt)?;
                model_df += contribution;
                next_q[j + 1] += contribution * 0.5;
                next_q[j] += contribution * 0.5;
            }
            fit.record(step, model_df, target_df);

            // The next row starts from this level's median: the first guess of
            // the next solve, and the terminal row after the last one.
            u_powers.clear();
            u_powers.extend((0..step + 2).map(|j| u.powf((step + 1) as f64 - 2.0 * j as f64)));
            rates[step + 1] = u_powers
                .iter()
                .map(|&u_pow| node_rate(alpha * u_pow, step + 1))
                .collect();
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        let clamp_note = clamped_at.map_or_else(String::new, |step| {
            format!(
                " The node-rate clamp [{RATE_MIN:.0e}, {RATE_MAX}] engaged materially \
                 (first at step {step}) — the tree is too wide; lower the volatility, \
                 the step count, or the maturity."
            )
        });
        self.accept_fit("BDT", fit, &clamp_note)
    }
}
