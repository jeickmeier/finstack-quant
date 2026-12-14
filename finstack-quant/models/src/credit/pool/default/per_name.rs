//! Finite and conditional pool defaults under one shared period realization.

use crate::correlation::{
    ConditionalDefault, Copula, CopulaSpec, PreparedCopula, PreparedMarginal,
};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::{Error, Result};

/// Explicit resolution of each name's period default.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PoolGranularity {
    /// Realize a binary indicator per eligible name.
    PerName,
    /// Apply each name's conditional probability, omitting idiosyncratic dispersion.
    ConditionalFraction,
}

/// Copula preparation reused across periods and scenarios of one pool.
pub struct PerNameCopulaDefault {
    copula: Box<dyn Copula>,
    prepared: PreparedCopula,
}

impl PerNameCopulaDefault {
    /// Validate a single-systematic pool family and prepare the common loading.
    ///
    /// # Arguments
    /// * `copula_spec` - Gaussian, Student-t or random factor loading law.
    /// * `correlation` - Finite latent asset correlation in [0, 1].
    pub fn new(copula_spec: &CopulaSpec, correlation: f64) -> Result<Self> {
        if copula_spec.is_two_factor_gaussian() {
            return Err(Error::Validation(
                "pool defaults cannot supply the sector shock for a multi-factor copula".into(),
            ));
        }
        Ok(Self {
            copula: copula_spec.build()?,
            prepared: copula_spec.prepare(correlation)?,
        })
    }

    fn period(&self, z: f64, rng: &mut PhiloxRng) -> Result<ConditionalDefault> {
        if self.copula.num_factors() == 1 {
            return self.prepared.condition(&[z]);
        }
        let mixing = if self.prepared.requires_mixing() {
            self.copula.sample_mixing(rng.next_u01())?
        } else {
            0.0
        };
        self.prepared.condition(&[z, mixing])
    }

    fn resolve<T>(
        &self,
        z: f64,
        pds: &[f64],
        rng: &mut PhiloxRng,
        out: &mut Vec<T>,
        mut evaluate: impl FnMut(&ConditionalDefault, usize, PreparedMarginal) -> Result<T>,
    ) -> Result<()> {
        if !z.is_finite() {
            return Err(Error::Validation(
                "pool systematic shock must be finite".into(),
            ));
        }
        if pds.is_empty() {
            out.clear();
            return Ok(());
        }
        let spec = self.copula.spec();
        let mut previous = None;
        let mut marginals = Vec::with_capacity(pds.len());
        for &pd in pds {
            let marginal = match previous {
                Some((last, value)) if last == pd.to_bits() => value,
                _ => spec.prepare_marginal(pd)?,
            };
            previous = Some((pd.to_bits(), marginal));
            marginals.push(marginal);
        }
        let law = self.period(z, rng)?;
        let mut batch = Vec::with_capacity(pds.len());
        for (i, marginal) in marginals.into_iter().enumerate() {
            batch.push(evaluate(&law, i, marginal)?);
        }
        *out = batch;
        Ok(())
    }

    /// Realize one finite-pool period without reassigning shocks to surviving names.
    ///
    /// # Arguments
    /// * `systematic` - Finite common standard normal shock, signed for this path.
    /// * `marginal_pd` - One unconditional period probability per live name, in [0, 1].
    /// * `mixing_rng` - Dedicated period stream for a single shared Student-t or random loading draw.
    /// * `residual` - Maps a request index to its original name's signed independent standard normal draw.
    /// * `out` - Receives all indicators in request order only on success.
    pub fn simulate_period(
        &self,
        systematic: f64,
        marginal_pd: &[f64],
        mixing_rng: &mut PhiloxRng,
        mut residual: impl FnMut(usize) -> Result<f64>,
        out: &mut Vec<bool>,
    ) -> Result<()> {
        self.resolve(
            systematic,
            marginal_pd,
            mixing_rng,
            out,
            |law, i, marginal| {
                let pd = marginal.get_probability();
                if pd == 0.0 || pd >= 1.0 {
                    return Ok(pd >= 1.0);
                }
                law.event(
                    marginal.get_threshold(),
                    if law.needs_residual() {
                        residual(i)?
                    } else {
                        0.0
                    },
                )
            },
        )
    }

    /// Resolve conditional default fractions under one common period draw.
    ///
    /// # Arguments
    /// * `systematic` - Finite period systematic normal shock.
    /// * `marginal_pd` - Unconditional decimal period probabilities in [0, 1], in request order.
    /// * `rng` - Dedicated shared mixing stream for this period, unused for constant loadings.
    /// * `out` - Receives all conditional probabilities in request order on success.
    pub fn conditional_default_probs(
        &self,
        systematic: f64,
        marginal_pd: &[f64],
        rng: &mut PhiloxRng,
        out: &mut Vec<f64>,
    ) -> Result<()> {
        self.resolve(systematic, marginal_pd, rng, out, |law, _, marginal| {
            law.probability(marginal)
        })
    }

