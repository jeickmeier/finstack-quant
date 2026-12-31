//! Core traits for Monte Carlo simulation and pricing.
//!
//! This module defines the fundamental abstractions that enable composable,
//! testable Monte Carlo simulation:
//!
//! - `RandomStream`: RNG abstraction with splittable streams
//! - `StochasticProcess`: SDE specification (drift, diffusion)
//! - `ProcessMetadata`: Captured-path metadata reported by a process
//! - `Discretization`: Time-stepping schemes
//! - `PathState`: State information at a point along a path
//! - `Payoff`: Payoff computation with currency safety
//!
//! Times are expressed as year fractions, and process-specific quantities such
//! as rates, dividend yields, and volatilities are generally quoted in decimals
//! rather than basis points unless a process module says otherwise.
//!
//! # Example
//!
//! The example below shows the most important interaction in this module:
//! a process maps raw state-vector entries into named [`StateKey`] so a payoff
//! can read them through [`PathState`] during `on_event`.
//!
//! ```rust
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_models::monte_carlo::payoff::vanilla::European;
//! use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
//! use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StochasticProcess};
//! use finstack_quant_models::types::OptionType;
//!
//! let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.2)?);
//! let mut node = PathState::new(1, 1.0);
//! process.populate_path_state(&[110.0], &mut node)?;
//! assert_eq!(node.spot(), Some(110.0));
//!
//! let mut call = European::new(OptionType::Call, 100.0, 1.0, 1).expect("valid payoff");
//! call.on_event(&mut node)?;
//! assert_eq!(call.value(Currency::USD)?.amount(), 10.0);
//! call.reset();
//! assert!(call.value(Currency::USD).is_err());
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use super::paths::ProcessParams;
pub use super::payoff::observations::PayoffCapture;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Random stream trait for generating random numbers.
///
/// Implementations must be cheap enough to clone for serial execution. Parallel
/// execution additionally requires deterministic stream splitting; each stream
/// is independent and can be split into substreams identified by a unique ID.
pub trait RandomStream: Clone + Send + Sync {
    /// Root key for stream splitting, or `None` if unavailable for a custom generator.
    fn root_seed(&self) -> Option<u64> {
        None
    }

    /// Split this stream into a new independent substream.
    ///
    /// The `stream_id` should be unique across all substreams to ensure independence.
    /// This enables deterministic parallel execution where each path gets its own stream.
    ///
    /// Returns `None` when the underlying generator cannot be split into
    /// independent streams (e.g. Sobol quasi-random sequences). Callers should
    /// check [`RandomStream::supports_splitting`] before requesting per-path
    /// streams, and treat `None` as a validation error.
    fn split(&self, stream_id: u64) -> Option<Self>
    where
        Self: Sized;

