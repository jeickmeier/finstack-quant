//! Serializable Monte Carlo path simulation specifications and summaries.

use crate::monte_carlo::process::brownian::BrownianParams;
use crate::monte_carlo::process::cheyette_rough::CheyetteRoughVolParams;
use crate::monte_carlo::process::cir::CirParams;
use crate::monte_carlo::process::gbm::GbmParams;
use crate::monte_carlo::process::gbm_dividends::Dividend;
use crate::monte_carlo::process::heston::HestonProcessParams;
use crate::monte_carlo::process::lmm::LmmParams;
use crate::monte_carlo::process::local_vol::LocalVolParams;
use crate::monte_carlo::process::multi_ou::MultiOuParams;
use crate::monte_carlo::process::ou::HullWhite1FParams;
use crate::monte_carlo::process::rough_bergomi::RoughBergomiParams;
use crate::monte_carlo::process::rough_heston::RoughHestonParams;
use crate::monte_carlo::process::schwartz_smith::SchwartzSmithParams;
use finstack_quant_core::Result;
use finstack_quant_core::math::time_grid::TimeGrid;
use serde::{Deserialize, Serialize};

/// Upper bound on stored scalars: every path's states plus the shared time
/// grids. Checked before the time grid or any path buffer is allocated.
pub(crate) const MAX_STORED_VALUES: usize =
    finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>();

