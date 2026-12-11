use finstack_quant_core::math::random::{Pcg64Rng, poisson_inverse_cdf};
use finstack_quant_core::{Error, Result};

use super::{AssetDynamics, MertonModel};

/// Results from Monte Carlo path simulation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawSimulatedPaths")]
pub struct SimulatedPaths {
    /// Time grid from 0 to T.
    pub times: Vec<f64>,
    /// Asset values in row-major order: `path_idx * (num_steps + 1) + time_idx`.
    pub asset_values: Vec<f64>,
    /// Number of paths simulated.
    pub num_paths: usize,
    /// Number of time steps.
    pub num_steps: usize,
}

#[derive(serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RawSimulatedPaths {
    times: Vec<f64>,
    asset_values: Vec<f64>,
    num_paths: usize,
    num_steps: usize,
}

impl TryFrom<RawSimulatedPaths> for SimulatedPaths {
    type Error = Error;

    fn try_from(raw: RawSimulatedPaths) -> Result<Self> {
        let per_path = raw
            .num_steps
            .checked_add(1)
            .ok_or_else(|| Error::Validation("num_steps overflow in SimulatedPaths".to_string()))?;
        if raw.times.len() != per_path {
            return Err(Error::Validation(format!(
                "SimulatedPaths times length ({}) must equal num_steps + 1 ({per_path})",
                raw.times.len()
            )));
        }
        let expected_values = raw.num_paths.checked_mul(per_path).ok_or_else(|| {
            Error::Validation("num_paths * (num_steps + 1) overflow in SimulatedPaths".to_string())
        })?;
        if raw.asset_values.len() != expected_values {
            return Err(Error::Validation(format!(
                "SimulatedPaths asset_values length ({}) must equal num_paths * (num_steps + 1) ({expected_values})",
                raw.asset_values.len()
            )));
        }
        Ok(Self {
            times: raw.times,
            asset_values: raw.asset_values,
            num_paths: raw.num_paths,
            num_steps: raw.num_steps,
        })
    }
}

impl SimulatedPaths {
    /// Number of stored values per path, including the initial value.
    #[must_use]
    pub fn values_per_path(&self) -> usize {
        self.num_steps + 1
    }

    /// Return the final simulated asset value for each path in path order.
    #[must_use]
    pub fn terminal_values(&self) -> Vec<f64> {
        self.asset_values
            .chunks_exact(self.values_per_path())
            .filter_map(|row| row.last().copied())
            .collect()
    }

    /// Return one asset value by path and time-grid index.
    #[must_use]
    pub fn get(&self, path_idx: usize, time_idx: usize) -> Option<f64> {
        if path_idx >= self.num_paths || time_idx > self.num_steps {
            return None;
        }
        self.asset_values
            .get(path_idx * self.values_per_path() + time_idx)
            .copied()
    }

    /// Return the contiguous row for one path.
    #[must_use]
    pub fn path(&self, path_idx: usize) -> Option<&[f64]> {
        if path_idx >= self.num_paths {
            return None;
        }
        let start = path_idx * self.values_per_path();
        let end = start + self.values_per_path();
        self.asset_values.get(start..end)
    }

    /// Iterate over path rows.
    pub(crate) fn iter_paths(&self) -> impl Iterator<Item = &[f64]> {
        self.asset_values.chunks_exact(self.values_per_path())
    }

    /// Materialize nested path storage for callers that need the old shape.
    #[must_use]
    pub fn to_nested(&self) -> Vec<Vec<f64>> {
        self.iter_paths().map(<[f64]>::to_vec).collect()
    }
}

struct StepJumpData {
    base_count: usize,
    anti_count: usize,
    jump_normals: Vec<f64>,
}

