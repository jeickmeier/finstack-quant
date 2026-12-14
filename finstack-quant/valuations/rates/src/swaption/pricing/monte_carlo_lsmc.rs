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
//! - Regression on the supplied swap-rate basis

use super::capture::{Settlement, SwaptionCapture};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::pricer::basis::BasisFunctions;
use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, FittedHullWhiteStep};
use finstack_quant_models::rates::hw1f::{Hw1fMcConfig, money_estimate_from_pairs};
use std::collections::BTreeMap;

/// Contiguous row-major storage for simulated short-rate paths, replacing
/// `Vec<Vec<f64>>` (one heap allocation per path) with a single flat buffer.
struct FlatRatePaths {
    data: Vec<f64>,
    log_banks: Vec<f64>,
    stride: usize,
    num_paths: usize,
}

impl FlatRatePaths {
    fn new(num_paths: usize, stride: usize) -> Self {
        Self {
            data: vec![0.0; num_paths * stride],
            log_banks: vec![0.0; num_paths * stride],
            stride,
            num_paths,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.num_paths
    }

    #[inline]
    fn iter(&self) -> impl Iterator<Item = &[f64]> {
        self.data.chunks_exact(self.stride)
    }

    #[cfg(test)]
    fn from_rows(rows: &[Vec<f64>], grid: &TimeGrid) -> Self {
        let stride = rows.first().map_or(0, Vec::len);
        let mut data = Vec::with_capacity(rows.len() * stride);
        for row in rows {
            assert_eq!(row.len(), stride);
            data.extend_from_slice(row);
        }
        Self {
            log_banks: rows
                .iter()
                .flat_map(|r| {
                    let mut logs = vec![0.0];
                    for (i, pair) in r.windows(2).enumerate() {
                        logs.push(logs[i] + (pair[0] + pair[1]) * 0.5 * grid.dt(i));
                    }
                    logs
                })
                .collect(),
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
    model: FittedHullWhite,
    // Only cash-settled Bermudans pay the exercise-date amount in cash.
    cash_dates: BTreeMap<usize, Date>,
}

impl SwaptionLsmcPricer {
    /// Create a new pricer.
    ///
    /// # Arguments
    ///
    /// * `config` - Monte Carlo settings; `num_paths` independent estimators
    ///   (each simulated as a `(Z, -Z)` pair when `antithetic` is set), `seed`
    ///   the Philox root seed.
    /// * `model` - Hull–White dynamics fitted to the dated discount curve.
    pub fn with_config(config: Hw1fMcConfig, model: FittedHullWhite) -> Self {
        Self {
            config,
            model,
            cash_dates: BTreeMap::new(),
        }
    }

    pub(super) fn with_cash_dates(mut self, dates: impl Iterator<Item = (usize, Date)>) -> Self {
        self.cash_dates.extend(dates);
        self
    }

    /// Price a Bermudan swaption using a custom time grid with exact exercise indices.
    ///
    /// This variant allows precise alignment of the time grid with exercise dates,
    /// avoiding the rounding errors that can occur with uniform grids.
    ///
    /// # Arguments
    ///
    /// * `exercise_value` - Deterministic callback receiving the grid index and decimal short rate; returns the par swap rate, fixed-leg annuity and total immediate exercise value in `currency`.
    ///   Event projections may evaluate the callback again on a retained pricing state.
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
        let mut recorder = SwaptionCapture::new(
            &self.config,
            currency,
            time_grid,
            "hull_white_swaption",
            || vec!["short_rate".into(), "log_bank".into()],
        )?;
        if let Some(capture) = &mut recorder {
            self.model.record_parameters(capture.recorder.dataset_mut());
        }
        let paths = self.generate_rate_paths_with_grid(time_grid)?;

        // Step 2: Backward induction with exact exercise indices
        let values = self.backward_induction_swaption_grid(
            &paths,
            &exercise_value,
            exercise_indices,
            basis,
            time_grid,
            recorder,
        )?;

        // Each antithetic pair is one estimator; train-only streams do not
        // contribute to the price or its sampling statistics.
        money_estimate_from_pairs(&values, self.config.split(), 1.0, currency)
    }

    /// Generate short rate paths using a custom time grid.
    ///
    /// If antithetic variates are enabled, generates paired paths (Z, -Z)
    /// which reduces variance through negative correlation.
    fn generate_rate_paths_with_grid(&self, time_grid: &TimeGrid) -> Result<FlatRatePaths> {
        if self.config.num_paths > finstack_quant_models::monte_carlo::engine::MAX_NUM_PATHS {
            return Err(finstack_quant_core::Error::Validation(
                "Swaption path count exceeds the simulation limit".into(),
            ));
        }
        let stride = time_grid.times().len();
        let num_paths = self.config.simulated_path_count();
        let bytes = num_paths as u128 * stride as u128 * (2 * size_of::<f64>()) as u128
            + time_grid.num_steps() as u128
                * (size_of::<FittedHullWhiteStep>() + 2 * size_of::<f64>()) as u128;
        if bytes > MAX_WORKSPACE_BYTES as u128 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Swaption path storage exceeds {MAX_WORKSPACE_BYTES} bytes"
            )));
        }
        let intervals = self.model.prepare_grid(time_grid)?;
        let r0 = self.model.get_initial_rate()?;
        let rng = PhiloxRng::new(self.config.seed);
        let multiplicity = self.config.split().multiplicity;
        let mut paths = FlatRatePaths::new(num_paths, stride);
        let mut draws = vec![0.0; 2 * intervals.len()];
        for group in 0..self.config.num_paths {
            let mut stream = rng.substream(group as u64);
            stream.fill_std_normals(&mut draws)?;
            for leg in 0..multiplicity {
                let sign = if leg == 0 { 1.0 } else { -1.0 };
                let row = (group * multiplicity + leg) * stride;
                let mut x = 0.0;
                let mut log_bank = 0.0;
                paths.data[row] = r0;
                for (i, step) in intervals.iter().enumerate() {
                    let (next, increment) =
                        step.advance(x, sign * draws[2 * i], sign * draws[2 * i + 1])?;
                    x = next;
                    log_bank += increment;
                    paths.data[row + i + 1] = step.short_rate(x);
                    paths.log_banks[row + i + 1] = log_bank;
                }
            }
        }
        Ok(paths)
    }

    /// Perform backward induction for swaptions using a time grid.
    ///
    /// # Discounting Convention
    ///
    /// This pricer discounts realised cashflows by the **pathwise
    /// money-market numéraire** `B(t)` using the joint Hull–White integrated-rate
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
    ///
    fn backward_induction_swaption_grid<B, E>(
        &self,
        paths: &FlatRatePaths,
        exercise_value: &E,
        exercise_steps: &[usize],
        basis: &B,
        time_grid: &TimeGrid,
        mut recorder: Option<SwaptionCapture>,
    ) -> Result<Vec<f64>>
    where
        B: BasisFunctions,
        E: Fn(usize, f64) -> Result<(f64, f64, f64)>,
    {
        let num_paths = paths.len();
        let stride = paths.stride;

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

        let mut continuation_at = |swap_rate, annuity, coefficients: &[f64]| -> f64 {
            basis.evaluate_with_aux(swap_rate, Some(annuity), &mut basis_values);
            basis_values
                .iter()
                .zip(coefficients)
                .map(|(value, coefficient)| value * coefficient)
                .sum()
        };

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
                    let discount = (paths.log_banks[row + exercise_step]
                        - paths.log_banks[row + exercise_step_of[i]])
                        .exp();
                    let discounted_cf = cashflows[i] * discount;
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
                    let continuation = continuation_at(swap_rate, annuity, &coefficients);
                    if immediate_value > continuation {
                        cashflows[i] = immediate_value;
                        exercise_step_of[i] = exercise_step;
                    }
                }
                if let Some(rec) = &mut recorder {
                    rec.freeze(exercise_step, Some(coefficients));
                }
            } else if let Some(rec) = &mut recorder {
                rec.freeze(exercise_step, None);
            }
        }

        // Discount all cashflows to present by the pathwise money-market
        // numéraire: PV = X(t_exercise) / B(t_exercise), with B(0) = 1.
        let mut present_values = vec![0.0; num_paths];
        for i in 0..num_paths {
            present_values[i] =
                cashflows[i] * (-paths.log_banks[i * stride + exercise_step_of[i]]).exp();
        }

        if let Some(capture) = recorder {
            capture.finish(
                time_grid,
                &present_values,
                1.0,
                |i| {
                    let step = exercise_step_of[i];
                    Settlement {
                        step,
                        amount: cashflows[i],
                        exercise: cashflows[i],
                        cash: self
                            .cash_dates
                            .get(&step)
                            .map(|&date| (date, (-paths.log_banks[i * stride + step]).exp())),
                    }
                },
                |i, path, last| {
                    for step in 0..=last {
                        let index = i * stride + step;
                        path.point(
                            time_grid.time(step),
                            &[paths.data[index], paths.log_banks[index]],
                            None,
                        );
                    }
                },
                |i, step, coefficients| {
                    let Some(coefficients) = coefficients else {
                        // The pricing kernel skipped this decision.
                        return Ok((None, None));
                    };
                    let (rate, annuity, immediate) =
                        exercise_value(step, paths.data[i * stride + step])?;
                    let continuation =
                        (immediate > 0.0).then(|| continuation_at(rate, annuity, coefficients));
                    Ok((Some(immediate), continuation))
                },
            );
        }
        Ok(present_values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_models::monte_carlo::pricer::basis::PolynomialBasis;

    fn flat_model() -> FittedHullWhite {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("FLAT")
                .base_date(as_of)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 1.0), (10.0, (-0.3_f64).exp())])
                .build()
                .expect("curve");
        FittedHullWhite::new(
            finstack_quant_models::rates::hull_white::HullWhiteParams::constant(0.03, 0.02)
                .expect("parameters"),
            std::sync::Arc::new(curve),
            as_of,
        )
        .expect("fitted")
    }

    #[test]
    fn path_storage_is_checked_before_allocating_antithetic_legs() {
        let grid = TimeGrid::uniform(1.0, 20).expect("grid");
        for count in [1_000_000, usize::MAX] {
            assert!(
                pricer(count, true, false)
                    .generate_rate_paths_with_grid(&grid)
                    .is_err()
            );
        }
    }

    fn pricer(num_paths: usize, antithetic: bool, oos_lsmc: bool) -> SwaptionLsmcPricer {
        SwaptionLsmcPricer::with_config(
            Hw1fMcConfig {
                num_paths,
                antithetic,
                oos_lsmc,
                ..Default::default()
            },
            flat_model(),
        )
    }

    #[test]
    fn joint_simulation_reprices_flat_curve_with_one_step() {
        let grid = TimeGrid::uniform(5.0, 1).expect("grid");
        let p = pricer(10000, true, false);
        let paths = p.generate_rate_paths_with_grid(&grid).expect("paths");
        let pv = paths
            .log_banks
            .chunks_exact(2)
            .map(|bank| (-bank[1]).exp())
            .sum::<f64>()
            / paths.len() as f64;
        assert!((pv - (-0.15_f64).exp()).abs() < 0.001);
    }

    #[test]
    fn final_exercise_preserves_sparse_itm_and_tiny_positive_payoffs() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        let p = pricer(4, false, false);
        let paths =
            FlatRatePaths::from_rows(&[vec![0.0, -0.1], vec![0.0, 0.0], vec![0.0, 0.1]], &grid);
        let values = p
            .backward_induction_swaption_grid(
                &paths,
                &|_, r| Ok((r, 1.0, if r > 0.0 { 1e-8 } else { 0.0 })),
                &[1],
                &PolynomialBasis::new(2).expect("valid regression basis"),
                &grid,
                None,
            )
            .expect("terminal payoffs");
        assert_eq!(values[0], 0.0);
        assert_eq!(values[1], 0.0);
        assert!((values[2] - 1e-8 * (-0.05_f64).exp()).abs() < 1e-20);
    }

    #[test]
    fn sparse_earlier_regression_retains_terminal_exercise() {
        let grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid");
        let paths = FlatRatePaths::from_rows(&[vec![0.0, 0.0, 0.0]], &grid);
        let values = pricer(1, false, false)
            .backward_induction_swaption_grid(
                &paths,
                &|step, r| Ok((r, 1.0, if step == 1 { 200.0 } else { 100.0 })),
                &[1, 2],
                &PolynomialBasis::new(2).expect("valid regression basis"),
                &grid,
                None,
            )
            .expect("sparse policy");
        assert_eq!(values, vec![100.0]);
    }

    #[test]
    fn antithetic_statistics_use_pairs_and_pricing_streams_only() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        for oos in [false, true] {
            let pricer = pricer(64, true, oos);
            let paths = pricer.generate_rate_paths_with_grid(&grid).expect("paths");
            let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
            for (group, (rates, banks)) in paths
                .data
                .chunks_exact(4)
                .zip(paths.log_banks.chunks_exact(4))
                .enumerate()
            {
                if oos && group.is_multiple_of(2) {
                    continue;
                }
                // At one-year maturity these are the two discounted legs
                // of one independent estimator, each with its own bank account.
                let payoff = |leg: usize| (100.0 + 100.0 * rates[leg]) * (-banks[leg]).exp();
                stats.update(0.5 * (payoff(1) + payoff(3))).expect("pair");
            }
            let mean = stats.get_mean().expect("mean").expect("pricing pairs");
            let std_dev = stats.get_std_dev().expect("variance").expect("sample");
            let stderr = stats.get_stderr().expect("stderr").expect("sample");
            let width = stats
                .get_ci_half_width(0.05)
                .expect("95% band")
                .expect("sample");
            let estimate = pricer
                .price_bermudan_with_grid(
                    |_, r| Ok((r, 1.0, 100.0 + 100.0 * r)),
                    &grid,
                    &[1],
                    &PolynomialBasis::new(2).expect("valid regression basis"),
                    Currency::USD,
                )
                .expect("paired estimate");
            assert!((estimate.mean.amount() - mean).abs() < 1e-12);
            assert!((estimate.stderr.expect("sampled estimate") - stderr).abs() < 1e-12);
            assert!((estimate.std_dev.expect("stddev") - std_dev).abs() < 1e-12);
            assert!(
                (estimate.ci_95.expect("sampled estimate").0.amount() - (mean - width)).abs()
                    < 1e-12
            );
            assert!(
                (estimate.ci_95.expect("sampled estimate").1.amount() - (mean + width)).abs()
                    < 1e-12
            );
            assert_eq!(estimate.num_paths, if oos { 32 } else { 64 });
            assert_eq!(estimate.num_simulated_paths, estimate.num_paths * 2);
        }
    }

    #[test]
    fn independent_statistics_match_discounted_path_payoffs() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        let p = pricer(64, false, false);
        let paths = p.generate_rate_paths_with_grid(&grid).expect("paths");
        let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
        for (i, path) in paths.iter().enumerate() {
            stats
                .update((100.0 + 100.0 * path[1]) * (-paths.log_banks[i * 2 + 1]).exp())
                .expect("finite payoff");
        }
        let estimate = p
            .price_bermudan_with_grid(
                |_, r| Ok((r, 1.0, 100.0 + 100.0 * r)),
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
            (estimate.stderr.expect("sampled estimate")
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
        let paths = FlatRatePaths::from_rows(&rows, &grid);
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
                    None,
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

    #[test]
    fn capture_streams_many_exercise_dates_without_retaining_decision_histories() -> Result<()> {
        use finstack_quant_models::capture::{
            CaptureRequest, PathRequest, with_capture, with_path_chunks,
        };
        use std::{cell::Cell, rc::Rc};

        // Before bounded projection 6.4 million exercise observations alone
        // exceeded 512 MB, even when no events were requested.
        const LEGS: usize = 100_002;
        let pricer = pricer(LEGS / 2, true, false);
        let grid = TimeGrid::uniform(4.0, 64)?;
        let steps = (1..=grid.num_steps()).collect::<Vec<_>>();
        let paths = FlatRatePaths::new(LEGS, steps.len() + 1);
        let basis = PolynomialBasis::new(2)?;
        for events in [false, true] {
            let request = CaptureRequest {
                paths: Some(PathRequest {
                    states: false,
                    events,
                    cashflows: false,
                    ..PathRequest::all()
                }),
                tree: None,
            };
            let next = Rc::new(Cell::new(0));
            let received = Rc::clone(&next);
            let (values, capture) = with_path_chunks(
                move |chunk| {
                    assert_eq!(chunk.chunk_start, Some(received.get()));
                    for path in chunk.paths {
                        assert_eq!(path.path_id, received.get());
                        assert_eq!(path.settlement, Some(0.0));
                        assert_eq!(path.pv, 0.0);
                        assert!(path.times.is_empty());
                        assert_eq!(path.events.len(), if events { 64 } else { 0 });
                        if events {
                            assert_eq!(path.events[0].kind, "insufficient_training");
                            assert_eq!(path.events[63].kind, "expire");
                            assert_eq!(path.events[63].value, Some(0.0));
                        }
                        received.set(received.get() + 1);
                    }
                    Ok(())
                },
                || {
                    with_capture(Some(&request), || {
                        let recorder = SwaptionCapture::new(
                            &pricer.config,
                            Currency::USD,
                            &grid,
                            "hull_white_swaption",
                            || vec!["short_rate".into(), "log_bank".into()],
                        )?;
                        pricer.backward_induction_swaption_grid(
                            &paths,
                            &|_, rate| Ok((rate, 1.0, 0.0)),
                            &steps,
                            &basis,
                            &grid,
                            recorder,
                        )
                    })
                },
            )?;
            assert_eq!(values, vec![0.0; LEGS]);
            let capture = capture.expect("requested");
            assert!(capture.error.is_none(), "{:?}", capture.error);
            assert_eq!(capture.streamed_paths, LEGS);
            assert_eq!(next.get(), LEGS);
        }
        Ok(())
    }

    #[test]
    fn capture_projects_only_reachable_exercise_decisions() -> Result<()> {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let pricer = pricer(128, true, true);
        let grid = TimeGrid::uniform(1.5, 3)?;
        let basis = PolynomialBasis::new(1)?;
        let price = || {
            pricer.price_bermudan_with_grid(
                |step, rate| Ok((rate, 1.0, if step == 2 { 100.0 } else { 1.0 })),
                &grid,
                &[1, 2, 3],
                &basis,
                Currency::USD,
            )
        };
        let expected = price()?;
        let request = CaptureRequest {
            paths: Some(PathRequest::all().with_payoffs()),
            tree: None,
        };
        let (price, capture) = with_capture(Some(&request), price)?;
        assert_eq!(price.mean, expected.mean);
        assert_eq!(price.stderr, expected.stderr);
        for path in capture.expect("requested").paths.expect("paths").paths {
            assert_eq!(path.events.len(), 2);
            assert_eq!(path.events[0].kind, "continue");
            assert!(path.events[0].continuation.expect("fit") > 1.0);
            assert_eq!(path.events[1].kind, "exercise");
            assert!(path.events[1].continuation.expect("fit") < 100.0);
            assert_eq!(path.events[1].value, Some(100.0));
            assert_eq!(path.settlement, Some(100.0));
            assert_eq!(path.payoffs, vec![None, None, Some(100.0)]);
            assert!(path.cashflows.is_empty());
        }
        Ok(())
    }

    #[test]
    fn capture_reports_held_out_estimator_streams_and_terminal_payoffs() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let pricer = pricer(64, true, true);
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).unwrap();
        let price = || {
            pricer.price_bermudan_with_grid(
                |_, r| Ok((r, 1.0, 100.0 + r)),
                &grid,
                &[1],
                &PolynomialBasis::new(2).unwrap(),
                Currency::USD,
            )
        };
        let plain = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let (estimate, result) = with_capture(Some(&request), price).unwrap();
        assert_eq!(estimate.mean, plain.mean);
        assert_eq!(estimate.stderr, plain.stderr);
        let paths = result.unwrap().paths.unwrap();
        assert_eq!(paths.paths.len(), 64);
        for path in paths.paths {
            assert_eq!((path.outcomes["simulation_path_id"] as usize / 2) % 2, 1);
            let event = path.events.last().unwrap();
            assert_eq!(event.kind, "exercise");
            assert_eq!(event.exercise.unwrap() * (-path.states[3]).exp(), path.pv);
        }
    }
}
