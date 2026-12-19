//! Generic HW1F Monte Carlo orchestrator for rate exotic products.
//!
//! The pricer is generic over a user-supplied [`crate::monte_carlo::traits::Payoff`] that:
//! 1. Exposes event-times (year fractions from valuation date) via construction.
//! 2. Consumes [`crate::monte_carlo::traits::PathState`] updates at each simulation step, reading the
//!    short rate and recording on-path discounted cashflows.
//! 3. Returns the accumulated PV via [`crate::monte_carlo::traits::Payoff::value`] in the requested currency.
//!
//! The pricer handles: time-grid construction aligned to event dates,
//! HW1F process + exact discretization, RNG streams with antithetic
//! variates, and cross-path averaging with Student-t 95% CIs based on at least
//! two independent pricing estimators.
//!
//! At every step the pricer also accumulates the pathwise money-market
//! numeraire `B(t) = exp(∫₀ᵗ r ds)` jointly with the exact Gaussian endpoint and exposes it
//! to payoffs through `StateKey::BankAccount`. Payoffs must discount
//! simulated cashflows with this pathwise factor — not the deterministic
//! time-0 curve DF, which would drop the payoff/numeraire correlation.

use crate::capture::{CapturedPath, PathRecorder, path_request, publish};
use crate::monte_carlo::estimate::IndependentEstimatorAccumulator;
use crate::monte_carlo::results::MoneyEstimate;
use crate::monte_carlo::results::RunMetadata;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{
    PathState, Payoff, PayoffCapture, RandomStream, StateKey, settlement_amount,
};
use crate::rates::hw1f::FittedHullWhite;
use crate::rates::hw1f::config::{Hw1fMcConfig, SampleSplit};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};
use std::sync::atomic::AtomicUsize;

/// HW1F Monte Carlo pricer for path-dependent rate exotics without exercise.
///
/// The pricer drives a user-supplied [`crate::monte_carlo::traits::Payoff`] along simulated short-rate paths
/// produced by an exact HW1F discretization. The payoff is responsible for all
/// product-specific cashflow accumulation (including discounting); the pricer
/// only aggregates the per-path PVs into a [`MoneyEstimate`].
pub struct Hw1fMcPricer {
    /// Dated curve fit and Gaussian endpoint/integral dynamics.
    pub model: FittedHullWhite,
    /// Chronological payoff times in model years. Ties share a state in supplied order.
    pub event_times: Vec<f64>,
    /// Positive simulation horizon in model years, at or after the last event.
    pub terminal_time: f64,
    /// Extra sampling knots in model years. These do not trigger payoff events.
    pub sampling_times: Vec<f64>,
    /// Runtime Monte Carlo configuration (paths, seed and pairing).
    pub config: Hw1fMcConfig,
    /// Currency for the returned PV estimate.
    pub currency: Currency,
}

