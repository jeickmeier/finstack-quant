//! Captured-path data structures for Monte Carlo diagnostics.
//!
//! These types store the optional path data produced by
//! [`crate::monte_carlo::engine::McEngine::price_with_capture`]. They are intended for
//! visualization, debugging, and downstream analysis rather than for the
//! performance-critical inner simulation loop.
//!
//! # Conventions
//!
//! - `time` values are year fractions.
//! - `final_value` and per-point `payoff_value` are in the same numeric units as
//!   the priced payoff amount.
//! - Captured datasets may contain every path or only a sampled subset.

use std::collections::BTreeMap;

use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// A single captured point along a Monte Carlo path.
///
/// Captures the process state at a specific time step and, optionally, a
/// payoff snapshot.
///
/// # State Vector Layout
///
/// The `state` vector contains the raw state variables in process-defined order.
/// Interpret every layout using
/// [`PathDataset::process_params.factor_names`](PathDataset::process_params) or
/// [`PathDataset::state_var_keys`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PathPoint {
    /// Time step index (0 = initial, N = final)
    pub step: usize,
    /// Time in years from valuation date
    pub time: f64,
    /// State variables at this point (spot, variance, rate, etc.)
    /// Positions follow `PathDataset::process_params.factor_names`.
    #[schemars(with = "Vec<f64>")]
    pub state: SmallVec<[f64; 8]>,
    /// Optional payoff snapshot at this point.
    ///
    /// This is populated only when path capture requested payoff snapshots. It
    /// uses the payoff's native amount units and is not additionally discounted
    /// inside `PathPoint`.
    pub payoff_value: Option<f64>,
}

impl PathPoint {
    /// Create a path point with no state entries.
    pub fn new(step: usize, time: f64) -> Self {
        Self {
            step,
            time,
            state: SmallVec::new(),
            payoff_value: None,
        }
    }

    /// Create a path point with an explicit raw state vector.
    pub fn with_state(step: usize, time: f64, state: SmallVec<[f64; 8]>) -> Self {
        Self {
            step,
            time,
            state,
            payoff_value: None,
        }
    }

    /// Store a payoff snapshot for this point.
    pub fn set_payoff(&mut self, value: f64) {
        self.payoff_value = Some(value);
    }
}

/// A complete captured Monte Carlo path.
///
/// Contains all captured points for a single simulated path, plus the final
/// discounted value used in summary statistics.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SimulatedPath {
    /// Path identifier (0-indexed)
    pub path_id: usize,
    /// Time points along the path
    pub points: Vec<PathPoint>,
    /// Final discounted payoff value for this path.
    ///
    /// This is the path-level amount after the engine applies the run's
    /// `discount_factor`.
    pub final_value: f64,
}

impl SimulatedPath {
    /// Create an empty captured path.
    pub fn new(path_id: usize) -> Self {
        Self {
            path_id,
            points: Vec::new(),
            final_value: 0.0,
        }
    }

    /// Create an empty path with preallocated point capacity.
    pub fn with_capacity(path_id: usize, capacity: usize) -> Self {
        Self {
            path_id,
            points: Vec::with_capacity(capacity),
            final_value: 0.0,
        }
    }

    /// Append a captured point to the path.
    pub fn add_point(&mut self, point: PathPoint) {
        self.points.push(point);
    }

    /// Set the final discounted path value.
    pub fn set_final_value(&mut self, value: f64) {
        self.final_value = value;
    }

    /// Return the number of captured points in the path.
    pub fn num_steps(&self) -> usize {
        self.points.len()
    }

    /// Get a point by step index.
    pub fn point(&self, step: usize) -> Option<&PathPoint> {
        self.points.get(step)
    }

    /// Get the initial point.
    pub fn initial_point(&self) -> Option<&PathPoint> {
        self.points.first()
    }
}

/// Records how a captured dataset was selected from the full simulation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PathSamplingMethod {
    /// Every path in the run was captured.
    All,
    /// Exactly the first count physical IDs ranked by seeded integer score.
    RandomSample {
        /// Number of retained paths.
        count: usize,
        /// Seed used by the deterministic sampling rule.
        #[serde(with = "finstack_quant_core::wire::seed")]
        #[schemars(with = "finstack_quant_core::wire::SeedWire")]
        seed: u64,
    },
}

impl std::fmt::Display for PathSamplingMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::All => write!(f, "all"),
            Self::RandomSample { count, seed } => {
                write!(f, "random_sample(n={}, seed={})", count, seed)
            }
        }
    }
}

