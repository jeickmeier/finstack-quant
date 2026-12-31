use super::types::reserve;
use super::{ExerciseBoundaryPoint, LsmcPricer, LsmcResult};
use crate::capture::{
    CapturedCashflow, CapturedPath, PathRecorder, PathRequest, PricingCapture, PricingEvent,
};
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::estimate::{Estimate, independent_estimator_stats};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::results::MoneyEstimate;
use crate::monte_carlo::results::RunMetadata;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::{Discretization, RandomStream, StepInterval};
use crate::types::OptionMarketParams;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

/// Immutable training result. Replay draws only from the frozen market,
/// grid, exercise rights and seed, so callers cannot substitute a different law.
pub struct ExercisePolicy<'a> {
    pricer: &'a LsmcPricer,
    market: OptionMarketParams,
    process: GbmProcess,
    scheme: ExactGbm,
    pub(super) training_groups: usize,
    rules: Vec<ExerciseBoundaryPoint>,
    known: Option<Settlement>,
    // The opening comparison belongs to the fitted policy, not to any
    // individual held-out path. A zero intrinsic bypasses regression.
    origin_continuation: Option<f64>,
}

#[derive(Clone, Copy)]
struct Settlement {
    step: usize,
    amount: f64,
    pv: f64,
}

pub(super) fn origin_decision(
    immediate: f64,
    values: &[f64],
    paired: bool,
) -> Result<(bool, Option<f64>)> {
    if immediate <= 0. {
        return Ok((false, None));
    }
    let continuation = independent_estimator_stats(values, paired)?.get_mean()?;
    Ok((continuation.is_some_and(|m| immediate > m), continuation))
}

impl<'a> ExercisePolicy<'a> {
    pub(super) fn train(pricer: &'a LsmcPricer, market: &OptionMarketParams) -> Result<Self> {
        market.validate()?;
        if market.time_to_expiry.to_bits() != pricer.grid.get_t_max().to_bits() {
            return Err(Error::Validation(
                "LSMC grid must end at time_to_expiry".into(),
            ));
        }
        let process = GbmProcess::new(GbmParams::new(
            market.rate,
            market.dividend_yield,
            market.volatility,
        )?);
        let mut scheme = ExactGbm::new();
        scheme.prepare(&process, &pricer.grid);
        let mut policy = Self {
            pricer,
            market: market.clone(),
            process,
            scheme,
            training_groups: pricer.training_groups(market),
            rules: reserve(
                pricer.dates.len() - 1 - usize::from(pricer.settings.exercise_at_start),
            )?,
            known: None,
            origin_continuation: None,
        };
        if market.volatility == 0. {
            let mut spot = market.spot;
            let mut dates = pricer.dates.iter().copied().peekable();
            for step in 0..=pricer.grid.get_num_steps() {
                if step > 0 {
                    spot = policy.advance(spot, step - 1, 0.)?;
                }
                if dates.peek() == Some(&step) {
                    dates.next();
                    let amount = policy.immediate(spot);
                    let pv = policy.discount(amount, step, 0)?;
                    if step > 0
                        && pricer.settings.exercise_at_start
                        && policy.origin_continuation.is_none_or(|prior| pv >= prior)
                    {
                        policy.origin_continuation = Some(pv);
                    }
                    if policy.known.is_none_or(|prior| pv >= prior.pv) {
                        policy.known = Some(Settlement { step, amount, pv });
                    }
                }
            }
        } else if policy.training_groups > 0 {
            let paths = policy.paths(0, policy.training_groups)?;
            policy.rollback(&paths)?;
        }
        Ok(policy)
    }

    fn immediate(&self, spot: f64) -> f64 {
        self.market.option_type.intrinsic(spot, self.market.strike)
    }

    fn discount(&self, amount: f64, from: usize, to: usize) -> Result<f64> {
        if amount == 0. || from == to {
            return Ok(amount);
        }
        let t = self.pricer.grid.get_times();
        let exponent = -self.market.rate * (t[from] - t[to]);
        let factor = exponent.exp();
        let direct = amount * factor;
        // A subnormal discount has already lost precision even if a large
        // cash amount brings the product back into the normal range.
        if factor.is_normal() && direct.is_normal() {
            return Ok(direct);
        }
        let value = (amount.ln() + exponent).exp();
        if !value.is_finite() || value <= 0. {
            return Err(Error::Validation(format!(
                "LSMC cash discount outside range between steps {from} and {to}"
            )));
        }
        Ok(value)
    }