impl Hw1fMcPricer {
    /// Run the simulation, invoking `payoff_factory` once per path to obtain a
    /// fresh payoff accumulator.
    ///
    /// # Arguments
    ///
    /// * `payoff_factory` - Creates a fresh payoff accumulator for each simulated
    ///   path, including a separate accumulator for each antithetic leg.
    /// * `capture` - Optional physical path diagnostics. Only pricing streams can be selected.
    ///
    /// # Errors
    ///
    /// Returns a validation error if events are absent, unordered or outside
    /// the positive horizon, if fewer than two independent pricing
    /// estimators remain after any split-sample partition, or if the internal
    /// time grid cannot be built.
    pub fn price<F, P>(
        &self,
        payoff_factory: F,
        capture: Option<crate::capture::PathRequest>,
    ) -> Result<crate::monte_carlo::results::MonteCarloResult>
    where
        F: Fn() -> P + Sync,
        P: Payoff + 'static,
    {
        let _capture_scope = crate::capture::enter_direct_price(capture);
        let pricing_estimators = if self.config.oos_lsmc {
            self.config.num_paths / 2
        } else {
            self.config.num_paths
        };
        if pricing_estimators < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "HW1F Monte Carlo pricing requires at least 2 independent pricing estimators"
                    .into(),
            ));
        }
        let legs = self
            .config
            .num_paths
            .checked_mul(self.config.split().multiplicity)
            .ok_or_else(|| Error::Validation("Hull-White path count overflow".into()))?;
        check_run_storage(
            &self.config,
            self.terminal_time,
            self.event_times.len(),
            self.sampling_times.len(),
            legs as u128 * size_of::<f64>() as u128,
        )?;
        let (grid, event_step_indices) =
            build_event_aligned_grid(&self.event_times, self.terminal_time, &self.sampling_times)?;
        let mut path_values = Vec::new();
        path_values
            .try_reserve_exact(legs)
            .map_err(|_| Error::Internal("Unable to allocate Hull-White path values".into()))?;
        let mut recorder =
            rate_recorder(&self.config, self.currency, &grid, "hull_white", 0, capture)?;
        Hw1fPaths {
            model: &self.model,
            grid: &grid,
            event_step_indices: &event_step_indices,
            config: &self.config,
        }
        .simulate(
            payoff_factory,
            0..self.config.num_paths,
            recorder.as_mut(),
            |_, _, _, _, _, _| Ok(false),
            |_, payoff| {
                let pv = settlement_amount(payoff.value(self.currency)?, self.currency)?;
                path_values.push(pv);
                Ok(pv)
            },
        )?;
        let estimate =
            money_estimate_from_pairs(&path_values, self.config.split(), 1.0, self.currency)?;
        Ok(rate_result(
            estimate,
            &self.config,
            &grid,
            recorder,
            capture.is_some(),
        ))
    }
}

pub(super) fn rate_recorder(
    config: &Hw1fMcConfig,
    currency: Currency,
    grid: &TimeGrid,
    model: &str,
    training: usize,
    request: Option<crate::capture::PathRequest>,
) -> Result<Option<PathRecorder>> {
    let Some(request) = request.or_else(path_request) else {
        return Ok(None);
    };
    let estimators = if config.oos_lsmc {
        config.num_paths / 2
    } else {
        config.num_paths
    };
    let legs = estimators * config.split().multiplicity;
    request.storage_bytes_for_run(legs, grid.num_steps(), 2, false, config.antithetic)?;
    let mut recorder = PathRecorder::new(
        request,
        legs,
        currency,
        model,
        &["short_rate", "bank_account"],
    )?;
    let data = recorder.dataset_mut();
    data.factors[0].unit = "annual_decimal".into();
    data.factors[1].unit = "ratio".into();
    data.parameters.insert(
        "training_groups".into(),
        (training + config.num_paths - estimators) as f64,
    );
    data.run = Some(rate_run(config, grid));
    Ok(Some(recorder))
}

fn rate_run(config: &Hw1fMcConfig, grid: &TimeGrid) -> RunMetadata {
    RunMetadata {
        seed: Some(config.seed),
        use_parallel: false,
        antithetic: config.antithetic,
        chunk_size: 1,
        num_steps: grid.num_steps(),
    }
}

pub(super) fn rate_result(
    estimate: MoneyEstimate,
    config: &Hw1fMcConfig,
    grid: &TimeGrid,
    recorder: Option<PathRecorder>,
    explicit: bool,
) -> crate::monte_carlo::results::MonteCarloResult {
    let mut result = crate::monte_carlo::results::MonteCarloResult::new(estimate)
        .with_run_metadata(rate_run(config, grid));
    if let Some(rec) = recorder {
        let trace = rec.finish();
        if explicit {
            result.capture = Some(trace);
        } else {
            publish(trace);
        }
    }
    result
}

/// Shared HW1F short-rate path driver for [`Hw1fMcPricer`] and
/// [`crate::rates::hw1f::Hw1fLsmcPricer`].
pub(super) struct Hw1fPaths<'a> {
    /// Dated curve fit and Gaussian endpoint/integral dynamics.
    pub(super) model: &'a FittedHullWhite,
    /// Event-aligned simulation grid.
    pub(super) grid: &'a TimeGrid,
    /// Grid step at which each event fires, in event order.
    pub(super) event_step_indices: &'a [usize],
    /// Path count, seed and antithetic setting.
    pub(super) config: &'a Hw1fMcConfig,
}

/// A single live pricing leg. Projection failures never change a policy decision.
pub(super) struct RateTrace<'a> {
    recorder: &'a mut PathRecorder,
    path: CapturedPath,
    remaining: AtomicUsize,
}

