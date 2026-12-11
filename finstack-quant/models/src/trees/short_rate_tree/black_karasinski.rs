use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use crate::trees::hull_white_tree::HullWhiteTree;

use super::{ShortRateTree, TreeCalibrationResult};
use crate::trees::tree_framework::{tree_df, tree_rate_from_df};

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
    /// Transition probabilities `(p_up, p_mid, p_down)` at signed node index `j_signed`.
    #[inline]
    pub(super) fn probs_at(&self, j_signed: i32) -> (f64, f64, f64) {
        let idx = (j_signed + self.cap as i32) as usize;
        self.probs_by_j[idx]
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

/// Child offsets and probabilities of node `j`, in the branch order
/// [`compute_probabilities`] stores them.
#[inline]
pub(super) fn transition_offsets(j: i32, j_max: usize, probs: (f64, f64, f64)) -> [(i32, f64); 3] {
    let (p_up, p_mid, p_down) = probs;
    let j_abs = j.unsigned_abs() as usize;
    if j_abs >= j_max && j_max > 0 {
        if j > 0 {
            [(0, p_up), (-1, p_mid), (-2, p_down)]
        } else if j < 0 {
            [(2, p_up), (1, p_mid), (0, p_down)]
        } else {
            [(1, p_up), (0, p_mid), (-1, p_down)]
        }
    } else {
        [(1, p_up), (0, p_mid), (-1, p_down)]
    }
}

/// Storage index of child `j + offset` on a level of half-width
/// `next_j_max`, or `None` when the child falls outside that level.
#[inline]
pub(super) fn transition_index(j: i32, offset: i32, next_j_max: usize) -> Option<usize> {
    let next_j = j + offset;
    let lower = -(next_j_max as i32);
    let upper = next_j_max as i32;
    if (lower..=upper).contains(&next_j) {
        Some((next_j + next_j_max as i32) as usize)
    } else {
        None
    }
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
        let sigma = self.config.volatility;
        let comp = self.config.compounding;
        let steps = self.config.steps;

        let dx = sigma * (3.0 * dt).sqrt();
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

        let is_cont = matches!(comp, Compounding::Continuous);
        let solver = BrentSolver::new(1e-12, 100)?;
        let mut curr_q = vec![0.0_f64; max_width];
        let mut next_q = vec![0.0_f64; max_width];
        curr_q[0] = 1.0;

        let mut last_alpha = 0.0_f64;
        let mut max_error_bp = 0.0_f64;
        let mut max_error_step = 0_usize;

        for step in 0..steps {
            let curr_j_max = step.min(j_max);
            let next_j_max = (step + 1).min(j_max);
            let num_nodes = 2 * curr_j_max + 1;
            let next_nodes = 2 * next_j_max + 1;
            let q = &curr_q[..num_nodes];

            let t_next = self.time_steps[step + 1];
            let target_df = target_dfs[step + 1];
            if target_df <= 0.0 {
                return Err(Error::Validation(format!(
                    "Black-Karasinski calibration: non-positive discount factor \
                     {target_df} at time {t_next}"
                )));
            }

            // Skip negligible tail nodes whose total probability mass is
            // strictly below 1e-22 * target_df (well below 1e-6 ULP of
            // `model_df`, since `tree_df <= 1.0` for positive BK rates).
            let tail_budget = 1e-22 * target_df;
            let mut q_lo = 0_usize;
            let mut left_tail = 0.0_f64;
            while q_lo < num_nodes && left_tail + q[q_lo] <= tail_budget {
                left_tail += q[q_lo];
                q_lo += 1;
            }
            let mut q_hi = num_nodes;
            let mut right_tail = 0.0_f64;
            while q_hi > q_lo && right_tail + q[q_hi - 1] <= tail_budget {
                right_tail += q[q_hi - 1];
                q_hi -= 1;
            }

            let prob_offset = cap - curr_j_max;
            let q_active = &q[q_lo..q_hi];
            let x_active = &x_by_j[prob_offset + q_lo..prob_offset + q_hi];

            let objective = |a: f64| -> f64 {
                let mut model_df = 0.0;
                if is_cont && dt > 0.0 && a.is_finite() {
                    for (&qj, &x_j) in q_active.iter().zip(x_active) {
                        let r = (a + x_j).exp();
                        model_df += qj * (-r * dt).exp();
                    }
                } else {
                    for (&qj, &x_j) in q_active.iter().zip(x_active) {
                        model_df += qj * tree_df(comp, (a + x_j).exp(), dt);
                    }
                }
                model_df - target_df
            };

            let prev_df = target_dfs[step];
            let fwd = if prev_df > 0.0 && target_df > 0.0 {
                tree_rate_from_df(comp, target_df / prev_df, dt)
            } else {
                0.03
            };
            let guess = fwd.max(1e-8).ln();
            let guess_clamped = if guess.is_finite() {
                guess.clamp(-30.0, 10.0)
            } else {
                return Err(Error::Validation(format!(
                    "Black-Karasinski calibration: non-finite drift guess at step {step}: {guess}"
                )));
            };
            let a = solver
                .solve(|a| Ok(objective(a)), guess_clamped, -30.0, 10.0, 0.5, 20)
                .map_err(|e| {
                    Error::Validation(format!(
                        "Black-Karasinski calibration: drift solve failed at step {step}: {e}"
                    ))
                })?;
            last_alpha = a;

            let mut step_rates = Vec::with_capacity(num_nodes);
            next_q[..next_nodes].fill(0.0);
            let boundary_j_max = if curr_j_max == next_j_max {
                curr_j_max
            } else {
                usize::MAX
            };
            let step_x = &x_by_j[prob_offset..prob_offset + num_nodes];

            for (j, (&qj, &x_j)) in q.iter().zip(step_x).enumerate() {
                let j_signed = j as i32 - curr_j_max as i32;
                let r_j = (a + x_j).exp();
                step_rates.push(r_j);
                let df_j = if is_cont && dt > 0.0 {
                    (-r_j * dt).exp()
                } else {
                    tree_df(comp, r_j, dt)
                };
                let contribution = qj * df_j;
                let node_probs = probs_by_j[prob_offset + j];
                for (offset, probability) in
                    transition_offsets(j_signed, boundary_j_max, node_probs)
                {
                    if let Some(idx) = transition_index(j_signed, offset, next_j_max)
                        && idx < next_nodes
                    {
                        next_q[idx] += contribution * probability;
                    }
                }
            }
            rates[step] = step_rates;

            let model_df: f64 = next_q[..next_nodes].iter().sum();
            let error_bp = ((model_df - target_df) / target_df).abs() * 10_000.0;
            if error_bp > max_error_bp {
                max_error_bp = error_bp;
                max_error_step = step;
            }

            std::mem::swap(&mut curr_q, &mut next_q);
        }

        let term_j_max = steps.min(j_max);
        rates[steps] = (0..=(2 * term_j_max))
            .map(|j| {
                let x_j = (j as i32 - term_j_max as i32) as f64 * dx;
                (last_alpha + x_j).exp()
            })
            .collect();

        let fit_tolerance_bp = self.config.curve_fit_tolerance_bp;
        let converged = max_error_bp.is_finite() && max_error_bp <= fit_tolerance_bp;
        if !converged {
            return Err(Error::Validation(format!(
                "Black-Karasinski calibration failed to reprice the discount \
                 curve: max error {max_error_bp:.2} bp at step {max_error_step} \
                 exceeds the {fit_tolerance_bp:.4} bp tolerance"
            )));
        }

        self.calibration_quality = Some(TreeCalibrationResult {
            max_error_bp,
            max_error_step,
        });
        self.bk_trinomial = Some(BkTrinomialLattice {
            j_max,
            cap,
            probs_by_j,
        });

        Ok(())
    }
}
