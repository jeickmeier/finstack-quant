//! Predictor-corrector discretization for the LMM/BGM forward rate model.
//!
//! Implements the Hunter–Jäckel–Joshi predictor-corrector scheme on the
//! **log of the displaced forwards**: the proportional drift is averaged
//! between an evaluation at the current state and an evaluation at the
//! predicted state with the same interval coefficients, and the update is a log-Euler
//! exponential step. Only "alive" forwards (those with fixing date T_i > t)
//! are evolved; dead forwards are frozen at their last value.
//!
//! # Algorithm (one time step t → t + dt, per alive forward i)
//!
//! With `X_i = F_i + d_i` (displaced forward), proportional drift
//! `m_i = drift_i / X_i`, and loadings `λ_i(t)`:
//!
//! 1. **Predictor** (log-Euler at the start of the step):
//!    `X_i^pred = X_i · exp[(m_i(t, F) − ½|λ_i(t)|²)dt + λ_i(t)·Z √dt]`
//! 2. **Corrector**: recompute the drift on the predicted state with the
//!    interval's loadings, averaging `m̄ = ½(m_i(t, F) + m_i(t, F^pred))`.
//! 3. **Final step**: `X_i(t+dt) = X_i · exp[(m̄ − ½|λ_i(t)|²)dt + λ_i(t)·Z √dt]`.
//!
//! The exponential update keeps `F_i > −d_i` by construction (no clamping
//! floor concentrating mass at the boundary) and is **exact** for frozen
//! coefficients — in particular the terminal-measure terminal forward, whose
//! drift is identically zero, is simulated from its exact lognormal law.
//! The time grid must contain the process's fixing dates and volatility knots.
//! The engine rejects grids that cross these boundaries; direct steps on an
//! unaligned interval return a validation error.
//!
//! # References
//!
//! - Hunter, C., Jäckel, P. & Joshi, M. (2001). "Getting the Drift."
//!   *Risk*, 14(7), 81–84.
//! - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*,
//!   Ch. 7, Springer. `docs/REFERENCES.md#glasserman-2004-monte-carlo`

use super::super::process::lmm::LmmProcess;
use super::super::traits::Discretization;

#[inline]
fn factor_shock_and_norm_sq(lam: &[f64; 3], z: &[f64], nf: usize) -> (f64, f64) {
    match nf {
        2 => {
            let (l0, l1) = (lam[0], lam[1]);
            (l0 * z[0] + l1 * z[1], l0 * l0 + l1 * l1)
        }
        3 => {
            let (l0, l1, l2) = (lam[0], lam[1], lam[2]);
            (
                l0 * z[0] + l1 * z[1] + l2 * z[2],
                l0 * l0 + l1 * l1 + l2 * l2,
            )
        }
        _ => {
            let mut diff_sum = 0.0;
            let mut lam_sq = 0.0;
            for k in 0..nf {
                let l = lam[k];
                diff_sum += l * z[k];
                lam_sq += l * l;
            }
            (diff_sum, lam_sq)
        }
    }
}

/// Predictor-corrector discretization for the [`LmmProcess`].
///
/// Each time step evaluates the terminal-measure drift twice (at the current
/// and predicted states) and uses their average together with the diffusion
/// shocks applied only once.
#[derive(Debug, Clone)]
pub struct LmmPredictorCorrector;

impl LmmPredictorCorrector {
    /// Create a new predictor-corrector discretization.
    pub fn new() -> Self {
        Self
    }
}

impl Default for LmmPredictorCorrector {
    fn default() -> Self {
        Self::new()
    }
}

