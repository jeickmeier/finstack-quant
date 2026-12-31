use std::f64::consts::LN_2;

use finstack_quant_core::math::special_functions::{ln_gamma, log_norm_cdf};
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::math::{
    distributions::gamma_log_tails, scaled::ScaledFloat, stable_positive_log_ratio,
};
use finstack_quant_core::{Error, Result};

use super::{AssetDynamics, MertonBarrierType, MertonModel};

pub(super) const LOG_DENSITY_AT_ZERO: f64 = -0.918_938_533_204_672_7;

// log Φ(-z) + z²/2 for non-negative z. Laplace's continued fraction for
// the Mills ratio keeps the quadratic and the far-tail correction separate.
pub(super) fn scaled_log_normal_tail(z: f64) -> Result<f64> {
    if z < 8.0 {
        return Ok((0.5 * z).mul_add(z, log_norm_cdf(-z)?));
    }
    let mut tail = 0.0;
    for order in (1..=18).rev() {
        tail = f64::from(order) / (z + tail);
    }
    Ok(LOG_DENSITY_AT_ZERO - (z + tail).ln())
}

// Keep the smaller tail and restore its complement without renormalizing
// the captured Poisson mass.
pub(super) fn complementary_tails(log_pd: f64, log_survival: f64) -> Result<(f64, f64)> {
    if log_pd.is_nan() || log_survival.is_nan() || log_pd.min(log_survival) > 0.0 {
        return Err(Error::Computation(
            "unresolved Merton probability tails".into(),
        ));
    }
    if log_pd <= log_survival {
        Ok((log_pd, (-log_pd.exp()).ln_1p()))
    } else {
        Ok(((-log_survival.exp()).ln_1p(), log_survival))
    }
}

pub(super) fn log_weight(weight: ScaledFloat) -> f64 {
    f64::from(weight.exponent()).mul_add(LN_2, weight.significand().ln())
}

impl MertonModel {
    /// Inactive jumps must use the same analytic components and PCG stream as GBM.
    pub(super) fn active_jumps(&self) -> Option<(f64, f64, f64)> {
        match self.dynamics {
            AssetDynamics::JumpDiffusion {
                jump_intensity,
                jump_mean,
                jump_vol,
                ..
            } if jump_intensity > 0.0 && (jump_mean != 0.0 || jump_vol != 0.0) => {
                Some((jump_intensity, jump_mean, jump_vol))
            }
            _ => None,
        }
    }

    // Compensate jumps on the integrated count scale, separately from the
    // diffusion drift. Forming lambda * kappa first may overflow for short steps.
    pub(super) fn log_drift(&self, total_return: f64) -> Result<f64> {
        let drift = total_return - self.payout_rate - 0.5 * self.asset_vol * self.asset_vol;
        if !drift.is_finite() {
            return Err(Error::Validation(
                "Merton compensated log drift is not representable".into(),
            ));
        }
        Ok(drift)
    }