    fn advance(&self, spot: f64, index: usize, z: f64) -> Result<f64> {
        let grid = &self.pricer.grid;
        let mut x = [spot];
        self.scheme.step_at(
            StepInterval {
                index,
                t: grid.get_time(index)?,
                dt: grid.get_dt(index)?,
            },
            &self.process,
            &mut x,
            &[z],
            &mut [],
        )?;
        if !x[0].is_finite() || x[0] <= 0. {
            return Err(Error::Validation(format!(
                "LSMC invalid GBM spot after interval {index}"
            )));
        }
        Ok(x[0])
    }

    fn paths(&self, start: u64, groups: usize) -> Result<Vec<f64>> {
        let settings = &self.pricer.settings;
        let stride = self.pricer.grid.get_num_steps() + 1;
        let width = stride * settings.legs();
        let mut rows = reserve(groups * width)?;
        rows.resize(groups * width, self.market.spot);
        let fill = |(i, legs): (usize, &mut [f64])| -> Result<()> {
            let mut rng = PhiloxRng::with_stream(settings.seed, start + i as u64);
            for step in 0..stride - 1 {
                let z = rng.next_std_normal()?;
                for (leg, row) in legs.chunks_exact_mut(stride).enumerate() {
                    row[step + 1] = self
                        .advance(row[step], step, if leg == 0 { z } else { -z })
                        .map_err(|e| {
                            Error::Validation(format!(
                                "LSMC stream {}, leg {leg}: {e}",
                                start + i as u64
                            ))
                        })?;
                }
            }
            Ok(())
        };
        #[cfg(not(target_arch = "wasm32"))]
        if settings.use_parallel {
            use rayon::prelude::*;
            if let Some(error) = rows
                .par_chunks_mut(width)
                .enumerate()
                .map(fill)
                .find_map_first(Result::err)
            {
                return Err(error);
            }
            return Ok(rows);
        }
        rows.chunks_exact_mut(width)
            .enumerate()
            .try_for_each(fill)?;
        Ok(rows)
    }

    fn rollback(&mut self, paths: &[f64]) -> Result<()> {
        let settings = &self.pricer.settings;
        let expiry = self.pricer.grid.get_num_steps();
        let stride = expiry + 1;
        let legs = self.training_groups * settings.legs();
        let mut selected = reserve(legs)?;
        for row in paths.chunks_exact(stride) {
            selected.push((expiry, self.immediate(row[expiry])));
        }
        let interior = &self.pricer.dates
            [usize::from(settings.exercise_at_start)..self.pricer.dates.len() - 1];
        let capacity = if interior.is_empty() { 0 } else { legs };
        let mut spots = reserve(capacity)?;
        let mut responses = reserve(capacity)?;
        let mut indices = reserve(capacity)?;
        for &step in interior.iter().rev() {
            spots.clear();
            responses.clear();
            indices.clear();
            let mut groups = 0;
            let mut previous = None;
            for (i, row) in paths.chunks_exact(stride).enumerate() {
                if self.immediate(row[step]) > 0. {
                    let group = i / settings.legs();
                    if previous != Some(group) {
                        groups += 1;
                        previous = Some(group);
                    }
                    indices.push(i);
                    spots.push(row[step]);
                    let (date, cash) = selected[i];
                    responses.push(self.discount(cash, date, step)?);
                }
            }
            let mut rule = ExerciseBoundaryPoint::fit(
                settings,
                step,
                self.pricer.grid.get_time(step)?,
                self.market.strike,
                groups,
                &spots,
                &responses,
            )
            .map_err(|e| Error::Validation(format!("LSMC training step {step}: {e}")))?;
            if !rule.continue_only {
                for (&i, &spot) in indices.iter().zip(&spots) {
                    let immediate = self.immediate(spot);
                    if immediate > rule.continuation(spot, self.market.strike)? {
                        selected[i] = (step, immediate);
                        rule.exercised_paths += 1;
                    }
                }
                rule.critical_spot = rule.crossing(&mut spots, &self.market)?;
            }
            self.rules.push(rule);
        }
        self.rules.reverse();
        let immediate = self.immediate(self.market.spot);
        if settings.exercise_at_start && immediate > 0. {
            responses.clear();
            if responses.capacity() == 0 {
                responses = reserve(legs)?;
            }
            for (step, cash) in selected {
                responses.push(self.discount(cash, step, 0)?);
            }
            let (exercise, continuation) =
                origin_decision(immediate, &responses, settings.antithetic)?;
            self.origin_continuation = continuation;
            if exercise {
                self.known = Some(Settlement {
                    step: 0,
                    amount: immediate,
                    pv: immediate,
                });
            }
        }
        Ok(())
    }