    /// Fill a buffer with uniform random numbers in the open interval (0, 1).
    ///
    /// Implementations must never return exactly 0.0 or 1.0: consumers feed
    /// these values into inverse CDFs and logs, and antithetic sampling
    /// mirrors them as `1 − u`, so either boundary value would produce
    /// infinities. For `f64`, use at most 52 random bits in a centred mapping
    /// such as `(bits + 0.5)·2⁻⁵²` so its endpoints and their mirrors stay
    /// representable strictly inside the unit interval.
    ///
    /// # Arguments
    ///
    /// * `out` - Caller-owned buffer filled with uniforms whose values and
    ///   antithetic complements are strictly between zero and one.
    fn fill_u01(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Fill a buffer with standard normal random numbers N(0,1).
    ///
    /// Implementations may use Box-Muller, inverse CDF, or other transforms.
    ///
    /// # Arguments
    ///
    /// * `out` - Caller-owned standard normal buffer. Discard its contents on error.
    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Generate a single uniform random number in the open interval (0, 1).
    fn next_u01(&mut self) -> finstack_quant_core::Result<f64> {
        let mut buf = [0.0];
        self.fill_u01(&mut buf)?;
        Ok(buf[0])
    }

    /// Generate a single standard normal random number.
    fn next_std_normal(&mut self) -> finstack_quant_core::Result<f64> {
        let mut buf = [0.0];
        self.fill_std_normals(&mut buf)?;
        Ok(buf[0])
    }

    /// Returns whether this RNG supports stream splitting for parallel execution.
    ///
    /// Returns `true` if `split(stream_id)` produces independent streams for any `stream_id`.
    /// Returns `false` for quasi-random sequences (e.g., Sobol) that cannot be meaningfully split.
    ///
    /// The MC engine checks this before enabling parallel mode.
    fn supports_splitting(&self) -> bool {
        true // Default: most PRNGs support splitting
    }
}

/// Name of a value stored in [`PathState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StateKey {
    /// Spot price (equity/FX)
    Spot = 0,
    /// Stochastic variance (Heston, etc.)
    Variance = 1,
    /// Short rate (Hull-White, etc.)
    ShortRate = 2,
    /// Credit spread
    CreditSpread = 3,
    /// Pathwise money-market account `B(t) = exp(∫₀ᵗ r(s) ds)` (numeraire)
    BankAccount = 4,
    /// Full log-return variance integrated across the arriving Heston QE-M
    /// interval. Absent at time zero and for other discretizations.
    HestonIntegratedVariance = 5,
    /// Drawn fraction of a revolving facility, in [0, 1].
    Utilization = 6,
    /// Contractual fixed rate in signed decimal units.
    FixedRate = 7,
    /// Forward index observation in signed decimal units.
    ForwardRate = 8,
    /// Natural logarithm of the path bank in integrated annual decimal rates.
    LogBankAccount = 9,
    /// Centered Gaussian short-rate factor, in annual decimal units.
    CenteredRate = 10,
}

const STATE_ARRAY_LEN: usize = StateKey::CenteredRate as usize + 1;
const _: () = assert!(STATE_ARRAY_LEN <= u16::BITS as usize);

/// State information for a point along a Monte Carlo path.
///
/// Named values sit in a fixed-size array; multi-asset values in a list.
#[derive(Debug, Clone)]
pub struct PathState {
    /// Time step index (0 = initial, N = final)
    pub step: usize,
    /// Time in years from valuation date
    pub time: f64,
    /// Fixed-slot storage for known state keys (indexed by `StateKey`)
    fixed: [f64; STATE_ARRAY_LEN],
    /// Bitmask tracking which fixed slots contain valid values
    fixed_set: u16,
    /// Per-asset spots or per-tenor forward rates
    indexed_spots: Vec<f64>,
    uniform_random: f64,
}

impl PathState {
    /// Create a new path state.
    #[inline]
    pub fn new(step: usize, time: f64) -> Self {
        Self {
            step,
            time,
            fixed: [0.0; STATE_ARRAY_LEN],
            fixed_set: 0,
            indexed_spots: Vec::new(),
            uniform_random: 0.0,
        }
    }

    /// Reset this path state for reuse, keeping the capacity of the indexed spots.
    #[inline]
    pub(crate) fn reset(&mut self, step: usize, time: f64) {
        self.step = step;
        self.time = time;
        self.fixed_set = 0;
        self.uniform_random = 0.0;
        self.indexed_spots.clear();
    }

