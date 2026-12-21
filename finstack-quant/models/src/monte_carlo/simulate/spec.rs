//! Serializable Monte Carlo path simulation specifications and summaries.

use super::fractional::FbmSpec;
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
        /// ex-dividend time in years: strictly positive and distinct, in any
        /// order. A cash dividend is a non-negative amount in spot units and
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
    /// State: `[short_rate]`. The initial state is the short rate `r_0`, not
    /// the factor: the factor starts at `r_0 - φ(0)`, which must be
    /// non-negative, and every reported value is the shifted rate.
    CirPlusPlus {
        /// Parameters of the unshifted CIR factor.
        params: CirParams,
        /// Shift values `φ` as decimal rates, one per entry of `shift_times`;
        /// each applies from its time until the next.
        shift_curve: Vec<f64>,
        /// Strictly increasing shift start times in years. Times before the
        /// first entry use the first shift value.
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
    /// one per accrual period. `initial_state` must equal the
    /// `initial_forwards` parameter. A forward stops moving at its fixing
    /// date, and the time grid must contain every fixing date and volatility
    /// breakpoint inside the horizon.
    Lmm(LmmParams),
    /// Rough Bergomi stochastic volatility: lognormal variance driven by a
    /// Riemann-Liouville Volterra process, around the forward variance curve
    /// `xi`.
    ///
    /// State: `[spot]`, which must start strictly positive. The variance is a
    /// functional of the driver's history and is not part of the state.
    /// Consumes fractional noise; see [`FbmSpec`].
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
    /// forward curve in the parameters. Consumes fractional noise; see
    /// [`FbmSpec`].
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

/// Time-discretization scheme used to advance the process.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SchemeSpec {
    /// The process's canonical scheme: its exact transition where one exists,
    /// quadratic-exponential for square-root variance, Euler otherwise. See
    /// the [module table](super#supported-pairs).
    #[default]
    Default,
    /// Euler-Maruyama: `X += μ Δt + σ √Δt Z`. First-order weak convergence;
    /// available for every process except `gbm_with_dividends`, `lmm`,
    /// `rough_bergomi`, `rough_heston` and `cheyette_rough`.
    Euler,
    /// Euler on the log state, which keeps the state positive. Only for
    /// `gbm`, `multi_gbm` and `local_vol`.
    LogEuler,
    /// Milstein with the proportional-diffusion correction
    /// `½ σ² X (Z² - 1) Δt`. Only for `gbm` and `multi_gbm`.
    Milstein,
}

/// Simulation dates, as year fractions from the simulation start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimeGridSpec {
    /// Equally spaced steps on `[0, expiry]`.
    Uniform {
        /// Finite positive horizon in years.
        expiry: f64,
        /// Positive number of steps.
        num_steps: usize,
    },
    /// Explicit simulation times.
    Times {
        /// Strictly increasing finite times in years, starting at exactly
        /// `0.0`, with at least two entries.
        times: Vec<f64>,
    },
}

impl TimeGridSpec {
    pub(in crate::monte_carlo) fn num_steps(&self) -> usize {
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
    /// Discretization scheme; defaults to the process's canonical scheme.
    #[serde(default)]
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
    #[serde(default)]
    pub antithetic: bool,
    /// Fractional-noise generator for `rough_bergomi` and `cheyette_rough`;
    /// omitted selects `volterra`, the generator the pricers use. Setting it
    /// for any other process is a validation error.
    #[serde(default)]
    pub fbm: Option<FbmSpec>,
}

/// Simulated paths on a shared time grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PathSummary {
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
        if times == 0
            || dim == 0
            || dim != self.factor_names.len()
            || expected != Some(self.values.len())
        {
            return Err(finstack_quant_core::Error::Validation(
                "PathSummary dimensions do not match stored paths, times, and factors".into(),
            ));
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
    /// numbers (same seed, path count and grid), typically with the reference
    /// on the exact scheme.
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
    /// [`Self::validate`], the two differ in stored-path count, time grid or
    /// factor names, or `factor` is outside the state dimension.
    pub fn strong_error(&self, reference: &PathSummary, factor: usize) -> Result<f64> {
        reference.validate()?;
        if self.num_simulated_paths != reference.num_simulated_paths
            || self.times != reference.times
            || self.factor_names != reference.factor_names
        {
            return Err(finstack_quant_core::Error::Validation(
                "strong error needs two simulations with the same stored paths, time grid and factors"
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
        columns.push(TableColumn::new("time", TableColumnData::Float64(time_col)));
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