impl MertonModel {
    /// Simulate asset value paths using Monte Carlo, reproducibly from a seed.
    ///
    /// Supports GBM and jump-diffusion dynamics. Optionally uses antithetic
    /// variates to reduce variance. The draws come from a PCG64 generator
    /// ([`Pcg64Rng`]) seeded by `seed`, so the same model, arguments and seed
    /// return bit-identical paths on every platform and in both language
    /// bindings.
    ///
    /// `CreditGrades` dynamics simulate the *asset value* as plain GBM: the
    /// CreditGrades stochastic barrier only enters the analytic
    /// default-probability formulas, not the simulated paths. Callers needing
    /// pathwise CreditGrades default times must layer the barrier on top.
    ///
    /// # Discrete monitoring
    ///
    /// This returns the raw asset grid; it applies no barrier and no
    /// Brownian-bridge correction. A caller that infers first-passage default
    /// by testing `V_t <= B` at grid points alone will **understate** default,
    /// because a path can dip below the barrier and recover between two
    /// steps. The bias grows with step size and shrinks as `O(sqrt(dt))`. To
    /// recover the continuous-monitoring law, apply the Brownian-bridge
    /// crossing probability
    /// `exp(-2 * ln(V_i/B) * ln(V_{i+1}/B) / (sigma^2 * dt))` to each
    /// surviving step, as the PIK-toggle Monte Carlo bond engine does. The
    /// analytic [`default_probability`](Self::default_probability) already
    /// uses the continuous-monitoring Black-Cox law, so a naive grid test
    /// will not reproduce it.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Number of independent paths to simulate. With
    ///   `antithetic` set, each path is paired with its sign-flipped twin
    /// * `num_steps` - Number of equally spaced time steps per path; must be
    ///   at least 1, and each path stores `num_steps + 1` values
    /// * `horizon` - Time horizon T in years spanned by the grid; must be
    ///   finite and strictly positive
    /// * `seed` - PCG64 seed for the standard normal (and, under
    ///   `JumpDiffusion`, uniform) draws; equal seeds reproduce equal paths
    /// * `antithetic` - When true, generate each odd-indexed path from the
    ///   negated normals of its predecessor for variance reduction
    ///
    /// # Returns
    ///
    /// [`SimulatedPaths`] containing the time grid and all simulated asset paths.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `num_steps == 0` (the time grid would
    /// be degenerate with `dt = inf`), `horizon` is not finite and positive,
    /// `num_paths * (num_steps + 1)` overflows `usize`, or the path buffer
    /// cannot be allocated (on wasm32 the whole address space is 4 GiB).
    pub fn simulate_paths(
        &self,
        num_paths: usize,
        num_steps: usize,
        horizon: f64,
        seed: u64,
        antithetic: bool,
    ) -> Result<SimulatedPaths> {
        if num_steps == 0 {
            return Err(Error::Validation(
                "simulate_paths: num_steps must be >= 1".into(),
            ));
        }
        if !(horizon.is_finite() && horizon > 0.0) {
            return Err(Error::Validation(format!(
                "simulate_paths: horizon must be > 0, got {horizon}"
            )));
        }
        let values_per_path = num_steps.checked_add(1).ok_or_else(|| {
            Error::Validation(format!(
                "simulate_paths: num_steps {num_steps} is too large"
            ))
        })?;
        let total_values = num_paths.checked_mul(values_per_path).ok_or_else(|| {
            Error::Validation(format!(
                "simulate_paths: {num_paths} paths of {values_per_path} values overflow the address space"
            ))
        })?;
        let mut all_paths: Vec<f64> = reserve_values(total_values)?;
        let mut times: Vec<f64> = reserve_values(values_per_path)?;
        let mut normals: Vec<f64> = reserve_values(num_steps)?;
        normals.resize(num_steps, 0.0);
        let mut rng = Pcg64Rng::new(seed, 0);

        let dt = horizon / num_steps as f64;
        let sqrt_dt = dt.sqrt();
        times.extend((0..=num_steps).map(|i| i as f64 * dt));

        let v0 = self.asset_value;
        let sigma = self.asset_vol;
        let r = self.risk_free_rate;
        let q = self.payout_rate;

        let (drift_per_step, jump_params) = match &self.dynamics {
            AssetDynamics::GeometricBrownian | AssetDynamics::CreditGrades { .. } => {
                let drift = (r - q - 0.5 * sigma * sigma) * dt;
                (drift, None)
            }
            AssetDynamics::JumpDiffusion {
                jump_intensity,
                jump_mean,
                jump_vol,
            } => {
                // kappa = E[e^J] - 1 where J ~ N(mu_J, sigma_J^2)
                let kappa = (jump_mean + 0.5 * jump_vol * jump_vol).exp() - 1.0;
                // Compensated drift to keep E[V(T)] = V0 * e^{(r-q)T}
                let drift = (r - q - jump_intensity * kappa - 0.5 * sigma * sigma) * dt;
                (drift, Some((*jump_intensity, *jump_mean, *jump_vol)))
            }
        };

        let diffusion = sigma * sqrt_dt;

        let (n_base, gen_antithetic) = if antithetic {
            // For num_paths requested: generate ceil(num_paths/2) base paths
            // and their mirrors. Total = 2 * n_base.
            // If num_paths is odd, we generate one extra base path without mirror
            // to hit exactly num_paths.
            let n_base = num_paths.div_ceil(2);
            (n_base, true)
        } else {
            (num_paths, false)
        };

        if jump_params.is_none() {
            let exp_drift = drift_per_step.exp();
            if gen_antithetic && exp_drift.is_finite() && drift_per_step.abs() < 50.0 {
                for _ in 0..n_base {
                    let mut v_base = v0;
                    all_paths.push(v0);
                    for anti_slot in &mut normals {
                        let z = rng.normal(0.0, 1.0)?;
                        let arg = diffusion * z;
                        if arg.abs() < 50.0 {
                            let edz = arg.exp();
                            v_base *= exp_drift * edz;
                            *anti_slot = exp_drift / edz;
                        } else {
                            v_base *= (drift_per_step + arg).exp();
                            *anti_slot = (drift_per_step - arg).exp();
                        }
                        all_paths.push(v_base);
                    }
                    if all_paths.len() / values_per_path < num_paths {
                        let mut v_anti = v0;
                        all_paths.push(v0);
                        for &anti_mult in &normals {
                            v_anti *= anti_mult;
                            all_paths.push(v_anti);
                        }
                    }
                }
            } else {
                for _ in 0..n_base {
                    if gen_antithetic {
                        for z in &mut normals {
                            *z = rng.normal(0.0, 1.0)?;
                        }
                        push_path(
                            &mut all_paths,
                            v0,
                            &normals,
                            None,
                            None,
                            (drift_per_step, diffusion),
                            false,
                        );
                        if all_paths.len() / values_per_path < num_paths {
                            push_path(
                                &mut all_paths,
                                v0,
                                &normals,
                                None,
                                None,
                                (drift_per_step, diffusion),
                                true,
                            );
                        }
                    } else {
                        let mut v = v0;
                        all_paths.push(v0);
                        for _ in 0..num_steps {
                            let z = rng.normal(0.0, 1.0)?;
                            v *= (drift_per_step + diffusion * z).exp();
                            all_paths.push(v);
                        }
                    }
                }
            }
        } else {
            for _ in 0..n_base {
                for z in &mut normals {
                    *z = rng.normal(0.0, 1.0)?;
                }

                let jump_data: Option<Vec<StepJumpData>> = if let Some((lambda, _, _)) = jump_params
                {
                    let lambda_dt = lambda * dt;
                    Some(
                        (0..num_steps)
                            .map(|_| {
                                let u = rng.uniform();
                                let base_count = poisson_inverse_cdf(lambda_dt, u)?;
                                let anti_count = poisson_inverse_cdf(
                                    lambda_dt,
                                    (1.0 - u).min(1.0 - f64::EPSILON),
                                )?;
                                let max_count = base_count.max(anti_count);
                                let jump_normals: Vec<f64> = (0..max_count)
                                    .map(|_| rng.normal(0.0, 1.0))
                                    .collect::<Result<_>>()?;
                                Ok(StepJumpData {
                                    base_count,
                                    anti_count,
                                    jump_normals,
                                })
                            })
                            .collect::<Result<Vec<_>>>()?,
                    )
                } else {
                    None
                };

                push_path(
                    &mut all_paths,
                    v0,
                    &normals,
                    jump_data.as_deref(),
                    jump_params,
                    (drift_per_step, diffusion),
                    false,
                );
                if gen_antithetic && all_paths.len() / values_per_path < num_paths {
                    push_path(
                        &mut all_paths,
                        v0,
                        &normals,
                        jump_data.as_deref(),
                        jump_params,
                        (drift_per_step, diffusion),
                        true,
                    );
                }
            }
        }

        // Trim to exact num_paths in case antithetic generated one extra
        all_paths.truncate(num_paths * values_per_path);

        Ok(SimulatedPaths {
            times,
            asset_values: all_paths,
            num_paths,
            num_steps,
        })
    }
}