impl RateTrace<'_> {
    pub(super) fn write(
        &mut self,
        bank: f64,
        project: impl FnOnce(&mut PayoffCapture<'_>) -> Result<()>,
    ) {
        if !self.recorder.includes(self.path.path_id) {
            return;
        }
        let mut writer = PayoffCapture::new(
            &mut self.path,
            self.recorder.request(),
            &self.remaining,
            Some(bank.recip()),
        );
        if let Err(error) = project(&mut writer) {
            self.recorder.fail(error.to_string());
        }
    }

    fn records_points(&self) -> bool {
        let request = self.recorder.request();
        self.path.termination_step.is_none()
            && (request.states || request.payoffs)
            && self.recorder.includes(self.path.path_id)
    }
}

impl Hw1fPaths<'_> {
    /// Simulate every path and leg with exact HW1F steps.
    ///
    /// Each raw path `path_id` draws from a fresh `substream(path_id)` per
    /// leg; the antithetic leg negates the shocks. The integrated bank
    /// account and short rate are exposed through `StateKey::BankAccount` and
    /// `StateKey::ShortRate`. `on_event(path_cursor, event_idx, payoff, r,
    /// bank)` runs after each `payoff.on_event`; `on_path_end(path_cursor,
    /// payoff)` runs after the last step. `path_cursor` counts simulated legs
    /// in order.
    pub(super) fn simulate<F, P>(
        &self,
        payoff_factory: F,
        streams: std::ops::Range<usize>,
        mut recorder: Option<&mut PathRecorder>,
        mut on_event: impl FnMut(usize, usize, &P, f64, f64, Option<&mut RateTrace<'_>>) -> Result<bool>,
        mut on_path_end: impl FnMut(usize, &P) -> Result<f64>,
    ) -> Result<()>
    where
        F: Fn() -> P,
        P: Payoff,
    {
        let initial_rate = if self.event_step_indices.first() == Some(&0) {
            Some(self.model.get_initial_rate()?)
        } else {
            None
        };
        let initial_rate = match (initial_rate, recorder.as_mut()) {
            (None, Some(r)) if r.request().states || r.request().payoffs => {
                match self.model.get_initial_rate() {
                    Ok(x) => Some(x),
                    Err(e) => {
                        r.fail(e.to_string());
                        None
                    }
                }
            }
            (rate, _) => rate,
        };
        if let Some(rec) = recorder.as_mut() {
            self.model.record_parameters(rec.dataset_mut());
        }
        let prepared = self.model.prepare_grid(self.grid)?;
        let base_rng = PhiloxRng::new(self.config.seed);

        // Every leg consumes the same interval coefficients and base shocks;
        // reuse shock storage and PathState across all simulated legs.
        let mut shocks = vec![0.0_f64; 2 * prepared.len()];
        let mut state = PathState::new(0, 0.0);

        let multiplicity = self.config.split().multiplicity;
        let mut path_cursor = streams.start * multiplicity;
        let mut priced = 0;
        for path_id in streams {
            let mut rng = base_rng.substream(path_id as u64);
            rng.fill_std_normals(&mut shocks)?;
            for anti in 0..multiplicity {
                let sign = if anti == 1 { -1.0 } else { 1.0 };
                let mut x = 0.0;
                let mut log_bank = 0.0_f64;
                let mut payoff = payoff_factory();
                payoff.reset();
                state.reset(0, 0.0);

                let mut trace = if self.config.split().is_price(path_cursor) {
                    let id = priced;
                    priced += 1;
                    recorder
                        .as_deref_mut()
                        .filter(|r| r.includes(id))
                        .and_then(|r| {
                            let mut path = CapturedPath::new(id);
                            if self.config.antithetic {
                                path.pair(id / 2, anti == 1);
                            }
                            let remaining = AtomicUsize::new(r.remaining_bytes());
                            if let Err(error) = r.request().reserve_points(
                                &mut path,
                                &remaining,
                                prepared.len() + 1,
                                2,
                            ) {
                                r.fail(error.to_string());
                                return None;
                            }
                            let mut leg = RateTrace {
                                recorder: r,
                                path,
                                remaining,
                            };
                            leg.write(1.0, |writer| {
                                writer.outcome("simulation_path_id", path_cursor as f64)
                            });
                            Some(leg)
                        })
                } else {
                    None
                };
                let mut terminated = false;
                let mut next_event = 0usize;
                for node in 0..=prepared.len() {
                    let r = if node == 0 {
                        let Some(rate) = initial_rate else { continue };
                        rate
                    } else {
                        let step = node - 1;
                        let interval = &prepared[step];
                        let z0 = sign * shocks[2 * step];
                        let z1 = sign * shocks[2 * step + 1];
                        let (next, increment) = interval.advance(x, z0, z1)?;
                        x = next;
                        log_bank += increment;
                        if self.event_step_indices.get(next_event) != Some(&node)
                            && !trace.as_ref().is_some_and(RateTrace::records_points)
                        {
                            continue;
                        }
                        interval.short_rate(x)
                    };
                    let bank = log_bank.exp();
                    if self.event_step_indices.get(next_event) == Some(&node)
                        && (!bank.is_finite() || bank <= 0.0 || !r.is_finite())
                    {
                        return Err(finstack_quant_core::Error::Internal(
                            "Hull–White event short rate or bank account out of range".into(),
                        ));
                    }

                    while self.event_step_indices.get(next_event) == Some(&node) {
                        state.set_step_time(node, self.grid.time(node));
                        state.set_key(StateKey::ShortRate, r);
                        state.set_key(StateKey::BankAccount, bank);
                        payoff.on_event(&mut state)?;
                        if !terminated
                            && let Some(leg) = &mut trace
                            && leg.path.termination_step.is_none()
                        {
                            let currency = leg.recorder.dataset_mut().currency;
                            leg.write(bank, |writer| payoff.capture(&state, currency, writer));
                        }
                        if !terminated {
                            terminated = on_event(
                                path_cursor,
                                next_event,
                                &payoff,
                                r,
                                bank,
                                trace.as_mut(),
                            )?;
                        }
                        next_event += 1;
                    }
                    if let Some(leg) = &mut trace
                        && leg.path.termination_step.is_none()
                    {
                        if leg.records_points() {
                            let snapshot = if leg.recorder.request().payoffs {
                                payoff
                                    .snapshot(leg.recorder.dataset_mut().currency)
                                    .unwrap_or_else(|error| {
                                        leg.recorder.fail(error.to_string());
                                        None
                                    })
                                    .or(leg.path.settlement)
                            } else {
                                None
                            };
                            let coordinates = [r, bank];
                            let raw = if leg.recorder.request().states {
                                &coordinates[..]
                            } else {
                                &[]
                            };
                            leg.path.point(self.grid.time(node), raw, snapshot);
                        }
                        // A fixing alone does not end exposure. Keep observations through
                        // the payment node, then continue the pricing simulation unaltered.
                        if node < prepared.len()
                            && (terminated || payoff.economic_end() == Some(node))
                        {
                            leg.path.termination_step = Some(node);
                        }
                    }
                }

                let pv = on_path_end(path_cursor, &payoff)?;
                if let Some(mut leg) = trace {
                    leg.path.pv = pv;
                    leg.recorder.push(leg.path);
                }
                path_cursor += 1;
            }
        }
        Ok(())
    }
}

