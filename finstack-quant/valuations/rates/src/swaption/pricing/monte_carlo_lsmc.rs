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
//! - Regression on the standardized, centered Hull–White factor

use super::capture::{Settlement, SwaptionCapture};
use super::lmm_bermudan::LsmcDateDiagnostic;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::capture::path_request;
use finstack_quant_models::monte_carlo::pricer::polynomial::{
    PolynomialDegree, StandardizedPolynomialPolicy,
};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, FittedHullWhiteStep};
use finstack_quant_models::rates::hw1f::{Hw1fMcConfig, discount_cash, money_estimate_from_pairs};
use std::collections::BTreeMap;

/// Contiguous row-major storage for simulated short-rate paths, replacing
/// `Vec<Vec<f64>>` (one heap allocation per path) with a single flat buffer.
struct FlatRatePaths {
    // Keep the factor before adding the deterministic rate shift.
    data: Vec<f64>,
    shift: Vec<f64>,
    // Integral over the interval ending at this node, zero at the origin.
    // Subtracting rounded cumulative logs would lose small later moves.
    log_increments: Vec<f64>,
    stride: usize,
    num_paths: usize,
}

impl FlatRatePaths {
    fn new(num_paths: usize, stride: usize) -> Self {
        Self {
            data: vec![0.0; num_paths * stride],
            shift: vec![0.0; stride],
            log_increments: vec![0.0; num_paths * stride],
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

    fn log_bank(&self, path: usize, step: usize) -> Result<f64> {
        let start = path * self.stride;
        neumaier_sum(self.log_increments[start..=start + step].iter().copied())
    }
}

/// Complete Hull–White LSMC run output including per-group held-out PV
/// observations, origin-exercise decision, and per-date regression diagnostics.
pub(crate) struct HwLsmcRunOutput {
    /// Fixed-sample money estimate over the pricing streams.
    pub(crate) estimate: MoneyEstimate,
    /// Per-group held-out PV observations (`None` when frozen origin exercise skipped pricing draws).
    pub(crate) observations: Option<Vec<f64>>,
    /// Count of training base groups.
    pub(crate) train_groups: usize,
    /// Whether an eligible origin right existed and exercised (`Some(true)`) or held (`Some(false)`).
    pub(crate) origin_exercised: Option<bool>,
    /// Per-date continuation regression coverage and fit diagnostics for interior exercises.
    pub(crate) date_diagnostics: Vec<LsmcDateDiagnostic>,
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
    /// * `exercise_value` - Deterministic callback receiving the grid index and decimal short rate; returns the par swap rate and total immediate exercise value in `currency`.
    ///   Event projections may evaluate the callback again on a retained pricing state.
    /// * `time_grid` - Custom time grid (should include exercise dates exactly)
    /// * `exercise_indices` - Exact step indices for exercise dates
    /// * `basis` - Literal degree 0 through 3 of the standardized centered-factor polynomial.
    /// * `currency` - Currency for result
    ///
    /// # Returns
    ///
    /// Statistical estimate of Bermudan swaption value. Antithetic pair means
    /// are independent estimators; with `oos_lsmc`, only pricing streams enter
    /// the estimate. Earlier exercise dates with fewer than `max(2, num_basis)` distinct
    /// in-the-money training paths are skipped (a conservative no-early-exercise
    /// policy); final exercise always uses the pathwise positive payoff.
    ///
    /// # Errors
    ///
    /// Returns an error for no paths, no pricing streams in split-sample mode,
    /// exercise indices outside the grid, excessive storage, a nonfinite rate or
    /// immediate amount, or an exercise callback/regression failure.
    #[cfg(test)]
    pub fn price_bermudan_with_grid<E>(
        &self,
        exercise_value: E,
        time_grid: &TimeGrid,
        exercise_indices: &[usize],
        basis: PolynomialDegree,
        currency: Currency,
    ) -> Result<MoneyEstimate>
    where
        E: Fn(usize, f64) -> Result<(f64, f64)>,
    {
        self.price_bermudan_with_grid_observations(
            exercise_value,
            time_grid,
            exercise_indices,
            basis,
            currency,
            None,
        )
        .map(|out| out.estimate)
    }

    /// Price a Bermudan swaption with optional origin exercise freeze and return
    /// the [`HwLsmcRunOutput`] with [`MoneyEstimate`], per-group held-out PV
    /// observations, and per-date LSMC coverage/fit diagnostics (Rec 08 Cl. 9, 11).
    ///
    /// # Arguments
    ///
    /// * `exercise_value` - Deterministic callback returning `(swap_rate, exercise_pv)`.
    /// * `time_grid` - Exercise-aligned simulation time grid.
    /// * `exercise_indices` - Exact grid indices for future exercise dates.
    /// * `basis` - Standardized polynomial regression degree (`0..=3`).
    /// * `currency` - Currency of the payoff.
    /// * `origin_exercise_value` - Optional immediate exercise value at `t = 0`
    ///   when `as_of` is a live exercise date; frozen against mean training
    ///   continuation before held-out pricing.
    ///
    /// # Errors
    ///
    /// Propagates grid, storage, callback, regression, and estimator errors.
    pub(crate) fn price_bermudan_with_grid_observations<E>(
        &self,
        exercise_value: E,
        time_grid: &TimeGrid,
        exercise_indices: &[usize],
        basis: PolynomialDegree,
        currency: Currency,
        origin_exercise_value: Option<f64>,
    ) -> Result<HwLsmcRunOutput>
    where
        E: Fn(usize, f64) -> Result<(f64, f64)>,
    {
        if self.config.num_paths == 0 || (self.config.oos_lsmc && self.config.num_paths < 2) {
            return Err(finstack_quant_core::Error::Validation(
                "swaption LSMC requires at least one pricing stream".into(),
            ));
        }
        if exercise_indices
            .iter()
            .any(|&step| step > time_grid.get_num_steps())
        {
            return Err(finstack_quant_core::Error::Validation(
                "swaption exercise index lies outside the simulation grid".into(),
            ));
        }

        self.check_path_storage(time_grid, exercise_indices.len(), basis)?;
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
        let (mut values, date_diagnostics) = self.backward_induction_swaption_grid(
            &paths,
            &exercise_value,
            exercise_indices,
            basis,
            time_grid,
            recorder,
        )?;

        let split = self.config.split();
        let train_groups = if split.oos_lsmc {
            self.config.num_paths.div_ceil(2)
        } else {
            self.config.num_paths
        };
        let mut origin_exercised = None;
        // Rec 08 Cl. 9: freeze origin exercise decision against mean training
        // continuation before evaluating held-out pricing paths (strict `>`).
        if let Some(origin_ev) = origin_exercise_value {
            let mut train_sum = 0.0_f64;
            let mut train_count = 0_usize;
            for (i, &val) in values.iter().enumerate() {
                if split.is_train(i) {
                    train_sum += val;
                    train_count += 1;
                }
            }
            let train_mean = if train_count > 0 {
                train_sum / train_count as f64
            } else {
                0.0
            };
            let exercised = origin_ev > train_mean && origin_ev > 0.0;
            origin_exercised = Some(exercised);
            if exercised {
                values.fill(origin_ev);
            }
            if path_request().is_some_and(|r| r.events) {
                let decision = if exercised { "exercise" } else { "hold" };
                let value = train_mean.max(origin_ev);
                finstack_quant_models::capture::publish_event(
                    finstack_quant_models::capture::PricingEvent {
                        step: 0,
                        time: 0.0,
                        kind: decision.into(),
                        value: Some(value),
                        exercise: Some(origin_ev),
                        continuation: Some(train_mean),
                    },
                );
            }
            if exercised {
                let est = MoneyEstimate::deterministic(
                    finstack_quant_core::money::Money::from_model_value(origin_ev, currency)?,
                );
                return Ok(HwLsmcRunOutput {
                    estimate: est,
                    observations: None,
                    train_groups,
                    origin_exercised,
                    date_diagnostics,
                });
            }
        }

        let mut group_observations = Vec::new();
        for (pair_idx, chunk) in values.chunks(split.multiplicity).enumerate() {
            let first_path = pair_idx * split.multiplicity;
            if split.oos_lsmc && split.is_train(first_path) {
                continue;
            }
            let group_pv = chunk.iter().sum::<f64>() / chunk.len() as f64;
            group_observations.push(group_pv);
        }

        // Each antithetic pair is one estimator; train-only streams do not
        // contribute to the price or its sampling statistics.
        let est = money_estimate_from_pairs(&values, split, 1.0, currency)?;
        Ok(HwLsmcRunOutput {
            estimate: est,
            observations: Some(group_observations),
            train_groups,
            origin_exercised,
            date_diagnostics,
        })
    }

    fn training_paths(&self) -> usize {
        let split = self.config.split();
        let groups = if split.oos_lsmc {
            self.config.num_paths.div_ceil(2)
        } else {
            self.config.num_paths
        };
        groups * split.multiplicity
    }

    // Admit path-sized buffers before the recorder multiplies the group
    // count by the number of legs or allocates a sample selection.
    fn check_path_storage(
        &self,
        grid: &TimeGrid,
        exercises: usize,
        basis: PolynomialDegree,
    ) -> Result<()> {
        if self.config.num_paths > finstack_quant_models::monte_carlo::engine::MAX_NUM_PATHS {
            return Err(finstack_quant_core::Error::Validation(
                "Swaption path count exceeds the simulation limit".into(),
            ));
        }
        let stride = grid.get_times().len() as u128;
        let paths = self.config.simulated_path_count();
        let scalar = size_of::<f64>() as u128;
        let fixed = stride * (1 + 2 * paths as u128) * scalar;
        let simulation = grid.get_num_steps() as u128
            * (size_of::<FittedHullWhiteStep>() + 2 * size_of::<f64>()) as u128;
        // Cash, stopping index, PV, cached exercise and interval accumulator.
        let per_path = 3 * size_of::<f64>() + size_of::<usize>() + size_of::<NeumaierAccumulator>();
        // X and y, plus one standardization column and the augmented
        // polynomial design for a nonconstant continuation regression.
        let columns = if basis == PolynomialDegree::Intercept {
            2
        } else {
            basis as u128 + 5
        };
        let backward = paths as u128 * per_path as u128
            + exercises as u128 * size_of::<usize>() as u128
            + self.training_paths() as u128 * columns * scalar;
        let capture = if let Some(request) = path_request() {
            let priced = if self.config.oos_lsmc {
                paths - self.training_paths()
            } else {
                paths
            };
            request.storage_bytes(priced, grid.get_num_steps(), 2, false)? as u128 + stride * scalar
        } else {
            0
        };
        let bytes = fixed + capture + simulation.max(backward);
        if bytes > MAX_WORKSPACE_BYTES as u128 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Swaption path storage exceeds {MAX_WORKSPACE_BYTES} bytes"
            )));
        }
        Ok(())
    }

    /// Generate paired paths (Z, -Z) when antithetic sampling is enabled.
    fn generate_rate_paths_with_grid(&self, time_grid: &TimeGrid) -> Result<FlatRatePaths> {
        let stride = time_grid.get_times().len();
        let num_paths = self.config.simulated_path_count();
        let intervals = self.model.prepare_grid(time_grid)?;
        let r0 = self.model.get_initial_rate()?;
        let rng = PhiloxRng::with_stream(self.config.seed, 0);
        let multiplicity = self.config.split().multiplicity;
        let mut paths = FlatRatePaths::new(num_paths, stride);
        paths.shift[0] = r0;
        for (index, step) in intervals.iter().enumerate() {
            paths.shift[index + 1] = step.short_rate(0.);
        }
        let mut draws = vec![0.0; 2 * intervals.len()];
        for group in 0..self.config.num_paths {
            let mut stream = rng.substream(group as u64);
            stream.fill_std_normals(&mut draws)?;
            for leg in 0..multiplicity {
                let sign = if leg == 0 { 1.0 } else { -1.0 };
                let row = (group * multiplicity + leg) * stride;
                let mut x = 0.0;
                for (i, step) in intervals.iter().enumerate() {
                    let (next, increment) =
                        step.advance(x, sign * draws[2 * i], sign * draws[2 * i + 1])?;
                    x = next;
                    paths.data[row + i + 1] = x;
                    paths.log_increments[row + i + 1] = increment;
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
    fn backward_induction_swaption_grid<E>(
        &self,
        paths: &FlatRatePaths,
        exercise_value: &E,
        exercise_steps: &[usize],
        basis: PolynomialDegree,
        time_grid: &TimeGrid,
        mut recorder: Option<SwaptionCapture<1>>,
    ) -> Result<(Vec<f64>, Vec<LsmcDateDiagnostic>)>
    where
        E: Fn(usize, f64) -> Result<(f64, f64)>,
    {
        let num_paths = paths.len();
        let stride = paths.stride;
        let exercise_cash = |step, rate| -> Result<f64> {
            let (swap_rate, cash) = exercise_value(step, rate)?;
            if !swap_rate.is_finite() || !cash.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Swaption exercise requires finite swap rate and cash at step {step}"
                )));
            }
            Ok(cash)
        };

        // Track the currently selected exercise and its undiscounted cash.
        let mut cashflows = vec![0.0; num_paths];
        let mut exercise_step_of = vec![0usize; num_paths];

        let mut sorted_exercise_steps = exercise_steps.to_vec();
        sorted_exercise_steps.sort_unstable();
        sorted_exercise_steps.dedup();
        sorted_exercise_steps.reverse();

        // Final exercise is a pathwise payoff, not a continuation regression.
        // Even a single rare ITM path must receive its terminal cashflow.
        let Some((&terminal_step, earlier_steps)) = sorted_exercise_steps.split_first() else {
            return Ok((cashflows, Vec::new()));
        };
        for (i, path) in paths.iter().enumerate() {
            cashflows[i] = exercise_cash(
                terminal_step,
                paths.shift[terminal_step] + path[terminal_step],
            )?
            .max(0.0);
            exercise_step_of[i] = terminal_step;
        }
        let split = self.config.split();

        // Pre-allocate regression and per-step cached exercise-evaluation
        // buffers so training paths are not evaluated twice per exercise step.
        let mut regression_x = Vec::with_capacity(self.training_paths());
        let mut regression_y = Vec::with_capacity(self.training_paths());
        let mut train_evals = vec![0.; num_paths];
        let mut date_diagnostics = Vec::with_capacity(earlier_steps.len());
        let active: &[usize] = if basis == PolynomialDegree::Intercept {
            &[]
        } else {
            &[0]
        };
        let required = (basis as usize + 1).max(2);
        let mut continuation_banks = vec![NeumaierAccumulator::new(); num_paths];
        let mut next_step = terminal_step;
        let num_earlier = earlier_steps.len();
        for (rev_idx, &exercise_step) in earlier_steps.iter().enumerate() {
            let ex_idx = num_earlier - 1 - rev_idx;
            let ex_time = time_grid.get_time(exercise_step)?;
            // Clear buffers for this exercise date (reuse capacity)
            regression_x.clear();
            regression_y.clear();
            let mut groups = 0;
            let mut previous = None;

            for (i, path) in paths.iter().enumerate() {
                if !split.is_train(i) {
                    continue;
                }
                // Extend the interval to the selected future exercise even
                // on OTM dates. Each increment is visited once per path.
                let row = i * stride;
                for &increment in paths.log_increments[row + exercise_step + 1..=row + next_step]
                    .iter()
                    .rev()
                {
                    continuation_banks[i].add(increment)?;
                }
                let r_t = paths.shift[exercise_step] + path[exercise_step];

                let immediate_value = exercise_cash(exercise_step, r_t)?;
                train_evals[i] = immediate_value;

                // Only regress on ITM paths
                if immediate_value > 0.0 {
                    let discounted_cf =
                        discount_cash(cashflows[i], continuation_banks[i].get_total()?)?;
                    let group = i / split.multiplicity;
                    if previous != Some(group) {
                        groups += 1;
                        previous = Some(group);
                    }
                    regression_x.push([path[exercise_step]]);
                    regression_y.push(discounted_cf);
                }
            }
            next_step = exercise_step;

            // With insufficient ITM training observations retain the later
            // exercise policy. Comparing with realized future payoffs would
            // introduce look-ahead bias.
            // Perform regression if we have enough ITM paths
            if groups >= required {
                let coefficients = StandardizedPolynomialPolicy::fit(
                    &regression_x,
                    &regression_y,
                    active,
                    basis,
                    1e-10,
                    100,
                )?;

                // Apply the train-fitted policy to both populations so the
                // next regression sees consistent train-path continuation.
                for (i, path) in paths.iter().enumerate() {
                    let immediate_value = if split.is_train(i) {
                        train_evals[i]
                    } else {
                        exercise_cash(
                            exercise_step,
                            paths.shift[exercise_step] + path[exercise_step],
                        )?
                    };
                    if immediate_value <= 0.0 {
                        continue;
                    }
                    let continuation = coefficients.predict(&[path[exercise_step]])?;
                    if immediate_value > continuation {
                        cashflows[i] = immediate_value;
                        exercise_step_of[i] = exercise_step;
                        continuation_banks[i] = NeumaierAccumulator::new();
                    }
                }
                if let Some(rec) = &mut recorder {
                    rec.freeze(exercise_step, Some(coefficients));
                }
                date_diagnostics.push(LsmcDateDiagnostic {
                    exercise_index: ex_idx,
                    exercise_time: ex_time,
                    itm_groups: groups,
                    required_groups: required,
                    fitted: true,
                });
            } else {
                if let Some(rec) = &mut recorder {
                    rec.freeze(exercise_step, None);
                }
                date_diagnostics.push(LsmcDateDiagnostic {
                    exercise_index: ex_idx,
                    exercise_time: ex_time,
                    itm_groups: groups,
                    required_groups: required,
                    fitted: false,
                });
            }
        }
        date_diagnostics.reverse();

        // Discount all cashflows to present by the pathwise money-market
        // numéraire: PV = X(t_exercise) / B(t_exercise), with B(0) = 1.
        let mut present_values = vec![0.0; num_paths];
        for i in 0..num_paths {
            present_values[i] =
                discount_cash(cashflows[i], paths.log_bank(i, exercise_step_of[i])?)?;
        }

        if let Some(capture) = recorder {
            let capture_cash = capture.recorder.request().cashflows;
            capture.finish(
                time_grid,
                &present_values,
                1.0,
                |i| {
                    let step = exercise_step_of[i];
                    Ok(Settlement {
                        step,
                        amount: cashflows[i],
                        exercise: cashflows[i],
                        cash: self
                            .cash_dates
                            .get(&step)
                            .filter(|_| capture_cash && cashflows[i] > 0.)
                            .map(|&date| {
                                discount_cash(1., paths.log_bank(i, step)?).map(|df| (date, df))
                            })
                            .transpose()?,
                    })
                },
                |i, path, last| {
                    let mut bank = NeumaierAccumulator::new();
                    for (step, &time) in time_grid.get_times()[..=last].iter().enumerate() {
                        let index = i * stride + step;
                        bank.add(paths.log_increments[index])?;
                        path.point(
                            time,
                            &[paths.shift[step] + paths.data[index], bank.get_total()?],
                            None,
                        );
                    }
                    Ok(())
                },
                |i, step, coefficients| {
                    let Some(coefficients) = coefficients else {
                        // The pricing kernel skipped this decision.
                        return Ok((None, None));
                    };
                    let immediate =
                        exercise_cash(step, paths.shift[step] + paths.data[i * stride + step])?;
                    let continuation = (immediate > 0.0)
                        .then(|| coefficients.predict(&[paths.data[i * stride + step]]))
                        .transpose()?;
                    Ok((Some(immediate), continuation))
                },
            );
        }
        Ok((present_values, date_diagnostics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_model() -> FittedHullWhite {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("FLAT")
                .base_date(as_of)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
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
                    .price_bermudan_with_grid(
                        |_, r| Ok((r, 1.)),
                        &grid,
                        &[20],
                        PolynomialDegree::Linear,
                        Currency::USD,
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn admission_includes_backward_workspace_and_validates_before_capture() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let grid = TimeGrid::uniform(1., 2).expect("grid");
        let price = |p: SwaptionLsmcPricer| {
            p.price_bermudan_with_grid(
                |_, r| Ok((r, 1.)),
                &grid,
                &[1, 2],
                PolynomialDegree::Linear,
                Currency::USD,
            )
        };
        // Path states alone fit. Backward cash, intervals, stopping
        // indices and the training data bring this above 512 MB.
        let error = price(pricer(5_000_000, false, false)).expect_err("backward storage");
        assert!(error.to_string().contains("Swaption path storage"));
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let failed = with_capture(Some(&request), || price(pricer(usize::MAX, true, false)));
        assert!(matches!(failed, Err(e) if e.to_string().contains("Swaption path count")));
    }

    #[test]
    fn nonfinite_swap_rates_and_cash_cannot_be_discarded_as_otm() {
        let grid = TimeGrid::uniform(1., 2).expect("grid");
        for invalid_date in [1, 2] {
            for invalid in [(f64::INFINITY, 0.), (0., f64::NAN), (0., f64::NEG_INFINITY)] {
                let error = pricer(2, false, false)
                    .price_bermudan_with_grid(
                        |step, r| {
                            Ok(if step == invalid_date {
                                invalid
                            } else {
                                (r, 1.)
                            })
                        },
                        &grid,
                        &[1, 2],
                        PolynomialDegree::Intercept,
                        Currency::USD,
                    )
                    .expect_err("invalid exercise terms");
                assert!(error.to_string().contains("finite swap rate and cash"));
            }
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
        let p = SwaptionLsmcPricer::with_config(Hw1fMcConfig::default(), flat_model());
        // A unit settlement at 5Y has the flat 3% zero-coupon PV.
        let estimate = p
            .price_bermudan_with_grid(
                |_, r| Ok((r, 1.0)),
                &grid,
                &[1],
                PolynomialDegree::Quadratic,
                Currency::USD,
            )
            .unwrap();
        assert!((estimate.mean.amount() - 0.8607079764250578).abs() < 0.001);
    }

    #[test]
    fn final_exercise_preserves_sparse_itm_and_tiny_positive_payoffs() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        let p = pricer(4, false, false);
        let paths = FlatRatePaths {
            data: vec![0., -0.1, 0., 0., 0., 0.1],
            shift: vec![0.; 2],
            log_increments: vec![0., -0.05, 0., 0., 0., 0.05],
            stride: 2,
            num_paths: 3,
        };
        let (values, _) = p
            .backward_induction_swaption_grid(
                &paths,
                &|_, r| {
                    Ok((
                        r,
                        match r {
                            -0.1 | 0.0 => 0.0,
                            0.1 => 1e-8,
                            _ => unreachable!("unexpected fixture rate"),
                        },
                    ))
                },
                &[1],
                PolynomialDegree::Quadratic,
                &grid,
                None,
            )
            .expect("terminal payoffs");
        assert_eq!(values[0], 0.0);
        assert_eq!(values[1], 0.0);
        assert!((values[2] - 9.51229424500714e-9).abs() < 1e-20);
    }

    #[test]
    fn continuation_and_present_value_scale_complete_cash() {
        let grid = TimeGrid::from_times(vec![0., 1., 2.]).expect("grid");
        // Offline 80-digit Decimal evaluation of terminal cash times
        // exp(-integral), with exact binary64 cash inputs. Both continuation
        // values exceed exercise although neither standalone DF is in range.
        for (integral, cash, early, expected, tolerance) in [
            (746., 1e308, 1e-17, 1.038_284_809_515_828_2e-16, 1e-31),
            (-710., 1e-300, 1e7, 223_399_476.616_171_12, 2e-7),
        ] {
            let mut paths = FlatRatePaths::new(2, 3);
            paths.log_increments = [0., 0., integral].repeat(2);
            let (pv, _) = pricer(2, false, false)
                .backward_induction_swaption_grid(
                    &paths,
                    &|step, r| Ok((r, [0., early, cash][step])),
                    &[1, 2],
                    PolynomialDegree::Intercept,
                    &grid,
                    None,
                )
                .expect("representable continuation and PV");
            for value in pv {
                assert!((value - expected).abs() < tolerance);
            }
        }
    }

    #[test]
    fn continuation_uses_actual_interval_after_a_large_prefix() {
        let grid = TimeGrid::from_times(vec![0., 1., 2.]).expect("grid");
        let mut paths = FlatRatePaths::new(2, 3);
        paths.log_increments = [0., 700., 5e-14].repeat(2);
        // 700 + 5e-14 rounds to 700. The actual continuation is
        // 0.9999999999999500, below exercise. Offline 80-digit Decimal PV
        // of the earlier binary64 amount at log bank 700.
        let (pv, _) = pricer(2, false, false)
            .backward_induction_swaption_grid(
                &paths,
                &|step, r| Ok((r, [0., 0.999_999_999_999_98, 1.][step])),
                &[1, 2],
                PolynomialDegree::Intercept,
                &grid,
                None,
            )
            .expect("exercise before terminal");
        for value in pv {
            assert!((value - 9.859_676_543_759_574e-305).abs() < 1e-319);
        }
    }

    #[test]
    fn selected_cash_restarts_discounting_across_an_otm_date() {
        let grid = TimeGrid::uniform(4., 4).expect("grid");
        let mut paths = FlatRatePaths::new(2, 5);
        paths.log_increments = [0., 1., 1., 1., 1.].repeat(2);
        // Offline Decimal (80 digits). Date 3 takes 400 over 367.8794.
        // Date 2 is OTM. The date 1 continuation is 54.13411329464508,
        // so 40 retains date 3 and 75 moves the settlement to date 1.
        for (early, expected) in [(40., 19.914_827_347_145_58), (75., 27.590_958_087_858_173)] {
            let (pv, _) = pricer(2, false, false)
                .backward_induction_swaption_grid(
                    &paths,
                    &|step, r| Ok((r, [0., early, 0., 400., 1000.][step])),
                    &[1, 2, 3, 4],
                    PolynomialDegree::Intercept,
                    &grid,
                    None,
                )
                .expect("discount to selected settlement");
            for value in pv {
                assert!((value - expected).abs() < 1e-13);
            }
        }
    }

    #[test]
    fn terminal_discount_keeps_cancelled_increments_and_rejects_lost_cash() {
        let grid = TimeGrid::from_times(vec![0., 1., 2., 3.]).expect("grid");
        let mut paths = FlatRatePaths::new(1, 4);
        let p = pricer(1, false, false);
        let price = |paths: &FlatRatePaths| {
            p.backward_induction_swaption_grid(
                paths,
                &|_, r| Ok((r, 1.)),
                &[3],
                PolynomialDegree::Intercept,
                &grid,
                None,
            )
        };
        paths.log_increments = vec![0., 1e20, 1., -1e20];
        // The exact total integral is one, so the PV is 1/e.
        assert!((price(&paths).unwrap().0[0] - 0.367_879_441_171_442_33).abs() < 1e-15);
        paths.log_increments = vec![0., 0., 0., 746.];
        assert!(price(&paths).is_err());
    }

    #[test]
    fn sparse_earlier_regression_retains_terminal_exercise() {
        let grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid");
        let paths = FlatRatePaths::new(1, 3);
        let (values, _) = pricer(1, false, false)
            .backward_induction_swaption_grid(
                &paths,
                &|step, r| Ok((r, [0., 200., 100.][step])),
                &[1, 2],
                PolynomialDegree::Quadratic,
                &grid,
                None,
            )
            .expect("sparse policy");
        assert_eq!(values, vec![100.0]);
    }

    #[test]
    fn antithetic_statistics_use_pairs_and_pricing_streams_only() {
        let grid = TimeGrid::from_times(vec![0.0, 1.0]).expect("grid");
        // Offline HW joint-transition draws, 2026-12-16. Seed 42, 64
        // antithetic pairs, USD 100 terminal settlement. Independently
        // discounted each leg, computed sample statistics on pair means
        // (odd pairs only for held-out pricing), Student-t 95% interval.
        for (oos, mean, stderr, sd, lo, hi, count, legs) in [
            (
                false,
                97.0440001903933,
                0.0009786951312784386,
                0.007829561050227508,
                97.04204442423371,
                97.0459559565529,
                64,
                128,
            ),
            (
                true,
                97.04472410572541,
                0.001475339713742711,
                0.008345781729130326,
                97.04171513054122,
                97.0477330809096,
                32,
                64,
            ),
        ] {
            let estimate = pricer(64, true, oos)
                .price_bermudan_with_grid(
                    |_, r| Ok((r, 100.)),
                    &grid,
                    &[1],
                    PolynomialDegree::Quadratic,
                    Currency::USD,
                )
                .expect("paired estimate");
            assert!((estimate.mean.amount() - mean).abs() < 1e-12);
            assert!((estimate.stderr.unwrap() - stderr).abs() < 1e-12);
            assert!((estimate.std_dev.unwrap() - sd).abs() < 1e-12);
            let band = estimate.ci_95.unwrap();
            assert!((band.0.amount() - lo).abs() < 1e-12);
            assert!((band.1.amount() - hi).abs() < 1e-12);
            assert_eq!(estimate.num_paths, count);
            assert_eq!(estimate.num_simulated_paths, legs);
        }
    }

    #[test]
    fn independent_statistics_match_discounted_path_payoffs() {
        // Same offline calculation using the 64 unpaired draws.
        let grid = TimeGrid::from_times(vec![0., 1.]).unwrap();
        let estimate = pricer(64, false, false)
            .price_bermudan_with_grid(
                |_, r| Ok((r, 100.)),
                &grid,
                &[1],
                PolynomialDegree::Quadratic,
                Currency::USD,
            )
            .expect("independent estimate");
        assert!((estimate.mean.amount() - 96.9436789562747).abs() < 1e-12);
        assert!((estimate.stderr.unwrap() - 0.13262290676558824).abs() < 1e-12);
        assert_eq!(estimate.num_paths, 64);
        assert_eq!(estimate.num_simulated_paths, 64);
    }

    #[test]
    fn pricing_streams_cannot_change_fitted_exercise_policy() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let date = time::macros::date!(2026 - 01 - 01);
        let request = CaptureRequest {
            paths: Some(PathRequest {
                states: false,
                events: false,
                ..PathRequest::all()
            }),
            tree: None,
        };
        // Train streams all continue to 100. Price streams can pay either 1
        // or 1,000 at expiry; neither may affect the shared decision to reject
        // 60 at the earlier date. Adjacent antithetic legs stay in one group.
        let grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid");
        let paths = FlatRatePaths {
            data: [0., 0., 0., 0., 0., 0., 0., 0., 1., 0., 0., 1.].repeat(16),
            shift: vec![0.; 3],
            log_increments: [0., 0., 0., 0., 0., 0., 0., 0., 0.25, 0., 0., 0.25].repeat(16),
            stride: 3,
            num_paths: 64,
        };
        let p = pricer(32, true, true).with_cash_dates(std::iter::once((2, date)));
        // An active linear fit on this common decision state must fail.
        // The explicit intercept below exercises the separate common-state rule.
        let failed = p.backward_induction_swaption_grid(
            &paths,
            &|step, r| Ok((r, [0., 60., 100.][step])),
            &[1, 2],
            PolynomialDegree::Linear,
            &grid,
            None,
        );
        assert!(failed.is_err());
        // USD settlements discounted at the supplied log bank of 0.25.
        for (price_terminal, pv) in [(1.0, 0.7788007830714049), (1000., 778.8007830714049)] {
            let ((values, _), captured) = with_capture(Some(&request), || {
                let recorder = SwaptionCapture::new(
                    &p.config,
                    Currency::USD,
                    &grid,
                    "hull_white_swaption",
                    || vec!["short_rate".into(), "log_bank".into()],
                )?;
                p.backward_induction_swaption_grid(
                    &paths,
                    &|step, r| {
                        Ok((
                            r,
                            match (step, r) {
                                (1, _) => 60.,
                                (2, 0.) => 100.,
                                (2, 1.) => price_terminal,
                                _ => unreachable!("unexpected fixture state"),
                            },
                        ))
                    },
                    &[1, 2],
                    PolynomialDegree::Intercept,
                    &grid,
                    recorder,
                )
            })
            .expect("split policy");
            let paths = captured
                .expect("requested")
                .paths
                .expect("captured paths")
                .paths;
            assert_eq!(paths.len(), 32);
            for path in paths {
                assert_eq!(path.cashflows.len(), 1);
                let payment = &path.cashflows[0];
                assert_eq!(payment.payment_date, Some(date));
                assert_eq!(payment.amount.amount(), price_terminal);
                assert_eq!(payment.discount_factor, Some(0.778_800_783_071_404_9));
                assert!((path.pv - pv).abs() < 1e-10);
            }
            assert_eq!(values.len(), 64);
            for (value, expected) in values.iter().zip([100., 100., pv, pv].into_iter().cycle()) {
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
        let steps = (1..=grid.get_num_steps()).collect::<Vec<_>>();
        let paths = FlatRatePaths::new(LEGS, steps.len() + 1);
        let basis = PolynomialDegree::Quadratic;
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
            let ((values, _), capture) = with_path_chunks(
                move |chunk| {
                    assert_eq!(chunk.chunk_start, Some(received.get()));
                    for path in chunk.paths {
                        assert_eq!(path.path_id, received.get());
                        assert_eq!(path.settlement.map(|v| v.amount()), Some(0.0));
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
                            &|_, rate| Ok((rate, 0.0)),
                            &steps,
                            basis,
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
        let basis = PolynomialDegree::Linear;
        let price = || {
            pricer.price_bermudan_with_grid(
                |step, rate| Ok((rate, [0., 1., 100., 1.][step])),
                &grid,
                &[1, 2, 3],
                basis,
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
            assert_eq!(path.settlement.map(|v| v.amount()), Some(100.0));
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
                |_, r| Ok((r, 100.)),
                &grid,
                &[1],
                PolynomialDegree::Quadratic,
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
        // Offline discounted legs of the held-out pairs above. Use the same USD
        // precision as the paired estimate; the normal transform and discount
        // calculation need not round identically across targets.
        const PV_ABS_TOLERANCE: f64 = 1e-12;
        let expected = [
            97.44032261834835,
            96.63779160820856,
            98.24466599628798,
            95.84660394473062,
            96.76903974378115,
            97.3081640198223,
            97.0297485957707,
            97.04670709451882,
            96.28533829043589,
            97.79700376629305,
            95.92988307899253,
            98.15937734099708,
            97.20904039681591,
            96.8677147000928,
            96.8110118249446,
            97.26597640003487,
            97.44875510840534,
            96.62942929289771,
            96.5591882859907,
            97.51964322171855,
            95.7974656575342,
            98.29505954876986,
            97.37323458064093,
            96.7043729417269,
            95.41549855670571,
            98.688554101432,
            94.8265337525072,
            99.30150580010618,
            95.61194430767841,
            98.48578710131245,
            97.77919390624635,
            96.30287605415631,
            96.06627624354587,
            98.02001242929609,
            96.91952343553427,
            97.15707689887539,
            97.95810002051499,
            96.1269929638949,
            96.49115647820314,
            97.58840017173677,
            98.30538032338653,
            95.78740818103955,
            97.70003331202385,
            96.38090461397712,
            95.55719704096471,
            98.54221223537778,
            97.27720922595516,
            96.79983283192404,
            95.92535598414281,
            98.16400986810164,
            97.5677479417897,
            96.51158082532075,
            97.46205394068234,
            96.61624407340736,
            99.26094817445156,
            94.8652794941991,
            98.70887908902981,
            95.39585170383187,
            97.73750182465119,
            96.34395616456779,
            95.78823608872091,
            98.3045306597659,
            94.49287798214743,
            99.65214090746187,
        ];
        for (path, pv) in paths.paths.into_iter().zip(expected) {
            assert_eq!((path.outcomes["simulation_path_id"] as usize / 2) % 2, 1);
            let event = path.events.last().unwrap();
            assert_eq!(event.kind, "exercise");
            assert_eq!(event.exercise, Some(100.));
            assert!(
                (path.pv - pv).abs() < PV_ABS_TOLERANCE,
                "held-out path {}: PV {} vs reference {pv}",
                path.outcomes["simulation_path_id"],
                path.pv
            );
        }
    }
}
