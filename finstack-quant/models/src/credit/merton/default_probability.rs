use std::f64::consts::LN_2;

use finstack_quant_core::math::special_functions::{ln_gamma, log_norm_cdf, norm_cdf};
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::{Error, Result};

use super::{AssetDynamics, MertonBarrierType, MertonModel};

pub(super) const LOG_DENSITY_AT_ZERO: f64 = -0.918_938_533_204_672_7;

// log(exp(a) + exp(b)), including the case where either term is zero.
pub(super) fn log_sum_probabilities(a: f64, b: f64) -> f64 {
    let larger = a.max(b);
    let smaller = a.min(b);
    if smaller == f64::NEG_INFINITY {
        return larger;
    }
    larger + (smaller - larger).exp().ln_1p()
}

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

fn checked_probability(value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value.clamp(0.0, 1.0))
    } else {
        Err(Error::Internal(
            "non-finite Merton default probability".into(),
        ))
    }
}

impl MertonModel {
    /// Inactive jumps must use the same analytic components and PCG stream as GBM.
    pub(super) fn active_jumps(&self) -> Option<(f64, f64, f64)> {
        match self.dynamics {
            AssetDynamics::JumpDiffusion {
                jump_intensity,
                jump_mean,
                jump_vol,
            } if jump_intensity > 0.0 && (jump_mean != 0.0 || jump_vol != 0.0) => {
                Some((jump_intensity, jump_mean, jump_vol))
            }
            _ => None,
        }
    }

    /// Diffusion log-drift of `ln(V_t)` for a caller-supplied total asset
    /// return.
    ///
    /// `total_return` is `r` under the risk-neutral measure and the expected
    /// physical asset return `mu` under the real-world measure. Under
    /// jump-diffusion the Poisson compensator `-lambda * kappa` is subtracted
    /// so that `E[V_T] = V_0 * exp((total_return - q) * T)` in both measures.
    #[inline]
    pub(super) fn log_drift(&self, total_return: f64) -> Result<f64> {
        let base = total_return - self.payout_rate - 0.5 * self.asset_vol * self.asset_vol;
        let drift = match self.active_jumps() {
            Some((intensity, mean, vol)) => {
                let kappa = (mean + 0.5 * vol * vol).exp_m1();
                base - intensity * kappa
            }
            None => base,
        };
        if !drift.is_finite() {
            return Err(Error::Validation(
                "Merton compensated log drift is not representable".into(),
            ));
        }
        Ok(drift)
    }

