//! Per-name copula default simulation for finite structured-credit pools.
//!
//! The scalar-`Z` engine (`CopulaBasedDefault::conditional_mdr`)
//! returns the *conditional* default probability `P(default | Z)` and applies
//! that single marginal default rate (MDR) uniformly to every asset. That is
//! the large-homogeneous-pool (LHP) limit: the realized default-count
//! distribution is a deterministic function of `Z` with **zero idiosyncratic
//! dispersion**. For a concentrated CLO (50-150 names) name-level lumpiness is
//! the dominant risk and the LHP limit materially mis-prices the
//! mezzanine/equity tranches (Glasserman §9; O'Kane Ch. 18-19).
//!
//! This module realizes per-name defaults: each name `i` draws its own
//! idiosyncratic shock `εᵢ`, forms the copula latent variable
//! `Aᵢ = √ρ·Z + √(1−ρ)·εᵢ` (Gaussian) — or the Student-t analogue with a
//! shared mixing variable `W` — and defaults in the period when `Aᵢ` crosses
//! the per-name threshold `c = Φ⁻¹(PDₜ)` (`t_ν⁻¹(PDₜ)` for Student-t).
//!
//! The latent-variable and mixing-variable maths are **not** reimplemented
//! here — they are delegated to the existing copula kernels via
//! [`Copula::latent_variable`] and [`Copula::sample_mixing`].
//!
//! # LHP fast-path
//!
//! As `N → ∞` the realized default fraction converges (law of large numbers)
//! to `E[1{Aᵢ ≤ c} | Z] = `[`Copula::conditional_default_prob`]. The LHP
//! fast-path applies exactly that conditional probability to the whole pool,
//! so it is the genuine `N → ∞` limit of this per-name model — selectable via
//! [`PoolGranularity`] for pools granular enough that the limit is an
//! acceptable, faster approximation.

use crate::correlation::{Copula, CopulaSpec};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::Result;

/// AssetPool-granularity policy for the structured-credit default engine.
///
/// Selects whether each scenario realizes defaults name-by-name (finite-pool
/// copula simulation) or applies the closed-form LHP conditional default
/// probability uniformly to the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PoolGranularity {
    /// Simulate each name's default independently conditional on the
    /// systematic factor (finite-pool copula). Captures name-level lumpiness;
    /// the correct default for concentrated pools. This is the default.
    #[default]
    PerName,

    /// Apply the closed-form LHP conditional default probability uniformly to
    /// every name. This is the `N → ∞` limit of [`Self::PerName`] — an
    /// acceptable, faster approximation only for genuinely granular pools.
    LargeHomogeneous,
}

/// Finite-pool per-name copula default simulator.
///
/// Holds the copula kernel and asset correlation. One instance is shared
/// (via clone of the cheap `Arc`-backed copula) across all scenario paths;
/// each path drives it with its own [`PhiloxRng`] substream.
pub struct PerNameCopulaDefault {
    /// Copula kernel — provides `latent_variable` / `sample_mixing` /
    /// `conditional_default_prob`. Never reimplemented here.
    copula: Box<dyn Copula>,
    /// Asset correlation `ρ`.
    correlation: f64,
    /// Validated copula specification used for threshold inversion.
    copula_spec: CopulaSpec,
}

