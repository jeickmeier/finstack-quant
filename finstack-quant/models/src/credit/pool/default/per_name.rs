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
    copula: Copula,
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
            self.copula.sample_mixing(rng.next_u01()?)?
        } else {
            0.0
        };
        self.prepared.condition(&[z, mixing])
    }

    fn resolve<T: From<bool>>(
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
        if pds.iter().all(|&p| p == 0.0 || p >= 1.0) {
            // Every marginal has been validated. With no random event,
            // neither a shared mixing draw nor a name shock is active.
            out.clear();
            out.extend(pds.iter().map(|&p| T::from(p >= 1.0)));
            return Ok(());
        }
        let law = self.period(z, rng)?;
        out.clear();
        out.reserve(pds.len());
        for (i, marginal) in marginals.into_iter().enumerate() {
            match evaluate(&law, i, marginal) {
                Ok(value) => out.push(value),
                Err(err) => {
                    out.clear();
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// Prepare a marginal default probability once for repeated homogeneous draws.
    ///
    /// # Arguments
    ///
    /// * `marginal_pd` - Unconditional decimal period probability in `[0, 1]`.
    pub fn prepare_marginal(&self, marginal_pd: f64) -> Result<PreparedMarginal> {
        self.copula.spec().prepare_marginal(marginal_pd)
    }

    /// Realize one finite-pool period when every live name shares `marginal`.
    ///
    /// # Arguments
    ///
    /// * `systematic` - Finite common standard normal shock, signed for this path.
    /// * `marginal` - Pre-prepared unconditional period default marginal.
    /// * `count` - Number of live names to simulate.
    /// * `mixing_rng` - Dedicated period stream for a single shared Student-t or random loading draw.
    /// * `residual` - Maps a request index to its original name's signed independent standard normal draw.
    /// * `out` - Reused buffer receiving all indicators in request order; cleared on error.
    pub fn simulate_homogeneous_period(
        &self,
        systematic: f64,
        marginal: PreparedMarginal,
        count: usize,
        mixing_rng: &mut PhiloxRng,
        mut residual: impl FnMut(usize) -> Result<f64>,
        out: &mut Vec<bool>,
    ) -> Result<()> {
        out.clear();
        if !systematic.is_finite() {
            return Err(Error::Validation(
                "pool systematic shock must be finite".into(),
            ));
        }
        self.prepared.validate_marginal(marginal)?;
        if count == 0 {
            return Ok(());
        }
        let pd = marginal.get_probability();
        if pd == 0.0 || pd >= 1.0 {
            out.resize(count, pd >= 1.0);
            return Ok(());
        }
        let law = self.period(systematic, mixing_rng)?;
        let threshold = marginal.get_threshold();
        let barrier = law.event_barrier(threshold)?;
        let needs_residual = law.needs_residual();
        out.reserve(count);
        if needs_residual {
            for i in 0..count {
                let shock = match residual(i) {
                    Ok(s) => s,
                    Err(err) => {
                        out.clear();
                        return Err(err);
                    }
                };
                match law.event_with_barrier(barrier, shock) {
                    Ok(defaulted) => out.push(defaulted),
                    Err(err) => {
                        out.clear();
                        return Err(err);
                    }
                }
            }
        } else {
            let defaulted = law.event_with_barrier(barrier, 0.0)?;
            out.resize(count, defaulted);
        }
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
        if marginal_pd == 0.0 || marginal_pd >= 1.0 {
            return Ok(marginal_pd);
        }
        self.period(systematic, rng)?.probability(marginal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use finstack_quant_core::math::stats::{OnlineStats, mean};

    // Convert the raw mask only. Production statistics own the mean and
    // reject non-finite observations. Empty samples fail the test.
    fn mask_mean(out: &[bool]) -> f64 {
        let values: Vec<_> = out.iter().copied().map(f64::from).collect();
        mean(&values).unwrap().expect("nonempty mask")
    }

    #[test]
    fn endpoints_preserve_original_indices_and_bad_batches_do_not_publish() {
        let model = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.0).unwrap();
        let mut rng = PhiloxRng::with_stream(1, 0);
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
    fn endpoint_batches_do_not_consume_the_shared_student_scale() {
        let model = PerNameCopulaDefault::new(&CopulaSpec::student_t(5.0).unwrap(), 0.2).unwrap();
        let mut rng = PhiloxRng::with_stream(0, 0);
        let mut rates = Vec::new();
        model
            .conditional_default_probs(0.0, &[0.0, 1.0], &mut rng, &mut rates)
            .unwrap();
        assert_eq!(rates, [0.0, 1.0]);
        model
            .conditional_default_probs(0.0, &[], &mut rng, &mut rates)
            .unwrap();
        assert!(rates.is_empty());
        // Independent Random123 zero-key, zero-counter first midpoint.
        assert_eq!(rng.next_u01().unwrap().to_bits(), 4606106240415483133);
    }

    #[test]
    fn non_finite_latent_and_conditional_results_are_errors() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.3).expect("valid copula");
        let mut rng = PhiloxRng::with_stream(42, 0);
        assert!(
            sim.simulate_period(f64::NAN, &[0.05], &mut rng, |_| Ok(0.0), &mut Vec::new())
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
        let mut rng = PhiloxRng::with_stream(9, 0);
        let mut out = Vec::new();
        sim.conditional_default_probs(z, &marginals, &mut rng, &mut out)
            .expect("valid copula simulation");
        assert_eq!(out.len(), marginals.len());
        // Python NormalDist conditional Gaussian thresholds, rho=.30, z=-1.2.
        for (cond, expected) in
            out.iter()
                .zip([0.02302508681962495, 0.11892222913233391, 0.412801093409907])
        {
            assert!((cond - expected).abs() < 1e-12);
        }
        // No shared draw for Gaussian.
        let mut fresh = PhiloxRng::with_stream(9, 0);
        assert_eq!(
            rng.next_u01().unwrap().to_bits(),
            fresh.next_u01().unwrap().to_bits()
        );
    }

    // Random123 Philox4x32-10 independent path controls. Streams 0, 1, 2
    // supply market, names and mixing uniforms. Offline checks use a
    // Gaussian CDF, six-df gamma CDF bisection or clipped-loading inversion.
    #[test]
    fn per_name_marginals_recover_input_pd() {
        for (spec, seed, pd, size, periods, expected, tol) in [
            (
                CopulaSpec::Gaussian,
                123,
                0.04,
                200,
                4000,
                0.04042625,
                0.003,
            ),
            (
                CopulaSpec::student_t(6.0).unwrap(),
                555,
                0.05,
                128,
                5000,
                0.05166875,
                0.004,
            ),
            (
                CopulaSpec::random_factor_loading(0.20).unwrap(),
                777,
                0.05,
                128,
                5000,
                0.0505953125,
                0.004,
            ),
        ] {
            let sim = PerNameCopulaDefault::new(&spec, 0.30).unwrap();
            let mut market = PhiloxRng::with_stream(seed, 0);
            let mut residual = PhiloxRng::with_stream(seed, 1);
            let mut mixing = PhiloxRng::with_stream(seed, 2);
            let mut sample = OnlineStats::new();
            let names = vec![pd; size];
            let mut draws = vec![0.0; size];
            let mut out = Vec::new();
            for _ in 0..periods {
                let z = market.next_std_normal().unwrap();
                residual.fill_std_normals(&mut draws).unwrap();
                sim.simulate_period(z, &names, &mut mixing, |i| Ok(draws[i]), &mut out)
                    .unwrap();
                assert_eq!(out.len(), size);
                sample.update(mask_mean(&out)).unwrap();
            }
            let rate = sample.get_mean().unwrap().expect("nonempty");
            assert!((rate - expected).abs() < 1e-12, "{spec:?} got {rate}");
            assert!((rate - pd).abs() < tol);
        }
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
        let mut mixing = PhiloxRng::with_stream(99, 0);
        let mut residual = PhiloxRng::with_stream(99, 1);
        let mut out = Vec::new();
        for (z, expected, mask_target) in [
            (-1.5, 0.1507345788777838, 0.15085),
            (0.0, 0.02876164309290819, 0.0271),
            (1.5, 0.0028431853503745235, 0.00355),
        ] {
            sim.simulate_period(
                z,
                &names,
                &mut mixing,
                |_| residual.next_std_normal(),
                &mut out,
            )
            .unwrap();
            assert_eq!(out.len(), n);
            let realized = mask_mean(&out);
            let lhp = sim.conditional_default_prob(z, pd, &mut mixing).unwrap();
            assert!((lhp - expected).abs() < 1e-12);
            assert!((realized - mask_target).abs() < 1e-12);
            assert!((realized - lhp).abs() < 0.01);
        }
    }

    /// A negative systematic factor (market stress) must produce more
    /// defaults than a positive one — the copula's systematic channel.
    #[test]
    fn stress_factor_increases_defaults() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let pd = 0.05;
        let names = vec![pd; 5_000];
        let mut mixing = PhiloxRng::with_stream(7, 0);
        let mut residual = PhiloxRng::with_stream(7, 1);
        let mut out = Vec::new();
        for (z, target) in [(-2.0, 0.2504), (2.0, 0.0008)] {
            sim.simulate_period(
                z,
                &names,
                &mut mixing,
                |_| residual.next_std_normal(),
                &mut out,
            )
            .unwrap();
            assert_eq!(out.len(), 5000);
            assert!((mask_mean(&out) - target).abs() < 1e-12);
        }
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
        let mut mixing = PhiloxRng::with_stream(2024, 0);
        let mut residual = PhiloxRng::with_stream(2024, 1);
        let mut out = Vec::new();
        let mut rates = Vec::new();
        for _ in 0..600 {
            sim.simulate_period(
                0.0,
                &names,
                &mut mixing,
                |_| residual.next_std_normal(),
                &mut out,
            )
            .unwrap();
            assert_eq!(out.len(), 80);
            rates.push(mask_mean(&out));
        }
        let low = rates
            .iter()
            .min_by(|a, b| a.total_cmp(b))
            .expect("nonempty");
        let high = rates
            .iter()
            .max_by(|a, b| a.total_cmp(b))
            .expect("nonempty");
        assert_eq!(*low, 0.0);
        assert!((high - 0.1375).abs() < 1e-12);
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
        let mut market = PhiloxRng::with_stream(909, 0);
        let mut mixing = PhiloxRng::with_stream(909, 2);
        let mut sample = OnlineStats::new();
        for _ in 0..400_000 {
            let z = market.next_std_normal().unwrap();
            sample
                .update(sim.conditional_default_prob(z, pd, &mut mixing).unwrap())
                .unwrap();
        }
        let realized = sample.get_mean().unwrap().expect("nonempty");
        assert!((realized - 0.05004218729651544).abs() < 1e-10);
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

        let mut market = PhiloxRng::with_stream(4242, 0);
        let mut residual = PhiloxRng::with_stream(4242, 1);
        let mut mixing = PhiloxRng::with_stream(4242, 2);
        let mut other_mixing = PhiloxRng::with_stream(7171, 0);
        let mut out = Vec::new();
        let mut pn = OnlineStats::new();
        let mut lhp = OnlineStats::new();
        for _ in 0..8000 {
            let z = market.next_std_normal().unwrap();
            sim.simulate_period(
                z,
                &names,
                &mut mixing,
                |_| residual.next_std_normal(),
                &mut out,
            )
            .unwrap();
            assert_eq!(out.len(), n);
            pn.update(mask_mean(&out)).unwrap();
            lhp.update(
                sim.conditional_default_prob(z, pd, &mut other_mixing)
                    .unwrap(),
            )
            .unwrap();
        }
        let pn_rate = pn.get_mean().unwrap().expect("nonempty");
        let lhp_rate = lhp.get_mean().unwrap().expect("nonempty");
        assert!((lhp_rate - 0.05114033143795247).abs() < 1e-10);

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
        // Paired residuals and complete masks were prepared outside the
        // test from Random123 seed 20260517, stream 0, Box-Muller normals.
        #[derive(serde::Deserialize)]
        struct Leg {
            systematic: f64,
            residuals: Vec<f64>,
            defaults: Vec<bool>,
        }
        let legs: [Leg; 2] = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/credit_paired_residuals.json"
        ))
        .unwrap();
        for leg in legs {
            let mut out = Vec::new();
            assert_eq!(leg.residuals.len(), 256);
            assert_eq!(leg.defaults.len(), 256);
            sim.simulate_period(
                leg.systematic,
                &[0.5; 256],
                &mut PhiloxRng::with_stream(20_260_517, 0),
                |i| Ok(leg.residuals[i]),
                &mut out,
            )
            .unwrap();
            assert_eq!(out, leg.defaults);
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

    #[test]
    fn rfl_large_pool_converges_to_lhp_conditional() {
        let spec = CopulaSpec::RandomFactorLoading {
            loading_volatility: 0.20,
        };
        let sim = PerNameCopulaDefault::new(&spec, 0.30).expect("copula builds");
        let pd = 0.05;
        let n = 20_000usize;
        let names = vec![pd; n];

        // First Philox uniform in each seed fixes the shared loading.
        for (seed, z, expected, mask_target) in [
            (11, -1.5, 0.24305665193951598, 0.2373),
            (12, 0.0, 0.02676872605975877, 0.02565),
            (13, 1.5, 0.00566018189988162, 0.00525),
        ] {
            let mut residual = PhiloxRng::with_stream(seed, 1);
            let mut out = Vec::new();
            sim.simulate_period(
                z,
                &names,
                &mut PhiloxRng::with_stream(seed, 0),
                |_| residual.next_std_normal(),
                &mut out,
            )
            .unwrap();
            assert_eq!(out.len(), n);
            let realized = mask_mean(&out);
            let lhp = sim
                .conditional_default_prob(z, pd, &mut PhiloxRng::with_stream(seed, 0))
                .unwrap();
            assert!((lhp - expected).abs() < 1e-12);
            assert!((realized - mask_target).abs() < 1e-12);
            assert!((realized - lhp).abs() < 0.01);
        }
    }

    #[test]
    fn per_name_simulation_is_deterministic() {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.30).expect("copula builds");
        let names = vec![0.05; 100];

        let run = |seed: u64| {
            let mut rng = PhiloxRng::with_stream(seed, 0);
            let mut residual = PhiloxRng::with_stream(seed, 1);
            let mut mixing = PhiloxRng::with_stream(seed, 2);
            let mut out = Vec::new();
            let mut all = Vec::new();
            for _ in 0..10 {
                let z = rng.next_std_normal().expect("normal draw");
                sim.simulate_period(
                    z,
                    &names,
                    &mut mixing,
                    |_| residual.next_std_normal(),
                    &mut out,
                )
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
    let mut rng = PhiloxRng::with_stream(123, 0);
    for z in [-8.0, 8.0] {
        let mut out = Vec::new();
        model
            .conditional_default_probs(z, &[0.0, 0.25, 1.0], &mut rng, &mut out)
            .unwrap();
        assert_eq!((out[0], out[2]), (0.0, 1.0));
        let mut defaults = Vec::new();
        model
            .simulate_period(z, &[0.0, 0.25, 1.0], &mut rng, |_| Ok(0.0), &mut defaults)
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
                    .simulate_period(z, &[bad], &mut rng, |_| Ok(0.0), &mut defaults)
                    .is_err()
            );
        }
    }
}

#[cfg(test)]
#[test]
fn homogeneous_period_validates_marginal_law_and_clears_out_on_error() {
    let gaussian = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.3).unwrap();
    let student_t5 = PerNameCopulaDefault::new(
        &CopulaSpec::StudentT {
            degrees_of_freedom: 5.0,
        },
        0.3,
    )
    .unwrap();
    let student_t8 = PerNameCopulaDefault::new(
        &CopulaSpec::StudentT {
            degrees_of_freedom: 8.0,
        },
        0.3,
    )
    .unwrap();
    let mut rng = PhiloxRng::with_stream(7, 0);
    let m_gauss = gaussian.prepare_marginal(0.05).unwrap();
    let m_t5 = student_t5.prepare_marginal(0.05).unwrap();
    let m_t5_zero = student_t5.prepare_marginal(0.0).unwrap();

    // Mismatched copula family and Student-t degrees of freedom are rejected
    // even for count == 0 and endpoint PDs.
    let mut out = vec![true, false];
    assert!(
        gaussian
            .simulate_homogeneous_period(0.0, m_t5, 2, &mut rng, |_| Ok(0.0), &mut out)
            .is_err()
    );
    assert!(out.is_empty());

    out = vec![true];
    assert!(
        gaussian
            .simulate_homogeneous_period(0.0, m_t5_zero, 2, &mut rng, |_| Ok(0.0), &mut out)
            .is_err()
    );
    assert!(out.is_empty());

    out = vec![true];
    assert!(
        student_t8
            .simulate_homogeneous_period(0.0, m_t5, 0, &mut rng, |_| Ok(0.0), &mut out)
            .is_err()
    );
    assert!(out.is_empty());

    // A valid empty pool also consumes no common scale. The first 52-bit
    // midpoint is the independent Random123 Philox4x32-10 vector for key 7,
    // counter zero, taking words 0 and 1 in little-endian order.
    student_t5
        .simulate_homogeneous_period(0.0, m_t5, 0, &mut rng, |_| Ok(0.0), &mut out)
        .unwrap();
    assert!(out.is_empty());
    assert_eq!(rng.next_u01().unwrap(), 0.7501522221031126);

    // Non-finite systematic shock clears prior buffer.
    out = vec![true, true];
    assert!(
        gaussian
            .simulate_homogeneous_period(f64::NAN, m_gauss, 2, &mut rng, |_| Ok(0.0), &mut out)
            .is_err()
    );
    assert!(out.is_empty());

    // Mid-loop residual callback error clears partial writes.
    assert!(
        gaussian
            .simulate_homogeneous_period(
                0.0,
                m_gauss,
                3,
                &mut rng,
                |i| {
                    if i == 1 {
                        Err(Error::Validation("boom".into()))
                    } else {
                        Ok(0.0)
                    }
                },
                &mut out,
            )
            .is_err()
    );
    assert!(out.is_empty());
}