/// Aggregate per-path present values into a [`MoneyEstimate`].
///
/// Antithetic legs share a stream and are negatively correlated, so they are
/// not i.i.d. samples: each adjacent `(original, antithetic)` pair (a chunk of
/// `split.multiplicity` consecutive entries of `path_values`) is averaged into
/// one sample so the reported standard error reflects the pair variance
/// rather than understating it. In split-sample mode only the pricing half
/// contributes to the estimate. `scale` multiplies every sample (e.g. the
/// terminal-measure `P(0, T_N)` of the LMM engine); pass `1.0` when the values
/// are already time-0 present values.
///
/// # Arguments
///
/// * `path_values` - Complete scalar paths or adjacent antithetic pairs, in
///   `currency` units before applying `scale`.
/// * `split` - Paths per independent estimator and the training/pricing
///   partition; only complete pricing estimators enter the sample statistics.
/// * `scale` - Multiplier converting each path value to its reported PV units.
/// * `currency` - Currency attached to the resulting mean and confidence bounds.
///
/// # Errors
///
/// Returns a validation error for incomplete path groups or fewer than two
/// independent pricing estimators. The 95% mean interval uses Student-t
/// critical values with one fewer degree of freedom than the estimator count.
pub fn money_estimate_from_pairs(
    path_values: &[f64],
    split: SampleSplit,
    scale: f64,
    currency: Currency,
) -> finstack_quant_core::Result<MoneyEstimate> {
    let multiplicity = split.multiplicity;
    if !matches!(multiplicity, 1 | 2) || !path_values.len().is_multiple_of(multiplicity) {
        return Err(finstack_quant_core::Error::Validation(
            "Monte Carlo estimates require complete scalar paths or antithetic pairs".into(),
        ));
    }
    if !scale.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Monte Carlo scale factor must be finite".into(),
        ));
    }
    let mut acc = IndependentEstimatorAccumulator::new(multiplicity == 2);
    for (pair_idx, chunk) in path_values.chunks(multiplicity).enumerate() {
        if !split.is_price(pair_idx * multiplicity) {
            continue;
        }
        if multiplicity == 2 {
            acc.observe_group(chunk[0] * scale, Some(chunk[1] * scale))?;
        } else {
            acc.observe_group(chunk[0] * scale, None)?;
        }
    }
    MoneyEstimate::from_estimate(acc.finish_estimate()?, currency)
}

