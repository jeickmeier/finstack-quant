use finstack_quant_core::math::{
    Compounding, scaled::ScaledFloat, solver::BrentSolver, stable_positive_log_ratio,
    summation::log_add_exp,
};
use finstack_quant_core::{Error, Result};

use super::{ShortRateModel, ShortRateTree, TreeCalibrationResult};
use crate::trees::state_price;

/// All three models use the same positive state-price propagation. Scale prices so
/// a remote state can become material again after subsequent signed rates.
impl ShortRateTree {
    fn advance(
        &self,
        step: usize,
        prices: &[ScaledFloat],
        next: &mut Vec<ScaledFloat>,
    ) -> Result<()> {
        next.clear();
        next.resize(self.width(step + 1), ScaledFloat::new(0.0));
        let dt = self.dt();
        for (index, (&q, &rate)) in prices.iter().zip(&self.rates[step]).enumerate() {
            let df = self.config.compounding.df_from_rate(rate, dt)?;
            let contribution = q.mul_scaled(ScaledFloat::new(df));
            let mut add = |child: usize, weight: f64| -> Result<()> {
                let slot = next.get_mut(child).ok_or_else(|| {
                    Error::Validation(format!("invalid branch at step {step}, node {index}"))
                })?;
                state_price::add(slot, contribution, weight);
                Ok(())
            };
            if self.config.volatility == 0.0 {
                add(0, 1.0)?;
            } else if let Some(bk) = &self.bk_trinomial {
                for (child, weight) in bk.children(step, index) {
                    add(child, weight)?;
                }
            } else {
                add(index, 0.5)?;
                add(index + 1, 0.5)?;
            }
        }
        if next
            .iter()
            .any(|q| q.is_zero() || !q.significand().is_finite())
        {
            return Err(Error::Validation(format!(
                "unresolved state prices at step {step}"
            )));
        }
        Ok(())
    }

    pub(super) fn fit(&mut self, targets: &[f64]) -> Result<()> {
        let mut q = vec![ScaledFloat::new(1.)];
        let mut next = Vec::new();
        let mut work = self.config.max_calibration_work;
        let mut offsets = Vec::new();
        for step in 0..self.config.steps {
            offsets.clear();
            for index in 0..q.len() {
                offsets.push(self.centered_state(step, index)?);
            }
            charge(&mut work, q.len())?;
            let rates = self
                .fit_row(&offsets, &q, targets[step], targets[step + 1], &mut work)
                .map_err(|e| {
                    Error::Validation(format!(
                        "{:?} calibration failed at step {step}: {e}",
                        self.config.model
                    ))
                })?;
            self.rates.push(rates);
            self.advance(step, &q, &mut next)?;
            std::mem::swap(&mut q, &mut next);
        }

        q.clear();
        q.push(ScaledFloat::new(1.));
        let mut result = TreeCalibrationResult::default();
        for (step, &target) in targets[1..].iter().enumerate() {
            charge(&mut work, q.len())?;
            self.advance(step, &q, &mut next)?;
            let model = state_price::mass(&next)?;
            let error = ((model - target) / target).abs() * 10_000.0;
            if !error.is_finite() || error > self.config.curve_fit_tolerance_bp {
                return Err(Error::Validation(format!(
                    "{:?} replay error {error} bp at maturity {}",
                    self.config.model,
                    step + 1
                )));
            }
            if step == 0 || error > result.max_error_bp {
                result.max_error_bp = error;
                result.max_error_step = step + 1;
            }
            std::mem::swap(&mut q, &mut next);
        }
        self.calibration_quality = Some(result);
        Ok(())
    }