/// Stochastic process to simulate, with its parameters.
///
/// Serialized as an internally tagged object: `{"type": "gbm", "r": 0.03, ...}`.
/// Parameters are re-validated when [`simulate_paths`](super::simulate_paths) runs, so a spec read
/// from JSON cannot bypass the range checks of the Rust constructors.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProcessSpec {
    /// Geometric Brownian motion `dS = (r - q) S dt + σ S dW`.
    ///
    /// State: `[spot]`, which must start strictly positive.
    Gbm(GbmParams),
    /// Geometric Brownian motion with discrete dividends paid at fixed times.
    ///
    /// State: `[spot]`, which must start strictly positive.
    GbmWithDividends {
        /// Diffusion parameters between dividend dates. Set `q` to zero when
        /// every dividend is listed explicitly.
        params: GbmParams,
        /// Dividend schedule as `[time, dividend]` pairs. `time` is the
        /// ex-dividend time in years, strictly positive and increasing. Uniform
        /// grids include these times. Explicit grids must already contain them.
        /// A cash dividend is a non-negative ex-value in spot units and
        /// a proportional dividend a non-negative decimal fraction of spot.
        dividends: Vec<(f64, Dividend)>,
    },
    /// Correlated geometric Brownian motions, one per asset.
    ///
    /// State: `[spot_0, spot_1, ...]`, each starting strictly positive.
    MultiGbm {
        /// Per-asset parameters; the vector length is the state dimension.
        assets: Vec<GbmParams>,
        /// Row-major `n x n` correlation matrix of the driving Brownian
        /// motions; omitted means independent assets.
        #[serde(default)]
        correlation: Option<Vec<f64>>,
        /// Conditional-variance threshold in [0, 1), required exactly with a matrix.
        pivot_tolerance: Option<f64>,
    },
    /// Arithmetic Brownian motion with drift `dX = μ dt + σ dW`.
    ///
    /// State: `[x]`.
    Brownian(BrownianParams),
    /// Correlated arithmetic Brownian motions.
    ///
    /// State: `[x_0, x_1, ...]`.
    MultiBrownian {
        /// Per-component drifts per year; the vector length is the state
        /// dimension.
        mus: Vec<f64>,
        /// Per-component diffusion scales per square-root year, non-negative.
        sigmas: Vec<f64>,
        /// Row-major `n x n` correlation matrix of the driving Brownian
        /// motions; omitted means independent components.
        #[serde(default)]
        correlation: Option<Vec<f64>>,
        /// Conditional-variance threshold in [0, 1), required exactly with a matrix.
        pivot_tolerance: Option<f64>,
    },
    /// Correlated Ornstein-Uhlenbeck processes `dX_i = κ_i (θ_i - X_i) dt + σ_i dW_i`.
    ///
    /// State: `[x_0, x_1, ...]`.
    MultiOu(MultiOuParams),
    /// Hull-White one-factor short rate `dr = κ (θ(t) - r) dt + σ(t) dW`.
    ///
    /// State: `[short_rate]` as a decimal.
    #[serde(rename = "hull_white_1f")]
    HullWhite1F(HullWhite1FParams),
    /// Cox-Ingersoll-Ross square-root process `dv = κ (θ - v) dt + σ √v dW`.
    ///
    /// State: `[short_rate]` (or an intensity or variance), starting
    /// non-negative.
    Cir(CirParams),
    /// CIR++ short rate `r_t = x_t + φ(t)` with `x` a CIR factor and `φ` a
    /// piecewise-constant deterministic shift.
    ///
    /// Supply the non-negative unshifted opening factor. Every reported
    /// coordinate, including the origin, is the signed shifted rate.
    CirPlusPlus {
        /// Parameters of the unshifted CIR factor.
        params: CirParams,
        /// Shift values `φ` as decimal rates, one per entry of `shift_times`;
        /// each applies from its time until the next.
        shift_curve: Vec<f64>,
        /// Strictly increasing start times in years from zero. The final
        /// shift remains constant beyond its knot.
        shift_times: Vec<f64>,
    },
    /// Heston stochastic volatility.
    ///
    /// Supply only the strictly positive opening spot in `initial_state`.
    /// The process derives variance from its `v0` parameter and returns states
    /// as `[spot, variance]`.
    Heston(HestonProcessParams),
    /// Schwartz-Smith two-factor commodity model.
    ///
    /// State: `[x, y]`, the short-term deviation and the long-term level of
    /// the log price; the spot is `exp(x + y)`.
    SchwartzSmith(SchwartzSmithParams),
    /// Dupire local volatility `dS = (r - q) S dt + σ_loc(t, S) S dW`, with
    /// `σ_loc` read from a local volatility surface at the simulation time
    /// and the current spot.
    ///
    /// State: `[spot]`, which must start strictly positive. The default
    /// scheme is `log_euler`; its discretization error falls with the step
    /// size, so use a fine time grid (about 100 steps per year).
    LocalVol(LocalVolParams),
    /// LIBOR market model: displaced-lognormal forward rates under the
    /// terminal measure, with piecewise-constant factor loadings.
    ///
    /// State: `[forward_0, forward_1, ...]`, simple forward rates as decimals,
    /// one per accrual period. `initial_state` must be empty.
    /// The process supplies `initial_forwards`. A forward stops moving at its fixing
    /// date, and the time grid must contain every fixing date and volatility
    /// breakpoint inside the horizon.
    Lmm(LmmParams),
    /// Rough Bergomi stochastic volatility: lognormal variance driven by a
    /// Riemann-Liouville Volterra process, around the forward variance curve
    /// `xi`.
    ///
    /// State: `[spot]`, which must start strictly positive. The variance is a
    /// functional of the driver's history and is not part of the state.
    ///
    RoughBergomi(RoughBergomiParams),
    /// Rough Heston stochastic volatility: a Volterra square-root variance
    /// with a power-law kernel, `hurst` in `(0, 0.5)`.
    ///
    /// Supply only the strictly positive opening spot in `initial_state`.
    /// The process derives variance from its `v0` parameter and returns states
    /// as `[spot, variance]`.
    /// At most 8,000 steps.
    RoughHeston(RoughHestonParams),
    /// Cheyette short-rate model with rough stochastic volatility.
    ///
    /// `sigma_base` holds point or ending-interval amplitudes in decimal rate
    /// units per square-root model year. For example, a flat 50 bp amplitude
    /// is `{"interpolation":"linear","amplitudes":[[0.0,0.005]]}`.
    ///
    /// State: `[x, y]`, the deviation of the short rate from the initial
    /// forward curve and the accumulated variance; both normally start at
    /// zero. The short rate at time `t` is `x + φ(t)`, with `φ` the initial
    /// forward curve in the parameters.
    CheyetteRough(CheyetteRoughVolParams),
}

impl ProcessSpec {
    /// Serialized tag of the variant, used in error messages.
    pub(super) fn tag(&self) -> &'static str {
        match self {
            Self::Gbm(_) => "gbm",
            Self::GbmWithDividends { .. } => "gbm_with_dividends",
            Self::MultiGbm { .. } => "multi_gbm",
            Self::Brownian(_) => "brownian",
            Self::MultiBrownian { .. } => "multi_brownian",
            Self::MultiOu(_) => "multi_ou",
            Self::HullWhite1F(_) => "hull_white_1f",
            Self::Cir(_) => "cir",
            Self::CirPlusPlus { .. } => "cir_plus_plus",
            Self::Heston(_) => "heston",
            Self::SchwartzSmith(_) => "schwartz_smith",
            Self::LocalVol(_) => "local_vol",
            Self::Lmm(_) => "lmm",
            Self::RoughBergomi(_) => "rough_bergomi",
            Self::RoughHeston(_) => "rough_heston",
            Self::CheyetteRough(_) => "cheyette_rough",
        }
    }
}