/// Metadata describing the process behind a captured dataset.
///
/// This structure is typically populated by
/// [`crate::monte_carlo::traits::ProcessMetadata`] implementations and stored in a
/// [`PathDataset`]. It describes how to interpret captured state vectors rather
/// than how to price the instrument.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProcessParams {
    /// Process type identifier, such as `"GBM"` or `"Heston"`.
    pub process_type: String,
    /// Process parameters keyed by implementation-defined names such as `r`,
    /// `q`, `sigma`, `kappa`, or `theta`.
    pub parameters: BTreeMap<String, f64>,
    /// Optional row-major `n x n` correlation matrix.
    pub correlation: Option<Vec<f64>>,
    /// Names describing the order of captured state-vector entries.
    pub factor_names: Vec<String>,
}

impl ProcessParams {
    /// Create empty metadata for a process family.
    pub fn new(process_type: impl Into<String>) -> Self {
        Self {
            process_type: process_type.into(),
            parameters: BTreeMap::default(),
            correlation: None,
            factor_names: Vec::new(),
        }
    }

    /// Add a named process parameter.
    pub fn add_param(&mut self, key: impl Into<String>, value: f64) {
        self.parameters.insert(key.into(), value);
    }

    /// Attach a row-major correlation matrix.
    ///
    /// When `factor_names` is also present, its order must match the ordering of
    /// this matrix.
    pub fn with_correlation(mut self, correlation: Vec<f64>) -> Self {
        self.correlation = Some(correlation);
        self
    }

    /// Attach state-vector names in capture order.
    pub fn with_factors(mut self, names: Vec<String>) -> Self {
        self.factor_names = names;
        self
    }

    /// Infer the matrix dimension from `correlation`.
    pub fn dim(&self) -> Option<usize> {
        self.correlation.as_ref().and_then(|corr| {
            let dim = (corr.len() as f64).sqrt().round() as usize;
            if dim * dim == corr.len() {
                Some(dim)
            } else {
                None
            }
        })
    }

    /// Validate metadata consistency for captured-path consumers.
    ///
    /// # Errors
    ///
    /// Returns an error when:
    ///
    /// * `correlation` is present but is not a square matrix
    /// * `correlation` is present but empty
    /// * `factor_names` is present and its length does not match the implied
    ///   correlation dimension
    /// * process parameters or correlation entries are nonfinite
    pub fn validate(&self) -> Result<()> {
        if self
            .parameters
            .values()
            .chain(self.correlation.iter().flatten())
            .any(|x| !x.is_finite())
        {
            return Err(Error::Validation(
                "nonfinite captured process metadata".into(),
            ));
        }
        if let Some(correlation) = &self.correlation {
            let dim = self.dim().ok_or_else(|| {
                Error::Validation(
                    "ProcessParams correlation metadata must be a square matrix".to_string(),
                )
            })?;

            if !self.factor_names.is_empty() && self.factor_names.len() != dim {
                return Err(Error::Validation(format!(
                    "ProcessParams factor_names length {} does not match correlation dimension {}",
                    self.factor_names.len(),
                    dim
                )));
            }

            if correlation.is_empty() {
                return Err(Error::Validation(
                    "ProcessParams correlation metadata cannot be empty".to_string(),
                ));
            }
        }

        Ok(())
    }
}

finstack_quant_core::wire_fields! {
    /// Captured-path collection plus the metadata needed to interpret it.
    ///
    /// The dataset may contain every path or only a deterministic sample of the
    /// full simulation, depending on the value of `sampling_method`.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    pub struct PathDataset {
        /// Captured paths in deterministic order.
        pub paths: Vec<SimulatedPath>,
        /// Total number of paths simulated by the engine.
        pub num_paths_total: usize,
        /// Sampling method used to retain `paths`.
        pub sampling_method: PathSamplingMethod,
        /// Metadata needed to interpret captured state vectors.
        pub process_params: ProcessParams,
    }

    #[serde(remote = "PathDataset")]
    struct PathDatasetWire;
}

impl Serialize for PathDataset {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        PathDatasetWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for PathDataset {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let dataset = PathDatasetWire::deserialize(deserializer)?;
        dataset.validate().map_err(serde::de::Error::custom)?;
        Ok(dataset)
    }
}