fn grid_storage(events: usize, sampling: usize) -> u128 {
    let nodes = events as u128 + sampling as u128 + 2;
    // Knots, interval lengths and one step index per payoff record.
    (2 * nodes - 1) * size_of::<f64>() as u128 + events as u128 * size_of::<usize>() as u128
}

pub(super) fn check_run_storage(
    config: &Hw1fMcConfig,
    horizon: f64,
    events: usize,
    sampling: usize,
    extra_bytes: u128,
) -> Result<u128> {
    if !horizon.is_finite()
        || horizon <= 0.0
        || events == 0
        || !(2..=crate::monte_carlo::engine::MAX_NUM_PATHS).contains(&config.num_paths)
    {
        return Err(Error::Validation("Hull-White simulation requires a positive horizon, payoff events and a valid estimator count".into()));
    }
    let intervals = events as u128 + sampling as u128 + 1;
    let bytes = grid_storage(events, sampling)
        + intervals * (size_of::<super::FittedHullWhiteStep>() + 2 * size_of::<f64>()) as u128;
    bytes
        .checked_add(extra_bytes)
        .filter(|&total| total <= MAX_WORKSPACE_BYTES as u128)
        .ok_or_else(|| {
            Error::Validation(format!(
                "Hull-White workspace exceeds {MAX_WORKSPACE_BYTES} bytes"
            ))
        })
}

