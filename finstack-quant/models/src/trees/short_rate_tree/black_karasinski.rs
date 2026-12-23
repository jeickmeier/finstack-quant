use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use crate::trees::hull_white_tree::HullWhiteTree;

use super::tree::active_nodes;
use super::{ShortRateTree, TreeCalibrationResult};

/// Calibrated Black-Karasinski trinomial lattice data.
///
/// The lattice lives in x = ln r with Hull-White trinomial geometry: node
/// spacing `dx = σ√(3Δt)`, width capped at `j_max` with branch switching at
/// the edges, and per-node mean-reverting transition probabilities. The
/// short rate at node (i, j) is `r = exp(a_i + (j − j_max_i)·dx)` where the
/// per-step additive shift `a_i` is calibrated to the discount curve via
/// Arrow-Debreu forward induction.
#[derive(Debug, Clone)]
pub(super) struct BkTrinomialLattice {
    /// Width cap on |j| (Hull-White branch-switching boundary)
    pub(super) j_max: usize,
    /// Single table of transition probabilities indexed by `j_signed + cap`
    /// where `cap = steps.min(j_max)`.
    pub(super) cap: usize,
    /// Transition probabilities `(p_up, p_mid, p_down)` for `j_signed in -cap..=cap`.
    pub(super) probs_by_j: Vec<(f64, f64, f64)>,
}

impl BkTrinomialLattice {
    /// Branches of node `index` on level `step`: storage indices on the next
    /// level, highest first, and their probabilities.
    ///
    /// Once the width is capped, the two edge nodes branch inward.
    #[inline]
    pub(super) fn children(&self, step: usize, index: usize) -> [(usize, f64); 3] {
        let width = step.min(self.j_max) as i32;
        let next_width = (step + 1).min(self.j_max) as i32;
        let j = index as i32 - width;
        let (up, mid, down) = self.probs_by_j[(j + self.cap as i32) as usize];
        let inward = if width == next_width && j.abs() == width {
            -j.signum()
        } else {
            0
        };
        let center = (j + next_width + inward) as usize;
        [(center + 1, up), (center, mid), (center - 1, down)]
    }
}

/// Compute trinomial transition probabilities for node j.
pub(super) fn compute_probabilities(
    kappa: f64,
    dt: f64,
    dx: f64,
    j: i32,
    j_max: usize,
) -> Result<(f64, f64, f64)> {
    if !kappa.is_finite() || !dt.is_finite() || !dx.is_finite() || dt <= 0.0 || dx <= 0.0 {
        return Err(Error::Validation(
            "Black-Karasinski probabilities require finite, positive inputs".to_string(),
        ));
    }

    let m = kappa * dt;
    let jf = j as f64;

    let mut p_up = 1.0 / 6.0 + (jf * jf * m * m - jf * m) / 2.0;
    let mut p_mid = 2.0 / 3.0 - jf * jf * m * m;
    let mut p_down = 1.0 / 6.0 + (jf * jf * m * m + jf * m) / 2.0;

    let j_abs = j.unsigned_abs() as usize;
    if j_abs >= j_max && j_max > 0 {
        let mean = -jf * m;
        let second_moment = 1.0 / 3.0 + mean * mean;
        if j > 0 {
            p_down = (second_moment + mean) / 2.0;
            p_mid = -second_moment - 2.0 * mean;
            p_up = 1.0 - p_mid - p_down;
        } else if j < 0 {
            p_up = (second_moment - mean) / 2.0;
            p_mid = 2.0 * mean - second_moment;
            p_down = 1.0 - p_up - p_mid;
        }
    }

    HullWhiteTree::normalize_probabilities(p_up, p_mid, p_down, j)
}

impl ShortRateTree {
    /// Calibrate a mean-reverting Black-Karasinski model on a trinomial
    /// lattice in x = ln r.
    pub(super) fn calibrate_bk_trinomial(
        &mut self,
        rates: &mut [Vec<f64>],
        target_dfs: &[f64],
        dt: f64,
        kappa: f64,
    ) -> Result<()> {
        let comp = self.config.compounding;
        let steps = self.config.steps;

        let dx = self.config.volatility * (3.0 * dt).sqrt();
        let j_max = ((0.184 / (kappa * dt)).ceil() as usize).max(1);
        let cap = steps.min(j_max);
        let max_width = 2 * cap + 1;

        // Branch probabilities and x offsets depend only on `j_signed` (and `j_max`), never on `step`.
        let mut probs_by_j = Vec::with_capacity(max_width);
        let mut x_by_j = Vec::with_capacity(max_width);
        for idx in 0..max_width {
            let j_signed = idx as i32 - cap as i32;
            probs_by_j.push(compute_probabilities(kappa, dt, dx, j_signed, j_max)?);
            x_by_j.push(j_signed as f64 * dx);
        }
        let lattice = BkTrinomialLattice {
            j_max,
            cap,
            probs_by_j,
        };

        let solver = BrentSolver::new(1e-12, 100)?;
        let mut curr_q = vec![0.0_f64; max_width];
        let mut next_q = vec![0.0_f64; max_width];
        curr_q[0] = 1.0;
        let mut last_alpha = 0.0_f64;
        let mut fit = TreeCalibrationResult::default();

        for step in 0..steps {
            let target_df = target_dfs[step + 1];
            let half_width = step.min(j_max);
            let state_prices = &curr_q[..=2 * half_width];
            let step_x = &x_by_j[cap - half_width..=cap + half_width];

            let active = active_nodes(state_prices, target_df);
            let active_q = &state_prices[active.clone()];
            let active_x = &step_x[active];
            let objective = |a: f64| -> Result<f64> {
                let mut model_df = 0.0;
                for (&q, &x) in active_q.iter().zip(active_x) {
                    model_df += q * comp.df_from_rate((a + x).exp(), dt)?;
                }
                Ok(model_df - target_df)
            };
            let forward = comp.rate_from_df(target_df / target_dfs[step], dt)?;
            let guess = forward.max(1e-8).ln().clamp(-30.0, 10.0);
            let a = solver
                .solve(objective, guess, -30.0, 10.0, 0.5, 20)
                .map_err(|e| {
                    Error::Validation(format!(
                        "Black-Karasinski calibration: drift solve failed at step {step}: {e}"
                    ))
                })?;
            last_alpha = a;

            let next_nodes = 2 * (step + 1).min(j_max) + 1;
            next_q[..next_nodes].fill(0.0);
            rates[step].reserve_exact(state_prices.len());
            for (j, (&q, &x)) in state_prices.iter().zip(step_x).enumerate() {
                let rate = (a + x).exp();
                rates[step].push(rate);
                let contribution = q * comp.df_from_rate(rate, dt)?;
                for (child, probability) in lattice.children(step, j) {
                    next_q[child] += contribution * probability;
                }
            }
            fit.record(step, next_q[..next_nodes].iter().sum(), target_df);
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        rates[steps] = x_by_j.iter().map(|&x| (last_alpha + x).exp()).collect();
        self.accept_fit("Black-Karasinski", fit, "")?;
        self.bk_trinomial = Some(lattice);
        Ok(())
    }
}
