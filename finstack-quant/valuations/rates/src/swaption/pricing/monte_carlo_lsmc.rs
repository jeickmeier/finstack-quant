//! Longstaff-Schwartz Monte Carlo pricer for Bermudan swaptions.
//!
//! Extends the LSMC framework to price Bermudan swaptions where exercise decisions
//! depend on forward swap rates computed from Hull-White short rate simulations.
//!
//! # Features
//!
//! - Hull-White 1-factor short rate simulation with exact discretization
//! - Longstaff-Schwartz backward induction with optimal exercise decisions
//! - Variance reduction via antithetic variates
//! - Polynomial and Laguerre basis functions for regression

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::discretization::exact_hw1f::{
    ExactHullWhite1F, HullWhiteStep,
};
use finstack_quant_models::monte_carlo::pricer::basis::BasisFunctions;
use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FProcess;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::hw1f::{
    Hw1fMcConfig, accumulate_bank_factors_into, money_estimate_from_pairs,
};

/// Contiguous row-major storage for simulated short-rate paths, replacing
/// `Vec<Vec<f64>>` (one heap allocation per path) with a single flat buffer.
struct FlatRatePaths {
    data: Vec<f64>,
    stride: usize,
    num_paths: usize,
}

impl FlatRatePaths {
    fn new(num_paths: usize, stride: usize) -> Self {
        Self {
            data: vec![0.0; num_paths * stride],
            stride,
            num_paths,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.num_paths
    }

    #[inline]
    fn path_mut(&mut self, index: usize) -> &mut [f64] {
        let start = index * self.stride;
        &mut self.data[start..start + self.stride]
    }

    #[inline]
    fn iter(&self) -> impl Iterator<Item = &[f64]> {
        self.data.chunks_exact(self.stride)
    }

    #[cfg(test)]
    fn from_rows(rows: &[Vec<f64>]) -> Self {
        let stride = rows.first().map_or(0, Vec::len);
        let mut data = Vec::with_capacity(rows.len() * stride);
        for row in rows {
            assert_eq!(row.len(), stride);
            data.extend_from_slice(row);
        }
        Self {
            data,
            stride,
            num_paths: rows.len(),
        }
    }
}

fn regression_with_aux_basis<B: BasisFunctions>(
    swap_rates: &[f64],
    aux_values: &[f64],
    continuation_values: &[f64],
    basis: &B,
) -> Result<Vec<f64>> {
    debug_assert_eq!(swap_rates.len(), aux_values.len());
    debug_assert_eq!(swap_rates.len(), continuation_values.len());

    let n = swap_rates.len();
    let k = basis.num_basis();
    let mut design = vec![0.0; n * k];
    let mut basis_vals = vec![0.0; k];

    for i in 0..n {
        basis.evaluate_with_aux(swap_rates[i], Some(aux_values[i]), &mut basis_vals);
        for j in 0..k {
            design[i * k + j] = basis_vals[j];
        }
    }

    solve_least_squares(&design, continuation_values, n, k)
}

/// LSMC pricer for Bermudan swaptions.
///
/// Uses backward induction with least-squares regression, similar to equity LSMC,
/// but computes exercise values from forward swap rates instead of spot prices.
///
/// # Features
///
/// - Hull-White 1F short rate simulation
/// - Polynomial basis functions for regression
/// - Optional antithetic variates for variance reduction
pub struct SwaptionLsmcPricer {
    /// Monte Carlo configuration (`num_paths`, `seed` and `antithetic` are
    /// read here, together with `oos_lsmc`; the regression basis is supplied per call).
    config: Hw1fMcConfig,
    /// Hull-White process parameters
    hw_process: HullWhite1FProcess,
}

impl SwaptionLsmcPricer {
    /// Create a new pricer.
    ///
    /// # Arguments
    ///
    /// * `config` - Monte Carlo settings; `num_paths` independent estimators
    ///   (each simulated as a `(Z, -Z)` pair when `antithetic` is set), `seed`
    ///   the Philox root seed.
    /// * `hw_process` - Hull-White 1F process with curve-calibrated θ(t).
    pub fn with_config(config: Hw1fMcConfig, hw_process: HullWhite1FProcess) -> Self {
        Self { config, hw_process }
    }

