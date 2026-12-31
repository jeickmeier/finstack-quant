use finstack_quant_core::math::random::{Pcg64Rng, poisson_quantile};
use finstack_quant_core::math::{MAX_WORKSPACE_BYTES, scale_mul_exp, time_grid::TimeGrid};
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
    /// PCG seed used by the simulation.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// PCG stream identifier.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub stream: u64,
    /// Whether rows form consecutive antithetic pairs.
    pub antithetic: bool,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSimulatedPaths {
    times: Vec<f64>,
    asset_values: Vec<f64>,
    num_paths: usize,
    num_steps: usize,
    /// PCG seed used by the simulation.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    seed: u64,
    /// PCG stream identifier.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    stream: u64,
    /// Whether rows form consecutive antithetic pairs.
    antithetic: bool,
}

fn checked_size(paths: usize, steps: usize, antithetic: bool) -> Result<usize> {
    if paths == 0 || steps == 0 || (antithetic && !paths.is_multiple_of(2)) {
        return Err(Error::Validation("Merton simulation requires positive path and step counts and complete antithetic pairs".into()));
    }
    let storage_error = || {
        Error::Validation(format!(
            "Merton simulation exceeds the {MAX_WORKSPACE_BYTES}-byte storage limit"
        ))
    };
    let width = steps
        .checked_add(1)
        .ok_or_else(|| Error::Validation("Merton num_steps + 1 overflows the path width".into()))?;
    let total = paths.checked_mul(width).ok_or_else(|| {
        Error::Validation("Merton path count times width overflows the asset array size".into())
    })?;
    // One flat path array plus canonical knot and width arrays.
    if total > 64_000_000
        || total
            .checked_add(width)
            .and_then(|n| n.checked_add(steps))
            .is_none_or(|n| n > MAX_WORKSPACE_BYTES / std::mem::size_of::<f64>())
    {
        return Err(storage_error());
    }
    Ok(total)
}

impl TryFrom<RawSimulatedPaths> for SimulatedPaths {
    type Error = Error;