    pub(crate) fn validate_observables(&self) -> finstack_quant_core::Result<()> {
        if self
            .fixed
            .iter()
            .enumerate()
            .any(|(i, v)| self.fixed_set & (1 << i) != 0 && !v.is_finite())
            || self.indexed_spots.iter().any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "non-finite projected observable at step {}",
                self.step
            )));
        }
        Ok(())
    }

    /// Set a state variable.
    #[inline]
    pub fn set(&mut self, key: StateKey, value: f64) {
        let idx = key as usize;
        self.fixed[idx] = value;
        self.fixed_set |= 1 << idx;
    }

    /// Get a state variable, if this node has it. For a log-bank path the
    /// ordinary bank is evaluated on request and absent outside positive
    /// finite range. Discount cash directly with the log bank in that case.
    #[inline]
    pub fn get(&self, key: StateKey) -> Option<f64> {
        let idx = key as usize;
        if self.fixed_set & (1 << idx) != 0 {
            Some(self.fixed[idx])
        } else if key == StateKey::BankAccount {
            self.get(StateKey::LogBankAccount)
                .map(f64::exp)
                .filter(|b| b.is_finite() && *b > 0.0)
        } else {
            None
        }
    }

    /// Set the uniform random value for this timestep.
    #[inline]
    pub fn set_uniform_random(&mut self, u: f64) {
        self.uniform_random = u;
    }

    /// Get the uniform random value for this timestep.
    #[inline]
    pub fn uniform_random(&self) -> f64 {
        self.uniform_random
    }

    /// Get the value of asset or tenor `index`, if this node has it.
    ///
    /// # Arguments
    ///
    /// * `index` - Zero-based position in the slice given to
    ///   [`Self::set_indexed_spots`].
    #[inline]
    pub fn indexed_spot(&self, index: usize) -> Option<f64> {
        self.indexed_spots.get(index).copied()
    }

    /// Replace the per-asset or per-tenor values.
    ///
    /// # Arguments
    ///
    /// * `values` - Spots or forward rates in the process's own order.
    #[inline]
    pub fn set_indexed_spots(&mut self, values: &[f64]) {
        self.indexed_spots.clear();
        self.indexed_spots.extend_from_slice(values);
    }

    /// Update the path step index and elapsed model time together.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based simulation event index.
    /// * `time` - Elapsed model time in years from valuation.
    #[inline]
    pub fn set_step_time(&mut self, step: usize, time: f64) {
        self.step = step;
        self.time = time;
    }

    /// Get spot price (convenience method).
    #[inline]
    pub fn spot(&self) -> Option<f64> {
        self.get(StateKey::Spot)
    }

    /// Get variance (convenience method).
    #[inline]
    pub fn variance(&self) -> Option<f64> {
        self.get(StateKey::Variance)
    }
}

/// Stochastic process specification (SDE).
///
/// A stochastic process defines the drift and diffusion coefficients
/// for a system of SDEs:
///
/// ```text
/// dX_t = μ(t, X_t) dt + Σ(t, X_t) dW_t
/// ```
///
/// where μ is the drift vector and Σ is the diffusion matrix (or diagonal).
/// Implementers are responsible for documenting the economic meaning and units
/// of each state variable in their concrete process modules.
///
/// # Example
///
/// GBM for equity under risk-neutral measure:
///
/// ```text
/// dS_t = (r - q) S_t dt + σ S_t dW_t
/// ```
pub trait StochasticProcess: Send + Sync {
    /// Number of state variables.
    fn dim(&self) -> usize;

    /// Number of independent Brownian motions (may differ from dim).
    ///
    /// For example, Heston has dim=2 (S, v) but may have 2 correlated BMs.
    fn num_factors(&self) -> usize {
        self.dim()
    }

    /// Compute drift vector: μ(t, x).
    ///
    /// # Arguments
    ///
    /// * `t` - Time in years
    /// * `x` - Current state vector (length = dim)
    /// * `out` - Output drift vector (length = dim)
    ///
    /// # Errors
    ///
    /// Returns an error if this process has no Markov drift or the
    /// requested coefficients cannot be evaluated.
    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Compute diffusion matrix or diagonal: Σ(t, x).
    ///
    /// For diagonal diffusion, `out` contains the diagonal elements.
    /// For full matrix, `out` is row-major (or Cholesky factor).
    ///
    /// # Arguments
    ///
    /// * `t` - Time in years
    /// * `x` - Current state vector (length = dim)
    /// * `out` - Output diffusion vector/matrix
    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Optional factor correlation matrix (`num_factors × num_factors`, row-major).
    ///
    /// When present, the engine treats the simulation shocks `z` as the output
    /// of `L · z_raw` where `L L^T` reconstructs this correlation matrix and
    /// `z_raw` are independent standard normals generated by the RNG. Any
    /// [`Discretization`] that applies correlation to the shocks itself (e.g.
    /// [`QeHeston`](crate::monte_carlo::discretization::qe_heston::QeHeston)) should return `true` from
    /// [`Discretization::applies_correlation_internally`]; the engine then
    /// skips its Cholesky transform and passes the raw independent shocks
    /// unchanged.
    ///
    /// # Returns
    ///
    /// `None` when the factors are structurally independent or the process
    /// uses a non-standard noise basis (e.g. fractional Brownian motion
    /// increments, factor loadings) that the engine cannot correlate via a
    /// standard Cholesky transform. Otherwise a symmetric positive-semidefinite
    /// matrix with unit diagonal in row-major order.
    ///
    /// The returned vector is consumed once per pricing invocation to build a
    /// Cholesky factor, so the allocation cost is amortised over the full
    /// simulation and is not on a hot path.
    fn factor_correlation(&self) -> Option<Vec<f64>> {
        None
    }

