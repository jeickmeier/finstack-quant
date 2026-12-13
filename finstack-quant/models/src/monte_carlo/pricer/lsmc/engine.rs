use super::types::reserve;
use super::{ExerciseBoundaryPoint, LsmcPricer, LsmcResult};
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::estimate::{Estimate, independent_estimator_stats};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::results::MoneyEstimate;
use crate::monte_carlo::rng::philox::PhiloxRng;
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
    known: Option<(usize, f64)>,
}

pub(super) fn exercise_now(immediate: f64, values: &[f64], paired: bool) -> Result<bool> {
    Ok(immediate > 0.
        && independent_estimator_stats(values, paired)?
            .get_mean()?
            .is_some_and(|m| immediate > m))
}

impl<'a> ExercisePolicy<'a> {
    pub(super) fn train(pricer: &'a LsmcPricer, market: &OptionMarketParams) -> Result<Self> {
        market.validate_allow_zero_vol()?;
        if market.time_to_expiry.to_bits() != pricer.grid.t_max().to_bits() {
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
        };
        if market.volatility == 0. {
            let mut spot = market.spot;
            let mut dates = pricer.dates.iter().copied().peekable();
            for step in 0..=pricer.grid.num_steps() {
                if step > 0 {
                    spot = policy.advance(spot, step - 1, 0.)?;
                }
                if dates.peek() == Some(&step) {
                    dates.next();
                    let today = policy.discount(policy.immediate(spot), step, 0)?;
                    if policy.known.is_none_or(|(_, prior)| today >= prior) {
                        policy.known = Some((step, today));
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
        let t = self.pricer.grid.times();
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
                t: grid.time(index),
                dt: grid.dt(index),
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
        let stride = self.pricer.grid.num_steps() + 1;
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
        let expiry = self.pricer.grid.num_steps();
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
                self.pricer.grid.time(step),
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
            if exercise_now(immediate, &responses, settings.antithetic)? {
                self.known = Some((0, immediate));
            }
        }
        Ok(())
    }

    fn price_row(&self, row: &[f64]) -> Result<f64> {
        for rule in &self.rules {
            if rule.continue_only {
                continue;
            }
            let spot = row[rule.step];
            let immediate = self.immediate(spot);
            if immediate > 0. && immediate > rule.continuation(spot, self.market.strike)? {
                return self.discount(immediate, rule.step, 0);
            }
        }
        let expiry = self.pricer.grid.num_steps();
        self.discount(self.immediate(row[expiry]), expiry, 0)
    }

    /// Replay this policy without selecting exercise on the pricing sample.
    ///
    /// # Arguments
    ///
    /// * `pricing_start` - First group ID in a contiguous pricing range under
    ///   the frozen root seed. Must exclude training and fit in u64.
    pub fn price(&self, pricing_start: u64) -> Result<LsmcResult> {
        self.pricer.validate_interval(&self.market, pricing_start)?;
        let settings = &self.pricer.settings;
        let estimate = if let Some((_, amount)) = self.known {
            MoneyEstimate::deterministic(Money::from_model_value(amount, settings.currency)?)
        } else {
            let paths = self.paths(pricing_start, settings.num_paths)?;
            let mut values = reserve(settings.num_paths * settings.legs())?;
            for (leg, row) in paths
                .chunks_exact(self.pricer.grid.num_steps() + 1)
                .enumerate()
            {
                let pv = self
                    .price_row(row)
                    .and_then(|value| Money::from_model_value(value, settings.currency))
                    .map_err(|e| Error::Validation(format!("LSMC pricing leg {leg}: {e}")))?;
                values.push(pv.amount());
            }
            let stats = independent_estimator_stats(&values, settings.antithetic)?;
            let estimate = Estimate::from_stats(&stats)?.with_num_simulated_paths(values.len());
            MoneyEstimate::from_estimate(estimate, settings.currency)?
        };
        Ok(LsmcResult {
            estimate,
            exercise_boundary: self.rules.clone(),
            training_groups: self.training_groups,
            training_simulated_paths: self.training_groups * settings.legs(),
            exercised_at_start: self.known.is_some_and(|(step, _)| step == 0),
            deterministic_step: self.known.map(|(step, _)| step),
            pricing_start: self.known.is_none().then_some(pricing_start),
            basis_degree: settings.basis_degree,
            rank_tolerance: settings.rank_tolerance,
        })
    }
}