    fn try_from(raw: RawSimulatedPaths) -> Result<Self> {
        let expected_values = checked_size(raw.num_paths, raw.num_steps, raw.antithetic)?;
        let per_path = raw.num_steps + 1;
        if raw.times.len() != per_path {
            return Err(Error::Validation(format!(
                "SimulatedPaths times length ({}) must equal num_steps + 1 ({per_path})",
                raw.times.len()
            )));
        }
        if raw.asset_values.len() != expected_values {
            return Err(Error::Validation(format!(
                "SimulatedPaths asset_values length ({}) must equal num_paths * (num_steps + 1) ({expected_values})",
                raw.asset_values.len()
            )));
        }
        let grid = TimeGrid::uniform(raw.times[raw.num_steps], raw.num_steps)?;
        if grid.get_times() != raw.times.as_slice()
            || raw.asset_values.chunks_exact(per_path).any(|row| {
                row[0].partial_cmp(&raw.asset_values[0]) != Some(std::cmp::Ordering::Equal)
            })
        {
            return Err(Error::Validation(
                "Merton paths require a canonical uniform time grid and common initial asset"
                    .into(),
            ));
        }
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
            seed: raw.seed,
            stream: raw.stream,
            antithetic: raw.antithetic,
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

impl MertonModel {
    /// Simulate risk-neutral asset knots in path-group and interval order.
    ///
    /// These observations do not monitor a barrier or classify default.
    /// Active jumps use a Poisson count and one conditional Gaussian aggregate.
    /// Paired paths negate both normals and reflect the count uniform on the
    /// 53-bit PCG grid. Barrier monitoring and settlement belong to the product.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Positive number of physical paths. With
    ///   `antithetic` set, each path is paired with its sign-flipped twin
    /// * `num_steps` - Number of equally spaced time steps per path; must be
    ///   at least 1, and each path stores `num_steps + 1` values
    /// * `horizon` - Time horizon T in years spanned by the grid; must be
    ///   finite and strictly positive
    /// * `seed` - PCG64 seed for the standard normal (and, under
    ///   `JumpDiffusion`, uniform) draws; equal seeds reproduce equal paths
    /// * `stream` - PCG64 sequence selector, held fixed for replay.
    /// * `antithetic` - Pair successive rows, requiring an even path count.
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
        stream: u64,
        antithetic: bool,
    ) -> Result<SimulatedPaths> {
        if matches!(self.dynamics, super::AssetDynamics::CreditGrades { .. }) {
            return Err(Error::Validation(
                "CreditGrades has no asset path simulation".into(),
            ));
        }
        let total = checked_size(num_paths, num_steps, antithetic)?;
        let grid = TimeGrid::uniform(horizon, num_steps)
            .map_err(|err| Error::Validation(format!("Merton time grid: {err}")))?;
        let jumps = self.active_jumps().map(|(intensity, mean, vol)| {
            (intensity, mean, vol, (mean + 0.5 * vol * vol).exp_m1())
        });
        let drift = self.log_drift(self.risk_free_rate)?;
        let mut rng = Pcg64Rng::new(seed, stream);
        let mut asset_values = Vec::new();
        asset_values
            .try_reserve_exact(total)
            .map_err(|_| Error::Validation("Merton path allocation failed".into()))?;
        asset_values.resize(total, self.asset_value);
        let stride = num_steps + 1;
        let group_size = if antithetic { 2 * stride } else { stride };
        for group in asset_values.chunks_exact_mut(group_size) {
            for (i, &dt) in grid.get_dts().iter().enumerate() {
                let normal = rng.normal(0.0, 1.0)?;
                let shock = (self.asset_vol * dt.sqrt()) * normal;
                let mut base = drift.mul_add(dt, shock);
                let mut partner = drift.mul_add(dt, -shock);
                if let Some((intensity, mean, vol, kappa)) = jumps {
                    let theta = intensity * dt;
                    if !theta.is_finite() || theta <= 0.0 {
                        return Err(Error::Computation(
                            "unrepresentable interval jump intensity".into(),
                        ));
                    }
                    let compensation = theta * kappa;
                    if !compensation.is_finite() {
                        return Err(Error::Validation(
                            "Merton compensated log drift is not representable".into(),
                        ));
                    }
                    base -= compensation;
                    partner -= compensation;
                    let u = rng.uniform();
                    let count = poisson_quantile(theta, u)?;
                    let opposite = if antithetic {
                        poisson_quantile(theta, 1.0_f64.next_down() - u)?
                    } else {
                        0
                    };
                    let mark = if vol > 0.0 && (count > 0 || opposite > 0) {
                        rng.normal(0.0, 1.0)?
                    } else {
                        0.0
                    };
                    let aggregate = |n: u64, z: f64| {
                        let n = n as f64;
                        n.mul_add(mean, (n.sqrt() * vol) * z)
                    };
                    base += aggregate(count, mark);
                    partner += aggregate(opposite, -mark);
                }
                group[i + 1] = scale_mul_exp(group[i], base)?;
                if antithetic {
                    group[stride + i + 1] = scale_mul_exp(group[stride + i], partner)?;
                }
            }
        }
        Ok(SimulatedPaths {
            times: grid.get_times().to_vec(),
            asset_values,
            num_paths,
            num_steps,
            seed,
            stream,
            antithetic,
        })
    }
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
            "num_steps": 1, "seed":"7","stream":"0","antithetic":false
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
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        let a = m.simulate_paths(8, 12, 1.0, 7, 0, true).unwrap();
        let b = m.simulate_paths(8, 12, 1.0, 7, 0, true).unwrap();
        assert_eq!(a.asset_values, b.asset_values);
        let other = m.simulate_paths(8, 12, 1.0, 8, 0, true).unwrap();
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
        let gbm = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        for (paths, steps, horizon, seed, antithetic, expected) in [
            (8, 12, 1.0, 7, true, include_str!("tests/paired_paths.csv")),
            (5, 6, 2.0, 11, false, include_str!("tests/single_paths.csv")),
        ] {
            let sample = gbm
                .simulate_paths(paths, steps, horizon, seed, 0, antithetic)
                .unwrap();
            assert_asset_paths(&sample, expected);
        }
    }