    /// Conditional-variance pivot tolerance in [0, 1) for engine correlation.
    /// Supply it exactly when the engine owns a driver matrix. Schemes that
    /// transform their own innovations validate their tolerance internally.
    fn correlation_tolerance(&self) -> Option<f64> {
        None
    }

    /// Hurst exponent for fractional / rough-volatility processes, if applicable.
    fn hurst_exponent(&self) -> Option<f64> {
        None
    }

    /// Whether each drift and diffusion coordinate has its own corresponding
    /// Gaussian innovation and the process admits generic Euler stepping.
    fn coordinatewise_euler(&self) -> bool {
        false
    }

    /// Identifier of the dedicated discretization this process requires, if
    /// any.
    ///
    /// Some processes carry dynamics a generic scheme cannot see, such as
    /// discrete dividends ([`crate::monte_carlo::process::gbm_dividends::GbmWithDividends`]).
    /// Pairing them
    /// with generic Euler-style schemes type-checks but silently simulates
    /// only the diffusion, producing systematically wrong prices. Returning
    /// `Some(id)` here makes the engine reject any scheme whose
    /// [`Discretization::scheme_id`] differs from `id`.
    fn dedicated_scheme(&self) -> Option<&'static str> {
        None
    }

    /// Check all opening coordinates before drawing any innovations.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Raw coordinates in process order, including any
    ///   model-owned starting values inserted by the pricing adapter.
    fn validate_initial_state(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if self.dim() == 0
            || initial_state.len() != self.dim()
            || initial_state.iter().any(|x| !x.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "initial_state must hold {} finite coordinates",
                self.dim()
            )));
        }
        self.validate_initial_domain(initial_state)
    }

    /// Apply process-specific bounds after shape and finiteness checks.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Finite opening vector in the process's native units.
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        let _ = initial_state;
        Ok(())
    }

    /// Validate that simulation intervals preserve the process's event boundaries.
    ///
    /// # Arguments
    ///
    /// * `time_grid` - Model times in years, starting at zero; processes with
    ///   fixing or coefficient discontinuities may require those times as nodes.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a step crosses an event that the
    /// process's discretization cannot integrate within one interval.
    fn validate_time_grid(
        &self,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        let _ = time_grid;
        Ok(())
    }

    /// Populate a [`PathState`] from the raw state vector.
    ///
    /// Processes explicitly publish named observables at each knot. Raw
    /// coordinates do not imply a spot or variance.
    ///
    /// # Arguments
    ///
    /// * `x` - Validated coordinates in the process's state order.
    /// * `state` - Current grid node receiving the model's observables.
    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        let _ = (x, state);
        Ok(())
    }
}

/// Captured-path metadata a process reports about itself.
///
/// Implementations return a [`ProcessParams`] snapshot that lets downstream
/// consumers of [`crate::capture::PathDataset`] interpret captured
/// paths outside the engine; plain pricing does not need it. The snapshot
/// should be stable enough for visualization, diagnostics, and serialization:
///
/// - `process_type` should identify the model family, such as `"GBM"` or `"Heston"`.
/// - `parameters` should use clear, documented keys such as `r`, `q`, `sigma`,
///   `kappa`, or `theta`.
/// - `factor_names` should describe the order of entries in captured state vectors.
/// - `correlation`, when present, should be a row-major square matrix aligned with
///   `factor_names`.
pub trait ProcessMetadata: Send + Sync {
    /// Return metadata describing the process configuration and state layout.
    fn metadata(&self) -> ProcessParams;
}

/// Indexed simulation interval passed to [`Discretization::step_at`].
///
/// Bundles the zero-based grid interval index with its left endpoint `t` and
/// width `dt` (both in model years) so prepared schemes can index their
/// precomputed tables in O(1) while verifying `(t, dt)` against the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepInterval {
    /// Zero-based interval index on the simulation time grid.
    pub index: usize,
    /// Left endpoint of the interval in years on the process clock.
    pub t: f64,
    /// Length of the interval in model years.
    pub dt: f64,
}