    /// Price a Bermudan swaption using a custom time grid with exact exercise indices.
    ///
    /// This variant allows precise alignment of the time grid with exercise dates,
    /// avoiding the rounding errors that can occur with uniform grids.
    ///
    /// # Arguments
    ///
    /// * `exercise_value` - Callback receiving the grid index and decimal short rate; returns the par swap rate, fixed-leg annuity and total immediate exercise value in `currency`.
    /// * `initial_short_rate` - Initial short rate r(0)
    /// * `time_grid` - Custom time grid (should include exercise dates exactly)
    /// * `exercise_indices` - Exact step indices for exercise dates
    /// * `basis` - Basis functions for regression
    /// * `currency` - Currency for result
    ///
    /// # Returns
    ///
    /// Statistical estimate of Bermudan swaption value. Antithetic pair means
    /// are independent estimators; with `oos_lsmc`, only pricing streams enter
    /// the estimate. Earlier exercise dates with at most `num_basis + 10`
    /// in-the-money training paths are skipped (a conservative no-early-exercise
    /// policy); final exercise always uses the pathwise positive payoff.
    ///
    /// # Errors
    ///
    /// Returns an error for no paths, no pricing streams in split-sample mode,
    /// exercise indices outside the grid, or an exercise callback/regression failure.
    pub fn price_bermudan_with_grid<B, E>(
        &self,
        exercise_value: E,
        initial_short_rate: f64,
        time_grid: &TimeGrid,
        exercise_indices: &[usize],
        basis: &B,
        currency: Currency,
    ) -> Result<MoneyEstimate>
    where
        B: BasisFunctions,
        E: Fn(usize, f64) -> Result<(f64, f64, f64)>,
    {
        if self.config.num_paths == 0 || (self.config.oos_lsmc && self.config.num_paths < 2) {
            return Err(finstack_quant_core::Error::Validation(
                "swaption LSMC requires at least one pricing stream".into(),
            ));
        }
        if exercise_indices
            .iter()
            .any(|&step| step > time_grid.num_steps())
        {
            return Err(finstack_quant_core::Error::Validation(
                "swaption exercise index lies outside the simulation grid".into(),
            ));
        }

        // Step 1: Generate short rate paths using the custom time grid
        let paths = self.generate_rate_paths_with_grid(initial_short_rate, time_grid)?;

        // Step 2: Backward induction with exact exercise indices
        let values = self.backward_induction_swaption_grid(
            &paths,
            &exercise_value,
            exercise_indices,
            basis,
            time_grid,
        )?;

        // Each antithetic pair is one estimator; train-only streams do not
        // contribute to the price or its sampling statistics.
        money_estimate_from_pairs(&values, self.config.split(), 1.0, currency)
    }

    /// Generate short rate paths using a custom time grid.
    ///
    /// If antithetic variates are enabled, generates paired paths (Z, -Z)
    /// which reduces variance through negative correlation.
    fn generate_rate_paths_with_grid(
        &self,
        initial_rate: f64,
        time_grid: &TimeGrid,
    ) -> Result<FlatRatePaths> {
        let prepared = ExactHullWhite1F::prepare_grid(&self.hw_process, time_grid)?;
        if self.config.antithetic {
            self.generate_antithetic_paths(initial_rate, prepared.get_steps())
        } else {
            self.generate_standard_paths(initial_rate, prepared.get_steps())
        }
    }

    /// Step a short-rate path in place using one explicit innovation per grid
    /// interval.
    #[inline]
    fn fill_rate_path_with_innovations(
        out: &mut [f64],
        initial_rate: f64,
        intervals: &[HullWhiteStep],
        mut innovation: impl FnMut(usize) -> Result<f64>,
    ) -> Result<()> {
        let mut rate = initial_rate;
        out[0] = initial_rate;

        for (step, interval) in intervals.iter().enumerate() {
            rate = interval.apply(rate, innovation(step)?);
            out[step + 1] = rate;
        }
        Ok(())
    }

    /// Generate standard paths using the prepared simulation intervals.
    fn generate_standard_paths(
        &self,
        initial_rate: f64,
        intervals: &[HullWhiteStep],
    ) -> Result<FlatRatePaths> {
        let rng = PhiloxRng::new(self.config.seed);
        let mut paths = FlatRatePaths::new(self.config.num_paths, intervals.len() + 1);

        for path_id in 0..self.config.num_paths {
            let mut path_rng = rng.substream(path_id as u64);
            Self::fill_rate_path_with_innovations(
                paths.path_mut(path_id),
                initial_rate,
                intervals,
                |_| path_rng.next_std_normal(),
            )?;
        }
        Ok(paths)
    }

