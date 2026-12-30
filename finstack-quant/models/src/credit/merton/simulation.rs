use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::random::{Pcg64Rng, poisson_quantile};
use finstack_quant_core::{Error, Result};

use super::MertonModel;

/// Results from Monte Carlo path simulation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSimulatedPaths {
    times: Vec<f64>,
    asset_values: Vec<f64>,
    num_paths: usize,
    num_steps: usize,
}

fn validate_grid(times: &[f64]) -> Result<()> {
    if times.len() < 2
        || times.first() != Some(&0.0)
        || times.windows(2).any(|p| !p[1].is_finite() || p[1] <= p[0])
    {
        return Err(Error::Validation(
            "Merton time grid requires distinct increasing finite knots from zero".into(),
        ));
    }
    Ok(())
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
        validate_grid(&raw.times)?;
        if raw.asset_values.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(Error::Validation(
                "Merton path assets must be positive and finite".into(),
            ));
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

    /// Cross-sectional statistics of the asset value at every grid time.
    ///
    /// One row per time over all paths, factor `asset_value`, with the
    /// columns and running semantics of
    /// [`crate::monte_carlo::simulate::path_statistics`]; the last row's
    /// `mean` is the mean terminal asset value.
    ///
    /// # Arguments
    ///
    /// * `quantiles` - Probabilities in `[0, 1]` of the cross-sectional
    ///   quantiles to add, each as a column `q` plus its percentage
    ///   (`0.25` gives `q25`). May be empty.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a quantile outside `[0, 1]` or repeated.
    pub fn statistics(
        &self,
        quantiles: &[f64],
    ) -> Result<finstack_quant_core::table::TableEnvelope> {
        crate::monte_carlo::simulate::path_statistics(
            &crate::monte_carlo::simulate::PathGrid {
                values: &self.asset_values,
                observed: None,
                paths: self.num_paths,
                times: &self.times,
                factor_names: &["asset_value".to_string()],
            },
            quantiles,
        )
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
    /// ([`Pcg64Rng`]) seeded by `seed`. Replay requires the same model,
    /// arguments, generator and numerical build. Zero intensity or
    /// identically zero log marks consume no jump draws.
    /// Only paired paths share jump draws. An unpaired base path consumes
    /// marks for its own Poisson count, including the last path of an odd batch.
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
    /// cannot be allocated within the 512,000,000-byte workspace limit.
    /// An unresolved Poisson quantile, unrepresentable log drift, time step
    /// or positive asset value also fails.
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
        let jump_params = self.active_jumps();
        let jump_steps = if jump_params.is_some() { num_steps } else { 0 };
        // Price storage, grid, shared diffusion draws and jump headers coexist.
        // Debit the random-size marks from the remaining budget as counts arrive.
        let storage_error = || {
            Error::Validation(format!(
                "Merton simulation exceeds the {MAX_WORKSPACE_BYTES}-byte storage limit"
            ))
        };
        let mark_budget = total_values
            .checked_add(values_per_path)
            .and_then(|n| n.checked_add(num_steps))
            .and_then(|n| n.checked_mul(size_of::<f64>()))
            .and_then(|n| n.checked_add(jump_steps.checked_mul(size_of::<StepJumpData>())?))
            .and_then(|n| MAX_WORKSPACE_BYTES.checked_sub(n))
            .ok_or_else(storage_error)?
            / size_of::<f64>();
        let dt = horizon / num_steps as f64;
        let drift_per_step = self.log_drift(self.risk_free_rate)? * dt;
        let diffusion = self.asset_vol * dt.sqrt();
        if dt == 0.0 || !drift_per_step.is_finite() || !diffusion.is_finite() {
            return Err(Error::Validation(
                "Merton simulation step is not representable".into(),
            ));
        }
        let mut all_paths: Vec<f64> = reserve_values(total_values)?;
        let mut times: Vec<f64> = reserve_values(values_per_path)?;
        let mut normals: Vec<f64> = reserve_values(num_steps)?;
        normals.resize(num_steps, 0.0);
        let mut rng = Pcg64Rng::new(seed, 0);

        times.extend((0..num_steps).map(|i| i as f64 * dt));
        times.push(horizon);
        validate_grid(&times)?;

        let v0 = self.asset_value;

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
                        all_paths.push(checked_asset(v_base)?);
                    }
                    if all_paths.len() / values_per_path < num_paths {
                        let mut v_anti = v0;
                        all_paths.push(v0);
                        for &anti_mult in &normals {
                            v_anti *= anti_mult;
                            all_paths.push(checked_asset(v_anti)?);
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
                        )?;
                        if all_paths.len() / values_per_path < num_paths {
                            push_path(
                                &mut all_paths,
                                v0,
                                &normals,
                                None,
                                None,
                                (drift_per_step, diffusion),
                                true,
                            )?;
                        }
                    } else {
                        let mut v = v0;
                        all_paths.push(v0);
                        for _ in 0..num_steps {
                            let z = rng.normal(0.0, 1.0)?;
                            v *= (drift_per_step + diffusion * z).exp();
                            all_paths.push(checked_asset(v)?);
                        }
                    }
                }
            }
        } else if let Some((lambda, _, _)) = jump_params {
            let lambda_dt = lambda * dt;
            for _ in 0..n_base {
                for z in &mut normals {
                    *z = rng.normal(0.0, 1.0)?;
                }

                // The last base path in an odd batch also has no mirror.
                let paired = gen_antithetic && num_paths - all_paths.len() / values_per_path >= 2;
                let mut jump_data = Vec::new();
                jump_data
                    .try_reserve_exact(num_steps)
                    .map_err(|_| storage_error())?;
                let mut remaining_marks = mark_budget;
                for _ in 0..num_steps {
                    let u = rng.uniform();
                    let base_count = usize::try_from(poisson_quantile(lambda_dt, u)?)
                        .map_err(|_| storage_error())?;
                    let anti_count = if paired {
                        let opposite = (1.0 - u).min(1.0 - f64::EPSILON);
                        usize::try_from(poisson_quantile(lambda_dt, opposite)?)
                            .map_err(|_| storage_error())?
                    } else {
                        0
                    };
                    let max_count = base_count.max(anti_count);
                    remaining_marks = remaining_marks
                        .checked_sub(max_count)
                        .ok_or_else(storage_error)?;
                    let mut jump_normals = reserve_values(max_count)?;
                    for _ in 0..max_count {
                        jump_normals.push(rng.normal(0.0, 1.0)?);
                    }
                    jump_data.push(StepJumpData {
                        base_count,
                        anti_count,
                        jump_normals,
                    });
                }

                push_path(
                    &mut all_paths,
                    v0,
                    &normals,
                    Some(&jump_data),
                    jump_params,
                    (drift_per_step, diffusion),
                    false,
                )?;
                if paired {
                    push_path(
                        &mut all_paths,
                        v0,
                        &normals,
                        Some(&jump_data),
                        jump_params,
                        (drift_per_step, diffusion),
                        true,
                    )?;
                }
            }
        }

        if all_paths.len() != total_values {
            return Err(Error::Internal("incomplete Merton path batch".into()));
        }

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
) -> Result<()> {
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

        all_paths.push(checked_asset(v)?);
    }
    Ok(())
}