/// Time discretization scheme for SDEs.
///
/// A discretization scheme advances the state from time t to t + Δt
/// given random shocks.
///
/// # Example Schemes
///
/// - **Exact**: Analytical solution (GBM, OU)
/// - **Euler-Maruyama**: First-order explicit
/// - **QE**: Quadratic-exponential for CIR/Heston variance
///
/// # Arguments to `step`
///
/// * `process` - The stochastic process
/// * `t` - Current time
/// * `dt` - Time step size
/// * `x` - Current state (updated in-place)
/// * `z` - Standard normal shocks (length = num_factors)
/// * `work` - Workspace buffer for intermediate calculations
pub trait Discretization<P: StochasticProcess + ?Sized>: Send + Sync {
    /// Advance one simulation interval and propagate model evaluation failures.
    ///
    /// # Arguments
    ///
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `t` - Left endpoint in years on the process clock.
    /// * `dt` - Length of the interval in model years.
    /// * `x` - Current state, overwritten with the next state on success.
    /// * `z` - Innovations in the scheme's documented factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    fn step(
        &self,
        process: &P,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()>;

    /// Advance one indexed simulation interval on a prepared time grid.
    ///
    /// The engine calls this from its path loops so schemes that precompute
    /// per-step tables in [`Self::prepare`] (such as time-varying drift or
    /// non-uniform step constants) can index directly in O(1) without searching
    /// by `t`. Implementations must verify that the cached entry matches
    /// `(interval.t, interval.dt)` and fall back to [`Self::step`] otherwise.
    ///
    /// # Arguments
    ///
    /// * `interval` - Zero-based grid step index together with left endpoint
    ///   `t` and interval length `dt` in model years.
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `x` - Current state, overwritten with the next state on success.
    /// * `z` - Innovations in the scheme's documented factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &P,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    /// Advance one interval and publish any scheme-specific cell quantities.
    ///
    /// Schemes without extra outputs use [`Self::step_at`]. The engine then
    /// projects the endpoint through [`StochasticProcess::populate_path_state`]
    /// without discarding the cell outputs.
    ///
    /// # Arguments
    ///
    /// * `interval` - Grid index, left endpoint and interval width in model years.
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `x` - Raw process state, overwritten with the next endpoint on success.
    /// * `z` - Innovations in the scheme's factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    /// * `node` - Fresh receiving node for quantities computed during this
    ///   interval. Discard it if stepping fails.
    #[inline]
    fn step_at_with_state(
        &self,
        interval: StepInterval,
        process: &P,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
        node: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        let _ = node;
        self.step_at(interval, process, x, z, work)
    }

    /// Precompute per-run constants that depend on the process and the time
    /// grid but not on the simulated path.
    ///
    /// The engine calls this exactly once, on a private owned copy of the
    /// scheme, before the path loop; the prepared copy is then shared read-only
    /// across every path and every parallel chunk. Schemes whose [`Self::step`]
    /// recomputes `dt`-dependent transcendentals (e.g. `exp(-κΔt)` in exact
    /// rate or QE variance schemes) override this to hoist that work out of the
    /// per-step hot path.
    ///
    /// Implementations **must** stay correct when `step` later sees a `dt` that
    /// differs from any cached value (non-uniform grids): treat the cache as a
    /// fast path guarded by an exact `dt` match and fall back to direct
    /// computation otherwise, so results remain bit-identical regardless of
    /// whether `prepare` ran. The default is a no-op.
    fn prepare(
        &mut self,
        _process: &P,
        _time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
    }

    /// Capacity of any fixed-size tables built in `prepare`, in bytes.
    /// Schemes with variable-size tables check their own storage in `validate_grid`.
    ///
    /// # Arguments
    ///
    /// * `process` - Driver supplying the asset count or state layout.
    /// * `steps` - Number of integration intervals, including required events.
    fn preparation_bytes(&self, process: &P, steps: usize) -> usize {
        let _ = (process, steps);
        0
    }

    /// Workspace size required for intermediate calculations.
    fn work_size(&self, process: &P) -> usize {
        process.dim()
    }