/// Append one simulated path (`v0` then one value per step) to `all_paths`.
///
/// The antithetic leg negates the diffusion and jump-size normals and uses the
/// antithetic Poisson counts; every random draw happened beforehand, so both
/// legs read the same numbers. `(drift_per_step, diffusion)` are the per-step
/// log drift and the diffusion multiplier of each normal.
fn push_path(
    all_paths: &mut Vec<f64>,
    v0: f64,
    normals: &[f64],
    jump_data: Option<&[StepJumpData]>,
    jump_params: Option<(f64, f64, f64)>,
    (drift_per_step, diffusion): (f64, f64),
    anti: bool,
) {
    let sign = |x: f64| if anti { -x } else { x };
    all_paths.push(v0);
    let mut v = v0;
    for (step, &z) in normals.iter().enumerate() {
        v *= (drift_per_step + diffusion * sign(z)).exp();

        if let (Some(jd), Some((_, mu_j, sigma_j))) = (jump_data, jump_params) {
            let jump_step = &jd[step];
            let count = if anti {
                jump_step.anti_count
            } else {
                jump_step.base_count
            };
            for &jz in jump_step.jump_normals.iter().take(count) {
                // Jump multiplier e^J with J ~ N(mu_J, sigma_J^2): mean
                // E[e^J] = exp(mu_J + sigma_J^2/2), matching the kappa
                // compensator above. No Ito correction belongs on the
                // jump itself.
                v *= (mu_j + sigma_j * sign(jz)).exp();
            }
        }

        all_paths.push(v);
    }
}