    #[test]
    fn simulation_checks_output_size_and_grid_resolution() {
        let model = MertonModel::new(
            100.0,
            0.2,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        assert!(
            model
                .simulate_paths(1, 4, f64::from_bits(3), 1, 0, false)
                .is_err()
        );
        assert!(
            model
                .simulate_paths(32_000_000, 1, 1.0, 1, 0, true)
                .is_err()
        );
        let mut wire =
            serde_json::to_value(model.simulate_paths(2, 2, 1.0, 1, 0, false).unwrap()).unwrap();
        wire["times"][1] = serde_json::json!(1.0);
        assert!(serde_json::from_value::<super::SimulatedPaths>(wire.clone()).is_err());
        wire["times"][1] = serde_json::json!(0.5);
        wire["asset_values"][2] = serde_json::json!(0.0);
        assert!(serde_json::from_value::<super::SimulatedPaths>(wire).is_err());
    }

    #[test]
    fn paths_restore_only_shared_initial_values_and_exact_replay_controls() {
        let wire = serde_json::json!({
            "times":[0.0,0.5,1.0], "asset_values":[100.0,110.0,105.0,100.0,92.0,94.0],
            "num_paths":2,"num_steps":2, "seed":"18446744073709551615", "stream":"9007199254740993",
            "antithetic":true
        });
        let paths: super::SimulatedPaths = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(paths.seed, u64::MAX);
        assert_eq!(paths.stream, 9_007_199_254_740_993);
        assert_eq!(serde_json::to_value(paths).unwrap(), wire);
        let mut inconsistent = wire.clone();
        inconsistent["asset_values"][3] = serde_json::json!(102.0);
        assert!(serde_json::from_value::<super::SimulatedPaths>(inconsistent).is_err());
        let mut nonuniform = wire.clone();
        nonuniform["times"][1] = serde_json::json!(0.4);
        assert!(serde_json::from_value::<super::SimulatedPaths>(nonuniform).is_err());
        let mut missing = wire;
        missing.as_object_mut().unwrap().remove("stream");
        assert!(serde_json::from_value::<super::SimulatedPaths>(missing).is_err());
    }

    #[test]
    fn inactive_jumps_are_exactly_gbm_without_consuming_jump_draws() {
        let gbm = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        for (jump_intensity, jump_mean, jump_vol) in [(0.0, 1000.0, 1e200), (1e100, 0.0, 0.0)] {
            let jump = MertonModel::new(
                100.0,
                0.25,
                80.0,
                0.04,
                0.0,
                crate::credit::MertonBarrierType::Terminal,
                AssetDynamics::JumpDiffusion {
                    jump_intensity,
                    jump_mean,
                    jump_vol,
                    omitted_mass_budget: 1e-16,
                    max_terms: 1_000_000,
                },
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
                let sample = jump.simulate_paths(8, 12, 1.0, 42, 0, paired).unwrap();
                assert_asset_paths(&sample, expected);
                assert_eq!(
                    sample.asset_values,
                    gbm.simulate_paths(8, 12, 1.0, 42, 0, paired)
                        .unwrap()
                        .asset_values
                );
            }
        }
    }

    #[test]
    fn analytic_term_limit_is_independent_of_aggregate_jump_storage() {
        let model = MertonModel::new(
            100.0,
            0.2,
            80.0,
            0.0,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 1e8,
                jump_mean: 1e-9,
                jump_vol: 0.0,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
        )
        .unwrap();
        assert!(model.default_probability(1.0).is_err());
        assert!(model.simulate_paths(2, 1, 1.0, 7, 0, true).is_ok());
    }

    #[test]
    fn nonrepresentable_jump_drift_and_path_values_are_errors() {
        let jump = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 1.0,
                jump_mean: 1000.0,
                jump_vol: 0.0,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
        )
        .unwrap();
        assert!(jump.default_probability(1.0).is_err());
        assert!(jump.distance_to_default(1.0).is_err());
        assert!(jump.simulate_paths(2, 1, 1.0, 42, 0, true).is_err());
        for rate in [-1000.0, 1000.0] {
            let gbm = MertonModel::new(
                100.0,
                0.25,
                80.0,
                rate,
                0.0,
                crate::credit::MertonBarrierType::Terminal,
                crate::credit::AssetDynamics::GeometricBrownian,
            )
            .unwrap();
            for paired in [false, true] {
                assert!(gbm.simulate_paths(2, 1, 1.0, 42, 0, paired).is_err());
            }
        }
    }