impl PathDataset {
    // The engine emits one point per stored knot, including the common
    // initial state. Validate this before a nonfinite snapshot can become null.
    fn validate(&self) -> Result<()> {
        use super::engine::{MAX_NUM_PATHS, PathCaptureConfig};
        self.process_params.validate()?;
        let total = self.num_paths_total;
        let capture = match self.sampling_method {
            PathSamplingMethod::All => PathCaptureConfig::all(),
            PathSamplingMethod::RandomSample { count, seed } => {
                PathCaptureConfig::sample(count, seed)
            }
        };
        if !(2..=MAX_NUM_PATHS).contains(&total)
            || self.paths.len() != capture.retained_count(total)?
            || self.paths.windows(2).any(|p| p[0].path_id >= p[1].path_id)
        {
            return Err(Error::Validation(
                "invalid captured path counts or ordering".into(),
            ));
        }
        let reference = &self.paths[0].points;
        if reference.len() < 2
            || reference[0].time != 0.0
            || reference
                .windows(2)
                .any(|p| !p[1].time.is_finite() || p[1].time <= p[0].time)
        {
            return Err(Error::Validation("invalid captured time grid".into()));
        }
        let initial = &reference[0].state;
        let names = &self.process_params.factor_names;
        if initial.is_empty() || (!names.is_empty() && names.len() != initial.len()) {
            return Err(Error::Validation("invalid captured state dimension".into()));
        }
        let steps = reference.len() - 1;
        capture.storage_bytes(total, steps, initial.len(), false)?;
        let snapshots = reference[steps].payoff_value.is_some();
        for path in &self.paths {
            if !path.final_value.is_finite()
                || path.points.len() != reference.len()
                || &path.points[0].state != initial
                || path.points[steps].payoff_value.is_some() != snapshots
            {
                return Err(Error::Validation("inconsistent captured path".into()));
            }
            for (step, point) in path.points.iter().enumerate() {
                if point.step != step
                    || point.time.to_bits() != reference[step].time.to_bits()
                    || point.state.len() != initial.len()
                    || point.state.iter().any(|x| !x.is_finite())
                    || point
                        .payoff_value
                        .is_some_and(|v| !snapshots || !v.is_finite())
                {
                    return Err(Error::Validation(format!(
                        "invalid captured point at path {}, step {step}",
                        path.path_id
                    )));
                }
            }
        }
        let selected = capture.selection(total)?;
        if self
            .paths
            .iter()
            .any(|path| path.path_id >= total || !selected.contains(path.path_id))
        {
            return Err(Error::Validation(
                "captured path IDs conflict with the sampling seed".into(),
            ));
        }
        Ok(())
    }

    /// Create an empty captured-path dataset.
    pub fn new(
        num_paths_total: usize,
        sampling_method: PathSamplingMethod,
        process_params: ProcessParams,
    ) -> Self {
        let estimated_capacity = match sampling_method {
            PathSamplingMethod::All => num_paths_total,
            PathSamplingMethod::RandomSample { count, .. } => count,
        };
        Self {
            paths: Vec::with_capacity(estimated_capacity),
            num_paths_total,
            sampling_method,
            process_params,
        }
    }

    /// Append a captured path to the dataset.
    pub fn add_path(&mut self, path: SimulatedPath) {
        self.paths.push(path);
    }

    /// Get a path by index.
    pub fn path(&self, index: usize) -> Option<&SimulatedPath> {
        self.paths.get(index)
    }

    /// Return `true` when the dataset contains every simulated path.
    pub fn is_complete(&self) -> bool {
        self.paths.len() == self.num_paths_total
            && self
                .paths
                .iter()
                .enumerate()
                .all(|(id, path)| path.path_id == id)
    }