    fn origin_event(&self) -> PricingEvent {
        let exercised = self.known.is_some_and(|s| s.step == 0);
        let immediate = self.immediate(self.market.spot);
        PricingEvent {
            step: 0,
            time: 0.,
            kind: if exercised { "exercise" } else { "continue" }.into(),
            exercise: Some(immediate),
            continuation: self.origin_continuation,
            value: if exercised {
                Some(immediate)
            } else {
                self.origin_continuation
            },
        }
    }

    fn recorder(&self, request: PathRequest) -> Result<PathRecorder> {
        let settings = &self.pricer.settings;
        let simulated = self.known.is_none();
        // A positive-step deterministic policy has a single actual series.
        // An origin exercise never constructs a trajectory recorder.
        let population = if simulated {
            settings.num_paths * settings.legs()
        } else {
            1
        };
        request.storage_bytes(population, self.pricer.grid.get_num_steps(), 1, false)?;
        let mut recorder = PathRecorder::new(
            request,
            population,
            settings.currency,
            "GBM LSMC",
            &["spot"],
        )?;
        let dataset = recorder.dataset_mut();
        dataset.basis = Some("per unit".into());
        dataset.factors[0].unit = settings.currency.to_string();
        dataset.parameters = self.process.metadata().parameters;
        dataset
            .parameters
            .insert("strike".into(), self.market.strike);
        dataset.run = Some(RunMetadata {
            times: self.pricer.grid.get_times().to_vec(),
            seed: simulated.then_some(settings.seed),
            antithetic: simulated && settings.antithetic,
            chunk_size: 1,
            num_steps: self.pricer.grid.get_num_steps(),
            use_parallel: simulated && settings.use_parallel,
        });
        Ok(recorder)
    }

    fn capture_known(
        &self,
        request: PathRequest,
        settlement: Settlement,
    ) -> Result<PricingCapture> {
        if settlement.step == 0 {
            return Ok(if request.events {
                PricingCapture {
                    events: vec![self.origin_event()],
                    ..Default::default()
                }
            } else {
                PricingCapture::failed("LSMC exercised at inception without any pricing paths")
            });
        }
        let mut recorder = self.recorder(request)?;
        self.record_settlement(&mut recorder, CapturedPath::new(0), None, settlement)?;
        Ok(recorder.finish())
    }

    fn price_row(
        &self,
        row: &[f64],
        mut events: Option<&mut Vec<PricingEvent>>,
    ) -> Result<(usize, f64)> {
        for rule in &self.rules {
            if rule.continue_only && events.is_none() {
                continue;
            }
            let spot = row[rule.step];
            let immediate = self.immediate(spot);
            let continuation = if !rule.continue_only && immediate > 0. {
                Some(rule.continuation(spot, self.market.strike)?)
            } else {
                None
            };
            let exercise = continuation.is_some_and(|value| immediate > value);
            if let Some(events) = events.as_deref_mut() {
                events.push(PricingEvent {
                    step: rule.step,
                    time: rule.time,
                    kind: if exercise { "exercise" } else { "continue" }.into(),
                    exercise: Some(immediate),
                    value: exercise.then_some(immediate),
                    continuation,
                });
            }
            if exercise {
                return Ok((rule.step, immediate));
            }
        }
        let expiry = self.pricer.grid.get_num_steps();
        Ok((expiry, self.immediate(row[expiry])))
    }

    fn record_settlement(
        &self,
        recorder: &mut PathRecorder,
        mut path: CapturedPath,
        row: Option<&[f64]>,
        settlement: Settlement,
    ) -> Result<()> {
        let Settlement { step, amount, pv } = settlement;
        let grid = &self.pricer.grid;
        let request = recorder.request();
        let kind = if step < grid.get_num_steps() {
            "exercise"
        } else {
            "settlement"
        };
        if request.states || request.payoffs {
            // A zero-volatility policy needs no stored fit trajectory. Replay
            // only its settled prefix using the same prepared grid and scheme.
            let mut spot = self.market.spot;
            for index in 0..=step {
                if let Some(row) = row {
                    spot = row[index];
                } else if index > 0 {
                    spot = self.advance(spot, index - 1, 0.)?;
                }
                let payoff = (request.payoffs && self.pricer.dates.binary_search(&index).is_ok())
                    .then(|| self.immediate(spot));
                path.point(
                    grid.get_time(index)?,
                    if request.states {
                        std::slice::from_ref(&spot)
                    } else {
                        &[]
                    },
                    payoff,
                );
            }
        }
        path.pv = pv;
        path.termination_step = (step < grid.get_num_steps()).then_some(step);
        let payment = Money::from_model_value(amount, self.pricer.settings.currency)?;
        path.settlement = Some(payment);
        if request.events && path.events.last().is_none_or(|event| event.step != step) {
            path.events.push(PricingEvent {
                step,
                time: grid.get_time(step)?,
                kind: kind.into(),
                value: Some(amount),
                exercise: Some(amount),
                ..Default::default()
            });
        }
        if request.cashflows {
            path.cashflows.push(CapturedCashflow {
                step,
                time: grid.get_time(step)?,
                payment_time: Some(grid.get_time(step)?),
                payment_date: None,
                discount_factor: Some(self.discount(1., step, 0)?),
                amount: payment,
                component: kind.into(),
            });
        }
        recorder.push(path);
        Ok(())
    }