/// Model-owned transition used to advance the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SchemeSpec {
    /// Exact GBM (including dividend events), Brownian, multi-OU or Hull–White transition.
    Exact,
    /// Exact jointly Gaussian Schwartz–Smith factors.
    ExactSchwartzSmith,
    /// Left-node log-Euler for local volatility.
    LogEuler,
    /// Quadratic-exponential CIR factor, with optional signed deterministic shift.
    Qe,
    /// Martingale-corrected Heston quadratic-exponential step.
    QeM,
    /// Terminal-measure displaced-LMM predictor-corrector.
    LmmPredictorCorrector,
    /// Rough Bergomi exponential spot step with a coupled Volterra driver.
    RoughBergomiEuler,
    /// Rough Heston hybrid variance step.
    RoughHestonHybrid,
    /// Cheyette Gaussian transition with left-endpoint frozen amplitude.
    CheyetteRoughFrozenAmplitude,
}

impl ProcessSpec {
    /// Only the model owner can select an admissible transition.
    pub(super) fn scheme(&self) -> SchemeSpec {
        match self {
            Self::Gbm(_)
            | Self::GbmWithDividends { .. }
            | Self::MultiGbm { .. }
            | Self::Brownian(_)
            | Self::MultiBrownian { .. }
            | Self::MultiOu(_)
            | Self::HullWhite1F(_) => SchemeSpec::Exact,
            Self::Cir(_) | Self::CirPlusPlus { .. } => SchemeSpec::Qe,
            Self::Heston(_) => SchemeSpec::QeM,
            Self::LocalVol(_) => SchemeSpec::LogEuler,
            Self::SchwartzSmith(_) => SchemeSpec::ExactSchwartzSmith,
            Self::Lmm(_) => SchemeSpec::LmmPredictorCorrector,
            Self::RoughBergomi(_) => SchemeSpec::RoughBergomiEuler,
            Self::RoughHeston(_) => SchemeSpec::RoughHestonHybrid,
            Self::CheyetteRough(_) => SchemeSpec::CheyetteRoughFrozenAmplitude,
        }
    }
}

/// Simulation dates, as year fractions from the simulation start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimeGridSpec {
    /// Equally spaced steps on `[0, expiry]`.
    Uniform {
        /// Finite non-negative horizon in years.
        expiry: f64,
        /// Positive number of steps, or zero for an origin-only grid.
        num_steps: usize,
    },
    /// Explicit simulation times.
    Times {
        /// Strictly increasing finite times in years, starting at exactly
        /// `0.0`, including the origin-only grid.
        times: Vec<f64>,
    },
}

impl TimeGridSpec {
    pub(in crate::monte_carlo) fn get_num_steps(&self) -> usize {
        match self {
            Self::Uniform { num_steps, .. } => *num_steps,
            Self::Times { times } => times.len().saturating_sub(1),
        }
    }

    pub(in crate::monte_carlo) fn build(&self) -> Result<TimeGrid> {
        match self {
            Self::Uniform { expiry, num_steps } => TimeGrid::uniform(*expiry, *num_steps),
            Self::Times { times } => TimeGrid::from_times(times.clone()),
        }
    }
}

/// Complete, serializable description of one path simulation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathSimulationSpec {
    /// Process and parameters.
    pub process: ProcessSpec,
    /// Explicit transition admitted by the process.
    pub scheme: SchemeSpec,
    /// State at time zero, in the layout documented on the [`ProcessSpec`]
    /// variant. Heston and rough Heston take only spot here and use their
    /// own `v0` for the starting variance.
    pub initial_state: Vec<f64>,
    /// Simulation dates.
    pub time_grid: TimeGridSpec,
    /// Number of independent random streams, in `1..=100_000`. Each stream
    /// yields one path, or two when `antithetic` is set.
    pub num_paths: usize,
    /// Root seed of the Philox generator. The same spec always reproduces the
    /// same paths bit for bit.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Emit an antithetic partner after each path, driven by the negated
    /// normal draws of the same stream.
    pub antithetic: bool,
    /// Run independent groups on native workers. Must be false on WASM.
    pub use_parallel: bool,
}