    /// Resolve the smallest admissible Poisson mixture for terminal jump pricing.
    ///
    /// Returns the retained component count and natural logarithm of the omitted
    /// probability, or `None` for inactive jumps and time zero. The omitted
    /// probability bounds the absolute truncation error of a bounded unit payoff.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Nonnegative finite model horizon in years.
    ///
    /// # Errors
    ///
    /// Rejects invalid horizons, unrepresentable intensity, exhausted work
    /// budgets or an unresolved tail.
    pub fn jump_truncation(&self, horizon: f64) -> Result<Option<(usize, f64)>> {
        if !horizon.is_finite() || horizon < 0.0 {
            return Err(Error::Validation(
                "jump horizon must be finite and non-negative".into(),
            ));
        }
        let AssetDynamics::JumpDiffusion {
            jump_intensity,
            omitted_mass_budget,
            max_terms,
            ..
        } = self.dynamics
        else {
            return Ok(None);
        };
        if horizon == 0.0 || self.active_jumps().is_none() {
            return Ok(None);
        }
        let theta = jump_intensity * horizon;
        if !theta.is_finite() || theta == 0.0 {
            return Err(Error::Validation(
                "unrepresentable integrated jump intensity".into(),
            ));
        }
        let target = omitted_mass_budget.ln();
        // P(N >= n) = P(n, theta), the lower regularized gamma probability.
        // Probe within the caller's work limit, even if 1 - budget rounds to 1.
        let mut lo = 1;
        let mut hi = max_terms;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if gamma_log_tails(mid as f64, theta)?.0 <= target {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let log_tail = gamma_log_tails(lo as f64, theta)?.0;
        if !log_tail.is_finite() || log_tail > target {
            return Err(Error::Validation(
                "jump mixture max_terms does not resolve the omitted_mass_budget".into(),
            ));
        }
        Ok(Some((lo, log_tail)))
    }

    // Conditional scaled weights, log returns and widths by count.
    // The scaled recurrence preserves remote weights through underflow.
    pub(super) fn terminal_log_components(
        &self,
        total_return: f64,
        horizon: f64,
    ) -> Result<Vec<(ScaledFloat, f64, f64)>> {
        let diffusion = self.diffusion_width(horizon)?;
        let Some((jump_intensity, jump_mean, jump_vol)) = self.active_jumps() else {
            return Ok(vec![(
                ScaledFloat::new(1.0),
                self.log_drift(total_return)? * horizon,
                diffusion,
            )]);
        };
        let (count, _) = self
            .jump_truncation(horizon)?
            .ok_or_else(|| Error::Validation("jump mixture requires positive time".into()))?;
        let theta = jump_intensity * horizon;
        let kappa = (jump_mean + 0.5 * jump_vol * jump_vol).exp_m1();
        let base = self.log_drift(total_return)?;
        let location = base.mul_add(horizon, -theta * kappa);
        if !location.is_finite() {
            return Err(Error::Validation(
                "Merton compensated log drift is not representable".into(),
            ));
        }
        let mode = (theta.floor() as usize).min(count - 1);
        let mut components = Vec::new();
        components
            .try_reserve_exact(count)
            .map_err(|err| Error::Internal(format!("Poisson mixture allocation failed: {err}")))?;
        let mut push = |n: usize, weight: ScaledFloat| -> Result<()> {
            let mean = (n as f64).mul_add(jump_mean, location);
            let width = diffusion.hypot(jump_vol * (n as f64).sqrt());
            if weight.is_zero() || weight.to_f64()? > 1.0 || !mean.is_finite() || !width.is_finite()
            {
                return Err(Error::Computation(
                    "unresolved jump mixture component".into(),
                ));
            }
            components.push((weight, mean, width));
            Ok(())
        };
        let anchor = if mode == 0 {
            -theta
        } else {
            (mode as f64).mul_add(theta.ln(), -theta) - ln_gamma(mode as f64 + 1.0)?
        };
        let anchor = ScaledFloat::new(anchor.exp());
        push(mode, anchor)?;
        let mut weight = anchor;
        for n in (1..=mode).rev() {
            weight = weight.mul_scaled(ScaledFloat::new(n as f64 / theta));
            push(n - 1, weight)?;
        }
        weight = anchor;
        for n in mode + 1..count {
            weight = weight.mul_scaled(ScaledFloat::new(theta / n as f64));
            push(n, weight)?;
        }
        components[..=mode].reverse();
        Ok(components)
    }

    // Keep the width in standard deviations. Even when σ²T underflows, the
    // distance, its normal probability and the individual widths can be regular.
    fn diffusion_width(&self, horizon: f64) -> Result<f64> {
        let width = self.asset_vol * horizon.sqrt();
        if !width.is_finite() || width == 0.0 {
            return Err(Error::Validation(
                "Merton diffusion width is not representable".into(),
            ));
        }
        Ok(width)
    }

    pub(super) fn log_moneyness(&self) -> Result<f64> {
        stable_positive_log_ratio(self.asset_value, self.debt_barrier)
    }

    pub(super) fn credit_grades_log_distance(&self, barrier_uncertainty: f64) -> Result<f64> {
        let distance = barrier_uncertainty.mul_add(barrier_uncertainty, self.log_moneyness()?);
        if !distance.is_finite() || distance < 0.0 {
            return Err(Error::Validation(
                "CreditGrades shifted log asset-to-barrier distance must be finite and non-negative"
                    .into(),
            ));
        }
        Ok(distance)
    }

    // Finger et al. (2002), evaluated in the model's native driftless law.
    // Retain both log tails because the scalar probability can round to 0 or 1.
    pub(super) fn credit_grades_log_tails(
        &self,
        horizon: f64,
        barrier_uncertainty: f64,
    ) -> Result<(f64, f64)> {
        if !horizon.is_finite() || horizon < 0.0 {
            return Err(Error::Validation(
                "CreditGrades horizon must be finite and non-negative".into(),
            ));
        }
        if barrier_uncertainty == 0.0 && self.asset_value <= self.debt_barrier {
            return Ok((0.0, f64::NEG_INFINITY));
        }
        let distance = self.credit_grades_log_distance(barrier_uncertainty)?;
        if distance == 0.0 {
            return Ok((0.0, f64::NEG_INFINITY));
        }
        let width = (self.asset_vol * horizon.sqrt()).hypot(barrier_uncertainty);
        if !width.is_finite() {
            return Err(Error::Internal(
                "CreditGrades width is not representable".into(),
            ));
        }
        let z = distance / width;
        let d = z - 0.5 * width;
        let c = z + 0.5 * width;
        let log_gaussian = -0.5 * d * d;
        if log_gaussian == f64::NEG_INFINITY && d > 0.0 {
            // Both default tails are too small even on a finite log scale.
            return Ok((f64::NEG_INFINITY, 0.0));
        }
        // c²/2 - d²/2 = distance: absorb the reflection prefactor into
        // the common Gaussian density before combining the two tails.
        let scaled_reflection = scaled_log_normal_tail(c)?;
        let log_reflection = log_gaussian + scaled_reflection;
        let log_pd = log_add_exp(log_norm_cdf(-d)?, log_reflection);
        if log_pd <= -LN_2 {
            return Ok((log_pd, (-log_pd.exp()).ln_1p()));
        }

        let (common, first, second) = if d < 0.0 {
            (log_gaussian, scaled_log_normal_tail(-d)?, scaled_reflection)
        } else {
            (0.0, log_norm_cdf(d)?, log_reflection)
        };
        let difference = -(second - first).exp_m1();
        let log_survival = common + first + difference.ln();
        if !log_survival.is_finite() || log_survival >= 0.0 {
            return Err(Error::Internal(
                "CreditGrades survival log difference is unresolved".into(),
            ));
        }
        Ok(((-log_survival.exp()).ln_1p(), log_survival))
    }

    /// Log default and survival under the pricing or native CreditGrades law.
    pub(super) fn log_tails(&self, horizon: f64) -> Result<(f64, f64)> {
        if let AssetDynamics::CreditGrades {
            barrier_uncertainty,
            ..
        } = self.dynamics
        {
            return self.credit_grades_log_tails(horizon, barrier_uncertainty);
        }
        self.tails_with_return(self.risk_free_rate, horizon)
    }

    pub(super) fn tails_with_return(&self, total_return: f64, horizon: f64) -> Result<(f64, f64)> {
        if !horizon.is_finite() || horizon < 0.0 {
            return Err(Error::Validation(
                "default probability horizon must be finite and non-negative".into(),
            ));
        }
        if horizon == 0.0
            || (self.asset_value <= self.debt_barrier
                && matches!(self.barrier_type, MertonBarrierType::FirstPassage { .. }))
        {
            return Ok(if self.asset_value <= self.debt_barrier {
                (0.0, f64::NEG_INFINITY)
            } else {
                (f64::NEG_INFINITY, 0.0)
            });
        }
        let x = self.log_moneyness()?;
        let drift = self.log_drift(total_return)?;
        match self.barrier_type {
            MertonBarrierType::Terminal => {
                if self.active_jumps().is_none() {
                    let d = drift.mul_add(horizon, x) / self.diffusion_width(horizon)?;
                    return Ok((log_norm_cdf(-d)?, log_norm_cdf(d)?));
                }
                let mut log_pd = f64::NEG_INFINITY;
                let mut log_survival = f64::NEG_INFINITY;
                for (weight, mean, width) in self.terminal_log_components(total_return, horizon)? {
                    let w = log_weight(weight);
                    let d = (x + mean) / width;
                    log_pd = log_add_exp(log_pd, w + log_norm_cdf(-d)?);
                    log_survival = log_add_exp(log_survival, w + log_norm_cdf(d)?);
                }
                complementary_tails(log_pd, log_survival)
            }
            MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            } => {
                let nu = drift - barrier_growth_rate;
                let width = self.diffusion_width(horizon)?;
                let a = nu.mul_add(horizon, x) / width;
                let c = (-nu).mul_add(horizon, x) / width;
                let density_log = -0.5 * a * a;
                let reflection = if c >= 0.0 {
                    density_log + scaled_log_normal_tail(c)?
                } else {
                    // Here nu is positive, so the multiplier cannot overflow.
                    let exponent = -2.0 * (nu / self.asset_vol) * (x / self.asset_vol);
                    exponent + log_norm_cdf(-c)?
                };
                let pd = log_add_exp(log_norm_cdf(-a)?, reflection);
                if pd <= -LN_2 {
                    return Ok((pd, (-pd.exp()).ln_1p()));
                }
                // The scaled representation also avoids subtracting two
                // rounded quadratic exponents in a small survival tail.
                let (common, first, second) = if a < 0.0 {
                    (
                        density_log,
                        scaled_log_normal_tail(-a)?,
                        scaled_log_normal_tail(c)?,
                    )
                } else {
                    (0.0, log_norm_cdf(a)?, reflection)
                };
                let survival = common + first + (-(second - first).exp_m1()).ln();
                if !survival.is_finite() || survival >= 0.0 {
                    return Err(Error::Computation(
                        "first passage survival log difference is unresolved".into(),
                    ));
                }
                Ok(((-survival.exp()).ln_1p(), survival))
            }
        }
    }

