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

fn advance(rate: f64, displacement: f64, exponent: f64) -> finstack_quant_core::Result<f64> {
    if !exponent.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "LMM unresolved log increment".into(),
        ));
    }
    let shifted = rate + displacement;
    if exponent.abs() < 0.5 {
        Ok(shifted.mul_add(exponent.exp_m1(), rate))
    } else {
        Ok(super::exact::gbm_spot(shifted, exponent)? - displacement)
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
        use finstack_quant_core::Error;
        let params = process.params();
        let n = params.num_forwards;
        if x.len() != n
            || z.len() != params.num_factors
            || work.len() / 3 < n
            || z.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Validation(
                "invalid LMM shape, workspace or innovation".into(),
            ));
        }
        params.check_state(x)?;
        let Some((first, period)) = process.aligned_step_regime(t, dt) else {
            return Err(Error::Validation(format!(
                "LMM step at {t} with length {dt} is invalid or crosses a fixing or volatility knot"
            )));
        };
        if first >= n {
            return Ok(());
        }
        let (current, rest) = work.split_at_mut(n);
        let (predicted, rest) = rest.split_at_mut(n);
        let corrected = &mut rest[..n];
        let loadings = &params.vol_values[period];
        let root = dt.sqrt();
        process.compute_drift_rates_for_regime(first, period, root, x, current)?;
        predicted[..first].copy_from_slice(&x[..first]);
        for i in first..n {
            let mut random = 0.;
            let mut variance = 0.;
            for (&coefficient, &normal) in loadings[i].iter().zip(z) {
                let loading = coefficient * root;
                random = loading.mul_add(normal, random);
                variance = loading.mul_add(loading, variance);
            }
            let diffusion = random - 0.5 * variance;
            let drift = current[i];
            predicted[i] = advance(x[i], params.displacements[i], diffusion + drift)?;
            current[i] = diffusion + 0.5 * drift;
        }
        params.check_state(predicted)?;
        process.compute_drift_rates_for_regime(first, period, root, predicted, corrected)?;
        // The drift of a fixed forward is zero. Its rate stays at the fixing,
        // including when zero lies outside the displaced rate's support.
        corrected[..first].copy_from_slice(&x[..first]);
        for i in first..n {
            corrected[i] = advance(
                x[i],
                params.displacements[i],
                current[i] + 0.5 * corrected[i],
            )?;
        }
        params.check_state(corrected)?;
        x[first..].copy_from_slice(&corrected[first..]);
        Ok(())
    }

    fn work_size(&self, process: &LmmProcess) -> usize {
        let n = process.params().num_forwards;
        // m_curr(n) + predicted(n) + m_pred(n) = 3n
        3 * n
    }

    fn applies_correlation_internally(&self) -> bool {
        true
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
        let process = LmmProcess::new(params).expect("valid LMM");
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
        let process = LmmProcess::new(params).expect("valid LMM");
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
        let expected = 0.02999650017499417; // Shifted lognormal median at 0.01Y.
        assert!(
            (x[2] - expected).abs() < 1e-14,
            "terminal forward should follow the exact lognormal zero-shock \
             path: got {}, expected {expected}",
            x[2]
        );
    }

    #[test]
    fn nonterminal_drift_refines_against_continuous_terminal_measure_law()
    -> finstack_quant_core::Result<()> {
        use crate::monte_carlo::simulate::{
            PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
        };
        use finstack_quant_core::math::{stats::mean_var, time_grid::TimeGrid};
        let params = LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![0., 1., 2., 3.],
            accrual_factors: vec![1., 1., 1.],
            displacements: vec![0.005, 0.01, 0.05],
            vol_times: vec![],
            vol_values: vec![vec![[0.15, 0.05, 0.], [0.6, -0.1, 0.], [0.8, 0.3, 0.]]],
            initial_forwards: vec![0.03, 0.04, 0.07],
        };
        let process = LmmProcess::new(params.clone())?;
        let scheme = LmmPredictorCorrector::new();
        let mut work = vec![0.; scheme.work_size(&process)];
        // With zero innovations the limiting displaced forward is
        // .05 exp(-.37/2 - .45 I), I = (2/.73) log[1.07/(.95+.12 exp(-.73/2))].
        // Offline trapezoid errors 1.387e-5, 8.668e-7, 5.417e-8, 3.386e-9.
        for (steps, tol) in [(1, 1.5e-5), (4, 9.4e-7), (16, 5.9e-8), (64, 3.7e-9)] {
            let grid = TimeGrid::uniform(1., steps)?;
            let mut state = params.initial_forwards.clone();
            for (&t, &dt) in grid.get_times().iter().zip(grid.get_dts()) {
                scheme.step(&process, t, dt, &mut state, &[0., 0.], &mut work)?;
            }
            assert!(
                (state[1] - 0.029805240102587123).abs() < tol,
                "steps={steps}, state={state:?}"
            );
        }

        // Independent offline binomial Feynman-Kac integration for moment k.
        // Tilt log Y2 drift to .45 k - .73/2 and kill at .45 k Y2/(.95+Y2).
        // 4096/8192 levels extrapolate the mean to .03716589506 and variance
        // to .00092104. Allow five standard errors rounded up on each grid.
        for steps in [4, 16, 64] {
            let paths = simulate_paths(&PathSimulationSpec {
                process: ProcessSpec::Lmm(params.clone()),
                scheme: SchemeSpec::LmmPredictorCorrector,
                initial_state: vec![],
                time_grid: TimeGridSpec::Uniform {
                    expiry: 1.,
                    num_steps: steps,
                },
                num_paths: 16_384,
                seed: 73,
                antithetic: false,
                use_parallel: false,
            })?;
            let terminal = paths.terminal_values(1)?.expect("nonempty paths");
            let (mean, _) = mean_var(&terminal)?;
            let mean = mean.expect("sample mean");
            assert!(
                (mean - 0.03716589506).abs() < 0.0012,
                "steps={steps}, mean={mean}"
            );
        }
        Ok(())
    }

    /// Under the terminal measure, the last displaced forward has zero drift.
    /// Check its production simulation separately from its Black price. LMM
    /// pathwise numeraires are outside the generic McEngine pricing contract.
    #[test]
    fn terminal_forward_law_and_displaced_black_caplet() {
        use crate::monte_carlo::simulate::{
            PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
        };
        use finstack_quant_core::math::stats::{mean_var, quantile};

        let paths = simulate_paths(&PathSimulationSpec {
            process: ProcessSpec::Lmm(simple_params()),
            scheme: SchemeSpec::LmmPredictorCorrector,
            initial_state: vec![],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 8,
            },
            num_paths: 60_000,
            seed: 13,
            antithetic: false,
            use_parallel: false,
        })
        .expect("LMM simulation");
        let mut terminal = paths.terminal_values(2).unwrap().unwrap();
        // Shifted lognormal moments and quantiles (Python NormalDist,
        // log variance .02, shift .005). Four asymptotic standard errors.
        let (mean, var) = mean_var(&terminal).unwrap();
        assert!((mean.unwrap() - 0.03).abs() < 0.0000813);
        assert!((var.unwrap() - 0.000024746641532775874).abs() < 6.2e-7);
        for (p, expected, tol) in [
            (0.025, 0.021263162623009143, 0.000163),
            (0.5, 0.029651744181220883, 0.000101),
            (0.975, 0.04071967938654901, 0.000283),
        ] {
            let value = quantile(&mut terminal, p).unwrap().unwrap();
            assert!((value - expected).abs() < tol, "p={p}: {value}");
        }
        // QuantLib blackFormula, 1Y ATM terminal caplet with 50 bp displacement.
        let premium = crate::closed_form::black76_price(
            0.035,
            0.035,
            0.1414213562373095,
            1.0,
            crate::types::OptionType::Call,
        )
        .unwrap();
        assert!((premium - 0.001973019222895583).abs() < 1e-14);
    }

    #[test]
    fn test_dead_forwards_frozen() {
        let params = simple_params();
        let process = LmmProcess::new(params).expect("valid LMM");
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
    fn zero_shift_preserves_fixings_while_the_last_forward_evolves() {
        let mut params = simple_params();
        params.displacements = vec![0.; 3];
        let process = LmmProcess::new(params).expect("valid unshifted LMM");
        let mut rates = [0.02, 0.04, 0.03];
        LmmPredictorCorrector
            .step(&process, 1.5, 0.25, &mut rates, &[0.; 2], &mut [0.; 9])
            .expect("valid step after two fixings");
        assert_eq!(&rates[..2], &[0.02, 0.04]);
        // Zero shock, terminal measure. Decimal evaluation of the terminal
        // median 0.03 exp(-0.5 * 0.02 * 0.25).
        assert!((rates[2] - 0.029_925_093_671_923_805).abs() < 1e-15);
    }

    #[test]
    fn forwards_are_frozen_at_their_fixing_date() {
        let process = LmmProcess::new(simple_params()).expect("valid LMM");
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
        let process = LmmProcess::new(params).expect("valid LMM");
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
    fn displaced_step_uses_interval_loadings_and_contractual_accruals() {
        // Independent three-rate matrix evaluation in MC-10.
        let params = LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![0.5, 1., 1.5, 2.],
            accrual_factors: vec![0.48, 0.53, 0.49],
            displacements: vec![0.025, 0.02, 0.01],
            vol_times: vec![],
            vol_values: vec![vec![[0.4, 0.1, 0.], [0.2, -0.1, 0.], [0.3, 0.2, 0.]]],
            initial_forwards: vec![-0.01, 0.03, 0.05],
        };
        let mut x = params.initial_forwards.clone();
        let process = LmmProcess::new(params).unwrap();
        LmmPredictorCorrector
            .step(&process, 0., 0.25, &mut x, &[0.6, -0.4], &mut [0.; 9])
            .unwrap();
        for (actual, reference) in
            x.iter()
                .zip([-0.00879522943350, 0.03381118025289, 0.05205955957427])
        {
            assert!((actual - reference).abs() < 1e-14);
        }
    }

    #[test]
    fn terminal_rate_handles_unrepresentable_annual_variance() {
        // MC-10, h=2^-1074 and lambda=2^537, terminal log variance 1.
        let mut p = simple_params();
        p.displacements[2] = 0.01;
        p.vol_values[0] = vec![[0.; 3], [0.; 3], [4.4989137945431964e161, 0., 0.]];
        let process = LmmProcess::new(p).unwrap();
        let mut x = [0.03; 3];
        LmmPredictorCorrector
            .step(
                &process,
                0.,
                f64::from_bits(1),
                &mut x,
                &[0.; 2],
                &mut [0.; 9],
            )
            .unwrap();
        assert!((x[2] - 0.0142612263885).abs() < 1e-13);
    }

    #[test]
    fn support_is_checked_before_rounding_the_shift_times_accrual() {
        let mut p = simple_params();
        p.accrual_factors[1] = 0.9999999999999999;
        p.displacements[1] = 1.0000000000000002;
        assert!(LmmProcess::new(p).is_err());
        let mut p = simple_params();
        p.displacements[1] = 1.;
        p.initial_forwards[1] = -0.9999999999999999;
        // MC-10, the fixing-period bond ratio is 2^53, including at equality.
        assert_eq!(
            p.bond_ratio(&p.initial_forwards, 1., 1, 2).unwrap(),
            9007199254740992.
        );
        assert!(
            p.bond_ratio(&p.initial_forwards, 1.0000000000000002, 1, 2)
                .is_err()
        );
        assert_eq!(p.bond_ratio(&p.initial_forwards, 3., 3, 3).unwrap(), 1.);
    }

    #[test]
    fn crossing_a_fixing_or_volatility_knot_is_rejected() {
        let mut params = simple_params();
        params.vol_times = vec![0.5];
        params.vol_values = vec![vec![[0.1, 0.1, 0.]; 3], vec![[0.2, 0.2, 0.]; 3]];
        let process = LmmProcess::new(params).expect("valid LMM");
        let disc = LmmPredictorCorrector::new();
        for (t, dt) in [(0.0, 0.75), (0.5, 0.75), (0.25, 0.2500000000000001)] {
            let mut rates = [0.03; 3];
            assert!(
                disc.step(&process, t, dt, &mut rates, &[0.0; 2], &mut [0.0; 9])
                    .is_err()
            );
        }
    }
}