    /// Resolve a homogeneous pool's common conditional default fraction.
    ///
    /// # Arguments
    /// * `systematic` - Finite period systematic normal shock.
    /// * `marginal_pd` - Common unconditional decimal probability for the period in [0, 1].
    /// * `rng` - Dedicated period mixing stream, unused for constant loadings.
    pub fn conditional_default_prob(
        &self,
        systematic: f64,
        marginal_pd: f64,
        rng: &mut PhiloxRng,
    ) -> Result<f64> {
        if !systematic.is_finite() {
            return Err(Error::Validation(
                "pool systematic shock must be finite".into(),
            ));
        }
        let marginal = self.copula.spec().prepare_marginal(marginal_pd)?;
        self.period(systematic, rng)?.probability(marginal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl PerNameCopulaDefault {
        // Homogeneous, fixed roster fixtures with independent mixing and name draws.
        pub(super) fn fixture_period(
            &self,
            z: f64,
            pds: &[f64],
            rng: &mut PhiloxRng,
            out: &mut Vec<bool>,
            antithetic: bool,
        ) -> Result<()> {
            let mut mixing = rng.clone();
            if self.prepared.requires_mixing() {
                let _ = rng.next_u01();
            }
            self.simulate_period(
                z,
                pds,
                &mut mixing,
                |_| {
                    let draw = rng.next_std_normal()?;
                    Ok(if antithetic { -draw } else { draw })
                },
                out,
            )
        }
    }

    #[test]
    fn endpoints_preserve_original_indices_and_bad_batches_do_not_publish() {
        let model = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.0).unwrap();
        let mut rng = PhiloxRng::new(1);
        let mut out = vec![true];
        assert!(
            model
                .simulate_period(
                    0.0,
                    &[0.25, -0.01],
                    &mut rng,
                    |_| panic!("invalid batch drew a residual"),
                    &mut out
                )
                .is_err()
        );
        assert_eq!(out, [true]);
        model
            .simulate_period(
                0.0,
                &[0.0, 0.25, 1.0],
                &mut rng,
                |i| {
                    assert_eq!(i, 1);
                    Ok(-3.0)
                },
                &mut out,
            )
            .unwrap();
        assert_eq!(out, [false, true, true]);
        assert_eq!(
            model
                .conditional_default_prob(8.0, 1e-20, &mut rng)
                .unwrap(),
            1e-20
        );
        assert!(PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 1.0).is_ok());
        for bad in [-0.01, 1.1, f64::NAN] {
            assert!(PerNameCopulaDefault::new(&CopulaSpec::Gaussian, bad).is_err());
        }
    }

    #[test]
    fn non_finite_latent_and_conditional_results_are_errors() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.3).expect("valid copula");
        let mut rng = PhiloxRng::new(42);
        assert!(
            sim.fixture_period(f64::NAN, &[0.05], &mut rng, &mut Vec::new(), false)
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
        // No shared draw for Gaussian.
        let mut fresh = PhiloxRng::new(9);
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
            sim.fixture_period(z, &names, &mut rng, &mut out, false)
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
            sim.fixture_period(z, &names, &mut rng, &mut out, false)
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

        sim.fixture_period(-2.0, &names, &mut rng, &mut out, false)
            .expect("valid copula simulation");
        let stressed = out.iter().filter(|d| **d).count();
        sim.fixture_period(2.0, &names, &mut rng, &mut out, false)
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
            sim.fixture_period(z, &names, &mut rng, &mut out, false)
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
            sim.fixture_period(z, &names, &mut rng, &mut out, false)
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
    /// Both use `Aᵢ = (√ρ·Z + √(1−ρ)·εᵢ)/√W` (conditioned on both `Z` and `W`).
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
            sim.fixture_period(z, &names, &mut pn_rng, &mut out, false)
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
        sim.fixture_period(z, &names, &mut normal_rng, &mut normal_out, false)
            .expect("valid copula simulation");
        // Antithetic partner: negated Z AND negated εᵢ ⇒ latent = −Aᵢ.
        sim.fixture_period(-z, &names, &mut anti_rng, &mut anti_out, true)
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
        let Err(err) =
            PerNameCopulaDefault::new(&CopulaSpec::TwoFactorGaussian { sector_share: 0.4 }, 0.30)
        else {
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
            sim.fixture_period(z, &names, &mut rng, &mut out, false)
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

            sim.fixture_period(z, &names, &mut pn_rng, &mut out, false)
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
                sim.fixture_period(z, &names, &mut rng, &mut out, false)
                    .expect("valid copula simulation");
                all.extend_from_slice(&out);
            }
            all
        };

        assert_eq!(run(42), run(42), "fixed seed must reproduce default mask");
    }
}

#[cfg(test)]
#[test]
fn mixed_marginal_endpoints_remain_exact_and_bad_inputs_fail() {
    let model = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.99).unwrap();
    let mut rng = PhiloxRng::new(123);
    for z in [-8.0, 8.0] {
        let mut out = Vec::new();
        model
            .conditional_default_probs(z, &[0.0, 0.25, 1.0], &mut rng, &mut out)
            .unwrap();
        assert_eq!((out[0], out[2]), (0.0, 1.0));
        let mut defaults = Vec::new();
        model
            .fixture_period(z, &[0.0, 0.25, 1.0], &mut rng, &mut defaults, false)
            .unwrap();
        assert!(!defaults[0] && defaults[2]);
        for bad in [-0.1, 1.1, f64::NAN] {
            assert!(
                model
                    .conditional_default_probs(z, &[bad], &mut rng, &mut out)
                    .is_err()
            );
            assert!(
                model
                    .fixture_period(z, &[bad], &mut rng, &mut defaults, false)
                    .is_err()
            );
        }
    }
}