    fn fit_row(
        &self,
        x: &[f64],
        q: &[ScaledFloat],
        previous: f64,
        target: f64,
        work: &mut usize,
    ) -> Result<Vec<f64>> {
        let dt = self.dt();
        let basis = self.config.compounding;
        let lognormal = self.config.model != ShortRateModel::HoLee;
        let mass = state_price::mass(q)?;
        let log_target = target.ln();
        if lognormal && (target >= previous || (q.len() > 1 && target >= mass)) {
            return Err(Error::Validation(
                "positive rates require strictly decreasing targets below incoming mass".into(),
            ));
        }
        if q.len() == 1 {
            let continuous = stable_positive_log_ratio(previous, target)? / dt;
            let rate = Compounding::Continuous.convert_rate(continuous, dt, &basis)?;
            return checked_row(std::iter::once(rate), lognormal);
        }

        // In the additive non-continuous case the unknown is the lowest
        // quoted rate. Every other node lies strictly above its domain edge.
        let (lo, hi) = if lognormal {
            let continuous = stable_positive_log_ratio(mass, target)? / dt;
            let forward = Compounding::Continuous
                .convert_rate(continuous, dt, &basis)?
                .ln();
            let half = x[0].abs();
            (forward - half, forward + half)
        } else if basis == Compounding::Continuous {
            let center =
                state_price::log_ratio(q, x.iter().map(|offset| -offset * dt), target)? / dt;
            return checked_row(x.iter().map(|offset| center + offset), false);
        } else {
            let edge = match basis {
                Compounding::Simple => -1.0 / dt,
                Compounding::Periodic(n) => -f64::from(n.get()),
                Compounding::Continuous => {
                    return Err(Error::Internal("unexpected continuous row".into()));
                }
            };
            let minimum_df = (log_target - state_price::log_price(q[0])).exp();
            let lower = if minimum_df.is_finite() {
                basis.rate_from_df(minimum_df, dt).or_else(|e| {
                    if minimum_df > 1.0 {
                        Ok(edge.next_up())
                    } else {
                        Err(e)
                    }
                })?
            } else {
                edge.next_up()
            };
            let continuous = stable_positive_log_ratio(mass, target)? / dt;
            (
                lower,
                Compounding::Continuous.convert_rate(continuous, dt, &basis)?,
            )
        };
        let quote = |center: f64, offset: f64| {
            if lognormal {
                (center + offset).exp()
            } else {
                center + (offset - x[0])
            }
        };
        let mut logs = Vec::with_capacity(q.len());
        let mut objective = |center: f64| -> Result<f64> {
            charge(work, q.len())?;
            logs.clear();
            for &offset in x {
                // A lognormal trial can have an unrepresentable detached
                // rate, yet its discounted mass is still a valid bracket sign.
                let log_df = if lognormal {
                    let log_rate = center + offset;
                    match basis {
                        Compounding::Continuous => -(log_rate + dt.ln()).exp(),
                        Compounding::Simple => -log_add_exp(0.0, log_rate + dt.ln()),
                        Compounding::Periodic(n) => {
                            let m = f64::from(n.get());
                            -log_add_exp(0.0, log_rate - m.ln()) * m * dt
                        }
                    }
                } else {
                    -basis.convert_rate(quote(center, offset), dt, &Compounding::Continuous)? * dt
                };
                logs.push(log_df);
            }
            let residual = state_price::log_ratio(q, logs.iter().copied(), target)?;
            if residual.is_finite() {
                Ok(residual)
            } else {
                Err(Error::Validation("nonfinite lattice fit objective".into()))
            }
        };
        let left = objective(lo)?;
        let right = objective(hi)?;
        let tolerance = self.config.curve_fit_tolerance_bp;
        let center = if left <= 0.0 && left.exp_m1().abs() * 10_000.0 <= tolerance {
            lo
        } else if right >= 0.0 && right.exp_m1().abs() * 10_000.0 <= tolerance {
            hi
        } else {
            BrentSolver::new(1e-12, 100)?.solve_in_bracket(objective, lo, hi)?
        };
        checked_row(x.iter().map(|&offset| quote(center, offset)), lognormal)
    }
}

fn charge(work: &mut usize, nodes: usize) -> Result<()> {
    *work = work
        .checked_sub(nodes)
        .ok_or_else(|| Error::Validation("short-rate tree calibration work exhausted".into()))?;
    Ok(())
}

fn checked_row(rates: impl Iterator<Item = f64>, positive: bool) -> Result<Vec<f64>> {
    let mut row = Vec::with_capacity(rates.size_hint().0);
    for rate in rates {
        if !rate.is_finite() || (positive && rate <= 0.0) || row.last() == Some(&rate) {
            return Err(Error::Validation(
                "unresolved short-rate lattice quote or spacing".into(),
            ));
        }
        row.push(rate);
    }
    Ok(row)
}