    /// Risk-neutral distance-to-default over the given horizon.
    ///
    /// DD = (ln(V/B) + (r - q - sigma^2/2) * T) / (sigma * sqrt(T))
    ///
    /// A higher DD indicates a lower probability of default.
    /// # Measure
    ///
    /// This is the **risk-neutral (Q-measure)** `d2`, driven by the risk-free
    /// rate. It is *not* the Moody's KMV distance-to-default, which uses the
    /// firm's expected physical asset return and a default point of
    /// short-term debt plus half of long-term debt. Use
    /// [`Self::distance_to_default_with_drift`] together with
    /// [`Self::kmv_default_point`] for the KMV/EDF quantity.
    ///
    /// # Dynamics
    ///
    /// Distance requires a terminal GBM law and positive horizon.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Positive finite terminal GBM horizon in years
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite horizon or an unrepresentable drift or distance.
    pub fn distance_to_default(&self, horizon: f64) -> Result<f64> {
        self.distance(self.risk_free_rate, horizon)
    }

    fn distance(&self, total_return: f64, horizon: f64) -> Result<f64> {
        if !horizon.is_finite()
            || horizon <= 0.0
            || !matches!(self.barrier_type, MertonBarrierType::Terminal)
            || !matches!(self.dynamics, AssetDynamics::GeometricBrownian)
        {
            return Err(Error::Validation(
                "distance requires terminal GBM drift and a finite positive horizon".into(),
            ));
        }
        let distance = self
            .log_drift(total_return)?
            .mul_add(horizon, self.log_moneyness()?)
            / self.diffusion_width(horizon)?;
        finstack_quant_core::validation::require_finite_f64(distance, "Merton distance to default")
    }