    /// Generate adjacent antithetic pairs using the prepared simulation intervals.
    fn generate_antithetic_paths(
        &self,
        initial_rate: f64,
        intervals: &[HullWhiteStep],
    ) -> Result<FlatRatePaths> {
        let rng = PhiloxRng::new(self.config.seed);
        let num_steps = intervals.len();
        let mut paths = FlatRatePaths::new(self.config.simulated_path_count(), num_steps + 1);
        let mut z_draws = vec![0.0; num_steps];

        for pair_id in 0..self.config.num_paths {
            let mut path_rng = rng.substream(pair_id as u64);
            // Preserve the original batched fill and Box-Muller spare-normal use.
            path_rng.fill_std_normals(&mut z_draws)?;
            Self::fill_rate_path_with_innovations(
                paths.path_mut(2 * pair_id),
                initial_rate,
                intervals,
                |step| Ok(z_draws[step]),
            )?;
            Self::fill_rate_path_with_innovations(
                paths.path_mut(2 * pair_id + 1),
                initial_rate,
                intervals,
                |step| Ok(-z_draws[step]),
            )?;
        }
        Ok(paths)
    }

    /// Perform backward induction for swaptions using a time grid.
    ///
    /// # Discounting Convention
    ///
    /// This pricer discounts realised cashflows by the **pathwise
    /// money-market numéraire** `B(t)` using the shared Hull-White bank-account
    /// accumulator, consistently with the short-rate dynamics used to
    /// simulate the paths. A continuation value carried back from a future
    /// exercise step `t'` to the current step `t` is multiplied by the
    /// pathwise ratio `B(t) / B(t')`, and the time-0 present value is
    /// `X(t_exercise) / B(t_exercise)` (with `B(0) = 1`).
    ///
    /// Discounting instead by the deterministic market discount factor
    /// would replace the stochastic discount factor with its expectation
    /// `E[1/B(t)] ≈ DF(t)`, dropping the payoff/numéraire correlation that
    /// a short-rate model exists to capture and biasing the optimal
    /// exercise boundary.
    ///
    /// The market discount curve is still consulted inside
    /// the exercise-value callback to reconstruct the
    /// model-consistent zero-coupon bond prices `P(t, T)` — that use is a
    /// curve calibration input, not a payoff-discounting choice.
    ///
    /// See `lsmc.rs` for the flat-rate discounting approach.
    ///
    fn backward_induction_swaption_grid<B, E>(
        &self,
        paths: &FlatRatePaths,
        exercise_value: &E,
        exercise_steps: &[usize],
        basis: &B,
        time_grid: &TimeGrid,
    ) -> Result<Vec<f64>>
    where
        B: BasisFunctions,
        E: Fn(usize, f64) -> Result<(f64, f64, f64)>,
    {
        let num_paths = paths.len();
        let stride = paths.stride;

        // Pathwise money-market numéraire B(t) at every grid point in a single
        // contiguous buffer, eliminating per-path heap allocations.
        let mut bank_factors = vec![0.0; num_paths * stride];
        for (path, out) in paths.iter().zip(bank_factors.chunks_exact_mut(stride)) {
            accumulate_bank_factors_into(path, time_grid, out);
        }

        // Cashflow tracking. `exercise_step` is the grid step of the
        // currently-optimal exercise decision for each path; it indexes
        // `bank_factors` to fetch the pathwise numéraire B(t_exercise).
        // Unexercised paths keep a zero cashflow, so their B(t_exercise)
        // is irrelevant — seed the step with 0 (B = 1) as a safe default.
        let mut cashflows = vec![0.0; num_paths];
        let mut exercise_step_of = vec![0usize; num_paths];

        let mut sorted_exercise_steps = exercise_steps.to_vec();
        sorted_exercise_steps.sort_unstable();
        sorted_exercise_steps.dedup();
        sorted_exercise_steps.reverse();

        // Final exercise is a pathwise payoff, not a continuation regression.
        // Even a single rare ITM path must receive its terminal cashflow.
        let Some((&terminal_step, earlier_steps)) = sorted_exercise_steps.split_first() else {
            return Ok(cashflows);
        };
        for (i, path) in paths.iter().enumerate() {
            cashflows[i] = exercise_value(terminal_step, path[terminal_step])?
                .2
                .max(0.0);
            exercise_step_of[i] = terminal_step;
        }
        let split = self.config.split();

        // Pre-allocate regression and per-step cached exercise-evaluation
        // buffers so training paths are not evaluated twice per exercise step.
        let mut regression_x = Vec::with_capacity(num_paths / 2); // Swap rates
        let mut regression_annuity = Vec::with_capacity(num_paths / 2);
        let mut regression_y = Vec::with_capacity(num_paths / 2); // Discounted continuation values
        let mut train_evals: Vec<Option<(f64, f64, f64)>> = vec![None; num_paths];
        let mut basis_values = vec![0.0; basis.num_basis()];

        for &exercise_step in earlier_steps {
            // Clear buffers for this exercise date (reuse capacity)
            regression_x.clear();
            regression_annuity.clear();
            regression_y.clear();

            for (i, path) in paths.iter().enumerate() {
                if !split.is_train(i) {
                    train_evals[i] = None;
                    continue;
                }
                let r_t = path[exercise_step];

                let eval = exercise_value(exercise_step, r_t)?;
                train_evals[i] = Some(eval);
                let (swap_rate, annuity, immediate_value) = eval;

                // Only regress on ITM paths
                if immediate_value > 0.0 {
                    // Discount the realised future cashflow back to this
                    // exercise step by the PATHWISE numéraire ratio
                    // B(t) / B(t_future). Both B values are taken from the
                    // same path, so this is the stochastic discount factor
                    // the Hull-White model produces — not the deterministic
                    // market discount factor, which would drop the
                    // payoff/numéraire correlation.
                    let row = i * stride;
                    let b_now = bank_factors[row + exercise_step];
                    let b_future = bank_factors[row + exercise_step_of[i]];
                    let discounted_cf = if b_future > 0.0 {
                        cashflows[i] * b_now / b_future
                    } else {
                        0.0
                    };

                    regression_x.push(swap_rate);
                    regression_annuity.push(annuity);
                    regression_y.push(discounted_cf);
                }
            }

            // With insufficient ITM training observations retain the later
            // exercise policy. Comparing with realized future payoffs would
            // introduce look-ahead bias.
            // Perform regression if we have enough ITM paths
            if regression_x.len() > basis.num_basis() + 10 {
                let coefficients = regression_with_aux_basis(
                    &regression_x,
                    &regression_annuity,
                    &regression_y,
                    basis,
                )?;

                // Apply the train-fitted policy to both populations so the
                // next regression sees consistent train-path continuation.
                for (i, path) in paths.iter().enumerate() {
                    let (swap_rate, annuity, immediate_value) = match train_evals[i] {
                        Some(eval) => eval,
                        None => exercise_value(exercise_step, path[exercise_step])?,
                    };
                    if immediate_value <= 0.0 {
                        continue;
                    }
                    basis.evaluate_with_aux(swap_rate, Some(annuity), &mut basis_values);
                    let continuation: f64 = basis_values
                        .iter()
                        .zip(&coefficients)
                        .map(|(value, coefficient)| value * coefficient)
                        .sum();
                    if immediate_value > continuation {
                        cashflows[i] = immediate_value;
                        exercise_step_of[i] = exercise_step;
                    }
                }
            }
        }

        // Discount all cashflows to present by the pathwise money-market
        // numéraire: PV = X(t_exercise) / B(t_exercise), with B(0) = 1.
        let mut present_values = vec![0.0; num_paths];
        for i in 0..num_paths {
            let b_exercise = bank_factors[i * stride + exercise_step_of[i]];
            present_values[i] = if b_exercise > 0.0 {
                cashflows[i] / b_exercise
            } else {
                0.0
            };
        }

        Ok(present_values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_models::monte_carlo::pricer::basis::PolynomialBasis;
    use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
    use finstack_quant_models::monte_carlo::traits::Discretization;

    fn pricer(num_paths: usize, antithetic: bool, oos_lsmc: bool) -> SwaptionLsmcPricer {
        SwaptionLsmcPricer::with_config(
            Hw1fMcConfig {
                num_paths,
                antithetic,
                oos_lsmc,
                ..Default::default()
            },
            HullWhite1FProcess::new(HullWhite1FParams::new(0.03, 0.02, 0.03).expect("parameters")),
        )
    }

    // The pre-consolidation generators are intentionally retained only as
    // fixed-seed regression oracles for stream consumption and path arithmetic.
    fn reference_standard_paths(
        pricer: &SwaptionLsmcPricer,
        initial_rate: f64,
        time_grid: &TimeGrid,
    ) -> Result<Vec<Vec<f64>>> {
        let disc = ExactHullWhite1F::new();
        let rng = PhiloxRng::new(pricer.config.seed);
        let num_steps = time_grid.num_steps();

        let mut paths = Vec::with_capacity(pricer.config.num_paths);

        for path_id in 0..pricer.config.num_paths {
            let mut path_rng = rng.substream(path_id as u64);
            let mut rate_path = Vec::with_capacity(num_steps + 1);
            let mut state = vec![initial_rate];
            let mut z = vec![0.0];
            let mut work = vec![];

            rate_path.push(initial_rate);

            for step in 0..num_steps {
                let t = time_grid.time(step);
                let dt = time_grid.dt(step);

                path_rng.fill_std_normals(&mut z).expect("normal draws");
                disc.step(&pricer.hw_process, t, dt, &mut state, &z, &mut work)
                    .expect("valid simulation step");

                rate_path.push(state[0]);
            }

            paths.push(rate_path);
        }

        Ok(paths)
    }

    /// Generate antithetic path pairs (Z, -Z) for variance reduction using a time grid.
    ///
    /// For each random draw Z, generates two paths:
    /// - Original path using Z
    /// - Antithetic path using -Z
    ///
    /// This exploits the negative correlation to reduce variance.
    fn reference_antithetic_paths(
        pricer: &SwaptionLsmcPricer,
        initial_rate: f64,
        time_grid: &TimeGrid,
    ) -> Result<Vec<Vec<f64>>> {
        let disc = ExactHullWhite1F::new();
        let rng = PhiloxRng::new(pricer.config.seed);
        let num_steps = time_grid.num_steps();

        let mut paths = Vec::with_capacity(pricer.config.simulated_path_count());

        for pair_id in 0..pricer.config.num_paths {
            let mut path_rng = rng.substream(pair_id as u64);

            // Generate all random draws for this pair in a single call. The
            // Box-Muller generator caches the second element of each pair in
            // `spare_normal`, so one length-`num_steps` fill yields exactly the
            // same sequence as `num_steps` length-1 fills did — but without the
            // per-step heap allocation.
            let mut z_draws: Vec<f64> = vec![0.0; num_steps];
            path_rng
                .fill_std_normals(&mut z_draws)
                .expect("normal draws");

            // Reusable single-factor innovation buffer (HW1F: one factor).
            let mut z_step = [0.0_f64];

            // Original path using +Z
            let mut state_orig = vec![initial_rate];
            let mut rate_path_orig = Vec::with_capacity(num_steps + 1);
            rate_path_orig.push(initial_rate);

            let mut work = vec![];
            for (step, &z_val) in z_draws.iter().enumerate() {
                let t = time_grid.time(step);
                let dt = time_grid.dt(step);

                z_step[0] = z_val;
                disc.step(
                    &pricer.hw_process,
                    t,
                    dt,
                    &mut state_orig,
                    &z_step,
                    &mut work,
                )
                .expect("valid simulation step");
                rate_path_orig.push(state_orig[0]);
            }

            // Antithetic path using -Z
            let mut state_anti = vec![initial_rate];
            let mut rate_path_anti = Vec::with_capacity(num_steps + 1);
            rate_path_anti.push(initial_rate);

            for (step, &z_val) in z_draws.iter().enumerate() {
                let t = time_grid.time(step);
                let dt = time_grid.dt(step);

                z_step[0] = -z_val; // Negate the random draw
                disc.step(
                    &pricer.hw_process,
                    t,
                    dt,
                    &mut state_anti,
                    &z_step,
                    &mut work,
                )
                .expect("valid simulation step");
                rate_path_anti.push(state_anti[0]);
            }

            paths.push(rate_path_orig);
            paths.push(rate_path_anti);
        }

        Ok(paths)
    }

    fn assert_paths_match_direct(p: &SwaptionLsmcPricer, initial_rate: f64, grid: &TimeGrid) {
        let expected = if p.config.antithetic {
            reference_antithetic_paths(p, initial_rate, grid)
        } else {
            reference_standard_paths(p, initial_rate, grid)
        }
        .expect("direct paths");
        let actual = p
            .generate_rate_paths_with_grid(initial_rate, grid)
            .expect("prepared paths");
        assert_eq!(actual.len(), p.config.simulated_path_count());
        assert_eq!(actual.len(), expected.len());
        for (path_id, (actual_path, expected_path)) in actual.iter().zip(&expected).enumerate() {
            let actual_bits: Vec<_> = actual_path.iter().map(|v| v.to_bits()).collect();
            let expected_bits: Vec<_> = expected_path.iter().map(|v| v.to_bits()).collect();
            assert_eq!(
                actual_bits, expected_bits,
                "seed={}, initial={initial_rate}, antithetic={}, oos={}, path={path_id}",
                p.config.seed, p.config.antithetic, p.config.oos_lsmc,
            );
        }
    }

    #[test]
    fn shared_stepping_preserves_legacy_paths_bit_for_bit() {
        // Odd and even interval counts exercise both Box-Muller spare states;
        // nonuniform intervals catch grid indexing and dt reordering.
        let grids = [
            vec![0.0, 0.7],
            vec![0.0, 0.01, 0.1, 0.6, 1.75],
            vec![0.0, 0.01, 0.1, 0.6, 1.75, 2.0],
        ];
        for times in grids {
            let grid = TimeGrid::from_times(times).expect("grid");
            for seed in [0, 42, u64::MAX] {
                for initial_rate in [-0.01, 0.03] {
                    for antithetic in [false, true] {
                        for oos_lsmc in [false, true] {
                            let mut p = pricer(8, antithetic, oos_lsmc);
                            p.config.seed = seed;
                            assert_paths_match_direct(&p, initial_rate, &grid);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn prepared_paths_preserve_scheduled_parameters_and_rebuilt_grids() {
        // Repeated generation on the same pricer includes equal-length grids
        // with different start times for equal-width intervals and a zero-step
        // grid between nonempty grids. Every request must prepare its own data.
        let grids = [
            TimeGrid::uniform(1.2, 4).expect("uniform grid"),
            TimeGrid::from_times(vec![0.0, 0.1, 0.4, 0.7, 1.2]).expect("first grid"),
            TimeGrid::from_times(vec![0.0, 0.2, 0.5, 0.8, 1.2]).expect("shifted grid"),
            TimeGrid::from_times(vec![0.0]).expect("zero-step grid"),
            TimeGrid::from_times(vec![0.0, 0.07, 0.4, 0.7, 1.0, 1.3]).expect("odd grid"),
        ];
        for kappa in [1e-10, 0.03] {
            let parameters = [
                HullWhite1FParams::with_time_dependent_theta(
                    kappa,
                    0.012,
                    vec![-0.02, 0.04, 0.01, 0.06, -0.01],
                    vec![0.0, 0.08, 0.4, 0.55, 1.05],
                )
                .expect("theta schedule"),
                HullWhite1FParams::with_piecewise_sigma(
                    kappa,
                    vec![0.0, 0.11, 0.7],
                    vec![0.012, 0.021, 0.008],
                    vec![-0.02, 0.04, 0.01, 0.06, -0.01],
                    vec![0.0, 0.08, 0.4, 0.55, 1.05],
                )
                .expect("sigma and theta schedules"),
            ];
            for params in parameters {
                for antithetic in [false, true] {
                    for oos_lsmc in [false, true] {
                        let p = SwaptionLsmcPricer::with_config(
                            Hw1fMcConfig {
                                num_paths: 6,
                                seed: 42,
                                antithetic,
                                oos_lsmc,
                                ..Default::default()
                            },
                            HullWhite1FProcess::new(params.clone()),
                        );
                        for initial_rate in [-0.01, 0.03] {
                            for grid in &grids {
                                assert_paths_match_direct(&p, initial_rate, grid);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn final_exercise_preserves_sparse_itm_and_tiny_positive_payoffs() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        let p = pricer(4, false, false);
        let paths = FlatRatePaths::from_rows(&[vec![0.0, -0.1], vec![0.0, 0.0], vec![0.0, 0.1]]);
        let values = p
            .backward_induction_swaption_grid(
                &paths,
                &|_, r| Ok((r, 1.0, if r > 0.0 { 1e-8 } else { 0.0 })),
                &[1],
                &PolynomialBasis::new(2).expect("valid regression basis"),
                &grid,
            )
            .expect("terminal payoffs");
        assert_eq!(values[0], 0.0);
        assert_eq!(values[1], 0.0);
        assert!((values[2] - 1e-8 * (-0.05_f64).exp()).abs() < 1e-20);
    }

    #[test]
    fn sparse_earlier_regression_retains_terminal_exercise() {
        let grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid");
        let paths = FlatRatePaths::from_rows(&[vec![0.0, 0.0, 0.0]]);
        let values = pricer(1, false, false)
            .backward_induction_swaption_grid(
                &paths,
                &|step, r| Ok((r, 1.0, if step == 1 { 200.0 } else { 100.0 })),
                &[1, 2],
                &PolynomialBasis::new(2).expect("valid regression basis"),
                &grid,
            )
            .expect("sparse policy");
        assert_eq!(values, vec![100.0]);
    }

    #[test]
    fn antithetic_statistics_use_pairs_and_pricing_streams_only() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        for oos in [false, true] {
            let estimate = pricer(64, true, oos)
                .price_bermudan_with_grid(
                    |_, r| Ok((r, 1.0, ((0.03 + r) * 0.5).exp() * (100.0 + 100.0 * r))),
                    0.03,
                    &grid,
                    &[1],
                    &PolynomialBasis::new(2).expect("valid regression basis"),
                    Currency::USD,
                )
                .expect("paired estimate");
            assert!((estimate.mean.amount() - 103.0).abs() < 1e-12);
            assert!(estimate.stderr < 1e-12);
            assert!(estimate.std_dev.expect("stddev") < 1e-12);
            assert!((estimate.ci_95.0.amount() - 103.0).abs() < 1e-12);
            assert!((estimate.ci_95.1.amount() - 103.0).abs() < 1e-12);
            assert_eq!(estimate.num_paths, if oos { 32 } else { 64 });
            assert_eq!(estimate.num_simulated_paths, estimate.num_paths * 2);
        }
    }

    #[test]
    fn independent_statistics_match_discounted_path_payoffs() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        let p = pricer(64, false, false);
        let paths = p.generate_rate_paths_with_grid(0.03, &grid).expect("paths");
        let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
        for path in paths.iter() {
            stats
                .update(100.0 + 100.0 * path[1])
                .expect("finite payoff");
        }
        let estimate = p
            .price_bermudan_with_grid(
                |_, r| Ok((r, 1.0, ((0.03 + r) * 0.5).exp() * (100.0 + 100.0 * r))),
                0.03,
                &grid,
                &[1],
                &PolynomialBasis::new(2).expect("valid regression basis"),
                Currency::USD,
            )
            .expect("independent estimate");
        assert!(
            (estimate.mean.amount() - stats.get_mean().expect("finite mean").expect("64 paths"))
                .abs()
                < 1e-12
        );
        assert!(
            (estimate.stderr
                - stats
                    .get_stderr()
                    .expect("finite stderr")
                    .expect("64 paths"))
            .abs()
                < 1e-12
        );
        assert_eq!(estimate.num_paths, 64);
        assert_eq!(estimate.num_simulated_paths, 64);
    }

    #[test]
    fn pricing_streams_cannot_change_fitted_exercise_policy() {
        // Train streams all continue to 100. Price streams can pay either 1
        // or 1,000 at expiry; neither may affect the shared decision to reject
        // 60 at the earlier date. Adjacent antithetic legs stay in one group.
        let grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid");
        let rows: Vec<_> = (0..64)
            .map(|i| vec![0.0, 0.0, if (i / 2) % 2 == 0 { 0.0 } else { 1.0 }])
            .collect();
        let paths = FlatRatePaths::from_rows(&rows);
        let p = pricer(32, true, true);
        for price_terminal in [1.0, 1000.0] {
            let values = p
                .backward_induction_swaption_grid(
                    &paths,
                    &|step, r| {
                        Ok((
                            r,
                            1.0,
                            if step == 1 {
                                60.0
                            } else if r == 0.0 {
                                100.0
                            } else {
                                price_terminal
                            },
                        ))
                    },
                    &[1, 2],
                    &PolynomialBasis::new(1).expect("valid regression basis"),
                    &grid,
                )
                .expect("split policy");
            for (i, value) in values.iter().enumerate() {
                let expected = if p.config.split().is_price(i) {
                    price_terminal * (-0.25_f64).exp()
                } else {
                    100.0
                };
                assert!((value - expected).abs() < 1e-10);
            }
        }
    }
}