impl Discretization<LmmProcess> for LmmPredictorCorrector {
    fn step(
        &self,
        process: &LmmProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let Some((first, period)) = process.aligned_step_regime(t, dt) else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM step at {t} with length {dt} is invalid or crosses a fixing or volatility knot"
            )));
        };
        let params = process.params();
        let n = params.num_forwards;
        if first >= n {
            return Ok(());
        }

        let nf = params.num_factors;
        let sqrt_dt = dt.sqrt();
        let loadings = &params.vol_values[period];
        let displacements = &params.displacements;

        // Single-alive-forward fast path: the terminal forward is driftless.
        if first + 1 == n {
            let d_i = displacements[first];
            let x_disp = x[first] + d_i;
            if x_disp > 0.0 {
                let (diff_sum, lam_sq) = factor_shock_and_norm_sq(&loadings[first], z, nf);
                x[first] = x_disp * ((-0.5 * lam_sq) * dt + diff_sum * sqrt_dt).exp() - d_i;
            }
            return Ok(());
        }

        // Work buffer layout (3n):
        // [0..n]   = proportional drift m_curr, then reused for half-predictor + stochastic exponent
        // [n..2n]  = predicted forwards
        // [2n..3n] = proportional drift m_pred
        let (m_curr, rest) = work.split_at_mut(n);
        let (predicted, rest2) = rest.split_at_mut(n);
        let m_pred = &mut rest2[..n];

        process.compute_drift_rates_for_regime(first, period, x, m_curr);
        predicted[..first].copy_from_slice(&x[..first]);

        let half_dt = 0.5 * dt;
        for i in first..n {
            let d_i = displacements[i];
            let x_disp = x[i] + d_i;
            if x_disp <= 0.0 {
                // Absorbed exactly at the displacement boundary (only
                // reachable via an absorbed input state).
                predicted[i] = x[i];
                continue;
            }
            let (diff_sum, lam_sq) = factor_shock_and_norm_sq(&loadings[i], z, nf);
            let half_lam_sq = 0.5 * lam_sq;
            let stoch = diff_sum * sqrt_dt;
            let m_c = m_curr[i];
            predicted[i] = x_disp * ((m_c - half_lam_sq) * dt + stoch).exp() - d_i;
            // Reuse m_curr[i] to store the half-predictor + stochastic exponent
            // for the corrector pass, eliminating duplicate loading/shock work.
            m_curr[i] = (0.5 * m_c - half_lam_sq) * dt + stoch;
        }

        // Average over current/predicted states using the SAME interval's
        // coefficients. A loading activated at t+dt has zero exposure in this
        // step, and a forward fixing at t+dt evolves over the full interval.
        process.compute_drift_rates_for_regime(first, period, predicted, m_pred);

        // Final log-Euler step for non-terminal alive forwards.
        let last = n - 1;
        for i in first..last {
            let d_i = displacements[i];
            let x_disp = x[i] + d_i;
            if x_disp <= 0.0 {
                continue;
            }
            let m_p = if predicted[i] + d_i > 0.0 {
                m_pred[i]
            } else {
                0.0
            };
            x[i] = x_disp * (m_curr[i] + m_p * half_dt).exp() - d_i;
        }
        // Terminal forward is driftless (`m_curr[last] == m_pred[last] == 0.0`),
        // so its final value equals `predicted[last]` bit-for-bit.
        x[last] = predicted[last];
        Ok(())
    }

    fn work_size(&self, process: &LmmProcess) -> usize {
        let n = process.params().num_forwards;
        // m_curr(n) + predicted(n) + m_pred(n) = 3n
        3 * n
    }

    fn scheme_id(&self) -> &'static str {
        // Satisfies `LmmProcess::dedicated_scheme` — this is the only
        // scheme that evolves the n×K displaced-diffusion LMM.
        "lmm_predictor_corrector"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::process::lmm::LmmParams;
    use crate::monte_carlo::traits::Discretization;

    fn simple_params() -> LmmParams {
        LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![0.0, 1.0, 2.0, 3.0],
            accrual_factors: vec![1.0, 1.0, 1.0],
            displacements: vec![0.005, 0.005, 0.005],
            vol_times: vec![],
            vol_values: vec![vec![
                [0.15, 0.05, 0.0],
                [0.12, 0.08, 0.0],
                [0.10, 0.10, 0.0],
            ]],
            initial_forwards: vec![0.03, 0.03, 0.03],
        }
    }

    #[test]
    fn test_single_step_preserves_positivity() {
        let params = simple_params();
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        let ws = disc.work_size(&process);
        let mut work = vec![0.0; ws];
        let mut x = vec![0.03, 0.03, 0.03];
        let z = vec![0.5, -0.3]; // 2 normal shocks

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // All forwards should remain > -displacement
        for (i, &f) in x.iter().enumerate() {
            assert!(f >= -0.005, "forward {i} below displacement floor: {f}");
        }
    }

    #[test]
    fn test_zero_shocks_terminal_forward_follows_lognormal_median() {
        let params = simple_params();
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        let ws = disc.work_size(&process);
        let mut work = vec![0.0; ws];
        let mut x = vec![0.03, 0.03, 0.03];
        let z = vec![0.0, 0.0]; // zero shocks

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // The terminal forward is driftless under the terminal measure; the
        // log-Euler step at zero shock lands on the lognormal MEDIAN:
        // X_next = X·exp(−½|λ|²dt) with λ = [0.10, 0.10] ⇒ |λ|² = 0.02.
        let expected = 0.035 * (-0.5 * 0.02 * 0.01_f64).exp() - 0.005;
        assert!(
            (x[2] - expected).abs() < 1e-14,
            "terminal forward should follow the exact lognormal zero-shock \
             path: got {}, expected {expected}",
            x[2]
        );
    }

    /// The terminal-measure terminal forward is driftless, so the displaced
    /// log-Euler step simulates its EXACT lognormal law and a caplet on it
    /// must reproduce the displaced-Black price within pure MC error — no
    /// discretization-bias allowance. The previous arithmetic-Euler step
    /// carried an O(dt) bias here.
    #[test]
    fn test_terminal_caplet_matches_displaced_black() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;
        use finstack_quant_core::math::special_functions::norm_cdf;

        let params = simple_params();
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        let ws = disc.work_size(&process);

        let (t_expiry, num_steps) = (1.0, 8usize);
        let dt = t_expiry / num_steps as f64;
        let strike = 0.03;
        let disp = 0.005;
        let num_paths = 60_000usize;

        let root = PhiloxRng::new(13);
        let mut sum = 0.0;
        let mut sum_sq = 0.0;
        for path in 0..num_paths {
            let mut rng = root.substream(path as u64);
            let mut x = vec![0.03, 0.03, 0.03];
            let mut work = vec![0.0; ws];
            let mut z = vec![0.0; 2];
            for step in 0..num_steps {
                rng.fill_std_normals(&mut z).expect("normal draws");
                disc.step(&process, step as f64 * dt, dt, &mut x, &z, &mut work)
                    .expect("valid simulation step");
            }
            let payoff = (x[2] - strike).max(0.0);
            sum += payoff;
            sum_sq += payoff * payoff;
        }
        let n = num_paths as f64;
        let mean = sum / n;
        let stderr = ((sum_sq / n - mean * mean) / n).sqrt();

        // Displaced Black on X = F + d with σ² = |λ|² = 0.02.
        let (x0, k_disp) = (0.03 + disp, strike + disp);
        let sigma = 0.02_f64.sqrt();
        let d1 = ((x0 / k_disp).ln() + 0.5 * sigma * sigma * t_expiry) / (sigma * t_expiry.sqrt());
        let d2 = d1 - sigma * t_expiry.sqrt();
        let black = x0 * norm_cdf(d1).expect("valid Gaussian variate")
            - k_disp * norm_cdf(d2).expect("valid Gaussian variate");

        assert!(
            (mean - black).abs() < 4.0 * stderr,
            "terminal caplet {mean:.6} should match displaced Black {black:.6} \
             within 4×stderr = {:.6}",
            4.0 * stderr
        );
    }

    #[test]
    fn test_dead_forwards_frozen() {
        let params = simple_params();
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        let ws = disc.work_size(&process);
        let mut work = vec![0.0; ws];
        let mut x = vec![0.03, 0.03, 0.03];
        let z = vec![1.0, -1.0];

        // At t=1.5, forward 0 is dead (T_0=0.0) and forward 1 is dead (T_1=1.0)
        let x0_before = x[0];
        let x1_before = x[1];
        disc.step(&process, 1.5, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            (x[0] - x0_before).abs() < 1e-15,
            "dead forward 0 should be frozen"
        );
        assert!(
            (x[1] - x1_before).abs() < 1e-15,
            "dead forward 1 should be frozen"
        );
    }

    #[test]
    fn forwards_are_frozen_at_their_fixing_date() {
        let process = LmmProcess::new(simple_params());
        let disc = LmmPredictorCorrector::new();
        for (time, fixed) in [(0.0, 1), (1.0, 2), (2.0, 3)] {
            let mut rates = [0.03; 3];
            disc.step(&process, time, 0.5, &mut rates, &[1.0, -0.5], &mut [0.0; 9])
                .expect("valid simulation step");
            assert!(rates[..fixed].iter().all(|&rate| rate == 0.03));
        }
    }

    #[test]
    fn endpoint_volatility_change_has_no_effect_on_previous_interval() {
        let mut params = simple_params();
        params.vol_times = vec![0.5];
        params.vol_values = vec![vec![[0.0; 3]; 3], vec![[0.2, 0.1, 0.0]; 3]];
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        let mut rates = [0.03; 3];
        disc.step(&process, 0.0, 0.5, &mut rates, &[1.0, -0.5], &mut [0.0; 9])
            .expect("valid simulation step");
        assert!(rates.iter().all(|&rate| (rate - 0.03).abs() < 1e-15));
        disc.step(&process, 0.5, 0.5, &mut rates, &[1.0, -0.5], &mut [0.0; 9])
            .expect("valid simulation step");
        assert_eq!(rates[0], 0.03);
        assert_ne!(rates[1], 0.03);
    }

    #[test]
    fn crossing_a_fixing_or_volatility_knot_is_rejected() {
        let mut params = simple_params();
        params.vol_times = vec![0.5];
        params.vol_values = vec![vec![[0.1; 3]; 3], vec![[0.2; 3]; 3]];
        let process = LmmProcess::new(params);
        let disc = LmmPredictorCorrector::new();
        for (t, dt) in [(0.0, 0.75), (0.5, 0.75)] {
            let mut rates = [0.03; 3];
            assert!(
                disc.step(&process, t, dt, &mut rates, &[0.0; 2], &mut [0.0; 9])
                    .is_err()
            );
        }
    }
}