    /// Poisson-mixture decomposition of `ln(V_T / V_0)` at the terminal date.
    ///
    /// Returns `(weight, mean, standard deviation)` triples such that, conditional on
    /// component `n`, `ln(V_T/V_0) ~ Normal(mean_n, std_dev_n²)`. Geometric
    /// Brownian motion yields the single component
    /// `(1, mu*T, sigma*sqrt(T))`; Merton (1976) jump-diffusion yields the
    /// Poisson mixture `w_n = e^{-lambda T}(lambda T)^n / n!` with
    /// `mean_n = mu*T + n*mu_J` and `std_dev_n² = sigma^2*T + n*sigma_J^2`.
    ///
    /// The series is truncated once the remaining Poisson mass is
    /// negligible, so the weights sum to 1 within `f64` precision.
    pub(super) fn terminal_log_components(
        &self,
        log_drift: f64,
        horizon: f64,
    ) -> Result<Vec<(f64, f64, f64)>> {
        let diffusion = self.diffusion_width(horizon)?;
        let Some((jump_intensity, jump_mean, jump_vol)) = self.active_jumps() else {
            return Ok(vec![(1.0, log_drift * horizon, diffusion)]);
        };

        let lambda_t = jump_intensity * horizon;
        if lambda_t == 0.0 {
            return Ok(vec![(1.0, log_drift * horizon, diffusion)]);
        }
        // Poisson tail beyond mean + 10 standard deviations carries less than
        // 1e-15 of the mass, which is below the accuracy of `norm_cdf`.
        let n_max = (lambda_t + 10.0 * lambda_t.sqrt()).ceil().max(20.0) as usize;
        let count = n_max
            .checked_add(1)
            .ok_or_else(|| Error::Internal("Poisson mixture exceeds capacity".into()))?;
        if count > 1_000_000 {
            return Err(Error::Validation(
                "Merton Poisson mixture exceeds the 1000000-term limit".into(),
            ));
        }
        let mut components = Vec::new();
        components
            .try_reserve_exact(count)
            .map_err(|err| Error::Internal(format!("Poisson mixture allocation failed: {err}")))?;
        for n in 0..=n_max {
            components.push((
                0.0,
                log_drift.mul_add(horizon, n as f64 * jump_mean),
                diffusion.hypot(jump_vol * (n as f64).sqrt()),
            ));
        }
        // Start at the mode: exp(-lambda_t) underflows at about 746,
        // even though probabilities near the mean are still substantial.
        // ln Γ(mode + 1) = ln(mode!) gives a finite mode probability, anchoring
        // both recurrence directions without building large factorials.
        let mode = lambda_t.floor() as usize;
        let mode_log_weight =
            -lambda_t + mode as f64 * lambda_t.ln() - ln_gamma(mode as f64 + 1.0)?;
        components[mode].0 = mode_log_weight.exp();
        for n in (1..=mode).rev() {
            components[n - 1].0 = components[n].0 * n as f64 / lambda_t;
        }
        for n in (mode + 1)..=n_max {
            components[n].0 = components[n - 1].0 * lambda_t / n as f64;
        }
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
        let log_pd = log_sum_probabilities(log_norm_cdf(-d)?, log_reflection);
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

    /// Terminal-barrier default probability for a given diffusion log-drift.
    fn terminal_pd(&self, log_drift: f64, horizon: f64) -> Result<f64> {
        let log_moneyness = self.log_moneyness()?;
        self.terminal_log_components(log_drift, horizon)?
            .into_iter()
            .map(|(weight, mean, width)| Ok(weight * norm_cdf(-(log_moneyness + mean) / width)?))
            .sum::<Result<f64>>()
            .and_then(checked_probability)
    }

    /// Black-Cox first-passage default probability for a given diffusion
    /// log-drift and barrier growth rate.
    fn first_passage_pd(
        &self,
        log_drift: f64,
        barrier_growth_rate: f64,
        horizon: f64,
    ) -> Result<f64> {
        let sigma = self.asset_vol;
        let sigma_sqrt_t = self.diffusion_width(horizon)?;

        // Reduce to a flat barrier at 0: the distance process
        // X_t = ln(V_t / (B e^{g t})) is BM with drift nu = mu - g started at
        // x0 = ln(V/B). The growing barrier shifts the *drift*, not the
        // starting distance.
        let nu = log_drift - barrier_growth_rate;
        let x0 = self.log_moneyness()?;
        if x0 <= 0.0 {
            return Ok(1.0);
        }

        let d_plus = (x0 + nu * horizon) / sigma_sqrt_t;
        let d_minus = (x0 - nu * horizon) / sigma_sqrt_t;

        // Black-Cox reflection term `exp(-2*nu*x0/sigma^2) * N(-d_minus)`.
        // The exponential prefactor can offset an underflowing Gaussian
        // tail, leaving a material probability. Evaluate the normal tail
        // directly in log space; taking ln(norm_cdf(...)) has already lost
        // that probability when the CDF rounds to zero.
        let exponent = -2.0 * nu / (sigma * sigma);
        let reflection_term = (exponent * x0 + log_norm_cdf(-d_minus)?).exp();

        let pd = norm_cdf(-d_plus)? + reflection_term;
        checked_probability(pd)
    }

    /// Default probability for a given diffusion log-drift, dispatching on
    /// the barrier type. Not valid for `CreditGrades` dynamics, which are
    /// driftless and carry their own survival function.
    fn pd_from_log_drift(&self, log_drift: f64, horizon: f64) -> Result<f64> {
        if horizon <= 0.0 {
            return Ok(0.0);
        }
        match self.barrier_type {
            MertonBarrierType::Terminal => self.terminal_pd(log_drift, horizon),
            MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            } => self.first_passage_pd(log_drift, barrier_growth_rate, horizon),
        }
    }