    /// Replay this policy without selecting exercise on the pricing sample.
    ///
    /// # Arguments
    ///
    /// * `pricing_start` - First group ID in a contiguous pricing range under
    ///   the frozen root seed. Must exclude training and fit in u64.
    pub fn price(&self, pricing_start: u64) -> Result<LsmcResult> {
        let _capture_scope = crate::capture::enter_direct_price(self.pricer.capture);
        self.pricer.validate_interval(&self.market, pricing_start)?;
        let settings = &self.pricer.settings;
        let request = self.pricer.capture.or_else(crate::capture::path_request);
        if let Some(request) = request {
            request.validate()?;
        }
        let (estimate, mut capture) = if let Some(known) = self.known {
            let amount = Money::from_model_value(known.pv, settings.currency)?;
            // Only the fitted policy determines the available trajectories.
            // A late admission or replay failure cannot invalidate its price.
            let capture = request.map(|request| {
                self.capture_known(request, known)
                    .unwrap_or_else(|e| PricingCapture::failed(e.to_string()))
            });
            (MoneyEstimate::deterministic(amount), capture)
        } else {
            let mut recorder = request.map(|request| self.recorder(request)).transpose()?;
            let paths = self.paths(pricing_start, settings.num_paths)?;
            let mut values = reserve(settings.num_paths * settings.legs())?;
            for (leg, row) in paths
                .chunks_exact(self.pricer.grid.get_num_steps() + 1)
                .enumerate()
            {
                let selected = recorder.as_mut().filter(|r| r.includes(leg));
                let mut path = selected.as_ref().map(|_| CapturedPath::new(leg));
                let events = if selected.as_ref().is_some_and(|r| r.request().events) {
                    path.as_mut().map(|p| &mut p.events)
                } else {
                    None
                };
                let failure = |e| Error::Validation(format!("LSMC pricing leg {leg}: {e}"));
                let (step, cash) = self.price_row(row, events).map_err(failure)?;
                let pv = self
                    .discount(cash, step, 0)
                    .and_then(|value| Money::from_model_value(value, settings.currency))
                    .map_err(failure)?;
                if let (Some(recorder), Some(mut path)) = (selected, path) {
                    if settings.antithetic {
                        path.pair(leg / 2, leg % 2 == 1);
                    }
                    let settlement = Settlement {
                        step,
                        amount: cash,
                        pv: pv.amount(),
                    };
                    if let Err(error) =
                        self.record_settlement(recorder, path, Some(row), settlement)
                    {
                        recorder.fail(error.to_string());
                    }
                }
                values.push(pv.amount());
            }
            let stats = independent_estimator_stats(&values, settings.antithetic)?;
            let estimate = Estimate::from_stats(&stats)?.with_num_simulated_paths(values.len());
            (
                MoneyEstimate::from_estimate(estimate, settings.currency)?,
                recorder.map(PathRecorder::finish),
            )
        };
        let exercised_at_start = self.known.is_some_and(|s| s.step == 0);
        if settings.exercise_at_start
            && !exercised_at_start
            && request.is_some_and(|r| r.events)
            && let Some(data) = &mut capture
            && data.error.is_none()
        {
            data.events.push(self.origin_event());
        }
        if self.pricer.capture.is_none()
            && let Some(data) = capture.take()
        {
            crate::capture::publish(data);
        }
        Ok(LsmcResult {
            estimate,
            capture,
            exercise_boundary: self.rules.clone(),
            training_groups: self.training_groups,
            training_simulated_paths: self.training_groups * settings.legs(),
            exercised_at_start,
            deterministic_step: self.known.map(|s| s.step),
            pricing_start: self.known.is_none().then_some(pricing_start),
            basis_degree: settings.basis_degree,
            rank_tolerance: settings.rank_tolerance,
        })
    }
}