/// Empty buffer with room for exactly `len` values, or a validation error when
/// the allocation cannot be made (instead of the allocator aborting).
fn reserve_values(len: usize) -> Result<Vec<f64>> {
    let mut values = Vec::new();
    values.try_reserve_exact(len).map_err(|error| {
        Error::Validation(format!(
            "simulate_paths: cannot allocate {len} values: {error}"
        ))
    })?;
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::super::{AssetDynamics, MertonBarrierType, MertonModel};

    #[test]
    fn simulate_paths_is_reproducible_per_seed() {
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        let a = m.simulate_paths(8, 12, 1.0, 7, true).unwrap();
        let b = m.simulate_paths(8, 12, 1.0, 7, true).unwrap();
        assert_eq!(a.asset_values, b.asset_values);
        let other = m.simulate_paths(8, 12, 1.0, 8, true).unwrap();
        assert_ne!(a.asset_values, other.asset_values);
    }

    /// All path values were computed independently from integer PCG XSL-RR
    /// transitions, reflected Box–Muller pairs and the GBM recurrence. Quantize
    /// asset levels at 1e-8 to accommodate platform transcendental rounding.
    #[test]
    fn merton_seeded_paths_match_pcg_reference() {
        let gbm = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        for (paths, steps, horizon, seed, antithetic, expected) in [
            (8, 12, 1.0, 7, true, 0x26a12bf8b0fa08ca_u64),
            (5, 6, 2.0, 11, false, 0xc1d43aa6985792d5_u64),
        ] {
            let sample = gbm
                .simulate_paths(paths, steps, horizon, seed, antithetic)
                .unwrap();
            let digest =
                sample
                    .asset_values
                    .iter()
                    .fold(0xcbf2_9ce4_8422_2325_u64, |hash, value| {
                        (hash ^ (value * 1e8).round() as u64).wrapping_mul(0x0000_0100_0000_01b3)
                    });
            assert_eq!(digest, expected);
        }
    }

    #[test]
    fn simulate_paths_rejects_degenerate_grid() {
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        assert!(m.simulate_paths(10, 0, 5.0, 42, false).is_err());
        assert!(m.simulate_paths(10, 60, 0.0, 42, false).is_err());
    }

    #[test]
    fn simulate_paths_rejects_sizes_that_overflow_or_cannot_be_allocated() {
        use finstack_quant_core::ErrorKind;
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        // The last pair fits in usize but not in memory (more than isize::MAX bytes).
        for (paths, steps) in [(1, usize::MAX), (usize::MAX, 4), (usize::MAX / 16, 1)] {
            let error = m
                .simulate_paths(paths, steps, 1.0, 42, false)
                .expect_err("oversized request");
            assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
        }
    }

    // Monte Carlo path simulation tests

    #[test]
    fn simulate_paths_deterministic_with_seed() {
        let m = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
        let paths1 = m.simulate_paths(10, 60, 5.0, 42, false).expect("paths");
        let paths2 = m.simulate_paths(10, 60, 5.0, 42, false).expect("paths");
        assert_eq!(
            paths1.path(0),
            paths2.path(0),
            "Same seed should give same paths"
        );
    }

    #[test]
    fn simulate_paths_gbm_mean_converges() {
        let m = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
        let paths = m.simulate_paths(50_000, 60, 5.0, 42, true).expect("paths");
        let mean_terminal: f64 = paths
            .iter_paths()
            .map(|p| *p.last().expect("non-empty"))
            .sum::<f64>()
            / paths.num_paths as f64;
        let expected = 100.0 * (0.05_f64 * 5.0).exp();
        let rel_error = (mean_terminal - expected).abs() / expected;
        assert!(
            rel_error < 0.02,
            "Mean terminal should converge to E[V(T)] = V\u{2080}\u{00d7}e^(rT) = {expected}, got {mean_terminal}, rel_err={rel_error}"
        );
    }

    #[test]
    fn simulate_paths_correct_dimensions() {
        let m = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
        let paths = m.simulate_paths(100, 60, 5.0, 42, false).expect("paths");
        assert_eq!(paths.num_paths, 100);
        assert_eq!(paths.num_steps, 60);
        assert_eq!(paths.times.len(), 61); // includes t=0
        assert_eq!(paths.asset_values.len(), 100 * 61);
        assert_eq!(paths.values_per_path(), 61);
        assert!(
            (paths.times[0] - 0.0).abs() < 1e-10,
            "First time should be 0"
        );
        assert!(
            (paths.times[60] - 5.0).abs() < 1e-10,
            "Last time should be horizon"
        );
        assert!(
            (paths.get(0, 0).expect("path value") - 100.0).abs() < 1e-10,
            "Should start at V\u{2080}"
        );
    }

    #[test]
    fn jump_diffusion_produces_different_paths() {
        let m_gbm = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
        let m_jd = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            Some(0.0),
            Some(MertonBarrierType::Terminal),
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: 0.5,
                jump_mean: -0.05,
                jump_vol: 0.10,
            }),
        )
        .expect("valid");
        let paths_gbm = m_gbm
            .simulate_paths(100, 60, 5.0, 42, false)
            .expect("paths");
        let paths_jd = m_jd.simulate_paths(100, 60, 5.0, 42, false).expect("paths");
        // JD paths should differ from GBM (different drift compensation + jumps)
        let gbm_terminal: f64 = paths_gbm
            .iter_paths()
            .map(|p| *p.last().expect("non-empty"))
            .sum::<f64>();
        let jd_terminal: f64 = paths_jd
            .iter_paths()
            .map(|p| *p.last().expect("non-empty"))
            .sum::<f64>();
        assert!(
            (gbm_terminal - jd_terminal).abs() > 1.0,
            "JD should produce different terminal values"
        );
    }

    /// Jump-diffusion martingale check : the compensated
    /// drift uses kappa = E[e^J] - 1 = exp(mu_J + sigma_J^2/2) - 1, so the
    /// simulated jump multiplier must be e^J with J ~ N(mu_J, sigma_J^2)
    /// (mean exp(mu_J + sigma_J^2/2)). With that pairing,
    /// E[V(T)] = V0 * e^{(r-q)T} holds exactly.
    #[test]
    fn simulate_paths_jump_diffusion_mean_converges() {
        let m = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            Some(0.0),
            Some(MertonBarrierType::Terminal),
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: 0.5,
                jump_mean: -0.05,
                jump_vol: 0.10,
            }),
        )
        .expect("valid");
        let paths = m.simulate_paths(50_000, 60, 5.0, 42, true).expect("paths");
        let mean_terminal: f64 = paths
            .iter_paths()
            .map(|p| *p.last().expect("non-empty"))
            .sum::<f64>()
            / paths.num_paths as f64;
        let expected = 100.0 * (0.05_f64 * 5.0).exp();
        let rel_error = (mean_terminal - expected).abs() / expected;
        assert!(
            rel_error < 0.02,
            "JD mean terminal should converge to E[V(T)] = V0*e^(rT) = {expected}, \
                 got {mean_terminal}, rel_err={rel_error}"
        );
    }
}