    /// Whether this scheme applies the process's factor correlation itself.
    ///
    /// When `true`, the engine skips its own Cholesky transform of the shock
    /// vector and passes independent standard normals (or the scheme's
    /// expected non-standard driver) directly to [`Self::step`]. Schemes that
    /// encode correlation inside their update (e.g. the QE scheme for Heston
    /// which uses `ρ` in the conditional log-spot update, or fBM-based rough
    /// schemes) must return `true`.
    ///
    /// Returns `false` by default, which lets the engine build a Cholesky
    /// factor from [`StochasticProcess::factor_correlation`] and apply it to the
    /// raw shocks before each `step` call.
    fn applies_correlation_internally(&self) -> bool {
        false
    }

    /// Identifier used to satisfy a process's
    /// [`StochasticProcess::dedicated_scheme`] requirement.
    ///
    /// Generic schemes keep the default `"generic"`. A scheme written for a
    /// specific process (e.g. `ExactGbmWithDividends`) overrides
    /// this with a stable name so the engine can verify the pairing.
    fn scheme_id(&self) -> &'static str {
        "generic"
    }

    /// Validate the grid and all inputs required by a precomputed scheme.
    ///
    /// # Arguments
    ///
    /// * `process` - Dynamics whose parameters must match any stored weights.
    /// * `grid` - Exact model-year knots used by the path loop.
    fn validate_grid(
        &self,
        process: &P,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        let _ = (process, grid);
        Ok(())
    }
}

/// Payoff computation with currency safety.
///
/// Payoffs accumulate path information via `on_event` calls and
/// return a final `Money` value. This ensures all results carry
/// explicit currency information. The engine calls `reset()` before each path
/// and then invokes `on_event()` at the initial state and after every time step.
///
/// # Event Order
///
/// For each simulated path, the engine calls methods in this order:
///
/// 1. [`Payoff::reset`] to clear state from the previous path.
/// 2. [`Payoff::on_event`] at the initial state and after every time step.
/// 3. [`Payoff::value`] once, after the terminal event.
///
/// Implementations should treat [`Payoff::value`] as an undiscounted payoff.
/// The generic [`crate::monte_carlo::engine::McEngine`] applies the caller-supplied
/// discount factor outside the payoff.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_models::monte_carlo::payoff::vanilla::European;
/// use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
/// use finstack_quant_models::types::OptionType;
///
/// let mut payoff = European::new(OptionType::Call, 100.0, 1.0, 1).expect("valid payoff");
/// let mut state = PathState::new(1, 1.0);
/// state.set(StateKey::Spot, 112.0);
/// payoff.on_event(&mut state).expect("valid payoff state");
/// assert_eq!(payoff.value(Currency::USD).expect("valid payoff").amount(), 12.0);
///
/// payoff.reset();
/// let mut missing = PathState::new(1, 1.0);
/// assert!(payoff.on_event(&mut missing).is_err());
/// assert!(payoff.value(Currency::USD).is_err());
/// ```
pub trait Payoff: Send + Sync + Clone {
    /// Bind any contractual cash and early-payment factors before simulation.
    ///
    /// # Arguments
    ///
    /// * `currency` - Currency required for each path settlement, including zero cash.
    /// * `discount_factor` - Positive factor to the common payment reference.
    fn validate_settlement(
        &self,
        currency: Currency,
        discount_factor: f64,
    ) -> finstack_quant_core::Result<()> {
        let _ = (currency, discount_factor);
        Ok(())
    }

    /// Whether GBM likelihood-ratio delta and vega need no explicit payoff derivative.
    ///
    /// Return `true` only when the payoff, conditional on post-zero simulated
    /// spots, is independent of the initial spot and volatility. Time-zero
    /// fixings and extrema depend explicitly on initial spot; continuous
    /// barrier bridge corrections depend explicitly on volatility. Those
    /// payoffs require a pathwise derivative or common-random-number bumps.
    /// Unknown custom payoffs remain unsupported unless they opt in.
    fn supports_lrm_greeks(&self) -> bool {
        false
    }

    /// Whether the next Hull–White event needs the instantaneous short rate.
    /// A payment-only event can consume the log bank and centered state
    /// without requiring a curve derivative. Exercise events requesting
    /// a short-rate regression must declare the rate observation.
    fn observes_short_rate(&self) -> bool {
        true
    }