finstack_quant_core::wire_fields! {
/// Simulated paths on a shared time grid.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct PathSummary {
    /// Admitted request. The named model and scheme fix the state and
    /// innovation ordering, correlation owner and Philox4x32-10 profile.
    pub replay: PathSimulationSpec,
    /// Number of independent random streams requested.
    pub num_paths: usize,
    /// Number of stored paths: `num_paths`, or `2 * num_paths` with
    /// antithetic sampling, where stored paths `2k` and `2k + 1` are stream
    /// `k` and its antithetic partner.
    pub num_simulated_paths: usize,
    /// State dimension; equals `factor_names.len()`.
    pub dim: usize,
    /// Simulation times in years, starting at zero; length `num_steps + 1`.
    pub times: Vec<f64>,
    /// Name of each state component, in state-vector order.
    pub factor_names: Vec<String>,
    /// States in row-major `[path][time][factor]` order: the value of factor
    /// `f` on stored path `p` at `times[s]` is
    /// `values[(p * times.len() + s) * dim + f]`.
    pub values: Vec<f64>,
}

    #[serde(remote = "PathSummary", deny_unknown_fields)]
    struct PathSummaryWire;
}
finstack_quant_core::checked_wire!(PathSummary, PathSummaryWire, PathSummary::validate);

impl PathSummary {
    /// Validate the flat state buffer and return its path, time, and factor dimensions.
    ///
    /// # Errors
    ///
    /// Returns a validation error when there are no times or factors, the
    /// factor count disagrees with the labels, or the dimensions cannot
    /// describe exactly the number of stored values.
    pub fn validate(&self) -> Result<[usize; 3]> {
        let shape = [self.num_simulated_paths, self.times.len(), self.dim];
        let [paths, times, dim] = shape;
        let expected = paths
            .checked_mul(times)
            .and_then(|points| points.checked_mul(dim));
        if paths == 0
            || times == 0
            || dim == 0
            || dim != self.factor_names.len()
            || expected != Some(self.values.len())
        {
            return Err(finstack_quant_core::Error::Validation(
                "PathSummary dimensions do not match stored paths, times, and factors".into(),
            ));
        }
        let layout = super::runner::dispatch(&self.replay, true)?;
        if self.num_paths != layout.num_paths
            || paths != layout.num_simulated_paths
            || self.factor_names != layout.factor_names
            || self.times != layout.times
        {
            return Err(finstack_quant_core::Error::Validation(
                "PathSummary counts, labels or grid disagree with replay inputs".into(),
            ));
        }
        for path in self.values.chunks_exact(times * dim) {
            if path[..dim] != layout.values || path.iter().any(|x| !x.is_finite()) {
                return Err(finstack_quant_core::Error::Validation(
                    "PathSummary opening coordinates or finite state check failed".into(),
                ));
            }
            for (node, state) in path.chunks_exact(dim).enumerate() {
                let valid = match &self.replay.process {
                    ProcessSpec::Gbm(_)
                    | ProcessSpec::MultiGbm { .. }
                    | ProcessSpec::LocalVol(_)
                    | ProcessSpec::RoughBergomi(_) => state.iter().all(|v| *v > 0.),
                    ProcessSpec::GbmWithDividends { dividends, .. } => {
                        let previous = if node == 0 { state[0] } else { path[node - 1] };
                        state[0] >= 0.
                            && (previous > 0. || state[0] == 0.)
                            && (state[0] > 0.
                                || previous == 0.
                                || dividends
                                    .binary_search_by(|(time, _)| time.total_cmp(&self.times[node]))
                                    .is_ok())
                    }
                    ProcessSpec::Cir(_) => state[0] >= 0.,
                    ProcessSpec::CirPlusPlus {
                        shift_times,
                        shift_curve,
                        ..
                    } => {
                        state[0]
                            >= crate::monte_carlo::process::piecewise_constant_at(
                                shift_times,
                                shift_curve,
                                self.times[node],
                            )
                    }
                    ProcessSpec::Heston(_) | ProcessSpec::RoughHeston(_) => {
                        state[0] > 0. && state[1] >= 0.
                    }
                    ProcessSpec::CheyetteRough(_) => state[1] >= 0.,
                    ProcessSpec::Lmm(params) => {
                        params.check_state(state)?;
                        if node > 0 {
                            let first = params.tenors[..dim]
                                .partition_point(|t| *t <= self.times[node - 1]);
                            let start = (node - 1) * dim;
                            state[..first] == path[start..start + first]
                        } else {
                            true
                        }
                    }
                    _ => true,
                };
                if !valid {
                    return Err(finstack_quant_core::Error::Validation(
                        "PathSummary state is outside the replay process domain".into(),
                    ));
                }
            }
        }
        Ok(shape)
    }

    /// Return the final observed state of one factor for each path in storage order.
    ///
    /// # Arguments
    ///
    /// * `factor` - Zero-based column index within the state vector. An index
    ///   outside the factor dimension returns `None`.
    ///
    /// # Errors
    ///
    /// Returns the shape validation errors from [`Self::validate`].
    pub fn terminal_values(&self, factor: usize) -> Result<Option<Vec<f64>>> {
        let [paths, times, dim] = self.validate()?;
        if factor >= dim {
            return Ok(None);
        }
        let terminal = (0..paths)
            .map(|path| self.values[(path * times + (times - 1)) * dim + factor])
            .collect();
        Ok(Some(terminal))
    }

