//! Systematic-factor generation, AR(1) evolution, and period shock aggregation.

use super::{PreparedPrepayment, PreparedRun, StochasticPricer};
use crate::structured_credit::pricing::simulation_engine::{PerNamePeriodInput, PeriodPoolShock};
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::Result;

use finstack_quant_models::credit::pool::{PrepaymentState, StochasticPrepaySpec};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;

/// Independent stream for initial prepayment regimes and monthly transitions.
const PREPAY_REGIME_SEED_SALT: u64 = 0x5052_4550_4159_5247; // "PREPAYRG"

/// Mutable prepayment state isolated to one simulation path.
pub(super) struct PrepaymentPath {
    pub(super) burnout: f64,
    model_state: PrepaymentState,
    regime_seed: u64,
    stream: u64,
    mirror_draws: bool,
}

impl PrepaymentPath {
    // Address 0 belongs exclusively to age-only initialization. Every applied
    // month owns its one-based address, including after a seasoned restart.
    pub(super) fn uniform_at(&self, month: u32) -> Result<f64> {
        let uniform =
            PhiloxRng::with_stream_u01_offset(self.regime_seed, self.stream, u64::from(month))
                .next_u01()?;
        Ok(if self.mirror_draws {
            1.0 - uniform
        } else {
            uniform
        })
    }
}

impl StochasticPricer {
    /// Monthly systematic factors of Monte Carlo path `path_index`.
    ///
    /// One base Philox RNG seeded from `config.seed`; each path draws from a
    /// counter-based substream, so a path's factors do not depend on which
    /// other paths run or in what order. With `antithetic`, path `2k + 1` is
    /// the negation of path `2k`: both members share `substream(k)`, so the
    /// pair is perfectly correlated while pairs stay independent. Every
    /// non-antithetic path draws from `substream(path_index)`.
    pub(super) fn monte_carlo_path_factors(
        &self,
        instrument: &StructuredCredit,
        path_index: usize,
        antithetic: bool,
    ) -> Result<Vec<f64>> {
        let month_count = self.month_count(instrument);
        if !self.has_stochastic_rates() || month_count == 0 {
            return Ok(vec![0.0; month_count]);
        }
        let stream = if antithetic {
            path_index / 2
        } else {
            path_index
        };
        let mut rng = PhiloxRng::with_stream_normal_offset(
            self.config.tree_config.seed,
            stream as u64,
            u64::from(self.config.tree_config.seasoning_months),
        )?;
        let mut factors = vec![0.0; month_count];
        if self.factor_mean_reversion() == 0.0 {
            // A persistent factor has a single innovation at the start of the path.
            factors.fill(rng.next_std_normal()?);
        } else {
            rng.fill_std_normals(&mut factors)?;
        }
        if antithetic && path_index % 2 == 1 {
            factors.iter_mut().for_each(|z| *z = -*z);
        }
        Ok(factors)
    }

    /// Configured systematic-factor mean-reversion speed κ (per year).
    ///
    /// Semantics match the OU / random-walk convention used elsewhere in this
    /// module and in `factor_model.rs`:
    ///
    /// * `κ = 0` → φ = 1 → one systematic draw held across the horizon
    ///   (canonical single-factor copula; Li 2000; Vasicek 2002)
    /// * `κ → ∞` → φ → 0 → independent monthly factors
    ///
    /// Pair with [`Self::period_factor_scale_weighted`]: a persistent factor aggregated
    /// without renormalization would leave the period factor with variance
    /// other than 1 and de-calibrate the copula barrier `Φ⁻¹(PD)`.
    pub(super) fn factor_mean_reversion(&self) -> f64 {
        self.config.tree_config.factor_mean_reversion
    }

    /// Normalizing divisor that keeps the weighted aggregated period factor
    /// `Z_period = (Σ wₘ Zₘ) / s` standard normal `N(0, 1)` under AR(1)
    /// autocorrelation `φ = exp(−κ/12)` (Record 15 item 3).
    ///
    /// ```text
    /// Var(Σ wₘ Zₘ) = Σ_i Σ_j w_i w_j φ^{|i−j|}
    /// ```
    pub(super) fn period_factor_scale_weighted(weights: &[f64], phi: f64) -> f64 {
        if weights.is_empty() {
            return 1.0;
        }
        let mut variance = 0.0;
        for (i, &wi) in weights.iter().enumerate() {
            variance += wi * wi;
            let mut phi_lag = 1.0;
            for &wj in &weights[(i + 1)..] {
                phi_lag *= phi;
                variance += 2.0 * wi * wj * phi_lag;
            }
        }
        variance.max(f64::MIN_POSITIVE).sqrt()
    }

    /// Uniform-weight convenience over [`Self::period_factor_scale_weighted`].
    #[cfg(test)]
    pub(super) fn period_factor_scale(months: usize, phi: f64) -> f64 {
        if months <= 1 {
            return 1.0;
        }
        let weights = vec![1.0; months];
        Self::period_factor_scale_weighted(&weights, phi)
    }