    /// Process one path event such as a fixing, barrier check, or cashflow date.
    ///
    /// The engine passes a mutable [`PathState`]. Payoffs should read named state
    /// variables from the state rather than assuming a raw process vector
    /// layout. Missing or invalid required state must be returned as an error.
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()>;

    /// Calendar dates aligned with the simulation knots, including the origin,
    /// with `None` for numerical substeps or ambiguous dates. An empty slice
    /// preserves the numeric model clock alone.
    fn observation_dates(&self) -> &[Option<time::Date>] {
        &[]
    }

    /// Last economically live simulation knot, inclusive, after early
    /// redemption. A missing step keeps the full grid. This affects only
    /// observation storage and never the simulated random stream.
    fn economic_end(&self) -> Option<usize> {
        None
    }

    /// Project economic events and cashflows after each observation, including the origin.
    ///
    /// This read-only projection must neither settle the payoff nor consume random draws.
    /// Projection errors invalidate diagnostics while letting the valuation complete.
    ///
    /// # Arguments
    ///
    /// * `state` - Observed state at the current simulation knot, in model units.
    /// * `currency` - ISO currency used to label signed payment amounts.
    /// * `path` - Selected trajectory to which events and payments are appended in order.
    fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let _ = (state, currency, path);
        Ok(())
    }

    /// Record final payments from an already evaluated settlement, when applicable.
    ///
    /// # Arguments
    ///
    /// * `step` - Final observation index on the simulation grid.
    /// * `time` - Final observation time in years from the model origin.
    /// * `amount` - Undiscounted settlement in the price currency.
    /// * `path` - Selected trajectory receiving the payment detail in emission order.
    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let _ = (step, time, amount, path);
        Ok(())
    }

    /// Compute final payoff value in the specified currency (undiscounted).
    ///
    /// The returned [`Money`] is in payoff-date units. The generic engine
    /// multiplies it by the run-level `discount_factor` after this method
    /// returns.
    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money>;

    /// Compute the scalar `f64` amount of the undiscounted final payoff in the
    /// specified currency, bit-identical to `self.value(currency)?.amount()`.
    ///
    /// The engine calls this from per-path accumulation loops so built-in
    /// payoffs can validate finiteness and domain bounds without paying a
    /// `f64 -> Decimal -> f64` round-trip on every path. Custom payoffs inherit
    /// the default delegation to [`Self::value`].
    ///
    /// # Arguments
    ///
    /// * `currency` - ISO-4217 currency in which the undiscounted payoff is
    ///   denominated and validated before extracting its scalar `f64` amount.
    ///
    /// # Errors
    ///
    /// Propagates the same validation or conversion errors that [`Self::value`]
    /// would return (for example non-finite or out-of-range payoff amounts).
    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        settlement_amount(self.value(currency)?, currency)
    }

    /// Reset all path-local state before simulating the next path.
    ///
    /// Implementations must clear terminal fixings, barrier flags, accumulated
    /// averages, random thresholds, and any other state that should not leak
    /// between paths.
    fn reset(&mut self);

    /// Whether this payoff consumes the per-step uniform random draw exposed via
    /// [`PathState::uniform_random`] (e.g. the Brownian-bridge barrier
    /// correction).
    ///
    /// Returns `false` by default. The engine only draws the per-step uniform
    /// when this is `true`, so the common case (European/Asian/lookback/basket
    /// payoffs that never read it) avoids ~one RNG draw per step per path. Note
    /// that enabling/disabling this changes a payoff's RNG stream, so the value
    /// is part of a payoff's reproducibility contract.
    fn needs_uniform_random(&self) -> bool {
        false
    }

    /// Whether this node requires an independent uniform innovation.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based index on the fixed event grid, including the origin.
    fn needs_uniform_at(&self, step: usize) -> bool {
        let _ = step;
        self.needs_uniform_random()
    }

    /// An optional read-only diagnostic after a nonterminal event.
    /// The engine stores the completed settlement at the last node.
    ///
    /// # Arguments
    ///
    /// * `currency` - Settlement currency of the undiscounted amount.
    fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        let _ = currency;
        Ok(None)
    }

    /// Exact model-year knots required by a dated schedule, in contractual
    /// order. Tied observations can share one stored knot.
    fn event_times(&self) -> &[f64] {
        &[]
    }

    /// Require every scheduled event to have a receiving node before draws.
    ///
    /// # Arguments
    ///
    /// * `grid` - Stored model-year times, including the origin at step zero.
    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if let Some(step) = self.max_event_step()
            && step > grid.get_num_steps()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "payoff expects an event at step {step} but the time grid has only {} steps",
                grid.get_num_steps()
            )));
        }
        for &event in self.event_times() {
            if grid
                .get_times()
                .binary_search_by(|t| t.total_cmp(&event))
                .is_err()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "payoff observation at {event} years requires an exact grid knot"
                )));
            }
        }
        Ok(())
    }

    /// The largest grid step at which this payoff expects an event, if known.
    ///
    /// The engine validates that the time grid has at least this many steps
    /// before simulating. Without this check, a maturity or fixing step
    /// beyond the grid silently never fires: a European payoff keeps its
    /// 0.0 terminal spot and an Asian average quietly shrinks — both produce
    /// systematically wrong prices with no diagnostic.
    ///
    /// Return `None` (the default) when the payoff has no fixed event
    /// schedule.
    fn max_event_step(&self) -> Option<usize> {
        None
    }
}