    /// Physical-measure (Moody's KMV) distance-to-default over the given
    /// horizon.
    ///
    /// DD = (ln(V/B) + (mu - q - sigma^2/2) * T) / (sigma * sqrt(T))
    ///
    /// This is the KMV/EDF construction: the risk-free rate is replaced by
    /// the firm's expected physical asset return, so the result measures how
    /// many standard deviations of one-year asset return separate the firm
    /// from its default point under the real-world measure. Pair it with
    /// [`Self::kmv_default_point`] to reproduce the KMV default point
    /// convention when building the model.
    ///
    /// # Arguments
    ///
    /// * `asset_drift` - Expected **physical** total return on the firm's
    ///   assets `mu`, continuously compounded and expressed as a decimal
    ///   fraction (`0.09` is 9% per annum). This replaces the risk-free rate
    ///   in the drift; the model's `payout_rate` is still subtracted.
    /// * `horizon` - Positive finite terminal GBM horizon in years
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `asset_drift` is not finite, or if
    /// the model uses `CreditGrades` dynamics, whose survival function is
    /// driftless by construction and therefore has no physical-measure
    /// counterpart.
    pub fn distance_to_default_with_drift(&self, asset_drift: f64, horizon: f64) -> Result<f64> {
        self.check_drift_supported(asset_drift, "distance_to_default_with_drift")?;
        self.distance(asset_drift, horizon)
    }