impl PerNameCopulaDefault {
    /// Build a per-name simulator from a copula specification.
    ///
    /// # Errors
    ///
    /// Propagates copula construction failures (e.g. invalid Student-t
    /// degrees of freedom) instead of silently substituting a Gaussian
    /// copula, which would drop the requested tail dependence.
    ///
    /// Rejects [`CopulaSpec::MultiFactor`]: the per-name engine supplies a
    /// single systematic factor `Z` per period and has no channel for sector
    /// factor realizations, so a multi-factor copula cannot be simulated
    /// name-by-name here — the trait-level latent construction would silently
    /// collapse it to a one-factor Gaussian.
    ///
    /// # Arguments
    ///
    /// * `copula_spec` - Copula family and parameters used for latent-variable draws.
    /// * `correlation` - Asset correlation as a finite decimal in `[0.0, 0.99]`.
    pub fn new(copula_spec: &CopulaSpec, correlation: f64) -> Result<Self> {
        if matches!(copula_spec, CopulaSpec::MultiFactor) {
            return Err(finstack_quant_core::Error::Validation(
                "per-name default simulation does not support multi-factor copulas: the \
                 engine provides a single systematic factor per period and cannot resolve \
                 sector factor realizations; use a Gaussian, Student-t, or RFL copula, or \
                 price through the semi-analytic tranche engine"
                    .into(),
            ));
        }
        // Latent factor uses `sqrt(rho)*Z + sqrt(1-rho)*eps`; reject values
        // outside [0, 0.99] (constructors clamp, but public fields / JSON do not).
        if !correlation.is_finite() || !(0.0..=0.99).contains(&correlation) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset correlation {correlation} is outside the supported \
                 range [0.0, 0.99]. The single-factor latent variable is \
                 sqrt(rho)*Z + sqrt(1-rho)*eps, which requires rho in [0, 1); \
                 0.99 is the practical ceiling for a numerically stable \
                 idiosyncratic term."
            )));
        }
        Ok(Self {
            copula: copula_spec.build().map_err(|e| {
                finstack_quant_core::Error::Validation(format!(
                    "per-name copula construction failed for {copula_spec:?}: {e}"
                ))
            })?,
            correlation,
            copula_spec: copula_spec.clone(),
        })
    }

    fn threshold(&self, pd: f64) -> Result<f64> {
        self.copula_spec
            .default_threshold(pd.clamp(1e-10, 1.0 - 1e-10))
    }

    /// Reuse the barrier for consecutive equal marginals (homogeneous pools)
    /// without reordering names or changing which error is reported first.
    fn thresholds<'a>(&'a self, marginal_pd: &'a [f64]) -> impl Iterator<Item = Result<f64>> + 'a {
        let mut previous = None;
        marginal_pd.iter().map(move |pd| {
            if let Some((bits, threshold)) = previous
                && pd.to_bits() == bits
            {
                return Ok(threshold);
            }
            let threshold = self.threshold(*pd)?;
            previous = Some((pd.to_bits(), threshold));
            Ok(threshold)
        })
    }

    /// Realize per-name default indicators for one payment period.
    ///
    /// The shared Student-t mixing variable `W` is drawn once here (one
    /// uniform), then reused for every name so tail dependence is preserved.
    ///
    /// When `antithetic` is `true`, every idiosyncratic `εᵢ` draw is negated.
    /// Paired with a negated systematic factor `Z`, the copula latent variable
    /// `Aᵢ = √ρ·Z + √(1−ρ)·εᵢ` becomes `−Aᵢ`, giving the genuine antithetic
    /// variate. The two paired paths MUST share the same RNG substream so the
    /// underlying uniforms (and hence the εᵢ before negation, and the shared
    /// mixing `W`) match. The Student-t mixing `W` is *not* negated — only the
    /// Gaussian components are, per standard antithetic treatment.
    ///
    /// # Arguments
    ///
    /// * `systematic` — the period systematic factor `Z` (shared by all names).
    /// * `marginal_pd` — the per-name *unconditional* period marginal default
    ///   probability `PDₜ`. For a homogeneous pool every name shares it; the
    ///   slice carries one entry per still-alive name to support heterogeneous
    ///   pools.
    /// * `rng` — the path's RNG substream. Per-name idiosyncratic draws are
    ///   pulled in slice order, so the realization is deterministic and
    ///   order-stable for a fixed seed.
    /// * `out` — filled with one `bool` per name: `true` ⇒ name defaults this
    ///   period.
    /// * `antithetic` — `false` for a base path; `true` to negate every
    ///   idiosyncratic draw for the antithetic partner of a base path that
    ///   used the same substream.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the shared mixing transform fails or a
    /// latent default variable is non-finite. Output may be partially filled
    /// on error and must be discarded.
    pub fn simulate_period(
        &self,
        systematic: f64,
        marginal_pd: &[f64],
        rng: &mut PhiloxRng,
        out: &mut Vec<bool>,
        antithetic: bool,
    ) -> Result<()> {
        out.clear();
        out.reserve(marginal_pd.len());

        // One shared mixing draw per period (1.0 for Gaussian — no mixing).
        // Drawn before any per-name εᵢ so the draw order is fixed regardless
        // of pool size. Not negated under antithetic mode (asymmetric mixing).
        let mixing = self.copula.sample_mixing(rng.next_u01())?;

        for threshold in self.thresholds(marginal_pd) {
            let threshold = threshold?;
            let raw = rng.next_std_normal()?;
            // Antithetic partner negates the idiosyncratic Gaussian draw so
            // its latent variable is the antithetic variate of its pair.
            let idiosyncratic = if antithetic { -raw } else { raw };
            let latent =
                self.copula
                    .latent_variable(systematic, idiosyncratic, mixing, self.correlation);
            if !latent.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "per-name copula produced a non-finite latent default variable".into(),
                ));
            }
            out.push(latent <= threshold);
        }
        Ok(())
    }

    /// Per-name LHP conditional default probabilities for one period.
    ///
    /// The heterogeneous-pool form of [`Self::conditional_default_prob`]:
    /// one shared mixing draw `W` is taken for the period (one uniform, as in
    /// [`Self::simulate_period`]), then each name's
    /// `E[1{Aᵢ ≤ cᵢ} | Z, W]` is evaluated at its own barrier
    /// `cᵢ = Φ⁻¹(PDᵢ)` (or `t_ν⁻¹(PDᵢ)`). Names keep their own marginal
    /// while sharing the systematic state, so an instrument pool whose names
    /// carry different hazard curves can take the LHP limit name by name.
    ///
    /// # Arguments
    ///
    /// * `systematic` - Period systematic factor `Z` shared by every name.
    /// * `marginal_pd` - Unconditional period default probability per name,
    ///   as decimals; one entry per still-performing name in pool order.
    /// * `rng` - Path-local Philox stream; consumes exactly one uniform.
    /// * `out` - Cleared and filled with one conditional probability per
    ///   name, aligned with `marginal_pd`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if mixing inversion fails or a conditional
    /// probability is non-finite or outside `[0, 1]`. Discard output on error.
    pub fn conditional_default_probs(
        &self,
        systematic: f64,
        marginal_pd: &[f64],
        rng: &mut PhiloxRng,
        out: &mut Vec<f64>,
    ) -> Result<()> {
        out.clear();
        out.reserve(marginal_pd.len());
        let mixing = self.copula.sample_mixing(rng.next_u01())?;
        for threshold in self.thresholds(marginal_pd) {
            let threshold = threshold?;
            let conditional = self
                .copula
                .conditional_default_prob_given_systematic_and_mixing(
                    threshold,
                    systematic,
                    mixing,
                    self.correlation,
                );
            validate_conditional_probability(conditional)?;
            out.push(conditional);
        }
        Ok(())
    }

    /// LHP conditional default probability for one period.
    ///
    /// This is `E[1{Aᵢ ≤ c} | Z, W]` — the `N → ∞` limit of
    /// [`Self::simulate_period`] — used by the
    /// [`PoolGranularity::LargeHomogeneous`] fast-path.
    ///
    /// It draws the **same** shared mixing variable `W` that
    /// [`Self::simulate_period`] draws (one uniform via
    /// [`Copula::sample_mixing`], `1.0` for Gaussian) and conditions on the
    /// same `(Z, W)` sigma-algebra, so a per-name pool and this fast-path
    /// converge as `N → ∞`. The conditional fraction is delegated to
    /// [`Copula::conditional_default_prob_given_systematic_and_mixing`]:
    ///
    /// - Gaussian / RFL / multi-factor: `Φ((Φ⁻¹(PD) − √ρ·Z)/√(1−ρ))`.
    /// - Student-t: `Φ((c·√W − √ρ·Z)/√(1−ρ))` with `c = t_ν⁻¹(PD)`.
    ///
    /// The `W` draw mirrors [`Self::simulate_period`] exactly (one
    /// [`RandomStream::next_u01`] per period, before any other consumption),
    /// so the LHP and per-name RNG streams stay consistent for a fixed seed.
    ///
    /// # Arguments
    ///
    /// * `systematic` - Period systematic factor shared by the homogeneous pool.
    /// * `marginal_pd` - Unconditional period default probability as a decimal.
    /// * `rng` - Path-local Philox stream used for the shared copula mixing draw.
    ///
    /// # Errors
    ///
    /// Returns a validation error if mixing inversion fails or the conditional
    /// probability is non-finite or outside `[0, 1]`.
    pub fn conditional_default_prob(
        &self,
        systematic: f64,
        marginal_pd: f64,
        rng: &mut PhiloxRng,
    ) -> Result<f64> {
        let threshold = self.threshold(marginal_pd)?;
        // One shared mixing draw per period — identical to `simulate_period`
        // (1.0 for Gaussian). Conditioning the LHP limit on this same `W`
        // makes it the genuine `N → ∞` limit of the per-name model.
        let mixing = self.copula.sample_mixing(rng.next_u01())?;
        let conditional = self
            .copula
            .conditional_default_prob_given_systematic_and_mixing(
                threshold,
                systematic,
                mixing,
                self.correlation,
            );
        validate_conditional_probability(conditional)?;
        Ok(conditional)
    }
}