    /// Risk-neutral distance-to-default over the given horizon.
    ///
    /// DD = (ln(V/B) + (r - q - sigma^2/2) * T) / (sigma * sqrt(T))
    ///
    /// A higher DD indicates a lower probability of default.
    /// Returns `f64::INFINITY` when `horizon <= 0` (no time = infinite DD,
    /// yielding PD = N(-∞) = 0).
    ///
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
    /// DD is a pure-diffusion statistic. Under `JumpDiffusion` the drift
    /// includes the Poisson compensator, so `N(-DD)` is the zero-jump term of
    /// the default probability rather than the default probability itself;
    /// call [`Self::default_probability`] for that. Under `CreditGrades` the
    /// survival law is driftless and does not factor through DD at all, so
    /// `N(-DD)` again differs from [`Self::default_probability`].
    ///
    /// # Arguments
    ///
    /// * `horizon` - Time horizon T in years from the valuation date; a
    ///   non-positive horizon returns `+∞`
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite horizon or an unrepresentable drift or distance.
    pub fn distance_to_default(&self, horizon: f64) -> Result<f64> {
        self.distance(self.risk_free_rate, horizon)
    }

    fn distance(&self, total_return: f64, horizon: f64) -> Result<f64> {
        if !horizon.is_finite() {
            return Err(Error::Validation("distance horizon must be finite".into()));
        }
        if horizon <= 0.0 {
            return Ok(f64::INFINITY);
        }
        let distance = (self.log_moneyness()? + self.log_drift(total_return)? * horizon)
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
    /// * `horizon` - Time horizon T in years from the valuation date; a
    ///   non-positive horizon returns `+∞`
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
    ///   The first-passage result is clamped to `[0, 1]` to absorb
    ///   floating-point overshoot when the drift is strongly negative.
    /// - **`CreditGrades`**: the driftless Finger et al. (2002) approximation
    ///   retains its origin default mass. At zero barrier uncertainty it
    ///   reduces to flat first passage, counting initial touch or breach.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Elapsed model years. CreditGrades requires a finite
    ///   non-negative horizon and evaluates its native law at zero. Other
    ///   dynamics return zero for a non-positive finite horizon.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-finite horizon, an undefined Gaussian variate,
    /// an active jump mixture exceeding one million terms, or a structural
    /// probability outside the finite numerical range. CreditGrades also
    /// rejects negative horizons and unresolved probability tails.
    pub fn default_probability(&self, horizon: f64) -> Result<f64> {
        if !horizon.is_finite() {
            return Err(Error::Validation(
                "default probability horizon must be finite".into(),
            ));
        }
        if let AssetDynamics::CreditGrades {
            barrier_uncertainty,
            ..
        } = self.dynamics
        {
            let (log_pd, _) = self.credit_grades_log_tails(horizon, barrier_uncertainty)?;
            return Ok(log_pd.exp());
        }
        self.pd_from_log_drift(self.log_drift(self.risk_free_rate)?, horizon)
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

    /// Physical-measure default probability (theoretical EDF) over the given
    /// horizon.
    ///
    /// Identical dispatch to [`Self::default_probability`], with the firm's
    /// expected physical asset return substituted for the risk-free rate.
    /// This is the "theoretical EDF" of the Moody's KMV framework: the
    /// real-world probability that the asset value ends below (or, with a
    /// first-passage barrier, ever touches) the default point. Moody's
    /// published EDF applies a further proprietary empirical mapping from
    /// distance-to-default to observed default frequency, which is not
    /// reproduced here.
    ///
    /// # Arguments
    ///
    /// * `asset_drift` - Expected **physical** total return on the firm's
    ///   assets `mu`, continuously compounded and expressed as a decimal
    ///   fraction (`0.09` is 9% per annum). Replaces the risk-free rate in
    ///   the drift; the model's `payout_rate` is still subtracted, and under
    ///   `JumpDiffusion` the Poisson compensator still applies.
    /// * `horizon` - Time horizon T in years from the valuation date; a
    ///   non-positive horizon returns 0
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite drift or horizon, an undefined
    /// Gaussian variate, or a driftless CreditGrades specification.
    /// Numerically unresolved probabilities return a computation error.
    pub fn default_probability_with_drift(&self, asset_drift: f64, horizon: f64) -> Result<f64> {
        self.check_drift_supported(asset_drift, "default_probability_with_drift")?;
        if !horizon.is_finite() {
            return Err(Error::Validation(
                "default probability horizon must be finite".into(),
            ));
        }
        self.pd_from_log_drift(self.log_drift(asset_drift)?, horizon)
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
    /// negative, or if the resulting default point is zero (a firm with no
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
        if default_point <= 0.0 {
            return Err(Error::Validation(
                "kmv_default_point: short_term_debt + 0.5 * long_term_debt must be > 0; \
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