/// Extract an undiscounted amount only after checking its settlement currency.
pub(crate) fn settlement_amount(
    value: Money,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    if value.currency() != currency {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: currency,
            actual: value.currency(),
        });
    }
    Ok(value.amount())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_state_creation() {
        let state = PathState::new(5, 0.5);
        assert_eq!(state.step, 5);
        assert_eq!(state.time, 0.5);
    }

    #[test]
    fn test_path_state_lookup() {
        let mut state = PathState::new(0, 0.0);
        state.set(StateKey::Spot, 100.0);
        state.set(StateKey::Variance, 0.04);
        state.set_indexed_spots(&[100.0, 120.0]);

        assert_eq!(state.spot(), Some(100.0));
        assert_eq!(state.variance(), Some(0.04));
        assert_eq!(state.indexed_spot(1), Some(120.0));
        assert_eq!(state.indexed_spot(2), None);
        assert_eq!(state.get(StateKey::ShortRate), None);
    }

    #[test]
    fn indexed_spots_have_no_inline_limit() {
        let mut state = PathState::new(0, 0.0);
        state.set_indexed_spots(&(0..=2048).map(f64::from).collect::<Vec<_>>());
        for index in [0, 127, 128, 2048] {
            assert_eq!(state.indexed_spot(index), Some(index as f64));
        }
        state.set_step_time(7, 0.75);
        assert_eq!(state.step, 7);
        assert_eq!(state.time, 0.75);
    }

    #[test]
    fn path_state_reset_clears_every_value_while_retaining_capacity() {
        let mut state = PathState::new(5, 0.5);
        state.set(StateKey::Spot, 105.0);
        state.set(StateKey::Variance, 0.04);
        state.set_uniform_random(0.73);
        state.set_indexed_spots(&[10.0, 20.0, 30.0, 40.0, 50.0]);

        let ptr_before = state.indexed_spots.as_ptr();
        let capacity_before = state.indexed_spots.capacity();

        state.reset(0, 0.0);
        assert_eq!(state.step, 0);
        assert_eq!(state.time, 0.0);
        assert_eq!(state.spot(), None);
        assert_eq!(state.variance(), None);
        assert_eq!(state.uniform_random(), 0.0);
        assert_eq!(state.indexed_spot(0), None);
        assert_eq!(state.indexed_spot(4), None);

        // The heap buffer is retained for reuse without allocation.
        assert_eq!(state.indexed_spots.as_ptr(), ptr_before);
        assert_eq!(state.indexed_spots.capacity(), capacity_before);

        // Overwrite with fewer spots after reset: higher slots must remain None.
        state.set_indexed_spots(&[1.0, 2.0]);
        assert_eq!(state.indexed_spot(0), Some(1.0));
        assert_eq!(state.indexed_spot(1), Some(2.0));
        assert_eq!(state.indexed_spot(2), None);
    }
}