    /// Evolve monthly factor innovations into a stationary AR(1)/OU path.
    ///
    /// Uses `sqrt(−expm1(−κ/6))` (Record 15 item 3) for the innovation scale
    /// so small `κ` avoids catastrophic cancellation in `1 − φ²`.
    pub(super) fn evolved_factors(innovations: &[f64], kappa: f64) -> Vec<f64> {
        let phi = (-kappa / 12.0).exp();
        let innovation_scale = (-(-kappa / 6.0).exp_m1()).max(0.0).sqrt();
        let mut evolved = Vec::with_capacity(innovations.len());
        let mut state = 0.0;
        for (month, eps) in innovations.iter().enumerate() {
            state = if month == 0 {
                *eps
            } else {
                phi * state + innovation_scale * eps
            };
            evolved.push(state);
        }
        evolved
    }

    pub(super) fn path_shocks_from_factors(
        &self,
        instrument: &StructuredCredit,
        factors: &[f64],
        path: (usize, bool),
        prepared: &PreparedRun,
        selected: Option<&mut super::capture::SelectedScenario<'_>>,
    ) -> Result<Vec<PeriodPoolShock>> {
        let expected = self.month_count(instrument);
        if factors.len() != expected || factors.iter().any(|z| !z.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic path requires {expected} finite monthly factors"
            )));
        }
        // AR(1)/OU persistence: monthly draws are innovations. Applied
        // unconditionally — persistence is a property of the factor, not of
        // which channels are simulated.
        let evolved_storage = Self::evolved_factors(factors, prepared.factor_kappa);
        // Prepayment and default share the one systematic factor.
        let factors: &[f64] = &evolved_storage;
        let months_per_period = instrument.frequency.months().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Structured credit stochastic pricing requires month-based payment frequencies"
                    .to_string(),
            )
        })? as usize;
        let months_per_period = months_per_period.max(1);
        let payment_periods = self.payment_period_count(instrument);
        // Burnout and the latent regime persist across payment periods.
        let mut prepayment = self.prepayment_path(prepared, path)?;
        let mut shocks = Vec::with_capacity(payment_periods);

        for (period, month_slice) in factors.chunks_exact(months_per_period).enumerate() {
            let start = period * months_per_period;
            shocks.push(self.aggregate_monthly_shocks(
                prepared,
                u32::try_from(start).map_err(|_| {
                    finstack_quant_core::Error::Validation("pool model month overflow".into())
                })?,
                month_slice,
                &mut prepayment,
            )?);
        }

        if let Some(scenario) = selected {
            scenario.record_factors(evolved_storage, &shocks);
        }
        Ok(shocks)
    }

    pub(super) fn prepayment_path(
        &self,
        prepared: &PreparedRun,
        path: (usize, bool),
    ) -> Result<PrepaymentPath> {
        let (path_index, antithetic) = path;
        let stream_index = if antithetic {
            path_index / 2
        } else {
            path_index
        };
        let mut prepayment = PrepaymentPath {
            burnout: match &self.config.tree_config.prepay_spec {
                StochasticPrepaySpec::RefinancingBurnout {
                    initial_burnout, ..
                } => *initial_burnout,
                _ => 1.0,
            },
            model_state: PrepaymentState::default(),
            regime_seed: self.config.tree_config.seed ^ PREPAY_REGIME_SEED_SALT,
            stream: stream_index as u64,
            mirror_draws: antithetic && path_index % 2 == 1,
        };
        if let PreparedPrepayment::Model(model) = &prepared.prepay_model {
            let age = self.config.tree_config.seasoning_months;
            let draw = model
                .needs_initial_draw(age)
                .then(|| prepayment.uniform_at(0))
                .transpose()?;
            prepayment.model_state = model.initial_state(age, draw)?;
        }
        Ok(prepayment)
    }

    /// Period systematic factor using fractional model-month exposure weights
    /// `weights` (`Z_period = (Σ wₘ Zₘ) / s`, Record 15 item 3).
    pub(super) fn period_systematic_z_weighted(
        &self,
        prepared: &PreparedRun,
        factors: &[f64],
        weights: &[f64],
    ) -> f64 {
        if self.has_stochastic_rates() && !factors.is_empty() && factors.len() == weights.len() {
            let sum: f64 = factors.iter().zip(weights.iter()).map(|(z, w)| z * w).sum();
            sum / Self::period_factor_scale_weighted(weights, prepared.factor_phi)
        } else {
            0.0
        }
    }

    /// Uniform-weight period systematic factor convenience.
    pub(super) fn period_systematic_z(&self, prepared: &PreparedRun, factors: &[f64]) -> f64 {
        let weights = vec![1.0; factors.len()];
        self.period_systematic_z_weighted(prepared, factors, &weights)
    }

    pub(super) fn aggregate_monthly_shocks(
        &self,
        prepared: &PreparedRun,
        start_month: u32,
        factors: &[f64],
        prepayment: &mut PrepaymentPath,
    ) -> Result<PeriodPoolShock> {
        if factors.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "a payment period requires at least one monthly factor".into(),
            ));
        }

        let mut log_prepay_survival = 0.0;
        let mut log_default_survival = 0.0;
        let mut recovery_factor_sum = 0.0;
        for (offset, factor) in factors.iter().enumerate() {
            let (smm, mdr, factor) = self.monthly_rates(
                prepared,
                u32::try_from(offset)
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .and_then(|n| start_month.checked_add(n))
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation("pool model month overflow".into())
                    })?,
                *factor,
                prepayment,
            )?;
            log_prepay_survival += (-smm).ln_1p();
            log_default_survival += (-mdr).ln_1p();
            recovery_factor_sum += factor;
        }

        let months = factors.len() as f64;
        let recovery_factor = recovery_factor_sum / months;
        let mut shock = PeriodPoolShock::pool_wide(
            -(log_prepay_survival / months).exp_m1(),
            -(log_default_survival / months).exp_m1(),
            prepared
                .recovery_model
                .conditional_recovery(recovery_factor)?,
        );
        shock.recovery_factor = recovery_factor;
        shock.systematic_z = self.period_systematic_z(prepared, factors);
        if !shock.systematic_z.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "nonfinite systematic period factor".into(),
            ));
        }
        // Keep the exact compounded marginal from this pass. No scalar
        // conditional is evaluated before the period's mixing draw.
        shock.per_name = prepared.copula_rho.map(|_| PerNamePeriodInput {
            systematic_z: shock.systematic_z,
            marginal_pd: -log_default_survival.exp_m1(),
        });
        Ok(shock)
    }

    #[cfg(test)]
    pub(super) fn monthly_shock(
        &self,
        prepared: &PreparedRun,
        month_offset: u32,
        z: f64,
        prepayment: &mut PrepaymentPath,
    ) -> Result<PeriodPoolShock> {
        self.aggregate_monthly_shocks(prepared, month_offset - 1, &[z], prepayment)
    }

    fn monthly_rates(
        &self,
        prepared: &PreparedRun,
        month_offset: u32,
        z: f64,
        prepayment: &mut PrepaymentPath,
    ) -> Result<(f64, f64, f64)> {
        let factor = if self.has_stochastic_rates() { z } else { 0.0 };
        let seasoning = self
            .config
            .tree_config
            .seasoning_months
            .checked_add(month_offset)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("pool seasoning overflow".into())
            })?;
        let factor_path = [factor];

        let mdr = self.conditional_mdr(prepared, seasoning, &factor_path)?;
        let smm = self.conditional_smm(prepared, seasoning, &factor_path, prepayment)?;
        Ok((smm, mdr, factor))
    }

    /// Conditional SMM for one month, advancing the path's burnout state.
    ///
    /// Hard-coding `burnout = 1.0` here (or never calling
    /// `update_burnout`) leaves the RefinancingBurnout burnout channel inert:
    /// seasoned pools that have already refinanced heavily get modelled with
    /// full prepayment propensity while `has_burnout()` still returns true.
    ///
    /// Burnout is path-state: it accumulates as realized prepayment runs above
    /// or below expectation, so it must be threaded through the month loop
    /// rather than recomputed. `expected_smm` is the unconditional speed at
    /// this seasoning, and the realized/expected ratio is what drives the
    /// update (fast prepayers leave the pool; slow ones rejuvenate it).
    pub(super) fn conditional_smm(
        &self,
        prepared: &PreparedRun,
        seasoning: u32,
        factors: &[f64],
        prepayment: &mut PrepaymentPath,
    ) -> Result<f64> {
        match &prepared.prepay_model {
            PreparedPrepayment::Model(model) => {
                let refi = self.config.tree_config.market_refi_rate.unwrap_or(f64::NAN);
                let mut state = prepayment.model_state.clone();
                let draw = model
                    .needs_transition_draw(&state)
                    .then(|| prepayment.uniform_at(seasoning))
                    .transpose()?;
                let realized = model.sample_smm(
                    seasoning,
                    factors,
                    refi,
                    prepayment.burnout,
                    &mut state,
                    draw,
                )?;
                if model.has_burnout() {
                    let controls = match &self.config.tree_config.prepay_spec {
                        StochasticPrepaySpec::RefinancingBurnout {
                            baseline_controls, ..
                        } => *baseline_controls,
                        _ => None,
                    };
                    let expected = model.expected_smm(seasoning, controls)?.rate;
                    prepayment.burnout =
                        model.update_burnout(prepayment.burnout, realized, expected)?;
                }
                prepayment.model_state = state;
                Ok(realized)
            }
            PreparedPrepayment::Deterministic(spec) => spec.smm(seasoning),
        }
    }

    fn conditional_mdr(
        &self,
        prepared: &PreparedRun,
        seasoning: u32,
        factors: &[f64],
    ) -> Result<f64> {
        let rate = if prepared.copula_rho.is_some()
            || !self.config.tree_config.default_spec.is_stochastic()
        {
            prepared.default_model.expected_mdr(seasoning, None)?.rate
        } else {
            prepared.default_model.conditional_mdr(seasoning, factors)?
        };
        if !(0.0..=1.0).contains(&rate) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "monthly default probability must be finite and in [0, 1], got {rate}"
            )));
        }
        Ok(rate)
    }
}