    #[test]
    fn simulate_paths_rejects_degenerate_grid() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        assert!(m.simulate_paths(10, 0, 5.0, 42, 0, false).is_err());
        assert!(m.simulate_paths(10, 60, 0.0, 42, 0, false).is_err());
    }

    #[test]
    fn simulate_paths_rejects_sizes_that_overflow_or_cannot_be_allocated() {
        use finstack_quant_core::ErrorKind;
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        // The last pair fits in usize but not in memory (more than isize::MAX bytes).
        for (paths, steps) in [(1, usize::MAX), (usize::MAX, 4), (usize::MAX / 16, 1)] {
            let error = m
                .simulate_paths(paths, steps, 1.0, 42, 0, false)
                .expect_err("oversized request");
            assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
        }
    }

    // Monte Carlo path simulation tests

    #[test]
    fn simulate_paths_deterministic_with_seed() {
        let m = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let paths1 = m.simulate_paths(10, 60, 5.0, 42, 0, false).expect("paths");
        let paths2 = m.simulate_paths(10, 60, 5.0, 42, 0, false).expect("paths");
        assert_eq!(
            paths1.path(0),
            paths2.path(0),
            "Same seed should give same paths"
        );
    }

    #[test]
    fn simulate_paths_gbm_mean_converges() {
        let m = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let paths = m
            .simulate_paths(50_000, 60, 5.0, 42, 0, true)
            .expect("paths");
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
        let m_gbm = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let m_jd = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 0.5,
                jump_mean: -0.05,
                jump_vol: 0.10,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
        )
        .expect("valid");
        let paths_gbm = m_gbm
            .simulate_paths(100, 60, 5.0, 42, 0, false)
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

        let paths_jd = m_jd
            .simulate_paths(100, 60, 5.0, 42, 0, false)
            .expect("paths");
        assert!((paths_gbm.get(0, 60).unwrap() - 109.411_829_901_105_22).abs() < 1e-11);
        assert!(m_jd.simulate_paths(3, 60, 5.0, 42, 0, true).is_err());
        // CREDIT-04 aggregate draw order. Independent NumPy PCG64 state
        // (seed 42, stream 7), Box-Muller and an 80-digit Decimal Poisson
        // CDF table give counts 2 and 3 over the single five-year interval.
        let paired = m_jd.simulate_paths(2, 1, 5.0, 42, 7, true).unwrap();
        assert!((paired.get(0, 1).unwrap() - 80.006_847_909_013_06).abs() < 1e-11);
        assert!((paired.get(1, 1).unwrap() - 166.026_496_574_260_97).abs() < 1e-11);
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
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 0.5,
                jump_mean: -0.05,
                jump_vol: 0.10,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
        )
        .expect("valid");
        let paths = m
            .simulate_paths(50_000, 60, 5.0, 42, 0, true)
            .expect("paths");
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