    /// Return names describing the captured state-vector layout.
    ///
    /// Returns `process_params.factor_names` when available. Otherwise the names
    /// are synthesized as `state_0`, `state_1`, ... based on the widest
    /// captured state vector in the dataset.
    pub fn state_var_keys(&self) -> Vec<String> {
        if !self.process_params.factor_names.is_empty() {
            return self.process_params.factor_names.clone();
        }

        let max_dim = self
            .paths
            .iter()
            .flat_map(|path| path.points.iter())
            .map(|point| point.state.len())
            .max()
            .unwrap_or(0);

        (0..max_dim).map(|i| format!("state_{}", i)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_point_creation() {
        let point = PathPoint::new(0, 0.0);
        assert_eq!(point.step, 0);
        assert_eq!(point.time, 0.0);
        assert!(point.state.is_empty());
        assert!(point.payoff_value.is_none());

        let mut state = SmallVec::new();
        state.push(100.0); // spot
        let mut point_with_state = PathPoint::with_state(0, 0.0, state);
        assert_eq!(point_with_state.state.first().copied(), Some(100.0));

        point_with_state.set_payoff(42.5);
        assert_eq!(point_with_state.payoff_value, Some(42.5));
    }

    #[test]
    fn test_simulated_path() {
        let mut path = SimulatedPath::with_capacity(1, 10);
        assert_eq!(path.path_id, 1);
        assert_eq!(path.num_steps(), 0);

        let mut state1 = SmallVec::new();
        state1.push(100.0); // spot
        let point1 = PathPoint::with_state(0, 0.0, state1);
        path.add_point(point1);

        let mut state2 = SmallVec::new();
        state2.push(102.0); // spot
        let point2 = PathPoint::with_state(1, 0.1, state2);
        path.add_point(point2);

        assert_eq!(path.num_steps(), 2);
        assert_eq!(
            path.initial_point()
                .expect("Path should have initial point")
                .state
                .first()
                .copied(),
            Some(100.0)
        );
        assert_eq!(
            path.point(1)
                .expect("Path should have terminal point")
                .state
                .first()
                .copied(),
            Some(102.0)
        );

        path.set_final_value(5.0);
        assert_eq!(path.final_value, 5.0);
    }

    #[test]
    fn test_process_params() {
        let mut params = ProcessParams::new("GBM");
        params.add_param("r", 0.05);
        params.add_param("q", 0.02);
        params.add_param("sigma", 0.2);

        assert_eq!(params.process_type, "GBM");
        assert_eq!(params.parameters.get("r"), Some(&0.05));
        assert_eq!(params.parameters.get("sigma"), Some(&0.2));
    }

    #[test]
    fn test_process_params_serializes_parameters_in_key_order() {
        let mut params = ProcessParams::new("Heston");
        params.add_param("theta", 0.04);
        params.add_param("kappa", 2.0);
        params.add_param("vol_of_vol", 0.3);

        let json = serde_json::to_string(&params).expect("serialize process params");

        let kappa_idx = json.find("\"kappa\"").expect("kappa key present");
        let vol_of_vol_idx = json.find("\"vol_of_vol\"").expect("vol_of_vol key present");
        let theta_idx = json.find("\"theta\"").expect("theta key present");
        assert!(kappa_idx < theta_idx);
        assert!(theta_idx < vol_of_vol_idx);
    }

    #[test]
    fn test_process_params_rejects_non_square_correlation_metadata() {
        let params = ProcessParams::new("MultiGBM").with_correlation(vec![1.0, 0.5, 0.5]);

        let err = params
            .validate()
            .expect_err("non-square correlation metadata should be rejected");
        assert!(err.to_string().contains("square"));
    }

    #[test]
    fn test_process_params_rejects_factor_name_dimension_mismatch() {
        let params = ProcessParams::new("MultiGBM")
            .with_correlation(vec![1.0, 0.5, 0.5, 1.0])
            .with_factors(vec![
                "spot_0".to_string(),
                "spot_1".to_string(),
                "spot_2".to_string(),
            ]);

        let err = params
            .validate()
            .expect_err("factor name mismatch should be rejected");
        assert!(err.to_string().contains("factor_names"));
    }

    #[test]
    fn test_path_dataset() {
        let process_params = ProcessParams::new("GBM");
        let mut dataset = PathDataset::new(
            100,
            PathSamplingMethod::RandomSample {
                count: 10,
                seed: 42,
            },
            process_params,
        );

        assert_eq!(dataset.num_paths_total, 100);
        assert_eq!(dataset.paths.len(), 0);
        assert!(!dataset.is_complete());

        let path1 = SimulatedPath::new(0);
        let path2 = SimulatedPath::new(1);
        dataset.add_path(path1);
        dataset.add_path(path2);

        assert_eq!(dataset.paths.len(), 2);
    }

    #[test]
    fn test_sampling_method_display() {
        let all = PathSamplingMethod::All;
        assert_eq!(all.to_string(), "all");

        let sample = PathSamplingMethod::RandomSample {
            count: 100,
            seed: 42,
        };
        assert_eq!(sample.to_string(), "random_sample(n=100, seed=42)");
    }

    #[test]
    fn test_state_var_keys_extraction() {
        let mut process_params = ProcessParams::new("GBM");
        process_params.factor_names = vec!["spot".to_string(), "variance".to_string()];
        let mut dataset = PathDataset::new(10, PathSamplingMethod::All, process_params);

        let mut path1 = SimulatedPath::new(0);
        let mut state1 = SmallVec::new();
        state1.push(100.0); // spot
        state1.push(0.04); // variance
        let point1 = PathPoint::with_state(0, 0.0, state1);
        path1.add_point(point1);
        dataset.add_path(path1);

        let keys = dataset.state_var_keys();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0], "spot");
        assert_eq!(keys[1], "variance");

        let process_params2 = ProcessParams::new("GBM");
        let mut dataset2 = PathDataset::new(10, PathSamplingMethod::All, process_params2);

        let mut path2 = SimulatedPath::new(0);
        let mut state2 = SmallVec::new();
        state2.push(105.0); // state_0
        state2.push(0.03); // state_1
        let point2 = PathPoint::with_state(0, 0.0, state2);
        path2.add_point(point2);
        dataset2.add_path(path2);

        let keys2 = dataset2.state_var_keys();
        assert_eq!(keys2.len(), 2);
        assert_eq!(keys2[0], "state_0");
        assert_eq!(keys2[1], "state_1");
    }
}