#[inline]
fn checked_asset(value: f64) -> Result<f64> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(Error::Validation(
            "Merton asset path value is not representable".into(),
        ))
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

    /// Two fixed paths, 100 -> 110 and 100 -> 90: the terminal mean is 100,
    /// the terminal median 100 and nothing goes below zero.
    #[test]
    fn statistics_summarize_asset_values_by_time() {
        use finstack_quant_core::table::TableColumnData;
        let paths: super::SimulatedPaths = serde_json::from_value(serde_json::json!({
            "times": [0.0, 1.0],
            "asset_values": [100.0, 110.0, 100.0, 90.0],
            "num_paths": 2,
            "num_steps": 1
        }))
        .expect("paths");
        let table = paths.statistics(&[0.5]).expect("statistics");
        let column = |name: &str| table.column(name).expect(name).data.clone();
        assert_eq!(
            column("factor"),
            TableColumnData::String(vec!["asset_value".into(), "asset_value".into()])
        );
        assert_eq!(
            column("mean"),
            TableColumnData::NullableFloat64(vec![Some(100.0), Some(100.0)])
        );
        assert_eq!(
            column("q50"),
            TableColumnData::NullableFloat64(vec![Some(100.0), Some(100.0)])
        );
        assert_eq!(
            column("min_to_date"),
            TableColumnData::NullableFloat64(vec![Some(100.0), Some(90.0)])
        );
    }

    #[test]
    fn simulate_paths_is_reproducible_per_seed() {
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        let a = m.simulate_paths(8, 12, 1.0, 7, true).unwrap();
        let b = m.simulate_paths(8, 12, 1.0, 7, true).unwrap();
        assert_eq!(a.asset_values, b.asset_values);
        let other = m.simulate_paths(8, 12, 1.0, 8, true).unwrap();
        assert_ne!(a.asset_values, other.asset_values);
    }

    // Offline NumPy PCG64 (raw seed, stream 0), Box–Muller normals and
    // closed-form GBM levels at each grid time. The absolute tolerance covers
    // binary64 differences between cumulative logs and stepwise products.
    fn assert_asset_paths(sample: &super::SimulatedPaths, csv: &str) {
        assert_eq!(sample.num_paths, csv.lines().count());
        for (path, row) in csv.lines().enumerate() {
            let actual = sample.path(path).expect("simulated path");
            assert_eq!(actual.len(), row.split(',').count());
            for (step, (value, field)) in actual.iter().zip(row.split(',')).enumerate() {
                let expected = field.parse::<f64>().expect("asset level");
                assert!(
                    (value - expected).abs() < 1e-11,
                    "path {path}, step {step}: {value} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn merton_seeded_paths_match_pcg_reference() {
        let gbm = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        for (paths, steps, horizon, seed, antithetic, expected) in [
            (8, 12, 1.0, 7, true, include_str!("tests/paired_paths.csv")),
            (5, 6, 2.0, 11, false, include_str!("tests/single_paths.csv")),
        ] {
            let sample = gbm
                .simulate_paths(paths, steps, horizon, seed, antithetic)
                .unwrap();
            assert_asset_paths(&sample, expected);
        }
    }

    #[test]
    fn simulation_checks_output_size_and_grid_resolution() {
        let model = MertonModel::new(100.0, 0.2, 80.0, 0.04, None, None, None).unwrap();
        assert!(
            model
                .simulate_paths(1, 4, f64::from_bits(3), 1, false)
                .is_err()
        );
        assert!(model.simulate_paths(32_000_000, 1, 1.0, 1, true).is_err());
        let mut wire =
            serde_json::to_value(model.simulate_paths(2, 2, 1.0, 1, false).unwrap()).unwrap();
        wire["times"][1] = serde_json::json!(1.0);
        assert!(serde_json::from_value::<super::SimulatedPaths>(wire.clone()).is_err());
        wire["times"][1] = serde_json::json!(0.5);
        wire["asset_values"][2] = serde_json::json!(0.0);
        assert!(serde_json::from_value::<super::SimulatedPaths>(wire).is_err());
    }

    #[test]
    fn inactive_jumps_are_exactly_gbm_without_consuming_jump_draws() {
        let gbm = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        for (jump_intensity, jump_mean, jump_vol) in [(0.0, 1000.0, 1e200), (1e100, 0.0, 0.0)] {
            let jump = MertonModel::new(
                100.0,
                0.25,
                80.0,
                0.04,
                None,
                None,
                Some(AssetDynamics::JumpDiffusion {
                    jump_intensity,
                    jump_mean,
                    jump_vol,
                }),
            )
            .unwrap();
            // Standard normal CDF at the terminal log-distance for each drift.
            for model in [&gbm, &jump] {
                assert!(
                    (model.default_probability(1.0).unwrap() - 0.176_814_241_601_182_14).abs()
                        < 1e-12
                );
                assert!(
                    (model.default_probability_with_drift(0.1, 1.0).unwrap()
                        - 0.121_489_280_012_978_58)
                        .abs()
                        < 1e-12
                );
            }
            for (paired, expected) in [
                (false, include_str!("tests/inactive_single_paths.csv")),
                (true, include_str!("tests/inactive_paired_paths.csv")),
            ] {
                let sample = jump.simulate_paths(8, 12, 1.0, 42, paired).unwrap();
                assert_asset_paths(&sample, expected);
                assert_eq!(
                    sample.asset_values,
                    gbm.simulate_paths(8, 12, 1.0, 42, paired)
                        .unwrap()
                        .asset_values
                );
            }
        }
    }

    #[test]
    fn active_jumps_check_term_and_mark_storage_before_allocation() {
        let model = MertonModel::new(
            100.0,
            0.2,
            80.0,
            0.0,
            None,
            None,
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: 1e8,
                jump_mean: 1e-9,
                jump_vol: 0.0,
            }),
        )
        .unwrap();
        assert!(model.default_probability(1.0).is_err());
        assert!(model.simulate_paths(2, 1, 1.0, 7, true).is_err());
    }

    #[test]
    fn nonrepresentable_jump_drift_and_path_values_are_errors() {
        let jump = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            None,
            None,
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: 1.0,
                jump_mean: 1000.0,
                jump_vol: 0.0,
            }),
        )
        .unwrap();
        assert!(jump.default_probability(1.0).is_err());
        assert!(jump.distance_to_default(1.0).is_err());
        assert!(jump.simulate_paths(2, 1, 1.0, 42, true).is_err());
        for rate in [-1000.0, 1000.0] {
            let gbm = MertonModel::new(100.0, 0.25, 80.0, rate, None, None, None).unwrap();
            for paired in [false, true] {
                assert!(gbm.simulate_paths(2, 1, 1.0, 42, paired).is_err());
            }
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
        let mean_terminal = finstack_quant_core::math::stats::mean(&paths.terminal_values())
            .unwrap()
            .expect("nonempty terminal sample");
        let expected = 128.40254166877415; // Five-year forward, compounded continuously at 5%.
        let rel_error = (mean_terminal - expected).abs() / expected;
        assert!(
            rel_error < 0.02,
            "Mean terminal should converge to E[V(T)] = V\u{2080}\u{00d7}e^(rT) = {expected}, got {mean_terminal}, rel_err={rel_error}"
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
        assert_eq!(paths_gbm.num_paths, 100);
        assert_eq!(paths_gbm.num_steps, 60);
        assert_eq!(paths_gbm.times.len(), 61); // includes t=0
        assert_eq!(paths_gbm.asset_values.len(), 6100);
        assert_eq!(paths_gbm.values_per_path(), 61);
        assert!(
            (paths_gbm.times[0] - 0.0).abs() < 1e-10,
            "First time should be 0"
        );
        assert!(
            (paths_gbm.times[60] - 5.0).abs() < 1e-10,
            "Last time should be horizon"
        );
        assert!(
            (paths_gbm.get(0, 0).expect("path value") - 100.0).abs() < 1e-10,
            "Should start at V\u{2080}"
        );

        let paths_jd = m_jd.simulate_paths(100, 60, 5.0, 42, false).expect("paths");
        // NumPy PCG64 and a 60-digit Decimal Poisson CDF table give 2, 1,
        // 2 jumps for three unpaired paths and 2, 2, 1 for one pair plus
        // one unpaired path. Log-space controls allow for per-step rounding.
        assert!((paths_gbm.get(0, 60).unwrap() - 109.411_829_901_105_22).abs() < 1e-11);
        assert!((paths_jd.get(0, 60).unwrap() - 134.193_891_960_541_32).abs() < 1e-11);
        assert!((paths_jd.get(1, 60).unwrap() - 203.255_723_625_442_73).abs() < 1e-11);
        assert!((paths_jd.get(2, 60).unwrap() - 69.643_439_280_400_02).abs() < 1e-11);
        let odd = m_jd.simulate_paths(3, 60, 5.0, 42, true).unwrap();
        assert!((odd.get(0, 60).unwrap() - 134.193_891_960_541_32).abs() < 1e-11);
        assert!((odd.get(1, 60).unwrap() - 125.774_804_838_817_13).abs() < 1e-11);
        assert!((odd.get(2, 60).unwrap() - 252.481_646_664_381_3).abs() < 1e-11);
        assert_ne!(paths_gbm.terminal_values(), paths_jd.terminal_values());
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
        let mean_terminal = finstack_quant_core::math::stats::mean(&paths.terminal_values())
            .unwrap()
            .expect("nonempty terminal sample");
        let expected = 128.40254166877415; // Five-year forward, compounded continuously at 5%.
        let rel_error = (mean_terminal - expected).abs() / expected;
        assert!(
            rel_error < 0.02,
            "JD mean terminal should converge to E[V(T)] = V0*e^(rT) = {expected}, \
                 got {mean_terminal}, rel_err={rel_error}"
        );
    }
}