    /// Strong (pathwise) error at the horizon against a reference simulation.
    ///
    /// The root mean square over stored paths of the difference between this
    /// run's and the reference run's final state of one factor:
    /// `sqrt(mean_p (X_p(T) - X_ref_p(T))^2)`. It measures a discretization
    /// scheme's error path by path, so both runs must use the same random
    /// numbers. The caller must ensure the same innovation order and internal
    /// integration knots in addition to the checked seed, pairing and layout.
    ///
    /// # Arguments
    ///
    /// * `reference` - Simulation of the same paths on the same time grid with
    ///   the same factors, in the same stored-path order.
    /// * `factor` - Zero-based column index within the state vector.
    ///
    /// # Errors
    ///
    /// Returns a validation error when either summary fails
    /// [`Self::validate`], the two differ in seed, pairing, stored-path count, time grid or
    /// factor names, or `factor` is outside the state dimension.
    pub fn strong_error(&self, reference: &PathSummary, factor: usize) -> Result<f64> {
        reference.validate()?;
        if self.replay.seed != reference.replay.seed
            || self.replay.antithetic != reference.replay.antithetic
            || self.num_simulated_paths != reference.num_simulated_paths
            || self.times != reference.times
            || self.factor_names != reference.factor_names
        {
            return Err(finstack_quant_core::Error::Validation(
                "strong error needs two simulations with the same stored paths, seed, pairing, time grid and factors"
                    .into(),
            ));
        }
        let (Some(values), Some(reference)) = (
            self.terminal_values(factor)?,
            reference.terminal_values(factor)?,
        ) else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "factor index {factor} is outside the state dimension {}",
                self.dim
            )));
        };
        let mut squares = finstack_quant_core::math::summation::ScaledSumOfSquares::new();
        for (value, reference) in values.iter().zip(&reference) {
            squares.add(value - reference)?;
        }
        squares.rms()
    }

    /// Cross-sectional statistics of every factor at every simulation time.
    ///
    /// One row per factor and time, factors in state order and times in grid
    /// order, over all stored paths; see [`super::path_statistics`] for the
    /// columns, including the running `min_to_date` and
    /// `share_below_zero_to_date` that make a factor's last row a summary of
    /// the whole simulation.
    ///
    /// # Arguments
    ///
    /// * `quantiles` - Probabilities in `[0, 1]` of the cross-sectional
    ///   quantiles to add, each as a column named `q` and its percentage
    ///   (`0.25` gives `q25`, `0.025` gives `q2.5`). Quantiles interpolate
    ///   linearly between order statistics. May be empty.
    ///
    /// # Errors
    ///
    /// Returns the shape validation errors from [`Self::validate`], a
    /// validation error for a quantile outside `[0, 1]` or a repeated
    /// quantile, and the non-finite errors of the core statistics.
    pub fn statistics(
        &self,
        quantiles: &[f64],
    ) -> Result<finstack_quant_core::table::TableEnvelope> {
        let [paths, _, _] = self.validate()?;
        super::path_statistics(
            &super::PathGrid {
                values: &self.values,
                observed: None,
                paths,
                times: &self.times,
                factor_names: &self.factor_names,
            },
            quantiles,
        )
    }

    /// Export simulated state trajectories as a long-format table (`path`, `time`, and one column per factor).
    ///
    /// # Errors
    ///
    /// Returns a validation error if dimensions disagree or a path index overflows `i64`.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let [paths, times, dim] = self.validate()?;
        let total = paths * times;
        let mut path_col = Vec::with_capacity(total);
        let mut time_col = Vec::with_capacity(total);
        for p in 0..paths {
            let p_i64 = i64::try_from(p).map_err(|e| {
                finstack_quant_core::Error::Validation(format!("path index overflow: {e}"))
            })?;
            for &t in &self.times {
                path_col.push(p_i64);
                time_col.push(t);
            }
        }
        let mut columns = Vec::with_capacity(dim + 2);
        columns.push(TableColumn::new("path", TableColumnData::Int64(path_col)));
        columns.push(TableColumn::float64("time", time_col));
        for (factor, name) in self.factor_names.iter().enumerate() {
            let column: Vec<f64> = self
                .values
                .iter()
                .skip(factor)
                .step_by(dim)
                .copied()
                .collect();
            columns.push(TableColumn::new(
                name.clone(),
                TableColumnData::Float64(column),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}