/// Build the exact union of the origin, terminal, payoff and sampling times.
///
/// # Arguments
///
/// * `event_times` - Nondecreasing finite model years in the closed horizon.
///   Ties keep their input order and map to the same step index.
/// * `maturity` - Explicit finite nonnegative horizon in model years.
/// * `sampling_times` - Additional finite model times inside the horizon.
///   They add nodes without dispatching financial events.
///
/// # Errors
///
/// Rejects invalid coordinates, unordered events or excessive grid storage.
pub fn build_event_aligned_grid(
    event_times: &[f64],
    maturity: f64,
    sampling_times: &[f64],
) -> Result<(TimeGrid, Vec<usize>)> {
    if !maturity.is_finite()
        || maturity < 0.0
        || event_times.windows(2).any(|pair| pair[0] > pair[1])
        || event_times
            .iter()
            .chain(sampling_times)
            .any(|t| !(0.0..=maturity).contains(t))
    {
        return Err(Error::Validation(
            "Hull-White grid requires ordered events and finite coordinates within the horizon"
                .into(),
        ));
    }
    if grid_storage(event_times.len(), sampling_times.len()) > MAX_WORKSPACE_BYTES as u128 {
        return Err(Error::Validation(format!(
            "Hull-White grid exceeds {MAX_WORKSPACE_BYTES} bytes"
        )));
    }
    let allocation = |_| Error::Internal("Unable to allocate Hull-White event grid".into());
    let mut times = Vec::new();
    times
        .try_reserve_exact(event_times.len() + sampling_times.len() + 2)
        .map_err(allocation)?;
    times.extend([0.0, maturity]);
    times.extend_from_slice(event_times);
    times.extend_from_slice(sampling_times);
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    let grid = TimeGrid::from_times(times)?;
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(event_times.len())
        .map_err(allocation)?;
    for &event in event_times {
        indices.push(grid.get_index(event)?);
    }
    Ok((grid, indices))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rates::hw1f::fitted::test_model;
    use finstack_quant_core::money::Money;

    // Observe the generic driver's raw event protocol, without pricing.
    // The fixed settlement is an input for the currency validation test.
    // Product-level pricing and capture checks live with the production
    // callable range accrual payoff in valuations-exotics.
    #[derive(Debug, Clone)]
    struct EventRecorder {
        observations: Vec<PathState>,
        settlement: Money,
    }

    impl Payoff for EventRecorder {
        fn on_event(&mut self, state: &mut PathState) -> Result<()> {
            self.observations.push(state.clone());
            Ok(())
        }

        fn value(&self, _currency: Currency) -> Result<Money> {
            Ok(self.settlement)
        }

        fn reset(&mut self) {
            self.observations.clear();
        }
    }

    fn recorder() -> EventRecorder {
        EventRecorder {
            observations: Vec::new(),
            settlement: Money::from((1_i64, Currency::USD)),
        }
    }

    #[derive(serde::Deserialize)]
    struct RateTraceCase {
        kappa: f64,
        sigma: f64,
        seed: u64,
        df10: f64,
        grid: Vec<f64>,
        paths: Vec<Vec<[f64; 2]>>,
    }

    #[test]
    fn prepared_rate_driver_preserves_rates_banks_and_event_order() {
        // Offline Random123 Philox4x32-10 and Box-Muller. Integrate the
        // Gaussian endpoint and area kernels, factor the entire joint
        // covariance by NumPy Cholesky and apply the curve shifts. Columns
        // are short rate (annual decimal) and bank account (ratio). The
        // 2e-12 budget covers roundoff in the factorization and curve slope.
        let cases: Vec<RateTraceCase> =
            serde_json::from_str(include_str!("tests/rate_traces.json")).unwrap();
        assert_eq!(cases.len(), 48);
        for case in cases {
            let model = test_model(case.kappa, case.sigma, case.df10);
            let empty = TimeGrid::from_times(vec![0.0]).expect("zero-step grid");
            let grid = TimeGrid::from_times(case.grid.clone()).expect("trace grid");
            let all_events: Vec<_> = (1..=grid.num_steps()).collect();
            let sparse_events = [1, 1, grid.num_steps()];
            for (grid, event_steps) in [
                (&empty, &[][..]),
                (&grid, &all_events[..]),
                (&grid, &sparse_events[..]),
            ] {
                // The eight reference rows alternate ordinary and mirrored
                // draws for four consecutive streams.
                for (antithetic, references) in [
                    (false, &[0, 2, 4, 6][..]),
                    (true, &[0, 1, 2, 3, 4, 5, 6, 7][..]),
                ] {
                    for oos_lsmc in [false, true] {
                        let config = Hw1fMcConfig {
                            num_paths: 4,
                            seed: case.seed,
                            antithetic,
                            oos_lsmc,
                            ..Default::default()
                        };
                        let driver = Hw1fPaths {
                            model: &model,
                            grid,
                            event_step_indices: event_steps,
                            config: &config,
                        };
                        let mut order = (0..references.len()).flat_map(|path| {
                            (0..event_steps.len()).map(move |event| (path, event))
                        });
                        let mut paths = 0;
                        driver
                            .simulate(
                                recorder,
                                0..config.num_paths,
                                None,
                                |path, event, trace, rate, bank, _| {
                                    assert_eq!(order.next(), Some((path, event)));
                                    let state = &trace.observations[event];
                                    let step = event_steps[event];
                                    let [expected_rate, expected_bank] =
                                        case.paths[references[path]][step - 1];
                                    assert_eq!(state.step, step);
                                    assert_eq!(state.time, case.grid[step]);
                                    assert_eq!(state.get_key(StateKey::ShortRate), Some(rate));
                                    assert_eq!(state.get_key(StateKey::BankAccount), Some(bank));
                                    assert!(
                                        (rate - expected_rate).abs() < 2e-12,
                                        "path={path} step={step} rate={rate}"
                                    );
                                    assert!(
                                        (bank - expected_bank).abs() < 2e-12,
                                        "path={path} step={step} bank={bank}"
                                    );
                                    Ok(false)
                                },
                                |path, trace| {
                                    assert_eq!(path, paths);
                                    assert_eq!(trace.observations.len(), event_steps.len());
                                    paths += 1;
                                    Ok(0.0)
                                },
                            )
                            .expect("prepared path simulation");
                        assert_eq!(paths, references.len());
                        assert_eq!(order.next(), None);
                    }
                }
            }
        }
    }

    #[test]
    fn pair_estimate_requires_two_complete_pricing_estimators() {
        for (values, multiplicity, oos_lsmc) in [
            (vec![], 1, false),
            (vec![1.0], 1, false),
            (vec![0.0, 2.0], 2, false),
            (vec![0.0, 2.0, 3.0], 2, false),
            (vec![0.0, 2.0, 2.0, 4.0], 2, true),
        ] {
            let split = SampleSplit {
                multiplicity,
                oos_lsmc,
            };
            assert!(money_estimate_from_pairs(&values, split, 1.0, Currency::USD).is_err());
        }
    }

    #[test]
    fn pair_estimate_uses_sample_stderr_and_student_t_interval() {
        // Both inputs represent the same two independent observations: 1 and 3.
        // Their mean is 2, sample variance is 2, and mean standard error is 1.
        for (values, multiplicity) in [(vec![1.0, 3.0], 1), (vec![0.0, 2.0, 2.0, 4.0], 2)] {
            let estimate = money_estimate_from_pairs(
                &values,
                SampleSplit {
                    multiplicity,
                    oos_lsmc: false,
                },
                1.0,
                Currency::USD,
            )
            .expect("two complete estimators");
            assert!((estimate.mean.amount() - 2.0).abs() < 1e-12);
            assert!((estimate.stderr.expect("sampled HW1F estimate") - 1.0).abs() < 1e-12);
            // Student t, one degree of freedom, 2.5% and 97.5% bounds.
            assert!(
                (estimate.ci_95.expect("sampled HW1F estimate").0.amount() + 10.706_204_736_174_7)
                    .abs()
                    < 1e-7
            );
            assert!(
                (estimate.ci_95.expect("sampled HW1F estimate").1.amount() - 14.706_204_736_174_7)
                    .abs()
                    < 1e-7
            );
            assert_eq!(estimate.num_paths, 2);
            assert_eq!(estimate.num_simulated_paths, values.len());
        }

        let max_est = money_estimate_from_pairs(
            &[f64::MAX, f64::MAX, f64::MAX, f64::MAX],
            SampleSplit {
                multiplicity: 2,
                oos_lsmc: false,
            },
            1e-290,
            Currency::USD,
        )
        .expect("MAX pairs scaled to money bounds stay finite");
        assert!((max_est.mean.amount() - f64::MAX * 1e-290).abs() / (f64::MAX * 1e-290) < 1e-14);
    }

    #[test]
    fn singleton_hw1f_run_is_rejected_before_simulation() {
        for (num_paths, antithetic, oos_lsmc) in [
            (0, false, false),
            (1, false, false),
            (1, true, false),
            (3, true, true),
        ] {
            let pricer = Hw1fMcPricer {
                model: test_model(0.05, 0.01, 0.7408182206817179),
                terminal_time: 1.0,
                sampling_times: Vec::new(),
                event_times: vec![1.0],
                config: Hw1fMcConfig {
                    num_paths,
                    antithetic,
                    oos_lsmc,
                    ..Default::default()
                },
                currency: Currency::USD,
            };
            assert!(
                pricer
                    .price(
                        || -> EventRecorder { panic!("invalid run must not create a payoff") },
                        None
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn driver_preserves_settlement_currency() {
        let pricer = Hw1fMcPricer {
            model: test_model(0.05, 0.01, 0.7408182206817179),
            terminal_time: 1.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0],
            config: Hw1fMcConfig::default(),
            currency: Currency::USD,
        };
        let est = pricer
            .price(recorder, None)
            .expect("valid settlement")
            .estimate;
        assert_eq!(est.mean, Money::from((1_i64, Currency::USD)));
        let error = pricer
            .price(
                || EventRecorder {
                    settlement: Money::from((1_i64, Currency::EUR)),
                    ..recorder()
                },
                None,
            )
            .expect_err("cannot relabel a EUR settlement as USD");
        assert!(matches!(error, Error::CurrencyMismatch { .. }));
    }

    #[test]
    fn event_grid_preserves_ties_origin_and_exact_terminal() {
        let end = 1.0_f64.next_up();
        let (grid, indices) = build_event_aligned_grid(&[0.0, 1.0, 1.0], end, &[0.5]).unwrap();
        assert_eq!(grid.times(), &[0.0, 0.5, 1.0, end]);
        assert_eq!(indices, [0, 2, 2]);
        for invalid in [0.5, f64::NAN, f64::INFINITY] {
            assert!(build_event_aligned_grid(&[1.0], invalid, &[]).is_err());
        }
        assert!(build_event_aligned_grid(&[f64::INFINITY], 1.0, &[]).is_err());
        assert!(build_event_aligned_grid(&[1.0], 1.0, &[1.2]).is_err());
    }

    #[test]
    fn workspace_limit_includes_grid_and_interval_preparation() {
        let config = Hw1fMcConfig::default();
        let bytes = check_run_storage(&config, 1.0, 1, 1, 0).unwrap();
        let limit = MAX_WORKSPACE_BYTES as u128;
        assert_eq!(limit, 512_000_000);
        assert_eq!(
            check_run_storage(&config, 1.0, 1, 1, limit - bytes).unwrap(),
            limit
        );
        assert!(check_run_storage(&config, 1.0, 1, 1, limit - bytes + 1).is_err());
        assert!(check_run_storage(&config, 1.0, 1, 1, u128::MAX).is_err());
        assert!(check_run_storage(&config, 1.0, usize::MAX, usize::MAX, 0).is_err());
    }

    #[test]
    fn tied_payoff_records_fire_in_order_at_origin_and_terminal() {
        let (grid, indices) = build_event_aligned_grid(&[0.0, 0.0, 1.0, 1.0], 1.0, &[0.5]).unwrap();
        let model = test_model(0.05, 0.01, 0.7408182206817179);
        let driver = Hw1fPaths {
            model: &model,
            grid: &grid,
            event_step_indices: &indices,
            config: &Hw1fMcConfig {
                num_paths: 2,
                antithetic: false,
                ..Default::default()
            },
        };
        driver
            .simulate(
                recorder,
                0..driver.config.num_paths,
                None,
                |_, event, trace, _, _, _| {
                    assert_eq!(trace.observations.len(), event + 1);
                    assert_eq!(trace.observations[event].step, indices[event]);
                    Ok(false)
                },
                |path, trace| {
                    let seen = &trace.observations;
                    assert_eq!(seen.len(), 4);
                    // Same independent joint-law construction as the trace panel.
                    let [rate, bank] = [
                        [0.019947255135015864, 1.026948958664756],
                        [0.0324830942902951, 1.0333346002654613],
                    ][path];
                    for event in &seen[..2] {
                        assert_eq!(event.get_key(StateKey::BankAccount), Some(1.0));
                        assert!((event.get_key(StateKey::ShortRate).unwrap() - 0.03).abs() < 2e-12);
                    }
                    for event in &seen[2..] {
                        assert!(
                            (event.get_key(StateKey::BankAccount).unwrap() - bank).abs() < 2e-12
                        );
                        assert!((event.get_key(StateKey::ShortRate).unwrap() - rate).abs() < 2e-12);
                    }
                    Ok(0.0)
                },
            )
            .unwrap();
    }

    #[test]
    fn event_grid_alignment() {
        let (grid, idx) = build_event_aligned_grid(&[1.0, 2.0, 3.0], 3.0, &[]).expect("ok");
        assert_eq!(idx.len(), 3);
        for (i, &step) in idx.iter().enumerate() {
            let expected = [1.0, 2.0, 3.0][i];
            assert!((grid.time(step) - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn non_monotone_events_error() {
        assert!(build_event_aligned_grid(&[1.0, 0.5], 1.0, &[]).is_err());
    }
}