fn validate_conditional_probability(probability: f64) -> Result<()> {
    if !probability.is_finite() || !(0.0..=1.0).contains(&probability) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "per-name copula produced an invalid conditional default probability {probability}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn repeated_marginals_preserve_indicators_probabilities_and_rng_position() {
        let marginals = [0.0, 0.0, 0.04, 0.04, 0.15, 0.15, 0.04, 1.0, 1.0];
        for spec in [
            CopulaSpec::Gaussian,
            CopulaSpec::StudentT {
                degrees_of_freedom: 6.0,
            },
        ] {
            let sim = PerNameCopulaDefault::new(&spec, 0.3).expect("copula");
            for antithetic in [false, true] {
                let mut rng = PhiloxRng::new(781);
                let mut reference_rng = rng.clone();
                let mut actual = Vec::new();
                sim.simulate_period(-0.8, &marginals, &mut rng, &mut actual, antithetic)
                    .expect("period");
                let mixing = sim
                    .copula
                    .sample_mixing(reference_rng.next_u01())
                    .expect("mixing");
                let expected: Vec<_> = marginals
                    .iter()
                    .map(|&pd| {
                        let threshold = sim.threshold(pd).expect("threshold");
                        let raw = reference_rng.next_std_normal().expect("draw");
                        let eps = if antithetic { -raw } else { raw };
                        sim.copula
                            .latent_variable(-0.8, eps, mixing, sim.correlation)
                            <= threshold
                    })
                    .collect();
                assert_eq!(actual, expected);
                assert_eq!(rng.next_u01().to_bits(), reference_rng.next_u01().to_bits());
            }
            let mut rng = PhiloxRng::new(782);
            let mut reference_rng = rng.clone();
            let mut actual = Vec::new();
            sim.conditional_default_probs(-0.8, &marginals, &mut rng, &mut actual)
                .expect("conditional probabilities");
            let mixing = sim
                .copula
                .sample_mixing(reference_rng.next_u01())
                .expect("mixing");
            for (&pd, actual) in marginals.iter().zip(actual) {
                let expected = sim
                    .copula
                    .conditional_default_prob_given_systematic_and_mixing(
                        sim.threshold(pd).expect("threshold"),
                        -0.8,
                        mixing,
                        sim.correlation,
                    );
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
            assert_eq!(rng.next_u01().to_bits(), reference_rng.next_u01().to_bits());
        }
    }

    /// Out-of-range asset correlation is rejected (not silently clamped).
    #[test]
    fn out_of_range_correlation_is_rejected_not_clamped() {
        for bad in [1.5_f64, -0.3, f64::NAN, f64::INFINITY] {
            let Err(err) = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, bad) else {
                panic!("an out-of-range asset correlation {bad} must be rejected");
            };
            let msg = err.to_string();
            assert!(
                msg.contains("correlation") && msg.contains("0.99"),
                "the error must name the offending value and the supported \
                 range; got: {msg}"
            );
        }
    }

    /// In-range correlations (including endpoints) pass through unchanged.
    #[test]
    fn in_range_correlation_is_accepted_unchanged() {
        for good in [0.0_f64, 0.20, 0.99] {
            let Ok(model) = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, good) else {
                panic!("an in-range asset correlation {good} must be accepted");
            };
            assert!(
                (model.correlation - good).abs() < 1e-12,
                "an in-range correlation must pass through unchanged: expected \
                 {good}, got {}",
                model.correlation
            );
        }
    }

    use super::*;

    struct FailingMixingCopula;

    impl Copula for FailingMixingCopula {
        fn conditional_default_prob(&self, _threshold: f64, _factors: &[f64], _rho: f64) -> f64 {
            0.0
        }

        fn conditional_default_prob_given_systematic_and_mixing(
            &self,
            _threshold: f64,
            _systematic: f64,
            _mixing: f64,
            _rho: f64,
        ) -> f64 {
            0.0
        }

        fn integrate_fn(
            &self,
            _f: &dyn Fn(&[f64]) -> finstack_quant_core::Result<f64>,
        ) -> finstack_quant_core::Result<f64> {
            Ok(0.0)
        }

        fn sample_mixing(&self, _u01: f64) -> Result<f64> {
            Err(finstack_quant_core::Error::Validation(
                "mixing inversion failed".into(),
            ))
        }

        fn num_factors(&self) -> usize {
            1
        }

        fn model_name(&self) -> &'static str {
            "Failing mixing test copula"
        }

        fn tail_dependence(&self, _rho: f64) -> f64 {
            0.0
        }
    }

    #[test]
    fn mixing_failures_abort_every_per_name_and_lhp_entry_point() {
        let sim = PerNameCopulaDefault {
            copula: Box::new(FailingMixingCopula),
            correlation: 0.3,
            copula_spec: CopulaSpec::Gaussian,
        };
        let mut rng = PhiloxRng::new(42);
        let mut indicators = Vec::new();
        let mut probabilities = Vec::new();
        for result in [
            sim.simulate_period(0.0, &[0.05], &mut rng, &mut indicators, false),
            sim.simulate_period(0.0, &[0.05], &mut rng, &mut indicators, true),
            sim.conditional_default_probs(0.0, &[0.05], &mut rng, &mut probabilities),
            sim.conditional_default_prob(0.0, 0.05, &mut rng)
                .map(|_| ()),
        ] {
            let error = result.expect_err("mixing failure must propagate");
            assert!(error.to_string().contains("mixing inversion failed"));
        }
    }

    #[test]
    fn non_finite_latent_and_conditional_results_are_errors() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.3).expect("valid copula");
        let mut rng = PhiloxRng::new(42);
        assert!(
            sim.simulate_period(f64::NAN, &[0.05], &mut rng, &mut Vec::new(), false)
                .is_err()
        );
        assert!(
            sim.conditional_default_probs(f64::NAN, &[0.05], &mut rng, &mut Vec::new())
                .is_err()
        );
        assert!(
            sim.conditional_default_prob(f64::NAN, 0.05, &mut rng)
                .is_err()
        );
    }

    /// Per-name conditional default probabilities share one mixing draw per
    /// period and reduce to the Gaussian closed form name by name, so a
    /// heterogeneous pool can take the LHP limit without collapsing to a
    /// single marginal.
    #[test]
    fn conditional_default_probs_match_the_closed_form_per_name() {
        let rho = 0.30_f64;
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, rho).expect("copula builds");
        let marginals = [0.01_f64, 0.05, 0.20];
        let z = -1.2_f64;
        let mut rng = PhiloxRng::new(9);
        let mut out = Vec::new();
        sim.conditional_default_probs(z, &marginals, &mut rng, &mut out)
            .expect("valid copula simulation");
        assert_eq!(out.len(), marginals.len());
        for (pd, cond) in marginals.iter().zip(&out) {
            let threshold =
                finstack_quant_core::math::special_functions::standard_normal_inv_cdf(*pd)
                    .expect("valid probability");
            let expected = finstack_quant_core::math::special_functions::norm_cdf(
                (threshold - rho.sqrt() * z) / (1.0 - rho).sqrt(),
            )
            .expect("valid Gaussian variate");
            assert!(
                (cond - expected).abs() < 1e-12,
                "pd {pd}: conditional {cond} vs closed form {expected}"
            );
        }
        // Exactly one uniform is consumed per period, as in `simulate_period`.
        let mut fresh = PhiloxRng::new(9);
        let _ = fresh.next_u01();
        assert_eq!(rng.next_u01().to_bits(), fresh.next_u01().to_bits());
    }

    /// The per-name realization, averaged over the systematic factor and a
    /// large pool, must recover the unconditional marginal PD. Without this
    /// the realized default count would be biased.
    #[test]
    fn per_name_marginal_recovers_pd() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let pd = 0.04;
        let names = vec![pd; 200];
        let mut rng = PhiloxRng::new(123);
        let mut out = Vec::new();

        let periods = 4_000usize;
        let mut total_defaults = 0usize;
        for _ in 0..periods {
            let z = rng.next_std_normal().expect("normal draw");
            sim.simulate_period(z, &names, &mut rng, &mut out, false)
                .expect("valid copula simulation");
            total_defaults += out.iter().filter(|d| **d).count();
        }
        let realized = total_defaults as f64 / (periods * names.len()) as f64;
        assert!(
            (realized - pd).abs() < 0.003,
            "per-name marginal {realized} should recover PD {pd}"
        );
    }

    /// Conditional on `Z`, the realized default fraction of a large pool must
    /// converge to the LHP conditional default probability. This is the
    /// finite-pool → LHP correctness anchor.
    #[test]
    fn large_pool_converges_to_lhp_conditional() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.25).expect("copula builds");
        let pd = 0.05;
        let n = 20_000usize;
        let names = vec![pd; n];
        let mut rng = PhiloxRng::new(99);
        let mut out = Vec::new();

        for &z in &[-1.5_f64, 0.0, 1.5] {
            sim.simulate_period(z, &names, &mut rng, &mut out, false)
                .expect("valid copula simulation");
            let realized = out.iter().filter(|d| **d).count() as f64 / n as f64;
            let lhp = sim
                .conditional_default_prob(z, pd, &mut rng)
                .expect("valid copula simulation");
            assert!(
                (realized - lhp).abs() < 0.01,
                "z={z}: realized fraction {realized} should converge to LHP {lhp}"
            );
        }
    }

    /// A negative systematic factor (market stress) must produce more
    /// defaults than a positive one — the copula's systematic channel.
    #[test]
    fn stress_factor_increases_defaults() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let pd = 0.05;
        let names = vec![pd; 5_000];
        let mut rng = PhiloxRng::new(7);
        let mut out = Vec::new();

        sim.simulate_period(-2.0, &names, &mut rng, &mut out, false)
            .expect("valid copula simulation");
        let stressed = out.iter().filter(|d| **d).count();
        sim.simulate_period(2.0, &names, &mut rng, &mut out, false)
            .expect("valid copula simulation");
        let benign = out.iter().filter(|d| **d).count();

        assert!(
            stressed > benign,
            "stress (Z=-2) defaults {stressed} should exceed benign (Z=+2) {benign}"
        );
    }

    /// A finite concentrated pool must show genuine idiosyncratic dispersion:
    /// repeated draws at a *fixed* `Z` produce a spread of default counts,
    /// unlike the LHP limit which is a deterministic function of `Z`.
    #[test]
    fn finite_pool_has_idiosyncratic_dispersion() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.20).expect("copula builds");
        let pd = 0.06;
        let n = 80usize;
        let names = vec![pd; n];
        let mut rng = PhiloxRng::new(2024);
        let mut out = Vec::new();

        let z = 0.0; // fixed systematic factor
        let trials = 600usize;
        let mut counts = Vec::with_capacity(trials);
        for _ in 0..trials {
            sim.simulate_period(z, &names, &mut rng, &mut out, false)
                .expect("valid copula simulation");
            counts.push(out.iter().filter(|d| **d).count());
        }
        let min = counts.iter().copied().min().unwrap_or(0);
        let max = counts.iter().copied().max().unwrap_or(0);
        // The LHP limit would give an identical count every trial. Per-name
        // simulation must spread it.
        assert!(
            max > min,
            "finite pool must show dispersion in default counts (min={min}, max={max})"
        );
    }

    /// Student-t per-name simulation recovers the marginal PD and is
    /// order-stable.
    #[test]
    fn student_t_per_name_marginal_recovers_pd() {
        let sim = PerNameCopulaDefault::new(
            &CopulaSpec::StudentT {
                degrees_of_freedom: 6.0,
            },
            0.30,
        )
        .expect("copula builds");
        let pd = 0.05;
        let names = vec![pd; 128];
        let mut rng = PhiloxRng::new(555);
        let mut out = Vec::new();

        let periods = 5_000usize;
        let mut total = 0usize;
        for _ in 0..periods {
            let z = rng.next_std_normal().expect("normal draw");
            sim.simulate_period(z, &names, &mut rng, &mut out, false)
                .expect("valid copula simulation");
            total += out.iter().filter(|d| **d).count();
        }
        let realized = total as f64 / (periods * names.len()) as f64;
        assert!(
            (realized - pd).abs() < 0.004,
            "Student-t per-name marginal {realized} should recover PD {pd}"
        );
    }

    /// Student-t LHP fast-path recovers unconditional marginal PD over `(Z, W)`.
    #[test]
    fn student_t_lhp_marginal_recovers_pd() {
        let sim = PerNameCopulaDefault::new(
            &CopulaSpec::StudentT {
                degrees_of_freedom: 6.0,
            },
            0.30,
        )
        .expect("copula builds");
        let pd = 0.05;
        let mut rng = PhiloxRng::new(909);

        let periods = 400_000usize;
        let mut sum = 0.0;
        for _ in 0..periods {
            let z = rng.next_std_normal().expect("normal draw");
            sum += sim
                .conditional_default_prob(z, pd, &mut rng)
                .expect("valid copula simulation");
        }
        let realized = sum / periods as f64;
        // E[Φ((c·√W − √ρ·Z)/√(1−ρ))] = PD. 3σ MC error at p≈0.05, n=4e5 ≈ 0.001.
        assert!(
            (realized - pd).abs() < 0.0015,
            "Student-t LHP marginal {realized} should recover PD {pd}"
        );
    }

    /// Large-pool Student-t per-name rate converges to the LHP fast-path.
    ///
    /// Both use `Aᵢ = (√ρ·Z + √(1−ρ)·εᵢ)/√W` (LHP must condition on `M = Z/√W`).
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn student_t_lhp_limit_parity() {
        let sim = PerNameCopulaDefault::new(
            &CopulaSpec::StudentT {
                degrees_of_freedom: 6.0,
            },
            0.30,
        )
        .expect("copula builds");
        let pd = 0.05;
        let n = 8_192usize;
        let names = vec![pd; n];

        // Per-name engine: one shared W + n idiosyncratic εᵢ per period.
        let mut pn_rng = PhiloxRng::new(4242);
        let mut out = Vec::new();
        // LHP fast-path: independent stream, one shared W per period.
        let mut lhp_rng = PhiloxRng::new(7171);

        let periods = 8_000usize;
        let mut pn_defaults = 0usize;
        let mut lhp_sum = 0.0;
        for _ in 0..periods {
            let z = pn_rng.next_std_normal().expect("normal draw");
            sim.simulate_period(z, &names, &mut pn_rng, &mut out, false)
                .expect("valid copula simulation");
            pn_defaults += out.iter().filter(|d| **d).count();
            lhp_sum += sim
                .conditional_default_prob(z, pd, &mut lhp_rng)
                .expect("valid copula simulation");
        }
        let pn_rate = pn_defaults as f64 / (periods * n) as f64;
        let lhp_rate = lhp_sum / periods as f64;

        // Both recover PD; per-name and LHP agree within MC error.
        assert!(
            (pn_rate - pd).abs() < 0.0025,
            "Student-t per-name rate {pn_rate} should recover PD {pd}"
        );
        assert!(
            (lhp_rate - pd).abs() < 0.0025,
            "Student-t LHP rate {lhp_rate} should recover PD {pd}"
        );
        assert!(
            (pn_rate - lhp_rate).abs() < 0.0025,
            "Student-t per-name rate {pn_rate} and LHP rate {lhp_rate} must converge"
        );
    }

    /// Antithetic per-name mask is the complement of the normal mask at PD=0.5.
    ///
    /// With barrier `c = 0`, negating `Z` and every `εᵢ` flips each default bit.
    #[test]
    fn antithetic_per_name_mask_is_complement_of_normal() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let pd = 0.5; // barrier c = Φ⁻¹(0.5) = 0
        let names = vec![pd; 256];

        // Normal path and its antithetic partner share the SAME substream
        // (mirroring the engine: both members of a pair use substream(k)).
        let mut normal_rng = PhiloxRng::new(20_260_517);
        let mut anti_rng = PhiloxRng::new(20_260_517);

        let z = 0.7_f64;
        let mut normal_out = Vec::new();
        let mut anti_out = Vec::new();
        sim.simulate_period(z, &names, &mut normal_rng, &mut normal_out, false)
            .expect("valid copula simulation");
        // Antithetic partner: negated Z AND negated εᵢ ⇒ latent = −Aᵢ.
        sim.simulate_period(-z, &names, &mut anti_rng, &mut anti_out, true)
            .expect("valid copula simulation");

        assert_eq!(normal_out.len(), anti_out.len());
        for (i, (n, a)) in normal_out.iter().zip(anti_out.iter()).enumerate() {
            assert_ne!(
                *n, *a,
                "name {i}: antithetic mask must be the complement of the \
                 normal mask at a zero barrier (normal={n}, antithetic={a})"
            );
        }
    }

    /// M2.4: multi-factor copulas must be rejected — the per-name engine has
    /// no sector-factor channel, and the trait-level latent construction
    /// would silently collapse the model to a one-factor Gaussian.
    #[test]
    fn multi_factor_copula_is_rejected() {
        let Err(err) = PerNameCopulaDefault::new(&CopulaSpec::MultiFactor, 0.30) else {
            panic!("multi-factor copulas must be rejected by the per-name engine");
        };
        assert!(
            err.to_string().contains("multi-factor"),
            "error should explain the limitation, got: {err}"
        );
    }

    /// M2.5: RFL per-name simulation must draw the shared loading shock η
    /// and use the stochastic loading β(η) — the marginal still recovers PD
    /// (E[Aᵢ ≤ Φ⁻¹(PD)] = PD because Var(Aᵢ | η) = 1 for every η).
    #[test]
    fn rfl_per_name_marginal_recovers_pd() {
        let sim = PerNameCopulaDefault::new(
            &CopulaSpec::RandomFactorLoading {
                loading_volatility: 0.20,
            },
            0.30,
        )
        .expect("copula builds");
        let pd = 0.05;
        let names = vec![pd; 128];
        let mut rng = PhiloxRng::new(777);
        let mut out = Vec::new();

        let periods = 5_000usize;
        let mut total = 0usize;
        for _ in 0..periods {
            let z = rng.next_std_normal().expect("normal draw");
            sim.simulate_period(z, &names, &mut rng, &mut out, false)
                .expect("valid copula simulation");
            total += out.iter().filter(|d| **d).count();
        }
        let realized = total as f64 / (periods * names.len()) as f64;
        assert!(
            (realized - pd).abs() < 0.004,
            "RFL per-name marginal {realized} should recover PD {pd}"
        );
    }

    /// Large RFL per-name pool converges to the RFL LHP conditional on `(Z, η)`.
    #[test]
    fn rfl_large_pool_converges_to_lhp_conditional() {
        let spec = CopulaSpec::RandomFactorLoading {
            loading_volatility: 0.20,
        };
        let sim = PerNameCopulaDefault::new(&spec, 0.30).expect("copula builds");
        let pd = 0.05;
        let n = 20_000usize;
        let names = vec![pd; n];

        for (seed, z) in [(11_u64, -1.5_f64), (12, 0.0), (13, 1.5)] {
            // Both paths must consume the SAME shared mixing draw (η), so
            // give them identical RNG streams positioned identically.
            let mut pn_rng = PhiloxRng::new(seed);
            let mut lhp_rng = PhiloxRng::new(seed);
            let mut out = Vec::new();

            sim.simulate_period(z, &names, &mut pn_rng, &mut out, false)
                .expect("valid copula simulation");
            let realized = out.iter().filter(|d| **d).count() as f64 / n as f64;
            let lhp = sim
                .conditional_default_prob(z, pd, &mut lhp_rng)
                .expect("valid copula simulation");
            assert!(
                (realized - lhp).abs() < 0.01,
                "z={z}: RFL realized fraction {realized} should converge to \
                 LHP {lhp} — a mismatch means per-name MC and the LHP \
                 fast-path realize different models"
            );
        }
    }

    /// Determinism: the same seed and inputs reproduce the per-name default
    /// mask bit-for-bit.
    #[test]
    fn per_name_simulation_is_deterministic() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let names = vec![0.05; 100];

        let run = |seed: u64| {
            let mut rng = PhiloxRng::new(seed);
            let mut out = Vec::new();
            let mut all = Vec::new();
            for _ in 0..10 {
                let z = rng.next_std_normal().expect("normal draw");
                sim.simulate_period(z, &names, &mut rng, &mut out, false)
                    .expect("valid copula simulation");
                all.extend_from_slice(&out);
            }
            all
        };

        assert_eq!(run(42), run(42), "fixed seed must reproduce default mask");
    }
}