    /// Reject drift-parameterised queries the configured dynamics cannot
    /// answer.
    fn check_drift_supported(&self, asset_drift: f64, method: &str) -> Result<()> {
        if !asset_drift.is_finite() {
            return Err(Error::Validation(format!(
                "{method}: asset_drift must be finite, got {asset_drift}"
            )));
        }
        if matches!(self.dynamics, AssetDynamics::CreditGrades { .. }) {
            return Err(Error::Validation(format!(
                "{method}: CreditGrades dynamics are driftless by construction \
                 (Finger et al. 2002), so no physical-measure distance-to-default \
                 or EDF is defined. Use GeometricBrownian dynamics for KMV/EDF work."
            )));
        }
        Ok(())
    }

    /// Cumulative default probability over the given horizon.
    ///
    /// # Measure
    ///
    /// For GBM and jump diffusion, this is the **risk-neutral (Q-measure)**
    /// probability. It uses the risk-free rate, not the firm's expected
    /// return under the physical measure. Use
    /// [`Self::default_probability_with_drift`] for the model's physical
    /// counterpart. CreditGrades uses its own driftless survival law.
    ///
    /// - **Terminal barrier, `GeometricBrownian`**: PD = N(-DD) (Merton 1974).
    /// - **Terminal barrier, `JumpDiffusion`**: the Merton (1976) Poisson
    ///   mixture. Conditional on `n` jumps the terminal log-asset value is
    ///   Gaussian with mean shifted by `n * mu_J` and variance inflated by
    ///   `n * sigma_J^2`, so
    ///
    ///   PD = Σ_n e^{-λT}(λT)^n/n! · N(-(ln(V/B) + (r-q-λκ-σ²/2)T + n·mu_J) / sqrt(σ²T + n·sigma_J²))
    ///
    ///   with `κ = exp(mu_J + sigma_J²/2) - 1`. `JumpDiffusion` is rejected
    ///   with a first-passage barrier at construction time.
    /// - **First-passage barrier**: Black-Cox (1976) closed-form with
    ///   exponentially growing barrier `B(t) = B * exp(g * t)`. The distance
    ///   process `X_t = ln(V_t / B(t))` is Brownian motion with drift
    ///   `nu = mu - g` (where `mu = r - q - sigma^2/2`) started at
    ///   `x0 = ln(V/B)`, and the first-passage probability to 0 is
    ///
    ///   PD = N(-(x0 + nu*T) / (sigma*sqrt(T)))
    ///      + exp(-2*nu*x0 / sigma^2) * N((-x0 + nu*T) / (sigma*sqrt(T)))
    ///
    /// - **`CreditGrades`**: the driftless Finger et al. (2002) approximation
    ///   retains its origin default mass. At zero barrier uncertainty it
    ///   reduces to flat first passage, counting initial touch or breach.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Finite nonnegative model years. Zero tests the initial
    ///   barrier or retains native CreditGrades origin default mass.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-finite horizon, an undefined Gaussian variate,
    /// an active jump mixture exceeding the caller’s term budget, or a structural
    /// probability outside the finite numerical range. CreditGrades also
    /// rejects negative horizons and unresolved probability tails.
    pub fn default_probability(&self, horizon: f64) -> Result<f64> {
        Ok(self.log_tails(horizon)?.0.exp())
    }

    /// Cumulative default probabilities over a grid of horizons.
    ///
    /// Evaluates [`Self::default_probability`] at each horizon, in input
    /// order, so hosts build a PD term structure with one call.
    ///
    /// # Arguments
    ///
    /// * `horizons` - Elapsed model years, subject to the selected dynamics'
    ///   horizon and origin rules in [`Self::default_probability`]. An empty
    ///   slice returns an empty vector.
    ///
    /// # Errors
    ///
    /// Propagates the first horizon or numerical error from [`Self::default_probability`].
    pub fn default_probabilities(&self, horizons: &[f64]) -> Result<Vec<f64>> {
        horizons
            .iter()
            .map(|horizon| self.default_probability(*horizon))
            .collect()
    }

    /// Physical-measure model probability over the given
    /// horizon.
    ///
    /// Identical dispatch to [`Self::default_probability`], with the firm's
    /// expected physical asset return substituted for the risk-free rate.
    /// For a physical jump query the model must be constructed with
    /// physical jump parameters. No empirical EDF mapping is applied.
    ///
    /// # Arguments
    ///
    /// * `asset_drift` - Expected **physical** total return on the firm's
    ///   assets `mu`, continuously compounded and expressed as a decimal
    ///   fraction (`0.09` is 9% per annum). Replaces the risk-free rate in
    ///   the drift; the model's `payout_rate` is still subtracted, and under
    ///   `JumpDiffusion` the Poisson compensator still applies.
    /// * `horizon` - Finite nonnegative model horizon in years
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite drift or horizon, an undefined
    /// Gaussian variate, or a driftless CreditGrades specification.
    /// Numerically unresolved probabilities return a computation error.
    pub fn default_probability_with_drift(&self, asset_drift: f64, horizon: f64) -> Result<f64> {
        self.check_drift_supported(asset_drift, "default_probability_with_drift")?;
        Ok(self.tails_with_return(asset_drift, horizon)?.0.exp())
    }

    /// Moody's KMV default point: short-term debt plus half of long-term
    /// debt.
    ///
    /// The KMV framework does not use total liabilities as the default
    /// barrier. Empirically firms default when asset value falls to roughly
    /// current liabilities plus half of long-term liabilities, because
    /// long-dated debt does not have to be repaid immediately. Feed the
    /// result in as `debt_barrier` when building a model for KMV/EDF work.
    ///
    /// # Arguments
    ///
    /// * `short_term_debt` - Book value of debt and other liabilities due
    ///   within one year, in the issuer's reporting currency. Must be finite
    ///   and non-negative.
    /// * `long_term_debt` - Book value of debt maturing beyond one year, in
    ///   the same currency. Must be finite and non-negative; exactly half of
    ///   it enters the default point.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if either input is non-finite or
    /// negative, or if the resulting default point is not finite and positive (a firm with no
    /// liabilities has no default point).
    pub fn kmv_default_point(short_term_debt: f64, long_term_debt: f64) -> Result<f64> {
        if !(short_term_debt.is_finite() && short_term_debt >= 0.0) {
            return Err(Error::Validation(format!(
                "kmv_default_point: short_term_debt must be finite and >= 0, \
                 got {short_term_debt}"
            )));
        }
        if !(long_term_debt.is_finite() && long_term_debt >= 0.0) {
            return Err(Error::Validation(format!(
                "kmv_default_point: long_term_debt must be finite and >= 0, \
                 got {long_term_debt}"
            )));
        }
        let default_point = 0.5f64.mul_add(long_term_debt, short_term_debt);
        if !default_point.is_finite() || default_point <= 0.0 {
            return Err(Error::Validation(
                "kmv_default_point: short_term_debt + 0.5 * long_term_debt must be finite and > 0; \
                 a firm with no liabilities has no default point"
                    .to_string(),
            ));
        }
        Ok(default_point)
    }
}

#[cfg(test)]
#[path = "tests/default_probability.rs"]
mod tests;
